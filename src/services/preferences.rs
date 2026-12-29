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

const KEY_AUTO_SWITCH: &str = "puntoSwitcher.autoSwitch";
const KEY_FIX_CAPS_LOCK: &str = "puntoSwitcher.fixCapsLock";
const KEY_AUTO_REPLACE: &str = "puntoSwitcher.autoReplace";
const KEY_EXTRA_HOTKEYS: &str = "puntoSwitcher.extraHotkeys";
const KEY_SOUND_ON_SWITCH: &str = "puntoSwitcher.soundOnSwitch";
const KEY_SOUND_ON_TYPING: &str = "puntoSwitcher.soundOnTyping";
const KEY_MENU_BAR_STYLE: &str = "puntoSwitcher.menuBarStyle";
const KEY_CLIPBOARD_HISTORY: &str = "puntoSwitcher.clipboardHistory";
const KEY_SHOW_SWITCH_HUD: &str = "puntoSwitcher.showSwitchHud";
const KEY_WORD_EXCEPTIONS: &str = "puntoSwitcher.wordExceptions";
const KEY_AUTO_REPLACE_RULES: &str = "puntoSwitcher.autoReplaceRules";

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuBarStyle {
    Icon,
    Text,
    Flag,
}

impl MenuBarStyle {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Icon => "icon",
            Self::Text => "text",
            Self::Flag => "flag",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "text" => Self::Text,
            "flag" => Self::Flag,
            _ => Self::Icon,
        }
    }

    pub fn from_index(idx: isize) -> Self {
        match idx {
            1 => Self::Text,
            2 => Self::Flag,
            _ => Self::Icon,
        }
    }

    pub fn to_index(self) -> isize {
        match self {
            Self::Icon => 0,
            Self::Text => 1,
            Self::Flag => 2,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutoReplaceRule {
    pub trigger: String,
    pub replacement: String,
}

struct PrefState {
    is_enabled: bool,
    blacklist: Vec<String>,
    launch_at_login: bool,
    switch_keyboard_layout: bool,
    auto_switch: bool,
    fix_caps_lock: bool,
    auto_replace: bool,
    extra_hotkeys: bool,
    sound_on_switch: bool,
    sound_on_typing: bool,
    menu_bar_style: MenuBarStyle,
    clipboard_history: bool,
    show_switch_hud: bool,
    word_exceptions: Vec<String>,
    auto_replace_rules: Vec<AutoReplaceRule>,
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
        let style_raw = appkit::defaults_string(KEY_MENU_BAR_STYLE).unwrap_or_default();
        let raw_rules = appkit::defaults_string_array(KEY_AUTO_REPLACE_RULES);
        RwLock::new(PrefState {
            is_enabled: appkit::defaults_bool(KEY_IS_ENABLED),
            blacklist: appkit::defaults_string_array(KEY_BLACKLIST),
            launch_at_login: appkit::defaults_bool(KEY_LAUNCH_AT_LOGIN),
            switch_keyboard_layout: appkit::defaults_bool(KEY_SWITCH_KEYBOARD_LAYOUT),
            auto_switch: appkit::defaults_bool(KEY_AUTO_SWITCH),
            fix_caps_lock: appkit::defaults_bool(KEY_FIX_CAPS_LOCK),
            auto_replace: appkit::defaults_bool(KEY_AUTO_REPLACE),
            extra_hotkeys: appkit::defaults_bool(KEY_EXTRA_HOTKEYS),
            sound_on_switch: appkit::defaults_bool(KEY_SOUND_ON_SWITCH),
            sound_on_typing: appkit::defaults_bool(KEY_SOUND_ON_TYPING),
            menu_bar_style: MenuBarStyle::from_str(&style_raw),
            clipboard_history: appkit::defaults_bool(KEY_CLIPBOARD_HISTORY),
            show_switch_hud: appkit::defaults_bool(KEY_SHOW_SWITCH_HUD),
            word_exceptions: appkit::defaults_string_array(KEY_WORD_EXCEPTIONS),
            auto_replace_rules: decode_auto_replace_rules(&raw_rules),
        })
    })
}

pub fn decode_auto_replace_rules(raw: &[String]) -> Vec<AutoReplaceRule> {
    let mut out = Vec::with_capacity(raw.len());
    for entry in raw {
        if let Some((trigger, replacement)) = entry.split_once('\t')
            && !trigger.is_empty()
            && !replacement.is_empty()
        {
            out.push(AutoReplaceRule {
                trigger: trigger.to_string(),
                replacement: replacement.to_string(),
            });
        }
    }
    out
}

