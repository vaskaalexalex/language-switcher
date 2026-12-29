use crate::macos::appkit;

pub fn short_version() -> String {
    appkit::info_dict_string("CFBundleShortVersionString")
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string())
}

pub fn build_number() -> String {
    appkit::info_dict_string("CFBundleVersion").unwrap_or_else(|| "1".to_string())
}

pub fn display_string() -> String {
    format!("{} ({})", short_version(), build_number())
}
