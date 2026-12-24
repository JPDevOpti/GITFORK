use std::io;
use std::time::Duration;

use ratatui::crossterm::event::{
    self, Event, KeyEventKind, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::{Position, Rect};
use ratatui::style::Style;
use ratatui::widgets::Block;
use ratatui::{DefaultTerminal, Frame};

use super::details::Details;
use super::keymap::{self, Action};
use super::layout::{self, Divider, Regions, Sizes};
use super::panels::{self, Panel, graph, short};
use super::picker::Picker;
use super::theme::Theme;
use crate::app::Snapshot;
use crate::app::ports::{Repository, RepositoryError, Workspace};

/// Commits loaded at start. Older history is left out until it can be
/// loaded on demand.
pub const COMMIT_LIMIT: usize = 5000;

/// Commits the mouse wheel moves the selection by.
const WHEEL_STEP: usize = 3;
/// Screen assumed until the first frame is drawn.
const INITIAL_SCREEN: Rect = Rect::new(0, 0, 160, 48);

/// State of the interface and the only place that changes it.
pub struct App<W: Workspace> {
    workspace: W,
    repository: W::Repository,
    snapshot: Snapshot,
    /// Seconds since the Unix epoch, used to show how old commits are.
    now: i64,
    selected: usize,
    scroll: usize,
    /// Commits the graph showed the last time it was drawn; one page.
    page: usize,
    details: Option<Details>,
    sizes: Sizes,
    /// Size of the terminal and where each region was last drawn; resizing
    /// and the mouse work on these.
    screen: Rect,
    regions: Regions,
    /// The border being dragged with the mouse, if any.
    dragging: Option<Divider>,
    /// The list of projects, while it is open. It takes every key and click.
    picker: Option<Picker>,
    focus: Panel,
    running: bool,
    theme: Theme,
}

impl<W: Workspace> App<W> {
    /// Reads `repository` and starts on its checked-out commit. `workspace`
    /// is where other projects are found when the user switches.
    pub fn new(workspace: W, repository: W::Repository, now: i64) -> Result<Self, RepositoryError> {
        let snapshot = Snapshot::load(&repository, COMMIT_LIMIT)?;

        let mut app = Self {
            workspace,
            repository,
            selected: checked_out(&snapshot),
            snapshot,
            now,
            scroll: 0,
            page: 1,
            details: None,
            sizes: Sizes::default(),
            screen: INITIAL_SCREEN,
            regions: Sizes::default().regions(INITIAL_SCREEN),
            dragging: None,
            picker: None,
            focus: Panel::Graph,
            running: true,
            theme: Theme::default(),
        };
        app.refresh();
        Ok(app)
    }

    /// True while the list of projects is open.
    pub fn is_choosing_project(&self) -> bool {
        self.picker.is_some()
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
        if self.picker.is_some() {
            self.update_picker(action);
            return;
        }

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
            Action::Resize(change) => self.sizes.resize(self.focus, change, self.screen),
            Action::OpenProjects => self.open_picker(),
            // Nothing is open to confirm or dismiss.
            Action::Confirm | Action::Cancel => {}
        }
    }

    fn open_picker(&mut self) {
        self.dragging = None;
        self.picker = Some(Picker::new(
            self.workspace.projects(),
            self.repository.root(),
        ));
    }

    /// While the list of projects is open, moving keys act on it.
    fn update_picker(&mut self, action: Action) {
        let Some(picker) = &mut self.picker else {
            return;
        };
        let page = self.page.max(1) as isize;
        match action {
            Action::SelectNext => picker.move_by(1),
            Action::SelectPrevious => picker.move_by(-1),
            Action::PageDown => picker.move_by(page),
            Action::PageUp => picker.move_by(-page),
            Action::SelectFirst => picker.select_first(),
            Action::SelectLast => picker.select_last(),
            Action::Confirm => self.open_selected_project(),
            Action::Cancel | Action::Quit | Action::OpenProjects => self.picker = None,
            Action::Focus(_) | Action::FocusNext | Action::FocusPrevious | Action::Resize(_) => {}
        }
    }

    /// Switches to the project selected in the list. If it cannot be opened
    /// the list stays up with the reason, and the current project is kept.
    fn open_selected_project(&mut self) {
        let Some(path) = self.picker.as_ref().and_then(Picker::selected) else {
            return;
        };
        let opened = self.workspace.open(path).and_then(|repository| {
            let snapshot = Snapshot::load(&repository, COMMIT_LIMIT)?;
            Ok((repository, snapshot))
        });

        match opened {
            Ok((repository, snapshot)) => {
                self.selected = checked_out(&snapshot);
                self.repository = repository;
                self.snapshot = snapshot;
                self.scroll = 0;
                self.details = None;
                self.picker = None;
                self.refresh();
            }
            Err(error) => {
                if let Some(picker) = &mut self.picker {
                    picker.error = Some(error.to_string());
                }
            }
        }
    }

    /// True when `at` is on the badge or the project path of the top bar.
    fn is_on_project_name(&self, at: Position) -> bool {
        let bar = self.regions.top_bar;
        bar.contains(at) && at.x < bar.x + panels::topbar::project_width(self.repository.root())
    }

    /// Where each region was drawn on the last frame.
    pub fn regions(&self) -> &Regions {
        &self.regions
    }

    /// Dragging a border with the left button resizes the panels around it;
    /// the wheel moves the selected commit.
    pub fn mouse(&mut self, mouse: MouseEvent) {
        let at = Position::new(mouse.column, mouse.row);
        if let Some(picker) = &mut self.picker {
            match mouse.kind {
                MouseEventKind::Down(MouseButton::Left) => {
                    if picker.select_at(at) {
                        self.open_selected_project();
                    } else if !picker.contains(at) {
                        self.picker = None;
                    }
                }
                MouseEventKind::ScrollDown => picker.move_by(1),
                MouseEventKind::ScrollUp => picker.move_by(-1),
                _ => {}
            }
            return;
        }

        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) if self.is_on_project_name(at) => {
                self.open_picker();
            }
            MouseEventKind::Down(MouseButton::Left) => {
                self.dragging = layout::divider_at(&self.regions, at);
            }
            MouseEventKind::Drag(MouseButton::Left) => {
                if let Some(divider) = self.dragging {
                    self.sizes.drag(divider, at, self.screen);
                }
            }
            MouseEventKind::Up(MouseButton::Left) => self.dragging = None,
            MouseEventKind::ScrollDown => {
                let last = self.snapshot.commits.len().saturating_sub(1);
                self.selected = (self.selected + WHEEL_STEP).min(last);
            }
            MouseEventKind::ScrollUp => self.selected = self.selected.saturating_sub(WHEEL_STEP),
            _ => {}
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

            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    if let Some(action) = keymap::action_for(&key) {
                        self.update(action);
                    }
                }
                Event::Mouse(mouse) => self.mouse(mouse),
                _ => {}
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

        self.screen = screen;
        self.regions = self.sizes.regions(screen);
        let regions = self.regions;

        // Keep the selected commit inside the rows the graph can show.
        self.page = graph::visible_rows(regions.graph);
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

        panels::topbar::render(frame, regions.top_bar, root, snapshot.last_push(), &theme);
        panels::status::render(
            frame,
            regions.status,
            focused(Panel::Status),
            snapshot,
            self.now,
            &theme,
        );
        panels::branches::render(
            frame,
            regions.branches,
            focused(Panel::Branches),
            snapshot,
            &theme,
        );
        panels::versions::render(
            frame,
            regions.versions,
            focused(Panel::Versions),
            snapshot,
            self.now,
            &theme,
        );
        panels::files::render(
            frame,
            regions.files,
            focused(Panel::Files),
            details,
            commit,
            &theme,
        );
        graph::render(
            frame,
            regions.graph,
            focused(Panel::Graph),
            snapshot,
            view,
            &theme,
        );
        panels::commands::render(frame, regions.commands, &theme);
        panels::explorer::render(
            frame,
            regions.explorer,
            focused(Panel::Explorer),
            &root_name,
            details,
            commit,
            &theme,
        );
        panels::keybar::render(frame, regions.key_bar, &theme);

        if let Some(picker) = &mut self.picker {
            picker.render(frame, screen, self.repository.root(), &theme);
        }
    }
}

