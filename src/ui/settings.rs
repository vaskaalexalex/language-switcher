use crate::macos::appkit;
use crate::macos::objc::{
    AutoreleasePool, Bool, CGFloat, Id, NIL, NO, NSInteger, NSRect, NSSize, NSUInteger, YES,
    class_addMethod, cls, dispatch_after_main, msg0, msg1, msg2, msg4, nsstring,
    objc_allocateClassPair, objc_registerClassPair, release, sel,
};
use crate::services::{app_version, diagnostics, preferences, updater};
use crate::ui::status_item;
use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::OnceLock;

struct SettingsWindowState {
    window: Id,
    controller: Id,
    enabled_cb: Id,
    login_cb: Id,
    layout_cb: Id,
    copy_logs_btn: Id,
    table_view: Id,
    remove_btn: Id,
    blacklist: Vec<String>,
}

thread_local! {
    static SETTINGS: RefCell<Option<SettingsWindowState>> = const { RefCell::new(None) };
}

fn controller_class() -> Id {
    static CLS: OnceLock<usize> = OnceLock::new();
    *CLS.get_or_init(|| unsafe {
        let superclass = cls(c"NSObject");
        let c = objc_allocateClassPair(superclass, c"LSSettingsController".as_ptr(), 0);
        class_addMethod(c, sel(c"windowWillClose:"), window_will_close as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"toggleEnabled:"), on_toggle_enabled as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"toggleLaunchAtLogin:"), on_toggle_login as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"toggleSwitchLayout:"), on_toggle_layout as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"checkUpdates:"), on_check_updates as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"copyLogs:"), on_copy_logs as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"revealLog:"), on_reveal_log as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"clearLog:"), on_clear_log as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"addApp:"), on_add_app as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"removeApp:"), on_remove_app as *const c_void, c"v@:@".as_ptr());
        class_addMethod(
            c,
            sel(c"numberOfRowsInTableView:"),
            table_num_rows as *const c_void,
            c"q@:@".as_ptr(),
        );
        class_addMethod(
            c,
            sel(c"tableView:viewForTableColumn:row:"),
            table_view_for_row as *const c_void,
            c"@@:@@q".as_ptr(),
        );
        class_addMethod(
            c,
            sel(c"tableViewSelectionDidChange:"),
            table_selection_changed as *const c_void,
            c"v@:@".as_ptr(),
        );
        objc_registerClassPair(c);
        c as usize
    }) as Id
}

