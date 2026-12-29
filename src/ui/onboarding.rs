use crate::macos::appkit;
use crate::macos::objc::{
    AutoreleasePool, CGFloat, Id, NIL, NO, NSRect, NSUInteger, YES, class_addMethod, cls, msg0,
    msg1, msg2, msg4, nsstring, objc_allocateClassPair, objc_registerClassPair, release, sel,
};
use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::OnceLock;

struct OnboardingState {
    window: Id,
    controller: Id,
    on_open_accessibility: fn(),
    on_recheck: fn(),
}

thread_local! {
    static ONBOARDING: RefCell<Option<OnboardingState>> = const { RefCell::new(None) };
}

fn controller_class() -> Id {
    static CLS: OnceLock<usize> = OnceLock::new();
    *CLS.get_or_init(|| unsafe {
        let superclass = cls(c"NSObject");
        let c = objc_allocateClassPair(superclass, c"LSOnboardingController".as_ptr(), 0);
        class_addMethod(c, sel(c"windowWillClose:"), window_will_close as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"openAccessibility:"), handle_open as *const c_void, c"v@:@".as_ptr());
        class_addMethod(c, sel(c"recheck:"), handle_recheck as *const c_void, c"v@:@".as_ptr());
        objc_registerClassPair(c);
        c as usize
    }) as Id
}

pub fn show(on_open_accessibility: fn(), on_recheck: fn()) {
    let _pool = AutoreleasePool::new();
    let existing = ONBOARDING.with(|c| c.borrow().as_ref().map(|s| s.window));
    if let Some(win) = existing {
        unsafe {
            let app = appkit::shared_application();
            let _: () = msg1(app, sel(c"activateIgnoringOtherApps:"), YES);
            let _: () = msg1(win, sel(c"makeKeyAndOrderFront:"), NIL);
        }
        return;
    }

    unsafe {
        let style: NSUInteger = 1 | 2;
        let w_alloc: Id = msg0(cls(c"NSWindow"), sel(c"alloc"));
        let window: Id = msg4(
            w_alloc,
            sel(c"initWithContentRect:styleMask:backing:defer:"),
            NSRect::new(0.0, 0.0, 480.0, 320.0),
            style,
            2 as NSUInteger,
            NO,
        );
        let _: () = msg1(window, sel(c"setTitle:"), nsstring("LanguageSwitcher"));
        let _: () = msg1(window, sel(c"setReleasedWhenClosed:"), NO);
        let _: () = msg0(window, sel(c"center"));

        let c_alloc: Id = msg0(controller_class(), sel(c"alloc"));
        let controller: Id = msg0(c_alloc, sel(c"init"));
        let _: () = msg1(window, sel(c"setDelegate:"), controller);

        let content: Id = msg0(window, sel(c"contentView"));

        let iv_alloc: Id = msg0(cls(c"NSImageView"), sel(c"alloc"));
        let iv: Id = msg1(iv_alloc, sel(c"initWithFrame:"), NSRect::new(20.0, 266.0, 32.0, 32.0));
        let sym: Id = msg2(
            cls(c"NSImage"),
            sel(c"imageWithSystemSymbolName:accessibilityDescription:"),
            nsstring("character.bubble"),
            NIL,
        );
        if !sym.is_null() {
            let _: () = msg1(iv, sel(c"setImage:"), sym);
        }
        let _: () = msg1(content, sel(c"addSubview:"), iv);
        release(iv);

        add_label(
            content,
            NSRect::new(60.0, 270.0, 400.0, 24.0),
            "LanguageSwitcher needs Accessibility access",
            16.0,
            true,
            false,
        );
        add_wrapping_label(
            content,
            NSRect::new(20.0, 224.0, 440.0, 36.0),
            "To detect the Option hotkey and replace text in other apps, macOS requires Accessibility permission.",
            12.5,
            true,
        );
        add_label(content, NSRect::new(20.0, 198.0, 440.0, 18.0), "Steps:", 13.0, true, false);
        add_wrapping_label(
            content,
            NSRect::new(20.0, 62.0, 440.0, 132.0),
            "1. Click \"Open Accessibility Settings\".\n2. Enable the LanguageSwitcher toggle in the list.\n3. If it's already enabled but the app still says \"not trusted\" (common after a rebuild), toggle it OFF and back ON — or remove it with the − button and re-add it.\n4. The app will pick up the permission automatically; you don't need to relaunch it.",
            12.0,
            false,
        );

        add_button(
            content,
            NSRect::new(172.0, 16.0, 90.0, 30.0),
            "Recheck",
            controller,
            sel(c"recheck:"),
            false,
        );
        add_button(
            content,
            NSRect::new(270.0, 16.0, 190.0, 30.0),
            "Open Accessibility Settings",
            controller,
            sel(c"openAccessibility:"),
            true,
        );

        ONBOARDING.with(|cell| {
            *cell.borrow_mut() = Some(OnboardingState {
                window,
                controller,
                on_open_accessibility,
                on_recheck,
            });
        });

        let app = appkit::shared_application();
        let _: () = msg1(app, sel(c"activateIgnoringOtherApps:"), YES);
        let _: () = msg1(window, sel(c"makeKeyAndOrderFront:"), NIL);
        let _: () = msg0(window, sel(c"orderFrontRegardless"));
    }
}

pub fn close() {
    let win = ONBOARDING.with(|c| c.borrow().as_ref().map(|s| s.window));
    if let Some(w) = win {
        unsafe {
            let _: () = msg0(w, sel(c"close"));
        }
    }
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

unsafe fn add_button(parent: Id, frame: NSRect, title: &str, target: Id, action: Id, default: bool) {
    let alloc: Id = unsafe { msg0(cls(c"NSButton"), sel(c"alloc")) };
    let btn: Id = unsafe { msg1(alloc, sel(c"initWithFrame:"), frame) };
    let _: () = unsafe { msg1(btn, sel(c"setBezelStyle:"), 1 as NSUInteger) };
    let _: () = unsafe { msg1(btn, sel(c"setTitle:"), nsstring(title)) };
    let _: () = unsafe { msg1(btn, sel(c"setTarget:"), target) };
    let _: () = unsafe { msg1(btn, sel(c"setAction:"), action) };
    if default {
        let _: () = unsafe { msg1(btn, sel(c"setKeyEquivalent:"), nsstring("\r")) };
    }
    let _: () = unsafe { msg1(parent, sel(c"addSubview:"), btn) };
    release(btn);
}

extern "C" fn window_will_close(_this: Id, _cmd: Id, _notif: Id) {
    ONBOARDING.with(|cell| {
        if let Some(state) = cell.borrow_mut().take() {
            release(state.window);
            release(state.controller);
        }
    });
}

extern "C" fn handle_open(_this: Id, _cmd: Id, _sender: Id) {
    let cb = ONBOARDING.with(|c| c.borrow().as_ref().map(|s| s.on_open_accessibility));
    if let Some(f) = cb {
        f();
    }
}

extern "C" fn handle_recheck(_this: Id, _cmd: Id, _sender: Id) {
    let cb = ONBOARDING.with(|c| c.borrow().as_ref().map(|s| s.on_recheck));
    if let Some(f) = cb {
        f();
    }
}
