//! The result screen: what was made, the text to correct beside the page picture, a preview of
//! each file as it will look, and the files themselves.
//!
//! Corrections never read a page again. The text typed in the editor is laid back onto the words
//! the engine recognised ([`super::review`]); every file made from words is then written again
//! in the background a moment after the typing stops ([`super::autosave`]). Only the PDF, which is
//! made from the page pictures, waits for a click: its text layer is rebuilt from the OCR cache.

use super::autosave::{Saver, Targets};
use super::model::OutFormat;
use super::review::{unsure_ranges, Review, UNSURE_BELOW};
use super::run::{self, Finished, Handle, Mode, Outcome};
use super::strings::s;
use super::theme::{self, Palette};
use super::ui::{file_name, human_size};
use super::widgets::{self, fill, Tone};
use crate::i18n::Lang;
use eframe::egui::{self, Frame, Margin, RichText, Ui};
use legatorocr_engine::docx::Block;
use legatorocr_engine::retext;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Edit,
    Preview,
    Files,
}

/// What the result screen asks the window to do.
pub enum Leave {
    None,
    /// Start over with other files.
    Again,
    /// Pages were added to the window after this result was made: start with those only.
    NewFiles,
}

pub struct Done {
    pub out: Outcome,
    review: Review,
    saver: Saver,
    /// Something was typed since the result appeared.
    edited_any: bool,
    last_error: Option<String>,
    notes: Vec<String>,
    tab: Tab,
    /// The `review.revision` the PDF on disk was made from.
    pdf_rev: u64,
    pdf_run: Option<(Handle, u64)>,
    pdf_msg: Option<Result<(), String>>,
    img: Option<(usize, egui::TextureHandle)>,
    img_zoom: f32,
    preview: OutFormat,
    preview_cache: Option<(u64, OutFormat, usize, String)>,
    /// The editor's cursor (a character index) as it was last frame.
    cursor: usize,
    /// Where the editor's cursor goes next frame: (start, end) in characters.
    jump: Option<(usize, usize)>,
    leave_warned: bool,
}

impl Done {
    pub fn new(out: Outcome) -> Done {
        let preview = out
            .files
            .iter()
            .map(|(f, _)| *f)
            .find(|f| *f != OutFormat::Pdf)
            .or_else(|| out.files.first().map(|(f, _)| *f))
            .unwrap_or(OutFormat::Txt);
        Done {
            review: Review::new(out.pages.clone()),
            saver: Saver::new(Targets::new(&out.files)),
            out,
            edited_any: false,
            last_error: None,
            notes: Vec::new(),
            tab: Tab::Edit,
            pdf_rev: 0,
            pdf_run: None,
            pdf_msg: None,
            img: None,
            img_zoom: 1.0,
            preview,
            preview_cache: None,
            cursor: 0,
            jump: None,
            leave_warned: false,
        }
    }

    /// Test hook (`ui/probe.rs`): show the tab `n` (0 edit, 1 preview, 2 files).
    pub fn probe_tab(&mut self, n: u8) {
        self.tab = match n {
            0 => Tab::Edit,
            1 => Tab::Preview,
            _ => Tab::Files,
        };
    }

    /// Test hook: type `text` at the end of the first page, as the editor would.
    pub fn probe_type(&mut self, text: &str) {
        if let Some(p) = self.review.pages.first_mut() {
            p.text.push_str(text);
        }
        self.review.edited(0, Instant::now());
        self.edited_any = true;
    }

    /// A save or a PDF update is in progress.
    pub fn busy(&self) -> bool {
        self.saver.is_running() || self.pdf_run.is_some()
    }

    /// Write what is typed but not yet saved, and wait for it (the window is closing).
    pub fn flush(&mut self) {
        let _ = self.saver.finish();
        if self.review.has_unsaved() {
            self.review.relay(Instant::now(), true);
            let rev = self.review.revision;
            if self.saver.start(
                self.review.snapshot(),
                self.out.request.stem.clone(),
                self.out.lang_tag.clone(),
                rev,
                None,
            ) {
                if let Some(sv) = self.saver.finish() {
                    self.review.saved(sv.revision);
                }
            }
        }
    }

