use crate::macos::cf::{
    CFArrayGetCount, CFArrayGetValueAtIndex, CFArrayRef, CFDictionaryRef, CFRange, CFStringRef,
    CFTypeRef, CfOwned, cfarray_of_ptrs, cfdict_from_pairs, cfstring_from_str, cfstring_to_string,
    kCFBooleanFalse, kCFBooleanTrue,
};
use std::ffi::c_void;
use std::ptr;
use std::sync::OnceLock;

pub type AXUIElementRef = *const c_void;
pub type AXValueRef = *const c_void;
pub type AXError = i32;

pub const K_AX_ERROR_SUCCESS: AXError = 0;
pub const K_AX_VALUE_TYPE_CF_RANGE: u32 = 4;

unsafe extern "C" {
    pub static kAXTrustedCheckOptionPrompt: CFStringRef;

    pub fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> bool;
    pub fn AXUIElementCreateSystemWide() -> AXUIElementRef;
    pub fn AXUIElementCopyAttributeValue(
        element: AXUIElementRef,
        attribute: CFStringRef,
        value: *mut CFTypeRef,
    ) -> AXError;
    pub fn AXUIElementCopyMultipleAttributeValues(
        element: AXUIElementRef,
        attributes: CFArrayRef,
        options: u32,
        values: *mut CFArrayRef,
    ) -> AXError;
    pub fn AXUIElementSetAttributeValue(
        element: AXUIElementRef,
        attribute: CFStringRef,
        value: CFTypeRef,
    ) -> AXError;
    pub fn AXUIElementIsAttributeSettable(
        element: AXUIElementRef,
        attribute: CFStringRef,
        settable: *mut u8,
    ) -> AXError;
    pub fn AXUIElementCopyParameterizedAttributeNames(
        element: AXUIElementRef,
        names: *mut CFArrayRef,
    ) -> AXError;
    pub fn AXValueCreate(the_type: u32, value_ptr: *const c_void) -> AXValueRef;
    pub fn AXValueGetValue(value: AXValueRef, the_type: u32, value_ptr: *mut c_void) -> bool;
    pub fn AXValueGetTypeID() -> usize;
}

struct CachedAttrKeys {
    focused: CfOwned,
    role: CfOwned,
    subrole: CfOwned,
    value: CfOwned,
    selected_text: CfOwned,
    selected_text_range: CfOwned,
    secure_text_field: String,
    snapshot_attrs: CfOwned,
}

fn keys() -> &'static CachedAttrKeys {
    static KEYS: OnceLock<CachedAttrKeys> = OnceLock::new();
    KEYS.get_or_init(|| {
        let focused = cfstring_from_str("AXFocusedUIElement");
        let role = cfstring_from_str("AXRole");
        let subrole = cfstring_from_str("AXSubrole");
        let value = cfstring_from_str("AXValue");
        let selected_text = cfstring_from_str("AXSelectedText");
        let selected_text_range = cfstring_from_str("AXSelectedTextRange");
        let snapshot_attrs = cfarray_of_ptrs(&[
            role.as_ptr(),
            subrole.as_ptr(),
            selected_text_range.as_ptr(),
            value.as_ptr(),
        ]);
        CachedAttrKeys {
            focused,
            role,
            subrole,
            value,
            selected_text,
            selected_text_range,
            secure_text_field: "AXSecureTextField".to_string(),
            snapshot_attrs,
        }
    })
}

pub struct FieldSnapshot {
    pub role: Option<String>,
    pub subrole: Option<String>,
    pub selected_range: Option<CFRange>,
    pub value: Option<String>,
}

pub fn is_trusted(prompt: bool) -> bool {
    unsafe {
        let flag = if prompt {
            kCFBooleanTrue
        } else {
            kCFBooleanFalse
        };
        let dict = cfdict_from_pairs(&[(kAXTrustedCheckOptionPrompt, flag)]);
        AXIsProcessTrustedWithOptions(dict.as_ptr())
    }
}

pub fn focused_element() -> Option<CfOwned> {
    let sys = CfOwned::from_create(unsafe { AXUIElementCreateSystemWide() })?;
    let mut out: CFTypeRef = ptr::null();
    let err = unsafe {
        AXUIElementCopyAttributeValue(sys.as_ptr(), keys().focused.as_ptr(), &raw mut out)
    };
    if err != K_AX_ERROR_SUCCESS {
        return None;
    }
    CfOwned::from_create(out)
}

pub fn read_field_snapshot(element: &CfOwned) -> FieldSnapshot {
    let k = keys();
    let mut values_arr: CFArrayRef = ptr::null();
    let err = unsafe {
        AXUIElementCopyMultipleAttributeValues(
            element.as_ptr(),
            k.snapshot_attrs.as_ptr(),
            0,
            &raw mut values_arr,
        )
    };
    if err == K_AX_ERROR_SUCCESS
        && let Some(arr) = CfOwned::from_create(values_arr)
    {
        let count = unsafe { CFArrayGetCount(arr.as_ptr()) };
        if count == 4 {
            let role = cfstring_to_string(unsafe { CFArrayGetValueAtIndex(arr.as_ptr(), 0) });
            let subrole = cfstring_to_string(unsafe { CFArrayGetValueAtIndex(arr.as_ptr(), 1) });
            let selected_range =
                extract_cf_range(unsafe { CFArrayGetValueAtIndex(arr.as_ptr(), 2) });
            let value = cfstring_to_string(unsafe { CFArrayGetValueAtIndex(arr.as_ptr(), 3) });
            return FieldSnapshot {
                role,
                subrole,
                selected_range,
                value,
            };
        }
    }

    FieldSnapshot {
        role: string_attr(element, k.role.as_ptr()),
        subrole: string_attr(element, k.subrole.as_ptr()),
        selected_range: range_attr(element, k.selected_text_range.as_ptr()),
        value: string_attr(element, k.value.as_ptr()),
    }
}

