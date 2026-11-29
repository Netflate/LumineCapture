use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

use log::warn;

use crate::config::Binding;
use crate::tools::Tool;
use crate::types::Finish;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub logo: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    Char(char),
    Escape,
    Enter,
    Space,
    Tab,
    Backspace,
    Delete,
    Insert,
    Home,
    End,
    PageUp,
    PageDown,
    Left,
    Right,
    Up,
    Down,
    RightClick,
    F(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Chord {
    pub mods: Mods,
    pub key: Key,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Accept,
    Finish(Finish),
    Cancel,
    Back,
    BackOrCancel,
    Undo,
    Redo,
    SelectAll,
    LastSelection,
    Delete,
    ToggleUi,
    ToggleMagnifier,
    ScrollCapture,
    SizeUp,
    SizeDown,
    ZoomIn,
    ZoomOut,
    ZoomFit,
    ZoomActual,
    Tool(Tool),
    Move { dir: Dir, fast: bool },
    Resize { dir: Dir, fast: bool },
}

pub const ACTIONS: &[(&str, Action, &[&str])] = &[
    ("accept", Action::Accept, &["Return"]),
    ("copy", Action::Finish(Finish::Copy), &["Ctrl+C"]),
    ("save", Action::Finish(Finish::Save), &["Ctrl+S"]),
    ("pin", Action::Finish(Finish::Pin), &["Ctrl+P"]),
    ("cancel", Action::Cancel, &["Escape"]),
    ("back", Action::Back, &["RightClick"]),
    ("undo", Action::Undo, &["Ctrl+Z"]),
    ("redo", Action::Redo, &["Ctrl+Shift+Z", "Ctrl+Y"]),
    ("select_all", Action::SelectAll, &["Ctrl+A"]),
    ("last_selection", Action::LastSelection, &["L"]),
    ("delete", Action::Delete, &["Delete", "Backspace"]),
    ("toggle_ui", Action::ToggleUi, &["Space"]),
    ("toggle_magnifier", Action::ToggleMagnifier, &["M"]),
    ("scroll_capture", Action::ScrollCapture, &["Ctrl+Shift+S"]),
    ("size_up", Action::SizeUp, &["]"]),
    ("size_down", Action::SizeDown, &["["]),
    ("zoom_in", Action::ZoomIn, &["Ctrl+=", "Ctrl+Shift+="]),
    ("zoom_out", Action::ZoomOut, &["Ctrl+-"]),
    ("zoom_fit", Action::ZoomFit, &["Ctrl+0"]),
    ("zoom_actual", Action::ZoomActual, &["Ctrl+1"]),
    ("tool_selection", Action::Tool(Tool::Selection), &["S"]),
    ("tool_pick", Action::Tool(Tool::Pick), &["V"]),
    ("tool_ocr", Action::Tool(Tool::Ocr), &["O"]),
    ("tool_eyedropper", Action::Tool(Tool::Eyedropper), &["G"]),
    ("tool_text", Action::Tool(Tool::Text), &["T"]),
    ("tool_pen", Action::Tool(Tool::Pen), &["P"]),
    ("tool_highlighter", Action::Tool(Tool::Highlighter), &["H"]),
    ("tool_line", Action::Tool(Tool::Line), &["D"]),
    ("tool_arrow", Action::Tool(Tool::Arrow), &["A"]),
    ("tool_rectangle", Action::Tool(Tool::Rectangle), &["R"]),
    ("tool_circle", Action::Tool(Tool::Circle), &["C"]),
    (
        "tool_numerated_arrow",
        Action::Tool(Tool::NumeratedArrow),
        &["N"],
    ),
    ("tool_redact", Action::Tool(Tool::Redact), &["X"]),
    (
        "move_left",
        Action::Move {
            dir: Dir::Left,
            fast: false,
        },
        &["Shift+Left"],
    ),
    (
        "move_right",
        Action::Move {
            dir: Dir::Right,
            fast: false,
        },
        &["Shift+Right"],
    ),
    (
        "move_up",
        Action::Move {
            dir: Dir::Up,
            fast: false,
        },
        &["Shift+Up"],
    ),
    (
        "move_down",
        Action::Move {
            dir: Dir::Down,
            fast: false,
        },
        &["Shift+Down"],
    ),
    (
        "move_left_fast",
        Action::Move {
            dir: Dir::Left,
            fast: true,
        },
        &["Left"],
    ),
    (
        "move_right_fast",
        Action::Move {
            dir: Dir::Right,
            fast: true,
        },
        &["Right"],
    ),
    (
        "move_up_fast",
        Action::Move {
            dir: Dir::Up,
            fast: true,
        },
        &["Up"],
    ),
    (
        "move_down_fast",
        Action::Move {
            dir: Dir::Down,
            fast: true,
        },
        &["Down"],
    ),
    (
        "resize_left",
        Action::Resize {
            dir: Dir::Left,
            fast: false,
        },
        &["Alt+Shift+Left"],
    ),
    (
        "resize_right",
        Action::Resize {
            dir: Dir::Right,
            fast: false,
        },
        &["Alt+Shift+Right"],
    ),
    (
        "resize_up",
        Action::Resize {
            dir: Dir::Up,
            fast: false,
        },
        &["Alt+Shift+Up"],
    ),
    (
        "resize_down",
        Action::Resize {
            dir: Dir::Down,
            fast: false,
        },
        &["Alt+Shift+Down"],
    ),
    (
        "resize_left_fast",
        Action::Resize {
            dir: Dir::Left,
            fast: true,
        },
        &["Alt+Left"],
    ),
    (
        "resize_right_fast",
        Action::Resize {
            dir: Dir::Right,
            fast: true,
        },
        &["Alt+Right"],
    ),
    (
        "resize_up_fast",
        Action::Resize {
            dir: Dir::Up,
            fast: true,
        },
        &["Alt+Up"],
    ),
    (
        "resize_down_fast",
        Action::Resize {
            dir: Dir::Down,
            fast: true,
        },
        &["Alt+Down"],
    ),
];

const PUNCTUATION: &[(char, &str)] = &[
    ('[', "bracketleft"),
    (']', "bracketright"),
    ('-', "minus"),
    ('=', "equal"),
    (';', "semicolon"),
    ('\'', "apostrophe"),
    (',', "comma"),
    ('.', "period"),
    ('/', "slash"),
    ('\\', "backslash"),
    ('`', "grave"),
];

fn parse_key(name: &str) -> Result<Key, String> {
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        if c.is_ascii_alphanumeric() {
            return Ok(Key::Char(c.to_ascii_lowercase()));
        }
        if PUNCTUATION.iter().any(|(p, _)| *p == c) {
            return Ok(Key::Char(c));
        }
        return Err(format!(
            "{name:?} is not a key, for shifted symbols write Shift and the base key"
        ));
    }

    let lower = name.to_ascii_lowercase();
    if let Some((c, _)) = PUNCTUATION.iter().find(|(_, n)| *n == lower) {
        return Ok(Key::Char(*c));
    }
    if let Some(n) = lower.strip_prefix('f')
        && let Ok(n) = n.parse::<u8>()
        && (1..=24).contains(&n)
    {
        return Ok(Key::F(n));
    }
    Ok(match lower.as_str() {
        "rightclick" => Key::RightClick,
        "escape" | "esc" => Key::Escape,
        "return" | "enter" => Key::Enter,
        "space" => Key::Space,
        "tab" => Key::Tab,
        "backspace" => Key::Backspace,
        "delete" | "del" => Key::Delete,
        "insert" | "ins" => Key::Insert,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" | "page_up" => Key::PageUp,
        "pagedown" | "page_down" => Key::PageDown,
        "left" => Key::Left,
        "right" => Key::Right,
        "up" => Key::Up,
        "down" => Key::Down,
        _ => return Err(format!("unknown key {name:?}")),
    })
}

