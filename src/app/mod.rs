use crate::hotkey::HotkeyMonitor;
use crate::macos::{appkit, ax};
use crate::macos::objc::{
    AutoreleasePool, Id, NIL, YES, class_addMethod, cls, msg0, msg1, msg5, objc_allocateClassPair,
    objc_registerClassPair, retain, sel,
};
use crate::services::{installer, logger, preferences};
use crate::text::replacer;
use crate::ui::{onboarding, settings, status_item};
use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::OnceLock;

struct AppState {
    hotkey_monitor: Option<HotkeyMonitor>,
    permission_timer: Id,
    delegate: Id,
}

thread_local! {
    static APP_STATE: RefCell<AppState> = const {
        RefCell::new(AppState {
            hotkey_monitor: None,
            permission_timer: NIL,
            delegate: NIL,
        })
    };
}

fn delegate_class() -> Id {
    static CLS: OnceLock<usize> = OnceLock::new();
    *CLS.get_or_init(|| unsafe {
        let superclass = cls(c"NSObject");
        let c = objc_allocateClassPair(superclass, c"LSAppDelegate".as_ptr(), 0);
        class_addMethod(
            c,
            sel(c"applicationDidFinishLaunching:"),
            did_finish_launching as *const c_void,
            c"v@:@".as_ptr(),
        );
        class_addMethod(
            c,
            sel(c"applicationWillTerminate:"),
            will_terminate as *const c_void,
            c"v@:@".as_ptr(),
        );
        class_addMethod(
            c,
            sel(c"pollPermissionTimer:"),
            poll_permission_timer as *const c_void,
            c"v@:@".as_ptr(),
        );
        objc_registerClassPair(c);
        c as usize
    }) as Id
}

pub fn run() {
    let _pool = AutoreleasePool::new();
    unsafe {
        let app = appkit::shared_application();
        let d_alloc: Id = msg0(delegate_class(), sel(c"alloc"));
        let delegate: Id = msg0(d_alloc, sel(c"init"));
        APP_STATE.with(|s| {
            s.borrow_mut().delegate = delegate;
        });
        let _: () = msg1(app, sel(c"setDelegate:"), delegate);
        let _: () = msg0(app, sel(c"run"));
    }
}

extern "C" fn did_finish_launching(_this: Id, _cmd: Id, _notif: Id) {
    logger::info(&format!(
        "=== LanguageSwitcher launching (pid={}) ===",
        std::process::id()
    ));
    logger::trim_if_needed();
    appkit::set_activation_policy_accessory();

    installer::perform_post_install_housekeeping();
    preferences::seed_defaults_if_needed();

    status_item::install(status_item::StatusCallbacks {
        on_convert: perform_conversion,
        on_open_settings: settings::open,
        on_open_accessibility: open_accessibility_settings,
        on_quit: appkit::terminate_app,
        is_running: is_hotkey_running,
    });

    if !try_start_hotkey_monitoring() {
        let _ = ax::is_trusted(true);
        preferences::set_has_launched_before(true);
        onboarding::show(open_accessibility_settings, recheck_permission);
        start_permission_polling();
    } else {
        preferences::set_has_launched_before(true);
    }
}

extern "C" fn will_terminate(_this: Id, _cmd: Id, _notif: Id) {
    stop_permission_polling();
    APP_STATE.with(|s| {
        if let Some(mut m) = s.borrow_mut().hotkey_monitor.take() {
            m.stop();
        }
    });
}

extern "C" fn poll_permission_timer(_this: Id, _cmd: Id, _timer: Id) {
    if try_start_hotkey_monitoring() {
        stop_permission_polling();
        onboarding::close();
    }
}

fn is_hotkey_running() -> bool {
    APP_STATE.with(|s| s.borrow().hotkey_monitor.is_some())
}

fn try_start_hotkey_monitoring() -> bool {
    if is_hotkey_running() {
        return true;
    }
    match HotkeyMonitor::start(perform_conversion) {
        Ok(monitor) => {
            APP_STATE.with(|s| {
                s.borrow_mut().hotkey_monitor = Some(monitor);
            });
            status_item::refresh();
            logger::info("Event tap created — Accessibility is granted");
            true
        }
        Err(()) => {
            logger::info("Event tap creation failed — permission missing");
            false
        }
    }
}

fn start_permission_polling() {
    stop_permission_polling();
    let delegate = APP_STATE.with(|s| s.borrow().delegate);
    if delegate.is_null() {
        return;
    }
    unsafe {
        let timer: Id = msg5(
            cls(c"NSTimer"),
            sel(c"scheduledTimerWithTimeInterval:target:selector:userInfo:repeats:"),
            1.5_f64,
            delegate,
            sel(c"pollPermissionTimer:"),
            NIL,
            YES,
        );
        APP_STATE.with(|s| {
            s.borrow_mut().permission_timer = retain(timer);
        });
    }
}

fn stop_permission_polling() {
    let timer = APP_STATE.with(|s| {
        let mut st = s.borrow_mut();
        let t = st.permission_timer;
        st.permission_timer = NIL;
        t
    });
    if !timer.is_null() {
        unsafe {
            let _: () = msg0(timer, sel(c"invalidate"));
            crate::macos::objc::release(timer);
        }
    }
}

fn recheck_permission() {
    logger::info("Manual recheck requested");
    if try_start_hotkey_monitoring() {
        stop_permission_polling();
        onboarding::close();
    }
}

fn open_accessibility_settings() {
    appkit::open_url("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility");
}

fn perform_conversion() {
    if !preferences::is_enabled() {
        logger::info("Disabled, ignoring");
        return;
    }

    let frontmost = appkit::frontmost_app_info();
    if let Some(ref bundle_id) = frontmost.bundle_id
        && preferences::is_blacklisted(bundle_id)
    {
        logger::info(&format!("Blacklisted app {bundle_id}, ignoring"));
        return;
    }

    replacer::convert_current_text_or_last_word(frontmost);
}
