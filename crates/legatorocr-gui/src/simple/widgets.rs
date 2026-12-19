//! Small building blocks of the simple mode's screens: buttons and choice cards with a visible
//! focus ring and a name for screen readers, banners, a progress bar, and the disclosure arrow.
//! Nothing here relies on colour alone: a chosen card also has a thicker edge and a mark inside it,
//! a banner a heading word and a bar, a disclosure a triangle that turns.

use super::theme::{self, Palette};
use eframe::egui::{
    self, pos2, vec2, Align, CornerRadius, FontId, Layout, Pos2, Rect, Response, RichText, Role,
    Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo,
};

/// Two columns side by side, the left one taking `left_share` of the width (`Ui::columns` only
/// splits in equal parts). The text being corrected needs more room than the picture of the page.
pub fn two_columns(ui: &mut Ui, left_share: f32, add: impl FnOnce(&mut Ui, &mut Ui)) {
    let gap = ui.spacing().item_spacing.x;
    let total = ui.available_width();
    let left_w = ((total - gap) * left_share.clamp(0.2, 0.8)).floor();
    let right_w = total - gap - left_w;
    let top_left = ui.cursor().min;
    let bottom = ui.max_rect().bottom();
    let mut make = |x: f32, w: f32| {
        let rect = Rect::from_min_max(pos2(x, top_left.y), pos2(x + w, bottom));
        let mut column = ui.new_child(
            UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::top_down_justified(Align::LEFT)),
        );
        column.set_width(w);
        column
    };
    let mut left = make(top_left.x, left_w);
    let mut right = make(top_left.x + left_w + gap, right_w);
    add(&mut left, &mut right);
    let height = left.min_size().y.max(right.min_size().y);
    ui.advance_cursor_after_rect(Rect::from_min_size(top_left, vec2(total, height)));
}

/// A button of at least 44 points in height. The main action of a screen is `primary`.
pub fn button(ui: &mut Ui, pal: &Palette, label: &str, primary: bool, enabled: bool) -> Response {
    let text = if primary {
        RichText::new(label).strong().color(pal.on_accent)
    } else {
        RichText::new(label)
    };
    let mut b = egui::Button::new(text).min_size(Vec2::new(theme::TARGET, theme::TARGET));
    if primary {
        b = b.fill(pal.accent).stroke(Stroke::new(1.5, pal.accent));
    }
    let resp = ui.add_enabled(enabled, b);
    theme::ring(ui, &resp, pal);
    let l = label.to_string();
    resp.widget_info(move || WidgetInfo::labeled(Role::Button, enabled, l.clone()));
    resp
}

/// A button for a short symbol (A−, A+) with a spoken name.
pub fn small_button(ui: &mut Ui, pal: &Palette, symbol: &str, name: &str) -> Response {
    let resp = ui.add(
        egui::Button::new(RichText::new(symbol).strong())
            .min_size(Vec2::new(theme::TARGET, theme::TARGET)),
    );
    theme::ring(ui, &resp, pal);
    let n = name.to_string();
    resp.widget_info(move || WidgetInfo::labeled(Role::Button, true, n.clone()));
    resp.on_hover_text(name)
}

/// A checkbox with the same ring and a larger box.
pub fn check(ui: &mut Ui, pal: &Palette, on: &mut bool, label: &str) -> Response {
    let resp = ui.checkbox(on, label);
    theme::ring(ui, &resp, pal);
    resp
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// One of several: a round mark, a dot inside when chosen.
    Radio,
    /// Any number: a square mark, a tick inside when chosen.
    Check,
}

