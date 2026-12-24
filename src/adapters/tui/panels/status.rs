use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::{Panel, bordered, fit, short};
use crate::adapters::tui::theme::Theme;
use crate::app::{Snapshot, age};

/// Current branch and its last commit.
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
    let head = snapshot
        .head
        .as_ref()
        .and_then(|hash| snapshot.commit(hash));
    let Some(commit) = head else {
        frame.render_widget(Line::styled("no commits yet", dim), inner);
        return;
    };

    let branch = match snapshot.head_branch() {
        Some(branch) => Span::styled(
            fit(
                &branch.name,
                usize::from(inner.width).saturating_sub("branch  ".len()),
            ),
            Style::new().fg(theme.accent).add_modifier(Modifier::BOLD),
        ),
        None => Span::styled("detached", Style::new().fg(theme.highlight)),
    };
    let indent = "commit  ".len();
    let width = usize::from(inner.width);
    let hash = short(&commit.hash);
    let by = format!(" · {} · {}", age(now, commit.timestamp), commit.author.name);
    let lines = vec![
        Line::from(vec![Span::styled("branch  ", dim), branch]),
        Line::from(vec![
            Span::styled("commit  ", dim),
            Span::styled(hash.to_owned(), Style::new().fg(theme.highlight)),
            Span::styled(fit(&by, width.saturating_sub(indent + hash.len())), dim),
        ]),
        Line::raw(format!(
            "{}{}",
            " ".repeat(indent),
            fit(
                &commit.summary,
                usize::from(inner.width).saturating_sub(indent)
            )
        )),
    ];
    frame.render_widget(Paragraph::new(lines), inner);
}
