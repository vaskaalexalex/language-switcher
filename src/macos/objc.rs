use std::ffi::{CStr, CString, c_char, c_void};
use std::mem::transmute;
use std::ptr;

pub type Id = *mut c_void;
pub type Class = *mut c_void;
pub type Sel = *mut c_void;
pub type Bool = i8;
pub type NSInteger = isize;
pub type NSUInteger = usize;
pub type CGFloat = f64;

pub const NIL: Id = ptr::null_mut();
pub const YES: Bool = 1;
pub const NO: Bool = 0;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct NSPoint {
    pub x: CGFloat,
    pub y: CGFloat,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct NSSize {
    pub width: CGFloat,
    pub height: CGFloat,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct NSRect {
    pub origin: NSPoint,
    pub size: NSSize,
}

impl NSRect {
    pub const fn new(x: CGFloat, y: CGFloat, width: CGFloat, height: CGFloat) -> Self {
        Self {
            origin: NSPoint { x, y },
            size: NSSize { width, height },
        }
    }
}

unsafe extern "C" {
    pub fn objc_getClass(name: *const c_char) -> Class;
    pub fn sel_registerName(name: *const c_char) -> Sel;
    pub fn objc_msgSend();
    pub fn objc_retain(obj: Id) -> Id;
    pub fn objc_release(obj: Id);
    pub fn objc_autoreleasePoolPush() -> *mut c_void;
    pub fn objc_autoreleasePoolPop(pool: *mut c_void);
    pub fn objc_allocateClassPair(superclass: Class, name: *const c_char, extra_bytes: usize) -> Class;
    pub fn objc_registerClassPair(cls: Class);
    pub fn class_addMethod(cls: Class, name: Sel, imp: *const c_void, types: *const c_char) -> Bool;
    pub fn class_addIvar(
        cls: Class,
        name: *const c_char,
        size: usize,
        alignment: u8,
        types: *const c_char,
    ) -> Bool;
    pub fn object_setInstanceVariable(obj: Id, name: *const c_char, value: *mut c_void) -> *mut c_void;
    pub fn object_getInstanceVariable(
        obj: Id,
        name: *const c_char,
        out_value: *mut *mut c_void,
    ) -> *mut c_void;
    pub fn dispatch_sync_f(
        queue: *mut c_void,
        context: *mut c_void,
        work: extern "C" fn(*mut c_void),
    );
    pub fn dispatch_async_f(
        queue: *mut c_void,
        context: *mut c_void,
        work: extern "C" fn(*mut c_void),
    );
    pub fn dispatch_after_f(
        when: u64,
        queue: *mut c_void,
        context: *mut c_void,
        work: extern "C" fn(*mut c_void),
    );
    pub fn dispatch_time(when: u64, delta: i64) -> u64;
    pub static _dispatch_main_q: c_void;
}

pub fn main_queue() -> *mut c_void {
    (&raw const _dispatch_main_q) as *mut c_void
}

pub fn dispatch_sync_main<R: Send, F: FnOnce() -> R + Send>(f: F) -> R {
    struct Ctx<F, R> {
        func: Option<F>,
        result: Option<R>,
    }
    extern "C" fn trampoline<F: FnOnce() -> R, R>(ctx: *mut c_void) {
        let ctx = unsafe { &mut *(ctx as *mut Ctx<F, R>) };
        if let Some(f) = ctx.func.take() {
            ctx.result = Some(f());
        }
    }
    let mut ctx = Ctx {
        func: Some(f),
        result: None,
    };
    unsafe {
        dispatch_sync_f(
            main_queue(),
            (&raw mut ctx) as *mut c_void,
            trampoline::<F, R>,
        );
    }
    ctx.result.expect("dispatch_sync_main did not run")
}

pub fn dispatch_async_main<F: FnOnce() + Send + 'static>(f: F) {
    extern "C" fn trampoline<F: FnOnce()>(ctx: *mut c_void) {
        let boxed = unsafe { Box::from_raw(ctx as *mut F) };
        let _pool = AutoreleasePool::new();
        boxed();
    }
    let raw = Box::into_raw(Box::new(f)) as *mut c_void;
    unsafe {
        dispatch_async_f(main_queue(), raw, trampoline::<F>);
    }
}

pub fn dispatch_after_main<F: FnOnce() + Send + 'static>(delay_ns: i64, f: F) {
    extern "C" fn trampoline<F: FnOnce()>(ctx: *mut c_void) {
        let boxed = unsafe { Box::from_raw(ctx as *mut F) };
        let _pool = AutoreleasePool::new();
        boxed();
    }
    let raw = Box::into_raw(Box::new(f)) as *mut c_void;
    unsafe {
        let when = dispatch_time(0, delay_ns);
        dispatch_after_f(when, main_queue(), raw, trampoline::<F>);
    }
}

pub struct AutoreleasePool(*mut c_void);

impl AutoreleasePool {
    pub fn new() -> Self {
        Self(unsafe { objc_autoreleasePoolPush() })
    }
}