/// A choice shown as a card: a title, a line saying what it means, and a mark. The whole card is
/// the target. Returns the response; `clicked()` means the person chose it.
#[allow(clippy::too_many_arguments)]
pub fn card(
    ui: &mut Ui,
    pal: &Palette,
    width: f32,
    min_h: f32,
    chosen: bool,
    mark: Mark,
    title: &str,
    hint: &str,
) -> Response {
    let (pad, mark_w, gap) = (CARD_PAD, CARD_MARK, CARD_GAP);
    let painter = ui.painter().clone();
    let (g_title, g_hint) = card_text(&painter, pal, width, title, hint);
    let h = card_h(&g_title, &g_hint).max(min_h);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, h), Sense::click());
    let hovered = resp.hovered();
    let fill = if chosen { pal.alt } else { pal.surface };
    let edge = if chosen || hovered {
        pal.accent
    } else {
        pal.border
    };
    let w = if chosen { 3.0 } else { 1.5 };
    painter.rect(
        rect,
        CornerRadius::same(10),
        fill,
        Stroke::new(w, edge),
        StrokeKind::Inside,
    );
    // the mark
    let c = Pos2::new(rect.left() + pad + mark_w / 2.0, rect.top() + pad + 13.0);
    let box_r = Rect::from_center_size(c, Vec2::splat(mark_w - 4.0));
    let ink = Stroke::new(2.0, if chosen { pal.accent } else { pal.border });
    match mark {
        Mark::Radio => {
            painter.circle_stroke(c, (mark_w - 4.0) / 2.0, ink);
            if chosen {
                painter.circle_filled(c, 6.5, pal.accent);
            }
        }
        Mark::Check => {
            if chosen {
                painter.rect_filled(box_r, CornerRadius::same(5), pal.accent);
                let s = Stroke::new(3.0, pal.on_accent);
                let (a, b, d) = (
                    Pos2::new(box_r.left() + 4.5, box_r.center().y + 0.5),
                    Pos2::new(box_r.left() + 9.5, box_r.bottom() - 5.0),
                    Pos2::new(box_r.right() - 4.0, box_r.top() + 5.5),
                );
                painter.add(Shape::line(vec![a, b, d], s));
            } else {
                painter.rect_stroke(box_r, CornerRadius::same(5), ink, StrokeKind::Inside);
            }
        }
    }
    let x = rect.left() + pad + mark_w + gap;
    painter.galley(Pos2::new(x, rect.top() + pad), g_title.clone(), pal.text);
    painter.galley(
        Pos2::new(x, rect.top() + pad + g_title.size().y + 6.0),
        g_hint,
        pal.weak,
    );
    theme::ring(ui, &resp, pal);
    let (t, hnt) = (title.to_string(), hint.to_string());
    let kind = match mark {
        Mark::Radio => Role::RadioButton,
        Mark::Check => Role::CheckBox,
    };
    resp.widget_info(move || WidgetInfo::selected(kind, true, chosen, format!("{t}. {hnt}")));
    resp
}

const CARD_PAD: f32 = 14.0;
const CARD_MARK: f32 = 26.0;
const CARD_GAP: f32 = 12.0;

fn card_text(
    painter: &egui::Painter,
    pal: &Palette,
    width: f32,
    title: &str,
    hint: &str,
) -> (std::sync::Arc<egui::Galley>, std::sync::Arc<egui::Galley>) {
    let text_w = (width - 2.0 * CARD_PAD - CARD_MARK - CARD_GAP).max(60.0);
    (
        painter.layout(
            title.to_string(),
            FontId::proportional(theme::BODY + 1.0),
            pal.text,
            text_w,
        ),
        painter.layout(
            hint.to_string(),
            FontId::proportional(theme::SMALL),
            pal.weak,
            text_w,
        ),
    )
}

fn card_h(t: &egui::Galley, h: &egui::Galley) -> f32 {
    (t.size().y + 6.0 + h.size().y + 2.0 * CARD_PAD).max(theme::TARGET + 16.0)
}

/// The height a card of this width needs, so the cards of a row can be made equally tall.
pub fn card_height(ui: &Ui, pal: &Palette, width: f32, title: &str, hint: &str) -> f32 {
    let (t, h) = card_text(ui.painter(), pal, width, title, hint);
    card_h(&t, &h)
}

