use crate::macos::cf::{
    CFMachPortCreateRunLoopSource, CFMachPortRef, CFRelease, CFRunLoopAddSource, CFRunLoopGetMain,
    CFRunLoopRemoveSource, CFRunLoopSourceRef, kCFAllocatorDefault, kCFRunLoopCommonModes,
};
use crate::macos::cg::{
    CGEventFlags, CGEventGetFlags, CGEventGetIntegerValueField, CGEventKeyboardGetUnicodeString,
    CGEventMask, CGEventRef, CGEventTapCreate, CGEventTapEnable, CGEventTapProxy,
    K_CG_EVENT_FLAG_MASK_ALTERNATE, K_CG_EVENT_FLAG_MASK_COMMAND, K_CG_EVENT_FLAG_MASK_CONTROL,
    K_CG_EVENT_FLAG_MASK_SECONDARY_FN, K_CG_EVENT_FLAG_MASK_SHIFT, K_CG_EVENT_FLAGS_CHANGED,
    K_CG_EVENT_KEY_DOWN, K_CG_EVENT_KEY_UP, K_CG_EVENT_LEFT_MOUSE_DOWN,
    K_CG_EVENT_RIGHT_MOUSE_DOWN, K_CG_EVENT_SOURCE_USER_DATA, K_CG_EVENT_TAP_DISABLED_BY_TIMEOUT,
    K_CG_EVENT_TAP_DISABLED_BY_USER_INPUT, K_CG_EVENT_TAP_OPTION_DEFAULT,
    K_CG_HEAD_INSERT_EVENT_TAP, K_CG_KEYBOARD_EVENT_KEYCODE, K_CG_SESSION_EVENT_TAP,
    SYNTH_EVENT_MAGIC,
};
use crate::macos::objc::dispatch_async_main;
use crate::services::{logger, preferences, sound};
use crate::text::{auto_switch, case_and_translit, layout_converter, replacer};
use std::ffi::c_void;
use std::ptr;
use std::time::{Duration, Instant};

const K_VK_OPTION: i64 = 58;
const K_VK_RIGHT_OPTION: i64 = 61;
const K_VK_SPACE: i64 = 49;
const K_VK_RETURN: i64 = 36;
const K_VK_ENTER_NUM: i64 = 76;
const K_VK_TAB: i64 = 48;
const K_VK_DELETE: i64 = 51;
const K_VK_ESCAPE: i64 = 53;
const K_VK_ANSI_L: i64 = 37;
const K_VK_ANSI_R: i64 = 15;
const K_VK_ANSI_T: i64 = 17;
const K_VK_ANSI_C: i64 = 8;

const TAP_WINDOW: Duration = Duration::from_millis(400);
const MAX_WORD_LEN: usize = 64;

#[derive(Clone, Debug)]
pub enum HotkeyAction {
    ConvertWord,
    ConvertLine,
    InvertCase,
    Transliterate,
    ConvertClipboard,
    AutoReplaceWord {
        original: String,
        replacement: String,
        switch_layout: bool,
        record_undo: bool,
    },
    UndoAutoSwitch,
}

struct TapState {
    event_tap: CFMachPortRef,
    on_action: fn(HotkeyAction),
    armed: bool,
    contaminated: bool,
    down_at: Option<Instant>,
    word_buf: String,
}

pub struct HotkeyMonitor {
    event_tap: CFMachPortRef,
    run_loop_source: CFRunLoopSourceRef,
    state_ptr: *mut TapState,
}

impl HotkeyMonitor {
    pub fn start(on_action: fn(HotkeyAction)) -> Result<Self, ()> {
        let mask: CGEventMask = (1u64 << K_CG_EVENT_FLAGS_CHANGED)
            | (1u64 << K_CG_EVENT_KEY_DOWN)
            | (1u64 << K_CG_EVENT_KEY_UP)
            | (1u64 << K_CG_EVENT_LEFT_MOUSE_DOWN)
            | (1u64 << K_CG_EVENT_RIGHT_MOUSE_DOWN);

        let state = Box::new(TapState {
            event_tap: ptr::null_mut(),
            on_action,
            armed: false,
            contaminated: false,
            down_at: None,
            word_buf: String::with_capacity(MAX_WORD_LEN),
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
            event
        }
        K_CG_EVENT_LEFT_MOUSE_DOWN | K_CG_EVENT_RIGHT_MOUSE_DOWN => {
            if !state.word_buf.is_empty() {
                state.word_buf.clear();
            }
            event
        }
        K_CG_EVENT_FLAGS_CHANGED => {
            handle_flags_changed(state, event);
            event
        }
        K_CG_EVENT_KEY_DOWN => handle_key_down(state, event),
        _ => event,
    }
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
                state.word_buf.clear();
                let cb = state.on_action;
                dispatch_async_main(move || cb(HotkeyAction::ConvertWord));
            }
        }
    } else if state.armed {
        state.contaminated = true;
    }
}

