use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::{Panel, bordered, clamp, short, spread};
use crate::adapters::tui::theme::Theme;
use crate::app::{Current, Snapshot, age};

/// Tags of the project and where the checked-out commit stands among them.
pub fn render(
    frame: &mut Frame,
    area: Rect,
    focused: bool,
    snapshot: &Snapshot,
    now: i64,
    theme: &Theme,
) {
    let block = bordered(Panel::Versions.title(), focused, theme);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let width = usize::from(inner.width);
    let dim = Style::new().fg(theme.dim);
    let version = Style::new().fg(theme.highlight);
    let bold = Style::new().add_modifier(Modifier::BOLD);
    let versions = snapshot.versions();

    let current = match &versions.current {
        Current::Unknown => Line::styled("no commits yet", dim),
        Current::Released(name) => spread(
            vec![Span::styled(format!("* {name}"), bold)],
            vec![Span::styled("released", dim)],
            width,
        ),
        Current::Unreleased { ahead, since } => {
            let note = match since {
                Some(name) => format!("+{ahead} since {name}"),
                None => format!("+{ahead} commits"),
            };
            spread(
                vec![Span::styled("* unreleased", bold)],
                vec![Span::styled(note, version)],
                width,
            )
        }
    }
    .style(Style::new().bg(theme.selection));

    let mut lines = vec![current];
    lines.extend(versions.tags.iter().map(|listed| {
        let when = match listed.timestamp {
            Some(timestamp) => format!("{} · {}", short(&listed.tag.target), age(now, timestamp)),
            None => short(&listed.tag.target).to_owned(),
        };
        spread(
            vec![Span::styled(listed.tag.name.clone(), version)],
            vec![Span::styled(when, dim)],
            width,
        )
    }));

    let lines = clamp(lines, usize::from(inner.height), theme);
    frame.render_widget(Paragraph::new(lines), inner);
}
