use crate::macos::cf::{
    CFDictionaryRef, CFNotificationCenterAddObserver, CFNotificationCenterGetDistributedCenter,
    CFNotificationCenterRef, CFStringRef, cfstring_from_str,
};
use crate::macos::objc::{
    AutoreleasePool, CGFloat, Id, NIL, NO, NSInteger, YES, class_addMethod, cls, msg0, msg1, msg2,
    msg3, nsstring, objc_allocateClassPair, objc_registerClassPair, release, retain, sel,
};
use crate::services::{
    app_version, clipboard_history, diagnostics, input_source, logger, preferences, updater,
};
use crate::services::preferences::MenuBarStyle;
use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr;
use std::sync::OnceLock;

pub struct StatusCallbacks {
    pub on_convert: fn(),
    pub on_convert_line: fn(),
    pub on_invert_case: fn(),
    pub on_transliterate: fn(),
    pub on_convert_clipboard: fn(),
    pub on_open_settings: fn(),
    pub on_open_accessibility: fn(),
    pub on_quit: fn(),
    pub is_running: fn() -> bool,
}

thread_local! {
    static STATUS_STATE: RefCell<Option<StatusState>> = const { RefCell::new(None) };
}

struct StatusState {
    status_item: Id,
    target: Id,
    callbacks: StatusCallbacks,
}

fn target_class() -> Id {
    static CLS: OnceLock<usize> = OnceLock::new();
    *CLS.get_or_init(|| unsafe {
        let superclass = cls(c"NSObject");
        let c = objc_allocateClassPair(superclass, c"LSStatusItemTarget".as_ptr(), 0);
        class_addMethod(c, sel(c"menuWillOpen:"), menu_will_open as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"toggleEnabled:"), toggle_enabled as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"toggleAutoSwitch:"), toggle_auto_switch as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"handleConvert:"), handle_convert as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"handleConvertLine:"), handle_convert_line as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"handleInvertCase:"), handle_invert_case as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"handleTransliterate:"), handle_transliterate as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"handleConvertClipboard:"), handle_convert_clipboard as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"handleClipboardItem:"), handle_clipboard_item as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"handleClearClipboardHistory:"), handle_clear_clipboard_history as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"handleOpenSettings:"), handle_open_settings as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"handleCheckForUpdates:"), handle_check_updates as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"handleOpenAccessibility:"), handle_open_accessibility as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"handleCopyDiagnostics:"), handle_copy_diagnostics as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"handleRevealLog:"), handle_reveal_log as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"handleClearLog:"), handle_clear_log as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"handleQuit:"), handle_quit as *const c_void, c"v@:@".as_ptr());
        objc_registerClassPair(c);
        c as usize
    }) as Id
}

pub fn install(callbacks: StatusCallbacks) {
    let _pool = AutoreleasePool::new();
    unsafe {
        let bar: Id = msg0(cls(c"NSStatusBar"), sel(c"systemStatusBar"));
        let item: Id = msg1(bar, sel(c"statusItemWithLength:"), -1.0 as CGFloat);
        let item = retain(item);

        let t_alloc: Id = msg0(target_class(), sel(c"alloc"));
        let target: Id = msg0(t_alloc, sel(c"init"));

        let m_alloc: Id = msg0(cls(c"NSMenu"), sel(c"alloc"));
        let menu: Id = msg0(m_alloc, sel(c"init"));
        let _: () = msg1(menu, sel(c"setAutoenablesItems:"), NO);
        let _: () = msg1(menu, sel(c"setDelegate:"), target);
        let _: () = msg1(item, sel(c"setMenu:"), menu);
        release(menu);

        STATUS_STATE.with(|cell| {
            *cell.borrow_mut() = Some(StatusState {
                status_item: item,
                target,
                callbacks,
            });
        });

        let center = CFNotificationCenterGetDistributedCenter();
        let notif_name =
            cfstring_from_str("com.apple.Carbon.TISNotifySelectedKeyboardInputSourceChanged");
        CFNotificationCenterAddObserver(
            center,
            ptr::null(),
            input_source_changed_cb,
            notif_name.as_ptr(),
            ptr::null(),
            4,
        );
    }
    update_indicator();
    refresh();
}

