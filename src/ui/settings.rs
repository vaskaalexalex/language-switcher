use crate::macos::appkit;
use crate::macos::objc::{
    AutoreleasePool, Bool, CGFloat, Id, NIL, NO, NSInteger, NSRect, NSSize, NSUInteger, YES,
    class_addMethod, cls, dispatch_after_main, msg0, msg1, msg2, msg4, nsstring,
    nsstring_to_string, objc_allocateClassPair, objc_registerClassPair, release, sel,
};
use crate::services::{app_version, diagnostics, preferences, updater};
use crate::services::preferences::{AutoReplaceRule, MenuBarStyle};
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
    hud_cb: Id,
    sound_switch_cb: Id,
    sound_typing_cb: Id,
    indicator_popup: Id,
    copy_logs_btn: Id,
    auto_switch_cb: Id,
    fix_caps_cb: Id,
    extra_hotkeys_cb: Id,
    clipboard_history_cb: Id,
    auto_replace_cb: Id,
    ar_table: Id,
    ar_trigger_field: Id,
    ar_repl_field: Id,
    ar_remove_btn: Id,
    ar_rules: Vec<AutoReplaceRule>,
    wr_table: Id,
    wr_word_field: Id,
    wr_remove_btn: Id,
    word_exceptions: Vec<String>,
    exc_table: Id,
    exc_remove_btn: Id,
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
        class_addMethod(c, sel(c"toggleShowHud:"), on_toggle_hud as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"toggleSoundSwitch:"), on_toggle_sound_switch as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"toggleSoundTyping:"), on_toggle_sound_typing as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"changeIndicator:"), on_change_indicator as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"toggleAutoSwitch:"), on_toggle_auto_switch as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"toggleFixCaps:"), on_toggle_fix_caps as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"toggleExtraHotkeys:"), on_toggle_extra_hotkeys as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"toggleClipboardHistory:"), on_toggle_clipboard_history as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"toggleAutoReplace:"), on_toggle_auto_replace as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"addAutoReplace:"), on_add_auto_replace as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"removeAutoReplace:"), on_remove_auto_replace as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"addWordRule:"), on_add_word_rule as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"removeWordRule:"), on_remove_word_rule as *const c_void, c"v@:@".as_ptr());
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
        let rect = NSRect::new(0.0, 0.0, 580.0, 460.0);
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
        let tab_view: Id = msg1(tv_alloc, sel(c"initWithFrame:"), NSRect::new(14.0, 14.0, 552.0, 432.0));

        let general_view = make_view(NSRect::new(0.0, 0.0, 536.0, 390.0));
        let enabled_cb = add_checkbox(
            general_view,
            NSRect::new(16.0, 356.0, 500.0, 22.0),
            "Enable LanguageSwitcher",
            preferences::is_enabled(),
            controller,
            sel(c"toggleEnabled:"),
        );
        let login_cb = add_checkbox(
            general_view,
            NSRect::new(16.0, 330.0, 500.0, 22.0),
            "Launch at login",
            preferences::launch_at_login(),
            controller,
            sel(c"toggleLaunchAtLogin:"),
        );
        let layout_cb = add_checkbox(
            general_view,
            NSRect::new(16.0, 304.0, 500.0, 22.0),
            "Switch keyboard layout after conversion",
            preferences::switch_keyboard_layout(),
            controller,
            sel(c"toggleSwitchLayout:"),
        );

        add_separator(general_view, NSRect::new(16.0, 290.0, 504.0, 1.0));
        add_label(general_view, NSRect::new(16.0, 260.0, 170.0, 20.0), "Menu bar indicator:", 12.5, false, false);
        let indicator_popup = add_popup(
            general_view,
            NSRect::new(190.0, 256.0, 200.0, 26.0),
            &["Icon (⇄) — Default", "Text (EN / RU)", "Flag (🇺🇸 / 🇷🇺)"],
            preferences::menu_bar_style().to_index(),
            controller,
            sel(c"changeIndicator:"),
        );
        let hud_cb = add_checkbox(
            general_view,
            NSRect::new(16.0, 226.0, 500.0, 22.0),
            "Show floating switch HUD",
            preferences::show_switch_hud(),
            controller,
            sel(c"toggleShowHud:"),
        );
        let sound_switch_cb = add_checkbox(
            general_view,
            NSRect::new(16.0, 200.0, 240.0, 22.0),
            "Sound on layout switch",
            preferences::sound_on_switch(),
            controller,
            sel(c"toggleSoundSwitch:"),
        );
        let sound_typing_cb = add_checkbox(
            general_view,
            NSRect::new(266.0, 200.0, 250.0, 22.0),
            "Sound on typing (per language)",
            preferences::sound_on_typing(),
            controller,
            sel(c"toggleSoundTyping:"),
        );

        add_separator(general_view, NSRect::new(16.0, 186.0, 504.0, 1.0));
        let ver_text = format!("Version {}", app_version::display_string());
        add_label(general_view, NSRect::new(16.0, 152.0, 260.0, 20.0), &ver_text, 12.5, false, true);
        add_button(
            general_view,
            NSRect::new(350.0, 148.0, 170.0, 28.0),
            "Check for Updates…",
            controller,
            sel(c"checkUpdates:"),
        );

        add_separator(general_view, NSRect::new(16.0, 134.0, 504.0, 1.0));
        add_label(general_view, NSRect::new(16.0, 110.0, 500.0, 18.0), "Diagnostics", 13.0, true, false);
        add_wrapping_label(
            general_view,
            NSRect::new(16.0, 68.0, 504.0, 38.0),
            "If a conversion misbehaves, copy the logs (last 5 conversions) and send them to the developer. Logs stay strictly local.",
            11.5,
            true,
        );
        let copy_logs_btn = add_button(
            general_view,
            NSRect::new(16.0, 24.0, 196.0, 28.0),
            "Copy Logs for Bug Report",
            controller,
            sel(c"copyLogs:"),
        );
        add_button(
            general_view,
            NSRect::new(220.0, 24.0, 160.0, 28.0),
            "Reveal Log in Finder",
            controller,
            sel(c"revealLog:"),
        );
        add_button(
            general_view,
            NSRect::new(388.0, 24.0, 100.0, 28.0),
            "Clear Log",
            controller,
            sel(c"clearLog:"),
        );
        add_tab(tab_view, "general", "General", general_view);
        release(general_view);

        let punto_view = make_view(NSRect::new(0.0, 0.0, 536.0, 390.0));
        add_wrapping_label(
            punto_view,
            NSRect::new(16.0, 344.0, 504.0, 34.0),
            "All Punto Switcher features are OFF by default so manual Option-tap mode stays unchanged until you opt in.",
            12.0,
            true,
        );
        let auto_switch_cb = add_checkbox(
            punto_view,
            NSRect::new(16.0, 314.0, 504.0, 22.0),
            "Auto-switch wrong keyboard layout while typing (Esc within 3s reverts)",
            preferences::auto_switch(),
            controller,
            sel(c"toggleAutoSwitch:"),
        );
        let fix_caps_cb = add_checkbox(
            punto_view,
            NSRect::new(16.0, 286.0, 504.0, 22.0),
            "Auto-fix accidental Caps Lock (пРИВЕТ / ПРивет → Привет)",
            preferences::fix_caps_lock(),
            controller,
            sel(c"toggleFixCaps:"),
        );
        let extra_hotkeys_cb = add_checkbox(
            punto_view,
            NSRect::new(16.0, 258.0, 504.0, 22.0),
            "Enable extra global hotkeys (⌃⌥L / ⌃⌥R / ⌃⌥T / ⌃⌥C)",
            preferences::extra_hotkeys(),
            controller,
            sel(c"toggleExtraHotkeys:"),
        );
        let clipboard_history_cb = add_checkbox(
            punto_view,
            NSRect::new(16.0, 230.0, 504.0, 22.0),
            "Keep in-memory Clipboard History in menu bar (last 20 items, skips blacklisted apps)",
            preferences::clipboard_history(),
            controller,
            sel(c"toggleClipboardHistory:"),
        );

        add_separator(punto_view, NSRect::new(16.0, 212.0, 504.0, 1.0));
        add_label(punto_view, NSRect::new(16.0, 186.0, 504.0, 18.0), "Hotkeys & Modes", 13.0, true, false);
        add_wrapping_label(
            punto_view,
            NSRect::new(16.0, 34.0, 504.0, 146.0),
            "• Option (⌥) tap — convert last word or selection (always active).\n• ⌃⌥L — convert entire current line (or selection).\n• ⌃⌥R — invert case / fix Caps Lock (пРИВЕТ → Привет, HELLO ↔ hello).\n• ⌃⌥T — transliterate (привет ⇄ privet).\n• ⌃⌥C — convert text currently in the clipboard.\n• Esc (within 3s of auto-switch) — revert word & ignore it for this session.\n\nAll conversion actions are also available anytime from Menu Bar → Convert More.",
            12.0,
            false,
        );
        add_tab(tab_view, "punto", "Punto", punto_view);
        release(punto_view);

        let ar_view = make_view(NSRect::new(0.0, 0.0, 536.0, 390.0));
        let auto_replace_cb = add_checkbox(
            ar_view,
            NSRect::new(16.0, 356.0, 504.0, 22.0),
            "Enable Auto-Replace snippets on Space / Enter / Tab",
            preferences::auto_replace(),
            controller,
            sel(c"toggleAutoReplace:"),
        );
        let ar_table = add_table(ar_view, NSRect::new(16.0, 96.0, 504.0, 250.0), "auto_replace", 28.0, controller);
        add_label(ar_view, NSRect::new(16.0, 68.0, 130.0, 16.0), "Trigger:", 11.5, false, true);
        add_label(ar_view, NSRect::new(154.0, 68.0, 240.0, 16.0), "Replacement:", 11.5, false, true);
        let ar_trigger_field = add_input(ar_view, NSRect::new(16.0, 42.0, 130.0, 24.0), "e.g. спс");
        let ar_repl_field = add_input(ar_view, NSRect::new(154.0, 42.0, 260.0, 24.0), "e.g. Спасибо!");
        add_button(ar_view, NSRect::new(422.0, 40.0, 98.0, 28.0), "Add", controller, sel(c"addAutoReplace:"));
        let ar_remove_btn = add_button(ar_view, NSRect::new(16.0, 8.0, 110.0, 28.0), "Remove", controller, sel(c"removeAutoReplace:"));
        let _: () = msg1(ar_remove_btn, sel(c"setEnabled:"), NO);
        add_tab(tab_view, "autoreplace", "Auto-Replace", ar_view);
        release(ar_view);

        let wr_view = make_view(NSRect::new(0.0, 0.0, 536.0, 390.0));
        add_label(
            wr_view,
            NSRect::new(16.0, 358.0, 504.0, 18.0),
            "Words listed here will never be auto-switched when Auto-Switch is enabled.",
            12.0,
            false,
            true,
        );
        let wr_table = add_table(wr_view, NSRect::new(16.0, 96.0, 504.0, 252.0), "word_rules", 26.0, controller);
        let wr_word_field = add_input(wr_view, NSRect::new(16.0, 52.0, 398.0, 24.0), "Add word to ignore (e.g. zxc, nvim)");
        add_button(wr_view, NSRect::new(422.0, 50.0, 98.0, 28.0), "Add", controller, sel(c"addWordRule:"));
        let wr_remove_btn = add_button(wr_view, NSRect::new(16.0, 12.0, 110.0, 28.0), "Remove", controller, sel(c"removeWordRule:"));
        let _: () = msg1(wr_remove_btn, sel(c"setEnabled:"), NO);
        add_tab(tab_view, "wordrules", "Word Rules", wr_view);
        release(wr_view);

        let exc_view = make_view(NSRect::new(0.0, 0.0, 536.0, 390.0));
        add_label(
            exc_view,
            NSRect::new(16.0, 358.0, 504.0, 18.0),
            "LanguageSwitcher will be disabled when these apps are frontmost.",
            12.0,
            false,
            true,
        );
        let exc_table = add_table(exc_view, NSRect::new(16.0, 56.0, 504.0, 292.0), "exceptions", 40.0, controller);
        add_button(exc_view, NSRect::new(16.0, 14.0, 110.0, 28.0), "Add App…", controller, sel(c"addApp:"));
        let exc_remove_btn = add_button(exc_view, NSRect::new(134.0, 14.0, 96.0, 28.0), "Remove", controller, sel(c"removeApp:"));
        let _: () = msg1(exc_remove_btn, sel(c"setEnabled:"), NO);
        add_tab(tab_view, "exceptions", "Exceptions", exc_view);
        release(exc_view);

        let _: () = msg1(content, sel(c"addSubview:"), tab_view);
        release(tab_view);

        let blacklist = preferences::blacklist();
        let word_exceptions = preferences::word_exceptions();
        let ar_rules = preferences::auto_replace_rules();

        SETTINGS.with(|cell| {
            *cell.borrow_mut() = Some(SettingsWindowState {
                window,
                controller,
                enabled_cb,
                login_cb,
                layout_cb,
                hud_cb,
                sound_switch_cb,
                sound_typing_cb,
                indicator_popup,
                copy_logs_btn,
                auto_switch_cb,
                fix_caps_cb,
                extra_hotkeys_cb,
                clipboard_history_cb,
                auto_replace_cb,
                ar_table,
                ar_trigger_field,
                ar_repl_field,
                ar_remove_btn,
                ar_rules,
                wr_table,
                wr_word_field,
                wr_remove_btn,
                word_exceptions,
                exc_table,
                exc_remove_btn,
                blacklist,
            });
        });

        let _: () = msg0(ar_table, sel(c"reloadData"));
        let _: () = msg0(wr_table, sel(c"reloadData"));
        let _: () = msg0(exc_table, sel(c"reloadData"));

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
        state.word_exceptions = preferences::word_exceptions();
        state.ar_rules = preferences::auto_replace_rules();
        unsafe {
            set_check(state.enabled_cb, preferences::is_enabled());
            set_check(state.login_cb, preferences::launch_at_login());
            set_check(state.layout_cb, preferences::switch_keyboard_layout());
            set_check(state.hud_cb, preferences::show_switch_hud());
            set_check(state.sound_switch_cb, preferences::sound_on_switch());
            set_check(state.sound_typing_cb, preferences::sound_on_typing());
            let _: () = msg1(
                state.indicator_popup,
                sel(c"selectItemAtIndex:"),
                preferences::menu_bar_style().to_index(),
            );
            set_check(state.auto_switch_cb, preferences::auto_switch());
            set_check(state.fix_caps_cb, preferences::fix_caps_lock());
            set_check(state.extra_hotkeys_cb, preferences::extra_hotkeys());
            set_check(state.clipboard_history_cb, preferences::clipboard_history());
            set_check(state.auto_replace_cb, preferences::auto_replace());
            let _: () = msg0(state.ar_table, sel(c"reloadData"));
            let _: () = msg0(state.wr_table, sel(c"reloadData"));
            let _: () = msg0(state.exc_table, sel(c"reloadData"));
        }
    });
}