    fn pdf_path(&self) -> Option<std::path::PathBuf> {
        self.out
            .files
            .iter()
            .find(|(f, _)| *f == OutFormat::Pdf)
            .map(|(_, p)| p.clone())
    }

    /// The PDF on disk lacks corrections made since it was written.
    fn pdf_stale(&self) -> bool {
        self.pdf_path().is_some() && self.review.revision != self.pdf_rev
    }

    /// Leaving while the PDF lacks the corrections: the first time only warns.
    pub fn may_leave(&mut self) -> bool {
        if self.pdf_stale() && self.review.changed_pages() > 0 && !self.leave_warned {
            self.leave_warned = true;
            self.tab = Tab::Files;
            return false;
        }
        true
    }

    fn files(&self) -> Vec<(OutFormat, std::path::PathBuf)> {
        let mut v: Vec<(OutFormat, std::path::PathBuf)> = self.saver.targets().files().to_vec();
        if let Some(p) = self.pdf_path() {
            v.push((OutFormat::Pdf, p));
        }
        v.sort_by_key(|(f, _)| OutFormat::ALL.iter().position(|a| a == f).unwrap_or(99));
        v
    }

    // ------------------------------------------------------------------------------ timers

    fn tick(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        if self.tab == Tab::Preview {
            self.review.relay(now, true);
        } else {
            self.review.relay(now, false);
        }
        if self.review.save_due(now) && !self.saver.is_running() {
            self.review.relay(now, true);
            self.saver.start(
                self.review.snapshot(),
                self.out.request.stem.clone(),
                self.out.lang_tag.clone(),
                self.review.revision,
                Some(ctx.clone()),
            );
        }
        if let Some(sv) = self.saver.poll() {
            self.review.saved(sv.revision);
            self.last_error = sv.errors.first().map(|(f, e)| format!("{}: {e}", f.ext()));
            for (_, old, new) in &sv.moved {
                self.notes
                    .push(format!("{}\u{1f}{}", file_name(old), file_name(new)));
            }
        }
        if let Some((h, rev)) = &self.pdf_run {
            let rev = *rev;
            match h.rx.try_recv() {
                Ok(Ok(Finished::PdfUpdated)) => {
                    self.pdf_rev = rev;
                    self.pdf_msg = Some(Ok(()));
                    self.pdf_run = None;
                }
                Ok(Ok(_)) => self.pdf_run = None,
                Ok(Err(e)) => {
                    if e != "cancelled" {
                        self.pdf_msg = Some(Err(e));
                    }
                    self.pdf_run = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(250));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.pdf_msg = Some(Err("internal error".to_string()));
                    self.pdf_run = None;
                }
            }
        }
        if let Some(d) = self.review.next_timer(now) {
            ctx.request_repaint_after(d.max(Duration::from_millis(30)));
        }
        if self.saver.is_running() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn start_pdf(&mut self, ctx: &egui::Context) {
        let Some(target) = self.pdf_path() else {
            return;
        };
        self.review.relay(Instant::now(), true);
        let fix = self.review.fixes();
        let rev = self.review.revision;
        let h = run::start(
            self.out.request.clone(),
            Mode::Pdf { fix, target },
            Some(ctx.clone()),
        );
        self.pdf_msg = None;
        self.pdf_run = Some((h, rev));
    }

    // ------------------------------------------------------------------------------- frame

