use ratatui::style::Color;

use crate::domain::ChangeKind;
use crate::graph::Lane;

/// Colors of the interface, taken from the approved mockup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub background: Color,
    pub text: Color,
    pub dim: Color,
    pub border: Color,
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
    pub lanes: [Color; 4],
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            background: Color::Rgb(0x0b, 0x2a, 0x30),
            text: Color::Rgb(0xe3, 0xf1, 0xf2),
            dim: Color::Rgb(0x9d, 0xbc, 0xc1),
            border: Color::Rgb(0x24, 0x60, 0x6b),
            selection: Color::Rgb(0x17, 0x52, 0x5e),
            on_color: Color::Rgb(0x06, 0x22, 0x2a),
            accent: Color::Rgb(0x2e, 0xc4, 0xd6),
            highlight: Color::Rgb(0xf2, 0xb8, 0x4b),
            added: Color::Rgb(0x5f, 0xd3, 0x8d),
            deleted: Color::Rgb(0xff, 0x8f, 0x8f),
            lanes: [
                Color::Rgb(0x2e, 0xc4, 0xd6),
                Color::Rgb(0x4d, 0x94, 0xff),
                Color::Rgb(0xe0, 0x5a, 0xd8),
                Color::Rgb(0xff, 0x6b, 0x93),
            ],
        }
    }
}

impl Theme {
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

        assert_eq!(theme.lane(Lane(4)), theme.lane(Lane(0)));
        assert_eq!(theme.lane(Lane(5)), theme.lane(Lane(1)));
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
