use crate::macos::appkit;

pub fn apply(enabled: bool) {
    appkit::login_item_apply(enabled);
}

pub fn is_enabled() -> bool {
    appkit::login_item_status() == 1
}
