use ratatui::style::Color;

use crate::domain::ChangeKind;
use crate::graph::Lane;

/// Catppuccin Mocha, the only palette the interface draws from.
mod mocha {
    use ratatui::style::Color;

    pub const TEXT: Color = Color::Rgb(0xcd, 0xd6, 0xf4);
    pub const OVERLAY2: Color = Color::Rgb(0x93, 0x99, 0xb2);
    pub const SURFACE2: Color = Color::Rgb(0x58, 0x5b, 0x70);
    pub const SURFACE1: Color = Color::Rgb(0x45, 0x47, 0x5a);
    pub const BASE: Color = Color::Rgb(0x1e, 0x1e, 0x2e);
    pub const CRUST: Color = Color::Rgb(0x11, 0x11, 0x1b);
    pub const MAUVE: Color = Color::Rgb(0xcb, 0xa6, 0xf7);
    pub const LAVENDER: Color = Color::Rgb(0xb4, 0xbe, 0xfe);
    pub const BLUE: Color = Color::Rgb(0x89, 0xb4, 0xfa);
    pub const SAPPHIRE: Color = Color::Rgb(0x74, 0xc7, 0xec);
    pub const TEAL: Color = Color::Rgb(0x94, 0xe2, 0xd5);
    pub const GREEN: Color = Color::Rgb(0xa6, 0xe3, 0xa1);
    pub const YELLOW: Color = Color::Rgb(0xf9, 0xe2, 0xaf);
    pub const PEACH: Color = Color::Rgb(0xfa, 0xb3, 0x87);
    pub const RED: Color = Color::Rgb(0xf3, 0x8b, 0xa8);
    pub const PINK: Color = Color::Rgb(0xf5, 0xc2, 0xe7);
}

/// Colors of the interface, by role.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub background: Color,
    pub text: Color,
    pub dim: Color,
    pub border: Color,
    /// Indent rules of the file tree, quieter than a border.
    pub rule: Color,
    /// Folders that hold a change.
    pub folder: Color,
    /// Background of the selected row and of the current branch.
    pub selection: Color,
    /// Text drawn on top of a lane color, such as a branch label.
    pub on_color: Color,
    /// Focused panel border, key hints and the app badge.
    pub accent: Color,
    /// Hashes, tags and pending changes.
    pub highlight: Color,
    pub added: Color,
    pub deleted: Color,
    /// One color per graph lane; lanes beyond the last one wrap around.
    /// None repeats the accent or a change color, so a lane never reads as
    /// focus, a hash or a diff sign.
    pub lanes: [Color; 6],
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            background: mocha::BASE,
            text: mocha::TEXT,
            dim: mocha::OVERLAY2,
            border: mocha::SURFACE2,
            rule: mocha::SURFACE1,
            folder: mocha::BLUE,
            selection: mocha::SURFACE1,
            on_color: mocha::CRUST,
            accent: mocha::MAUVE,
            highlight: mocha::YELLOW,
            added: mocha::GREEN,
            deleted: mocha::RED,
            lanes: [
                mocha::BLUE,
                mocha::PINK,
                mocha::TEAL,
                mocha::PEACH,
                mocha::LAVENDER,
                mocha::SAPPHIRE,
            ],
        }
    }
}

/// Color family of a file type icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Blue,
    Yellow,
    Peach,
    Green,
    Mauve,
    /// No color of its own: drawn like dim text.
    Plain,
}

impl Theme {
    pub fn tone(&self, tone: Tone) -> Color {
        match tone {
            Tone::Blue => mocha::BLUE,
            Tone::Yellow => mocha::YELLOW,
            Tone::Peach => mocha::PEACH,
            Tone::Green => mocha::GREEN,
            Tone::Mauve => mocha::MAUVE,
            Tone::Plain => self.dim,
        }
    }

    pub fn lane(&self, lane: Lane) -> Color {
        self.lanes[lane.0 % self.lanes.len()]
    }

    /// The lane color washed into the background, for the row of a commit.
    pub fn tint(&self, lane: Lane) -> Color {
        blend(self.background, self.lane(lane), 0.13)
    }

    pub fn change(&self, kind: ChangeKind) -> Color {
        match kind {
            ChangeKind::Added => self.added,
            ChangeKind::Modified => self.highlight,
            ChangeKind::Deleted => self.deleted,
            ChangeKind::Untracked => self.highlight,
        }
    }
}

/// Mixes `amount` of `over` into `base`. Colors that are not RGB are returned
/// as `base`, since there is nothing to mix.
fn blend(base: Color, over: Color, amount: f32) -> Color {
    let (Color::Rgb(base_r, base_g, base_b), Color::Rgb(over_r, over_g, over_b)) = (base, over)
    else {
        return base;
    };
    let mix = |from: u8, to: u8| {
        (f32::from(from) + (f32::from(to) - f32::from(from)) * amount).round() as u8
    };
    Color::Rgb(
        mix(base_r, over_r),
        mix(base_g, over_g),
        mix(base_b, over_b),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lanes_beyond_the_palette_wrap_around() {
        let theme = Theme::default();

        let count = theme.lanes.len();

        assert_eq!(theme.lane(Lane(count)), theme.lane(Lane(0)));
        assert_eq!(theme.lane(Lane(count + 1)), theme.lane(Lane(1)));
    }

    #[test]
    fn tint_sits_between_the_background_and_the_lane_color() {
        assert_eq!(
            blend(Color::Rgb(0, 100, 200), Color::Rgb(100, 0, 200), 0.5),
            Color::Rgb(50, 50, 200)
        );
        assert_eq!(
            blend(Color::Rgb(10, 10, 10), Color::Rgb(250, 250, 250), 0.0),
            Color::Rgb(10, 10, 10)
        );
    }
}