pub fn open() {
    let _pool = AutoreleasePool::new();
    let existing = SETTINGS.with(|c| c.borrow().as_ref().map(|s| s.window));
    if let Some(win) = existing {
        sync_controls();
        unsafe {
            let app = appkit::shared_application();
            let _: () = msg1(app, sel(c"activateIgnoringOtherApps:"), YES);
            let _: () = msg1(win, sel(c"makeKeyAndOrderFront:"), NIL);
            let _: () = msg0(win, sel(c"orderFrontRegardless"));
        }
        return;
    }

    unsafe {
        let style: NSUInteger = 1 | 2 | 4;
        let rect = NSRect::new(0.0, 0.0, 520.0, 420.0);
        let w_alloc: Id = msg0(cls(c"NSWindow"), sel(c"alloc"));
        let window: Id = msg4(
            w_alloc,
            sel(c"initWithContentRect:styleMask:backing:defer:"),
            rect,
            style,
            2 as NSUInteger,
            NO,
        );
        let _: () = msg1(window, sel(c"setTitle:"), nsstring("LanguageSwitcher Settings"));
        let _: () = msg1(window, sel(c"setReleasedWhenClosed:"), NO);
        let _: () = msg0(window, sel(c"center"));

        let c_alloc: Id = msg0(controller_class(), sel(c"alloc"));
        let controller: Id = msg0(c_alloc, sel(c"init"));
        let _: () = msg1(window, sel(c"setDelegate:"), controller);

        let content: Id = msg0(window, sel(c"contentView"));

        let tv_alloc: Id = msg0(cls(c"NSTabView"), sel(c"alloc"));
        let tab_view: Id = msg1(tv_alloc, sel(c"initWithFrame:"), NSRect::new(14.0, 14.0, 492.0, 392.0));

        let general_view = make_view(NSRect::new(0.0, 0.0, 476.0, 350.0));
        let enabled_cb = add_checkbox(
            general_view,
            NSRect::new(16.0, 316.0, 440.0, 22.0),
            "Enable LanguageSwitcher",
            preferences::is_enabled(),
            controller,
            sel(c"toggleEnabled:"),
        );
        let login_cb = add_checkbox(
            general_view,
            NSRect::new(16.0, 290.0, 440.0, 22.0),
            "Launch at login",
            preferences::launch_at_login(),
            controller,
            sel(c"toggleLaunchAtLogin:"),
        );
        let layout_cb = add_checkbox(
            general_view,
            NSRect::new(16.0, 264.0, 440.0, 22.0),
            "Switch keyboard layout after conversion",
            preferences::switch_keyboard_layout(),
            controller,
            sel(c"toggleSwitchLayout:"),
        );

        add_separator(general_view, NSRect::new(16.0, 250.0, 444.0, 1.0));
        add_label(general_view, NSRect::new(16.0, 226.0, 440.0, 18.0), "Hotkey", 13.0, true, false);
        add_label(
            general_view,
            NSRect::new(16.0, 206.0, 444.0, 18.0),
            "Tap and release the Option (⌥) key with no other keys pressed.",
            12.0,
            false,
            true,
        );
        add_label(
            general_view,
            NSRect::new(16.0, 186.0, 444.0, 18.0),
            "• With a selection: converts the selected text.",
            12.0,
            false,
            false,
        );
        add_label(
            general_view,
            NSRect::new(16.0, 168.0, 444.0, 18.0),
            "• Without a selection: converts the word to the left of the caret.",
            12.0,
            false,
            false,
        );

        add_separator(general_view, NSRect::new(16.0, 154.0, 444.0, 1.0));
        let ver_text = format!("Version {}", app_version::display_string());
        add_label(general_view, NSRect::new(16.0, 122.0, 240.0, 20.0), &ver_text, 12.0, false, true);
        add_button(
            general_view,
            NSRect::new(300.0, 118.0, 160.0, 28.0),
            "Check for Updates…",
            controller,
            sel(c"checkUpdates:"),
        );

        add_separator(general_view, NSRect::new(16.0, 106.0, 444.0, 1.0));
        add_label(general_view, NSRect::new(16.0, 84.0, 440.0, 18.0), "Diagnostics", 13.0, true, false);
        add_wrapping_label(
            general_view,
            NSRect::new(16.0, 44.0, 444.0, 36.0),
            "If a conversion misbehaves, copy the logs (the last 5 conversions) and send them to the developer. They include before → after text and which method was used.",
            11.5,
            true,
        );
        let copy_logs_btn = add_button(
            general_view,
            NSRect::new(16.0, 10.0, 184.0, 28.0),
            "Copy Logs for Bug Report",
            controller,
            sel(c"copyLogs:"),
        );
        add_button(
            general_view,
            NSRect::new(208.0, 10.0, 154.0, 28.0),
            "Reveal Log in Finder",
            controller,
            sel(c"revealLog:"),
        );
        add_button(
            general_view,
            NSRect::new(370.0, 10.0, 90.0, 28.0),
            "Clear Log",
            controller,
            sel(c"clearLog:"),
        );

        let general_tab_alloc: Id = msg0(cls(c"NSTabViewItem"), sel(c"alloc"));
        let general_tab: Id = msg1(general_tab_alloc, sel(c"initWithIdentifier:"), nsstring("general"));
        let _: () = msg1(general_tab, sel(c"setLabel:"), nsstring("General"));
        let _: () = msg1(general_tab, sel(c"setView:"), general_view);
        let _: () = msg1(tab_view, sel(c"addTabViewItem:"), general_tab);
        release(general_tab);
        release(general_view);

        let exc_view = make_view(NSRect::new(0.0, 0.0, 476.0, 350.0));
        add_label(
            exc_view,
            NSRect::new(16.0, 322.0, 444.0, 18.0),
            "LanguageSwitcher will be disabled when these apps are frontmost.",
            12.0,
            false,
            true,
        );

        let scroll_alloc: Id = msg0(cls(c"NSScrollView"), sel(c"alloc"));
        let scroll: Id = msg1(scroll_alloc, sel(c"initWithFrame:"), NSRect::new(16.0, 52.0, 444.0, 260.0));
        let _: () = msg1(scroll, sel(c"setHasVerticalScroller:"), YES);
        let _: () = msg1(scroll, sel(c"setBorderType:"), 2 as NSUInteger);

        let tbl_alloc: Id = msg0(cls(c"NSTableView"), sel(c"alloc"));
        let table_view: Id = msg1(tbl_alloc, sel(c"initWithFrame:"), NSRect::new(0.0, 0.0, 442.0, 258.0));
        let col_alloc: Id = msg0(cls(c"NSTableColumn"), sel(c"alloc"));
        let col: Id = msg1(col_alloc, sel(c"initWithIdentifier:"), nsstring("app"));
        let _: () = msg1(col, sel(c"setWidth:"), 420.0 as CGFloat);
        let _: () = msg1(table_view, sel(c"addTableColumn:"), col);
        release(col);
        let _: () = msg1(table_view, sel(c"setHeaderView:"), NIL);
        let _: () = msg1(table_view, sel(c"setRowHeight:"), 40.0 as CGFloat);
        let _: () = msg1(table_view, sel(c"setDataSource:"), controller);
        let _: () = msg1(table_view, sel(c"setDelegate:"), controller);
        let _: () = msg1(scroll, sel(c"setDocumentView:"), table_view);
        let _: () = msg1(exc_view, sel(c"addSubview:"), scroll);
        release(scroll);

        add_button(
            exc_view,
            NSRect::new(16.0, 12.0, 110.0, 28.0),
            "Add App…",
            controller,
            sel(c"addApp:"),
        );
        let remove_btn = add_button(
            exc_view,
            NSRect::new(134.0, 12.0, 96.0, 28.0),
            "Remove",
            controller,
            sel(c"removeApp:"),
        );
        let _: () = msg1(remove_btn, sel(c"setEnabled:"), NO);

        let exc_tab_alloc: Id = msg0(cls(c"NSTabViewItem"), sel(c"alloc"));
        let exc_tab: Id = msg1(exc_tab_alloc, sel(c"initWithIdentifier:"), nsstring("exceptions"));
        let _: () = msg1(exc_tab, sel(c"setLabel:"), nsstring("Exceptions"));
        let _: () = msg1(exc_tab, sel(c"setView:"), exc_view);
        let _: () = msg1(tab_view, sel(c"addTabViewItem:"), exc_tab);
        release(exc_tab);
        release(exc_view);

        let _: () = msg1(content, sel(c"addSubview:"), tab_view);
        release(tab_view);

        let blacklist = preferences::blacklist();
        SETTINGS.with(|cell| {
            *cell.borrow_mut() = Some(SettingsWindowState {
                window,
                controller,
                enabled_cb,
                login_cb,
                layout_cb,
                copy_logs_btn,
                table_view,
                remove_btn,
                blacklist,
            });
        });

        let _: () = msg0(table_view, sel(c"reloadData"));

        let app = appkit::shared_application();
        let _: () = msg1(app, sel(c"activateIgnoringOtherApps:"), YES);
        let _: () = msg1(window, sel(c"makeKeyAndOrderFront:"), NIL);
        let _: () = msg0(window, sel(c"orderFrontRegardless"));
    }
}