/// Position of the checked-out commit, or the first commit when there is none
/// or it was not loaded.
fn checked_out(snapshot: &Snapshot) -> usize {
    snapshot
        .head
        .as_ref()
        .and_then(|head| snapshot.index_of(head))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::testing::{
        FakeRepository, FakeWorkspace, commit, hash, local, sample_repository,
    };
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

    fn app() -> App<FakeWorkspace> {
        App::new(workspace(), repository(), NOW).unwrap()
    }

    /// A second project, with one commit of its own.
    fn other_project() -> FakeRepository {
        FakeRepository {
            root: PathBuf::from("/work/pathsys"),
            head: Some(hash("p1")),
            commits: vec![commit("p1", &[], "mar", 400)],
            branches: vec![local("main", "p1", true)],
            ..FakeRepository::default()
        }
    }

    /// The machine holds the sample project and `other_project`.
    fn workspace() -> FakeWorkspace {
        FakeWorkspace {
            repositories: vec![repository(), other_project()],
        }
    }

    fn left_click(app: &mut App<FakeWorkspace>, column: u16, row: u16) {
        app.mouse(mouse(MouseEventKind::Down(MouseButton::Left), column, row));
    }

    fn draw_sized(app: &mut App<FakeWorkspace>, width: u16, height: u16) -> Terminal<TestBackend> {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| app.render(frame)).unwrap();
        terminal
    }

    fn draw(app: &mut App<FakeWorkspace>) -> Terminal<TestBackend> {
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

        let app = App::new(FakeWorkspace::default(), repository, NOW).unwrap();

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

    fn mouse(kind: MouseEventKind, column: u16, row: u16) -> MouseEvent {
        MouseEvent {
            kind,
            column,
            row,
            modifiers: ratatui::crossterm::event::KeyModifiers::NONE,
        }
    }

    #[test]
    fn resize_keys_change_the_focused_panel() {
        let mut app = app();
        draw(&mut app);
        let before = *app.regions();

        app.update(Action::Focus(Panel::Explorer));
        app.update(Action::Resize(layout::Resize::Wider));
        app.update(Action::Focus(Panel::Graph));
        app.update(Action::Resize(layout::Resize::Taller));
        draw(&mut app);

        let after = app.regions();
        assert_eq!(after.explorer.width, before.explorer.width + 2);
        assert_eq!(after.graph.width, before.graph.width - 2);
        assert_eq!(after.graph.height, before.graph.height + 1);
        assert_eq!(after.commands.height, before.commands.height - 1);
    }

    #[test]
    fn dragging_a_border_with_the_mouse_resizes_the_panels_beside_it() {
        let mut app = app();
        draw(&mut app);
        let border = app.regions().graph.right() - 1;

        app.mouse(mouse(MouseEventKind::Down(MouseButton::Left), border, 10));
        app.mouse(mouse(
            MouseEventKind::Drag(MouseButton::Left),
            border - 12,
            11,
        ));
        app.mouse(mouse(
            MouseEventKind::Up(MouseButton::Left),
            border - 12,
            11,
        ));
        let terminal = draw(&mut app);

        assert_eq!(app.regions().explorer.x, border - 12);
        assert_eq!(find(&terminal, "[5] Explorer").unwrap().x, border - 12 + 2);

        // The button is up: moving the mouse no longer resizes anything.
        app.mouse(mouse(MouseEventKind::Drag(MouseButton::Left), 60, 11));
        draw(&mut app);
        assert_eq!(app.regions().explorer.x, border - 12);
    }

    #[test]
    fn dragging_from_inside_a_panel_resizes_nothing() {
        let mut app = app();
        draw(&mut app);
        let before = *app.regions();

        app.mouse(mouse(MouseEventKind::Down(MouseButton::Left), 60, 10));
        app.mouse(mouse(MouseEventKind::Drag(MouseButton::Left), 90, 20));
        draw(&mut app);

        assert_eq!(*app.regions(), before);
    }

    #[test]
    fn mouse_wheel_moves_the_selected_commit() {
        let mut app = app();

        app.mouse(mouse(MouseEventKind::ScrollDown, 60, 10));
        assert_eq!(app.selected(), 3);
        app.mouse(mouse(MouseEventKind::ScrollDown, 60, 10));
        assert_eq!(app.selected(), 4);
        app.mouse(mouse(MouseEventKind::ScrollUp, 60, 10));
        assert_eq!(app.selected(), 1);
    }

    #[test]
    fn clicking_the_project_name_opens_the_list_of_projects() {
        let mut app = app();
        draw(&mut app);
        let path = find(&draw(&mut app), "/work/gitfork").unwrap();

        left_click(&mut app, path.x + 3, path.y);
        let terminal = draw(&mut app);

        assert!(app.is_choosing_project());
        assert_shown(&terminal, "Open project");
        assert_shown(&terminal, "● gitfork");
        assert_shown(&terminal, "pathsys");
        assert_shown(&terminal, "enter open · esc close");
    }

    #[test]
    fn clicking_elsewhere_on_the_top_bar_opens_nothing() {
        let mut app = app();
        let terminal = draw(&mut app);
        let push = find(&terminal, "last push").unwrap();

        left_click(&mut app, push.x, push.y);

        assert!(!app.is_choosing_project());
    }

    #[test]
    fn o_opens_the_list_and_escape_closes_it_keeping_the_project() {
        let mut app = app();

        app.update(Action::OpenProjects);
        assert!(app.is_choosing_project());
        app.update(Action::Cancel);

        assert!(!app.is_choosing_project());
        assert!(app.is_running());
        assert_shown(&draw(&mut app), "/work/gitfork");
    }

    #[test]
    fn choosing_another_project_shows_its_repository() {
        let mut app = app();
        app.update(Action::SelectLast);
        app.update(Action::OpenProjects);

        // The list starts on the open project; the other one is below it.
        app.update(Action::SelectNext);
        app.update(Action::Confirm);
        let terminal = draw(&mut app);

        assert!(!app.is_choosing_project());
        assert_eq!(app.selected(), 0);
        assert_shown(&terminal, "/work/pathsys");
        assert_shown(&terminal, "commit p1");
        assert_shown(&terminal, "1 of 1");
        assert!(find(&terminal, "commit d2").is_none());
        assert_eq!(app.details().unwrap().commit, 0);
    }

    #[test]
    fn keys_move_the_list_and_not_the_graph_while_it_is_open() {
        let mut app = app();
        app.update(Action::OpenProjects);

        app.update(Action::SelectNext);
        app.update(Action::Focus(Panel::Explorer));
        app.update(Action::Quit);

        assert_eq!(app.selected(), 0);
        assert_eq!(app.focus(), Panel::Graph);
        assert!(app.is_running(), "q closes the list instead of quitting");
        assert!(!app.is_choosing_project());
    }

    #[test]
    fn clicking_a_project_in_the_list_opens_it() {
        let mut app = app();
        app.update(Action::OpenProjects);
        let row = find(&draw(&mut app), "pathsys").unwrap();

        left_click(&mut app, row.x, row.y);

        assert!(!app.is_choosing_project());
        assert_shown(&draw(&mut app), "/work/pathsys");
    }

    #[test]
    fn clicking_outside_the_list_closes_it() {
        let mut app = app();
        app.update(Action::OpenProjects);
        draw(&mut app);

        left_click(&mut app, 1, 30);

        assert!(!app.is_choosing_project());
        assert_shown(&draw(&mut app), "/work/gitfork");
    }

    #[test]
    fn project_that_cannot_be_opened_keeps_the_list_up_with_the_reason() {
        let mut workspace = workspace();
        // Listed, but gone by the time it is opened.
        workspace.repositories.truncate(1);
        let mut app = App::new(workspace, repository(), NOW).unwrap();
        app.update(Action::OpenProjects);
        app.picker = Some(Picker::new(
            vec![PathBuf::from("/work/gitfork"), PathBuf::from("/work/gone")],
            std::path::Path::new("/work/gitfork"),
        ));

        app.update(Action::SelectNext);
        app.update(Action::Confirm);
        let terminal = draw(&mut app);

        assert!(app.is_choosing_project());
        assert_shown(
            &terminal,
            "could not open project: not a git repository: /work/gone",
        );
        assert_shown(&terminal, "/work/gitfork");
    }

    #[test]
    fn list_says_so_when_no_project_is_found() {
        let mut app = App::new(FakeWorkspace::default(), repository(), NOW).unwrap();

        app.update(Action::OpenProjects);

        assert_shown(&draw(&mut app), "no git projects found");
    }

    #[test]
    fn borders_cannot_be_dragged_behind_the_list() {
        let mut app = app();
        draw(&mut app);
        let before = *app.regions();
        let border = before.graph.right() - 1;
        app.update(Action::OpenProjects);
        draw(&mut app);

        app.mouse(mouse(
            MouseEventKind::Drag(MouseButton::Left),
            border - 10,
            30,
        ));
        draw(&mut app);

        assert_eq!(*app.regions(), before);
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
        let mut app = App::new(FakeWorkspace::default(), FakeRepository::default(), NOW).unwrap();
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
        let terminal = draw_sized(&mut app(), 264, 40);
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
