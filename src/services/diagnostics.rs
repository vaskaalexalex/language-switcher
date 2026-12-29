use crate::macos::appkit;
use crate::services::{app_version, logger};
use std::fs;

pub fn recent_text(conversations: usize) -> String {
    let path = logger::log_path();
    let header = format!(
        "LanguageSwitcher diagnostics\napp:      {}\nmacOS:    {}\ncaptured: {}\nlog:      {}\nshowing:  last {} conversions\n----------------------------------------",
        app_version::display_string(),
        appkit::os_version_string(),
        logger::local_datetime(),
        path.display(),
        conversations
    );

    let Ok(data) = fs::read(path) else {
        return format!("{header}\n(no log yet — trigger a conversion first, then copy again)");
    };
    if data.is_empty() {
        return format!("{header}\n(no log yet — trigger a conversion first, then copy again)");
    }

    let slice = if data.len() > 512_000 {
        &data[data.len() - 512_000..]
    } else {
        &data[..]
    };
    let text = String::from_utf8_lossy(slice);
    format!("{header}\n{}", last_conversations(&text, conversations))
}

pub fn last_conversations(log: &str, count: usize) -> String {
    if count == 0 {
        return String::new();
    }
    let lines: Vec<&str> = log.split('\n').collect();
    let starts: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter_map(|(idx, line)| line.contains("Trigger fired").then_some(idx))
        .collect();
    if starts.len() <= count {
        return log.to_string();
    }
    let from = starts[starts.len() - count];
    lines[from..].join("\n")
}

pub fn copy_recent_to_pasteboard(conversations: usize) -> usize {
    let text = recent_text(conversations);
    let _ = appkit::pasteboard_set_string(&text);
    text.chars().count()
}

pub fn reveal_log_in_finder() {
    if let Some(p) = logger::log_path().to_str() {
        appkit::reveal_in_finder(p);
    }
}

pub fn clear_log() {
    logger::clear_file();
    logger::info("Diagnostics log cleared");
}
