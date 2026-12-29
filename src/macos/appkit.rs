use crate::macos::objc::{
    AutoreleasePool, Bool, Id, NIL, NO, NSInteger, YES, cls, msg0, msg1, msg2, msg3,
    nsarray_from_ids, nsarray_to_vec, nsdata_from_bytes, nsdata_to_vec, nsstring,
    nsstring_to_string, nsurl_file, nsurl_string, release, retain, sel,
};
use std::ffi::c_void;
use std::path::PathBuf;

unsafe extern "C" {
    pub fn NSBeep();
}

pub fn beep() {
    unsafe { NSBeep() };
}

pub fn shared_workspace() -> Id {
    unsafe { msg0(cls(c"NSWorkspace"), sel(c"sharedWorkspace")) }
}

pub fn shared_application() -> Id {
    unsafe { msg0(cls(c"NSApplication"), sel(c"sharedApplication")) }
}

pub fn standard_user_defaults() -> Id {
    unsafe { msg0(cls(c"NSUserDefaults"), sel(c"standardUserDefaults")) }
}

pub fn main_bundle() -> Id {
    unsafe { msg0(cls(c"NSBundle"), sel(c"mainBundle")) }
}

pub fn bundle_path() -> String {
    let _pool = AutoreleasePool::new();
    let s: Id = unsafe { msg0(main_bundle(), sel(c"bundlePath")) };
    nsstring_to_string(s).unwrap_or_default()
}

pub fn bundle_identifier() -> Option<String> {
    let _pool = AutoreleasePool::new();
    let s: Id = unsafe { msg0(main_bundle(), sel(c"bundleIdentifier")) };
    nsstring_to_string(s)
}

pub fn info_dict_string(key: &str) -> Option<String> {
    let _pool = AutoreleasePool::new();
    let val: Id = unsafe {
        msg1(
            main_bundle(),
            sel(c"objectForInfoDictionaryKey:"),
            nsstring(key),
        )
    };
    nsstring_to_string(val)
}

pub fn os_version_string() -> String {
    let _pool = AutoreleasePool::new();
    let pi: Id = unsafe { msg0(cls(c"NSProcessInfo"), sel(c"processInfo")) };
    let s: Id = unsafe { msg0(pi, sel(c"operatingSystemVersionString")) };
    nsstring_to_string(s).unwrap_or_else(|| "macOS".to_string())
}

pub fn defaults_has_key(key: &str) -> bool {
    let _pool = AutoreleasePool::new();
    let obj: Id = unsafe {
        msg1(
            standard_user_defaults(),
            sel(c"objectForKey:"),
            nsstring(key),
        )
    };
    !obj.is_null()
}

pub fn defaults_bool(key: &str) -> bool {
    let _pool = AutoreleasePool::new();
    let v: Bool = unsafe {
        msg1(
            standard_user_defaults(),
            sel(c"boolForKey:"),
            nsstring(key),
        )
    };
    v != 0
}

pub fn defaults_set_bool(key: &str, value: bool) {
    let _pool = AutoreleasePool::new();
    let _: () = unsafe {
        msg2(
            standard_user_defaults(),
            sel(c"setBool:forKey:"),
            if value { YES } else { NO },
            nsstring(key),
        )
    };
}

pub fn defaults_string(key: &str) -> Option<String> {
    let _pool = AutoreleasePool::new();
    let s: Id = unsafe {
        msg1(
            standard_user_defaults(),
            sel(c"stringForKey:"),
            nsstring(key),
        )
    };
    nsstring_to_string(s)
}

pub fn defaults_set_string(key: &str, value: &str) {
    let _pool = AutoreleasePool::new();
    let _: () = unsafe {
        msg2(
            standard_user_defaults(),
            sel(c"setObject:forKey:"),
            nsstring(value),
            nsstring(key),
        )
    };
}

pub fn defaults_string_array(key: &str) -> Vec<String> {
    let _pool = AutoreleasePool::new();
    let arr: Id = unsafe {
        msg1(
            standard_user_defaults(),
            sel(c"stringArrayForKey:"),
            nsstring(key),
        )
    };
    nsarray_to_vec(arr)
        .into_iter()
        .filter_map(nsstring_to_string)
        .collect()
}

pub fn defaults_set_string_array(key: &str, values: &[String]) {
    let _pool = AutoreleasePool::new();
    let items: Vec<Id> = values.iter().map(|s| nsstring(s)).collect();
    let arr = nsarray_from_ids(&items);
    let _: () = unsafe {
        msg2(
            standard_user_defaults(),
            sel(c"setObject:forKey:"),
            arr,
            nsstring(key),
        )
    };
}