/// A tab: the chosen one has a thick line under it as well as a different fill.
pub fn tab(ui: &mut Ui, pal: &Palette, label: &str, chosen: bool) -> Response {
    let font = FontId::proportional(theme::BODY);
    let g = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, pal.text);
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(g.size().x + 40.0, theme::TARGET), Sense::click());
    let p = ui.painter();
    let fill = if chosen {
        pal.surface
    } else if resp.hovered() {
        pal.alt
    } else {
        pal.bg
    };
    p.rect_filled(
        rect,
        CornerRadius {
            nw: 8,
            ne: 8,
            sw: 0,
            se: 0,
        },
        fill,
    );
    if chosen {
        p.line_segment(
            [rect.left_bottom(), rect.right_bottom()],
            Stroke::new(4.0, pal.accent),
        );
    }
    let ink = if chosen { pal.text } else { pal.weak };
    p.galley(
        Pos2::new(
            rect.center().x - g.size().x / 2.0,
            rect.center().y - g.size().y / 2.0,
        ),
        g,
        ink,
    );
    theme::ring(ui, &resp, pal);
    let l = label.to_string();
    resp.widget_info(move || WidgetInfo::selected(Role::Tab, true, chosen, l.clone()));
    resp
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Ok,
    Warn,
    Error,
    Info,
}

/// A banner with a bar at its left edge and a heading word (so colour is never the only signal).
pub fn banner(ui: &mut Ui, pal: &Palette, tone: Tone, heading: &str, body: &str) -> Response {
    let (bg, fg) = match tone {
        Tone::Ok => (pal.ok_bg, pal.ok_fg),
        Tone::Warn => (pal.warn_bg, pal.warn_fg),
        Tone::Error => (pal.err_bg, pal.err_fg),
        Tone::Info => (pal.alt, pal.text),
    };
    let r = egui::Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin {
            left: 18,
            right: 14,
            top: 10,
            bottom: 10,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(heading).strong().color(fg));
            if !body.is_empty() {
                ui.label(RichText::new(body).color(fg));
            }
        });
    let rect = r.response.rect;
    ui.painter().rect_filled(
        Rect::from_min_max(rect.left_top(), Pos2::new(rect.left() + 6.0, rect.bottom())),
        CornerRadius {
            nw: 8,
            sw: 8,
            ne: 0,
            se: 0,
        },
        fg,
    );
    let (h, b) = (heading.to_string(), body.to_string());
    r.response
        .widget_info(move || WidgetInfo::labeled(Role::Label, true, format!("{h}. {b}")));
    r.response
}

/// A progress bar under its own label (the label is the text a reader announces).
pub fn progress(ui: &mut Ui, pal: &Palette, fraction: f32, label: &str) {
    let f = fraction.clamp(0.0, 1.0);
    let lab = ui.label(RichText::new(label).strong());
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), 18.0),
        Sense::focusable_noninteractive(),
    );
    let p = ui.painter();
    p.rect(
        rect,
        CornerRadius::same(9),
        pal.alt,
        Stroke::new(1.5, pal.border),
        StrokeKind::Inside,
    );
    if f > 0.0 {
        let mut fill = rect.shrink(2.0);
        fill.set_width((fill.width() * f).max(14.0));
        p.rect_filled(fill, CornerRadius::same(7), pal.accent);
    }
    theme::ring(ui, &resp, pal);
    let text = format!("{label} {}%", (f * 100.0).round() as u32);
    resp.widget_info(move || {
        let mut i = WidgetInfo::labeled(Role::ProgressIndicator, true, text.clone());
        i.value = Some(f as f64 * 100.0);
        i
    });
    // announce the label when it changes (a polite live region: it does not interrupt)
    ui.ctx().accesskit_node_builder(lab.id, |n| {
        n.set_live(egui::accesskit::Live::Polite);
    });
}

