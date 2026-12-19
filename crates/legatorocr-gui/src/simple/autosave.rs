//! Saving the corrections as they are made.
//!
//! Every file that is made from words is written again from the corrected words, each one through
//! a temporary file and a rename, so a crash or a full disk leaves the previous version whole. A
//! file that someone else changed since we wrote it (opened and edited in Word, say) is not
//! replaced: the corrections go to a new name beside it and the person is told.

use super::model::{free_stem, OutFormat};
use legatorocr_engine::retext::{self, PageText};
use legatorocr_engine::write_atomic;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::time::SystemTime;

/// What the files looked like when we last wrote them.
#[derive(Clone, Debug, PartialEq)]
struct Seen {
    len: u64,
    modified: Option<SystemTime>,
}

fn look(p: &Path) -> Option<Seen> {
    let m = std::fs::metadata(p).ok()?;
    Some(Seen {
        len: m.len(),
        modified: m.modified().ok(),
    })
}

/// The files made from words, with what we wrote last into each.
#[derive(Clone, Debug, Default)]
pub struct Targets {
    files: Vec<(OutFormat, PathBuf)>,
    seen: HashMap<PathBuf, Seen>,
}

impl Targets {
    /// `files` are what the first run wrote (the PDF, which is not made from words, is not kept).
    pub fn new(files: &[(OutFormat, PathBuf)]) -> Targets {
        let files: Vec<(OutFormat, PathBuf)> = files
            .iter()
            .filter(|(f, _)| f.text().is_some())
            .cloned()
            .collect();
        let seen = files
            .iter()
            .filter_map(|(_, p)| Some((p.clone(), look(p)?)))
            .collect();
        Targets { files, seen }
    }

    pub fn files(&self) -> &[(OutFormat, PathBuf)] {
        &self.files
    }
}

/// What one save did.
#[derive(Clone, Debug, Default)]
pub struct Saved {
    pub when: Option<SystemTime>,
    pub written: Vec<(OutFormat, PathBuf)>,
    /// A file was changed by someone else: (format, the file that was left alone, the new file).
    pub moved: Vec<(OutFormat, PathBuf, PathBuf)>,
    pub errors: Vec<(OutFormat, String)>,
    /// The revision of the text this save was made from.
    pub revision: u64,
}

#[cfg(test)]
impl Saved {
    pub fn ok(&self) -> bool {
        self.errors.is_empty()
    }
}

/// Write every text file again from `pages`.
pub fn write_all(
    pages: &[PageText],
    title: &str,
    lang: &str,
    targets: &mut Targets,
    revision: u64,
) -> Saved {
    let mut out = Saved {
        revision,
        ..Saved::default()
    };
    for idx in 0..targets.files.len() {
        let (f, path) = targets.files[idx].clone();
        let Some(tf) = f.text() else { continue };
        let bytes = match retext::render(tf, pages, title, lang) {
            Ok(b) => b,
            Err(e) => {
                out.errors.push((f, e));
                continue;
            }
        };
        // changed by someone else since our last write: leave it alone
        let mut dest = path.clone();
        if let Some(was) = targets.seen.get(&path) {
            if look(&path).is_some_and(|now| now != *was) {
                let dir = path.parent().unwrap_or_else(|| Path::new("."));
                let stem = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let fresh = free_stem(dir, &stem, &[f.ext()]);
                dest = dir.join(format!("{fresh}.{}", f.ext()));
            }
        }
        match write_atomic(&dest, &bytes) {
            Ok(()) => {
                if dest != path {
                    out.moved.push((f, path.clone(), dest.clone()));
                    targets.files[idx].1 = dest.clone();
                }
                if let Some(s) = look(&dest) {
                    targets.seen.insert(dest.clone(), s);
                }
                out.written.push((f, dest));
            }
            Err(e) => out.errors.push((f, format!("{}: {e}", dest.display()))),
        }
    }
    out.when = Some(SystemTime::now());
    out
}

/// One save at a time in the background; a newer request waits for the running one.
pub struct Saver {
    targets: Arc<Mutex<Targets>>,
    running: bool,
    rx: Option<mpsc::Receiver<Saved>>,
}

impl Saver {
    pub fn new(targets: Targets) -> Saver {
        Saver {
            targets: Arc::new(Mutex::new(targets)),
            running: false,
            rx: None,
        }
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn targets(&self) -> Targets {
        self.targets.lock().map(|t| t.clone()).unwrap_or_default()
    }

    /// Start a save unless one is running. Returns whether it started.
    pub fn start(
        &mut self,
        pages: Vec<PageText>,
        title: String,
        lang: String,
        revision: u64,
        ctx: Option<eframe::egui::Context>,
    ) -> bool {
        if self.running {
            return false;
        }
        let (tx, rx) = mpsc::channel();
        let targets = self.targets.clone();
        std::thread::spawn(move || {
            let saved = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut t = targets.lock().unwrap_or_else(|e| e.into_inner());
                write_all(&pages, &title, &lang, &mut t, revision)
            }))
            .unwrap_or_else(|_| Saved {
                errors: vec![(OutFormat::Txt, "internal error".to_string())],
                revision,
                ..Saved::default()
            });
            let _ = tx.send(saved);
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
        self.rx = Some(rx);
        self.running = true;
        true
    }