pub fn encode_auto_replace_rules(rules: &[AutoReplaceRule]) -> Vec<String> {
    rules
        .iter()
        .map(|r| format!("{}\t{}", r.trigger, r.replacement))
        .collect()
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

pub fn auto_switch() -> bool {
    state().read().unwrap().auto_switch
}

pub fn set_auto_switch(value: bool) {
    state().write().unwrap().auto_switch = value;
    appkit::defaults_set_bool(KEY_AUTO_SWITCH, value);
}

pub fn toggle_auto_switch() -> bool {
    let mut guard = state().write().unwrap();
    guard.auto_switch = !guard.auto_switch;
    let next = guard.auto_switch;
    drop(guard);
    appkit::defaults_set_bool(KEY_AUTO_SWITCH, next);
    next
}

pub fn fix_caps_lock() -> bool {
    state().read().unwrap().fix_caps_lock
}

pub fn set_fix_caps_lock(value: bool) {
    state().write().unwrap().fix_caps_lock = value;
    appkit::defaults_set_bool(KEY_FIX_CAPS_LOCK, value);
}

pub fn auto_replace() -> bool {
    state().read().unwrap().auto_replace
}

pub fn set_auto_replace(value: bool) {
    state().write().unwrap().auto_replace = value;
    appkit::defaults_set_bool(KEY_AUTO_REPLACE, value);
}

pub fn extra_hotkeys() -> bool {
    state().read().unwrap().extra_hotkeys
}

pub fn set_extra_hotkeys(value: bool) {
    state().write().unwrap().extra_hotkeys = value;
    appkit::defaults_set_bool(KEY_EXTRA_HOTKEYS, value);
}

pub fn sound_on_switch() -> bool {
    state().read().unwrap().sound_on_switch
}

pub fn set_sound_on_switch(value: bool) {
    state().write().unwrap().sound_on_switch = value;
    appkit::defaults_set_bool(KEY_SOUND_ON_SWITCH, value);
}

pub fn sound_on_typing() -> bool {
    state().read().unwrap().sound_on_typing
}

pub fn set_sound_on_typing(value: bool) {
    state().write().unwrap().sound_on_typing = value;
    appkit::defaults_set_bool(KEY_SOUND_ON_TYPING, value);
}

pub fn menu_bar_style() -> MenuBarStyle {
    state().read().unwrap().menu_bar_style
}

pub fn set_menu_bar_style(style: MenuBarStyle) {
    state().write().unwrap().menu_bar_style = style;
    appkit::defaults_set_string(KEY_MENU_BAR_STYLE, style.as_str());
}

pub fn clipboard_history() -> bool {
    state().read().unwrap().clipboard_history
}

pub fn set_clipboard_history(value: bool) {
    state().write().unwrap().clipboard_history = value;
    appkit::defaults_set_bool(KEY_CLIPBOARD_HISTORY, value);
}

pub fn show_switch_hud() -> bool {
    state().read().unwrap().show_switch_hud
}

pub fn set_show_switch_hud(value: bool) {
    state().write().unwrap().show_switch_hud = value;
    appkit::defaults_set_bool(KEY_SHOW_SWITCH_HUD, value);
}

pub fn needs_keystroke_tracking() -> bool {
    let guard = state().read().unwrap();
    guard.is_enabled && (guard.auto_switch || guard.fix_caps_lock || guard.auto_replace)
}

pub fn word_exceptions() -> Vec<String> {
    state().read().unwrap().word_exceptions.clone()
}

pub fn add_word_exception(word: &str) {
    let trimmed = word.trim().to_lowercase();
    if trimmed.is_empty() {
        return;
    }
    let mut items = word_exceptions();
    if items.iter().any(|w| w == &trimmed) {
        return;
    }
    items.push(trimmed);
    items.sort();
    appkit::defaults_set_string_array(KEY_WORD_EXCEPTIONS, &items);
    state().write().unwrap().word_exceptions = items;
}

pub fn remove_word_exception(word: &str) {
    let mut items = word_exceptions();
    items.retain(|w| w != word);
    appkit::defaults_set_string_array(KEY_WORD_EXCEPTIONS, &items);
    state().write().unwrap().word_exceptions = items;
}

pub fn auto_replace_rules() -> Vec<AutoReplaceRule> {
    state().read().unwrap().auto_replace_rules.clone()
}

pub fn find_auto_replace(word: &str) -> Option<String> {
    let guard = state().read().unwrap();
    if !guard.auto_replace || guard.auto_replace_rules.is_empty() {
        return None;
    }
    guard
        .auto_replace_rules
        .iter()
        .find(|r| r.trigger == word || r.trigger.eq_ignore_ascii_case(word))
        .map(|r| r.replacement.clone())
}

pub fn add_auto_replace_rule(trigger: &str, replacement: &str) {
    let trig = trigger.trim();
    let repl = replacement.trim();
    if trig.is_empty() || repl.is_empty() {
        return;
    }
    let mut rules = auto_replace_rules();
    rules.retain(|r| r.trigger != trig);
    rules.push(AutoReplaceRule {
        trigger: trig.to_string(),
        replacement: repl.to_string(),
    });
    rules.sort_by(|a, b| a.trigger.cmp(&b.trigger));
    let encoded = encode_auto_replace_rules(&rules);
    appkit::defaults_set_string_array(KEY_AUTO_REPLACE_RULES, &encoded);
    state().write().unwrap().auto_replace_rules = rules;
}

pub fn remove_auto_replace_rule(index: usize) {
    let mut rules = auto_replace_rules();
    if index >= rules.len() {
        return;
    }
    rules.remove(index);
    let encoded = encode_auto_replace_rules(&rules);
    appkit::defaults_set_string_array(KEY_AUTO_REPLACE_RULES, &encoded);
    state().write().unwrap().auto_replace_rules = rules;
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