unsafe fn set_check(btn: Id, checked: bool) {
    let _: () = unsafe {
        msg1(
            btn,
            sel(c"setState:"),
            if checked { 1 as NSInteger } else { 0 as NSInteger },
        )
    };
}

unsafe fn make_view(frame: NSRect) -> Id {
    let alloc: Id = unsafe { msg0(cls(c"NSView"), sel(c"alloc")) };
    unsafe { msg1(alloc, sel(c"initWithFrame:"), frame) }
}

unsafe fn add_tab(tab_view: Id, id: &str, label: &str, view: Id) {
    let alloc: Id = unsafe { msg0(cls(c"NSTabViewItem"), sel(c"alloc")) };
    let item: Id = unsafe { msg1(alloc, sel(c"initWithIdentifier:"), nsstring(id)) };
    let _: () = unsafe { msg1(item, sel(c"setLabel:"), nsstring(label)) };
    let _: () = unsafe { msg1(item, sel(c"setView:"), view) };
    let _: () = unsafe { msg1(tab_view, sel(c"addTabViewItem:"), item) };
    release(item);
}

unsafe fn add_table(
    parent: Id,
    frame: NSRect,
    id: &str,
    row_height: CGFloat,
    controller: Id,
) -> Id {
    let scroll_alloc: Id = unsafe { msg0(cls(c"NSScrollView"), sel(c"alloc")) };
    let scroll: Id = unsafe { msg1(scroll_alloc, sel(c"initWithFrame:"), frame) };
    let _: () = unsafe { msg1(scroll, sel(c"setHasVerticalScroller:"), YES) };
    let _: () = unsafe { msg1(scroll, sel(c"setBorderType:"), 2 as NSUInteger) };

    let tbl_alloc: Id = unsafe { msg0(cls(c"NSTableView"), sel(c"alloc")) };
    let table: Id = unsafe {
        msg1(
            tbl_alloc,
            sel(c"initWithFrame:"),
            NSRect::new(0.0, 0.0, frame.size.width - 2.0, frame.size.height - 2.0),
        )
    };
    let _: () = unsafe { msg1(table, sel(c"setIdentifier:"), nsstring(id)) };
    let col_alloc: Id = unsafe { msg0(cls(c"NSTableColumn"), sel(c"alloc")) };
    let col: Id = unsafe { msg1(col_alloc, sel(c"initWithIdentifier:"), nsstring(id)) };
    let _: () = unsafe { msg1(col, sel(c"setWidth:"), frame.size.width - 20.0) };
    let _: () = unsafe { msg1(table, sel(c"addTableColumn:"), col) };
    release(col);
    let _: () = unsafe { msg1(table, sel(c"setHeaderView:"), NIL) };
    let _: () = unsafe { msg1(table, sel(c"setRowHeight:"), row_height) };
    let _: () = unsafe { msg1(table, sel(c"setDataSource:"), controller) };
    let _: () = unsafe { msg1(table, sel(c"setDelegate:"), controller) };
    let _: () = unsafe { msg1(scroll, sel(c"setDocumentView:"), table) };
    let _: () = unsafe { msg1(parent, sel(c"addSubview:"), scroll) };
    release(scroll);
    table
}