fn handle_key_down(state: &mut TapState, event: CGEventRef) -> CGEventRef {
    if state.armed {
        state.contaminated = true;
    }

    let user_data = unsafe { CGEventGetIntegerValueField(event, K_CG_EVENT_SOURCE_USER_DATA) };
    if user_data == SYNTH_EVENT_MAGIC {
        return event;
    }

    let key_code = unsafe { CGEventGetIntegerValueField(event, K_CG_KEYBOARD_EVENT_KEYCODE) };
    let flags = unsafe { CGEventGetFlags(event) };

    if preferences::is_enabled() && preferences::extra_hotkeys() && is_ctrl_option(flags) {
        let action = match key_code {
            K_VK_ANSI_L => Some(HotkeyAction::ConvertLine),
            K_VK_ANSI_R => Some(HotkeyAction::InvertCase),
            K_VK_ANSI_T => Some(HotkeyAction::Transliterate),
            K_VK_ANSI_C => Some(HotkeyAction::ConvertClipboard),
            _ => None,
        };
        if let Some(act) = action {
            state.word_buf.clear();
            let cb = state.on_action;
            dispatch_async_main(move || cb(act));
            return ptr::null_mut();
        }
    }

    let has_cmd_or_ctrl =
        (flags & (K_CG_EVENT_FLAG_MASK_COMMAND | K_CG_EVENT_FLAG_MASK_CONTROL)) != 0;

    if preferences::is_enabled() && preferences::sound_on_typing() && !has_cmd_or_ctrl {
        let typed = event_unicode_string(event);
        if let Some(first) = typed.chars().next()
            && !first.is_control()
        {
            sound::play_typing_sound(layout_converter::is_cyrillic(first));
        }
    }

    if !preferences::needs_keystroke_tracking() || replacer::is_busy() {
        if !state.word_buf.is_empty() {
            state.word_buf.clear();
        }
        return event;
    }

    if has_cmd_or_ctrl {
        state.word_buf.clear();
        return event;
    }

    if key_code == K_VK_ESCAPE {
        state.word_buf.clear();
        if replacer::has_recent_auto_switch() {
            let cb = state.on_action;
            dispatch_async_main(move || cb(HotkeyAction::UndoAutoSwitch));
            return ptr::null_mut();
        }
        return event;
    }

    if key_code == K_VK_DELETE {
        state.word_buf.pop();
        return event;
    }

    if matches!(key_code, K_VK_SPACE | K_VK_RETURN | K_VK_ENTER_NUM | K_VK_TAB) {
        if !state.word_buf.is_empty() {
            let word = std::mem::take(&mut state.word_buf);
            if let Some(action) = evaluate_completed_word(word) {
                let cb = state.on_action;
                dispatch_async_main(move || cb(action));
            }
        }
        return event;
    }

    if is_navigation_key(key_code) {
        state.word_buf.clear();
        return event;
    }

    let typed = event_unicode_string(event);
    if typed.is_empty() {
        return event;
    }

    for ch in typed.chars() {
        if ch.is_control() {
            state.word_buf.clear();
            break;
        }
        if ch.is_whitespace() {
            if !state.word_buf.is_empty() {
                let word = std::mem::take(&mut state.word_buf);
                if let Some(action) = evaluate_completed_word(word) {
                    let cb = state.on_action;
                    dispatch_async_main(move || cb(action));
                }
            }
        } else if state.word_buf.chars().count() < MAX_WORD_LEN {
            state.word_buf.push(ch);
        }
    }

    event
}

fn evaluate_completed_word(word: String) -> Option<HotkeyAction> {
    if let Some(replacement) = preferences::find_auto_replace(&word) {
        return Some(HotkeyAction::AutoReplaceWord {
            original: word,
            replacement,
            switch_layout: false,
            record_undo: false,
        });
    }

    if preferences::fix_caps_lock()
        && let Some(fixed) = case_and_translit::fix_caps_word(&word)
    {
        return Some(HotkeyAction::AutoReplaceWord {
            original: word,
            replacement: fixed,
            switch_layout: false,
            record_undo: false,
        });
    }

    if preferences::auto_switch() {
        let mut exceptions = preferences::word_exceptions();
        replacer::extend_with_session_exceptions(&mut exceptions);
        if let Some(converted) = auto_switch::should_auto_switch(&word, &exceptions) {
            return Some(HotkeyAction::AutoReplaceWord {
                original: word,
                replacement: converted,
                switch_layout: true,
                record_undo: true,
            });
        }
    }

    None
}

fn event_unicode_string(event: CGEventRef) -> String {
    let mut buf = [0u16; 8];
    let mut len: usize = 0;
    unsafe {
        CGEventKeyboardGetUnicodeString(event, buf.len(), &raw mut len, buf.as_mut_ptr());
    }
    if len == 0 {
        return String::new();
    }
    let slice = &buf[..len.min(buf.len())];
    String::from_utf16_lossy(slice)
}

#[inline]
fn is_only_option(flags: CGEventFlags) -> bool {
    const DISALLOWED: CGEventFlags = K_CG_EVENT_FLAG_MASK_COMMAND
        | K_CG_EVENT_FLAG_MASK_SHIFT
        | K_CG_EVENT_FLAG_MASK_CONTROL
        | K_CG_EVENT_FLAG_MASK_SECONDARY_FN;
    (flags & DISALLOWED) == 0
}

#[inline]
fn is_ctrl_option(flags: CGEventFlags) -> bool {
    let required = K_CG_EVENT_FLAG_MASK_CONTROL | K_CG_EVENT_FLAG_MASK_ALTERNATE;
    let disallowed = K_CG_EVENT_FLAG_MASK_COMMAND | K_CG_EVENT_FLAG_MASK_SHIFT;
    (flags & required) == required && (flags & disallowed) == 0
}

#[inline]
fn is_navigation_key(key_code: i64) -> bool {
    matches!(key_code, 115 | 116 | 117 | 119 | 121 | 123 | 124 | 125 | 126)
}