fn sync_controls() {
    SETTINGS.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else {
            return;
        };
        state.blacklist = preferences::blacklist();
        unsafe {
            let _: () = msg1(
                state.enabled_cb,
                sel(c"setState:"),
                if preferences::is_enabled() { 1 as NSInteger } else { 0 as NSInteger },
            );
            let _: () = msg1(
                state.login_cb,
                sel(c"setState:"),
                if preferences::launch_at_login() { 1 as NSInteger } else { 0 as NSInteger },
            );
            let _: () = msg1(
                state.layout_cb,
                sel(c"setState:"),
                if preferences::switch_keyboard_layout() { 1 as NSInteger } else { 0 as NSInteger },
            );
            let _: () = msg0(state.table_view, sel(c"reloadData"));
        }
    });
}

unsafe fn make_view(frame: NSRect) -> Id {
    let alloc: Id = unsafe { msg0(cls(c"NSView"), sel(c"alloc")) };
    unsafe { msg1(alloc, sel(c"initWithFrame:"), frame) }
}

unsafe fn add_checkbox(parent: Id, frame: NSRect, title: &str, checked: bool, target: Id, action: Id) -> Id {
    let alloc: Id = unsafe { msg0(cls(c"NSButton"), sel(c"alloc")) };
    let btn: Id = unsafe { msg1(alloc, sel(c"initWithFrame:"), frame) };
    let _: () = unsafe { msg1(btn, sel(c"setButtonType:"), 3 as NSUInteger) };
    let _: () = unsafe { msg1(btn, sel(c"setTitle:"), nsstring(title)) };
    let _: () = unsafe { msg1(btn, sel(c"setState:"), if checked { 1 as NSInteger } else { 0 as NSInteger }) };
    let _: () = unsafe { msg1(btn, sel(c"setTarget:"), target) };
    let _: () = unsafe { msg1(btn, sel(c"setAction:"), action) };
    let _: () = unsafe { msg1(parent, sel(c"addSubview:"), btn) };
    release(btn);
    btn
}

