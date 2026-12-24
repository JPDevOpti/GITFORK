use ratatui::Frame;
use ratatui::layout::Rect;

use super::{Panel, bordered};
use crate::adapters::tui::theme::Theme;

/// Local and remote branches, with the checked-out one marked.
pub fn render(frame: &mut Frame, area: Rect, focused: bool, theme: &Theme) {
    frame.render_widget(bordered(Panel::Branches.title(), focused, theme), area);
}
