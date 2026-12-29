use crate::macos::cf::{
    CFMachPortCreateRunLoopSource, CFMachPortRef, CFRelease, CFRunLoopAddSource, CFRunLoopGetMain,
    CFRunLoopRemoveSource, CFRunLoopSourceRef, kCFAllocatorDefault, kCFRunLoopCommonModes,
};
use crate::macos::cg::{
    CGEventFlags, CGEventGetFlags, CGEventGetIntegerValueField, CGEventMask, CGEventRef,
    CGEventTapCreate, CGEventTapEnable, CGEventTapProxy, K_CG_EVENT_FLAG_MASK_ALTERNATE,
    K_CG_EVENT_FLAG_MASK_COMMAND, K_CG_EVENT_FLAG_MASK_CONTROL, K_CG_EVENT_FLAG_MASK_SECONDARY_FN,
    K_CG_EVENT_FLAG_MASK_SHIFT, K_CG_EVENT_FLAGS_CHANGED, K_CG_EVENT_KEY_DOWN, K_CG_EVENT_KEY_UP,
    K_CG_EVENT_TAP_DISABLED_BY_TIMEOUT, K_CG_EVENT_TAP_DISABLED_BY_USER_INPUT,
    K_CG_EVENT_TAP_OPTION_DEFAULT, K_CG_HEAD_INSERT_EVENT_TAP, K_CG_KEYBOARD_EVENT_KEYCODE,
    K_CG_SESSION_EVENT_TAP,
};
use crate::macos::objc::dispatch_async_main;
use crate::services::logger;
use std::ffi::c_void;
use std::ptr;
use std::time::{Duration, Instant};

const K_VK_OPTION: i64 = 58;
const K_VK_RIGHT_OPTION: i64 = 61;
const TAP_WINDOW: Duration = Duration::from_millis(400);

struct TapState {
    event_tap: CFMachPortRef,
    on_tap: fn(),
    armed: bool,
    contaminated: bool,
    down_at: Option<Instant>,
}

pub struct HotkeyMonitor {
    event_tap: CFMachPortRef,
    run_loop_source: CFRunLoopSourceRef,
    state_ptr: *mut TapState,
}

impl HotkeyMonitor {
    pub fn start(on_tap: fn()) -> Result<Self, ()> {
        let mask: CGEventMask = (1u64 << K_CG_EVENT_FLAGS_CHANGED)
            | (1u64 << K_CG_EVENT_KEY_DOWN)
            | (1u64 << K_CG_EVENT_KEY_UP);

        let state = Box::new(TapState {
            event_tap: ptr::null_mut(),
            on_tap,
            armed: false,
            contaminated: false,
            down_at: None,
        });
        let state_ptr = Box::into_raw(state);

        let tap = unsafe {
            CGEventTapCreate(
                K_CG_SESSION_EVENT_TAP,
                K_CG_HEAD_INSERT_EVENT_TAP,
                K_CG_EVENT_TAP_OPTION_DEFAULT,
                mask,
                tap_callback,
                state_ptr as *mut c_void,
            )
        };

        if tap.is_null() {
            unsafe {
                drop(Box::from_raw(state_ptr));
            }
            return Err(());
        }

        unsafe {
            (*state_ptr).event_tap = tap;
            let source = CFMachPortCreateRunLoopSource(kCFAllocatorDefault, tap, 0);
            CFRunLoopAddSource(CFRunLoopGetMain(), source, kCFRunLoopCommonModes);
            CGEventTapEnable(tap, true);
            logger::info("HotkeyMonitor started");
            Ok(Self {
                event_tap: tap,
                run_loop_source: source,
                state_ptr,
            })
        }
    }

    pub fn stop(&mut self) {
        unsafe {
            if !self.event_tap.is_null() {
                CGEventTapEnable(self.event_tap, false);
            }
            if !self.run_loop_source.is_null() {
                CFRunLoopRemoveSource(
                    CFRunLoopGetMain(),
                    self.run_loop_source,
                    kCFRunLoopCommonModes,
                );
                CFRelease(self.run_loop_source);
                self.run_loop_source = ptr::null_mut();
            }
            if !self.event_tap.is_null() {
                CFRelease(self.event_tap);
                self.event_tap = ptr::null_mut();
            }
            if !self.state_ptr.is_null() {
                drop(Box::from_raw(self.state_ptr));
                self.state_ptr = ptr::null_mut();
            }
        }
    }
}

impl Drop for HotkeyMonitor {
    fn drop(&mut self) {
        self.stop();
    }
}

extern "C" fn tap_callback(
    _proxy: CGEventTapProxy,
    event_type: u32,
    event: CGEventRef,
    user_info: *mut c_void,
) -> CGEventRef {
    if user_info.is_null() {
        return event;
    }
    let state = unsafe { &mut *(user_info as *mut TapState) };
    match event_type {
        K_CG_EVENT_TAP_DISABLED_BY_TIMEOUT | K_CG_EVENT_TAP_DISABLED_BY_USER_INPUT => {
            if !state.event_tap.is_null() {
                unsafe {
                    CGEventTapEnable(state.event_tap, true);
                }
            }
        }
        K_CG_EVENT_FLAGS_CHANGED => handle_flags_changed(state, event),
        K_CG_EVENT_KEY_DOWN => {
            if state.armed {
                state.contaminated = true;
            }
        }
        _ => {}
    }
    event
}

fn handle_flags_changed(state: &mut TapState, event: CGEventRef) {
    let key_code = unsafe { CGEventGetIntegerValueField(event, K_CG_KEYBOARD_EVENT_KEYCODE) };
    let flags = unsafe { CGEventGetFlags(event) };
    let option_down = (flags & K_CG_EVENT_FLAG_MASK_ALTERNATE) != 0;
    let only_option = is_only_option(flags);
    let is_option_key = key_code == K_VK_OPTION || key_code == K_VK_RIGHT_OPTION;

    if is_option_key {
        if option_down {
            state.armed = true;
            state.contaminated = !only_option;
            state.down_at = Some(Instant::now());
        } else {
            let elapsed = state
                .down_at
                .map(|t| t.elapsed())
                .unwrap_or(Duration::from_secs(99));
            let should_fire = state.armed && !state.contaminated && elapsed < TAP_WINDOW;
            logger::info(&format!(
                "Option up: armed={} contaminated={} elapsed={:.3} fire={}",
                state.armed,
                state.contaminated,
                elapsed.as_secs_f64(),
                should_fire
            ));
            state.armed = false;
            state.contaminated = false;
            state.down_at = None;
            if should_fire {
                let cb = state.on_tap;
                dispatch_async_main(move || cb());
            }
        }
    } else if state.armed {
        state.contaminated = true;
    }
}

#[inline]
fn is_only_option(flags: CGEventFlags) -> bool {
    const DISALLOWED: CGEventFlags = K_CG_EVENT_FLAG_MASK_COMMAND
        | K_CG_EVENT_FLAG_MASK_SHIFT
        | K_CG_EVENT_FLAG_MASK_CONTROL
        | K_CG_EVENT_FLAG_MASK_SECONDARY_FN;
    (flags & DISALLOWED) == 0
}