unsafe fn add_button(parent: Id, frame: NSRect, title: &str, target: Id, action: Id) -> Id {
    let alloc: Id = unsafe { msg0(cls(c"NSButton"), sel(c"alloc")) };
    let btn: Id = unsafe { msg1(alloc, sel(c"initWithFrame:"), frame) };
    let _: () = unsafe { msg1(btn, sel(c"setBezelStyle:"), 1 as NSUInteger) };
    let _: () = unsafe { msg1(btn, sel(c"setTitle:"), nsstring(title)) };
    let _: () = unsafe { msg1(btn, sel(c"setTarget:"), target) };
    let _: () = unsafe { msg1(btn, sel(c"setAction:"), action) };
    let _: () = unsafe { msg1(parent, sel(c"addSubview:"), btn) };
    release(btn);
    btn
}

unsafe fn add_separator(parent: Id, frame: NSRect) {
    let alloc: Id = unsafe { msg0(cls(c"NSBox"), sel(c"alloc")) };
    let sep: Id = unsafe { msg1(alloc, sel(c"initWithFrame:"), frame) };
    let _: () = unsafe { msg1(sep, sel(c"setBoxType:"), 2 as NSUInteger) };
    let _: () = unsafe { msg1(parent, sel(c"addSubview:"), sep) };
    release(sep);
}

unsafe fn add_label(parent: Id, frame: NSRect, text: &str, size: CGFloat, bold: bool, secondary: bool) {
    let label: Id = unsafe { msg1(cls(c"NSTextField"), sel(c"labelWithString:"), nsstring(text)) };
    let _: () = unsafe { msg1(label, sel(c"setFrame:"), frame) };
    let font: Id = if bold {
        unsafe { msg1(cls(c"NSFont"), sel(c"boldSystemFontOfSize:"), size) }
    } else {
        unsafe { msg1(cls(c"NSFont"), sel(c"systemFontOfSize:"), size) }
    };
    let _: () = unsafe { msg1(label, sel(c"setFont:"), font) };
    if secondary {
        let color: Id = unsafe { msg0(cls(c"NSColor"), sel(c"secondaryLabelColor")) };
        let _: () = unsafe { msg1(label, sel(c"setTextColor:"), color) };
    }
    let _: () = unsafe { msg1(parent, sel(c"addSubview:"), label) };
}

