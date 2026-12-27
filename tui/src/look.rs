//! The colours, and nothing else has any. adrs/terminal.md says where they come from.

use crate::screen::{Rgb, Style};

/// ph finds these two by their exact values, and gives them their light and their turning colours.
const NEON: Rgb = (184, 44, 255);
const NEON_GROUND: Rgb = (55, 13, 77);
const PURPLE: Rgb = (168, 112, 255);
const BLUE: Rgb = (0, 176, 255);
const PINK: Rgb = (255, 94, 135);
const GROUND: Rgb = (30, 20, 48);
const SELECTED: Rgb = (50, 34, 77);
const RED: Rgb = (255, 92, 92);
const BRIGHT: Rgb = (230, 230, 230);
const NAME: Rgb = (176, 176, 186);
const DIM: Rgb = (150, 150, 150);

#[derive(Clone, Copy, PartialEq)]
pub enum Look {
    /// In a pane of ph.
    Pane,
    Own,
    /// NO_COLOR is set.
    Plain,
}

/// What is drawn. All from Ground to Place stand in the status line.
#[derive(Clone, Copy)]
pub enum Part {
    Ground,
    Name,
    Less,
    Changed,
    Recording,
    Place,
    Selected,
    Sign,
    Info,
    Error,
}

impl Look {
    /// The variables are only looked for, never shown.
    pub fn new() -> Look {
        let set = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
        match (set("NO_COLOR"), set("PH_PANE")) {
            (true, _) => Look::Plain,
            (_, true) => Look::Pane,
            _ => Look::Own,
        }
    }

    pub fn of(self, part: Part) -> Style {
        use Part::*;
        let selected = matches!(part, Selected);
        if self == Look::Plain {
            return Style {
                reversed: selected,
                ..Style::default()
            };
        }
        let pane = self == Look::Pane;
        // On the neon ground only neon and bright letters stand, since others get a fringe there.
        let letters = match part {
            Sign if pane => NEON,
            Changed | Recording if pane => NEON,
            Ground | Name | Less | Place if pane => BRIGHT,
            Sign => PURPLE,
            Changed => PINK,
            Recording => BLUE,
            Name => NAME,
            Less | Info => DIM,
            Error => RED,
            Ground | Place | Selected => BRIGHT,
        };
        let ground = match part {
            Sign | Info | Error => None,
            _ if pane => Some(NEON_GROUND),
            Selected => Some(SELECTED),
            _ => Some(GROUND),
        };
        Style {
            letters: Some(letters),
            ground,
            ..Style::default()
        }
    }

    /// The ground that leads the status line in a mode: purple, blue while typing, pink while selecting.
    pub fn lead(self, mode: &str) -> Rgb {
        match mode {
            _ if self == Look::Pane => NEON_GROUND,
            "INSERT" | "REPLACE" => BLUE,
            "VISUAL" | "V-LINE" | "V-BLOCK" => PINK,
            _ => PURPLE,
        }
    }

    pub fn piece(self, ground: Rgb) -> Style {
        let letters = if self == Look::Pane { NEON } else { GROUND };
        match self {
            Look::Plain => Style::default(),
            _ => Style {
                letters: Some(letters),
                ground: Some(ground),
                bold: true,
                reversed: false,
            },
        }
    }
}