extern "C" fn input_source_changed_cb(
    _center: CFNotificationCenterRef,
    _observer: *mut c_void,
    _name: CFStringRef,
    _object: *const c_void,
    _user_info: CFDictionaryRef,
) {
    update_indicator();
}

pub fn update_indicator() {
    let _pool = AutoreleasePool::new();
    STATUS_STATE.with(|cell| {
        let borrow = cell.borrow();
        let Some(state) = borrow.as_ref() else {
            return;
        };
        unsafe {
            let button: Id = msg0(state.status_item, sel(c"button"));
            if button.is_null() {
                return;
            }
            match preferences::menu_bar_style() {
                MenuBarStyle::Icon => {
                    let img: Id = msg2(
                        cls(c"NSImage"),
                        sel(c"imageWithSystemSymbolName:accessibilityDescription:"),
                        nsstring("arrow.left.arrow.right"),
                        nsstring("LanguageSwitcher"),
                    );
                    if !img.is_null() {
                        let _: () = msg1(img, sel(c"setTemplate:"), YES);
                        let _: () = msg1(button, sel(c"setImage:"), img);
                    }
                    let _: () = msg1(button, sel(c"setTitle:"), nsstring(""));
                }
                MenuBarStyle::Text => {
                    let prefix = input_source::current_language_prefix().unwrap_or_else(|| "en".to_string());
                    let label = match prefix.as_str() {
                        "ru" => "RU",
                        other => {
                            if other.eq_ignore_ascii_case("en") {
                                "EN"
                            } else {
                                "AB"
                            }
                        }
                    };
                    let _: () = msg1(button, sel(c"setImage:"), NIL);
                    let _: () = msg1(button, sel(c"setTitle:"), nsstring(label));
                }
                MenuBarStyle::Flag => {
                    let prefix = input_source::current_language_prefix().unwrap_or_else(|| "en".to_string());
                    let flag = if prefix == "ru" { "🇷🇺" } else { "🇺🇸" };
                    let _: () = msg1(button, sel(c"setImage:"), NIL);
                    let _: () = msg1(button, sel(c"setTitle:"), nsstring(flag));
                }
            }
        }
    });
}

