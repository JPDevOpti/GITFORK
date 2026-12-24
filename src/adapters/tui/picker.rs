//! The modal that lists the git projects of this machine.

use std::path::{Path, PathBuf};

use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear};

use super::panels::spread;
use super::theme::Theme;

const MAX_WIDTH: u16 = 76;
/// Columns and rows kept free around the modal.
const MARGIN: u16 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picker {
    projects: Vec<PathBuf>,
    selected: usize,
    scroll: usize,
    /// Why the project last chosen could not be opened.
    pub error: Option<String>,
    /// Where the modal and its list were drawn last, to read mouse clicks.
    area: Rect,
    list: Rect,
}

impl Picker {
    /// Starts on `current`, the project that is open, when it is listed.
    pub fn new(projects: Vec<PathBuf>, current: &Path) -> Self {
        let selected = projects
            .iter()
            .position(|project| project == current)
            .unwrap_or(0);
        Self {
            projects,
            selected,
            scroll: 0,
            error: None,
            area: Rect::default(),
            list: Rect::default(),
        }
    }

    pub fn selected(&self) -> Option<&Path> {
        self.projects.get(self.selected).map(PathBuf::as_path)
    }

    /// Moves the selection `rows` down, or up when negative, stopping at the
    /// ends of the list.
    pub fn move_by(&mut self, rows: isize) {
        let last = self.projects.len().saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(rows).min(last);
    }

    pub fn select_first(&mut self) {
        self.selected = 0;
    }

    pub fn select_last(&mut self) {
        self.selected = self.projects.len().saturating_sub(1);
    }

    /// Selects the project drawn at `at` and says whether there was one.
    pub fn select_at(&mut self, at: Position) -> bool {
        if !self.list.contains(at) {
            return false;
        }
        let index = self.scroll + usize::from(at.y - self.list.y);
        if index >= self.projects.len() {
            return false;
        }
        self.selected = index;
        true
    }

    /// True when `at` is on the modal, border included.
    pub fn contains(&self, at: Position) -> bool {
        self.area.contains(at)
    }

    /// Draws the modal centered on `screen`. `current` is the open project.
    pub fn render(&mut self, frame: &mut Frame, screen: Rect, current: &Path, theme: &Theme) {
        let dim = Style::new().fg(theme.dim);
        let message_rows = u16::from(self.error.is_some() || self.projects.is_empty());
        let wanted = self.projects.len() as u16 + message_rows + 2;

        let width = screen.width.saturating_sub(MARGIN * 2).min(MAX_WIDTH);
        let height = wanted.min(screen.height.saturating_sub(MARGIN * 2));
        self.area = Rect::new(
            screen.x + (screen.width - width) / 2,
            screen.y + (screen.height - height) / 2,
            width,
            height,
        );

        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(theme.accent))
            .title(" Open project ")
            .title_style(Style::new().fg(theme.accent).add_modifier(Modifier::BOLD))
            .title_bottom(Line::styled(" enter open · esc close ", dim))
            .style(Style::new().bg(theme.background).fg(theme.text));
        let inner = block.inner(self.area);
        frame.render_widget(Clear, self.area);
        frame.render_widget(block, self.area);

        let list_height = inner.height.saturating_sub(message_rows);
        self.list = Rect::new(inner.x, inner.y, inner.width, list_height);
        let line_at = |row: u16| Rect::new(inner.x, inner.y + row, inner.width, 1);

        // Keep the selected project inside the rows that fit.
        let rows = usize::from(list_height);
        if self.selected < self.scroll {
            self.scroll = self.selected;
        } else if rows > 0 && self.selected >= self.scroll + rows {
            self.scroll = self.selected + 1 - rows;
        }

        let visible = self
            .projects
            .iter()
            .enumerate()
            .skip(self.scroll)
            .take(rows);
        for (row, (index, project)) in visible.enumerate() {
            let rect = line_at(row as u16);
            if index == self.selected {
                frame.render_widget(Block::new().style(Style::new().bg(theme.selection)), rect);
            }
            frame.render_widget(
                project_line(project, project == current, inner.width, theme),
                rect,
            );
        }

        if inner.height > 0 {
            let message = match &self.error {
                Some(error) => Some(Line::styled(
                    format!(" {error}"),
                    Style::new().fg(theme.deleted),
                )),
                None if self.projects.is_empty() => {
                    Some(Line::styled(" no git projects found", dim))
                }
                None => None,
            };
            if let Some(message) = message {
                frame.render_widget(message, line_at(inner.height - 1));
            }
        }
    }
}

/// `● name   /where/it/lives`, with the dot only on the open project.
fn project_line<'a>(project: &Path, is_current: bool, width: u16, theme: &Theme) -> Line<'a> {
    let name = project.file_name().map_or_else(
        || project.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    let location = project
        .parent()
        .map_or_else(String::new, |parent| parent.display().to_string());
    let marker = if is_current { " ● " } else { "   " };

    spread(
        vec![
            Span::styled(marker, Style::new().fg(theme.accent)),
            Span::styled(name, Style::new().add_modifier(Modifier::BOLD)),
        ],
        vec![Span::styled(
            format!("{location} "),
            Style::new().fg(theme.dim),
        )],
        usize::from(width),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picker(current: &str) -> Picker {
        let projects = ["/work/alpha", "/work/beta", "/work/gamma"].map(PathBuf::from);
        Picker::new(projects.to_vec(), Path::new(current))
    }

    #[test]
    fn starts_on_the_open_project_or_on_the_first_one() {
        assert_eq!(
            picker("/work/beta").selected(),
            Some(Path::new("/work/beta"))
        );
        assert_eq!(
            picker("/elsewhere").selected(),
            Some(Path::new("/work/alpha"))
        );
    }

    #[test]
    fn selection_moves_and_stops_at_both_ends() {
        let mut picker = picker("/work/alpha");

        picker.move_by(-1);
        assert_eq!(picker.selected(), Some(Path::new("/work/alpha")));
        picker.move_by(1);
        assert_eq!(picker.selected(), Some(Path::new("/work/beta")));
        picker.move_by(10);
        assert_eq!(picker.selected(), Some(Path::new("/work/gamma")));
        picker.select_first();
        assert_eq!(picker.selected(), Some(Path::new("/work/alpha")));
        picker.select_last();
        assert_eq!(picker.selected(), Some(Path::new("/work/gamma")));
    }

    #[test]
    fn empty_list_has_nothing_selected() {
        let mut picker = Picker::new(Vec::new(), Path::new("/work/alpha"));

        picker.move_by(1);
        picker.select_last();

        assert_eq!(picker.selected(), None);
    }
}