unsafe fn add_wrapping_label(parent: Id, frame: NSRect, text: &str, size: CGFloat, secondary: bool) {
    let label: Id = unsafe { msg1(cls(c"NSTextField"), sel(c"wrappingLabelWithString:"), nsstring(text)) };
    let _: () = unsafe { msg1(label, sel(c"setFrame:"), frame) };
    let font: Id = unsafe { msg1(cls(c"NSFont"), sel(c"systemFontOfSize:"), size) };
    let _: () = unsafe { msg1(label, sel(c"setFont:"), font) };
    if secondary {
        let color: Id = unsafe { msg0(cls(c"NSColor"), sel(c"secondaryLabelColor")) };
        let _: () = unsafe { msg1(label, sel(c"setTextColor:"), color) };
    }
    let _: () = unsafe { msg1(parent, sel(c"addSubview:"), label) };
}

extern "C" fn window_will_close(_this: Id, _cmd: Id, _notif: Id) {
    SETTINGS.with(|cell| {
        if let Some(state) = cell.borrow_mut().take() {
            release(state.table_view);
            release(state.window);
            release(state.controller);
        }
    });
}

extern "C" fn on_toggle_enabled(_this: Id, _cmd: Id, sender: Id) {
    let st: NSInteger = unsafe { msg0(sender, sel(c"state")) };
    preferences::set_enabled(st != 0);
    status_item::refresh();
}

extern "C" fn on_toggle_login(_this: Id, _cmd: Id, sender: Id) {
    let st: NSInteger = unsafe { msg0(sender, sel(c"state")) };
    preferences::set_launch_at_login(st != 0);
}

extern "C" fn on_toggle_layout(_this: Id, _cmd: Id, sender: Id) {
    let st: NSInteger = unsafe { msg0(sender, sel(c"state")) };
    preferences::set_switch_keyboard_layout(st != 0);
}

extern "C" fn on_check_updates(_this: Id, _cmd: Id, _sender: Id) {
    updater::check_for_updates();
}

extern "C" fn on_copy_logs(_this: Id, _cmd: Id, _sender: Id) {
    diagnostics::copy_recent_to_pasteboard(5);
    SETTINGS.with(|cell| {
        if let Some(state) = cell.borrow().as_ref() {
            unsafe {
                let _: () = msg1(state.copy_logs_btn, sel(c"setTitle:"), nsstring("Copied ✓"));
            }
        }
    });
    dispatch_after_main(2_000_000_000, || {
        SETTINGS.with(|cell| {
            if let Some(state) = cell.borrow().as_ref() {
                unsafe {
                    let _: () = msg1(
                        state.copy_logs_btn,
                        sel(c"setTitle:"),
                        nsstring("Copy Logs for Bug Report"),
                    );
                }
            }
        });
    });
}

extern "C" fn on_reveal_log(_this: Id, _cmd: Id, _sender: Id) {
    diagnostics::reveal_log_in_finder();
}

extern "C" fn on_clear_log(_this: Id, _cmd: Id, _sender: Id) {
    diagnostics::clear_log();
    SETTINGS.with(|cell| {
        if let Some(state) = cell.borrow().as_ref() {
            unsafe {
                let _: () = msg1(
                    state.copy_logs_btn,
                    sel(c"setTitle:"),
                    nsstring("Copy Logs for Bug Report"),
                );
            }
        }
    });
}

extern "C" fn on_add_app(_this: Id, _cmd: Id, _sender: Id) {
    if let Some(bundle_id) = appkit::pick_application_bundle_id() {
        preferences::add_blacklisted_app(&bundle_id);
        reload_blacklist_table();
    }
}

