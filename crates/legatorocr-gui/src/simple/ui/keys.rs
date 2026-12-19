//! The simple mode works without a mouse and tells a screen reader what each control is.
//!
//! The window is run without a display, frame by frame, with key presses as the only input:
//! everything it offers must be reachable with Tab and started with Enter or Space. With the
//! accessibility tree switched on, every control must also have a name.

use super::*;
use eframe::egui::accesskit::Role;
use eframe::egui::{Context, Event, Key, Modifiers, Pos2, RawInput, Rect, Vec2};
use std::collections::BTreeSet;

fn key(k: Key, pressed: bool) -> Event {
    Event::Key {
        key: k,
        physical_key: Some(k),
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

/// A window run frame by frame.
struct Rig {
    ctx: Context,
    state: State,
    t: f64,
    tree: Vec<(Role, String)>,
}

impl Rig {
    fn new(state: State, accessible: bool) -> Rig {
        let ctx = Context::default();
        if accessible {
            ctx.enable_accesskit();
        }
        Rig {
            ctx,
            state,
            t: 0.0,
            tree: Vec::new(),
        }
    }

    fn frame(&mut self, env: &Env, events: Vec<Event>) -> Vec<Action> {
        self.t += 0.05;
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1100.0, 800.0))),
            time: Some(self.t),
            events,
            ..Default::default()
        };
        let mut acts = Vec::new();
        let state = &mut self.state;
        let mut out = self.ctx.run_ui(raw, |ui| acts = state.show(ui, env));
        // nothing is drawn here, so the textures that were made are not wanted
        out.textures_delta.clear();
        if let Some(update) = out.platform_output.accesskit_update {
            self.tree = names(&update);
        }
        acts
    }

    fn press(&mut self, env: &Env, k: Key) -> Vec<Action> {
        self.frame(env, vec![key(k, true), key(k, false)])
    }

    fn settle(&mut self, env: &Env) {
        for _ in 0..4 {
            self.frame(env, vec![]);
        }
    }
}

/// The role and the name of every node of the accessibility tree.
fn names(update: &eframe::egui::accesskit::TreeUpdate) -> Vec<(Role, String)> {
    update
        .nodes
        .iter()
        .map(|(_, n)| {
            let name = n.label().or_else(|| n.value()).unwrap_or("").trim();
            (n.role(), name.to_string())
        })
        .collect()
}

fn env(pages: &[PathBuf]) -> Env<'_> {
    Env {
        lang: Lang::Ro,
        pages,
        tesseract: "",
        osd: false,
        tess: Tess::Missing,
    }
}

fn scan() -> Vec<PathBuf> {
    vec![PathBuf::from("/nonexistent/scan.png")]
}

#[derive(Default)]
struct Reached {
    actions: Vec<Action>,
    facts: BTreeSet<&'static str>,
}

impl Reached {
    fn has(&self, a: Action) -> bool {
        self.actions.contains(&a)
    }
}

/// Press Tab `k` times and then `activate`, for every `k` up to `most`, each time on a fresh
/// window, and collect everything that happened.
fn reach(make: impl Fn() -> State, pages: &[PathBuf], most: usize, activate: Key) -> Reached {
    let mut got = Reached::default();
    let env = env(pages);
    for k in 1..=most {
        let mut rig = Rig::new(make(), false);
        rig.settle(&env);
        for _ in 0..k {
            rig.press(&env, Key::Tab);
        }
        let mut acts = rig.press(&env, activate);
        acts.extend(rig.frame(&env, vec![]));
        for a in acts {
            if !got.actions.contains(&a) {
                got.actions.push(a);
            }
        }
        let st = &rig.state;
        for (on, name) in [
            (st.running.is_some(), "running"),
            (st.more_open, "more options"),
            (st.more_formats, "more formats"),
        ] {
            if on {
                got.facts.insert(name);
            }
        }
    }
    got
}

