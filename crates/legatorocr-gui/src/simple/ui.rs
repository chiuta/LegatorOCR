//! The simple mode's window. A first-time or occasional user sees one screen at a time:
//!
//! 1. **Files**: drop or choose them.
//! 2. **Options**: two questions (what kind of document, which formats) and a big button; more
//!    choices stay behind "More options", and every option of the full window behind "Advanced".
//! 3. **Result**: the files, the text to correct beside the page picture, a preview, and the
//!    state of the automatic saving.
//!
//! The screen is derived from the state (no files / files / reading / result / error), never
//! stored, so a dropped file or a finished run can never leave the window on the wrong screen.
//! The window itself owns nothing but the pages (the app's list) and these choices; it hands
//! back [`Action`]s for what only the app can do (file dialogs, switching to the full window).

use super::model::{default_out_dir, DocType, LangChoice, OutFormat, Prefs};
use super::result::{Done, Leave};
use super::run::{self, Finished, Handle, Mode, Request};
use super::strings::s;
use super::theme::{self, Palette};
use super::widgets::{self, fill, Mark, Tone};
use crate::i18n::Lang;
use eframe::egui::{self, Align, Frame, Layout, Margin, RichText, Ui};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Duration;

/// What the Tesseract installation can do, as far as the three languages of this mode go.
pub enum Tess {
    /// No Tesseract: the built-in engine reads everything.
    Missing,
    /// Tesseract is there but lacks the data of these languages (their codes).
    Partial(Vec<&'static str>),
    Full,
}

/// What the window needs to know about the app, every frame.
pub struct Env<'a> {
    pub lang: Lang,
    /// The pages the app holds (`file.pdf#3` names page 3 of a PDF).
    pub pages: &'a [PathBuf],
    pub tesseract: &'a str,
    pub osd: bool,
    pub tess: Tess,
}

/// What the app has to do for the window.
#[derive(Debug, PartialEq)]
pub enum Action {
    /// Open the file dialog; `add` keeps the pages already there.
    PickFiles {
        add: bool,
    },
    PickFolder,
    ClearPages,
    /// Forget the first `n` pages (the ones the shown result was made from).
    DropOldPages(usize),
    /// Switch to the full window; `apply` also hands over the choices made here.
    Advanced {
        apply: bool,
    },
    SetLang(Lang),
    /// `+0.1`, `-0.1`, or `0.0` for the default.
    Zoom(f32),
    PrefsChanged,
}

mod probe;

#[cfg(test)]
mod keys;

/// The height kept at the foot of the options for the button that starts the work.
const GO_BAR_HEIGHT: f32 = 84.0;

struct Running {
    handle: Handle,
}

pub struct State {
    pub prefs: Prefs,
    lang: Lang,
    pal: Palette,
    running: Option<Running>,
    done: Option<Box<Done>>,
    error: Option<String>,
    /// A line shown on the options screen (the run was stopped).
    note: Option<&'static str>,
    more_open: bool,
    more_formats: bool,
    work_seq: u32,
    work: Option<PathBuf>,
    /// The self-test for automated GUI checks (`LEGATOROCR_GUI_SIMPLE_SHOTS`).
    probe: Option<probe::Probe>,
}

impl Default for State {
    fn default() -> Self {
        State::new(Prefs::default())
    }
}

impl State {
    pub fn new(prefs: Prefs) -> State {
        State {
            pal: Palette::pick(prefs.high_contrast, false),
            prefs,
            lang: Lang::Ro,
            running: None,
            done: None,
            error: None,
            note: None,
            more_open: false,
            more_formats: false,
            work_seq: 0,
            work: None,
            probe: probe::Probe::from_env(),
        }
    }

    /// A run, a PDF update or a save is in progress (the window must not be left now).
    pub fn busy(&self) -> bool {
        self.running.is_some() || self.done.as_ref().is_some_and(|d| d.busy())
    }

    /// Write what is typed but not yet saved (the window is closing, or the full window opens).
    pub fn flush(&mut self) {
        if let Some(d) = self.done.as_mut() {
            d.flush();
        }
    }

    /// The choices made here, for the full window: the pages' kind and the language.
    pub fn handover(&self) -> (DocType, Vec<String>) {
        let langs = self
            .prefs
            .lang
            .ocr_lang()
            .split('+')
            .map(str::to_string)
            .collect();
        (self.prefs.doc_type, langs)
    }