extern "C" fn on_remove_app(_this: Id, _cmd: Id, _sender: Id) {
    let selected_id = SETTINGS.with(|cell| {
        let borrow = cell.borrow();
        let state = borrow.as_ref()?;
        let row: NSInteger = unsafe { msg0(state.table_view, sel(c"selectedRow")) };
        if row >= 0 && (row as usize) < state.blacklist.len() {
            Some(state.blacklist[row as usize].clone())
        } else {
            None
        }
    });
    if let Some(id) = selected_id {
        preferences::remove_blacklisted_app(&id);
        reload_blacklist_table();
    }
}

fn reload_blacklist_table() {
    SETTINGS.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else {
            return;
        };
        state.blacklist = preferences::blacklist();
        unsafe {
            let _: () = msg0(state.table_view, sel(c"reloadData"));
            let row: NSInteger = msg0(state.table_view, sel(c"selectedRow"));
            let _: () = msg1(
                state.remove_btn,
                sel(c"setEnabled:"),
                if row >= 0 { YES } else { NO },
            );
        }
    });
}

extern "C" fn table_num_rows(_this: Id, _cmd: Id, _table: Id) -> NSInteger {
    SETTINGS.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|s| s.blacklist.len() as NSInteger)
            .unwrap_or(0)
    })
}

extern "C" fn table_view_for_row(_this: Id, _cmd: Id, _table: Id, _col: Id, row: NSInteger) -> Id {
    let bundle_id = SETTINGS.with(|cell| {
        let borrow = cell.borrow();
        let state = borrow.as_ref()?;
        state.blacklist.get(row as usize).cloned()
    });
    let Some(bundle_id) = bundle_id else {
        return NIL;
    };
    unsafe {
        let cell_alloc: Id = msg0(cls(c"NSTableCellView"), sel(c"alloc"));
        let cell_view: Id = msg1(cell_alloc, sel(c"initWithFrame:"), NSRect::new(0.0, 0.0, 420.0, 40.0));
        let _: Id = msg0(cell_view, sel(c"autorelease"));

        let iv_alloc: Id = msg0(cls(c"NSImageView"), sel(c"alloc"));
        let iv: Id = msg1(iv_alloc, sel(c"initWithFrame:"), NSRect::new(6.0, 10.0, 20.0, 20.0));
        if let Some(icon) = appkit::app_icon_for_bundle_id(&bundle_id) {
            let _: () = msg1(icon, sel(c"setSize:"), NSSize { width: 20.0, height: 20.0 });
            let _: () = msg1(iv, sel(c"setImage:"), icon);
        } else {
            let sym: Id = msg2(
                cls(c"NSImage"),
                sel(c"imageWithSystemSymbolName:accessibilityDescription:"),
                nsstring("app.dashed"),
                NIL,
            );
            if !sym.is_null() {
                let _: () = msg1(iv, sel(c"setImage:"), sym);
            }
        }
        let _: () = msg1(cell_view, sel(c"addSubview:"), iv);
        release(iv);

        let name = appkit::app_display_name_for_bundle_id(&bundle_id)
            .unwrap_or_else(|| bundle_id.clone());
        add_label(cell_view, NSRect::new(34.0, 20.0, 380.0, 16.0), &name, 13.0, false, false);
        add_label(cell_view, NSRect::new(34.0, 4.0, 380.0, 14.0), &bundle_id, 11.0, false, true);
        cell_view
    }
}

extern "C" fn table_selection_changed(_this: Id, _cmd: Id, _notif: Id) {
    SETTINGS.with(|cell| {
        if let Some(state) = cell.borrow().as_ref() {
            unsafe {
                let row: NSInteger = msg0(state.table_view, sel(c"selectedRow"));
                let enabled: Bool = if row >= 0 { YES } else { NO };
                let _: () = msg1(state.remove_btn, sel(c"setEnabled:"), enabled);
            }
        }
    });
}
