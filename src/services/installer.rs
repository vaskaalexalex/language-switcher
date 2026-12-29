use crate::macos::appkit;
use crate::macos::objc::dispatch_after_main;
use crate::services::logger;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const CLEANUP_DONE_KEY: &str = "puntoSwitcher.dmgCleanupDone";

pub fn is_installed_in_applications() -> bool {
    appkit::bundle_path().starts_with("/Applications/")
}

pub fn perform_post_install_housekeeping() {
    let path = appkit::bundle_path();
    if path.starts_with("/Volumes/") {
        offer_install_from_dmg(&path);
    } else if path.starts_with("/Applications/") {
        run_cleanup_once();
    }
}

fn offer_install_from_dmg(bundle_path: &str) {
    let src = Path::new(bundle_path);
    let Some(app_name) = src.file_name().and_then(|n| n.to_str()) else {
        return;
    };
    let dest = PathBuf::from("/Applications").join(app_name);
    let is_update = dest.exists();

    let title = if is_update {
        "Update LanguageSwitcher in Applications?"
    } else {
        "Move LanguageSwitcher to Applications?"
    };
    let body = if is_update {
        "A copy of LanguageSwitcher already exists in /Applications. Click Update to quit the installed copy, replace it with this version, relaunch it, eject the DMG, and remove the .dmg file from your Downloads folder."
    } else {
        "The app is running from a disk image. Click Install to copy it to /Applications, eject the DMG, and remove the .dmg file from your Downloads folder."
    };
    let primary = if is_update { "Update" } else { "Install" };

    if !appkit::show_alert(title, body, primary, Some("Not Now"), false) {
        return;
    }

    if is_update {
        if let Some(bid) = appkit::bundle_identifier()
            && let Some(dest_str) = dest.to_str()
        {
            appkit::terminate_running_copies_at(&bid, dest_str);
        }
        if let Err(err) = fs::remove_dir_all(&dest) {
            appkit::show_alert(
                "Couldn't update /Applications copy",
                &err.to_string(),
                "OK",
                None,
                true,
            );
            return;
        }
    }

    let status = Command::new("/usr/bin/ditto")
        .arg(src)
        .arg(&dest)
        .status();
    if !matches!(status, Ok(s) if s.success()) {
        appkit::show_alert(
            if is_update {
                "Couldn't update /Applications copy"
            } else {
                "Couldn't install to /Applications"
            },
            "Failed to copy application bundle to /Applications.",
            "OK",
            None,
            true,
        );
        return;
    }

    if let Some(dest_str) = dest.to_str() {
        let _ = Command::new("/usr/bin/xattr")
            .args(["-dr", "com.apple.quarantine", dest_str])
            .status();
        appkit::launch_app_at(dest_str);
    }

    if let Some(volume) = volume_prefix(bundle_path) {
        let _ = Command::new("/usr/bin/hdiutil")
            .args(["detach", &volume, "-force"])
            .status();
    }

    dispatch_after_main(400_000_000, || {
        appkit::terminate_app();
    });
}

fn run_cleanup_once() {
    if appkit::defaults_bool(CLEANUP_DONE_KEY) {
        return;
    }
    eject_language_switcher_volumes();
    trash_downloaded_dmgs();
    appkit::defaults_set_bool(CLEANUP_DONE_KEY, true);
}

fn eject_language_switcher_volumes() {
    let Ok(entries) = fs::read_dir("/Volumes") else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let lower = name.to_string_lossy().to_lowercase();
        if lower.starts_with("languageswitcher")
            && let Some(path) = entry.path().to_str()
        {
            let _ = Command::new("/usr/bin/hdiutil")
                .args(["detach", path, "-force"])
                .status();
        }
    }
}

fn trash_downloaded_dmgs() {
    let Some(home) = std::env::var_os("HOME") else {
        return;
    };
    let downloads = PathBuf::from(home).join("Downloads");
    let Ok(entries) = fs::read_dir(downloads) else {
        return;
    };
    for entry in entries.flatten() {
        let lower = entry.file_name().to_string_lossy().to_lowercase();
        if lower.starts_with("languageswitcher")
            && lower.ends_with(".dmg")
            && let Some(p) = entry.path().to_str()
            && appkit::trash_item(p)
        {
            logger::info(&format!("Trashed post-install: {lower}"));
        }
    }
}

pub fn volume_prefix(path: &str) -> Option<String> {
    let mut parts = path.splitn(4, '/');
    let first = parts.next()?;
    let second = parts.next()?;
    let third = parts.next()?;
    if first.is_empty() && second == "Volumes" && !third.is_empty() {
        Some(format!("/{second}/{third}"))
    } else {
        None
    }
}
