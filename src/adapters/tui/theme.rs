use ratatui::style::Color;

/// Colors of the interface, taken from the approved mockup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub background: Color,
    pub text: Color,
    pub dim: Color,
    pub border: Color,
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
