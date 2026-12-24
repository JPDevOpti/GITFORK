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

use ratatui::Frame;
use ratatui::layout::{Margin, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType};

use super::theme::Theme;
use crate::domain::{ChangeKind, FileChange, Hash};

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
    bordered_after(0, title, focused, theme)
}

/// The same border with `lead` columns kept free before the title, and one
/// of border after them, for what a panel draws there itself.
pub fn bordered_after(lead: u16, title: String, focused: bool, theme: &Theme) -> Block<'static> {
    let (border, title_style) = if focused {
        (
            theme.accent,
            Style::new().fg(theme.accent).add_modifier(Modifier::BOLD),
        )
    } else {
        (theme.border, Style::new().fg(theme.dim))
    };

    let mut block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(border))
        .title_style(title_style);
    if lead > 0 {
        block = block.title(" ".repeat(usize::from(lead)));
    }
    block.title(format!(" {title} "))
}

/// `block` with the position of the cursor in its list on the bottom border,
/// such as `3/27`: row `position` of `len`, counted from zero. Nothing is
/// added when the `listed` rows the panel holds fit in `list`, where it
/// draws them.
pub fn with_position(
    block: Block<'static>,
    (position, len): (usize, usize),
    listed: usize,
    list: Rect,
) -> Block<'static> {
    if listed <= usize::from(list.height) {
        return block;
    }
    block.title_bottom(Line::from(format!(" {}/{len} ", position + 1)).right_aligned())
}

/// How many files of each kind `changes` holds, such as
/// `3 modified · 1 untracked`. A kind without files is left out.
pub fn change_counts(changes: &[FileChange]) -> String {
    let kinds = [
        (ChangeKind::Added, "added"),
        (ChangeKind::Modified, "modified"),
        (ChangeKind::Deleted, "deleted"),
        (ChangeKind::Untracked, "untracked"),
    ];
    let counts: Vec<String> = kinds
        .into_iter()
        .filter_map(|(kind, name)| {
            let files = changes.iter().filter(|change| change.kind == kind).count();
            (files > 0).then(|| format!("{files} {name}"))
        })
        .collect();
    counts.join(" · ")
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

/// Where `panel` lists its rows inside `area`: within the border, below the
/// headings and above the footer of the panels that have them. Drawing and
/// mouse clicks both go by this rectangle.
pub fn rows_area(panel: Panel, area: Rect) -> Rect {
    let inner = area.inner(Margin::new(1, 1));
    let (above, below) = match panel {
        Panel::Graph => (1, 1),
        Panel::Explorer => (1, 0),
        Panel::Status | Panel::Branches | Panel::Versions | Panel::Files => (0, 0),
    };
    Rect {
        y: inner.y + above.min(inner.height),
        height: inner.height.saturating_sub(above + below),
        ..inner
    }
}

/// Draws the rows of a list of `len` rows that fit in `area`, starting at
/// `scroll`. `line` builds one row; `highlighted` is drawn across the panel.
pub fn draw_rows<'a>(
    frame: &mut Frame,
    area: Rect,
    (len, scroll): (usize, usize),
    highlighted: Option<usize>,
    theme: &Theme,
    line: impl Fn(usize) -> Line<'a>,
) {
    let end = (scroll + usize::from(area.height)).min(len);
    for (offset, row) in (scroll..end).enumerate() {
        let rect = Rect::new(area.x, area.y + offset as u16, area.width, 1);
        if highlighted == Some(row) {
            frame.render_widget(Block::new().style(Style::new().bg(theme.selection)), rect);
        }
        frame.render_widget(line(row), rect);
    }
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
    fn change_counts_name_each_kind_that_has_files() {
        let change = |kind| FileChange {
            path: "file".into(),
            kind,
            added_lines: 0,
            deleted_lines: 0,
        };
        let modified = [ChangeKind::Modified; 3].map(change);
        let every_kind = [
            ChangeKind::Untracked,
            ChangeKind::Deleted,
            ChangeKind::Modified,
            ChangeKind::Untracked,
            ChangeKind::Added,
        ]
        .map(change);

        assert_eq!(change_counts(&modified), "3 modified");
        assert_eq!(
            change_counts(&every_kind),
            "1 added · 1 modified · 1 deleted · 2 untracked"
        );
        assert_eq!(change_counts(&[]), "");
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
    fn rows_area_leaves_out_the_border_the_headings_and_the_footer() {
        let area = Rect::new(10, 5, 40, 12);

        assert_eq!(rows_area(Panel::Branches, area), Rect::new(11, 6, 38, 10));
        assert_eq!(rows_area(Panel::Explorer, area), Rect::new(11, 7, 38, 9));
        assert_eq!(rows_area(Panel::Graph, area), Rect::new(11, 7, 38, 8));
        // Too small for anything but the border.
        assert_eq!(rows_area(Panel::Graph, Rect::new(0, 0, 40, 2)).height, 0);
        assert_eq!(rows_area(Panel::Explorer, Rect::new(0, 0, 40, 3)).height, 0);
    }

    #[test]
    fn position_is_added_only_to_a_list_that_does_not_fit() {
        let list = Rect::new(1, 1, 20, 4);
        let plain = Block::bordered();

        assert_eq!(with_position(plain.clone(), (0, 4), 4, list), plain);
        assert_eq!(
            with_position(plain.clone(), (2, 5), 5, list),
            plain.title_bottom(Line::from(" 3/5 ").right_aligned())
        );
    }

    #[test]
    fn next_and_previous_wrap_around() {
        assert_eq!(Panel::Explorer.next(), Panel::Graph);
        assert_eq!(Panel::Graph.previous(), Panel::Explorer);
        assert_eq!(Panel::Status.next(), Panel::Branches);
    }
}