    pub fn show(&mut self, ui: &mut Ui, pal: &Palette, lang: Lang, newer: usize) -> Leave {
        let ctx = ui.ctx().clone();
        self.tick(&ctx);
        let mut leave = Leave::None;
        self.header(ui, pal, lang, newer, &mut leave);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (t, key) in [
                (Tab::Edit, "simple.tab.edit"),
                (Tab::Preview, "simple.tab.preview"),
                (Tab::Files, "simple.tab.files"),
            ] {
                if widgets::tab(ui, pal, s(lang, key), self.tab == t).clicked() {
                    self.tab = t;
                }
            }
        });
        let r = ui.available_rect_before_wrap();
        ui.painter().line_segment(
            [r.left_top(), r.right_top()],
            egui::Stroke::new(1.0, pal.border),
        );
        ui.add_space(8.0);
        match self.tab {
            Tab::Edit => self.edit_tab(ui, &ctx, pal, lang),
            Tab::Preview => self.preview_tab(ui, &ctx, pal, lang),
            Tab::Files => self.files_tab(ui, &ctx, pal, lang),
        }
        leave
    }

    fn header(&mut self, ui: &mut Ui, pal: &Palette, lang: Lang, newer: usize, leave: &mut Leave) {
        let clean = self.out.failed.is_empty() && self.out.unmade.is_empty();
        // the title and the two things to do next share a row: the room goes to the text
        ui.horizontal_wrapped(|ui| {
            widgets::heading(
                ui,
                pal,
                s(
                    lang,
                    if clean {
                        "simple.done.title"
                    } else {
                        "simple.done.title_notes"
                    },
                ),
                1,
            );
            ui.add_space(12.0);
            if widgets::button(ui, pal, s(lang, "simple.done.again"), false, true).clicked()
                && self.may_leave()
            {
                *leave = Leave::Again;
            }
            if widgets::button(ui, pal, s(lang, "simple.done.folder"), false, true).clicked() {
                crate::app::open_with_system(&self.out.request.out_dir);
            }
        });
        let mut line = fill(
            s(lang, "simple.done.summary"),
            &[
                ("pages", self.out.pages.len().to_string()),
                ("words", self.out.words.to_string()),
                ("lang", language_name(lang, &self.out.lang_tag)),
                ("secs", format!("{:.0}", self.out.secs)),
            ],
        );
        if self.out.skipped_blank > 0 {
            line += &fill(
                s(lang, "simple.done.blank"),
                &[("n", self.out.skipped_blank.to_string())],
            );
        }
        if self.out.langs.len() > 1 {
            // the language was chosen page by page: say which page was read in which
            let each: Vec<String> = self
                .out
                .langs
                .iter()
                .map(|(code, n)| format!("{}: {n}", language_name(lang, retext::bcp47(code))))
                .collect();
            line += " · ";
            line += &fill(
                s(lang, "simple.done.pagelangs"),
                &[("langs", each.join(", "))],
            );
        }
        if let Some(engine) = self
            .out
            .engine
            .lines()
            .next()
            .filter(|e| !e.trim().is_empty())
        {
            line += " · ";
            line += &fill(
                s(lang, "simple.done.engine"),
                &[("engine", engine.trim().to_string())],
            );
        }
        ui.label(RichText::new(line).color(pal.weak));
        if self.leave_warned && self.pdf_stale() {
            widgets::banner(ui, pal, Tone::Warn, s(lang, "simple.done.leave_warn"), "");
        }
        if newer > 0 {
            widgets::banner(ui, pal, Tone::Info, s(lang, "simple.done.newfiles"), "");
            if widgets::button(ui, pal, s(lang, "simple.done.newfiles_go"), true, true).clicked()
                && self.may_leave()
            {
                *leave = Leave::NewFiles;
            }
        }
        if !self.out.failed.is_empty() {
            let mut body: Vec<String> = self
                .out
                .failed
                .iter()
                .take(4)
                .map(|(n, e)| format!("{n}: {e}"))
                .collect();
            if self.out.failed.len() > 4 {
                body.push("…".to_string());
            }
            widgets::banner(
                ui,
                pal,
                Tone::Warn,
                s(lang, "simple.done.failed"),
                &body.join("\n"),
            );
        }
        if !self.out.unmade.is_empty() {
            let body: Vec<String> = self
                .out
                .unmade
                .iter()
                .map(|(f, e)| format!("{}: {}", s(lang, f.name_key()), unmade_reason(lang, e)))
                .collect();
            widgets::banner(
                ui,
                pal,
                Tone::Warn,
                s(lang, "simple.done.unmade"),
                &body.join("\n"),
            );
        }
        for n in &self.notes {
            let mut it = n.split('\u{1f}');
            let (old, new) = (it.next().unwrap_or(""), it.next().unwrap_or(""));
            widgets::banner(
                ui,
                pal,
                Tone::Warn,
                &fill(
                    s(lang, "simple.save.moved"),
                    &[("old", old.to_string()), ("new", new.to_string())],
                ),
                "",
            );
        }
    }

    // --------------------------------------------------------------------------------- pages

    fn go(&mut self, page: usize) {
        self.review.relay(Instant::now(), true);
        self.review.go(page);
        self.cursor = 0;
    }

    fn page_bar(&mut self, ui: &mut Ui, pal: &Palette, lang: Lang, zoom: bool, unsure: bool) {
        let n = self.review.pages.len();
        let cur = self.review.current;
        ui.horizontal_wrapped(|ui| {
            if widgets::button(ui, pal, s(lang, "simple.edit.prev"), false, cur > 0).clicked() {
                self.go(cur.saturating_sub(1));
            }
            ui.label(
                RichText::new(fill(
                    s(lang, "simple.edit.page"),
                    &[("n", (cur + 1).to_string()), ("total", n.to_string())],
                ))
                .strong(),
            );
            if widgets::button(ui, pal, s(lang, "simple.edit.next"), false, cur + 1 < n).clicked() {
                self.go(cur + 1);
            }
            if unsure {
                let total = self.review.unsure_total();
                if widgets::button(
                    ui,
                    pal,
                    s(lang, "simple.edit.unsure_next"),
                    false,
                    total > 0,
                )
                .clicked()
                {
                    self.jump_unsure();
                }
                let here = self.review.pages[cur].unsure_count();
                ui.label(
                    RichText::new(fill(
                        s(lang, "simple.edit.unsure_count"),
                        &[("here", here.to_string()), ("total", total.to_string())],
                    ))
                    .color(pal.weak),
                );
            }
            if zoom {
                if widgets::button(
                    ui,
                    pal,
                    s(lang, "simple.edit.img_smaller"),
                    false,
                    self.img_zoom > 0.6,
                )
                .clicked()
                {
                    self.img_zoom = (self.img_zoom - 0.25).max(0.5);
                }
                if widgets::button(
                    ui,
                    pal,
                    s(lang, "simple.edit.img_larger"),
                    false,
                    self.img_zoom < 3.0,
                )
                .clicked()
                {
                    self.img_zoom = (self.img_zoom + 0.25).min(3.0);
                }
            }
        });
    }

    /// Put the cursor on the next word the engine was unsure of: after the cursor on this page,
    /// else on the next page that has one.
    fn jump_unsure(&mut self) {
        let cur = self.review.current;
        let chars = |t: &str, byte: usize| t[..byte.min(t.len())].chars().count();
        let page = &self.review.pages[cur];
        let ranges = unsure_ranges(&page.text, &page.shown);
        let next = ranges
            .iter()
            .find(|r| chars(&page.text, r.start) > self.cursor)
            .cloned();
        if let Some(r) = next {
            self.jump = Some((chars(&page.text, r.start), chars(&page.text, r.end)));
            return;
        }
        if let Some(p) = self.review.next_unsure(cur) {
            self.go(p);
            let pg = &self.review.pages[p];
            if let Some(r) = unsure_ranges(&pg.text, &pg.shown).first() {
                self.jump = Some((chars(&pg.text, r.start), chars(&pg.text, r.end)));
            }
        }
    }

    fn texture(&mut self, ctx: &egui::Context) -> Option<egui::TextureHandle> {
        let cur = self.review.current;
        if self.img.as_ref().map(|(i, _)| *i) != Some(cur) {
            let p = &self.review.pages[cur].orig;
            let path = run::thumb_path(&run::thumbs_dir(&self.out.request.work), p.sheet, p.split);
            self.img = image::open(&path).ok().map(|im| {
                let rgba = im.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let c = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                (
                    cur,
                    ctx.load_texture(
                        format!("simple-page-{cur}"),
                        c,
                        egui::TextureOptions::LINEAR,
                    ),
                )
            });
        }
        self.img.as_ref().map(|(_, t)| t.clone())
    }

    /// The picture of the current page, with a frame round each doubtful word.
    fn image_view(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        pal: &Palette,
        lang: Lang,
        h: f32,
        marks: bool,
    ) {
        ui.label(RichText::new(s(lang, "simple.edit.image")).strong());
        let tex = self.texture(ctx);
        let base_w = (ui.available_width() - 14.0).max(120.0);
        let zoom = self.img_zoom;
        let cur = self.review.current;
        let alt = fill(
            s(lang, "simple.edit.image_alt"),
            &[
                ("n", (cur + 1).to_string()),
                ("total", self.review.pages.len().to_string()),
            ],
        );
        let page = &self.review.pages[cur];
        egui::ScrollArea::both()
            .id_salt("simple_img")
            .max_height(h)
            .auto_shrink([false, false])
            .show(ui, |ui| match &tex {
                Some(t) => {
                    let sz = t.size_vec2();
                    let w = base_w * zoom;
                    let size = egui::vec2(w, w * sz.y / sz.x.max(1.0));
                    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::hover());
                    ui.painter().image(
                        t.id(),
                        rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        egui::Color32::WHITE,
                    );
                    if marks && page.shown.width > 0 {
                        let k = rect.width() / page.shown.width as f32;
                        for w in &page.shown.words {
                            if w.conf >= 0.0 && w.conf < UNSURE_BELOW {
                                let r = egui::Rect::from_min_size(
                                    rect.min + egui::vec2(w.x as f32 * k, w.y as f32 * k),
                                    egui::vec2(w.w as f32 * k, w.h as f32 * k),
                                )
                                .expand(2.0);
                                ui.painter().rect_stroke(
                                    r,
                                    egui::CornerRadius::same(3),
                                    egui::Stroke::new(2.5, pal.unsure_line),
                                    egui::StrokeKind::Middle,
                                );
                            }
                        }
                    }
                    resp.widget_info(move || {
                        egui::WidgetInfo::labeled(egui::Role::Image, true, alt.clone())
                    });
                }
                None => {
                    ui.label(RichText::new(s(lang, "simple.edit.noimage")).color(pal.weak));
                }
            });
    }

    // ------------------------------------------------------------------------------- 1: edit

    fn save_line(&self, ui: &mut Ui, pal: &Palette, lang: Lang) {
        let (text, tone) = if let Some(e) = &self.last_error {
            (
                fill(s(lang, "simple.save.failed"), &[("msg", e.clone())]),
                Some(pal.err_fg),
            )
        } else if self.saver.is_running() {
            (s(lang, "simple.save.saving").to_string(), None)
        } else if self.review.has_unsaved() {
            (s(lang, "simple.save.pending").to_string(), None)
        } else if self.edited_any {
            (s(lang, "simple.save.saved").to_string(), Some(pal.ok_fg))
        } else {
            (s(lang, "simple.edit.hint").to_string(), None)
        };
        let c = tone.unwrap_or(pal.weak);
        let r = ui.label(RichText::new(text).color(c));
        // read out when it changes, without interrupting
        ui.ctx().accesskit_node_builder(r.id, |n| {
            n.set_live(egui::accesskit::Live::Polite);
        });
    }

    fn edit_tab(&mut self, ui: &mut Ui, ctx: &egui::Context, pal: &Palette, lang: Lang) {
        self.page_bar(ui, pal, lang, true, true);
        ui.horizontal_wrapped(|ui| {
            self.save_line(ui, pal, lang);
            let t = self.review.totals();
            if t.changed + t.added + t.removed > 0 {
                ui.label(
                    RichText::new(fill(
                        s(lang, "simple.edit.changed"),
                        &[
                            ("changed", t.changed.to_string()),
                            ("added", t.added.to_string()),
                            ("removed", t.removed.to_string()),
                        ],
                    ))
                    .color(pal.weak),
                );
            }
        });
        ui.add_space(4.0);
        let h = (ui.available_height() - 8.0).max(260.0);
        if ui.available_width() >= 900.0 {
            // lines of a page are often 80 to 90 characters: the text gets the larger share, or
            // each long line would break in two and look like two lines of the scan
            let share = if ui.available_width() >= 1200.0 {
                0.42
            } else {
                0.5
            };
            widgets::two_columns(ui, share, |left, right| {
                self.image_view(left, ctx, pal, lang, h - 28.0, true);
                self.editor_view(right, ctx, pal, lang, h - 28.0);
            });
        } else {
            self.image_view(ui, ctx, pal, lang, (h * 0.4).max(200.0), true);
            ui.add_space(6.0);
            self.editor_view(ui, ctx, pal, lang, (h * 0.6).max(260.0));
        }
    }

    fn editor_view(&mut self, ui: &mut Ui, ctx: &egui::Context, pal: &Palette, lang: Lang, h: f32) {
        ui.label(RichText::new(s(lang, "simple.edit.editor")).strong());
        let cur = self.review.current;
        let id = egui::Id::unique(("simple_editor", cur));
        if let Some((a, b)) = self.jump.take() {
            let mut st = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
            st.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(a),
                egui::text::CCursor::new(b),
            )));
            st.store(ctx, id);
            ctx.memory_mut(|m| m.request_focus(id));
        }
        let font = egui::FontId::proportional(theme::BODY + 1.0);
        let pal = *pal;
        let hint = s(lang, "simple.edit.editor");
        let page = &mut self.review.pages[cur];
        let marks = unsure_ranges(&page.text, &page.shown);
        let mut layouter = |ui: &Ui, buf: &dyn egui::TextBuffer, wrap: f32| {
            let text = buf.as_str();
            let mut job = egui::text::LayoutJob::default();
            job.wrap.max_width = wrap;
            let plain = egui::text::TextFormat {
                font_id: font.clone(),
                color: pal.text,
                line_height: Some(theme::BODY * 1.6),
                ..Default::default()
            };
            let doubtful = egui::text::TextFormat {
                background: pal.unsure_bg,
                underline: egui::Stroke::new(2.0, pal.unsure_line),
                ..plain.clone()
            };
            let mut at = 0;
            for r in &marks {
                if r.start >= at && r.end <= text.len() {
                    job.append(&text[at..r.start], 0.0, plain.clone());
                    job.append(&text[r.start..r.end], 0.0, doubtful.clone());
                    at = r.end;
                }
            }
            job.append(&text[at..], 0.0, plain.clone());
            ui.fonts_mut(|f| f.layout_job(job))
        };
        let out = egui::ScrollArea::vertical()
            .id_salt(("simple_editor_scroll", cur))
            .max_height(h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::TextEdit::multiline(&mut page.text)
                    .id(id)
                    .hint_text(hint)
                    .desired_width(f32::INFINITY)
                    .desired_rows(14)
                    .lock_focus(false)
                    .layouter(&mut layouter)
                    .show(ui)
            })
            .inner;
        theme::ring(ui, &out.response, &pal);
        if let Some(c) = out.cursor_range {
            self.cursor = c.primary.index.into();
        }
        if out.response.changed() {
            self.review.edited(cur, Instant::now());
            self.edited_any = true;
            self.leave_warned = false;
        }
    }

    // ---------------------------------------------------------------------------- 2: preview

    fn preview_tab(&mut self, ui: &mut Ui, ctx: &egui::Context, pal: &Palette, lang: Lang) {
        let formats: Vec<OutFormat> = self.files().iter().map(|(f, _)| *f).collect();
        if !formats.contains(&self.preview) {
            if let Some(f) = formats.first() {
                self.preview = *f;
            }
        }
        ui.label(RichText::new(s(lang, "simple.prev.as")).strong());
        ui.horizontal_wrapped(|ui| {
            for f in &formats {
                if widgets::chip(ui, pal, s(lang, f.name_key()), *f == self.preview).clicked() {
                    self.preview = *f;
                }
            }
        });
        self.page_bar(ui, pal, lang, false, false);
        let h = (ui.available_height() - 8.0).max(260.0);
        let cur = self.review.current;
        let n = (cur + 1).to_string();
        match self.preview {
            OutFormat::Pdf => {
                ui.label(RichText::new(s(lang, "simple.prev.pdf_note")).color(pal.weak));
                self.image_view(ui, ctx, pal, lang, h - 30.0, false);
            }
            OutFormat::Txt | OutFormat::Markdown => {
                ui.label(RichText::new(s(lang, "simple.prev.text_note")).color(pal.weak));
                let text = self.rendered(cur);
                egui::ScrollArea::vertical()
                    .id_salt("simple_prev_text")
                    .max_height(h - 30.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let mut shown: &str = &text;
                        ui.add(
                            egui::TextEdit::multiline(&mut shown)
                                .font(egui::TextStyle::Monospace)
                                .desired_width(f32::INFINITY)
                                .desired_rows(12),
                        );
                    });
            }
            f => {
                let key = if f == OutFormat::Xlsx {
                    "simple.prev.xlsx_note"
                } else {
                    "simple.prev.doc_note"
                };
                ui.label(RichText::new(fill(s(lang, key), &[("n", n)])).color(pal.weak));
                let blocks = retext::page_blocks(&self.review.pages[cur].shown);
                let picture = s(lang, "simple.prev.picture");
                let only_tables = f == OutFormat::Xlsx;
                egui::ScrollArea::vertical()
                    .id_salt("simple_prev_doc")
                    .max_height(h - 30.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        Frame::new()
                            .fill(pal.surface)
                            .stroke(egui::Stroke::new(1.0, pal.border))
                            .corner_radius(egui::CornerRadius::same(6))
                            .inner_margin(Margin::same(18))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                let mut ids = 0;
                                let shown =
                                    blocks_ui(ui, pal, &blocks, picture, only_tables, &mut ids);
                                if shown == 0 {
                                    let k = if only_tables {
                                        "simple.prev.no_table"
                                    } else {
                                        "simple.prev.no_text"
                                    };
                                    ui.label(RichText::new(s(lang, k)).color(pal.weak));
                                }
                            });
                    });
            }
        }
    }

    /// The file `preview` would hold for page `page`, as text (kept until something changes).
    fn rendered(&mut self, page: usize) -> String {
        let rev = self.review.revision;
        if let Some((r, f, p, t)) = &self.preview_cache {
            if *r == rev && *f == self.preview && *p == page {
                return t.clone();
            }
        }
        let text = self
            .preview
            .text()
            .and_then(|tf| {
                retext::render(
                    tf,
                    std::slice::from_ref(&self.review.pages[page].shown),
                    &self.out.request.stem,
                    &self.out.lang_tag,
                )
                .ok()
            })
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default();
        self.preview_cache = Some((rev, self.preview, page, text.clone()));
        text
    }

    // ------------------------------------------------------------------------------ 3: files

    fn files_tab(&mut self, ui: &mut Ui, ctx: &egui::Context, pal: &Palette, lang: Lang) {
        egui::ScrollArea::vertical()
            .id_salt("simple_files")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.save_line(ui, pal, lang);
                ui.add_space(6.0);
                for (f, p) in self.files() {
                    Frame::new()
                        .fill(pal.surface)
                        .stroke(egui::Stroke::new(1.0, pal.border))
                        .corner_radius(egui::CornerRadius::same(8))
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(s(lang, f.name_key())).strong());
                            let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                            ui.label(
                                RichText::new(format!("{} · {}", file_name(&p), human_size(size)))
                                    .color(pal.weak),
                            );
                            ui.horizontal_wrapped(|ui| {
                                if widgets::button(
                                    ui,
                                    pal,
                                    s(lang, "simple.files.open"),
                                    false,
                                    true,
                                )
                                .clicked()
                                {
                                    crate::app::open_with_system(&p);
                                }
                                if widgets::button(
                                    ui,
                                    pal,
                                    s(lang, "simple.files.show"),
                                    false,
                                    true,
                                )
                                .clicked()
                                {
                                    if let Some(d) = p.parent() {
                                        crate::app::open_with_system(d);
                                    }
                                }
                            });
                        });
                    ui.add_space(6.0);
                }
                if self.pdf_path().is_some() {
                    self.pdf_block(ui, ctx, pal, lang);
                }
            });
    }

    fn pdf_block(&mut self, ui: &mut Ui, ctx: &egui::Context, pal: &Palette, lang: Lang) {
        if let Some((h, _)) = &self.pdf_run {
            let done = h
                .done
                .load(std::sync::atomic::Ordering::Relaxed)
                .min(h.total);
            widgets::progress(
                ui,
                pal,
                done as f32 / h.total.max(1) as f32,
                &fill(
                    s(lang, "simple.pdf.updating"),
                    &[("done", done.to_string()), ("total", h.total.to_string())],
                ),
            );
            return;
        }
        match &self.pdf_msg {
            Some(Ok(())) => {
                widgets::banner(ui, pal, Tone::Ok, s(lang, "simple.pdf.updated"), "");
            }
            Some(Err(e)) => {
                widgets::banner(
                    ui,
                    pal,
                    Tone::Error,
                    &fill(s(lang, "simple.pdf.failed"), &[("msg", e.clone())]),
                    "",
                );
            }
            None => {}
        }
        if self.pdf_stale() && self.review.changed_pages() > 0 {
            widgets::banner(
                ui,
                pal,
                Tone::Warn,
                s(lang, "simple.pdf.stale"),
                s(lang, "simple.pdf.limit"),
            );
            if widgets::button(ui, pal, s(lang, "simple.pdf.update"), true, true).clicked() {
                self.start_pdf(ctx);
            }
        }
    }
}

