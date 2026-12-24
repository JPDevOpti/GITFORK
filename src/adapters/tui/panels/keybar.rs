use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};

use crate::adapters::tui::theme::Theme;

/// Keys that work today, paired with what they do. Keep in sync with `keymap`.
const HINTS: [(&str, &str); 9] = [
    ("j/k", "move"),
    ("g/G", "first/last"),
    ("ctrl+d/u", "page"),
    ("0-5", "panels"),
    ("tab", "next panel"),
    ("</>", "width"),
    ("+/-", "height"),
    ("o", "open project"),
    ("q", "quit"),
];

pub fn render(frame: &mut Frame, area: Rect, theme: &Theme) {
    let mut spans = Vec::with_capacity(HINTS.len() * 2);
    for (key, label) in HINTS {
        spans.push(Span::styled(
            format!(" {key}"),
            Style::new().fg(theme.accent),
        ));
        spans.push(Span::styled(
            format!(" {label}  "),
            Style::new().fg(theme.dim),
        ));
    }

    frame.render_widget(Line::from(spans), area);
}