#[derive(Clone, Debug)]
pub struct FrontmostAppInfo {
    pub bundle_id: Option<String>,
    pub bundle_path: Option<PathBuf>,
}

pub fn frontmost_app_info() -> FrontmostAppInfo {
    let _pool = AutoreleasePool::new();
    let app: Id = unsafe { msg0(shared_workspace(), sel(c"frontmostApplication")) };
    if app.is_null() {
        return FrontmostAppInfo {
            bundle_id: None,
            bundle_path: None,
        };
    }
    let bid: Id = unsafe { msg0(app, sel(c"bundleIdentifier")) };
    let url: Id = unsafe { msg0(app, sel(c"bundleURL")) };
    let path = if url.is_null() {
        None
    } else {
        let p: Id = unsafe { msg0(url, sel(c"path")) };
        nsstring_to_string(p).map(PathBuf::from)
    };
    FrontmostAppInfo {
        bundle_id: nsstring_to_string(bid),
        bundle_path: path,
    }
}

pub fn open_url(url: &str) {
    let _pool = AutoreleasePool::new();
    let u = nsurl_string(url);
    if !u.is_null() {
        let _: Bool = unsafe { msg1(shared_workspace(), sel(c"openURL:"), u) };
    }
}

pub fn reveal_in_finder(path: &str) {
    let _pool = AutoreleasePool::new();
    let u = nsurl_file(path);
    let arr = nsarray_from_ids(&[u]);
    let _: () = unsafe {
        msg1(
            shared_workspace(),
            sel(c"activateFileViewerSelectingURLs:"),
            arr,
        )
    };
}

pub fn app_url_for_bundle_id(bundle_id: &str) -> Option<String> {
    let _pool = AutoreleasePool::new();
    let url: Id = unsafe {
        msg1(
            shared_workspace(),
            sel(c"URLForApplicationWithBundleIdentifier:"),
            nsstring(bundle_id),
        )
    };
    if url.is_null() {
        return None;
    }
    let path: Id = unsafe { msg0(url, sel(c"path")) };
    nsstring_to_string(path)
}

pub fn app_display_name_for_bundle_id(bundle_id: &str) -> Option<String> {
    let _pool = AutoreleasePool::new();
    let path = app_url_for_bundle_id(bundle_id)?;
    let bundle: Id = unsafe {
        msg1(
            cls(c"NSBundle"),
            sel(c"bundleWithPath:"),
            nsstring(&path),
        )
    };
    if !bundle.is_null() {
        let dn: Id = unsafe {
            msg1(
                bundle,
                sel(c"objectForInfoDictionaryKey:"),
                nsstring("CFBundleDisplayName"),
            )
        };
        if let Some(s) = nsstring_to_string(dn) {
            return Some(s);
        }
        let n: Id = unsafe {
            msg1(
                bundle,
                sel(c"objectForInfoDictionaryKey:"),
                nsstring("CFBundleName"),
            )
        };
        if let Some(s) = nsstring_to_string(n) {
            return Some(s);
        }
    }
    PathBuf::from(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| s.to_string())
}

pub fn app_icon_for_bundle_id(bundle_id: &str) -> Option<Id> {
    let path = app_url_for_bundle_id(bundle_id)?;
    let icon: Id = unsafe {
        msg1(
            shared_workspace(),
            sel(c"iconForFile:"),
            nsstring(&path),
        )
    };
    if icon.is_null() { None } else { Some(icon) }
}

pub fn bundle_id_at_path(path: &str) -> Option<String> {
    let _pool = AutoreleasePool::new();
    let bundle: Id = unsafe {
        msg1(
            cls(c"NSBundle"),
            sel(c"bundleWithPath:"),
            nsstring(path),
        )
    };
    if bundle.is_null() {
        return None;
    }
    let bid: Id = unsafe { msg0(bundle, sel(c"bundleIdentifier")) };
    nsstring_to_string(bid)
}

pub fn pick_application_bundle_id() -> Option<String> {
    let _pool = AutoreleasePool::new();
    unsafe {
        let panel: Id = msg0(cls(c"NSOpenPanel"), sel(c"openPanel"));
        let _: () = msg1(panel, sel(c"setAllowsMultipleSelection:"), NO);
        let _: () = msg1(panel, sel(c"setCanChooseDirectories:"), NO);
        let _: () = msg1(panel, sel(c"setCanChooseFiles:"), YES);
        let ut_cls = cls(c"UTType");
        if !ut_cls.is_null() {
            let app_type: Id = msg1(
                ut_cls,
                sel(c"typeWithIdentifier:"),
                nsstring("com.apple.application-bundle"),
            );
            if !app_type.is_null() {
                let arr = nsarray_from_ids(&[app_type]);
                let _: () = msg1(panel, sel(c"setAllowedContentTypes:"), arr);
            }
        }
        let _: () = msg1(panel, sel(c"setDirectoryURL:"), nsurl_file("/Applications"));
        let _: () = msg1(panel, sel(c"setPrompt:"), nsstring("Add"));
        let res: NSInteger = msg0(panel, sel(c"runModal"));
        if res != 1 {
            return None;
        }
        let url: Id = msg0(panel, sel(c"URL"));
        if url.is_null() {
            return None;
        }
        let path_id: Id = msg0(url, sel(c"path"));
        let path = nsstring_to_string(path_id)?;
        bundle_id_at_path(&path)
    }
}

