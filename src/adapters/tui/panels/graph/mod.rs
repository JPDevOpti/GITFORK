mod cells;
mod chips;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use super::{Panel, bordered_after, change_counts, draw_rows, fit, rows_area, short, spread};
use crate::adapters::tui::layout::Side;
use crate::adapters::tui::theme::Theme;
use crate::app::{LabelKind, Snapshot, age};
use crate::graph::{Lane, Row};

pub use cells::Nodes;

/// The label column takes a quarter of the panel, within these bounds.
const MIN_LABELS_WIDTH: usize = 12;
const MAX_LABELS_WIDTH: usize = 30;
const MAX_GRAPH_WIDTH: usize = 24;
const AUTHOR_WIDTH: usize = 8;
const AGE_WIDTH: usize = 4;
const HASH_WIDTH: usize = 7;

/// What the graph needs to know besides the repository itself.
#[derive(Debug, Clone, Copy)]
pub struct View<'a> {
    /// Row that is selected: a commit, or the working tree.
    pub selected: usize,
    /// First row drawn.
    pub scroll: usize,
    pub now: i64,
    /// True when the repository has more commits than were loaded.
    pub truncated: bool,
    /// Why the repository could not be read again, shown on the bottom line.
    pub notice: Option<&'a str>,
    /// The buttons on the top border that hide or show the side columns.
    pub buttons: [Button; 2],
    /// The search, which takes the bottom line while there is one.
    pub search: Option<SearchLine<'a>>,
    pub nodes: Nodes,
}

/// A button on the top border of the graph, at the end next to the column
/// it hides or shows.
#[derive(Debug, Clone, Copy)]
pub struct Button {
    /// Where it is drawn, which is also where a click reaches it. Empty
    /// when the border has no room for it.
    pub area: Rect,
    pub side: Side,
    /// True while its column is hidden: the arrow then points back in.
    pub hidden: bool,
}

impl Button {
    /// An arrow pointing the way the border of the column would move.
    fn arrow(self) -> &'static str {
        match (self.side, self.hidden) {
            (Side::Left, false) | (Side::Right, true) => "«",
            (Side::Left, true) | (Side::Right, false) => "»",
        }
    }
}

/// A search as the bottom line shows it.
#[derive(Debug, Clone, Copy)]
pub struct SearchLine<'a> {
    pub query: &'a str,
    /// True while the query is being typed: it then ends in a cursor.
    pub typing: bool,
    /// How many commits match and which of them is selected.
    pub status: &'a str,
}

/// How many rows fit in a graph panel of this size.
pub fn visible_rows(area: Rect) -> usize {
    usize::from(rows_area(Panel::Graph, area).height)
}

/// Commit graph of every branch: lanes, branch and tag labels, message,
/// author, age and hash. While the working tree has uncommitted changes, a
/// row for them comes first.
pub fn render(
    frame: &mut Frame,
    area: Rect,
    focused: bool,
    snapshot: &Snapshot,
    view: View<'_>,
    theme: &Theme,
) {
    // The title starts after the button at the left end of the border.
    let [left, right] = view.buttons;
    let block = bordered_after(left.area.width, Panel::Graph.title(), focused, theme);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    for button in [left, right] {
        let arrow = Line::styled(
            format!(" {} ", button.arrow()),
            Style::new().fg(theme.accent).add_modifier(Modifier::BOLD),
        );
        frame.render_widget(arrow, button.area);
    }
    if inner.height == 0 {
        return;
    }

    let dim = Style::new().fg(theme.dim);
    let width = usize::from(inner.width);
    // Never narrower than its heading, which would be cut short otherwise.
    let graph_width = (snapshot.lane_count() * 2).clamp("GRAPH".len(), MAX_GRAPH_WIDTH);
    let labels_width = (width / 4).clamp(MIN_LABELS_WIDTH, MAX_LABELS_WIDTH);
    let fixed = labels_width + graph_width + AUTHOR_WIDTH + AGE_WIDTH + HASH_WIDTH + 6;
    let summary_width = width.saturating_sub(fixed);
    let line_at = |offset: u16| Rect::new(inner.x, inner.y + offset, inner.width, 1);

    if snapshot.row_count() == 0 {
        frame.render_widget(Line::styled("no commits yet", dim), line_at(0));
        return;
    }

    let headings = format!(
        "{:>labels_width$} {:<graph_width$}  {:<summary_width$} {:<AUTHOR_WIDTH$} {:>AGE_WIDTH$} {}",
        "BRANCH / TAG",
        fit("GRAPH", graph_width),
        "MESSAGE",
        "AUTHOR",
        "AGE",
        "HASH"
    );
    frame.render_widget(Line::styled(headings, dim), line_at(0));

    draw_rows(
        frame,
        rows_area(Panel::Graph, area),
        (snapshot.row_count(), view.scroll),
        Some(view.selected),
        theme,
        |row| {
            let selected = row == view.selected;
            let widths = (labels_width, graph_width, summary_width);
            match snapshot.commit_at(row) {
                Some(position) => commit_line(snapshot, position, selected, view, widths, theme),
                None => working_line(snapshot, selected, view.nodes, widths, theme),
            }
        },
    );

    let left = match view.search {
        Some(search) => vec![
            Span::styled(" /", Style::new().fg(theme.accent)),
            Span::raw(search.query.to_owned()),
            Span::styled(
                if search.typing { "▏" } else { "" },
                Style::new().fg(theme.accent),
            ),
        ],
        None => {
            let position = match snapshot.commit_at(view.selected) {
                Some(commit) => format!(" {} of {}", commit + 1, snapshot.commits.len()),
                None => " working tree".to_owned(),
            };
            vec![Span::styled(position, dim)]
        }
    };
    let right = match (view.notice, view.search) {
        (Some(notice), _) => Span::styled(format!("{notice} "), Style::new().fg(theme.deleted)),
        (None, Some(search)) => Span::styled(format!("{} ", search.status), dim),
        (None, None) if view.truncated => Span::styled(
            format!("newest {} commits loaded ", snapshot.commits.len()),
            dim,
        ),
        (None, None) => Span::raw(""),
    };
    let footer = spread(left, vec![right], width);
    frame.render_widget(footer, line_at(inner.height - 1));
}

