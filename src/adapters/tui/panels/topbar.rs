use std::path::Path;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;

use super::{short, spread};
use crate::adapters::tui::theme::Theme;
use crate::app::LastPush;

const BADGE: &str = " gitfork ";
const GAP: &str = "  ";
const MENU_HINT: &str = " ▾";

/// Columns the badge and the project path take from the left edge. A click
/// on them opens the list of projects.
pub fn project_width(repo_root: &Path) -> u16 {
    let path = repo_root.display().to_string().chars().count();
    (BADGE.len() + GAP.len() + path + MENU_HINT.chars().count()) as u16
}

/// App badge and repository path on the left; on the right the newest
/// commit that reached a remote, who made it and on which branch.
pub fn render(
    frame: &mut Frame,
    area: Rect,
    repo_root: &Path,
    last_push: Option<LastPush<'_>>,
    theme: &Theme,
) {
    let dim = Style::new().fg(theme.dim);
    let badge = Style::new()
        .fg(theme.background)
        .bg(theme.accent)
        .add_modifier(Modifier::BOLD);

    let left = vec![
        Span::styled(BADGE, badge),
        Span::raw(GAP),
        Span::styled(repo_root.display().to_string(), dim),
        // Hints that the project name opens the list of projects.
        Span::styled(MENU_HINT, Style::new().fg(theme.accent)),
    ];
    let right = match last_push {
        Some(push) => vec![
            Span::styled("last push ", dim),
            Span::styled(
                short(&push.commit.hash).to_owned(),
                Style::new()
                    .fg(theme.highlight)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" by ", dim),
            Span::raw(push.commit.author.name.clone()),
            Span::styled(" on ", dim),
            Span::styled(
                push.branch.to_owned(),
                Style::new().fg(theme.accent).add_modifier(Modifier::BOLD),
            ),
            Span::raw(" "),
        ],
        None => vec![Span::styled("nothing pushed yet ", dim)],
    };

    frame.render_widget(spread(left, right, usize::from(area.width)), area);
}
