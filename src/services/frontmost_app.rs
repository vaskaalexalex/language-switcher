use crate::macos::appkit::FrontmostAppInfo;
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::{Mutex, OnceLock};

const ELECTRON_CACHE_LIMIT: usize = 64;

const FORCE_PASTE_BUNDLE_IDS: &[&str] = &[
    "dev.warp.Warp-Stable",
    "dev.warp.Warp-Beta",
    "com.mitchellh.ghostty",
    "io.alacritty",
    "net.kovidgoyal.kitty",
    "com.github.wez.wezterm",
];

const BROWSER_BUNDLE_IDS: &[&str] = &[
    "com.microsoft.edgemac",
    "com.microsoft.edgemac.Beta",
    "com.microsoft.edgemac.Dev",
    "com.google.Chrome",
    "com.google.Chrome.canary",
    "org.mozilla.firefox",
    "org.mozilla.firefoxdeveloperedition",
    "com.apple.Safari",
    "company.thebrowser.Browser",
    "com.brave.Browser",
    "com.vivaldi.Vivaldi",
    "com.operasoftware.Opera",
    "ru.yandex.desktop.yandex-browser",
    "app.zen-browser.zen",
];

struct ElectronCache {
    map: HashMap<String, bool>,
    order: VecDeque<String>,
}

fn cache() -> &'static Mutex<ElectronCache> {
    static CACHE: OnceLock<Mutex<ElectronCache>> = OnceLock::new();
    CACHE.get_or_init(|| {
        Mutex::new(ElectronCache {
            map: HashMap::new(),
            order: VecDeque::new(),
        })
    })
}

pub fn is_electron_bundle(bundle_path: &Path) -> bool {
    bundle_path
        .join("Contents")
        .join("Frameworks")
        .join("Electron Framework.framework")
        .exists()
}

pub fn is_electron(info: &FrontmostAppInfo) -> bool {
    let (Some(bundle_id), Some(bundle_path)) = (&info.bundle_id, &info.bundle_path) else {
        return false;
    };

    if let Ok(guard) = cache().lock()
        && let Some(&cached) = guard.map.get(bundle_id)
    {
        return cached;
    }

    let exists = is_electron_bundle(bundle_path);
    if let Ok(mut guard) = cache().lock() {
        if !guard.map.contains_key(bundle_id) {
            guard.order.push_back(bundle_id.clone());
        }
        guard.map.insert(bundle_id.clone(), exists);
        while guard.order.len() > ELECTRON_CACHE_LIMIT {
            if let Some(oldest) = guard.order.pop_front() {
                guard.map.remove(&oldest);
            }
        }
    }
    exists
}

pub fn is_force_paste_bundle_id(bundle_id: &str) -> bool {
    FORCE_PASTE_BUNDLE_IDS.contains(&bundle_id)
}

pub fn is_force_paste(info: &FrontmostAppInfo) -> bool {
    info.bundle_id
        .as_deref()
        .is_some_and(is_force_paste_bundle_id)
}

pub fn is_browser(info: &FrontmostAppInfo) -> bool {
    info.bundle_id
        .as_deref()
        .is_some_and(|id| BROWSER_BUNDLE_IDS.contains(&id))
}
