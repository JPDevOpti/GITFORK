use std::path::Path;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use crate::adapters::tui::theme::Theme;

/// App badge followed by the repository path.
pub fn render(frame: &mut Frame, area: Rect, repo_root: &Path, theme: &Theme) {
    let badge = Style::new()
        .fg(theme.background)
        .bg(theme.accent)
        .add_modifier(Modifier::BOLD);

    let line = Line::from(vec![
        Span::styled(" gitfork ", badge),
        Span::raw("  "),
        Span::styled(repo_root.display().to_string(), Style::new().fg(theme.dim)),
    ]);

    frame.render_widget(line, area);
}