pub fn show_alert(title: &str, body: &str, primary: &str, secondary: Option<&str>, warning: bool) -> bool {
    let _pool = AutoreleasePool::new();
    unsafe {
        let alert: Id = msg0(cls(c"NSAlert"), sel(c"alloc"));
        let alert: Id = msg0(alert, sel(c"init"));
        let _: () = msg1(alert, sel(c"setMessageText:"), nsstring(title));
        let _: () = msg1(alert, sel(c"setInformativeText:"), nsstring(body));
        if warning {
            let _: () = msg1(alert, sel(c"setAlertStyle:"), 0 as NSInteger);
        }
        let _: Id = msg1(alert, sel(c"addButtonWithTitle:"), nsstring(primary));
        if let Some(sec) = secondary {
            let _: Id = msg1(alert, sel(c"addButtonWithTitle:"), nsstring(sec));
        }
        let app = shared_application();
        let _: () = msg1(app, sel(c"activateIgnoringOtherApps:"), YES);
        let response: NSInteger = msg0(alert, sel(c"runModal"));
        release(alert);
        response == 1000
    }
}

pub fn general_pasteboard() -> Id {
    unsafe { msg0(cls(c"NSPasteboard"), sel(c"generalPasteboard")) }
}

pub fn pasteboard_change_count() -> NSInteger {
    let _pool = AutoreleasePool::new();
    unsafe { msg0(general_pasteboard(), sel(c"changeCount")) }
}

pub fn pasteboard_clear() -> NSInteger {
    let _pool = AutoreleasePool::new();
    unsafe { msg0(general_pasteboard(), sel(c"clearContents")) }
}

pub fn pasteboard_string() -> Option<String> {
    let _pool = AutoreleasePool::new();
    let pb = general_pasteboard();
    let s: Id = unsafe {
        msg1(
            pb,
            sel(c"stringForType:"),
            nsstring("public.utf8-plain-text"),
        )
    };
    nsstring_to_string(s)
}

pub fn pasteboard_set_string(text: &str) -> NSInteger {
    let _pool = AutoreleasePool::new();
    let pb = general_pasteboard();
    let _: NSInteger = unsafe { msg0(pb, sel(c"clearContents")) };
    let _: Bool = unsafe {
        msg2(
            pb,
            sel(c"setString:forType:"),
            nsstring(text),
            nsstring("public.utf8-plain-text"),
        )
    };
    unsafe { msg0(pb, sel(c"changeCount")) }
}

pub struct SavedPasteboardItem {
    entries: Vec<(String, Vec<u8>)>,
}

pub fn save_pasteboard() -> Vec<SavedPasteboardItem> {
    let _pool = AutoreleasePool::new();
    let pb = general_pasteboard();
    let items_arr: Id = unsafe { msg0(pb, sel(c"pasteboardItems")) };
    let items = nsarray_to_vec(items_arr);
    let mut saved = Vec::with_capacity(items.len());
    for item in items {
        let types_arr: Id = unsafe { msg0(item, sel(c"types")) };
        let types = nsarray_to_vec(types_arr);
        let mut entries = Vec::with_capacity(types.len());
        for t_id in types {
            if let Some(t_name) = nsstring_to_string(t_id) {
                let data: Id = unsafe { msg1(item, sel(c"dataForType:"), t_id) };
                if let Some(bytes) = nsdata_to_vec(data) {
                    entries.push((t_name, bytes));
                }
            }
        }
        saved.push(SavedPasteboardItem { entries });
    }
    saved
}

pub fn restore_pasteboard(items: &[SavedPasteboardItem]) {
    let _pool = AutoreleasePool::new();
    let pb = general_pasteboard();
    let _: NSInteger = unsafe { msg0(pb, sel(c"clearContents")) };
    if items.is_empty() {
        return;
    }
    let item_cls = cls(c"NSPasteboardItem");
    let mut owned_items = Vec::with_capacity(items.len());
    for saved in items {
        let obj: Id = unsafe {
            let a: Id = msg0(item_cls, sel(c"alloc"));
            msg0(a, sel(c"init"))
        };
        for (t_name, bytes) in &saved.entries {
            let data = nsdata_from_bytes(bytes);
            let _: Bool = unsafe {
                msg2(
                    obj,
                    sel(c"setData:forType:"),
                    data,
                    nsstring(t_name),
                )
            };
        }
        owned_items.push(obj);
    }
    let arr = nsarray_from_ids(&owned_items);
    let _: Bool = unsafe { msg1(pb, sel(c"writeObjects:"), arr) };
    for obj in owned_items {
        release(obj);
    }
}

