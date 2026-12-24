use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::{Panel, bordered, clamp, fit};
use crate::adapters::tui::theme::Theme;
use crate::app::Snapshot;
use crate::domain::{Branch, BranchKind};

/// Local and remote branches, with the checked-out one marked.
pub fn render(frame: &mut Frame, area: Rect, focused: bool, snapshot: &Snapshot, theme: &Theme) {
    let block = bordered(Panel::Branches.title(), focused, theme);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let width = usize::from(inner.width);
    let heading = |text: &'static str| Line::styled(text, Style::new().fg(theme.dim));
    let of_kind = |kind: BranchKind| snapshot.branches.iter().filter(move |b| b.kind == kind);

    let mut lines = Vec::new();
    if of_kind(BranchKind::Local).next().is_some() {
        lines.push(heading("LOCAL"));
        lines.extend(of_kind(BranchKind::Local).map(|b| row(b, snapshot, width, theme)));
    }
    if of_kind(BranchKind::Remote).next().is_some() {
        lines.push(heading("REMOTE"));
        lines.extend(of_kind(BranchKind::Remote).map(|b| row(b, snapshot, width, theme)));
    }
    if lines.is_empty() {
        lines.push(heading("no branches yet"));
    }

    let lines = clamp(lines, usize::from(inner.height), theme);
    frame.render_widget(Paragraph::new(lines), inner);
}

/// A dot in the color of the branch's lane, then its name. The current
/// branch is starred, bold and highlighted across the panel.
fn row<'a>(branch: &Branch, snapshot: &Snapshot, width: usize, theme: &Theme) -> Line<'a> {
    let dot_color = snapshot
        .index_of(&branch.target)
        .map_or(theme.dim, |position| {
            theme.lane(snapshot.rows[position].lane)
        });
    let dot = Span::styled("● ", Style::new().fg(dot_color));

    if branch.is_head {
        let name = fit(&format!("* {}", branch.name), width.saturating_sub(2));
        let padding = " ".repeat(width.saturating_sub(2 + name.chars().count()));
        let current = Style::new().add_modifier(Modifier::BOLD);
        Line::from(vec![dot, Span::styled(name, current), Span::raw(padding)])
            .style(Style::new().bg(theme.selection))
    } else {
        Line::from(vec![
            dot,
            Span::raw(fit(&branch.name, width.saturating_sub(2))),
        ])
    }
}
