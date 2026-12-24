use ratatui::Frame;
use ratatui::layout::Rect;

use super::{Panel, bordered};
use crate::adapters::tui::theme::Theme;

/// Tags of the project and the unreleased work on top of the latest one.
pub fn render(frame: &mut Frame, area: Rect, focused: bool, theme: &Theme) {
    frame.render_widget(bordered(Panel::Versions.title(), focused, theme), area);
}
