use crate::macos::appkit;
use crate::macos::objc::dispatch_async_main;
use crate::services::{app_version, logger};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

const LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/vaskaalexalex/language-switcher/releases/latest";
const RELEASES_PAGE: &str = "https://github.com/vaskaalexalex/language-switcher/releases/latest";

static CHECKING: AtomicBool = AtomicBool::new(false);

pub fn can_check_for_updates() -> bool {
    !CHECKING.load(Ordering::Relaxed)
}

pub fn check_for_updates() {
    if CHECKING.swap(true, Ordering::AcqRel) {
        return;
    }
    let current = app_version::short_version();
    let _ = thread::Builder::new()
        .name("ls-updater".to_string())
        .spawn(move || {
            let outcome = fetch_latest_release();
            CHECKING.store(false, Ordering::Release);
            dispatch_async_main(move || match outcome {
                Ok(release) => {
                    if is_newer_version(&current, &release.version) {
                        let open = appkit::show_alert(
                            &format!("LanguageSwitcher {} is available", release.version),
                            &format!(
                                "You are running version {current}. Open the download page to install the update?"
                            ),
                            "Download Update",
                            Some("Later"),
                            false,
                        );
                        if open {
                            appkit::open_url(&release.download_url);
                        }
                    } else {
                        appkit::show_alert(
                            "You're up to date!",
                            &format!("LanguageSwitcher {current} is currently the newest version available."),
                            "OK",
                            None,
                            false,
                        );
                    }
                }
                Err(err) => {
                    logger::info(&format!("Update check failed: {err}"));
                    appkit::show_alert(
                        "Unable to Check for Updates",
                        &format!("Could not reach GitHub Releases ({err})."),
                        "OK",
                        None,
                        true,
                    );
                }
            });
        });
}

struct LatestRelease {
    version: String,
    download_url: String,
}

fn fetch_latest_release() -> Result<LatestRelease, String> {
    let output = Command::new("/usr/bin/curl")
        .args([
            "-fsSL",
            "--max-time",
            "10",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            "User-Agent: LanguageSwitcher",
            LATEST_RELEASE_API,
        ])
        .output()
        .map_err(|e| e.to_string())?;

    if !output.status.success() {
        return Err(format!("HTTP status {}", output.status));
    }

    let body = String::from_utf8_lossy(&output.stdout);
    let tag = extract_json_string(&body, "tag_name")
        .ok_or_else(|| "missing tag_name".to_string())?;
    let version = tag.trim_start_matches('v').to_string();
    let download_url = extract_dmg_url(&body)
        .or_else(|| extract_json_string(&body, "html_url"))
        .unwrap_or_else(|| RELEASES_PAGE.to_string());

    Ok(LatestRelease {
        version,
        download_url,
    })
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    parse_semver(latest) > parse_semver(current)
}

fn parse_semver(v: &str) -> (u32, u32, u32) {
    let mut parts = v
        .trim_start_matches('v')
        .split('.')
        .map(|p| p.parse::<u32>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

fn extract_json_string(json: &str, key: &str) -> Option<String> {
    let pattern = format!("\"{key}\"");
    let start = json.find(&pattern)? + pattern.len();
    let rest = json[start..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(esc) = chars.next() {
                out.push(esc);
            }
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

fn extract_dmg_url(json: &str) -> Option<String> {
    let mut search_from = 0;
    let needle = "\"browser_download_url\"";
    while let Some(pos) = json[search_from..].find(needle) {
        let abs = search_from + pos;
        if let Some(url) = extract_json_string(&json[abs..], "browser_download_url")
            && url.ends_with(".dmg")
        {
            return Some(url);
        }
        search_from = abs + needle.len();
    }
    None
}
