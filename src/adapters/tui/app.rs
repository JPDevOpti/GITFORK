use std::io;
use std::time::Duration;

use ratatui::crossterm::event::{self, Event, KeyEventKind};
use ratatui::layout::{Constraint, Layout};
use ratatui::style::Style;
use ratatui::widgets::Block;
use ratatui::{DefaultTerminal, Frame};

use super::details::Details;
use super::keymap::{self, Action};
use super::panels::{self, Panel, graph, short};
use super::theme::Theme;
use crate::app::Snapshot;
use crate::app::ports::{Repository, RepositoryError};

/// Commits loaded at start. Older history is left out until it can be
/// loaded on demand.
pub const COMMIT_LIMIT: usize = 5000;

const LEFT_COLUMN_WIDTH: u16 = 32;
const RIGHT_COLUMN_WIDTH: u16 = 36;

/// State of the interface and the only place that changes it.
#[derive(Debug)]
pub struct App<R> {
    repository: R,
    snapshot: Snapshot,
    /// Seconds since the Unix epoch, used to show how old commits are.
    now: i64,
    selected: usize,
    scroll: usize,
    /// Commits the graph showed the last time it was drawn; one page.
    page: usize,
    details: Option<Details>,
    focus: Panel,
    running: bool,
    theme: Theme,
}

impl<R: Repository> App<R> {
    /// Reads the repository and starts on the checked-out commit.
    pub fn new(repository: R, now: i64) -> Result<Self, RepositoryError> {
        let snapshot = Snapshot::load(&repository, COMMIT_LIMIT)?;
        let selected = snapshot
            .head
            .as_ref()
            .and_then(|head| snapshot.index_of(head))
            .unwrap_or(0);

        let mut app = Self {
            repository,
            snapshot,
            now,
            selected,
            scroll: 0,
            page: 1,
            details: None,
            focus: Panel::Graph,
            running: true,
            theme: Theme::default(),
        };
        app.refresh();
        Ok(app)
    }

