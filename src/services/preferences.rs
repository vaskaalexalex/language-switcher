use crate::macos::appkit;
use crate::services::{installer, login_item};
use std::collections::BTreeSet;
use std::sync::{OnceLock, RwLock};

const KEY_IS_ENABLED: &str = "puntoSwitcher.isEnabled";
const KEY_BLACKLIST: &str = "puntoSwitcher.blacklist";
const KEY_LAUNCH_AT_LOGIN: &str = "puntoSwitcher.launchAtLogin";
const KEY_HAS_LAUNCHED_BEFORE: &str = "puntoSwitcher.hasLaunchedBefore";
const KEY_SEEDED_DEFAULTS: &str = "puntoSwitcher.seededDefaults";
const KEY_SEEDED_LAUNCH_AT_LOGIN: &str = "puntoSwitcher.seededLaunchAtLogin";
const KEY_SWITCH_KEYBOARD_LAYOUT: &str = "puntoSwitcher.switchKeyboardLayout";
const KEY_MIGRATED_HOSTILE_TERMINALS: &str = "puntoSwitcher.migratedHostileTerminals";

pub const HOSTILE_TERMINAL_IDS: &[&str] = &["dev.warp.Warp-Stable", "dev.warp.Warp-Beta"];

const DEFAULT_BLACKLIST: &[&str] = &[
    "com.apple.Terminal",
    "com.googlecode.iterm2",
    "com.apple.keychainaccess",
    "com.1password.1password",
    "com.1password.1password7",
    "com.agilebits.onepassword7",
    "com.bitwarden.desktop",
];

struct PrefState {
    is_enabled: bool,
    blacklist: Vec<String>,
    launch_at_login: bool,
    switch_keyboard_layout: bool,
}

fn state() -> &'static RwLock<PrefState> {
    static STATE: OnceLock<RwLock<PrefState>> = OnceLock::new();
    STATE.get_or_init(|| {
        if !appkit::defaults_has_key(KEY_IS_ENABLED) {
            appkit::defaults_set_bool(KEY_IS_ENABLED, true);
        }
        if !appkit::defaults_has_key(KEY_SWITCH_KEYBOARD_LAYOUT) {
            appkit::defaults_set_bool(KEY_SWITCH_KEYBOARD_LAYOUT, true);
        }
        RwLock::new(PrefState {
            is_enabled: appkit::defaults_bool(KEY_IS_ENABLED),
            blacklist: appkit::defaults_string_array(KEY_BLACKLIST),
            launch_at_login: appkit::defaults_bool(KEY_LAUNCH_AT_LOGIN),
            switch_keyboard_layout: appkit::defaults_bool(KEY_SWITCH_KEYBOARD_LAYOUT),
        })
    })
}

pub fn ensuring_hostile_terminals(blacklist: &[String]) -> Vec<String> {
    let mut merged: BTreeSet<String> = blacklist.iter().cloned().collect();
    for id in HOSTILE_TERMINAL_IDS {
        merged.insert((*id).to_string());
    }
    merged.into_iter().collect()
}

pub fn seed_defaults_if_needed() {
    if !appkit::defaults_bool(KEY_SEEDED_DEFAULTS) {
        let mut merged: BTreeSet<String> = blacklist().into_iter().collect();
        for id in DEFAULT_BLACKLIST {
            merged.insert((*id).to_string());
        }
        let updated = ensuring_hostile_terminals(&merged.into_iter().collect::<Vec<_>>());
        set_blacklist(updated);
        appkit::defaults_set_bool(KEY_SEEDED_DEFAULTS, true);
    }

    if !appkit::defaults_bool(KEY_MIGRATED_HOSTILE_TERMINALS) {
        let updated = ensuring_hostile_terminals(&blacklist());
        set_blacklist(updated);
        appkit::defaults_set_bool(KEY_MIGRATED_HOSTILE_TERMINALS, true);
    }

    if !appkit::defaults_bool(KEY_SEEDED_LAUNCH_AT_LOGIN) && installer::is_installed_in_applications()
    {
        set_launch_at_login(true);
        appkit::defaults_set_bool(KEY_SEEDED_LAUNCH_AT_LOGIN, true);
    }
}

pub fn is_enabled() -> bool {
    state().read().unwrap().is_enabled
}

pub fn set_enabled(value: bool) {
    state().write().unwrap().is_enabled = value;
    appkit::defaults_set_bool(KEY_IS_ENABLED, value);
}

pub fn toggle_enabled() -> bool {
    let mut guard = state().write().unwrap();
    guard.is_enabled = !guard.is_enabled;
    let next = guard.is_enabled;
    drop(guard);
    appkit::defaults_set_bool(KEY_IS_ENABLED, next);
    next
}

pub fn switch_keyboard_layout() -> bool {
    state().read().unwrap().switch_keyboard_layout
}

pub fn set_switch_keyboard_layout(value: bool) {
    state().write().unwrap().switch_keyboard_layout = value;
    appkit::defaults_set_bool(KEY_SWITCH_KEYBOARD_LAYOUT, value);
}

pub fn launch_at_login() -> bool {
    state().read().unwrap().launch_at_login
}

pub fn set_launch_at_login(value: bool) {
    state().write().unwrap().launch_at_login = value;
    appkit::defaults_set_bool(KEY_LAUNCH_AT_LOGIN, value);
    login_item::apply(value);
}

pub fn set_has_launched_before(value: bool) {
    appkit::defaults_set_bool(KEY_HAS_LAUNCHED_BEFORE, value);
}

pub fn blacklist() -> Vec<String> {
    state().read().unwrap().blacklist.clone()
}

pub fn is_blacklisted(bundle_id: &str) -> bool {
    state()
        .read()
        .unwrap()
        .blacklist
        .iter()
        .any(|id| id == bundle_id)
}

fn set_blacklist(items: Vec<String>) {
    appkit::defaults_set_string_array(KEY_BLACKLIST, &items);
    state().write().unwrap().blacklist = items;
}

pub fn add_blacklisted_app(bundle_id: &str) {
    if bundle_id.is_empty() {
        return;
    }
    let mut items = blacklist();
    if items.iter().any(|id| id == bundle_id) {
        return;
    }
    items.push(bundle_id.to_string());
    items.sort();
    set_blacklist(items);
}

pub fn remove_blacklisted_app(bundle_id: &str) {
    let mut items = blacklist();
    items.retain(|id| id != bundle_id);
    set_blacklist(items);
}