unsafe fn add_input(parent: Id, frame: NSRect, placeholder: &str) -> Id {
    let alloc: Id = unsafe { msg0(cls(c"NSTextField"), sel(c"alloc")) };
    let field: Id = unsafe { msg1(alloc, sel(c"initWithFrame:"), frame) };
    let _: () = unsafe { msg1(field, sel(c"setPlaceholderString:"), nsstring(placeholder)) };
    let _: () = unsafe { msg1(parent, sel(c"addSubview:"), field) };
    release(field);
    field
}

unsafe fn add_popup(
    parent: Id,
    frame: NSRect,
    titles: &[&str],
    selected_idx: NSInteger,
    target: Id,
    action: Id,
) -> Id {
    let alloc: Id = unsafe { msg0(cls(c"NSPopUpButton"), sel(c"alloc")) };
    let popup: Id = unsafe { msg2(alloc, sel(c"initWithFrame:pullsDown:"), frame, NO) };
    for title in titles {
        let _: () = unsafe { msg1(popup, sel(c"addItemWithTitle:"), nsstring(title)) };
    }
    let _: () = unsafe { msg1(popup, sel(c"selectItemAtIndex:"), selected_idx) };
    let _: () = unsafe { msg1(popup, sel(c"setTarget:"), target) };
    let _: () = unsafe { msg1(popup, sel(c"setAction:"), action) };
    let _: () = unsafe { msg1(parent, sel(c"addSubview:"), popup) };
    release(popup);
    popup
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
            release(state.ar_table);
            release(state.wr_table);
            release(state.exc_table);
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

extern "C" fn on_toggle_hud(_this: Id, _cmd: Id, sender: Id) {
    let st: NSInteger = unsafe { msg0(sender, sel(c"state")) };
    preferences::set_show_switch_hud(st != 0);
}

extern "C" fn on_toggle_sound_switch(_this: Id, _cmd: Id, sender: Id) {
    let st: NSInteger = unsafe { msg0(sender, sel(c"state")) };
    preferences::set_sound_on_switch(st != 0);
}

extern "C" fn on_toggle_sound_typing(_this: Id, _cmd: Id, sender: Id) {
    let st: NSInteger = unsafe { msg0(sender, sel(c"state")) };
    preferences::set_sound_on_typing(st != 0);
}

extern "C" fn on_change_indicator(_this: Id, _cmd: Id, sender: Id) {
    let idx: NSInteger = unsafe { msg0(sender, sel(c"indexOfSelectedItem")) };
    preferences::set_menu_bar_style(MenuBarStyle::from_index(idx));
    status_item::update_indicator();
}

extern "C" fn on_toggle_auto_switch(_this: Id, _cmd: Id, sender: Id) {
    let st: NSInteger = unsafe { msg0(sender, sel(c"state")) };
    preferences::set_auto_switch(st != 0);
    status_item::refresh();
}

extern "C" fn on_toggle_fix_caps(_this: Id, _cmd: Id, sender: Id) {
    let st: NSInteger = unsafe { msg0(sender, sel(c"state")) };
    preferences::set_fix_caps_lock(st != 0);
}

extern "C" fn on_toggle_extra_hotkeys(_this: Id, _cmd: Id, sender: Id) {
    let st: NSInteger = unsafe { msg0(sender, sel(c"state")) };
    preferences::set_extra_hotkeys(st != 0);
}

extern "C" fn on_toggle_clipboard_history(_this: Id, _cmd: Id, sender: Id) {
    let st: NSInteger = unsafe { msg0(sender, sel(c"state")) };
    preferences::set_clipboard_history(st != 0);
    crate::app::sync_clipboard_timer();
    status_item::refresh();
}

extern "C" fn on_toggle_auto_replace(_this: Id, _cmd: Id, sender: Id) {
    let st: NSInteger = unsafe { msg0(sender, sel(c"state")) };
    preferences::set_auto_replace(st != 0);
}

extern "C" fn on_add_auto_replace(_this: Id, _cmd: Id, _sender: Id) {
    let pair = SETTINGS.with(|cell| {
        let borrow = cell.borrow();
        let state = borrow.as_ref()?;
        unsafe {
            let t_id: Id = msg0(state.ar_trigger_field, sel(c"stringValue"));
            let r_id: Id = msg0(state.ar_repl_field, sel(c"stringValue"));
            let t = nsstring_to_string(t_id).unwrap_or_default();
            let r = nsstring_to_string(r_id).unwrap_or_default();
            if !t.trim().is_empty() && !r.trim().is_empty() {
                let _: () = msg1(state.ar_trigger_field, sel(c"setStringValue:"), nsstring(""));
                let _: () = msg1(state.ar_repl_field, sel(c"setStringValue:"), nsstring(""));
                Some((t, r))
            } else {
                None
            }
        }
    });
    if let Some((t, r)) = pair {
        preferences::add_auto_replace_rule(&t, &r);
        reload_all_tables();
    }
}

extern "C" fn on_remove_auto_replace(_this: Id, _cmd: Id, _sender: Id) {
    let row = SETTINGS.with(|cell| {
        let borrow = cell.borrow();
        let state = borrow.as_ref()?;
        let r: NSInteger = unsafe { msg0(state.ar_table, sel(c"selectedRow")) };
        (r >= 0).then_some(r as usize)
    });
    if let Some(idx) = row {
        preferences::remove_auto_replace_rule(idx);
        reload_all_tables();
    }
}

extern "C" fn on_add_word_rule(_this: Id, _cmd: Id, _sender: Id) {
    let word = SETTINGS.with(|cell| {
        let borrow = cell.borrow();
        let state = borrow.as_ref()?;
        unsafe {
            let w_id: Id = msg0(state.wr_word_field, sel(c"stringValue"));
            let w = nsstring_to_string(w_id).unwrap_or_default();
            if !w.trim().is_empty() {
                let _: () = msg1(state.wr_word_field, sel(c"setStringValue:"), nsstring(""));
                Some(w)
            } else {
                None
            }
        }
    });
    if let Some(w) = word {
        preferences::add_word_exception(&w);
        reload_all_tables();
    }
}

extern "C" fn on_remove_word_rule(_this: Id, _cmd: Id, _sender: Id) {
    let word = SETTINGS.with(|cell| {
        let borrow = cell.borrow();
        let state = borrow.as_ref()?;
        let r: NSInteger = unsafe { msg0(state.wr_table, sel(c"selectedRow")) };
        if r >= 0 && (r as usize) < state.word_exceptions.len() {
            Some(state.word_exceptions[r as usize].clone())
        } else {
            None
        }
    });
    if let Some(w) = word {
        preferences::remove_word_exception(&w);
        reload_all_tables();
    }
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
        reload_all_tables();
    }
}

