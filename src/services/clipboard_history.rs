use crate::macos::appkit;
use crate::services::preferences;
use crate::text::replacer;
use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};

const MAX_ITEMS: usize = 20;
const MAX_ITEM_BYTES: usize = 65_536;

struct HistoryState {
    last_change_count: isize,
    items: VecDeque<String>,
}

fn state() -> &'static Mutex<HistoryState> {
    static STATE: OnceLock<Mutex<HistoryState>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(HistoryState {
            last_change_count: appkit::pasteboard_change_count(),
            items: VecDeque::with_capacity(MAX_ITEMS),
        })
    })
}

pub fn poll_once() {
    if !preferences::clipboard_history() || replacer::is_busy() {
        return;
    }
    let current_count = appkit::pasteboard_change_count();
    {
        let guard = state().lock().unwrap();
        if current_count == guard.last_change_count {
            return;
        }
    }

    let frontmost = appkit::frontmost_app_info();
    if let Some(ref bid) = frontmost.bundle_id
        && preferences::is_blacklisted(bid)
    {
        state().lock().unwrap().last_change_count = current_count;
        return;
    }

    let text = appkit::pasteboard_string();
    let mut guard = state().lock().unwrap();
    guard.last_change_count = current_count;

    if let Some(s) = text {
        record_into(&mut guard.items, s);
    }
}

pub fn record_into(items: &mut VecDeque<String>, text: String) {
    if text.is_empty() || text.len() > MAX_ITEM_BYTES || text.trim().is_empty() {
        return;
    }
    items.retain(|existing| existing != &text);
    items.push_front(text);
    while items.len() > MAX_ITEMS {
        items.pop_back();
    }
}

pub fn entries() -> Vec<String> {
    state().lock().unwrap().items.iter().cloned().collect()
}

pub fn restore_entry(index: usize) {
    let text = {
        let guard = state().lock().unwrap();
        guard.items.get(index).cloned()
    };
    if let Some(t) = text {
        let count = appkit::pasteboard_set_string(&t);
        state().lock().unwrap().last_change_count = count;
    }
}

pub fn clear() {
    state().lock().unwrap().items.clear();
}

pub fn preview_label(text: &str) -> String {
    let single_line: String = text
        .chars()
        .map(|c| if matches!(c, '\n' | '\r' | '\t') { ' ' } else { c })
        .collect();
    let trimmed = single_line.trim();
    if trimmed.chars().count() <= 45 {
        trimmed.to_string()
    } else {
        let mut out: String = trimmed.chars().take(45).collect();
        out.push('…');
        out
    }
}