    fn step(&self, env: &Env) -> usize {
        if self.running.is_some() || self.done.is_some() || self.error.is_some() {
            3
        } else if env.pages.is_empty() {
            1
        } else {
            2
        }
    }

    /// One frame of the window. Fills the whole of `ui`.
    pub fn show(&mut self, ui: &mut Ui, env: &Env) -> Vec<Action> {
        let ctx = ui.ctx().clone();
        let mut acts = Vec::new();
        self.lang = env.lang;
        self.pal = Palette::pick(self.prefs.high_contrast, ctx.theme() == egui::Theme::Dark);
        let pal = self.pal;
        theme::apply(ui.style_mut(), &pal);
        let before = self.prefs.clone();
        self.poll(&ctx);

        egui::Panel::top("simple_top")
            .frame(
                Frame::new()
                    .fill(pal.surface)
                    .stroke(egui::Stroke::new(1.0, pal.border))
                    .inner_margin(Margin::symmetric(16, 8)),
            )
            .show(ui, |ui| self.top(ui, env, &mut acts));
        egui::Panel::bottom("simple_bottom")
            .frame(
                Frame::new()
                    .fill(pal.surface)
                    .stroke(egui::Stroke::new(1.0, pal.border))
                    .inner_margin(Margin::symmetric(16, 6)),
            )
            .show(ui, |ui| {
                let t = fill(
                    s(self.lang, "simple.footer"),
                    &[("version", env!("CARGO_PKG_VERSION").to_string())],
                );
                ui.label(RichText::new(t).size(theme::SMALL).color(pal.weak));
            });
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(pal.bg)
                    .inner_margin(Margin::symmetric(24, 16)),
            )
            .show(ui, |ui| self.body(ui, &ctx, env, &mut acts));

