use ratatui::Frame;
use ratatui::layout::Rect;

use super::bordered;
use crate::adapters::tui::theme::Theme;

/// Menu of git actions that run on the selected commit without typing them.
pub fn render(frame: &mut Frame, area: Rect, theme: &Theme) {
    frame.render_widget(bordered("Commands".to_owned(), false, theme), area);
}
