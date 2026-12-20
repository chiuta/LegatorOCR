//! The look of the simple mode: three palettes (light, dark, high contrast) whose colour pairs are
//! checked against WCAG 2.2 in the tests (text 4.5:1 at least, here 6.5:1; component edges and the
//! focus ring 3:1, here 4:1), larger type, and roomy targets.

use eframe::egui::{self, Color32, CornerRadius, FontId, Stroke, TextStyle};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Light,
    Dark,
    HighContrast,
}

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub look: Look,
    pub bg: Color32,
    pub surface: Color32,
    pub alt: Color32,
    pub text: Color32,
    pub weak: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub border: Color32,
    pub focus: Color32,
    pub ok_bg: Color32,
    pub ok_fg: Color32,
    pub warn_bg: Color32,
    pub warn_fg: Color32,
    pub err_bg: Color32,
    pub err_fg: Color32,
    /// Background of a word the engine read with little confidence.
    pub unsure_bg: Color32,
    pub unsure_line: Color32,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

impl Palette {
    pub fn of(look: Look) -> Palette {
        match look {
            Look::Light => Palette {
                look,
                bg: rgb(0xF4, 0xF6, 0xFA),
                surface: rgb(0xFF, 0xFF, 0xFF),
                alt: rgb(0xE8, 0xED, 0xF5),
                text: rgb(0x10, 0x17, 0x22),
                weak: rgb(0x44, 0x4F, 0x60),
                accent: rgb(0x0B, 0x57, 0xA4),
                on_accent: rgb(0xFF, 0xFF, 0xFF),
                border: rgb(0x6C, 0x78, 0x89),
                focus: rgb(0xB3, 0x47, 0x00),
                ok_bg: rgb(0xE3, 0xF3, 0xEA),
                ok_fg: rgb(0x0F, 0x5C, 0x32),
                warn_bg: rgb(0xFF, 0xF1, 0xCC),
                warn_fg: rgb(0x6B, 0x43, 0x00),
                err_bg: rgb(0xFC, 0xE8, 0xE8),
                err_fg: rgb(0x8F, 0x1B, 0x1B),
                unsure_bg: rgb(0xFF, 0xE0, 0x8A),
                unsure_line: rgb(0x7A, 0x4A, 0x00),
            },
            Look::Dark => Palette {
                look,
                bg: rgb(0x10, 0x14, 0x1A),
                surface: rgb(0x1A, 0x20, 0x29),
                alt: rgb(0x25, 0x2D, 0x39),
                text: rgb(0xEE, 0xF2, 0xF8),
                weak: rgb(0xB4, 0xBE, 0xCC),
                accent: rgb(0x8F, 0xC0, 0xF7),
                on_accent: rgb(0x0A, 0x12, 0x20),
                border: rgb(0x87, 0x93, 0xA5),
                focus: rgb(0xFF, 0xB3, 0x66),
                ok_bg: rgb(0x12, 0x30, 0x1F),
                ok_fg: rgb(0x8E, 0xE0, 0xB0),
                warn_bg: rgb(0x3A, 0x2C, 0x0A),
                warn_fg: rgb(0xFF, 0xD2, 0x7A),
                err_bg: rgb(0x3B, 0x17, 0x17),
                err_fg: rgb(0xFF, 0xAD, 0xAD),
                unsure_bg: rgb(0x6B, 0x52, 0x00),
                unsure_line: rgb(0xFF, 0xD6, 0x6B),
            },
            Look::HighContrast => Palette {
                look,
                bg: rgb(0x00, 0x00, 0x00),
                surface: rgb(0x00, 0x00, 0x00),
                alt: rgb(0x16, 0x16, 0x16),
                text: rgb(0xFF, 0xFF, 0xFF),
                weak: rgb(0xE0, 0xE0, 0xE0),
                accent: rgb(0xFF, 0xFF, 0x00),
                on_accent: rgb(0x00, 0x00, 0x00),
                border: rgb(0xFF, 0xFF, 0xFF),
                focus: rgb(0x00, 0xFF, 0xFF),
                ok_bg: rgb(0x00, 0x2B, 0x12),
                ok_fg: rgb(0x7C, 0xFF, 0xA8),
                warn_bg: rgb(0x33, 0x26, 0x00),
                warn_fg: rgb(0xFF, 0xE0, 0x66),
                err_bg: rgb(0x33, 0x00, 0x00),
                err_fg: rgb(0xFF, 0x9E, 0x9E),
                unsure_bg: rgb(0x5C, 0x5C, 0x00),
                unsure_line: rgb(0xFF, 0xFF, 0x00),
            },
        }
    }