pub fn refresh() {
    let _pool = AutoreleasePool::new();
    STATUS_STATE.with(|cell| {
        let borrow = cell.borrow();
        let Some(state) = borrow.as_ref() else {
            return;
        };
        unsafe {
            let menu: Id = msg0(state.status_item, sel(c"menu"));
            if menu.is_null() {
                return;
            }
            let _: () = msg0(menu, sel(c"removeAllItems"));

            let enabled_item = make_item("Enabled", Some(sel(c"toggleEnabled:")), "", state.target);
            let _: () = msg1(
                enabled_item,
                sel(c"setState:"),
                if preferences::is_enabled() { 1 as NSInteger } else { 0 as NSInteger },
            );
            add_and_release(menu, enabled_item);

            let auto_item = make_item("Auto-Switch", Some(sel(c"toggleAutoSwitch:")), "", state.target);
            let _: () = msg1(
                auto_item,
                sel(c"setState:"),
                if preferences::auto_switch() { 1 as NSInteger } else { 0 as NSInteger },
            );
            add_and_release(menu, auto_item);

            add_separator(menu);

            let convert = make_item("Convert Last Word", Some(sel(c"handleConvert:")), "", state.target);
            add_and_release(menu, convert);

            let convert_root = make_item("Convert More", None, "", NIL);
            let convert_menu_alloc: Id = msg0(cls(c"NSMenu"), sel(c"alloc"));
            let convert_menu: Id = msg0(convert_menu_alloc, sel(c"init"));
            add_and_release(
                convert_menu,
                make_item("Convert Last Line (⌃⌥L)", Some(sel(c"handleConvertLine:")), "", state.target),
            );
            add_and_release(
                convert_menu,
                make_item("Invert Case / Fix Caps (⌃⌥R)", Some(sel(c"handleInvertCase:")), "", state.target),
            );
            add_and_release(
                convert_menu,
                make_item("Transliterate RU ⇄ Lat (⌃⌥T)", Some(sel(c"handleTransliterate:")), "", state.target),
            );
            add_and_release(
                convert_menu,
                make_item("Convert Clipboard (⌃⌥C)", Some(sel(c"handleConvertClipboard:")), "", state.target),
            );
            let _: () = msg1(convert_root, sel(c"setSubmenu:"), convert_menu);
            release(convert_menu);
            add_and_release(menu, convert_root);

            if preferences::clipboard_history() {
                let hist_root = make_item("Clipboard History", None, "", NIL);
                let hist_alloc: Id = msg0(cls(c"NSMenu"), sel(c"alloc"));
                let hist_menu: Id = msg0(hist_alloc, sel(c"init"));
                let _: () = msg1(hist_menu, sel(c"setAutoenablesItems:"), NO);
                let entries = clipboard_history::entries();
                if entries.is_empty() {
                    let empty = make_item("(empty)", None, "", NIL);
                    let _: () = msg1(empty, sel(c"setEnabled:"), NO);
                    add_and_release(hist_menu, empty);
                } else {
                    for (idx, entry) in entries.iter().enumerate() {
                        let label = clipboard_history::preview_label(entry);
                        let it = make_item(
                            &label,
                            Some(sel(c"handleClipboardItem:")),
                            "",
                            state.target,
                        );
                        let _: () = msg1(it, sel(c"setTag:"), idx as NSInteger);
                        add_and_release(hist_menu, it);
                    }
                    add_separator(hist_menu);
                    add_and_release(
                        hist_menu,
                        make_item(
                            "Clear History",
                            Some(sel(c"handleClearClipboardHistory:")),
                            "",
                            state.target,
                        ),
                    );
                }
                let _: () = msg1(hist_root, sel(c"setSubmenu:"), hist_menu);
                release(hist_menu);
                add_and_release(menu, hist_root);
            }

            add_separator(menu);

            if !(state.callbacks.is_running)() {
                let warn = make_item(
                    "Grant Accessibility Permission…",
                    Some(sel(c"handleOpenAccessibility:")),
                    "",
                    state.target,
                );
                add_and_release(menu, warn);
                add_separator(menu);
            }

            let settings = make_item("Settings…", Some(sel(c"handleOpenSettings:")), ",", state.target);
            add_and_release(menu, settings);

            let updates = make_item(
                "Check for Updates…",
                Some(sel(c"handleCheckForUpdates:")),
                "",
                state.target,
            );
            let _: () = msg1(
                updates,
                sel(c"setEnabled:"),
                if updater::can_check_for_updates() { YES } else { NO },
            );
            add_and_release(menu, updates);

            let diag_root = make_item("Diagnostics", None, "", NIL);
            let diag_menu_alloc: Id = msg0(cls(c"NSMenu"), sel(c"alloc"));
            let diag_menu: Id = msg0(diag_menu_alloc, sel(c"init"));
            add_and_release(
                diag_menu,
                make_item("Copy Logs for Bug Report", Some(sel(c"handleCopyDiagnostics:")), "", state.target),
            );
            add_and_release(
                diag_menu,
                make_item("Reveal Log in Finder", Some(sel(c"handleRevealLog:")), "", state.target),
            );
            add_and_release(
                diag_menu,
                make_item("Clear Log (start a fresh report)", Some(sel(c"handleClearLog:")), "", state.target),
            );
            let _: () = msg1(diag_root, sel(c"setSubmenu:"), diag_menu);
            release(diag_menu);
            add_and_release(menu, diag_root);

            add_separator(menu);

            let ver_title = format!("Version {}", app_version::display_string());
            let version = make_item(&ver_title, None, "", NIL);
            let _: () = msg1(version, sel(c"setEnabled:"), NO);
            add_and_release(menu, version);

            add_separator(menu);

            let quit = make_item("Quit LanguageSwitcher", Some(sel(c"handleQuit:")), "q", state.target);
            add_and_release(menu, quit);
        }
    });
}

unsafe fn make_item(title: &str, action: Option<Id>, key_eq: &str, target: Id) -> Id {
    let alloc: Id = unsafe { msg0(cls(c"NSMenuItem"), sel(c"alloc")) };
    let act = action.unwrap_or(NIL);
    let item: Id = unsafe {
        msg3(
            alloc,
            sel(c"initWithTitle:action:keyEquivalent:"),
            nsstring(title),
            act,
            nsstring(key_eq),
        )
    };
    if !target.is_null() {
        let _: () = unsafe { msg1(item, sel(c"setTarget:"), target) };
    }
    item
}