        if self.prefs != before {
            acts.push(Action::PrefsChanged);
        }
        if self.probe.is_some() {
            self.probe_frame(&ctx, env);
        }
        acts
    }

    // ------------------------------------------------------------------------------ plumbing

    fn poll(&mut self, ctx: &egui::Context) {
        let Some(r) = self.running.as_ref() else {
            return;
        };
        match r.handle.rx.try_recv() {
            Ok(Ok(Finished::Converted(o))) => {
                self.running = None;
                self.done = Some(Box::new(Done::new(*o)));
            }
            Ok(Ok(Finished::PdfUpdated)) => self.running = None,
            Ok(Err(e)) => {
                self.running = None;
                if e == "cancelled" {
                    self.note = Some("simple.work.stopped");
                } else {
                    self.error = Some(e);
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(250));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.running = None;
                self.error = Some("internal error".to_string());
            }
        }
    }

    fn fresh_work(&mut self) -> PathBuf {
        if let Some(old) = self.work.take() {
            let _ = std::fs::remove_dir_all(old);
        }
        self.work_seq += 1;
        let d = legatorocr_engine::archive::work_dir().join(format!("simple-{}", self.work_seq));
        let _ = std::fs::create_dir_all(&d);
        self.work = Some(d.clone());
        d
    }

    fn start(&mut self, ctx: &egui::Context, env: &Env) {
        self.done = None;
        self.error = None;
        self.note = None;
        let work = self.fresh_work();
        let req = Request::new(
            env.pages.to_vec(),
            self.prefs.clone(),
            env.tesseract.to_string(),
            env.osd,
            work,
        );
        let handle = run::start(req.clone(), Mode::Full, Some(ctx.clone()));
        self.running = Some(Running { handle });
    }

    // ----------------------------------------------------------------------------------- chrome

    fn top(&mut self, ui: &mut Ui, env: &Env, acts: &mut Vec<Action>) {
        let pal = self.pal;
        let lang = self.lang;
        let step = self.step(env);
        let busy = self.busy();
        let wide = ui.available_width() > 900.0;

        let steps = |ui: &mut Ui| {
            for (n, key) in [
                (1, "simple.step.files"),
                (2, "simple.step.options"),
                (3, "simple.step.result"),
            ] {
                let t = format!("{n}. {}", s(lang, key));
                let r = if n == step {
                    ui.label(RichText::new(t).strong().underline().color(pal.accent))
                } else {
                    ui.label(RichText::new(t).color(pal.weak))
                };
                let spoken = fill(
                    s(lang, "simple.step.of"),
                    &[("n", n.to_string()), ("name", s(lang, key).to_string())],
                );
                let current = n == step;
                r.widget_info(move || {
                    let mut i = egui::WidgetInfo::labeled(
                        egui::Role::Label,
                        true,
                        if current {
                            format!("{spoken} (*)")
                        } else {
                            spoken.clone()
                        },
                    );
                    i.selected = Some(current);
                    i
                });
            }
        };

        let mut controls = |ui: &mut Ui| {
            if widgets::button(ui, &pal, s(lang, "simple.app.advanced"), false, !busy).clicked() {
                acts.push(Action::Advanced { apply: false });
            }
            let cur = Lang::ALL
                .iter()
                .find(|(l, _, _)| *l == lang)
                .map(|(_, _, n)| *n)
                .unwrap_or("");
            let combo = egui::ComboBox::from_id_salt("simple_ui_lang")
                .selected_text(cur)
                .width(140.0)
                .show_ui(ui, |ui| {
                    for (l, _, name) in Lang::ALL {
                        if ui.selectable_label(lang == l, name).clicked() {
                            acts.push(Action::SetLang(l));
                        }
                    }
                });
            let name = s(lang, "simple.app.lang");
            combo
                .response
                .widget_info(move || egui::WidgetInfo::labeled(egui::Role::ComboBox, true, name));
            theme::ring(ui, &combo.response, &pal);
            widgets::check(
                ui,
                &pal,
                &mut self.prefs.high_contrast,
                s(lang, "simple.app.contrast"),
            );
            if widgets::small_button(ui, &pal, "A+", s(lang, "simple.app.text_larger")).clicked() {
                acts.push(Action::Zoom(0.1));
            }
            if widgets::small_button(ui, &pal, "A-", s(lang, "simple.app.text_smaller")).clicked() {
                acts.push(Action::Zoom(-0.1));
            }
        };

        if wide {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("LegatorOCR")
                        .size(theme::SUBHEADING)
                        .strong()
                        .color(pal.text),
                );
                ui.add_space(16.0);
                steps(ui);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // right to left: added last = leftmost
                    let mut flip = |ui: &mut Ui| controls(ui);
                    flip(ui);
                });
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("LegatorOCR")
                        .size(theme::SUBHEADING)
                        .strong()
                        .color(pal.text),
                );
                steps(ui);
            });
            ui.horizontal_wrapped(|ui| controls(ui));
        }
    }

    fn body(&mut self, ui: &mut Ui, ctx: &egui::Context, env: &Env, acts: &mut Vec<Action>) {
        if self.running.is_some() {
            self.working(ui, env);
        } else if self.done.is_some() {
            self.result(ui, env, acts);
        } else if self.error.is_some() {
            self.failed(ui, acts);
        } else if env.pages.is_empty() {
            self.start_screen(ui, ctx, acts);
        } else {
            self.setup(ui, ctx, env, acts);
        }
    }

    // ------------------------------------------------------------------------------- 1: files

    fn start_screen(&mut self, ui: &mut Ui, ctx: &egui::Context, acts: &mut Vec<Action>) {
        let pal = self.pal;
        let lang = self.lang;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                column(ui, 760.0, |ui| {
                    ui.add_space(8.0);
                    widgets::heading(ui, &pal, s(lang, "simple.start.title"), 1);
                    ui.label(s(lang, "simple.start.lead"));
                    ui.add_space(8.0);

                    let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
                    let edge = if hovering { pal.accent } else { pal.border };
                    let zone = Frame::new()
                        .fill(if hovering { pal.alt } else { pal.surface })
                        .corner_radius(egui::CornerRadius::same(14))
                        .inner_margin(Margin::symmetric(24, 28))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    RichText::new(s(lang, "simple.start.drop"))
                                        .size(theme::SUBHEADING)
                                        .strong(),
                                );
                                ui.add_space(6.0);
                                if widgets::button(
                                    ui,
                                    &pal,
                                    s(lang, "simple.start.pick"),
                                    true,
                                    true,
                                )
                                .clicked()
                                {
                                    acts.push(Action::PickFiles { add: false });
                                }
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(s(lang, "simple.start.formats"))
                                        .size(theme::SMALL)
                                        .color(pal.weak),
                                );
                            });
                        });
                    let r = zone.response.rect;
                    // a dashed outline says "drop here" without relying on colour
                    let c = [
                        r.left_top(),
                        r.right_top(),
                        r.right_bottom(),
                        r.left_bottom(),
                        r.left_top(),
                    ];
                    ui.painter().extend(egui::Shape::dashed_line(
                        &c,
                        egui::Stroke::new(2.5, edge),
                        10.0,
                        7.0,
                    ));

                    ui.add_space(10.0);
                    ui.label(RichText::new(s(lang, "simple.start.private")).color(pal.weak));
                    ui.add_space(14.0);
                    widgets::heading(ui, &pal, s(lang, "simple.start.how"), 2);
                    for key in [
                        "simple.start.how1",
                        "simple.start.how2",
                        "simple.start.how3",
                    ] {
                        ui.label(s(lang, key));
                    }
                });
            });
    }

    // ----------------------------------------------------------------------------- 2: options

    fn setup(&mut self, ui: &mut Ui, ctx: &egui::Context, env: &Env, acts: &mut Vec<Action>) {
        let pal = self.pal;
        let lang = self.lang;
        // The button that starts the work stays in view at the foot while the options scroll. It
        // is built after them, so Tab reaches it last.
        let full = ui.available_rect_before_wrap();
        let split = (full.max.y - GO_BAR_HEIGHT).max(full.min.y);
        let body = egui::Rect::from_min_max(full.min, egui::pos2(full.max.x, split));
        let bar = egui::Rect::from_min_max(egui::pos2(full.min.x, split), full.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    column(ui, 980.0, |ui| {
                        widgets::heading(ui, &pal, s(lang, "simple.setup.title"), 1);

                        // what was chosen, and how to change it
                        let (pages, files, name) = describe(env.pages);
                        let line = if files == 1 {
                            fill(
                                s(lang, "simple.files.one"),
                                &[("name", name), ("pages", pages.to_string())],
                            )
                        } else {
                            fill(
                                s(lang, "simple.files.many"),
                                &[("files", files.to_string()), ("pages", pages.to_string())],
                            )
                        };
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(line).strong());
                            if widgets::button(
                                ui,
                                &pal,
                                s(lang, "simple.files.change"),
                                false,
                                true,
                            )
                            .clicked()
                            {
                                acts.push(Action::PickFiles { add: false });
                            }
                            if widgets::button(ui, &pal, s(lang, "simple.files.add"), false, true)
                                .clicked()
                            {
                                acts.push(Action::PickFiles { add: true });
                            }
                        });
                        if let Some(k) = self.note {
                            widgets::banner(ui, &pal, Tone::Info, s(lang, k), "");
                        }
                        match &env.tess {
                            Tess::Full => {}
                            Tess::Missing => {
                                widgets::banner(
                                    ui,
                                    &pal,
                                    Tone::Info,
                                    s(lang, "simple.engine.title"),
                                    s(lang, "simple.engine.none"),
                                );
                            }
                            Tess::Partial(codes) => {
                                let names: Vec<&str> = codes
                                    .iter()
                                    .map(|c| match *c {
                                        "ron" => s(lang, "simple.lang.ro"),
                                        "eng" => s(lang, "simple.lang.en"),
                                        _ => s(lang, "simple.lang.fr"),
                                    })
                                    .collect();
                                widgets::banner(
                                    ui,
                                    &pal,
                                    Tone::Info,
                                    s(lang, "simple.engine.title"),
                                    &fill(
                                        s(lang, "simple.engine.partial"),
                                        &[("langs", names.join(", "))],
                                    ),
                                );
                            }
                        }

                        // question 1
                        ui.add_space(8.0);
                        widgets::heading(ui, &pal, s(lang, "simple.q1"), 2);
                        let cur = self.prefs.doc_type;
                        if let Some(t) = cards(
                            ui,
                            &pal,
                            &DocType::ALL,
                            Mark::Radio,
                            |t| (s(lang, t.name_key()), s(lang, t.hint_key())),
                            |t| t == cur,
                        ) {
                            self.prefs.set_type(t);
                        }

                        // question 2
                        ui.add_space(8.0);
                        widgets::heading(ui, &pal, s(lang, "simple.q2"), 2);
                        ui.label(RichText::new(s(lang, "simple.q2.help")).color(pal.weak));
                        let common = &OutFormat::ALL[..OutFormat::COMMON];
                        let prefs = &self.prefs;
                        let hit = cards(
                            ui,
                            &pal,
                            common,
                            Mark::Check,
                            |f| (s(lang, f.name_key()), s(lang, f.hint_key())),
                            |f| prefs.has(f),
                        );
                        if let Some(f) = hit {
                            let on = !self.prefs.has(f);
                            self.prefs.set_format(f, on);
                        }
                        let rest = &OutFormat::ALL[OutFormat::COMMON..];
                        if !rest.is_empty() {
                            widgets::disclosure(
                                ui,
                                &pal,
                                &mut self.more_formats,
                                s(lang, "simple.more_formats"),
                            );
                            if self.more_formats {
                                let prefs = &self.prefs;
                                let hit = cards(
                                    ui,
                                    &pal,
                                    rest,
                                    Mark::Check,
                                    |f| (s(lang, f.name_key()), s(lang, f.hint_key())),
                                    |f| prefs.has(f),
                                );
                                if let Some(f) = hit {
                                    let on = !self.prefs.has(f);
                                    self.prefs.set_format(f, on);
                                }
                            }
                        }

                        // where the files go
                        ui.add_space(8.0);
                        let dir = self
                            .prefs
                            .out_dir
                            .clone()
                            .unwrap_or_else(|| default_out_dir(env.pages));
                        ui.horizontal_wrapped(|ui| {
                            ui.label(fill(
                                s(lang, "simple.out.where"),
                                &[("dir", dir.display().to_string())],
                            ));
                            if widgets::button(ui, &pal, s(lang, "simple.out.change"), false, true)
                                .clicked()
                            {
                                acts.push(Action::PickFolder);
                            }
                        });

                        // more options
                        widgets::disclosure(ui, &pal, &mut self.more_open, s(lang, "simple.more"));
                        if self.more_open {
                            Frame::new()
                                .fill(pal.surface)
                                .stroke(egui::Stroke::new(1.0, pal.border))
                                .corner_radius(egui::CornerRadius::same(10))
                                .inner_margin(Margin::same(14))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    self.more_options(ui, acts);
                                });
                        }

                        ui.add_space(24.0);
                    });
                });
        });
        ui.scope_builder(egui::UiBuilder::new().max_rect(bar), |ui| {
            self.go_bar(ui, ctx, env)
        });
    }

    /// The button that starts the work, with what it will make.
    fn go_bar(&mut self, ui: &mut Ui, ctx: &egui::Context, env: &Env) {
        let pal = self.pal;
        let lang = self.lang;
        let can = !self.prefs.formats.is_empty();
        let chosen: Vec<&str> = OutFormat::ALL
            .iter()
            .filter(|f| self.prefs.has(**f))
            .map(|f| s(lang, f.name_key()))
            .collect();
        ui.add_space(8.0);
        // the options above scroll beside a scroll bar: the bar keeps the same column as they have
        ui.set_max_width((ui.available_width() - ui.spacing().scroll.allocated_width()).max(0.0));
        column(ui, 980.0, |ui| {
            Frame::new()
                .fill(pal.surface)
                .stroke(egui::Stroke::new(1.0, pal.border))
                .corner_radius(egui::CornerRadius::same(10))
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        if widgets::button(ui, &pal, s(lang, "simple.go"), true, can).clicked() {
                            self.start(ctx, env);
                        }
                        if can {
                            ui.label(RichText::new(chosen.join(", ")).color(pal.weak));
                        } else {
                            ui.label(
                                RichText::new(s(lang, "simple.go.none"))
                                    .strong()
                                    .color(pal.warn_fg),
                            );
                        }
                    });
                });
        });
    }

    fn more_options(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let pal = self.pal;
        let lang = self.lang;
        ui.label(RichText::new(s(lang, "simple.opt.lang")).strong());
        let cur = self.prefs.lang;
        let combo = egui::ComboBox::from_id_salt("simple_ocr_lang")
            .selected_text(s(lang, cur.name_key()))
            .width(320.0)
            .show_ui(ui, |ui| {
                for l in LangChoice::ALL {
                    if ui
                        .selectable_label(cur == l, s(lang, l.name_key()))
                        .clicked()
                    {
                        self.prefs.lang = l;
                    }
                }
            });
        let name = s(lang, "simple.opt.lang");
        combo
            .response
            .widget_info(move || egui::WidgetInfo::labeled(egui::Role::ComboBox, true, name));
        theme::ring(ui, &combo.response, &pal);
        ui.label(
            RichText::new(s(lang, "simple.opt.lang_help"))
                .size(theme::SMALL)
                .color(pal.weak),
        );
        ui.add_space(4.0);
        widgets::check(
            ui,
            &pal,
            &mut self.prefs.careful,
            s(lang, "simple.opt.careful"),
        );
        ui.label(
            RichText::new(s(lang, "simple.opt.careful_help"))
                .size(theme::SMALL)
                .color(pal.weak),
        );
        widgets::check(
            ui,
            &pal,
            &mut self.prefs.modern_ro,
            s(lang, "simple.opt.modern"),
        );
        widgets::check(ui, &pal, &mut self.prefs.pdfa, s(lang, "simple.opt.pdfa"));
        ui.add_space(6.0);
        if widgets::button(
            ui,
            &pal,
            s(lang, "simple.opt.advanced"),
            false,
            !self.busy(),
        )
        .clicked()
        {
            acts.push(Action::Advanced { apply: true });
        }
        ui.label(
            RichText::new(s(lang, "simple.opt.advanced_help"))
                .size(theme::SMALL)
                .color(pal.weak),
        );
    }

    // ------------------------------------------------------------------------------- 3: reading

    fn working(&mut self, ui: &mut Ui, env: &Env) {
        let pal = self.pal;
        let lang = self.lang;
        let Some(r) = self.running.as_ref() else {
            return;
        };
        let done = r.handle.done.load(Ordering::Relaxed).min(r.handle.total);
        let total = r.handle.total.max(1);
        let secs = r.handle.started.elapsed().as_secs_f32();
        let cancelling = r.handle.cancel.load(Ordering::Relaxed);
        let mut stop = false;
        column(ui, 760.0, |ui| {
            ui.add_space(24.0);
            widgets::heading(ui, &pal, s(lang, "simple.work.title"), 1);
            ui.add_space(8.0);
            widgets::progress(
                ui,
                &pal,
                done as f32 / total as f32,
                &fill(
                    s(lang, "simple.work.progress"),
                    &[("done", done.to_string()), ("total", total.to_string())],
                ),
            );
            ui.add_space(6.0);
            ui.label(fill(
                s(lang, "simple.work.elapsed"),
                &[("secs", format!("{secs:.0}"))],
            ));
            if done >= 2 && done < total {
                let left = secs / done as f32 * (total - done) as f32;
                ui.label(fill(
                    s(lang, "simple.work.left"),
                    &[("secs", format!("{left:.0}"))],
                ));
            }
            ui.label(RichText::new(s(lang, "simple.work.hint")).color(pal.weak));
            ui.add_space(10.0);
            let label = if cancelling {
                s(lang, "simple.work.cancelling")
            } else {
                s(lang, "simple.work.cancel")
            };
            if widgets::button(ui, &pal, label, false, !cancelling).clicked() {
                stop = true;
            }
        });
        let _ = env;
        if stop {
            r.handle.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn failed(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let pal = self.pal;
        let lang = self.lang;
        let msg = self.error.clone().unwrap_or_default();
        let mut retry = false;
        column(ui, 760.0, |ui| {
            ui.add_space(24.0);
            widgets::banner(
                ui,
                &pal,
                Tone::Error,
                s(lang, "simple.err.title"),
                &fill(s(lang, "simple.err.detail"), &[("msg", msg)]),
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if widgets::button(ui, &pal, s(lang, "simple.err.again"), true, true).clicked() {
                    retry = true;
                }
                if widgets::button(ui, &pal, s(lang, "simple.err.change"), false, true).clicked() {
                    retry = true;
                    acts.push(Action::PickFiles { add: false });
                }
            });
        });
        if retry {
            self.error = None;
        }
    }

    // ------------------------------------------------------------------------------- 3: result

    fn result(&mut self, ui: &mut Ui, env: &Env, acts: &mut Vec<Action>) {
        let pal = self.pal;
        let lang = self.lang;
        let Some(d) = self.done.as_mut() else {
            return;
        };
        let made_from = d.out.request.pages.len();
        let newer = env.pages.len().saturating_sub(made_from);
        let go = d.show(ui, &pal, lang, newer);
        match go {
            Leave::None => {}
            Leave::Again => {
                self.done = None;
                self.note = None;
                acts.push(Action::ClearPages);
            }
            Leave::NewFiles => {
                self.done = None;
                self.note = None;
                acts.push(Action::DropOldPages(made_from));
            }
        }
    }

    /// The top bar's "Advanced" asks before leaving a result whose PDF lacks the corrections.
    pub fn may_leave(&mut self) -> bool {
        match self.done.as_mut() {
            Some(d) => d.may_leave(),
            None => true,
        }
    }
}

