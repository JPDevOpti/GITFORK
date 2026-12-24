use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use super::{Panel, bordered, draw_rows, rows_area, short, spread, with_position};
use crate::adapters::tui::cursor::Cursor;
use crate::adapters::tui::theme::Theme;
use crate::app::{Current, Version, Versions, age};

/// Rows the panel lists: where the checked-out commit stands, then one row
/// per tag.
pub fn row_count(versions: &Versions) -> usize {
    1 + versions.tags.len()
}

/// Tags of the project and where the checked-out commit stands among them.
/// The band across the panel is the cursor while the panel is focused, and
/// the first row otherwise.
pub fn render(
    frame: &mut Frame,
    area: Rect,
    focused: bool,
    versions: &Versions,
    cursor: Cursor,
    now: i64,
    theme: &Theme,
) {
    let list = rows_area(Panel::Versions, area);
    let rows = row_count(versions);
    let block = bordered(Panel::Versions.title(), focused, theme);
    frame.render_widget(with_position(block, (cursor.row, rows), rows, list), area);
    let width = usize::from(list.width);

    let highlighted = if focused { cursor.row } else { 0 };
    draw_rows(
        frame,
        list,
        (rows, cursor.scroll),
        Some(highlighted),
        theme,
        |row| match row.checked_sub(1) {
            None => current_line(&versions.current, width, theme),
            Some(tag) => tag_line(&versions.tags[tag], width, now, theme),
        },
    );
}

fn current_line<'a>(current: &Current, width: usize, theme: &Theme) -> Line<'a> {
    let dim = Style::new().fg(theme.dim);
    let bold = Style::new().add_modifier(Modifier::BOLD);
    match current {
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
                vec![Span::styled(note, Style::new().fg(theme.highlight))],
                width,
            )
        }
    }
}

fn tag_line<'a>(listed: &Version, width: usize, now: i64, theme: &Theme) -> Line<'a> {
    let when = match listed.timestamp {
        Some(timestamp) => format!("{} · {}", short(&listed.tag.target), age(now, timestamp)),
        None => short(&listed.tag.target).to_owned(),
    };
    spread(
        vec![Span::styled(
            listed.tag.name.clone(),
            Style::new().fg(theme.highlight),
        )],
        vec![Span::styled(when, Style::new().fg(theme.dim))],
        width,
    )
}
