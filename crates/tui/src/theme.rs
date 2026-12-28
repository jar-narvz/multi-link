//! Quiet board palette. Environment access belongs to the CLI; selection here is deterministic.
use std::ffi::OsStr;

use ratatui::{
    buffer::Buffer,
    style::{Color, Modifier, Style},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorMode {
    Truecolor,
    Indexed,
    NoColor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    pub mode: ColorMode,
    pub screen: Color,
    pub waiting_card: Color,
    pub busy_card: Color,
    pub your_turn_card: Color,
    pub stuck_card: Color,
    pub working: Color,
    pub ended: Color,
    pub selected: Color,
    pub text: Color,
    pub secondary: Color,
    pub claude: Color,
    pub claude_dim: Color,
    pub codex: Color,
    pub codex_dim: Color,
    pub needs_you: Color,
    pub warning: Color,
    pub track: Color,
    pub border: Color,
    pub done: Color,
    pub now: Color,
    pub child: Color,
    pub graph_selected: Color,
    pub codex_box: Color,
    pub claude_strip: Color,
    pub codex_strip: Color,
}

impl Theme {
    /// A nonempty NO_COLOR takes precedence, regardless of COLORTERM.
    pub fn from_env(colorterm: Option<&str>, no_color: Option<&OsStr>) -> Self {
        let mode = if no_color.is_some_and(|value| !value.is_empty()) {
            ColorMode::NoColor
        } else if matches!(colorterm, Some("truecolor" | "24bit")) {
            ColorMode::Truecolor
        } else {
            ColorMode::Indexed
        };
        // Indexed roles use the nearest xterm RGB entry (16–255). Faint tints
        // collapse to the screen colour rather than becoming heavier grey fills.
        let color = |r, g, b, index| match mode {
            ColorMode::Truecolor => Color::Rgb(r, g, b),
            ColorMode::Indexed => Color::Indexed(index),
            ColorMode::NoColor => Color::Reset,
        };
        Self {
            mode,
            screen: color(0x0E, 0x10, 0x14, 233),
            waiting_card: color(0x17, 0x16, 0x10, 233),
            busy_card: color(0x18, 0x14, 0x10, 233),
            your_turn_card: color(0x10, 0x17, 0x13, 233),
            stuck_card: color(0x19, 0x12, 0x13, 233),
            working: color(0xCB, 0x7F, 0x45, 173),
            ended: color(0x8B, 0x90, 0x99, 246),
            selected: color(0x22, 0x28, 0x34, 235),
            text: color(0xD7, 0xDA, 0xE0, 253),
            secondary: color(0x9A, 0xA1, 0xAE, 247),
            claude: color(0xD3, 0xA2, 0x83, 180),
            claude_dim: color(0x8A, 0x70, 0x5E, 95),
            codex: color(0x8F, 0xAB, 0xCF, 110),
            codex_dim: color(0x60, 0x75, 0x8E, 66),
            needs_you: color(0xD4, 0xBB, 0x6A, 179),
            warning: color(0xD1, 0x7F, 0x7A, 174),
            track: color(0x22, 0x26, 0x2F, 236),
            border: color(0x2A, 0x2F, 0x3A, 236),
            now: color(0xB0, 0x91, 0xB0, 139),
            done: color(0x76, 0xB0, 0x8A, 108),
            child: color(0x12, 0x15, 0x1B, 233),
            graph_selected: color(0x1B, 0x21, 0x30, 235),
            codex_box: color(0x12, 0x1A, 0x26, 234),
            claude_strip: color(0x3A, 0x2A, 0x1F, 236),
            codex_strip: color(0x1E, 0x2A, 0x3D, 236),
        }
    }

    /// Session appearance uses presentation status, never the history/order state.
    pub fn status_color(self, status: multi_link_model::Status) -> Color {
        use multi_link_model::Status::*;
        match status {
            Working => self.working,
            YourTurn => self.done,
            NeedsYou => self.needs_you,
            Stuck => self.warning,
            Ended | Unknown | Idle => self.ended,
        }
    }

    pub fn status_background(self, status: multi_link_model::Status) -> Color {
        use multi_link_model::Status::*;
        match status {
            Working => self.busy_card,
            YourTurn => self.your_turn_card,
            NeedsYou => self.waiting_card,
            Stuck => self.stuck_card,
            Ended | Unknown | Idle => self.screen,
        }
    }

    /// Text uses explicit backgrounds and no terminal-dependent DIM modifier.
    pub fn text_style(self, foreground: Color, background: Color) -> Style {
        Style::default().fg(foreground).bg(background)
    }

    /// Preserve glyphs and selection while stripping colours and DIM for NO_COLOR.
    pub fn apply_no_color(self, buffer: &mut Buffer) {
        if self.mode == ColorMode::NoColor {
            for cell in &mut buffer.content {
                cell.fg = Color::Reset;
                cell.bg = Color::Reset;
                cell.modifier.remove(Modifier::DIM);
            }
        }
    }
}
