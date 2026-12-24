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
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType};

use super::theme::Theme;
use crate::domain::Hash;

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

/// First seven characters of a hash, the way git abbreviates it.
pub fn short(hash: &Hash) -> &str {
    hash.0.get(..7).unwrap_or(&hash.0)
}

/// `text` cut to `width` columns, ending in `…` when something was dropped.
pub fn fit(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        return text.to_owned();
    }
    match width {
        0 => String::new(),
        _ => text.chars().take(width - 1).chain(['…']).collect(),
    }
}

/// `left` and `right` at both ends of a line `width` columns wide. `left` is
/// cut to make room; the returned line never exceeds `width`.
pub fn spread<'a>(left: Vec<Span<'a>>, right: Vec<Span<'a>>, width: usize) -> Line<'a> {
    let right_width: usize = right.iter().map(Span::width).sum();
    let room = width.saturating_sub(right_width + 1);

    let mut spans = Vec::with_capacity(left.len() + right.len() + 1);
    let mut used = 0;
    for span in left {
        let available = room.saturating_sub(used);
        if available == 0 {
            break;
        }
        let text = fit(&span.content, available);
        used += text.chars().count();
        spans.push(Span::styled(text, span.style));
    }
    spans.push(Span::raw(
        " ".repeat(width.saturating_sub(used + right_width)),
    ));
    spans.extend(right);
    Line::from(spans)
}

/// Keeps `lines` within `height` rows, replacing what does not fit with a
/// final `+N more` row.
pub fn clamp<'a>(mut lines: Vec<Line<'a>>, height: usize, theme: &Theme) -> Vec<Line<'a>> {
    if lines.len() > height && height > 0 {
        let hidden = lines.len() - (height - 1);
        lines.truncate(height - 1);
        lines.push(Line::styled(
            format!("+{hidden} more"),
            Style::new().fg(theme.dim),
        ));
    }
    lines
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
    fn short_keeps_seven_characters_of_a_hash() {
        assert_eq!(short(&Hash("a3f9c21d8e0b".to_owned())), "a3f9c21");
        assert_eq!(short(&Hash("abc".to_owned())), "abc");
    }

    #[test]
    fn fit_cuts_long_text_with_an_ellipsis() {
        assert_eq!(fit("develop", 7), "develop");
        assert_eq!(fit("feature/graph", 8), "feature…");
        assert_eq!(fit("anything", 0), "");
    }

    #[test]
    fn spread_pushes_the_right_part_to_the_edge_and_cuts_the_left_one() {
        let text =
            |line: Line| -> String { line.spans.iter().map(|s| s.content.as_ref()).collect() };

        assert_eq!(
            text(spread(vec!["main".into()], vec!["2h".into()], 10)),
            "main    2h"
        );
        assert_eq!(
            text(spread(vec!["feature/graph".into()], vec!["2h".into()], 10)),
            "featur… 2h"
        );
    }

    #[test]
    fn clamp_replaces_the_overflow_with_a_count() {
        let theme = Theme::default();
        let lines = |count: usize| {
            (0..count)
                .map(|i| Line::raw(i.to_string()))
                .collect::<Vec<_>>()
        };

        let clamped = clamp(lines(5), 3, &theme);

        assert_eq!(clamped.len(), 3);
        assert_eq!(clamped[2].spans[0].content, "+3 more");
        assert_eq!(clamp(lines(3), 3, &theme).len(), 3);
    }

    #[test]
    fn next_and_previous_wrap_around() {
        assert_eq!(Panel::Explorer.next(), Panel::Graph);
        assert_eq!(Panel::Graph.previous(), Panel::Explorer);
        assert_eq!(Panel::Status.next(), Panel::Branches);
    }
}