extern "C" fn on_remove_app(_this: Id, _cmd: Id, _sender: Id) {
    let selected_id = SETTINGS.with(|cell| {
        let borrow = cell.borrow();
        let state = borrow.as_ref()?;
        let row: NSInteger = unsafe { msg0(state.exc_table, sel(c"selectedRow")) };
        if row >= 0 && (row as usize) < state.blacklist.len() {
            Some(state.blacklist[row as usize].clone())
        } else {
            None
        }
    });
    if let Some(id) = selected_id {
        preferences::remove_blacklisted_app(&id);
        reload_all_tables();
    }
}

fn reload_all_tables() {
    SETTINGS.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else {
            return;
        };
        state.blacklist = preferences::blacklist();
        state.word_exceptions = preferences::word_exceptions();
        state.ar_rules = preferences::auto_replace_rules();
        unsafe {
            let _: () = msg0(state.ar_table, sel(c"reloadData"));
            let _: () = msg0(state.wr_table, sel(c"reloadData"));
            let _: () = msg0(state.exc_table, sel(c"reloadData"));
            update_remove_buttons(state);
        }
    });
}

unsafe fn update_remove_buttons(state: &SettingsWindowState) {
    let r1: NSInteger = unsafe { msg0(state.ar_table, sel(c"selectedRow")) };
    let r2: NSInteger = unsafe { msg0(state.wr_table, sel(c"selectedRow")) };
    let r3: NSInteger = unsafe { msg0(state.exc_table, sel(c"selectedRow")) };
    let _: () = unsafe { msg1(state.ar_remove_btn, sel(c"setEnabled:"), if r1 >= 0 { YES } else { NO }) };
    let _: () = unsafe { msg1(state.wr_remove_btn, sel(c"setEnabled:"), if r2 >= 0 { YES } else { NO }) };
    let _: () = unsafe { msg1(state.exc_remove_btn, sel(c"setEnabled:"), if r3 >= 0 { YES } else { NO }) };
}