pub fn is_secure_subrole(subrole: Option<&str>) -> bool {
    subrole == Some(keys().secure_text_field.as_str())
}

pub fn value_string(element: &CfOwned) -> Option<String> {
    string_attr(element, keys().value.as_ptr())
}

pub fn selected_text(element: &CfOwned) -> Option<String> {
    string_attr(element, keys().selected_text.as_ptr())
}

pub fn selected_text_range(element: &CfOwned) -> Option<CFRange> {
    range_attr(element, keys().selected_text_range.as_ptr())
}

pub fn set_value(element: &CfOwned, text: &str) -> bool {
    let cf = cfstring_from_str(text);
    let err = unsafe {
        AXUIElementSetAttributeValue(element.as_ptr(), keys().value.as_ptr(), cf.as_ptr())
    };
    err == K_AX_ERROR_SUCCESS
}

pub fn set_selected_text(element: &CfOwned, text: &str) -> bool {
    let cf = cfstring_from_str(text);
    let err = unsafe {
        AXUIElementSetAttributeValue(
            element.as_ptr(),
            keys().selected_text.as_ptr(),
            cf.as_ptr(),
        )
    };
    err == K_AX_ERROR_SUCCESS
}

pub fn set_selected_text_range(element: &CfOwned, range: CFRange) -> bool {
    let r = range;
    let Some(ax_val) = CfOwned::from_create(unsafe {
        AXValueCreate(K_AX_VALUE_TYPE_CF_RANGE, (&raw const r) as *const c_void)
    }) else {
        return false;
    };
    let err = unsafe {
        AXUIElementSetAttributeValue(
            element.as_ptr(),
            keys().selected_text_range.as_ptr(),
            ax_val.as_ptr(),
        )
    };
    err == K_AX_ERROR_SUCCESS
}

pub fn is_value_settable(element: &CfOwned) -> bool {
    is_attr_settable(element, keys().value.as_ptr())
}

pub fn is_selected_text_settable(element: &CfOwned) -> bool {
    is_attr_settable(element, keys().selected_text.as_ptr())
}

pub fn supports_attributed_text(element: &CfOwned) -> bool {
    let mut names_arr: CFArrayRef = ptr::null();
    let err = unsafe { AXUIElementCopyParameterizedAttributeNames(element.as_ptr(), &raw mut names_arr) };
    if err != K_AX_ERROR_SUCCESS {
        return false;
    }
    let Some(arr) = CfOwned::from_create(names_arr) else {
        return false;
    };
    let target = "AXAttributedStringForRange";
    let count = unsafe { CFArrayGetCount(arr.as_ptr()) };
    for i in 0..count {
        let item = unsafe { CFArrayGetValueAtIndex(arr.as_ptr(), i) };
        if let Some(s) = cfstring_to_string(item)
            && s == target
        {
            return true;
        }
    }
    false
}

fn string_attr(element: &CfOwned, attr: CFStringRef) -> Option<String> {
    let mut out: CFTypeRef = ptr::null();
    let err = unsafe { AXUIElementCopyAttributeValue(element.as_ptr(), attr, &raw mut out) };
    if err != K_AX_ERROR_SUCCESS {
        return None;
    }
    let owned = CfOwned::from_create(out)?;
    cfstring_to_string(owned.as_ptr())
}

fn range_attr(element: &CfOwned, attr: CFStringRef) -> Option<CFRange> {
    let mut out: CFTypeRef = ptr::null();
    let err = unsafe { AXUIElementCopyAttributeValue(element.as_ptr(), attr, &raw mut out) };
    if err != K_AX_ERROR_SUCCESS {
        return None;
    }
    let owned = CfOwned::from_create(out)?;
    extract_cf_range(owned.as_ptr())
}

fn extract_cf_range(raw: CFTypeRef) -> Option<CFRange> {
    if raw.is_null() {
        return None;
    }
    unsafe {
        if crate::macos::cf::CFGetTypeID(raw) != AXValueGetTypeID() {
            return None;
        }
        let mut range = CFRange::new(0, 0);
        if AXValueGetValue(
            raw,
            K_AX_VALUE_TYPE_CF_RANGE,
            (&raw mut range) as *mut c_void,
        ) {
            Some(range)
        } else {
            None
        }
    }
}

fn is_attr_settable(element: &CfOwned, attr: CFStringRef) -> bool {
    let mut settable: u8 = 0;
    let err = unsafe { AXUIElementIsAttributeSettable(element.as_ptr(), attr, &raw mut settable) };
    err == K_AX_ERROR_SUCCESS && settable != 0
}
