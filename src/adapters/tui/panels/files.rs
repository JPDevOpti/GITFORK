use ratatui::Frame;
use ratatui::layout::Rect;

use super::{Panel, bordered};
use crate::adapters::tui::theme::Theme;

/// Files changed by the commit selected in the graph.
pub fn render(frame: &mut Frame, area: Rect, focused: bool, theme: &Theme) {
    frame.render_widget(bordered(Panel::Files.title(), focused, theme), area);
}