// ----------------------------------------------------------------------------------- helpers

/// `(pages, files, first file's name)` of the page list.
fn describe(pages: &[PathBuf]) -> (usize, usize, String) {
    let mut bases: Vec<PathBuf> = Vec::new();
    for p in pages {
        let b = legatorocr_engine::files::split_frame(p).0;
        if !bases.contains(&b) {
            bases.push(b);
        }
    }
    let name = bases
        .first()
        .and_then(|b| b.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    (pages.len(), bases.len(), name)
}

/// A column of at most `max` points, centred in the space there is.
fn column<R>(ui: &mut Ui, max: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let avail = ui.available_width();
    let w = avail.min(max);
    let left = ((avail - w) / 2.0).max(0.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(left);
        ui.vertical(|ui| {
            ui.set_width(w);
            ui.spacing_mut().item_spacing.x = 12.0;
            add(ui)
        })
        .inner
    })
    .inner
}

/// Choice cards in rows of equal height; returns the one that was clicked.
fn cards<T: Copy>(
    ui: &mut Ui,
    pal: &Palette,
    items: &[T],
    mark: Mark,
    text: impl Fn(T) -> (&'static str, &'static str),
    chosen: impl Fn(T) -> bool,
) -> Option<T> {
    let avail = ui.available_width();
    let gap = 10.0;
    let cols = if avail >= 860.0 {
        3
    } else if avail >= 540.0 {
        2
    } else {
        1
    }
    .min(items.len().max(1));
    let w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).floor();
    let mut hit = None;
    for row in items.chunks(cols) {
        let h = row
            .iter()
            .map(|&it| {
                let (t, hint) = text(it);
                widgets::card_height(ui, pal, w, t, hint)
            })
            .fold(0.0_f32, f32::max);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for &it in row {
                let (t, hint) = text(it);
                if widgets::card(ui, pal, w, h, chosen(it), mark, t, hint).clicked() {
                    hit = Some(it);
                }
            }
        });
    }
    hit
}

