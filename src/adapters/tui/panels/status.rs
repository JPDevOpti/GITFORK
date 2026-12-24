use ratatui::Frame;
use ratatui::layout::Rect;

use super::{Panel, bordered};
use crate::adapters::tui::theme::Theme;

/// Current branch and its last commit.
pub fn render(frame: &mut Frame, area: Rect, focused: bool, theme: &Theme) {
    frame.render_widget(bordered(Panel::Status.title(), focused, theme), area);
}
