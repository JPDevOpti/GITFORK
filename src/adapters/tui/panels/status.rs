use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::{Panel, bordered, change_counts, fit, short};
use crate::adapters::tui::theme::Theme;
use crate::app::{Snapshot, age};

/// Current branch, whether the working tree has uncommitted changes, and the
/// last commit of the branch.
pub fn render(
    frame: &mut Frame,
    area: Rect,
    focused: bool,
    snapshot: &Snapshot,
    now: i64,
    theme: &Theme,
) {
    let block = bordered(Panel::Status.title(), focused, theme);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let dim = Style::new().fg(theme.dim);
    let width = usize::from(inner.width);
    let indent = "commit  ".len();
    let changes = if snapshot.working.is_empty() {
        Span::styled("clean", dim)
    } else {
        Span::styled(
            fit(
                &change_counts(&snapshot.working),
                width.saturating_sub(indent),
            ),
            Style::new().fg(theme.highlight),
        )
    };
    let changes = Line::from(vec![Span::styled("changes ", dim), changes]);

    let head = snapshot
        .head
        .as_ref()
        .and_then(|hash| snapshot.commit(hash));
    let Some(commit) = head else {
        let lines = vec![Line::styled("no commits yet", dim), changes];
        frame.render_widget(Paragraph::new(lines), inner);
        return;
    };

    let branch = match snapshot.head_branch() {
        Some(branch) => Span::styled(
            fit(&branch.name, width.saturating_sub(indent)),
            Style::new().fg(theme.accent).add_modifier(Modifier::BOLD),
        ),
        None => Span::styled("detached", Style::new().fg(theme.highlight)),
    };
    let hash = short(&commit.hash);
    let by = format!(" · {} · {}", age(now, commit.timestamp), commit.author.name);
    // The changes come before the commit: a panel too short for four lines
    // loses the summary, which the graph also shows.
    let lines = vec![
        Line::from(vec![Span::styled("branch  ", dim), branch]),
        changes,
        Line::from(vec![
            Span::styled("commit  ", dim),
            Span::styled(hash.to_owned(), Style::new().fg(theme.highlight)),
            Span::styled(fit(&by, width.saturating_sub(indent + hash.len())), dim),
        ]),
        Line::raw(format!(
            "{}{}",
            " ".repeat(indent),
            fit(&commit.summary, width.saturating_sub(indent))
        )),
    ];
    frame.render_widget(Paragraph::new(lines), inner);
}
