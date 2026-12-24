use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::{bordered, fit};
use crate::adapters::tui::theme::Theme;

/// The git actions the menu will offer, with the key planned for each.
const ACTIONS: [(&str, &str); 12] = [
    ("c", "commit"),
    ("b", "new branch"),
    ("enter", "checkout"),
    ("m", "merge"),
    ("r", "rebase"),
    ("C", "cherry-pick"),
    ("v", "revert"),
    ("t", "tag"),
    ("f", "fetch"),
    ("p", "pull"),
    ("P", "push"),
    ("s", "stash"),
];
const COLUMNS: usize = 4;
const KEY_WIDTH: usize = 6;

/// Menu of git actions to run on the selected commit without typing them.
/// This version only shows it: nothing here changes the repository yet.
pub fn render(frame: &mut Frame, area: Rect, theme: &Theme) {
    let block = bordered("Commands · coming next".to_owned(), false, theme);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let dim = Style::new().fg(theme.dim);
    let key = Style::new().fg(theme.accent).add_modifier(Modifier::DIM);
    let column = (usize::from(inner.width) / COLUMNS).max(KEY_WIDTH + 1);

    let mut lines: Vec<Line> = ACTIONS
        .chunks(COLUMNS)
        .map(|actions| {
            let mut spans = Vec::with_capacity(actions.len() * 2);
            for (shortcut, label) in actions {
                spans.push(Span::styled(format!(" {shortcut:<KEY_WIDTH$}"), key));
                let room = column - KEY_WIDTH - 1;
                spans.push(Span::styled(format!("{:<room$}", fit(label, room)), dim));
            }
            Line::from(spans)
        })
        .collect();
    lines.push(Line::raw(""));
    lines.push(Line::styled(
        " This version only reads the repository; these actions are not connected yet.",
        dim,
    ));

    frame.render_widget(Paragraph::new(lines), inner);
}