    /// The result of the save that finished, if one did.
    pub fn poll(&mut self) -> Option<Saved> {
        let rx = self.rx.as_ref()?;
        match rx.try_recv() {
            Ok(s) => {
                self.running = false;
                self.rx = None;
                Some(s)
            }
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.running = false;
                self.rx = None;
                None
            }
        }
    }

    /// Wait for the save in progress (when the window is closing).
    pub fn finish(&mut self) -> Option<Saved> {
        let rx = self.rx.take()?;
        self.running = false;
        rx.recv().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use legatorocr_core::Word;

    fn pages(text: &str) -> Vec<PageText> {
        let mut x = 0;
        let words = text
            .split_whitespace()
            .map(|t| {
                let w = Word {
                    text: t.into(),
                    x,
                    y: 10,
                    w: 10 * t.chars().count() as u32,
                    h: 30,
                    conf: 90.0,
                    line: 0,
                };
                x += w.w + 10;
                w
            })
            .collect();
        vec![PageText {
            words,
            width: 600,
            height: 800,
            dpi: 300,
            ..PageText::default()
        }]
    }

    fn tmp(name: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("legatorocr-autosave-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn every_text_file_follows_the_corrected_words() {
        let d = tmp("follow");
        let (txt, md) = (d.join("a.txt"), d.join("a.md"));
        let mut t = Targets::new(&[
            (OutFormat::Txt, txt.clone()),
            (OutFormat::Markdown, md.clone()),
            (OutFormat::Pdf, d.join("a.pdf")),
        ]);
        assert_eq!(t.files().len(), 2, "the PDF is not made from words");
        let s = write_all(&pages("Salut lume"), "a", "ro", &mut t, 1);
        assert!(
            s.ok() && s.written.len() == 2 && s.moved.is_empty(),
            "{s:?}"
        );
        assert!(std::fs::read_to_string(&txt)
            .unwrap()
            .contains("Salut lume"));
        // a second save replaces our own file without a fuss
        let s = write_all(&pages("Salut lume nouă"), "a", "ro", &mut t, 2);
        assert!(s.ok() && s.moved.is_empty(), "{s:?}");
        assert!(std::fs::read_to_string(&txt).unwrap().contains("lume nouă"));
        assert!(std::fs::read_to_string(&md).unwrap().contains("lume nouă"));
        assert_eq!(s.revision, 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_file_someone_else_changed_is_not_replaced() {
        let d = tmp("mine");
        let txt = d.join("a.txt");
        let mut t = Targets::new(&[(OutFormat::Txt, txt.clone())]);
        write_all(&pages("unu"), "a", "ro", &mut t, 1);
        // the person edits the file in another program
        std::fs::write(
            &txt,
            "scris de mână, mult mai lung decât ce a scris programul",
        )
        .unwrap();
        let s = write_all(&pages("doi"), "a", "ro", &mut t, 2);
        assert_eq!(s.moved.len(), 1, "{s:?}");
        let (_, kept, fresh) = &s.moved[0];
        assert_eq!(kept, &txt);
        assert!(fresh.file_name().unwrap().to_string_lossy().contains("(2)"));
        assert!(std::fs::read_to_string(&txt)
            .unwrap()
            .starts_with("scris de mână"));
        assert!(std::fs::read_to_string(fresh).unwrap().contains("doi"));
        // later saves go on into the new file
        let s = write_all(&pages("trei"), "a", "ro", &mut t, 3);
        assert!(s.moved.is_empty(), "{s:?}");
        assert!(std::fs::read_to_string(fresh).unwrap().contains("trei"));
        assert!(std::fs::read_to_string(&txt)
            .unwrap()
            .starts_with("scris de mână"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_deleted_file_is_made_again_and_an_empty_text_is_an_error_not_an_empty_file() {
        let d = tmp("gone");
        let txt = d.join("a.txt");
        let mut t = Targets::new(&[(OutFormat::Txt, txt.clone())]);
        write_all(&pages("unu"), "a", "ro", &mut t, 1);
        std::fs::remove_file(&txt).unwrap();
        let s = write_all(&pages("doi"), "a", "ro", &mut t, 2);
        assert!(s.ok() && s.moved.is_empty(), "{s:?}");
        assert!(std::fs::read_to_string(&txt).unwrap().contains("doi"));
        let s = write_all(&pages(""), "a", "ro", &mut t, 3);
        assert_eq!(s.errors.len(), 1);
        assert!(
            std::fs::read_to_string(&txt).unwrap().contains("doi"),
            "the last good file stays"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_background_saver_runs_one_save_at_a_time() {
        let d = tmp("bg");
        let txt = d.join("a.txt");
        let mut sv = Saver::new(Targets::new(&[(OutFormat::Txt, txt.clone())]));
        assert!(sv.start(pages("unu"), "a".into(), "ro".into(), 1, None));
        assert!(sv.is_running());
        let mut got = None;
        for _ in 0..200 {
            if let Some(s) = sv.poll() {
                got = Some(s);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let s = got.expect("the save finishes");
        assert!(s.ok() && s.revision == 1);
        assert!(!sv.is_running());
        assert!(sv.start(pages("doi"), "a".into(), "ro".into(), 2, None));
        let s = sv.finish().expect("finish waits for the save");
        assert_eq!(s.revision, 2);
        assert!(std::fs::read_to_string(&txt).unwrap().contains("doi"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
