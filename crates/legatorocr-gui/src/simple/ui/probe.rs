//! A self-test of the simple mode for automated GUI checks.
//!
//! `LEGATOROCR_GUI_SIMPLE_SHOTS=<dir>` makes the window walk through its screens by itself: the
//! options, the options with everything opened (also in the high-contrast and the dark look), the
//! options in a narrow window, the conversion, the result (editing, preview, files), a correction
//! that is typed and must reach the files without any button, and the dark and the narrow result.
//! A picture of each screen is saved
//! in `<dir>`, and lines starting with `SIMPLE-PROBE:` say what was found. The pages come from
//! the command line, like for any start of the program.

use super::{Env, State};
use crate::simple::model::OutFormat;
use eframe::egui;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A window tall enough to show the options with everything opened.
const TALL: egui::Vec2 = egui::Vec2::new(1280.0, 1500.0);
/// A window as narrow as a phone held upright (the text must reflow, not be cut).
const NARROW: egui::Vec2 = egui::Vec2::new(520.0, 860.0);

/// Frames a screen is left alone before it is photographed (fonts, layout and animations settle).
const SETTLE: u32 = 10;
/// Frames the whole walk may take before it is given up.
const GIVE_UP: u32 = 30_000;
/// How long a typed correction may take to reach the files.
const SAVE_WITHIN: Duration = Duration::from_secs(10);
const TYPED: &str = " PROBE";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Setup,
    SetupMore,
    Contrast,
    Dark,
    Narrow,
    Working,
    Edit,
    Preview,
    Files,
    Typed,
    Edited,
    EditedDark,
    ResultNarrow,
    Finish,
}

pub struct Probe {
    dir: PathBuf,
    stage: Stage,
    frames: u32,
    total: u32,
    pending: Option<Arc<AtomicBool>>,
    typed_at: Option<Instant>,
    failures: u32,
    /// The size of the window at the start.
    usual: Option<egui::Vec2>,
    lit: bool,
}

impl Probe {
    pub fn from_env() -> Option<Probe> {
        let dir = PathBuf::from(std::env::var_os("LEGATOROCR_GUI_SIMPLE_SHOTS")?);
        let _ = std::fs::create_dir_all(&dir);
        Some(Probe {
            dir,
            stage: Stage::Setup,
            frames: 0,
            total: 0,
            pending: None,
            typed_at: None,
            failures: 0,
            usual: None,
            lit: false,
        })
    }

    fn say(&self, what: &str) {
        println!("SIMPLE-PROBE: {what}");
    }

    fn fail(&mut self, what: &str) {
        self.failures += 1;
        println!("SIMPLE-PROBE: FAIL {what}");
    }

    fn next(&mut self, stage: Stage) {
        self.stage = stage;
        self.frames = 0;
        self.pending = None;
    }

    /// Photograph the screen once it has settled; true when the picture is on disk.
    fn shoot(&mut self, ctx: &egui::Context, name: &str) -> bool {
        ctx.request_repaint();
        if let Some(flag) = &self.pending {
            if flag.load(Ordering::Relaxed) {
                self.pending = None;
                self.frames = 0;
                self.say(&format!("saved {name}"));
                return true;
            }
            return false;
        }
        self.frames += 1;
        if self.frames >= SETTLE {
            let flag = Arc::new(AtomicBool::new(false));
            let (path, done) = (self.dir.join(name), flag.clone());
            ctx.request_screenshot(move |img| {
                let [w, h] = img.size;
                let mut buf = Vec::with_capacity(w * h * 4);
                for p in &img.pixels {
                    buf.extend_from_slice(&p.to_array());
                }
                if let Some(rgba) = image::RgbaImage::from_raw(w as u32, h as u32, buf) {
                    let _ = rgba.save(&path);
                }
                done.store(true, Ordering::Relaxed);
            });
            self.pending = Some(flag);
        }
        false
    }
}

impl State {
    /// Called at the end of every frame while the self-test is on.
    pub(super) fn probe_frame(&mut self, ctx: &egui::Context, env: &Env) {
        let Some(mut p) = self.probe.take() else {
            return;
        };
        self.probe_step(&mut p, ctx, env);
        self.probe = Some(p);
    }