/// A reason the engine gave for a format it could not make, in the person's language when we know it.
fn unmade_reason(lang: Lang, e: &str) -> String {
    if e.contains("no table") {
        s(lang, "simple.unmade.table").to_string()
    } else if e.contains("no text") {
        s(lang, "simple.unmade.text").to_string()
    } else {
        e.to_string()
    }
}

/// Draw the blocks of a page as a document; returns how many things were drawn. With
/// `only_tables` only the tables are drawn (the Excel view).
fn blocks_ui(
    ui: &mut Ui,
    pal: &Palette,
    blocks: &[Block],
    picture: &str,
    only_tables: bool,
    ids: &mut usize,
) -> usize {
    let mut n = 0;
    for b in blocks {
        match b {
            Block::Head(t) if !only_tables => {
                ui.add(egui::Label::new(
                    RichText::new(t)
                        .size(theme::SUBHEADING)
                        .strong()
                        .color(pal.text),
                ));
                n += 1;
            }
            Block::Para(t) if !only_tables => {
                ui.add(egui::Label::new(RichText::new(t).color(pal.text)));
                n += 1;
            }
            Block::Table(rows) => {
                *ids += 1;
                let id = *ids;
                Frame::new()
                    .stroke(egui::Stroke::new(1.0, pal.border))
                    .inner_margin(Margin::same(6))
                    .show(ui, |ui| {
                        egui::Grid::new(("simple_table", id))
                            .striped(true)
                            .spacing([16.0, 6.0])
                            .show(ui, |ui| {
                                for r in rows {
                                    for c in r {
                                        ui.label(c);
                                    }
                                    ui.end_row();
                                }
                            });
                    });
                n += 1;
            }
            Block::Columns(cols) => {
                ui.columns(cols.len().max(1), |uis| {
                    for (i, c) in cols.iter().enumerate() {
                        if let Some(u) = uis.get_mut(i) {
                            n += blocks_ui(u, pal, c, picture, only_tables, ids);
                        }
                    }
                });
            }
            Block::Image(_) if !only_tables => {
                ui.label(RichText::new(picture).color(pal.weak));
                n += 1;
            }
            _ => {}
        }
    }
    n
}

/// The name of a document language in the language of the window (the tag itself if unknown).
fn language_name(lang: Lang, tag: &str) -> String {
    match tag {
        "ro" => s(lang, "simple.lang.ro"),
        "en" => s(lang, "simple.lang.en"),
        "fr" => s(lang, "simple.lang.fr"),
        other => other,
    }
    .to_string()
}