    pub fn focus(&self) -> Panel {
        self.focus
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    /// Position of the selected commit in the snapshot.
    pub fn selected(&self) -> usize {
        self.selected
    }

    /// Details of the selected commit, once `refresh` has loaded them.
    pub fn details(&self) -> Option<&Details> {
        self.details
            .as_ref()
            .filter(|details| details.commit == self.selected)
    }

    pub fn update(&mut self, action: Action) {
        let last = self.snapshot.commits.len().saturating_sub(1);
        let page = self.page.max(1);
        match action {
            Action::Quit => self.running = false,
            Action::Focus(panel) => self.focus = panel,
            Action::FocusNext => self.focus = self.focus.next(),
            Action::FocusPrevious => self.focus = self.focus.previous(),
            Action::SelectNext => self.selected = (self.selected + 1).min(last),
            Action::SelectPrevious => self.selected = self.selected.saturating_sub(1),
            Action::SelectFirst => self.selected = 0,
            Action::SelectLast => self.selected = last,
            Action::PageDown => self.selected = (self.selected + page).min(last),
            Action::PageUp => self.selected = self.selected.saturating_sub(page),
        }
    }

    /// Loads the details of the selected commit unless they are current.
    pub fn refresh(&mut self) {
        if self.details().is_some() {
            return;
        }
        if let Some(commit) = self.snapshot.commits.get(self.selected) {
            self.details = Some(Details::load(&self.repository, self.selected, commit));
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
            // While a key is held down more presses are already waiting;
            // details are loaded once the selection settles.
            if !event::poll(Duration::ZERO)? {
                self.refresh();
            }
        }
        Ok(())
    }

    pub fn render(&mut self, frame: &mut Frame) {
        let theme = self.theme;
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
            Constraint::Length(5),
            Constraint::Length(12),
            Constraint::Length(6),
            Constraint::Min(0),
        ])
        .areas(left);
        let [graph_area, commands] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(7)]).areas(center);

        // Keep the selected commit inside the rows the graph can show.
        self.page = graph::visible_rows(graph_area);
        if self.selected < self.scroll {
            self.scroll = self.selected;
        } else if self.page > 0 && self.selected >= self.scroll + self.page {
            self.scroll = self.selected + 1 - self.page;
        }

        let focused = |panel: Panel| self.focus == panel;
        let snapshot = &self.snapshot;
        let details = self.details();
        let commit = snapshot
            .commits
            .get(self.selected)
            .map_or("none", |commit| short(&commit.hash));
        let root = self.repository.root();
        let root_name = root.file_name().map_or_else(
            || root.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        let view = graph::View {
            selected: self.selected,
            scroll: self.scroll,
            now: self.now,
            truncated: snapshot.commits.len() >= COMMIT_LIMIT,
        };

        panels::topbar::render(frame, top, root, snapshot.last_push(), &theme);
        panels::status::render(
            frame,
            status,
            focused(Panel::Status),
            snapshot,
            self.now,
            &theme,
        );
        panels::branches::render(frame, branches, focused(Panel::Branches), snapshot, &theme);
        panels::versions::render(
            frame,
            versions,
            focused(Panel::Versions),
            snapshot,
            self.now,
            &theme,
        );
        panels::files::render(frame, files, focused(Panel::Files), details, commit, &theme);
        graph::render(
            frame,
            graph_area,
            focused(Panel::Graph),
            snapshot,
            view,
            &theme,
        );
        panels::commands::render(frame, commands, &theme);
        panels::explorer::render(
            frame,
            right,
            focused(Panel::Explorer),
            &root_name,
            details,
            commit,
            &theme,
        );
        panels::keybar::render(frame, bottom, &theme);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::testing::{FakeRepository, hash, sample_repository};
    use crate::domain::{ChangeKind, FileChange};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::layout::Position;
    use std::path::PathBuf;

    /// Two hours after the newest commit of the sample repository.
    const NOW: i64 = 500 + 2 * 60 * 60;

    /// The sample repository, with files for its checked-out commit `d2`.
    fn repository() -> FakeRepository {
        let mut repository = sample_repository();
        let files = [
            "README.md",
            "docs/guide.md",
            "src/graph/lane.rs",
            "src/main.rs",
        ];
        repository
            .files
            .insert(hash("d2"), files.map(PathBuf::from).to_vec());
        repository.changes.insert(
            hash("d2"),
            vec![FileChange {
                path: PathBuf::from("src/graph/lane.rs"),
                kind: ChangeKind::Modified,
                added_lines: 4,
                deleted_lines: 1,
            }],
        );
        repository
    }

    fn app() -> App<FakeRepository> {
        App::new(repository(), NOW).unwrap()
    }

    fn draw_sized(app: &mut App<FakeRepository>, width: u16, height: u16) -> Terminal<TestBackend> {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| app.render(frame)).unwrap();
        terminal
    }

    fn draw(app: &mut App<FakeRepository>) -> Terminal<TestBackend> {
        draw_sized(app, 140, 40)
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

    fn assert_shown(terminal: &Terminal<TestBackend>, text: &str) {
        assert!(
            find(terminal, text).is_some(),
            "{text:?} is not on screen:\n{}",
            rows(terminal).join("\n")
        );
    }

    #[test]
    fn starts_on_the_checked_out_commit_with_the_graph_focused() {
        let mut repository = repository();
        repository.head = Some(hash("m2"));

        let app = App::new(repository, NOW).unwrap();

        assert!(app.is_running());
        assert_eq!(app.focus(), Panel::Graph);
        assert_eq!(app.selected(), 2);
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
    fn selection_moves_one_commit_at_a_time_and_stops_at_both_ends() {
        let mut app = app();

        app.update(Action::SelectPrevious);
        assert_eq!(app.selected(), 0);

        app.update(Action::SelectNext);
        app.update(Action::SelectNext);
        assert_eq!(app.selected(), 2);

        app.update(Action::SelectLast);
        assert_eq!(app.selected(), 4);
        app.update(Action::SelectNext);
        assert_eq!(app.selected(), 4);

        app.update(Action::SelectFirst);
        assert_eq!(app.selected(), 0);
    }

    #[test]
    fn paging_moves_by_the_rows_the_graph_shows() {
        let mut app = app();
        // 16 rows leave the graph room for three commits.
        draw_sized(&mut app, 140, 16);

        app.update(Action::PageDown);
        assert_eq!(app.selected(), 3);
        app.update(Action::PageDown);
        assert_eq!(app.selected(), 4);
        app.update(Action::PageUp);
        assert_eq!(app.selected(), 1);
    }

    #[test]
    fn details_follow_the_selection_only_after_a_refresh() {
        let mut app = app();
        assert_eq!(app.details().unwrap().changes.len(), 1);

        app.update(Action::SelectNext);
        assert!(app.details().is_none());

        app.refresh();
        let details = app.details().unwrap();
        assert_eq!(details.commit, 1);
        assert!(details.changes.is_empty());
    }

    #[test]
    fn empty_repository_renders_without_commits() {
        let mut app = App::new(FakeRepository::default(), NOW).unwrap();
        app.update(Action::SelectNext);
        app.update(Action::SelectLast);

        let terminal = draw(&mut app);

        assert_eq!(app.selected(), 0);
        assert_shown(&terminal, "no commits yet");
        assert_shown(&terminal, "nothing pushed yet");
    }

    #[test]
    fn render_shows_every_region_of_the_layout() {
        let terminal = draw(&mut app());

        for panel in Panel::ALL {
            assert_shown(&terminal, &panel.title());
        }
        assert_shown(&terminal, "Commands");
        assert_shown(&terminal, "q quit");
    }

    #[test]
    fn top_bar_shows_the_path_and_the_last_pushed_commit() {
        let terminal = draw(&mut app());

        assert_eq!(find(&terminal, "/work/gitfork").unwrap().y, 0);
        let push = find(&terminal, "last push d1 by alex on origin/develop").unwrap();
        assert_eq!(push.y, 0);
    }

    #[test]
    fn status_shows_the_branch_and_its_last_commit() {
        let terminal = draw(&mut app());

        assert_shown(&terminal, "branch  develop");
        assert_shown(&terminal, "commit  d2 · 2h · jp");
    }

    #[test]
    fn branches_list_local_and_remote_and_star_the_current_one() {
        let terminal = draw(&mut app());

        for text in [
            "LOCAL",
            "● * develop",
            "● main",
            "REMOTE",
            "● origin/develop",
            "● origin/main",
        ] {
            assert_shown(&terminal, text);
        }
    }

    #[test]
    fn versions_show_the_unreleased_work_and_the_tags() {
        let terminal = draw(&mut app());

        assert_shown(&terminal, "* unreleased");
        assert_shown(&terminal, "+2 since v0.2.0");
        let newest = find(&terminal, "m2 · 2h").unwrap();
        let oldest = find(&terminal, "m1 · 2h").unwrap();
        assert!(newest.y < oldest.y, "newest version first");
    }

    #[test]
    fn graph_lists_commits_with_labels_author_age_and_hash() {
        // Wide enough for the three labels of the release commit.
        let terminal = draw_sized(&mut app(), 200, 40);
        let screen = rows(&terminal);
        let row_of = |summary: &str| {
            screen
                .iter()
                .find(|row| row.contains(summary))
                .unwrap_or_else(|| panic!("{summary} not drawn"))
        };

        assert_shown(&terminal, "MESSAGE");
        let head = row_of("commit d2");
        assert!(head.contains(" * develop "), "{head}");
        assert!(head.contains("●"), "{head}");
        assert!(head.contains("jp"), "{head}");
        assert!(head.contains("2h d2"), "{head}");
        let release = row_of("commit m2");
        for label in [" main ", "origin/main", " v0.2.0 "] {
            assert!(release.contains(label), "{label} missing in {release}");
        }
        assert_shown(&terminal, "1 of 5");
    }

    #[test]
    fn selected_commit_is_highlighted_across_its_row() {
        let mut app = app();
        app.update(Action::SelectNext);
        let terminal = draw(&mut app);
        let theme = Theme::default();
        let buffer = terminal.backend().buffer();

        let selected = find(&terminal, "commit d1").unwrap();
        let other = find(&terminal, "commit d2").unwrap();

        assert_eq!(buffer[selected].bg, theme.selection);
        assert_ne!(buffer[other].bg, theme.selection);
        assert_shown(&terminal, "2 of 5");
    }

    #[test]
    fn graph_scrolls_to_keep_the_selected_commit_in_view() {
        let mut app = app();
        app.update(Action::SelectLast);

        let terminal = draw_sized(&mut app, 140, 16);

        // Age and hash sit side by side only on a graph row.
        assert_shown(&terminal, "2h m0");
        // The view moves just enough: the two commits above stay on screen.
        assert_shown(&terminal, "2h m2");
        assert!(find(&terminal, "2h d2").is_none());

        app.update(Action::SelectFirst);
        let terminal = draw_sized(&mut app, 140, 16);
        assert_shown(&terminal, "2h d2");
        assert!(find(&terminal, "2h m0").is_none());
    }

    #[test]
    fn files_panel_lists_what_the_selected_commit_changed() {
        let terminal = draw(&mut app());

        assert_shown(&terminal, "[4] Files changed · d2");
        assert_shown(&terminal, "M lane.rs src/graph/");
        assert_shown(&terminal, "+4 -1");
    }

    #[test]
    fn explorer_shows_the_project_tree_with_the_change_marked() {
        let terminal = draw(&mut app());

        for text in [
            "gitfork/",
            "1 changed in d2",
            "├ ▸ docs/",
            "├ ▾ src/",
            "│ ├ ▾ graph/",
            "│ │ └ lane.rs",
            " M ",
            "│ └ main.rs",
            "└ README.md",
        ] {
            assert_shown(&terminal, text);
        }
    }

    #[test]
    fn side_panels_say_so_when_the_selected_commit_changed_nothing() {
        let mut app = app();
        app.update(Action::SelectNext);
        app.refresh();

        let terminal = draw(&mut app);

        assert_shown(&terminal, "[4] Files changed · d1");
        assert_shown(&terminal, "no file changes");
        assert_shown(&terminal, "0 changed in d1");
    }

    #[test]
    fn only_the_focused_panel_title_uses_the_accent_color() {
        let mut app = app();
        app.update(Action::Focus(Panel::Explorer));
        let terminal = draw(&mut app);
        let theme = Theme::default();
        let buffer = terminal.backend().buffer();

        let explorer = find(&terminal, "[5] Explorer").unwrap();
        let graph = find(&terminal, "[0] Graph").unwrap();

        assert_eq!(buffer[explorer].fg, theme.accent);
        assert_eq!(buffer[graph].fg, theme.dim);
    }

    #[test]
    fn panels_keep_the_mockup_arrangement() {
        let terminal = draw(&mut app());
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
