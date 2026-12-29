use crate::macos::cf::CFRelease;
use crate::macos::cg::{
    CGEventCreateKeyboardEvent, CGEventFlags, CGEventPost, CGEventSetFlags,
    CGEventSetIntegerValueField, CGEventSourceCreate, CGEventSourceRef, CGKeyCode,
    K_CG_EVENT_FLAG_MASK_ALTERNATE, K_CG_EVENT_FLAG_MASK_COMMAND, K_CG_EVENT_FLAG_MASK_SHIFT,
    K_CG_EVENT_SOURCE_STATE_HID_SYSTEM_STATE, K_CG_EVENT_SOURCE_USER_DATA, K_CG_HID_EVENT_TAP,
    SYNTH_EVENT_MAGIC,
};
use std::sync::OnceLock;
use std::thread;
use std::time::Duration;

pub const K_VK_LEFT_ARROW: CGKeyCode = 0x7B;
pub const K_VK_RIGHT_ARROW: CGKeyCode = 0x7C;
pub const K_VK_ANSI_V: CGKeyCode = 0x09;
pub const K_VK_ANSI_C: CGKeyCode = 0x08;

struct CachedSource(CGEventSourceRef);
unsafe impl Send for CachedSource {}
unsafe impl Sync for CachedSource {}

fn shared_source() -> CGEventSourceRef {
    static SOURCE: OnceLock<CachedSource> = OnceLock::new();
    SOURCE
        .get_or_init(|| {
            CachedSource(unsafe { CGEventSourceCreate(K_CG_EVENT_SOURCE_STATE_HID_SYSTEM_STATE) })
        })
        .0
}

fn post_key_with_gap(key_code: CGKeyCode, flags: CGEventFlags, gap_us: u64) {
    let src = shared_source();
    unsafe {
        let down = CGEventCreateKeyboardEvent(src, key_code, true);
        let up = CGEventCreateKeyboardEvent(src, key_code, false);
        if down.is_null() || up.is_null() {
            if !down.is_null() {
                CFRelease(down);
            }
            if !up.is_null() {
                CFRelease(up);
            }
            return;
        }
        CGEventSetFlags(down, flags);
        CGEventSetFlags(up, flags);
        CGEventSetIntegerValueField(down, K_CG_EVENT_SOURCE_USER_DATA, SYNTH_EVENT_MAGIC);
        CGEventSetIntegerValueField(up, K_CG_EVENT_SOURCE_USER_DATA, SYNTH_EVENT_MAGIC);
        CGEventPost(K_CG_HID_EVENT_TAP, down);
        thread::sleep(Duration::from_micros(gap_us));
        CGEventPost(K_CG_HID_EVENT_TAP, up);
        CFRelease(down);
        CFRelease(up);
    }
}

pub fn select_previous_word() {
    post_key_with_gap(
        K_VK_LEFT_ARROW,
        K_CG_EVENT_FLAG_MASK_ALTERNATE | K_CG_EVENT_FLAG_MASK_SHIFT,
        400,
    );
}

pub fn select_to_line_start() {
    post_key_with_gap(
        K_VK_LEFT_ARROW,
        K_CG_EVENT_FLAG_MASK_COMMAND | K_CG_EVENT_FLAG_MASK_SHIFT,
        400,
    );
}

pub fn move_left() {
    post_key_with_gap(K_VK_LEFT_ARROW, 0, 250);
}

pub fn move_right() {
    post_key_with_gap(K_VK_RIGHT_ARROW, 0, 250);
}

pub fn extend_selection_left_char() {
    post_key_with_gap(K_VK_LEFT_ARROW, K_CG_EVENT_FLAG_MASK_SHIFT, 250);
}

pub fn extend_selection_left_burst(count: usize) {
    for _ in 0..count {
        post_key_with_gap(K_VK_LEFT_ARROW, K_CG_EVENT_FLAG_MASK_SHIFT, 250);
    }
}

pub fn shrink_selection_right_char() {
    post_key_with_gap(K_VK_RIGHT_ARROW, K_CG_EVENT_FLAG_MASK_SHIFT, 250);
}

pub fn shrink_selection_right_burst(count: usize) {
    for _ in 0..count {
        post_key_with_gap(K_VK_RIGHT_ARROW, K_CG_EVENT_FLAG_MASK_SHIFT, 250);
    }
}

pub fn paste() {
    post_key_with_gap(K_VK_ANSI_V, K_CG_EVENT_FLAG_MASK_COMMAND, 400);
}

pub fn copy() {
    post_key_with_gap(K_VK_ANSI_C, K_CG_EVENT_FLAG_MASK_COMMAND, 400);
}