pub fn parse(text: &str) -> Result<Chord, String> {
    let mut parts: Vec<&str> = text.split('+').map(str::trim).collect();
    let key = parts
        .pop()
        .filter(|k| !k.is_empty())
        .ok_or_else(|| format!("{text:?} has no key"))?;

    let mut mods = Mods::default();
    for part in parts {
        let flag = match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => &mut mods.ctrl,
            "shift" => &mut mods.shift,
            "alt" => &mut mods.alt,
            "super" | "meta" | "logo" => &mut mods.logo,
            _ => return Err(format!("unknown modifier {part:?} in {text:?}")),
        };
        *flag = true;
    }
    Ok(Chord {
        mods,
        key: parse_key(key)?,
    })
}

pub struct Keymap {
    binds: HashMap<Chord, Action>,
}

impl Keymap {
    // wrong bindings fall back to defaults per-action
    pub fn build(overrides: &BTreeMap<String, Binding>) -> Self {
        for name in overrides.keys() {
            if !ACTIONS.iter().any(|(n, ..)| n == name) {
                warn!("config: keys.{name} is not an action, ignoring it");
            }
        }

        let mut binds = HashMap::new();
        let mut owners: HashMap<Chord, &str> = HashMap::new();
        for (name, action, defaults) in ACTIONS {
            let chords = match overrides.get(*name) {
                Some(binding) => match binding.chords().iter().map(|c| parse(c)).collect() {
                    Ok(chords) => chords,
                    Err(e) => {
                        warn!("config: keys.{name}: {e}, using the default");
                        parse_all(defaults)
                    }
                },
                None => parse_all(defaults),
            };
            for chord in chords {
                if let Some(owner) = owners.get(&chord) {
                    if (*owner == "cancel" && *name == "back")
                        || (*owner == "back" && *name == "cancel")
                    {
                        binds.insert(chord, Action::BackOrCancel);
                        continue;
                    }
                    warn!(
                        "config: keys.{name} reuses a chord of keys.{owner}, keeping keys.{owner}"
                    );
                    continue;
                }
                owners.insert(chord, name);
                binds.insert(chord, *action);
            }
        }
        Self { binds }
    }