unsafe fn add_and_release(menu: Id, item: Id) {
    let _: () = unsafe { msg1(menu, sel(c"addItem:"), item) };
    release(item);
}

unsafe fn add_separator(menu: Id) {
    let sep: Id = unsafe { msg0(cls(c"NSMenuItem"), sel(c"separatorItem")) };
    let _: () = unsafe { msg1(menu, sel(c"addItem:"), sep) };
}

extern "C" fn menu_will_open(_this: Id, _cmd: Id, _menu: Id) {
    refresh();
}

extern "C" fn toggle_enabled(_this: Id, _cmd: Id, _sender: Id) {
    preferences::toggle_enabled();
    refresh();
}

extern "C" fn toggle_auto_switch(_this: Id, _cmd: Id, _sender: Id) {
    preferences::toggle_auto_switch();
    refresh();
}

extern "C" fn handle_convert(_this: Id, _cmd: Id, _sender: Id) {
    let cb = STATUS_STATE.with(|c| c.borrow().as_ref().map(|s| s.callbacks.on_convert));
    if let Some(f) = cb {
        f();
    }
}

extern "C" fn handle_convert_line(_this: Id, _cmd: Id, _sender: Id) {
    let cb = STATUS_STATE.with(|c| c.borrow().as_ref().map(|s| s.callbacks.on_convert_line));
    if let Some(f) = cb {
        f();
    }
}

extern "C" fn handle_invert_case(_this: Id, _cmd: Id, _sender: Id) {
    let cb = STATUS_STATE.with(|c| c.borrow().as_ref().map(|s| s.callbacks.on_invert_case));
    if let Some(f) = cb {
        f();
    }
}

extern "C" fn handle_transliterate(_this: Id, _cmd: Id, _sender: Id) {
    let cb = STATUS_STATE.with(|c| c.borrow().as_ref().map(|s| s.callbacks.on_transliterate));
    if let Some(f) = cb {
        f();
    }
}

extern "C" fn handle_convert_clipboard(_this: Id, _cmd: Id, _sender: Id) {
    let cb = STATUS_STATE.with(|c| c.borrow().as_ref().map(|s| s.callbacks.on_convert_clipboard));
    if let Some(f) = cb {
        f();
    }
}

extern "C" fn handle_clipboard_item(_this: Id, _cmd: Id, sender: Id) {
    let tag: NSInteger = unsafe { msg0(sender, sel(c"tag")) };
    if tag >= 0 {
        clipboard_history::restore_entry(tag as usize);
    }
}

extern "C" fn handle_clear_clipboard_history(_this: Id, _cmd: Id, _sender: Id) {
    clipboard_history::clear();
}

extern "C" fn handle_open_settings(_this: Id, _cmd: Id, _sender: Id) {
    let cb = STATUS_STATE.with(|c| c.borrow().as_ref().map(|s| s.callbacks.on_open_settings));
    if let Some(f) = cb {
        f();
    }
}

extern "C" fn handle_check_updates(_this: Id, _cmd: Id, _sender: Id) {
    updater::check_for_updates();
}

extern "C" fn handle_open_accessibility(_this: Id, _cmd: Id, _sender: Id) {
    let cb = STATUS_STATE.with(|c| c.borrow().as_ref().map(|s| s.callbacks.on_open_accessibility));
    if let Some(f) = cb {
        f();
    }
}

extern "C" fn handle_copy_diagnostics(_this: Id, _cmd: Id, _sender: Id) {
    let count = diagnostics::copy_recent_to_pasteboard(5);
    logger::info(&format!("Diagnostics copied to clipboard ({count} chars)"));
}

extern "C" fn handle_reveal_log(_this: Id, _cmd: Id, _sender: Id) {
    diagnostics::reveal_log_in_finder();
}

extern "C" fn handle_clear_log(_this: Id, _cmd: Id, _sender: Id) {
    diagnostics::clear_log();
}

extern "C" fn handle_quit(_this: Id, _cmd: Id, _sender: Id) {
    let cb = STATUS_STATE.with(|c| c.borrow().as_ref().map(|s| s.callbacks.on_quit));
    if let Some(f) = cb {
        f();
    }
}
