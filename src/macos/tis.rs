use crate::macos::cf::{CFArrayRef, CFDictionaryRef, CFStringRef, CFTypeRef};
use std::ffi::c_void;

pub type TISInputSourceRef = *const c_void;
pub type OSStatus = i32;

unsafe extern "C" {
    pub static kTISPropertyInputSourceCategory: CFStringRef;
    pub static kTISCategoryKeyboardInputSource: CFStringRef;
    pub static kTISPropertyInputSourceIsEnabled: CFStringRef;
    pub static kTISPropertyInputSourceIsSelectCapable: CFStringRef;
    pub static kTISPropertyInputSourceLanguages: CFStringRef;

    pub fn TISCopyCurrentKeyboardInputSource() -> TISInputSourceRef;
    pub fn TISCreateInputSourceList(
        properties: CFDictionaryRef,
        include_all_installed: bool,
    ) -> CFArrayRef;
    pub fn TISGetInputSourceProperty(
        input_source: TISInputSourceRef,
        property_key: CFStringRef,
    ) -> CFTypeRef;
    pub fn TISSelectInputSource(input_source: TISInputSourceRef) -> OSStatus;
}