#[test]
fn the_start_screen_is_all_within_reach_of_the_keyboard() {
    for activate in [Key::Enter, Key::Space] {
        let got = reach(State::default, &[], 20, activate);
        let wanted = [
            Action::PickFiles { add: false },
            Action::Advanced { apply: false },
            Action::Zoom(0.1),
            Action::Zoom(-0.1),
            Action::PrefsChanged, // the contrast box
        ];
        for a in wanted {
            assert!(got.has(a), "{activate:?} reaches only {:?}", got.actions);
        }
    }
}

#[test]
fn the_options_screen_is_all_within_reach_of_the_keyboard() {
    let pages = scan();
    let got = reach(State::default, &pages, 60, Key::Enter);
    assert!(
        got.facts.contains("running"),
        "Convert cannot be pressed: {:?}",
        got.facts
    );
    assert!(got.facts.contains("more options"), "{:?}", got.facts);
    assert!(got.facts.contains("more formats"), "{:?}", got.facts);
    for a in [
        Action::PickFiles { add: false },
        Action::PickFiles { add: true },
        Action::PickFolder,
        Action::Advanced { apply: false },
        Action::PrefsChanged, // a kind of document, a format
    ] {
        assert!(got.has(a), "reached only {:?}", got.actions);
    }
}

#[test]
fn the_link_to_every_option_is_within_reach_when_the_options_are_open() {
    let pages = scan();
    let open = || State {
        more_open: true,
        ..State::default()
    };
    let got = reach(open, &pages, 80, Key::Enter);
    assert!(
        got.has(Action::Advanced { apply: true }),
        "reached only {:?}",
        got.actions
    );
}

/// What a screen reader would be told: every control has a name.
fn unnamed(rig: &Rig) -> Vec<Role> {
    use Role::*;
    rig.tree
        .iter()
        .filter(|(r, name)| {
            matches!(
                r,
                Button
                    | CheckBox
                    | RadioButton
                    | ComboBox
                    | TextInput
                    | MultilineTextInput
                    | Tab
                    | Link
                    | DisclosureTriangle
                    | Slider
            ) && name.is_empty()
        })
        .map(|(r, _)| *r)
        .collect()
}

fn controls(rig: &Rig) -> usize {
    use Role::*;
    rig.tree
        .iter()
        .filter(|(r, _)| matches!(r, Button | CheckBox | RadioButton | ComboBox))
        .count()
}

#[test]
fn every_control_has_a_name_for_a_screen_reader() {
    let pages = scan();
    let setups: [(&str, &[PathBuf], bool, bool); 3] = [
        ("start", &[], false, false),
        ("options", &pages, false, false),
        ("options, everything opened", &pages, true, true),
    ];
    for lang in Lang::ALL.map(|(l, _, _)| l) {
        for (name, pages, more, formats) in setups {
            let st = State {
                more_open: more,
                more_formats: formats,
                ..State::default()
            };
            let mut rig = Rig::new(st, true);
            let mut e = env(pages);
            e.lang = lang;
            rig.settle(&e);
            let bad = unnamed(&rig);
            assert!(
                bad.is_empty(),
                "{name} ({lang:?}): controls without a name: {bad:?}"
            );
            assert!(
                controls(&rig) >= 4,
                "{name} ({lang:?}): the tree holds {:?}",
                rig.tree
            );
            assert!(
                rig.tree
                    .iter()
                    .any(|(r, n)| *r == Role::Heading && !n.is_empty()),
                "{name} ({lang:?}): no heading"
            );
        }
    }
}

/// The check above must be able to fail: a button with no text is found.
#[test]
fn a_control_without_a_name_is_noticed() {
    let ctx = Context::default();
    ctx.enable_accesskit();
    let raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0))),
        ..Default::default()
    };
    let mut out = ctx.run_ui(raw, |ui| {
        let _ = ui.button("Named");
        let _ = ui.button("");
    });
    out.textures_delta.clear();
    let tree = names(&out.platform_output.accesskit_update.expect("the tree"));
    let buttons: Vec<&str> = tree
        .iter()
        .filter(|(r, _)| *r == Role::Button)
        .map(|(_, n)| n.as_str())
        .collect();
    assert!(
        buttons.contains(&"Named") && buttons.contains(&""),
        "{buttons:?}"
    );
}