    /// The palette to use: the person's high-contrast choice, else the system's light or dark.
    pub fn pick(high_contrast: bool, system_dark: bool) -> Palette {
        Palette::of(if high_contrast {
            Look::HighContrast
        } else if system_dark {
            Look::Dark
        } else {
            Look::Light
        })
    }

    pub fn is_dark(&self) -> bool {
        self.look != Look::Light
    }
}

/// Relative luminance of an sRGB colour (WCAG 2.x).
#[cfg(test)]
fn luminance(c: Color32) -> f64 {
    let lin = |v: u8| {
        let v = v as f64 / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}

/// Contrast ratio of two opaque colours, 1 to 21.
#[cfg(test)]
pub fn contrast(a: Color32, b: Color32) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Type sizes in points before the person's own zoom.
pub const BODY: f32 = 17.0;
pub const SMALL: f32 = 14.5;
pub const HEADING: f32 = 30.0;
pub const SUBHEADING: f32 = 21.0;
/// Smallest side of anything that is clicked or tapped.
pub const TARGET: f32 = 44.0;

/// Put the palette and the sizes on a style (a scope's, so the advanced mode keeps its own look).
pub fn apply(style: &mut egui::Style, p: &Palette) {
    use TextStyle::*;
    style.text_styles = [
        (Heading, FontId::proportional(HEADING)),
        (Body, FontId::proportional(BODY)),
        (Button, FontId::proportional(BODY)),
        (Small, FontId::proportional(SMALL)),
        (Monospace, FontId::monospace(BODY - 1.0)),
    ]
    .into();
    style.spacing.interact_size = egui::vec2(TARGET, TARGET);
    style.spacing.item_spacing = egui::vec2(12.0, 10.0);
    style.spacing.button_padding = egui::vec2(16.0, 8.0);
    style.spacing.icon_width = 26.0;
    style.spacing.icon_width_inner = 14.0;
    style.spacing.icon_spacing = 10.0;
    style.spacing.scroll.bar_width = 12.0;
    style.spacing.scroll.floating = false;
    style.animation_time = 0.0; // no motion at all: nothing to switch off for those who cannot bear it

    let v = &mut style.visuals;
    v.dark_mode = p.is_dark();
    v.override_text_color = Some(p.text);
    v.panel_fill = p.bg;
    v.window_fill = p.surface;
    v.extreme_bg_color = p.surface;
    v.faint_bg_color = p.alt;
    v.code_bg_color = p.alt;
    v.hyperlink_color = p.accent;
    v.warn_fg_color = p.warn_fg;
    v.error_fg_color = p.err_fg;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.selection.bg_fill = p.accent;
    v.selection.stroke = Stroke::new(2.0, p.on_accent);
    let r = CornerRadius::same(8);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.surface;
    w.noninteractive.weak_bg_fill = p.surface;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    w.noninteractive.corner_radius = r;
    w.inactive.bg_fill = p.surface;
    w.inactive.weak_bg_fill = p.surface;
    w.inactive.bg_stroke = Stroke::new(1.5, p.border);
    w.inactive.fg_stroke = Stroke::new(1.5, p.text);
    w.inactive.corner_radius = r;
    w.hovered.bg_fill = p.alt;
    w.hovered.weak_bg_fill = p.alt;
    w.hovered.bg_stroke = Stroke::new(2.0, p.accent);
    w.hovered.fg_stroke = Stroke::new(2.0, p.text);
    w.hovered.corner_radius = r;
    w.hovered.expansion = 0.0;
    // egui draws a focused widget like a pressed one; the focus ring itself is added by `ring`
    w.active.bg_fill = p.alt;
    w.active.weak_bg_fill = p.alt;
    w.active.bg_stroke = Stroke::new(2.5, p.accent);
    w.active.fg_stroke = Stroke::new(2.0, p.text);
    w.active.corner_radius = r;
    w.active.expansion = 0.0;
    w.open = w.active;
}

/// The keyboard focus ring: three points wide, a little outside the widget so the widget's own
/// colour (a filled button, say) never touches it.
pub fn ring(ui: &egui::Ui, resp: &egui::Response, p: &Palette) {
    if resp.has_focus() {
        ui.painter().rect_stroke(
            resp.rect.expand(4.0),
            CornerRadius::same(11),
            Stroke::new(3.0, p.focus),
            egui::StrokeKind::Middle,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOKS: [Look; 3] = [Look::Light, Look::Dark, Look::HighContrast];

    #[test]
    fn contrast_of_known_pairs() {
        assert!((contrast(Color32::BLACK, Color32::WHITE) - 21.0).abs() < 0.01);
        assert!((contrast(Color32::WHITE, Color32::WHITE) - 1.0).abs() < 1e-9);
        // WCAG's own example: #767676 on white is the lightest grey that passes 4.5:1
        let c = contrast(rgb(0x76, 0x76, 0x76), Color32::WHITE);
        assert!((4.5..4.6).contains(&c), "{c}");
    }

    #[test]
    fn text_has_enough_contrast_everywhere_it_is_used() {
        for l in LOOKS {
            let p = Palette::of(l);
            for (name, fg, bg) in [
                ("text on page", p.text, p.bg),
                ("text on card", p.text, p.surface),
                ("text on raised card", p.text, p.alt),
                ("weak text on page", p.weak, p.bg),
                ("weak text on card", p.weak, p.surface),
                ("weak text on raised card", p.weak, p.alt),
                ("button text", p.on_accent, p.accent),
                ("link on page", p.accent, p.bg),
                ("link on card", p.accent, p.surface),
                ("success note", p.ok_fg, p.ok_bg),
                ("warning note", p.warn_fg, p.warn_bg),
                ("error note", p.err_fg, p.err_bg),
                ("unsure word", p.text, p.unsure_bg),
            ] {
                // the criterion asks 4.5; the palettes keep 6.5 so that a screen in sunlight or an
                // ageing eye still reads them
                let c = contrast(fg, bg);
                assert!(c >= 6.5, "{l:?}: {name} is {c:.2}:1");
            }
        }
    }

    #[test]
    fn edges_and_the_focus_ring_can_be_seen() {
        for l in LOOKS {
            let p = Palette::of(l);
            for (name, a, b) in [
                ("edge of a card on the page", p.border, p.bg),
                ("edge of a field", p.border, p.surface),
                ("focus ring on the page", p.focus, p.bg),
                ("focus ring on a card", p.focus, p.surface),
                ("mark under an unsure word", p.unsure_line, p.surface),
                ("accent on the page", p.accent, p.bg),
            ] {
                let c = contrast(a, b);
                assert!(c >= 4.0, "{l:?}: {name} is {c:.2}:1 (3:1 is the criterion)");
            }
        }
    }

    #[test]
    fn the_choice_follows_the_person_first_then_the_system() {
        assert_eq!(Palette::pick(true, false).look, Look::HighContrast);
        assert_eq!(Palette::pick(true, true).look, Look::HighContrast);
        assert_eq!(Palette::pick(false, true).look, Look::Dark);
        assert_eq!(Palette::pick(false, false).look, Look::Light);
        assert!(Palette::of(Look::HighContrast).is_dark());
    }

    #[test]
    fn the_style_has_large_targets_and_no_animation() {
        let mut s = egui::Style::default();
        apply(&mut s, &Palette::of(Look::Light));
        assert!(s.spacing.interact_size.y >= TARGET && s.spacing.interact_size.x >= TARGET);
        assert_eq!(s.animation_time, 0.0);
        assert!(s.text_styles[&TextStyle::Body].size >= 16.0);
        assert!(s.text_styles[&TextStyle::Small].size >= 14.0);
    }
}