impl Default for AutoreleasePool {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for AutoreleasePool {
    fn drop(&mut self) {
        unsafe { objc_autoreleasePoolPop(self.0) }
    }
}

#[inline]
pub fn cls(name: &CStr) -> Class {
    unsafe { objc_getClass(name.as_ptr()) }
}

#[inline]
pub fn sel(name: &CStr) -> Sel {
    unsafe { sel_registerName(name.as_ptr()) }
}

#[inline]
pub unsafe fn msg0<R>(obj: Id, s: Sel) -> R {
    let f: unsafe extern "C" fn(Id, Sel) -> R = unsafe { transmute(objc_msgSend as *const c_void) };
    unsafe { f(obj, s) }
}

#[inline]
pub unsafe fn msg1<A, R>(obj: Id, s: Sel, a: A) -> R {
    let f: unsafe extern "C" fn(Id, Sel, A) -> R = unsafe { transmute(objc_msgSend as *const c_void) };
    unsafe { f(obj, s, a) }
}

#[inline]
pub unsafe fn msg2<A, B, R>(obj: Id, s: Sel, a: A, b: B) -> R {
    let f: unsafe extern "C" fn(Id, Sel, A, B) -> R = unsafe { transmute(objc_msgSend as *const c_void) };
    unsafe { f(obj, s, a, b) }
}

#[inline]
pub unsafe fn msg3<A, B, C, R>(obj: Id, s: Sel, a: A, b: B, c: C) -> R {
    let f: unsafe extern "C" fn(Id, Sel, A, B, C) -> R =
        unsafe { transmute(objc_msgSend as *const c_void) };
    unsafe { f(obj, s, a, b, c) }
}

#[inline]
pub unsafe fn msg4<A, B, C, D, R>(obj: Id, s: Sel, a: A, b: B, c: C, d: D) -> R {
    let f: unsafe extern "C" fn(Id, Sel, A, B, C, D) -> R =
        unsafe { transmute(objc_msgSend as *const c_void) };
    unsafe { f(obj, s, a, b, c, d) }
}

#[inline]
pub unsafe fn msg5<A, B, C, D, E, R>(obj: Id, s: Sel, a: A, b: B, c: C, d: D, e: E) -> R {
    let f: unsafe extern "C" fn(Id, Sel, A, B, C, D, E) -> R =
        unsafe { transmute(objc_msgSend as *const c_void) };
    unsafe { f(obj, s, a, b, c, d, e) }
}

pub fn nsstring(s: &str) -> Id {
    let c = CString::new(s).unwrap_or_else(|_| CString::new(s.replace('\0', "")).unwrap());
    unsafe { msg1(cls(c"NSString"), sel(c"stringWithUTF8String:"), c.as_ptr()) }
}

pub fn nsstring_to_string(obj: Id) -> Option<String> {
    if obj.is_null() {
        return None;
    }
    unsafe {
        let utf8: *const c_char = msg0(obj, sel(c"UTF8String"));
        if utf8.is_null() {
            return None;
        }
        Some(CStr::from_ptr(utf8).to_string_lossy().into_owned())
    }
}

pub fn nsarray_from_ids(items: &[Id]) -> Id {
    unsafe {
        msg2(
            cls(c"NSArray"),
            sel(c"arrayWithObjects:count:"),
            items.as_ptr(),
            items.len() as NSUInteger,
        )
    }
}

pub fn nsarray_to_vec(arr: Id) -> Vec<Id> {
    if arr.is_null() {
        return Vec::new();
    }
    unsafe {
        let count: NSUInteger = msg0(arr, sel(c"count"));
        let mut out = Vec::with_capacity(count);
        let obj_at = sel(c"objectAtIndex:");
        for i in 0..count {
            out.push(msg1(arr, obj_at, i));
        }
        out
    }
}

pub fn nsdata_from_bytes(bytes: &[u8]) -> Id {
    unsafe {
        msg2(
            cls(c"NSData"),
            sel(c"dataWithBytes:length:"),
            bytes.as_ptr() as *const c_void,
            bytes.len() as NSUInteger,
        )
    }
}

pub fn nsdata_to_vec(data: Id) -> Option<Vec<u8>> {
    if data.is_null() {
        return None;
    }
    unsafe {
        let len: NSUInteger = msg0(data, sel(c"length"));
        if len == 0 {
            return Some(Vec::new());
        }
        let ptr: *const u8 = msg0(data, sel(c"bytes"));
        if ptr.is_null() {
            return None;
        }
        Some(std::slice::from_raw_parts(ptr, len).to_vec())
    }
}

pub fn nsurl_file(path: &str) -> Id {
    unsafe {
        msg1(
            cls(c"NSURL"),
            sel(c"fileURLWithPath:"),
            nsstring(path),
        )
    }
}

pub fn nsurl_string(url: &str) -> Id {
    unsafe {
        msg1(
            cls(c"NSURL"),
            sel(c"URLWithString:"),
            nsstring(url),
        )
    }
}

pub fn retain(obj: Id) -> Id {
    if obj.is_null() {
        NIL
    } else {
        unsafe { objc_retain(obj) }
    }
}

pub fn release(obj: Id) {
    if !obj.is_null() {
        unsafe { objc_release(obj) }
    }
}