pub fn login_item_status() -> NSInteger {
    let _pool = AutoreleasePool::new();
    let sm_cls = cls(c"SMAppService");
    if sm_cls.is_null() {
        return 0;
    }
    let svc: Id = unsafe { msg0(sm_cls, sel(c"mainAppService")) };
    if svc.is_null() {
        return 0;
    }
    unsafe { msg0(svc, sel(c"status")) }
}

pub fn login_item_apply(enabled: bool) {
    let _pool = AutoreleasePool::new();
    let sm_cls = cls(c"SMAppService");
    if sm_cls.is_null() {
        return;
    }
    let svc: Id = unsafe { msg0(sm_cls, sel(c"mainAppService")) };
    if svc.is_null() {
        return;
    }
    let status: NSInteger = unsafe { msg0(svc, sel(c"status")) };
    let mut err: Id = NIL;
    if enabled {
        if status != 1 {
            let _: Bool = unsafe {
                msg1(
                    svc,
                    sel(c"registerAndReturnError:"),
                    (&raw mut err) as *mut c_void,
                )
            };
        }
    } else if status == 1 {
        let _: Bool = unsafe {
            msg1(
                svc,
                sel(c"unregisterAndReturnError:"),
                (&raw mut err) as *mut c_void,
            )
        };
    }
}

pub fn trash_item(path: &str) -> bool {
    let _pool = AutoreleasePool::new();
    let fm: Id = unsafe { msg0(cls(c"NSFileManager"), sel(c"defaultManager")) };
    let url = nsurl_file(path);
    let mut err: Id = NIL;
    let ok: Bool = unsafe {
        msg3(
            fm,
            sel(c"trashItemAtURL:resultingItemURL:error:"),
            url,
            NIL,
            (&raw mut err) as *mut c_void,
        )
    };
    ok != 0
}

pub fn terminate_running_copies_at(bundle_id: &str, target_path: &str) {
    let _pool = AutoreleasePool::new();
    let target_canon = std::fs::canonicalize(target_path).unwrap_or_else(|_| PathBuf::from(target_path));
    let my_pid = std::process::id() as i32;
    let apps_arr: Id = unsafe {
        msg1(
            cls(c"NSRunningApplication"),
            sel(c"runningApplicationsWithBundleIdentifier:"),
            nsstring(bundle_id),
        )
    };
    for app in nsarray_to_vec(apps_arr) {
        let pid: i32 = unsafe { msg0(app, sel(c"processIdentifier")) };
        if pid == my_pid {
            continue;
        }
        let url: Id = unsafe { msg0(app, sel(c"bundleURL")) };
        if url.is_null() {
            continue;
        }
        let p_id: Id = unsafe { msg0(url, sel(c"path")) };
        let Some(p) = nsstring_to_string(p_id) else {
            continue;
        };
        let canon = std::fs::canonicalize(&p).unwrap_or_else(|_| PathBuf::from(&p));
        if canon != target_canon {
            continue;
        }
        let ok: Bool = unsafe { msg0(app, sel(c"terminate")) };
        if ok == 0 {
            let _: Bool = unsafe { msg0(app, sel(c"forceTerminate")) };
        }
        let start = std::time::Instant::now();
        while start.elapsed() < std::time::Duration::from_secs(3) {
            let term: Bool = unsafe { msg0(app, sel(c"isTerminated")) };
            if term != 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let term: Bool = unsafe { msg0(app, sel(c"isTerminated")) };
        if term == 0 {
            let _: Bool = unsafe { msg0(app, sel(c"forceTerminate")) };
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    }
}

pub fn launch_app_at(path: &str) {
    let _ = std::process::Command::new("/usr/bin/open")
        .arg("-n")
        .arg(path)
        .spawn();
}

pub fn set_activation_policy_accessory() {
    let app = shared_application();
    let _: Bool = unsafe { msg1(app, sel(c"setActivationPolicy:"), 1 as NSInteger) };
}

pub fn terminate_app() {
    let app = shared_application();
    let _: () = unsafe { msg1(app, sel(c"terminate:"), NIL) };
}

pub fn retain_id(obj: Id) -> Id {
    retain(obj)
}
