use ratatui::Frame;
use ratatui::layout::Rect;

use super::{Panel, bordered};
use crate::adapters::tui::theme::Theme;

/// Commit graph of every branch: lanes, branch and tag labels, message, author.
pub fn render(frame: &mut Frame, area: Rect, focused: bool, theme: &Theme) {
    frame.render_widget(bordered(Panel::Graph.title(), focused, theme), area);
}