    pub fn lookup(&self, chord: Chord) -> Option<Action> {
        self.binds.get(&chord).copied()
    }
}

pub fn shown(name: &str) -> String {
    shown_in(name, &crate::config::get().keys.0)
}

fn shown_in(name: &str, overrides: &BTreeMap<String, Binding>) -> String {
    let own = overrides.get(name).and_then(|binding| {
        let chords = binding.chords();
        chords
            .iter()
            .all(|c| parse(c).is_ok())
            .then(|| chords.first().map(|c| c.trim().to_string()))
            .flatten()
    });
    own.or_else(|| {
        ACTIONS
            .iter()
            .find(|(n, ..)| *n == name)
            .and_then(|(_, _, defaults)| defaults.first())
            .map(|c| c.to_string())
    })
    .unwrap_or_default()
}

fn parse_all(chords: &[&str]) -> Vec<Chord> {
    chords
        .iter()
        .map(|c| parse(c).expect("default chords parse"))
        .collect()
}

pub fn map() -> &'static Keymap {
    static MAP: OnceLock<Keymap> = OnceLock::new();
    MAP.get_or_init(|| Keymap::build(&crate::config::get().keys.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(mods: Mods, key: Key) -> Chord {
        Chord { mods, key }
    }

    const CTRL: Mods = Mods {
        ctrl: true,
        shift: false,
        alt: false,
        logo: false,
    };

    #[test]
    fn modifiers_parse_in_any_order_and_case() {
        let expected = chord(
            Mods {
                ctrl: true,
                shift: true,
                ..Mods::default()
            },
            Key::Char('z'),
        );
        assert_eq!(parse("Ctrl+Shift+Z").unwrap(), expected);
        assert_eq!(parse("shift + control + z").unwrap(), expected);
    }

    #[test]
    fn named_and_punctuation_keys_parse() {
        assert_eq!(parse("Return").unwrap().key, Key::Enter);
        assert_eq!(parse("esc").unwrap().key, Key::Escape);
        assert_eq!(parse("rightclick").unwrap().key, Key::RightClick);
        assert_eq!(
            parse("Ctrl+RightClick").unwrap(),
            chord(CTRL, Key::RightClick)
        );
        assert_eq!(parse("F12").unwrap().key, Key::F(12));
        assert_eq!(parse("[").unwrap().key, Key::Char('['));
        assert_eq!(parse("bracketright").unwrap().key, Key::Char(']'));
        assert_eq!(
            parse("Super+1").unwrap(),
            chord(
                Mods {
                    logo: true,
                    ..Mods::default()
                },
                Key::Char('1')
            )
        );
    }

    #[test]
    fn bad_chords_are_rejected() {
        assert!(parse("").is_err());
        assert!(parse("Ctrl+").is_err());
        assert!(parse("Hyper+A").is_err());
        assert!(parse("!").is_err());
        assert!(parse("F25").is_err());
    }

    #[test]
    fn defaults_parse_and_never_collide() {
        let mut seen = HashMap::new();
        for (name, _, defaults) in ACTIONS {
            for text in *defaults {
                let chord = parse(text).unwrap();
                assert!(seen.insert(chord, *name).is_none(), "{name} reuses {text}");
            }
        }
    }

    #[test]
    fn override_replaces_the_defaults() {
        let overrides = BTreeMap::from([("copy".into(), Binding::One("Ctrl+Shift+C".into()))]);
        let map = Keymap::build(&overrides);
        assert_eq!(map.lookup(chord(CTRL, Key::Char('c'))), None);
        assert_eq!(
            map.lookup(parse("Ctrl+Shift+C").unwrap()),
            Some(Action::Finish(Finish::Copy))
        );
    }

    #[test]
    fn empty_binding_disables_the_action() {
        let overrides = BTreeMap::from([("tool_ocr".into(), Binding::One(String::new()))]);
        let map = Keymap::build(&overrides);
        assert_eq!(map.lookup(parse("O").unwrap()), None);
    }

    #[test]
    fn a_bad_binding_keeps_only_its_own_default() {
        let overrides = BTreeMap::from([
            ("save".into(), Binding::One("Ctrl+Nope".into())),
            ("pin".into(), Binding::One("Ctrl+Shift+P".into())),
        ]);
        let map = Keymap::build(&overrides);
        assert_eq!(
            map.lookup(chord(CTRL, Key::Char('s'))),
            Some(Action::Finish(Finish::Save))
        );
        assert_eq!(
            map.lookup(parse("Ctrl+Shift+P").unwrap()),
            Some(Action::Finish(Finish::Pin))
        );
    }

    #[test]
    fn a_duplicate_chord_keeps_the_first_action() {
        let overrides = BTreeMap::from([("save".into(), Binding::One("Ctrl+C".into()))]);
        let map = Keymap::build(&overrides);
        assert_eq!(
            map.lookup(chord(CTRL, Key::Char('c'))),
            Some(Action::Finish(Finish::Copy))
        );
    }

    #[test]
    fn a_cancel_and_back_chord_goes_back_first() {
        let overrides = BTreeMap::from([
            (
                "cancel".into(),
                Binding::Many(vec!["Escape".into(), "RightClick".into()]),
            ),
            ("back".into(), Binding::One("RightClick".into())),
        ]);
        let map = Keymap::build(&overrides);
        assert_eq!(
            map.lookup(parse("RightClick").unwrap()),
            Some(Action::BackOrCancel)
        );
        assert_eq!(map.lookup(parse("Escape").unwrap()), Some(Action::Cancel));
    }

    #[test]
    fn shown_chord_is_the_default() {
        let none = BTreeMap::new();
        assert_eq!(shown_in("copy", &none), "Ctrl+C");
        assert_eq!(shown_in("cancel", &none), "Escape");
    }

    #[test]
    fn shown_chord_follows_a_valid_override() {
        let overrides = BTreeMap::from([("copy".into(), Binding::One("Ctrl+Shift+C".into()))]);
        assert_eq!(shown_in("copy", &overrides), "Ctrl+Shift+C");
    }

    #[test]
    fn shown_chord_falls_back_on_a_bad_override() {
        let overrides = BTreeMap::from([(
            "copy".into(),
            Binding::Many(vec!["Ctrl+K".into(), "Nonsense+".into()]),
        )]);
        assert_eq!(shown_in("copy", &overrides), "Ctrl+C");
    }

    #[test]
    fn shown_chord_is_the_first_of_many() {
        let overrides = BTreeMap::from([(
            "copy".into(),
            Binding::Many(vec!["Alt+C".into(), "Ctrl+K".into()]),
        )]);
        assert_eq!(shown_in("copy", &overrides), "Alt+C");
    }
}
