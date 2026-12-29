use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::mpsc::{self, Sender};
use std::thread;

const MAX_BYTES: usize = 256_000;
const KEEP_BYTES: usize = 128_000;

#[repr(C)]
struct TimeVal {
    tv_sec: i64,
    tv_usec: i32,
}

#[repr(C)]
struct Tm {
    tm_sec: i32,
    tm_min: i32,
    tm_hour: i32,
    tm_mday: i32,
    tm_mon: i32,
    tm_year: i32,
    tm_wday: i32,
    tm_yday: i32,
    tm_isdst: i32,
    tm_gmtoff: isize,
    tm_zone: *const std::ffi::c_char,
}

unsafe extern "C" {
    fn gettimeofday(tv: *mut TimeVal, tz: *mut std::ffi::c_void) -> i32;
    fn localtime_r(timep: *const i64, result: *mut Tm) -> *mut Tm;
}

pub fn local_hms_millis() -> String {
    let mut tv = TimeVal {
        tv_sec: 0,
        tv_usec: 0,
    };
    let mut tm = Tm {
        tm_sec: 0,
        tm_min: 0,
        tm_hour: 0,
        tm_mday: 0,
        tm_mon: 0,
        tm_year: 0,
        tm_wday: 0,
        tm_yday: 0,
        tm_isdst: 0,
        tm_gmtoff: 0,
        tm_zone: std::ptr::null(),
    };
    unsafe {
        gettimeofday(&raw mut tv, std::ptr::null_mut());
        localtime_r(&raw const tv.tv_sec, &raw mut tm);
    }
    let ms = (tv.tv_usec / 1000).clamp(0, 999);
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        tm.tm_hour, tm.tm_min, tm.tm_sec, ms
    )
}

pub fn local_datetime() -> String {
    let mut tv = TimeVal {
        tv_sec: 0,
        tv_usec: 0,
    };
    let mut tm = Tm {
        tm_sec: 0,
        tm_min: 0,
        tm_hour: 0,
        tm_mday: 0,
        tm_mon: 0,
        tm_year: 0,
        tm_wday: 0,
        tm_yday: 0,
        tm_isdst: 0,
        tm_gmtoff: 0,
        tm_zone: std::ptr::null(),
    };
    unsafe {
        gettimeofday(&raw mut tv, std::ptr::null_mut());
        localtime_r(&raw const tv.tv_sec, &raw mut tm);
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec
    )
}

pub fn log_path() -> &'static PathBuf {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(|| {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        let dir = home
            .join("Library")
            .join("Logs")
            .join("LanguageSwitcherMac");
        let _ = fs::create_dir_all(&dir);
        dir.join("app.log")
    })
}

enum LogCmd {
    Line(String),
    Trim,
    Clear,
}

fn sender() -> &'static Sender<LogCmd> {
    static TX: OnceLock<Sender<LogCmd>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<LogCmd>();
        let path = log_path().clone();
        let _ = thread::Builder::new()
            .name("ls-logger".to_string())
            .spawn(move || {
                while let Ok(cmd) = rx.recv() {
                    match cmd {
                        LogCmd::Line(line) => {
                            let _ = std::io::stderr().write_all(line.as_bytes());
                            if let Ok(mut f) =
                                OpenOptions::new().create(true).append(true).open(&path)
                            {
                                let _ = f.write_all(line.as_bytes());
                            }
                        }
                        LogCmd::Trim => {
                            if let Ok(data) = fs::read(&path)
                                && data.len() > MAX_BYTES
                            {
                                let kept = trimmed_tail(&data, KEEP_BYTES);
                                let tmp = path.with_extension("log.tmp");
                                if fs::write(&tmp, &kept).is_ok() {
                                    let _ = fs::rename(&tmp, &path);
                                }
                            }
                        }
                        LogCmd::Clear => {
                            let _ = fs::write(&path, b"");
                        }
                    }
                }
            });
        tx
    })
}

pub fn info(message: &str) {
    let ts = local_hms_millis();
    let line = format!("[{ts}] LanguageSwitcher {message}\n");
    let _ = sender().send(LogCmd::Line(line));
}

pub fn trim_if_needed() {
    let _ = sender().send(LogCmd::Trim);
}

pub fn clear_file() {
    let _ = sender().send(LogCmd::Clear);
}

pub fn trimmed_tail(data: &[u8], keep_bytes: usize) -> Vec<u8> {
    if data.len() <= keep_bytes {
        return data.to_vec();
    }
    let mut start = data.len() - keep_bytes;
    if start > 0 && data[start - 1] != b'\n' {
        let mut i = start;
        while i < data.len() && data[i] != b'\n' {
            i += 1;
        }
        if i < data.len() {
            start = i + 1;
        }
    }
    data[start..].to_vec()
}