/// A file's size for people: `38 KB`, `2.4 MB`.
pub fn human_size(bytes: u64) -> String {
    let b = bytes as f64;
    if b < 1024.0 {
        format!("{bytes} B")
    } else if b < 1024.0 * 1024.0 {
        format!("{:.0} KB", b / 1024.0)
    } else {
        format!("{:.1} MB", b / 1024.0 / 1024.0)
    }
}

pub fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_naturally() {
        assert_eq!(human_size(0), "0 B");
        assert_eq!(human_size(1023), "1023 B");
        assert_eq!(human_size(2048), "2 KB");
        assert_eq!(human_size(5 * 1024 * 1024 + 400_000), "5.4 MB");
    }

    #[test]
    fn a_pdf_is_one_file_however_many_pages() {
        // `a.pdf#3` names page 3 only while `a.pdf` is a real file
        let dir = std::env::temp_dir().join(format!("lor-describe-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.pdf"), b"%PDF-1.4").unwrap();
        let pages: Vec<PathBuf> = (1..=4).map(|n| dir.join(format!("a.pdf#{n}"))).collect();
        let (p, f, name) = describe(&pages);
        assert_eq!((p, f), (4, 1));
        assert_eq!(name, "a.pdf");
        let two = [PathBuf::from("/x/a.png"), PathBuf::from("/y/b.png")];
        assert_eq!(describe(&two).1, 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
