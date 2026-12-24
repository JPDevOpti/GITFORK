//! One module per region of the screen. Each exposes a pure `render` function.

pub mod branches;
pub mod commands;
pub mod explorer;
pub mod files;
pub mod graph;
pub mod keybar;
pub mod status;
pub mod topbar;
pub mod versions;

use ratatui::style::{Modifier, Style};
use ratatui::widgets::{Block, BorderType};

use super::theme::Theme;

/// The panels that can take keyboard focus, numbered as on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Graph,
    Status,
    Branches,
    Versions,
    Files,
    Explorer,
}

impl Panel {
    /// Every panel in number order, which is also the Tab order.
    pub const ALL: [Panel; 6] = [
        Panel::Graph,
        Panel::Status,
        Panel::Branches,
        Panel::Versions,
        Panel::Files,
        Panel::Explorer,
    ];

    pub fn number(self) -> u8 {
        match self {
            Panel::Graph => 0,
            Panel::Status => 1,
            Panel::Branches => 2,
            Panel::Versions => 3,
            Panel::Files => 4,
            Panel::Explorer => 5,
        }
    }

    pub fn from_number(number: u8) -> Option<Panel> {
        Panel::ALL.get(usize::from(number)).copied()
    }

    pub fn label(self) -> &'static str {
        match self {
            Panel::Graph => "Graph",
            Panel::Status => "Status",
            Panel::Branches => "Branches",
            Panel::Versions => "Versions",
            Panel::Files => "Files changed",
            Panel::Explorer => "Explorer",
        }
    }

    pub fn title(self) -> String {
        format!("[{}] {}", self.number(), self.label())
    }

    pub fn next(self) -> Panel {
        Panel::ALL[(usize::from(self.number()) + 1) % Panel::ALL.len()]
    }

    pub fn previous(self) -> Panel {
        let count = Panel::ALL.len();
        Panel::ALL[(usize::from(self.number()) + count - 1) % count]
    }
}

/// The rounded border every panel shares; the focused one uses the accent color.
pub fn bordered(title: String, focused: bool, theme: &Theme) -> Block<'static> {
    let (border, title_style) = if focused {
        (
            theme.accent,
            Style::new().fg(theme.accent).add_modifier(Modifier::BOLD),
        )
    } else {
        (theme.border, Style::new().fg(theme.dim))
    };

    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(border))
        .title(format!(" {title} "))
        .title_style(title_style)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_round_trip_through_from_number() {
        for panel in Panel::ALL {
            assert_eq!(Panel::from_number(panel.number()), Some(panel));
        }
        assert_eq!(Panel::from_number(6), None);
    }

    #[test]
    fn title_shows_the_number_and_the_label() {
        assert_eq!(Panel::Graph.title(), "[0] Graph");
        assert_eq!(Panel::Files.title(), "[4] Files changed");
    }

    #[test]
    fn next_and_previous_wrap_around() {
        assert_eq!(Panel::Explorer.next(), Panel::Graph);
        assert_eq!(Panel::Graph.previous(), Panel::Explorer);
        assert_eq!(Panel::Status.next(), Panel::Branches);
    }
}