/// The row of the working tree: `// WIP` and how many files of each kind
/// are uncommitted, behind a hollow node on the lane of the checked-out
/// commit, which is the one those changes would be committed on.
fn working_line<'a>(
    snapshot: &Snapshot,
    selected: bool,
    nodes: Nodes,
    (labels_width, graph_width, summary_width): (usize, usize, usize),
    theme: &Theme,
) -> Line<'a> {
    let head = snapshot.head.as_ref().and_then(|h| snapshot.index_of(h));
    let lane = head.map_or(Lane(0), |position| snapshot.rows[position].lane);
    let band = if selected {
        theme.selection
    } else {
        theme.tint(lane)
    };
    // No author, age or hash: the text takes their columns too.
    let text_width = summary_width + AUTHOR_WIDTH + AGE_WIDTH + HASH_WIDTH + 3;
    let text = format!("// WIP · {}", change_counts(&snapshot.working));

    let ring = cells::cells(
        &Row {
            lane,
            ..Row::default()
        },
        cells::Node {
            hollow: true,
            above: false,
            below: working_tree_is_linked(snapshot),
            nodes,
        },
    );
    let node: String = ring.iter().map(|cell| cell.symbol).collect();
    Line::from(vec![
        Span::raw(" ".repeat(labels_width + 1)),
        Span::styled(
            format!("{:<graph_width$} ", fit(&node, graph_width)),
            Style::new().fg(theme.lane(lane)),
        ),
        Span::styled(
            format!(" {:<text_width$}", fit(&text, text_width)),
            Style::new().fg(theme.highlight).bg(band),
        ),
    ])
}

/// True when the working tree row sits right above the checked-out commit,
/// the only case where a line between the two crosses nothing else.
fn working_tree_is_linked(snapshot: &Snapshot) -> bool {
    snapshot.working_row().is_some()
        && snapshot.head.as_ref().and_then(|h| snapshot.index_of(h)) == Some(0)
}

/// True when the lane of the commit at `position` is open on the row above
/// it, so its node continues a line instead of starting one.
fn lane_comes_from_above(snapshot: &Snapshot, position: usize) -> bool {
    let lane = snapshot.rows[position].lane;
    let Some(previous) = position.checked_sub(1) else {
        return working_tree_is_linked(snapshot);
    };
    let above = &snapshot.rows[previous];
    (above.lane == lane && !snapshot.commits[previous].parents.is_empty())
        || above.passing.contains(&lane)
        || above.forking.contains(&lane)
}

fn commit_line<'a>(
    snapshot: &Snapshot,
    position: usize,
    selected: bool,
    view: View,
    (labels_width, graph_width, summary_width): (usize, usize, usize),
    theme: &Theme,
) -> Line<'a> {
    let now = view.now;
    let commit = &snapshot.commits[position];
    let row = &snapshot.rows[position];
    let lane_color = theme.lane(row.lane);
    let dim = Style::new().fg(theme.dim);
    // The selection replaces the lane tint, so the row reads as one band.
    let band = if selected {
        theme.selection
    } else {
        theme.tint(row.lane)
    };

    let chips = chips::chips(snapshot.labels(&commit.hash), labels_width);
    let mut spans = vec![Span::raw(
        " ".repeat(labels_width.saturating_sub(chips::total_width(&chips))),
    )];
    for (index, chip) in chips.into_iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw(" "));
        }
        let filled = |background| {
            Style::new()
                .fg(theme.on_color)
                .bg(background)
                .add_modifier(Modifier::BOLD)
        };
        let style = match chip.kind {
            Some(LabelKind::LocalBranch) => filled(lane_color),
            Some(LabelKind::Tag) => filled(theme.highlight),
            Some(LabelKind::RemoteBranch) => Style::new().fg(lane_color),
            None => dim,
        };
        spans.push(Span::styled(chip.text, style));
    }
    spans.push(Span::raw(" "));

    let node = cells::Node {
        hollow: commit.is_merge(),
        above: lane_comes_from_above(snapshot, position),
        below: !commit.parents.is_empty(),
        nodes: view.nodes,
    };
    let mut drawn = cells::cells(row, node);
    drawn.truncate(graph_width);
    let blank = graph_width - drawn.len();
    spans.extend(drawn.into_iter().map(|cell| {
        let color = cell.lane.map_or(theme.dim, |lane| theme.lane(lane));
        Span::styled(cell.symbol.to_string(), Style::new().fg(color))
    }));
    spans.push(Span::raw(" ".repeat(blank + 1)));

    spans.push(Span::styled(
        format!(" {:<summary_width$}", fit(&commit.summary, summary_width)),
        Style::new().bg(band),
    ));
    spans.push(Span::styled(
        format!(" {:<AUTHOR_WIDTH$}", fit(&commit.author.name, AUTHOR_WIDTH)),
        Style::new().fg(lane_color).bg(band),
    ));
    spans.push(Span::styled(
        format!(" {:>AGE_WIDTH$}", age(now, commit.timestamp)),
        dim,
    ));
    spans.push(Span::styled(format!(" {}", short(&commit.hash)), dim));
    Line::from(spans)
}