extern "C" fn table_num_rows(_this: Id, _cmd: Id, table: Id) -> NSInteger {
    SETTINGS.with(|cell| {
        let borrow = cell.borrow();
        let Some(state) = borrow.as_ref() else {
            return 0;
        };
        if table == state.ar_table {
            state.ar_rules.len() as NSInteger
        } else if table == state.wr_table {
            state.word_exceptions.len() as NSInteger
        } else if table == state.exc_table {
            state.blacklist.len() as NSInteger
        } else {
            0
        }
    })
}

extern "C" fn table_view_for_row(_this: Id, _cmd: Id, table: Id, _col: Id, row: NSInteger) -> Id {
    let idx = row as usize;
    enum RowKind {
        AutoReplace(AutoReplaceRule),
        WordRule(String),
        Exception(String),
    }

    let kind = SETTINGS.with(|cell| {
        let borrow = cell.borrow();
        let state = borrow.as_ref()?;
        if table == state.ar_table {
            state.ar_rules.get(idx).cloned().map(RowKind::AutoReplace)
        } else if table == state.wr_table {
            state.word_exceptions.get(idx).cloned().map(RowKind::WordRule)
        } else if table == state.exc_table {
            state.blacklist.get(idx).cloned().map(RowKind::Exception)
        } else {
            None
        }
    });

    let Some(kind) = kind else {
        return NIL;
    };

    unsafe {
        match kind {
            RowKind::AutoReplace(rule) => {
                let cell_alloc: Id = msg0(cls(c"NSTableCellView"), sel(c"alloc"));
                let cell_view: Id =
                    msg1(cell_alloc, sel(c"initWithFrame:"), NSRect::new(0.0, 0.0, 480.0, 28.0));
                let _: Id = msg0(cell_view, sel(c"autorelease"));
                let text = format!("{}  →  {}", rule.trigger, rule.replacement);
                add_label(cell_view, NSRect::new(8.0, 6.0, 464.0, 16.0), &text, 12.5, false, false);
                cell_view
            }
            RowKind::WordRule(word) => {
                let cell_alloc: Id = msg0(cls(c"NSTableCellView"), sel(c"alloc"));
                let cell_view: Id =
                    msg1(cell_alloc, sel(c"initWithFrame:"), NSRect::new(0.0, 0.0, 480.0, 26.0));
                let _: Id = msg0(cell_view, sel(c"autorelease"));
                add_label(cell_view, NSRect::new(8.0, 5.0, 464.0, 16.0), &word, 12.5, false, false);
                cell_view
            }
            RowKind::Exception(bundle_id) => {
                let cell_alloc: Id = msg0(cls(c"NSTableCellView"), sel(c"alloc"));
                let cell_view: Id =
                    msg1(cell_alloc, sel(c"initWithFrame:"), NSRect::new(0.0, 0.0, 480.0, 40.0));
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
                add_label(cell_view, NSRect::new(34.0, 20.0, 430.0, 16.0), &name, 13.0, false, false);
                add_label(cell_view, NSRect::new(34.0, 4.0, 430.0, 14.0), &bundle_id, 11.0, false, true);
                cell_view
            }
        }
    }
}

extern "C" fn table_selection_changed(_this: Id, _cmd: Id, _notif: Id) {
    SETTINGS.with(|cell| {
        if let Some(state) = cell.borrow().as_ref() {
            unsafe {
                let _: Bool = YES;
                update_remove_buttons(state);
            }
        }
    });
}
