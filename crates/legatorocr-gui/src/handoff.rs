//! One window for a stream of scan folders.
//!
//! A program that photographs a book page by page (PORUMBEL, for instance) wants every
//! finished folder to appear in the LegatorOCR window that is already open, not in a new
//! window each time. No sockets and no extra dependencies are needed for that:
//!
//! * a running window writes a heartbeat file `alive` (unix time) every two seconds into the
//!   hand-off folder, next to its settings;
//! * `legatorocr-gui --reuse FOLDER…` looks at the heartbeat. If it is fresh, the folder
//!   names go into a new request file `req-*.txt` and this process exits; the running window
//!   picks the file up, adds the pictures and comes to the front. If there is no fresh
//!   heartbeat, the process just starts as usual and becomes the window that others feed.
//!
//! Only folders and files that exist are taken from a request, and a request is just a list of
//! paths: the same as dropping them on the window.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A heartbeat older than this means no window is listening.
const FRESH_SECS: u64 = 8;
/// Requests older than this are dropped without being read.
const STALE_SECS: u64 = 600;
const MAX_REQUEST_BYTES: u64 = 64 * 1024;
const MAX_PATHS: usize = 64;

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Where hand-off files live: a `handoff` folder next to the settings file.
pub fn default_dir() -> Option<PathBuf> {
    crate::settings::config_path()?
        .parent()
        .map(|d| d.join("handoff"))
}

fn write_atomic_text(path: &Path, text: &str) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

pub fn beat(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    write_atomic_text(
        &dir.join("alive"),
        &format!("{} {}\n", now(), std::process::id()),
    )
}

/// Is a window listening in `dir`?
pub fn alive(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join("alive"))
        .ok()
        .and_then(|t| {
            t.split_whitespace()
                .next()
                .and_then(|s| s.parse::<u64>().ok())
        })
        .is_some_and(|t| now().saturating_sub(t) <= FRESH_SECS && t <= now() + 5)
}

/// Hand `paths` to a running window. `false` = nobody is listening (start normally).
pub fn forward_to(dir: &Path, paths: &[PathBuf]) -> bool {
    if paths.is_empty() || !alive(dir) {
        return false;
    }
    let mut text = String::new();
    for p in paths.iter().take(MAX_PATHS) {
        let abs = std::fs::canonicalize(p).unwrap_or_else(|_| p.clone());
        let s = abs.to_string_lossy();
        if s.contains('\n') || s.contains('\r') {
            continue; // a path cannot be written one per line
        }
        text.push_str(&s);
        text.push('\n');
    }
    if text.is_empty() {
        return false;
    }
    let name = format!(
        "req-{}-{}.txt",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0),
        std::process::id()
    );
    write_atomic_text(&dir.join(name), &text).is_ok()
}

pub fn forward(paths: &[PathBuf]) -> bool {
    default_dir().is_some_and(|d| forward_to(&d, paths))
}

/// Paths from the requests waiting in `dir` (oldest first); the request files are removed.
pub fn take_from(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut reqs: Vec<(String, PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            (n.starts_with("req-") && n.ends_with(".txt")).then(|| (n, e.path()))
        })
        .collect();
    reqs.sort();
    let mut out = Vec::new();
    for (_, p) in reqs {
        let md = std::fs::metadata(&p).ok();
        let fresh = md
            .as_ref()
            .and_then(|m| m.modified().ok())
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_none_or(|age| age < Duration::from_secs(STALE_SECS));
        let small = md.as_ref().is_some_and(|m| m.len() <= MAX_REQUEST_BYTES);
        if fresh && small {
            if let Ok(text) = std::fs::read_to_string(&p) {
                for l in text.lines().take(MAX_PATHS) {
                    let q = PathBuf::from(l.trim());
                    if q.is_absolute() && q.exists() {
                        out.push(q);
                    }
                }
            }
        }
        let _ = std::fs::remove_file(&p);
    }
    out
}

pub fn take() -> Vec<PathBuf> {
    default_dir().map(|d| take_from(&d)).unwrap_or_default()
}

/// Start the heartbeat of this window (a background thread; stops with the process).
pub fn start_heartbeat() {
    let Some(dir) = default_dir() else { return };
    if beat(&dir).is_err() {
        return;
    }
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(2));
        let _ = beat(&dir);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lgr-handoff-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn nobody_listening_means_start_normally() {
        let d = tmp("none");
        let scan = tmp("none-scan");
        assert!(!forward_to(&d, std::slice::from_ref(&scan)));
        // an old heartbeat is as good as none
        std::fs::write(d.join("alive"), format!("{} 1\n", now() - 60)).unwrap();
        assert!(!alive(&d));
        assert!(!forward_to(&d, &[scan]));
    }

    #[test]
    fn a_folder_reaches_the_running_window_once() {
        let d = tmp("go");
        let scan = tmp("go-scan");
        beat(&d).unwrap();
        assert!(alive(&d));
        assert!(forward_to(&d, std::slice::from_ref(&scan)));
        let got = take_from(&d);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0], std::fs::canonicalize(&scan).unwrap());
        assert!(take_from(&d).is_empty(), "a request is consumed");
    }

    #[test]
    fn requests_arrive_in_order_and_junk_is_dropped() {
        let d = tmp("order");
        let a = tmp("order-a");
        let b = tmp("order-b");
        beat(&d).unwrap();
        assert!(forward_to(&d, std::slice::from_ref(&a)));
        std::thread::sleep(Duration::from_millis(5));
        assert!(forward_to(&d, std::slice::from_ref(&b)));
        // hand-made requests: relative path, missing path, oversize file
        std::fs::write(
            d.join("req-0-x.txt"),
            "relative/dir\n/nonexistent/for/sure\n",
        )
        .unwrap();
        std::fs::write(d.join("req-1-y.txt"), vec![b'a'; 100_000]).unwrap();
        std::fs::write(d.join("other.txt"), "x").unwrap();
        let got = take_from(&d);
        let canon = |p: &PathBuf| std::fs::canonicalize(p).unwrap();
        assert_eq!(got, vec![canon(&a), canon(&b)]);
        assert!(
            d.join("other.txt").exists(),
            "unrelated files are left alone"
        );
        assert!(
            !d.join("req-1-y.txt").exists(),
            "oversize request is removed"
        );
    }

    #[test]
    fn a_future_heartbeat_does_not_count() {
        let d = tmp("future");
        std::fs::write(d.join("alive"), format!("{} 1\n", now() + 3600)).unwrap();
        assert!(!alive(&d));
    }
}
