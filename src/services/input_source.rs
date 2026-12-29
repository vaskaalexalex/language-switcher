use crate::macos::cf::{
    CFArrayGetCount, CFArrayGetValueAtIndex, CfOwned, cfdict_from_pairs, cfstring_to_string,
    kCFBooleanTrue,
};
use crate::macos::objc::dispatch_sync_main;
use crate::macos::tis::{
    TISCopyCurrentKeyboardInputSource, TISCreateInputSourceList, TISGetInputSourceProperty,
    TISInputSourceRef, TISSelectInputSource, kTISCategoryKeyboardInputSource,
    kTISPropertyInputSourceCategory, kTISPropertyInputSourceIsEnabled,
    kTISPropertyInputSourceIsSelectCapable, kTISPropertyInputSourceLanguages,
};
use crate::services::logger;
use crate::text::layout_converter::is_cyrillic;
use std::sync::{Mutex, OnceLock};

struct CachedSources {
    en: Option<CfOwned>,
    ru: Option<CfOwned>,
}

fn cache() -> &'static Mutex<CachedSources> {
    static CACHE: OnceLock<Mutex<CachedSources>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(CachedSources { en: None, ru: None }))
}

pub fn switch_to_match_from_worker(text: &str) {
    if text.is_empty() {
        return;
    }
    let want_cyrillic = text.chars().any(is_cyrillic);
    let target_prefix = if want_cyrillic { "ru" } else { "en" };
    dispatch_sync_main(move || switch_on_main(target_prefix));
}

pub fn switch_on_main(target_prefix: &str) {
    if let Some(current) = current_language_prefix()
        && current == target_prefix
    {
        logger::info(&format!("InputSource: already on {target_prefix}"));
        return;
    }

    if select_cached(target_prefix) {
        logger::info(&format!("InputSource: switched to {target_prefix}"));
        return;
    }

    refresh_cache();

    if select_cached(target_prefix) {
        logger::info(&format!("InputSource: switched to {target_prefix}"));
    } else {
        logger::info(&format!(
            "InputSource: no enabled source found for {target_prefix}"
        ));
    }
}

fn select_cached(prefix: &str) -> bool {
    let source = {
        let guard = cache().lock().unwrap();
        match prefix {
            "ru" => guard.ru.clone(),
            _ => guard.en.clone(),
        }
    };
    let Some(src) = source else {
        return false;
    };
    unsafe { TISSelectInputSource(src.as_ptr()) == 0 }
}

fn refresh_cache() {
    let filter = unsafe {
        cfdict_from_pairs(&[
            (kTISPropertyInputSourceCategory, kTISCategoryKeyboardInputSource),
            (kTISPropertyInputSourceIsEnabled, kCFBooleanTrue),
            (kTISPropertyInputSourceIsSelectCapable, kCFBooleanTrue),
        ])
    };
    let Some(list) =
        CfOwned::from_create(unsafe { TISCreateInputSourceList(filter.as_ptr(), false) })
    else {
        return;
    };

    let mut found_en = None;
    let mut found_ru = None;
    let count = unsafe { CFArrayGetCount(list.as_ptr()) };
    for i in 0..count {
        let src = unsafe { CFArrayGetValueAtIndex(list.as_ptr(), i) };
        let langs = languages_of(src);
        if found_en.is_none() && langs.iter().any(|l| language_prefix(l) == "en") {
            found_en = CfOwned::from_get(src);
        }
        if found_ru.is_none() && langs.iter().any(|l| language_prefix(l) == "ru") {
            found_ru = CfOwned::from_get(src);
        }
        if found_en.is_some() && found_ru.is_some() {
            break;
        }
    }

    let mut guard = cache().lock().unwrap();
    guard.en = found_en;
    guard.ru = found_ru;
}

pub fn current_language_prefix() -> Option<String> {
    let current = CfOwned::from_create(unsafe { TISCopyCurrentKeyboardInputSource() })?;
    let langs = languages_of(current.as_ptr());
    langs.first().map(|l| language_prefix(l).to_string())
}

fn languages_of(source: TISInputSourceRef) -> Vec<String> {
    let ptr = unsafe { TISGetInputSourceProperty(source, kTISPropertyInputSourceLanguages) };
    if ptr.is_null() {
        return Vec::new();
    }
    let count = unsafe { CFArrayGetCount(ptr) };
    let mut out = Vec::with_capacity(count as usize);
    for i in 0..count {
        let item = unsafe { CFArrayGetValueAtIndex(ptr, i) };
        if let Some(s) = cfstring_to_string(item) {
            out.push(s);
        }
    }
    out
}

fn language_prefix(bcp47: &str) -> &str {
    bcp47.split('-').next().unwrap_or(bcp47)
}