    fn probe_step(&mut self, p: &mut Probe, ctx: &egui::Context, env: &Env) {
        p.total += 1;
        if p.total > GIVE_UP && p.stage != Stage::Finish {
            let at = format!("stopped waiting in stage {:?}", p.stage);
            p.fail(&at);
            p.next(Stage::Finish);
        }
        if let Some(e) = &self.error {
            let e = e.clone();
            p.fail(&format!("the conversion failed: {e}"));
            p.next(Stage::Finish);
            self.error = None;
        }
        match p.stage {
            Stage::Setup => {
                if !p.lit {
                    // the look follows the system by default; the first pictures are the light one
                    p.lit = true;
                    ctx.set_theme(egui::Theme::Light);
                    p.usual = ctx.input(|i| i.viewport().inner_rect.map(|r| r.size()));
                }
                if env.pages.is_empty() || self.running.is_some() || self.done.is_some() {
                    ctx.request_repaint();
                    return;
                }
                if p.shoot(ctx, "1-setup.png") {
                    self.more_open = true;
                    self.more_formats = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(TALL));
                    p.next(Stage::SetupMore);
                }
            }
            Stage::SetupMore => {
                if p.shoot(ctx, "2-setup-more.png") {
                    self.prefs.high_contrast = true;
                    p.next(Stage::Contrast);
                }
            }
            Stage::Contrast => {
                if p.shoot(ctx, "3-setup-contrast.png") {
                    self.prefs.high_contrast = false;
                    ctx.set_theme(egui::Theme::Dark);
                    p.next(Stage::Dark);
                }
            }
            Stage::Dark => {
                if p.shoot(ctx, "4-setup-dark.png") {
                    ctx.set_theme(egui::Theme::Light);
                    self.more_open = false;
                    self.more_formats = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(NARROW));
                    p.next(Stage::Narrow);
                }
            }
            Stage::Narrow => {
                if p.shoot(ctx, "5-setup-narrow.png") {
                    if let Some(size) = p.usual {
                        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
                    }
                    self.prefs.set_format(OutFormat::Txt, true);
                    self.start(ctx, env);
                    p.say("conversion started");
                    p.next(Stage::Working);
                }
            }
            Stage::Working => {
                if self.done.is_some() {
                    p.say("the conversion ended before the working screen could be photographed");
                    p.next(Stage::Edit);
                } else if self.running.is_some() && p.shoot(ctx, "6-working.png") {
                    p.next(Stage::Edit);
                }
            }
            Stage::Edit => {
                let Some(d) = self.done.as_mut() else {
                    ctx.request_repaint_after(Duration::from_millis(100));
                    return;
                };
                if p.frames == 0 && p.pending.is_none() {
                    let o = &d.out;
                    p.say(&format!(
                        "converted: {} page(s), {} word(s), {} file(s), language {}, {:.1} s",
                        o.pages.len(),
                        o.words,
                        o.files.len(),
                        o.lang_tag,
                        o.secs
                    ));
                }
                if p.shoot(ctx, "7-result-edit.png") {
                    d.probe_tab(1);
                    p.next(Stage::Preview);
                }
            }
            Stage::Preview => {
                let Some(d) = self.done.as_mut() else { return };
                if p.shoot(ctx, "8-result-preview.png") {
                    d.probe_tab(2);
                    p.next(Stage::Files);
                }
            }
            Stage::Files => {
                let Some(d) = self.done.as_mut() else { return };
                if p.shoot(ctx, "9-result-files.png") {
                    d.probe_tab(0);
                    d.probe_type(TYPED);
                    p.typed_at = Some(Instant::now());
                    p.next(Stage::Typed);
                }
            }
            Stage::Typed => {
                let Some(d) = self.done.as_ref() else { return };
                ctx.request_repaint_after(Duration::from_millis(100));
                let txt = d
                    .out
                    .files
                    .iter()
                    .find(|(f, _)| *f == OutFormat::Txt)
                    .map(|(_, path)| path.clone());
                let found = txt
                    .as_ref()
                    .and_then(|path| std::fs::read_to_string(path).ok())
                    .is_some_and(|t| t.contains(TYPED.trim()));
                let waited = p.typed_at.map(|t| t.elapsed()).unwrap_or_default();
                if found {
                    p.say(&format!(
                        "autosave: the typed correction reached the text file after {} ms",
                        waited.as_millis()
                    ));
                    p.next(Stage::Edited);
                } else if waited > SAVE_WITHIN {
                    p.fail("autosave: the typed correction never reached the text file");
                    p.next(Stage::Edited);
                }
            }
            Stage::Edited => {
                if p.shoot(ctx, "10-result-edited.png") {
                    ctx.set_theme(egui::Theme::Dark);
                    p.next(Stage::EditedDark);
                }
            }
            Stage::EditedDark => {
                if p.shoot(ctx, "11-result-dark.png") {
                    ctx.set_theme(egui::Theme::Light);
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(NARROW));
                    p.next(Stage::ResultNarrow);
                }
            }
            Stage::ResultNarrow => {
                if p.shoot(ctx, "12-result-narrow.png") {
                    p.next(Stage::Finish);
                }
            }
            Stage::Finish => {
                if p.frames == 0 {
                    p.frames = 1;
                    p.say(&format!("finished, {} failure(s)", p.failures));
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}