/// A line that opens and closes more content: a triangle that turns, and the name of what it
/// hides. Returns true on the frame it was toggled.
pub fn disclosure(ui: &mut Ui, pal: &Palette, open: &mut bool, label: &str) -> bool {
    let font = FontId::proportional(theme::BODY);
    let g = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, pal.text);
    let size = Vec2::new(g.size().x + 44.0, theme::TARGET);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let mut toggled = false;
    if resp.clicked() {
        *open = !*open;
        toggled = true;
    }
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, CornerRadius::same(8), pal.alt);
    }
    let c = Pos2::new(rect.left() + 18.0, rect.center().y);
    let pts = if *open {
        vec![
            Pos2::new(c.x - 7.0, c.y - 4.0),
            Pos2::new(c.x + 7.0, c.y - 4.0),
            Pos2::new(c.x, c.y + 6.0),
        ]
    } else {
        vec![
            Pos2::new(c.x - 4.0, c.y - 7.0),
            Pos2::new(c.x - 4.0, c.y + 7.0),
            Pos2::new(c.x + 6.0, c.y),
        ]
    };
    p.add(Shape::convex_polygon(pts, pal.text, Stroke::NONE));
    p.galley(
        Pos2::new(rect.left() + 36.0, rect.center().y - g.size().y / 2.0),
        g,
        pal.text,
    );
    theme::ring(ui, &resp, pal);
    let (l, o) = (label.to_string(), *open);
    resp.widget_info(move || {
        let mut i = WidgetInfo::labeled(Role::DisclosureTriangle, true, l.clone());
        i.selected = Some(o);
        i
    });
    toggled
}

/// A heading: large, bold, and announced as a heading (`level` 1 or 2).
pub fn heading(ui: &mut Ui, pal: &Palette, text: &str, level: usize) -> Response {
    let size = if level <= 1 {
        theme::HEADING
    } else {
        theme::SUBHEADING
    };
    let r = ui.add(egui::Label::new(
        RichText::new(text).size(size).strong().color(pal.text),
    ));
    ui.ctx().accesskit_node_builder(r.id, |n| {
        n.set_role(egui::accesskit::Role::Heading);
        n.set_level(level.max(1));
    });
    r
}

/// A small choice among a few (the file to preview): a pill, chosen = filled.
pub fn chip(ui: &mut Ui, pal: &Palette, label: &str, chosen: bool) -> Response {
    let font = FontId::proportional(theme::BODY);
    let ink = if chosen { pal.on_accent } else { pal.text };
    let g = ui.painter().layout_no_wrap(label.to_string(), font, ink);
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(g.size().x + 32.0, theme::TARGET), Sense::click());
    let p = ui.painter();
    let (fill, edge) = if chosen {
        (pal.accent, pal.accent)
    } else if resp.hovered() {
        (pal.alt, pal.accent)
    } else {
        (pal.surface, pal.border)
    };
    p.rect(
        rect,
        CornerRadius::same(22),
        fill,
        Stroke::new(1.5, edge),
        StrokeKind::Inside,
    );
    p.galley(
        Pos2::new(
            rect.center().x - g.size().x / 2.0,
            rect.center().y - g.size().y / 2.0,
        ),
        g,
        ink,
    );
    theme::ring(ui, &resp, pal);
    let l = label.to_string();
    resp.widget_info(move || WidgetInfo::selected(Role::RadioButton, true, chosen, l.clone()));
    resp
}

/// `text` with `{name}` replaced by each value.
pub fn fill(text: &str, vars: &[(&str, String)]) -> String {
    let mut o = text.to_string();
    for (k, v) in vars {
        o = o.replace(&format!("{{{k}}}"), v);
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_are_replaced_everywhere_they_occur() {
        assert_eq!(
            fill(
                "{n} din {m}, adică {n}",
                &[("n", "3".into()), ("m", "10".into())]
            ),
            "3 din 10, adică 3"
        );
        assert_eq!(fill("fără", &[("n", "3".into())]), "fără");
    }
}
