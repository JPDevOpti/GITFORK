use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use super::{Panel, bordered, draw_rows, rows_area, spread, with_position};
use crate::adapters::tui::cursor::Cursor;
use crate::adapters::tui::details::Details;
use crate::adapters::tui::theme::Theme;
use crate::domain::{ChangeKind, FileChange};

/// Files changed by the commit selected in the graph. `commit` is its
/// abbreviated hash, shown in the title. The cursor row is drawn across the
/// panel while the panel is focused.
pub fn render(
    frame: &mut Frame,
    area: Rect,
    focused: bool,
    details: Option<&Details>,
    commit: &str,
    cursor: Cursor,
    theme: &Theme,
) {
    let title = format!("{} · {commit}", Panel::Files.title());
    let list = rows_area(Panel::Files, area);
    let files = details.map_or(0, |details| details.changes.len());
    let block = bordered(title, focused, theme);
    frame.render_widget(with_position(block, (cursor.row, files), files, list), area);

    let dim = Style::new().fg(theme.dim);
    let width = usize::from(list.width);
    let message = match details {
        None => Line::styled("loading…", dim),
        Some(Details {
            error: Some(error), ..
        }) => Line::styled(error.clone(), Style::new().fg(theme.deleted)),
        Some(details) if details.changes.is_empty() => Line::styled("no file changes", dim),
        Some(details) => {
            draw_rows(
                frame,
                list,
                (details.changes.len(), cursor.scroll),
                focused.then_some(cursor.row),
                theme,
                |row| change_line(&details.changes[row], width, theme),
            );
            return;
        }
    };
    frame.render_widget(message, list);
}

/// `M file.rs dir/      +12 -3`: the file name comes first so long paths
/// stay recognizable when the directory is cut.
fn change_line<'a>(change: &FileChange, width: usize, theme: &Theme) -> Line<'a> {
    let name = change
        .path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let directory = change
        .path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map_or_else(String::new, |parent| format!(" {}/", parent.display()));

    let left = vec![
        Span::styled(
            format!("{} ", letter(change.kind)),
            Style::new()
                .fg(theme.change(change.kind))
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(name),
        Span::styled(directory, Style::new().fg(theme.dim)),
    ];
    let right = vec![
        Span::styled(
            format!("+{}", change.added_lines),
            Style::new().fg(theme.added),
        ),
        Span::styled(
            format!(" -{}", change.deleted_lines),
            Style::new().fg(theme.deleted),
        ),
    ];
    spread(left, right, width)
}

pub fn letter(kind: ChangeKind) -> char {
    match kind {
        ChangeKind::Added => 'A',
        ChangeKind::Modified => 'M',
        ChangeKind::Deleted => 'D',
        ChangeKind::Untracked => '?',
    }
}
