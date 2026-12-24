use std::io;
use std::path::PathBuf;

use ratatui::crossterm::event::{self, Event, KeyEventKind};
use ratatui::layout::{Constraint, Layout};
use ratatui::style::Style;
use ratatui::widgets::Block;
use ratatui::{DefaultTerminal, Frame};

use super::keymap::{self, Action};
use super::panels::{self, Panel};
use super::theme::Theme;
use crate::app::ports::Repository;

const LEFT_COLUMN_WIDTH: u16 = 34;
const RIGHT_COLUMN_WIDTH: u16 = 38;

/// State of the interface and the only place that changes it.
#[derive(Debug)]
pub struct App {
    repo_root: PathBuf,
    focus: Panel,
    running: bool,
    theme: Theme,
}

impl App {
    pub fn new(repository: &impl Repository) -> Self {
        Self {
            repo_root: repository.root().to_path_buf(),
            focus: Panel::Graph,
            running: true,
            theme: Theme::default(),
        }
    }

    pub fn focus(&self) -> Panel {
        self.focus
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn update(&mut self, action: Action) {
        match action {
            Action::Quit => self.running = false,
            Action::Focus(panel) => self.focus = panel,
            Action::FocusNext => self.focus = self.focus.next(),
            Action::FocusPrevious => self.focus = self.focus.previous(),
        }
    }

    /// Draws and handles key presses until the user quits.
    pub fn run(&mut self, terminal: &mut DefaultTerminal) -> io::Result<()> {
        while self.running {
            terminal.draw(|frame| self.render(frame))?;

            if let Event::Key(key) = event::read()?
                && key.kind == KeyEventKind::Press
                && let Some(action) = keymap::action_for(&key)
            {
                self.update(action);
            }
        }
        Ok(())
    }

    pub fn render(&self, frame: &mut Frame) {
        let theme = &self.theme;
        let screen = frame.area();
        let base = Style::new().bg(theme.background).fg(theme.text);
        frame.render_widget(Block::new().style(base), screen);

        let [top, body, bottom] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(1),
        ])
        .areas(screen);
        let [left, center, right] = Layout::horizontal([
            Constraint::Length(LEFT_COLUMN_WIDTH),
            Constraint::Min(0),
            Constraint::Length(RIGHT_COLUMN_WIDTH),
        ])
        .areas(body);
        let [status, branches, versions, files] = Layout::vertical([
            Constraint::Length(7),
            Constraint::Length(12),
            Constraint::Length(5),
            Constraint::Min(0),
        ])
        .areas(left);
        let [graph, commands] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(7)]).areas(center);

        let focused = |panel: Panel| self.focus == panel;

        panels::topbar::render(frame, top, &self.repo_root, theme);
        panels::status::render(frame, status, focused(Panel::Status), theme);
        panels::branches::render(frame, branches, focused(Panel::Branches), theme);
        panels::versions::render(frame, versions, focused(Panel::Versions), theme);
        panels::files::render(frame, files, focused(Panel::Files), theme);
        panels::graph::render(frame, graph, focused(Panel::Graph), theme);
        panels::commands::render(frame, commands, theme);
        panels::explorer::render(frame, right, focused(Panel::Explorer), theme);
        panels::keybar::render(frame, bottom, theme);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::ports::RepositoryError;
    use crate::domain::{Branch, Commit, Tag};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::layout::Position;
    use std::path::Path;

    struct FakeRepository;

    impl Repository for FakeRepository {
        fn root(&self) -> &Path {
            Path::new("/work/gitfork")
        }

        fn commits(&self, _limit: usize) -> Result<Vec<Commit>, RepositoryError> {
            Ok(Vec::new())
        }

        fn branches(&self) -> Result<Vec<Branch>, RepositoryError> {
            Ok(Vec::new())
        }

        fn tags(&self) -> Result<Vec<Tag>, RepositoryError> {
            Ok(Vec::new())
        }
    }

    fn app() -> App {
        App::new(&FakeRepository)
    }

    fn draw(app: &App) -> Terminal<TestBackend> {
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
        terminal.draw(|frame| app.render(frame)).unwrap();
        terminal
    }

    /// The screen as text, one string per terminal row.
    fn rows(terminal: &Terminal<TestBackend>) -> Vec<String> {
        let buffer = terminal.backend().buffer();
        (0..buffer.area.height)
            .map(|y| {
                (0..buffer.area.width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect()
            })
            .collect()
    }

    /// Screen position of the first occurrence of `text`.
    fn find(terminal: &Terminal<TestBackend>, text: &str) -> Option<Position> {
        rows(terminal).iter().enumerate().find_map(|(y, row)| {
            let byte_index = row.find(text)?;
            let x = row[..byte_index].chars().count();
            Some(Position::new(x as u16, y as u16))
        })
    }

    #[test]
    fn starts_running_with_the_graph_focused() {
        let app = app();

        assert!(app.is_running());
        assert_eq!(app.focus(), Panel::Graph);
    }

    #[test]
    fn quit_stops_the_loop() {
        let mut app = app();

        app.update(Action::Quit);

        assert!(!app.is_running());
    }

    #[test]
    fn focus_actions_move_between_panels() {
        let mut app = app();

        app.update(Action::Focus(Panel::Branches));
        assert_eq!(app.focus(), Panel::Branches);

        app.update(Action::FocusNext);
        assert_eq!(app.focus(), Panel::Versions);

        app.update(Action::FocusPrevious);
        app.update(Action::FocusPrevious);
        assert_eq!(app.focus(), Panel::Status);
    }

    #[test]
    fn render_shows_every_region_of_the_layout() {
        let terminal = draw(&app());

        for panel in Panel::ALL {
            let title = panel.title();
            assert!(find(&terminal, &title).is_some(), "missing panel {title}");
        }
        assert!(find(&terminal, "Commands").is_some());
        assert!(find(&terminal, "q quit").is_some());
    }

    #[test]
    fn render_shows_the_repository_path_in_the_top_bar() {
        let terminal = draw(&app());

        let position = find(&terminal, "/work/gitfork").unwrap();

        assert_eq!(position.y, 0);
    }

    #[test]
    fn only_the_focused_panel_title_uses_the_accent_color() {
        let mut app = app();
        app.update(Action::Focus(Panel::Explorer));
        let terminal = draw(&app);
        let theme = Theme::default();
        let buffer = terminal.backend().buffer();

        let explorer = find(&terminal, "[5] Explorer").unwrap();
        let graph = find(&terminal, "[0] Graph").unwrap();

        assert_eq!(buffer[explorer].fg, theme.accent);
        assert_eq!(buffer[graph].fg, theme.dim);
    }

    #[test]
    fn panels_keep_the_mockup_arrangement() {
        let terminal = draw(&app());
        let position = |panel: Panel| find(&terminal, &panel.title()).unwrap();

        let status = position(Panel::Status);
        let branches = position(Panel::Branches);
        let versions = position(Panel::Versions);
        let files = position(Panel::Files);
        let graph = position(Panel::Graph);
        let explorer = position(Panel::Explorer);

        // Left column stacks Status, Branches, Versions and Files changed.
        assert!(status.y < branches.y && branches.y < versions.y && versions.y < files.y);
        assert!(
            [branches.x, versions.x, files.x]
                .iter()
                .all(|x| *x == status.x)
        );
        // Graph sits in the middle and Explorer on the right, level with Status.
        assert!(status.x < graph.x && graph.x < explorer.x);
        assert_eq!((graph.y, explorer.y), (status.y, status.y));
    }
}
