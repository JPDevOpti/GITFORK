use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{
    self, Event, KeyEvent, KeyEventKind, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::{Position, Rect};
use ratatui::style::Style;
use ratatui::widgets::Block;
use ratatui::{DefaultTerminal, Frame};

use super::cursor::{Cursor, Cursors};
use super::details::Details;
use super::diff::Diff;
use super::keymap::{self, Action};
use super::layout::{self, Divider, Regions, Side, Sizes};
use super::panels::explorer::{Folds, TreeLine, TreeLineKind};
use super::panels::keybar::Keys;
use super::panels::{self, Panel, branches, explorer, graph, short, versions};
use super::picker::Picker;
use super::search::Search;
use super::theme::Theme;
use crate::app::ports::{Repository, RepositoryError, Workspace};
use crate::app::{Snapshot, Versions};
use crate::domain::{Commit, Hash};

/// Commits loaded at start. Older history is loaded when the selection
/// reaches the last of them.
pub const COMMIT_LIMIT: usize = 5000;

/// How often the repository is checked for changes while nothing else
/// happens.
pub const IDLE_CHECK: Duration = Duration::from_secs(2);

/// A check that takes longer than this is slow: a large working tree, a
/// cold disk. Slow checks are spaced out so that gitfork does not keep the
/// machine busy just by being open.
const SLOW_CHECK: Duration = Duration::from_millis(200);
/// How many times the duration of a slow check the wait after it lasts.
const BACK_OFF: u32 = 10;

/// Rows one notch of the mouse wheel moves.
const WHEEL_STEP: isize = 3;
/// Screen assumed until the first frame is drawn.
const INITIAL_SCREEN: Rect = Rect::new(0, 0, 160, 48);

/// How far a movement key goes in the focused panel.
#[derive(Debug, Clone, Copy)]
enum Motion {
    Rows(isize),
    Pages(isize),
    First,
    Last,
}

impl Motion {
    /// Moves `cursor` in a list of `len` rows shown `page` rows at a time.
    fn apply(self, cursor: &mut Cursor, len: usize, page: usize) {
        match self {
            Motion::Rows(rows) => cursor.move_by(rows, len),
            Motion::Pages(pages) => cursor.move_by(pages * page.max(1) as isize, len),
            Motion::First => cursor.move_to(0, len),
            Motion::Last => cursor.move_to(usize::MAX, len),
        }
    }

    /// True when the cursor travels towards the end of the list.
    fn is_forward(self) -> bool {
        match self {
            Motion::Rows(rows) | Motion::Pages(rows) => rows > 0,
            Motion::First => true,
            Motion::Last => false,
        }
    }
}

/// State of the interface and the only place that changes it.
pub struct App<W: Workspace> {
    workspace: W,
    repository: W::Repository,
    snapshot: Snapshot,
    /// Commits asked of the repository for `snapshot`.
    limit: usize,
    /// Worked out once per snapshot: it walks the history of the checked-out
    /// commit.
    versions: Versions,
    /// Seconds since the Unix epoch, used to show how old commits are.
    now: i64,
    /// The first `tick` and what `now` was then; `now` advances from there.
    clock: Option<(Instant, i64)>,
    /// When the repository is checked for changes next; `None` until the
    /// first check.
    next_check: Option<Instant>,
    /// Why the last reload failed. What was shown before it stays on screen.
    notice: Option<String>,
    /// Row of the graph that is selected and first row it draws. A row is a
    /// commit or the working tree: `Snapshot::commit_at` tells which.
    selected: usize,
    scroll: usize,
    /// Rows the graph showed the last time it was drawn; one page.
    page: usize,
    details: Option<Details>,
    /// Rows the Explorer lists for the row of the graph `details` belongs to.
    tree: Vec<TreeLine>,
    /// Folders of the Explorer opened or closed by hand, per project root.
    /// They are kept from commit to commit until gitfork closes.
    folds: HashMap<PathBuf, Folds>,
    /// Where the user is in each side panel.
    cursors: Cursors,
    sizes: Sizes,
    /// Size of the terminal and where each region was last drawn; resizing
    /// and the mouse work on these.
    screen: Rect,
    regions: Regions,
    /// The border being dragged with the mouse, if any.
    dragging: Option<Divider>,
    /// The list of projects, while it is open. It takes every key and click.
    picker: Option<Picker>,
    /// The diff of a file, while it is open. It takes every key and click
    /// the list of projects does not.
    diff: Option<Diff>,
    /// The search being typed, or the one kept to move between its matches.
    search: Option<Search>,
    focus: Panel,
    running: bool,
    theme: Theme,
    nodes: graph::Nodes,
    /// Folder and file type icons in the Explorer.
    icons: bool,
}

impl<W: Workspace> App<W> {
    /// Reads `repository` and starts on its checked-out commit. `workspace`
    /// is where other projects are found when the user switches, and `sizes`
    /// the panel sizes to start with.
    pub fn new(
        workspace: W,
        repository: W::Repository,
        now: i64,
        sizes: Sizes,
    ) -> Result<Self, RepositoryError> {
        let snapshot = Snapshot::load(&repository, COMMIT_LIMIT)?;

        let mut app = Self {
            workspace,
            repository,
            selected: checked_out(&snapshot),
            versions: snapshot.versions(),
            snapshot,
            limit: COMMIT_LIMIT,
            now,
            clock: None,
            next_check: None,
            notice: None,
            scroll: 0,
            page: 1,
            details: None,
            tree: Vec::new(),
            folds: HashMap::new(),
            cursors: Cursors::default(),
            sizes,
            screen: INITIAL_SCREEN,
            regions: sizes.regions(INITIAL_SCREEN),
            dragging: None,
            picker: None,
            diff: None,
            search: None,
            focus: Panel::Graph,
            running: true,
            theme: Theme::default(),
            nodes: graph::Nodes::default(),
            icons: false,
        };
        app.reset_cursors();
        app.refresh();
        Ok(app)
    }

    /// Draws with the symbols a terminal provides beyond the common fonts:
    /// commit nodes joined to the line of their lane, and folder and file
    /// type icons. Elsewhere they would show as missing glyphs.
    pub fn with_terminal_symbols(mut self, available: bool) -> Self {
        self.nodes = if available {
            graph::Nodes::Linked
        } else {
            graph::Nodes::Plain
        };
        self.icons = available;
        self
    }

    /// The panel sizes as the user left them, to remember for next time.
    pub fn sizes(&self) -> Sizes {
        self.sizes
    }

    /// True while the diff of a file is open.
    pub fn is_showing_diff(&self) -> bool {
        self.diff.is_some()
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

    /// Row of the graph that is selected. It is the position of a commit in
    /// the snapshot unless the working tree has a row above the commits.
    pub fn selected(&self) -> usize {
        self.selected
    }

    /// The commit on the selected row; `None` on the row of the working tree.
    fn selected_commit(&self) -> Option<&Commit> {
        let position = self.snapshot.commit_at(self.selected)?;
        Some(&self.snapshot.commits[position])
    }

    /// Details of the selected row, once `refresh` has loaded them.
    pub fn details(&self) -> Option<&Details> {
        self.details
            .as_ref()
            .filter(|details| details.row == self.selected)
    }

    /// A key press: translated by the keymap, then applied by `update`.
    pub fn key(&mut self, key: &KeyEvent) {
        let action = if self.is_typing() {
            keymap::typing_action_for(key)
        } else {
            keymap::action_for(key)
        };
        if let Some(action) = action {
            self.update(action);
        }
    }

    /// True while a search is being typed: every printable key is then part
    /// of the query. The list of projects and the diff come first when one
    /// of them is open.
    pub fn is_typing(&self) -> bool {
        let modal = self.picker.is_some() || self.diff.is_some();
        !modal && self.search.as_ref().is_some_and(Search::is_typing)
    }

    /// Whatever is open on top takes the action: the list of projects, then
    /// the diff, then the search being typed. Nothing acts behind it.
    pub fn update(&mut self, action: Action) {
        if self.picker.is_some() {
            self.update_picker(action);
            return;
        }
        if self.diff.is_some() {
            self.update_diff(action);
            return;
        }
        if self.is_typing() {
            self.update_search(action);
            self.load_older_commits();
            return;
        }

        match action {
            Action::Quit => self.running = false,
            // A panel in a hidden column is not there to take the focus.
            Action::Focus(panel) if self.sizes.hides(panel) => {}
            Action::Focus(panel) => self.focus = panel,
            Action::FocusNext => self.focus_towards(Panel::next),
            Action::FocusPrevious => self.focus_towards(Panel::previous),
            Action::SelectNext => self.move_cursor(Motion::Rows(1)),
            Action::SelectPrevious => self.move_cursor(Motion::Rows(-1)),
            Action::SelectFirst => self.move_cursor(Motion::First),
            Action::SelectLast => self.move_cursor(Motion::Last),
            Action::PageDown => self.move_cursor(Motion::Pages(1)),
            Action::PageUp => self.move_cursor(Motion::Pages(-1)),
            Action::Resize(change) => self.sizes.resize(self.focus, change, self.screen),
            Action::ToggleColumn(side) => self.toggle_column(side),
            Action::OpenProjects => self.open_picker(),
            Action::Confirm => self.activate(),
            Action::Reload => self.reload(),
            Action::Search => self.start_search(),
            Action::SearchNext => self.go_to_match(Search::next),
            Action::SearchPrevious => self.go_to_match(Search::previous),
            // Nothing is being typed.
            Action::Type(_) | Action::Erase => {}
            Action::OpenFolder => self.set_folder(Some(true)),
            Action::CloseFolder => self.set_folder(Some(false)),
            Action::ToggleFolder => self.set_folder(None),
            // With nothing open to dismiss, `Esc` drops the search that was
            // kept; the selection stays.
            Action::Cancel => self.search = None,
        }
        self.load_older_commits();
    }

    /// Moves the focus one panel on in the direction of `step`, passing over
    /// the panels of a hidden column. The graph is always there to stop at.
    fn focus_towards(&mut self, step: fn(Panel) -> Panel) {
        let mut panel = step(self.focus);
        while self.sizes.hides(panel) {
            panel = step(panel);
        }
        self.focus = panel;
    }

    /// Hides the column on `side` of the graph, or shows it again. A focus
    /// left on a panel that is no longer drawn goes to the graph.
    fn toggle_column(&mut self, side: Side) {
        self.sizes.toggle(side);
        self.dragging = None;
        if self.sizes.hides(self.focus) {
            self.focus = Panel::Graph;
        }
    }

    /// Starts typing a search from the selected row. The matches are in the
    /// graph, so the focus goes there.
    fn start_search(&mut self) {
        let origin = self.selected_commit().map(|commit| commit.hash.clone());
        self.search = Some(Search::start(origin));
        self.focus = Panel::Graph;
    }

    /// While a search is typed it takes every action: the selection follows
    /// the first match, `Enter` keeps it and `Esc` goes back to the start.
    fn update_search(&mut self, action: Action) {
        let Some(search) = &mut self.search else {
            return;
        };
        match action {
            Action::Type(character) => search.push(character, &self.snapshot),
            Action::Erase => search.erase(&self.snapshot),
            Action::Confirm => return self.finish_typing(),
            Action::Cancel => {
                self.select_search_origin();
                self.search = None;
                return;
            }
            Action::Quit => return self.running = false,
            _ => return,
        }
        match search.first() {
            Some(row) => self.selected = row,
            None => self.select_search_origin(),
        }
    }

    /// Selects the row the search started on, when it is still there: its
    /// commit, or the working tree.
    fn select_search_origin(&mut self) {
        let Some(search) = &self.search else {
            return;
        };
        let row = match search.origin() {
            Some(hash) => self.row_of_commit(hash),
            None => self.snapshot.working_row(),
        };
        if let Some(row) = row {
            self.selected = row;
        }
    }

    /// Row of the graph that lists the commit `hash`, when it is loaded.
    fn row_of_commit(&self, hash: &Hash) -> Option<usize> {
        let position = self.snapshot.index_of(hash)?;
        Some(self.snapshot.row_of(position))
    }

    /// Ends the typing where the selection is. The query stays to move
    /// between its matches, unless nothing was typed.
    fn finish_typing(&mut self) {
        match &mut self.search {
            Some(search) if search.query().is_empty() => self.search = None,
            Some(search) => search.stop_typing(),
            None => {}
        }
    }

    /// Goes to the match `pick` finds from the selected row, if a search was
    /// kept.
    fn go_to_match(&mut self, pick: fn(&Search, usize) -> Option<usize>) {
        let found = self.search.as_ref().and_then(|s| pick(s, self.selected));
        if let Some(row) = found {
            self.selected = row;
        }
    }

    /// Moves within the focused panel: the selected row in the graph, the
    /// cursor in a panel that lists rows. Status has nothing to move.
    fn move_cursor(&mut self, motion: Motion) {
        let panel = self.focus;
        if panel == Panel::Graph {
            // The last commit is the oldest of the whole history, not of
            // what happens to be loaded.
            if matches!(motion, Motion::Last) && self.is_truncated() {
                self.reload_with(usize::MAX);
            }
            let mut rows = Cursor {
                row: self.selected,
                scroll: self.scroll,
            };
            motion.apply(&mut rows, self.snapshot.row_count(), self.page);
            self.selected = rows.row;
            return;
        }

        let (len, page) = (self.list_len(panel), self.list_height(panel));
        let Some(cursor) = self.cursors.of(panel) else {
            return;
        };
        motion.apply(cursor, len, page);
        if panel == Panel::Branches {
            self.keep_cursor_on_a_branch(motion.is_forward());
            // Arriving at the first branch of a kind shows its heading too.
            let cursor = &mut self.cursors.branches;
            cursor.scroll = cursor.scroll.min(cursor.row.saturating_sub(1));
        }
    }

    /// Headings are rows of the Branches list, but only a branch can hold the
    /// cursor: it moves on in the direction it was going.
    fn keep_cursor_on_a_branch(&mut self, forward: bool) {
        let rows = branches::rows(&self.snapshot);
        self.cursors.branches.skip(forward, rows.len(), |row| {
            rows.get(row).is_some_and(branches::Row::is_heading)
        });
    }

    /// Rows the list of `panel` holds.
    fn list_len(&self, panel: Panel) -> usize {
        match panel {
            Panel::Graph => self.snapshot.row_count(),
            Panel::Status => 0,
            Panel::Branches => branches::rows(&self.snapshot).len(),
            Panel::Versions => versions::row_count(&self.versions),
            Panel::Files => self.details().map_or(0, |details| details.changes.len()),
            Panel::Explorer => self.tree.len(),
        }
    }

    /// Rows of its list `panel` had room for on the last frame.
    fn list_height(&self, panel: Panel) -> usize {
        usize::from(panels::rows_area(panel, self.regions.of(panel)).height)
    }

    /// `Enter` acts on the cursor row of the focused panel: a branch or a
    /// version selects its commit, a folder opens or closes, a file opens.
    fn activate(&mut self) {
        match self.focus {
            Panel::Branches => {
                let rows = branches::rows(&self.snapshot);
                if let Some(branches::Row::Branch(branch)) = rows.get(self.cursors.branches.row) {
                    let target = branch.target.clone();
                    self.select_commit(&target);
                }
            }
            Panel::Versions => {
                let target = match self.cursors.versions.row.checked_sub(1) {
                    None => self.snapshot.head.clone(),
                    Some(tag) => self.versions.tags.get(tag).map(|v| v.tag.target.clone()),
                };
                if let Some(target) = target {
                    self.select_commit(&target);
                }
            }
            Panel::Files => {
                let change = self
                    .details()
                    .and_then(|details| details.changes.get(self.cursors.files.row));
                if let Some(path) = change.map(|change| change.path.clone()) {
                    self.open_file(&path);
                }
            }
            Panel::Explorer => {
                let Some(line) = self.tree.get(self.cursors.explorer.row) else {
                    return;
                };
                match line.kind {
                    TreeLineKind::Directory { .. } | TreeLineKind::Unchanged => {
                        self.set_folder(None);
                    }
                    TreeLineKind::File { change: Some(_) } => {
                        let path = line.path.clone();
                        self.open_file(&path);
                    }
                    TreeLineKind::File { change: None } => {}
                }
            }
            Panel::Graph | Panel::Status => {}
        }
    }

    /// Opens or closes the folder under the cursor of the Explorer, or flips
    /// it when `open` is `None`. The choice is remembered for that folder.
    fn set_folder(&mut self, open: Option<bool>) {
        if self.focus != Panel::Explorer {
            return;
        }
        let Some(line) = self.tree.get(self.cursors.explorer.row) else {
            return;
        };
        let open = match line.kind {
            TreeLineKind::Directory { expanded, .. } => open.unwrap_or(!expanded),
            // Flipping the row of the unchanged files lists them, which is
            // what opening their folder by hand does. The row is then gone,
            // so there is nothing for the keys that only open or close.
            TreeLineKind::Unchanged if open.is_none() => true,
            TreeLineKind::Unchanged | TreeLineKind::File { .. } => return,
        };
        self.folds
            .entry(self.repository.root().to_path_buf())
            .or_default()
            .set(&line.path, open);
        self.sync_tree();
    }

    /// Selects `hash` in the graph, when that commit is loaded.
    fn select_commit(&mut self, hash: &Hash) {
        if let Some(row) = self.row_of_commit(hash) {
            self.selected = row;
        }
    }

    /// `Enter` and a click on a changed file, in Files changed or in the
    /// Explorer, end here: the diff of `path` opens. On a commit it is what
    /// that commit changed; on the row of the working tree, what differs
    /// from the checked-out commit. A diff that cannot be read opens too,
    /// to say why.
    fn open_file(&mut self, path: &Path) {
        let commit = self.selected_commit();
        if commit.is_none() && self.snapshot.working_row() != Some(self.selected) {
            return;
        }
        let read = self.repository.diff(commit, path);
        let title = format!("{} · {}", path.display(), self.selected_label());
        self.dragging = None;
        self.diff = Some(Diff::new(title, read.map_err(|error| error.to_string())));
    }

    /// While the diff is open the movement keys scroll it, and `Esc` or `q`
    /// close it.
    fn update_diff(&mut self, action: Action) {
        let Some(diff) = &mut self.diff else {
            return;
        };
        match action {
            Action::SelectNext => diff.scroll_by(1),
            Action::SelectPrevious => diff.scroll_by(-1),
            Action::PageDown => diff.page_by(1),
            Action::PageUp => diff.page_by(-1),
            Action::SelectFirst => diff.scroll_to_start(),
            Action::SelectLast => diff.scroll_to_end(),
            Action::Cancel | Action::Quit => self.diff = None,
            Action::Focus(_)
            | Action::FocusNext
            | Action::FocusPrevious
            | Action::Resize(_)
            | Action::ToggleColumn(_)
            | Action::OpenProjects
            | Action::Confirm
            | Action::Reload
            | Action::Search
            | Action::SearchNext
            | Action::SearchPrevious
            | Action::Type(_)
            | Action::Erase
            | Action::OpenFolder
            | Action::CloseFolder
            | Action::ToggleFolder => {}
        }
    }

    /// What the selected row is called in titles: the abbreviated hash of
    /// its commit, or `WIP` for the working tree.
    fn selected_label(&self) -> &str {
        match self.selected_commit() {
            Some(commit) => short(&commit.hash),
            None if self.snapshot.working_row() == Some(self.selected) => "WIP",
            None => "none",
        }
    }

    fn open_picker(&mut self) {
        // The list takes every key from here on, the query included.
        self.finish_typing();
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
            Action::Focus(_)
            | Action::FocusNext
            | Action::FocusPrevious
            | Action::Resize(_)
            | Action::ToggleColumn(_)
            | Action::Reload
            | Action::Search
            | Action::SearchNext
            | Action::SearchPrevious
            | Action::Type(_)
            | Action::Erase
            | Action::OpenFolder
            | Action::CloseFolder
            | Action::ToggleFolder => {}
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
                self.versions = snapshot.versions();
                self.snapshot = snapshot;
                self.limit = COMMIT_LIMIT;
                self.notice = None;
                self.search = None;
                self.scroll = 0;
                self.details = None;
                self.tree.clear();
                self.picker = None;
                self.reset_cursors();
                self.refresh();
            }
            Err(error) => {
                if let Some(picker) = &mut self.picker {
                    picker.error = Some(error.to_string());
                }
            }
        }
    }

    /// Puts every cursor at the top of its list, and the one of Branches on
    /// the checked-out branch.
    fn reset_cursors(&mut self) {
        self.cursors = Cursors::default();
        self.cursors.branches.row = branches::starting_row(&branches::rows(&self.snapshot));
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

    /// Dragging a border with the left button resizes the panels around it,
    /// a click inside a panel focuses it and picks the row under it, and the
    /// wheel scrolls the panel under the pointer.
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
        if let Some(diff) = &mut self.diff {
            match mouse.kind {
                MouseEventKind::Down(MouseButton::Left) if !diff.contains(at) => self.diff = None,
                MouseEventKind::ScrollDown => diff.scroll_by(WHEEL_STEP),
                MouseEventKind::ScrollUp => diff.scroll_by(-WHEEL_STEP),
                _ => {}
            }
            return;
        }

        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) if self.is_on_project_name(at) => {
                self.open_picker();
            }
            MouseEventKind::Down(MouseButton::Left) => {
                // Picking something with the mouse ends the typing; the
                // query stays for `n` and `N`.
                self.finish_typing();
                if let Some(side) = self.regions.button_at(at) {
                    self.toggle_column(side);
                    return;
                }
                // A border belongs to the panels on both sides: pressing on
                // it starts a drag and is never a click on either of them.
                self.dragging = layout::divider_at(&self.regions, at);
                if self.dragging.is_none() {
                    self.click(at);
                }
            }
            MouseEventKind::Drag(MouseButton::Left) => {
                if let Some(divider) = self.dragging {
                    self.sizes.drag(divider, at, self.screen);
                }
            }
            MouseEventKind::Up(MouseButton::Left) => self.dragging = None,
            MouseEventKind::ScrollDown => self.wheel(at, WHEEL_STEP),
            MouseEventKind::ScrollUp => self.wheel(at, -WHEEL_STEP),
            _ => {}
        }
        self.load_older_commits();
    }

    /// A click focuses the panel under it. On a graph row it selects that
    /// commit; on a list row it moves the cursor of that panel there.
    fn click(&mut self, at: Position) {
        let Some(panel) = self.regions.panel_at(at) else {
            return;
        };
        self.focus = panel;
        let rows = panels::rows_area(panel, self.regions.of(panel));
        if !rows.contains(at) {
            return;
        }
        let offset = usize::from(at.y - rows.y);
        let len = self.list_len(panel);

        if panel == Panel::Graph {
            let rows = Cursor {
                row: self.selected,
                scroll: self.scroll,
            };
            if let Some(row) = rows.row_at(offset, len) {
                self.selected = row;
            }
            return;
        }
        let Some(row) = self.cursors.of(panel).and_then(|c| c.row_at(offset, len)) else {
            return;
        };
        let is_heading = panel == Panel::Branches
            && branches::rows(&self.snapshot)
                .get(row)
                .is_some_and(branches::Row::is_heading);
        if is_heading {
            return;
        }
        if let Some(cursor) = self.cursors.of(panel) {
            cursor.row = row;
        }
        // A click on a folder or a file acts on it at once, the way `Enter`
        // does. On a branch or a version it only moves the cursor.
        if matches!(panel, Panel::Files | Panel::Explorer) {
            self.activate();
        }
    }

    /// The wheel moves the selected row while it is over the graph, and the
    /// view of the list while it is over a panel that has one.
    fn wheel(&mut self, at: Position, rows: isize) {
        let Some(panel) = self.regions.panel_at(at) else {
            return;
        };
        if panel == Panel::Graph {
            let last = self.snapshot.row_count().saturating_sub(1);
            self.selected = self.selected.saturating_add_signed(rows).min(last);
            return;
        }

        let (len, height) = (self.list_len(panel), self.list_height(panel));
        if let Some(cursor) = self.cursors.of(panel) {
            cursor.scroll_by(rows, len, height);
        }
        if panel == Panel::Branches {
            self.keep_cursor_on_a_branch(rows > 0);
        }
    }

    /// Loads the details of the selected row unless they are current: the
    /// files of its commit, or the uncommitted ones on the working tree row.
    pub fn refresh(&mut self) {
        if self.details().is_some() {
            return;
        }
        let (snapshot, row) = (&self.snapshot, self.selected);
        let details = if let Some(commit) = self.selected_commit() {
            Details::load(&self.repository, row, commit)
        } else if snapshot.working_row() == Some(row) {
            let head = snapshot.head.as_ref();
            Details::working(&self.repository, row, head, &snapshot.working)
        } else {
            // A repository with nothing to select.
            return;
        };
        self.details = Some(details);
        // Another row changed other files: its list starts at the top.
        self.cursors.files = Cursor::default();
        self.sync_tree();
    }

    /// Called with the current time whenever no input is waiting. It moves
    /// the clock commit ages are measured against and, every `IDLE_CHECK`,
    /// reads the repository again if it no longer matches what is shown.
    pub fn tick(&mut self, now: Instant) {
        self.tick_measured(now, Instant::now);
    }

    /// `tick`, reading from `clock` how long the check of the repository
    /// takes: once before it and once after. The time it takes decides when
    /// the next check is due.
    fn tick_measured(&mut self, now: Instant, mut clock: impl FnMut() -> Instant) {
        let (started, then) = *self.clock.get_or_insert((now, self.now));
        self.now = then + now.saturating_duration_since(started).as_secs() as i64;

        if self.next_check.is_some_and(|due| now < due) {
            return;
        }
        let begun = clock();
        let changed = self.has_changed();
        let took = clock().saturating_duration_since(begun);
        self.next_check = Some(now + pause_after(took));
        if changed {
            self.reload();
        }
    }

    /// True when the repository no longer matches what is shown. Whatever
    /// should bring a reload on its own is one more condition here. The
    /// working tree comes last: it is the one that starts `git` and walks
    /// the files.
    fn has_changed(&self) -> bool {
        let differs = || -> Result<bool, RepositoryError> {
            Ok(self.repository.head_commit()? != self.snapshot.head
                || self.repository.branches()? != self.snapshot.branches
                || self.repository.tags()? != self.snapshot.tags
                || self.repository.working_changes()? != self.snapshot.working)
        };
        // A repository that cannot be read right now, in the middle of a
        // rebase for one, is asked again on the next check.
        differs().unwrap_or(false)
    }

    /// Reads the repository again. If that fails, what was shown stays and
    /// the reason is noted on the bottom line of the graph.
    fn reload(&mut self) {
        self.reload_with(self.limit);
    }

    /// Reads the repository again, asking for up to `limit` commits.
    fn reload_with(&mut self, limit: usize) {
        match Snapshot::load(&self.repository, limit) {
            Ok(snapshot) => {
                self.limit = limit;
                self.notice = None;
                self.replace_snapshot(snapshot);
            }
            Err(error) => self.notice = Some(error.to_string()),
        }
    }

    /// True when the repository may hold commits older than the loaded ones:
    /// it returned as many as it was asked for.
    fn is_truncated(&self) -> bool {
        self.snapshot.commits.len() >= self.limit
    }

    /// Once the selection reaches the last loaded commit and older ones may
    /// exist, loads twice as many. The selection stays on its commit.
    fn load_older_commits(&mut self) {
        let last = self.snapshot.commits.len().checked_sub(1);
        let on_last_commit = last.is_some() && self.snapshot.commit_at(self.selected) == last;
        if on_last_commit && self.is_truncated() {
            self.reload_with(self.limit.saturating_mul(2));
        }
    }

    /// Shows `snapshot`, a newer reading of the same repository. The selected
    /// commit is kept by hash, whatever rows come and go above it, and the
    /// working tree stays selected while it has changes. When what was
    /// selected is gone, the checked-out commit is selected.
    fn replace_snapshot(&mut self, snapshot: Snapshot) {
        let on_working_tree = self.snapshot.working_row() == Some(self.selected);
        let kept = match self.selected_commit() {
            Some(commit) => snapshot
                .index_of(&commit.hash)
                .map(|position| snapshot.row_of(position)),
            None if on_working_tree => snapshot.working_row(),
            None => None,
        };
        let branch = match branches::rows(&self.snapshot).get(self.cursors.branches.row) {
            Some(branches::Row::Branch(branch)) => Some((branch.name.clone(), branch.kind)),
            _ => None,
        };
        // Loaded details may still be those of the row selected before.
        let shown = self.details();
        let details_are_current = shown.is_some();
        let files = self.cursors.files;
        let file = shown
            .and_then(|details| details.changes.get(files.row))
            .map(|change| change.path.clone());

        self.selected = kept.unwrap_or_else(|| checked_out(&snapshot));
        self.versions = snapshot.versions();
        self.snapshot = snapshot;
        if let Some(search) = &mut self.search {
            search.find(&self.snapshot);
        }
        let same_working_tree = on_working_tree && kept.is_some();
        match (&mut self.details, kept) {
            // A commit never changes, so the details of one that is still
            // selected only need its new row. The working tree does change.
            (Some(details), Some(row)) if details_are_current && !on_working_tree => {
                details.row = row;
            }
            _ => self.details = None,
        }

        let rows = branches::rows(&self.snapshot);
        let same_branch = branch.and_then(|(name, kind)| {
            rows.iter().position(
                |row| matches!(row, branches::Row::Branch(b) if b.name == name && b.kind == kind),
            )
        });
        match same_branch {
            Some(row) => self.cursors.branches.row = row,
            None => self.keep_cursor_on_a_branch(true),
        }
        self.refresh();
        if same_working_tree {
            // The same list, read again: the cursor stays on its file, or
            // where it was when that file is no longer listed.
            let changes = self.details().map(|details| &details.changes);
            let same_file =
                file.and_then(|path| changes?.iter().position(|change| change.path == path));
            self.cursors.files = Cursor {
                row: same_file.unwrap_or(files.row),
                ..files
            };
        }
    }

    /// Lists the tree of the loaded details again, for the room the Explorer
    /// has, and keeps the cursor on the entry it was on.
    fn sync_tree(&mut self) {
        let Some(details) = self
            .details
            .as_ref()
            .filter(|details| details.row == self.selected)
        else {
            return;
        };
        let room = usize::from(panels::rows_area(Panel::Explorer, self.regions.explorer).height);
        let under_cursor = self.tree.get(self.cursors.explorer.row).cloned();

        let untouched = Folds::default();
        let folds = self.folds.get(self.repository.root());
        self.tree = explorer::tree(&details.tree, room, folds.unwrap_or(&untouched));
        let same_entry = under_cursor.and_then(|before| {
            self.tree
                .iter()
                .position(|line| line.is_same_entry(&before))
        });
        if let Some(row) = same_entry {
            self.cursors.explorer.row = row;
        }
    }

    /// Keeps every cursor inside its list and inside the rows its panel
    /// draws, now that the panels have their sizes for this frame.
    fn fit_cursors(&mut self) {
        self.sync_tree();
        for panel in [
            Panel::Branches,
            Panel::Versions,
            Panel::Files,
            Panel::Explorer,
        ] {
            let (len, height) = (self.list_len(panel), self.list_height(panel));
            if let Some(cursor) = self.cursors.of(panel) {
                cursor.fit(len, height);
            }
        }
    }

    /// Draws and handles key presses until the user quits.
    pub fn run(&mut self, terminal: &mut DefaultTerminal) -> io::Result<()> {
        while self.running {
            terminal.draw(|frame| self.render(frame))?;

            // Wait for input, but no longer than until the next check of the
            // repository.
            if event::poll(IDLE_CHECK)? {
                match event::read()? {
                    Event::Key(key) if key.kind == KeyEventKind::Press => self.key(&key),
                    Event::Mouse(mouse) => self.mouse(mouse),
                    _ => {}
                }
            }
            // While a key is held down more presses are already waiting;
            // details are loaded once the selection settles.
            if !event::poll(Duration::ZERO)? {
                self.refresh();
                self.tick(Instant::now());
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

        // Keep the selected row inside the rows the graph can show.
        self.page = graph::visible_rows(regions.graph);
        if self.selected < self.scroll {
            self.scroll = self.selected;
        } else if self.page > 0 && self.selected >= self.scroll + self.page {
            self.scroll = self.selected + 1 - self.page;
        }
        self.fit_cursors();

        let focused = |panel: Panel| self.focus == panel;
        let snapshot = &self.snapshot;
        let cursors = self.cursors;
        let details = self.details();
        let commit = self.selected_label();
        let root = self.repository.root();
        let root_name = root.file_name().map_or_else(
            || root.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        let search_status = self
            .search
            .as_ref()
            .map_or_else(String::new, |search| search.status(self.selected));
        let view = graph::View {
            nodes: self.nodes,
            selected: self.selected,
            scroll: self.scroll,
            now: self.now,
            truncated: self.is_truncated(),
            notice: self.notice.as_deref(),
            buttons: [Side::Left, Side::Right].map(|side| graph::Button {
                area: regions.column_button(side),
                side,
                hidden: self.sizes.is_hidden(side),
            }),
            search: self.search.as_ref().map(|search| graph::SearchLine {
                query: search.query(),
                typing: search.is_typing(),
                status: &search_status,
            }),
        };

        panels::topbar::render(frame, regions.top_bar, root, snapshot.last_push(), &theme);
        if !self.sizes.is_hidden(Side::Left) {
            panels::status::render(
                frame,
                regions.status,
                focused(Panel::Status),
                snapshot,
                self.now,
                &theme,
            );
            branches::render(
                frame,
                regions.branches,
                focused(Panel::Branches),
                snapshot,
                &branches::rows(snapshot),
                cursors.branches,
                &theme,
            );
            versions::render(
                frame,
                regions.versions,
                focused(Panel::Versions),
                &self.versions,
                cursors.versions,
                self.now,
                &theme,
            );
            panels::files::render(
                frame,
                regions.files,
                focused(Panel::Files),
                details,
                commit,
                cursors.files,
                &theme,
            );
        }
        graph::render(
            frame,
            regions.graph,
            focused(Panel::Graph),
            snapshot,
            view,
            &theme,
        );
        panels::commands::render(frame, regions.commands, &theme);
        if !self.sizes.is_hidden(Side::Right) {
            explorer::render(
                frame,
                regions.explorer,
                focused(Panel::Explorer),
                &root_name,
                details,
                &self.tree,
                commit,
                cursors.explorer,
                self.icons,
                &theme,
            );
        }
        let keys = if self.diff.is_some() {
            Keys::Reading
        } else if self.is_typing() {
            Keys::Typing
        } else {
            Keys::Browsing {
                focus: self.focus,
                searching: self.search.is_some(),
            }
        };
        panels::keybar::render(frame, regions.key_bar, keys, &theme);

        if let Some(diff) = &mut self.diff {
            diff.render(frame, screen, &theme);
        }
        if let Some(picker) = &mut self.picker {
            picker.render(frame, screen, self.repository.root(), &theme);
        }
    }
}

/// How long after a check of the repository began the next one is due, when
/// that check took `took`. After a slow check the wait is counted from its
/// end.
fn pause_after(took: Duration) -> Duration {
    if took > SLOW_CHECK {
        took + took * BACK_OFF
    } else {
        IDLE_CHECK
    }
}

/// Row of the graph that lists the checked-out commit, or the first commit
/// when there is none or it was not loaded. Without commits it is the first
/// row, whatever that is.
fn checked_out(snapshot: &Snapshot) -> usize {
    let head = snapshot.head.as_ref();
    let position = head.and_then(|head| snapshot.index_of(head)).unwrap_or(0);
    snapshot
        .row_of(position)
        .min(snapshot.row_count().saturating_sub(1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::tui::layout::Side;
    use crate::app::testing::{
        FakeRepository, FakeWorkspace, commit, hash, local, sample_repository, tag,
    };
    use crate::domain::{Branch, ChangeKind, Commit, FileChange, Tag};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::{KeyCode, KeyModifiers};
    use ratatui::layout::Position;
    use ratatui::style::Color;
    use std::cell::Cell;
    use std::path::PathBuf;
    use std::rc::Rc;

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
        App::new(workspace(), repository(), NOW, Sizes::default()).unwrap()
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

    /// A machine whose only repository stops answering while `broken` is set.
    #[derive(Clone, Default)]
    struct Unreliable {
        broken: Rc<Cell<bool>>,
    }

    struct UnreliableRepository {
        inner: FakeRepository,
        broken: Rc<Cell<bool>>,
    }

    impl Unreliable {
        fn repository(&self) -> UnreliableRepository {
            UnreliableRepository {
                inner: repository(),
                broken: Rc::clone(&self.broken),
            }
        }
    }

    impl UnreliableRepository {
        fn read<T>(
            &self,
            read: impl FnOnce(&FakeRepository) -> Result<T, RepositoryError>,
        ) -> Result<T, RepositoryError> {
            if self.broken.get() {
                return Err(RepositoryError::new(
                    "could not read",
                    std::io::Error::other("disk gone"),
                ));
            }
            read(&self.inner)
        }
    }

    impl Repository for UnreliableRepository {
        fn root(&self) -> &std::path::Path {
            self.inner.root()
        }

        fn head_commit(&self) -> Result<Option<Hash>, RepositoryError> {
            self.read(Repository::head_commit)
        }

        fn commits(&self, limit: usize) -> Result<Vec<Commit>, RepositoryError> {
            self.read(|inner| inner.commits(limit))
        }

        fn branches(&self) -> Result<Vec<Branch>, RepositoryError> {
            self.read(Repository::branches)
        }

        fn tags(&self) -> Result<Vec<Tag>, RepositoryError> {
            self.read(Repository::tags)
        }

        fn changes(&self, commit: &Commit) -> Result<Vec<FileChange>, RepositoryError> {
            self.read(|inner| inner.changes(commit))
        }

        fn files(&self, commit: &Hash) -> Result<Vec<PathBuf>, RepositoryError> {
            self.read(|inner| inner.files(commit))
        }

        fn working_changes(&self) -> Result<Vec<FileChange>, RepositoryError> {
            self.read(Repository::working_changes)
        }

        fn diff(
            &self,
            commit: Option<&Commit>,
            path: &std::path::Path,
        ) -> Result<String, RepositoryError> {
            self.read(|inner| inner.diff(commit, path))
        }
    }

    impl Workspace for Unreliable {
        type Repository = UnreliableRepository;

        fn projects(&self) -> Vec<PathBuf> {
            Vec::new()
        }

        fn open(&self, _path: &std::path::Path) -> Result<UnreliableRepository, RepositoryError> {
            Ok(self.repository())
        }
    }

    fn left_click(app: &mut App<FakeWorkspace>, column: u16, row: u16) {
        app.mouse(mouse(MouseEventKind::Down(MouseButton::Left), column, row));
    }

    fn draw_sized<W: Workspace>(
        app: &mut App<W>,
        width: u16,
        height: u16,
    ) -> Terminal<TestBackend> {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| app.render(frame)).unwrap();
        terminal
    }

    fn draw<W: Workspace>(app: &mut App<W>) -> Terminal<TestBackend> {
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

    /// True when the row holding `text` is drawn as the cursor row.
    fn is_highlighted(terminal: &Terminal<TestBackend>, text: &str) -> bool {
        let at = find(terminal, text)
            .unwrap_or_else(|| panic!("{text:?} is not on screen:\n{}", rows(terminal).join("\n")));
        terminal.backend().buffer()[at].bg == Theme::default().selection
    }

    /// The same, for text that also appears outside the panel drawn in `area`.
    fn is_highlighted_in(terminal: &Terminal<TestBackend>, area: Rect, text: &str) -> bool {
        let buffer = terminal.backend().buffer();
        let row = (area.top()..area.bottom())
            .find(|y| {
                let line: String = (area.left()..area.right())
                    .map(|x| buffer[(x, *y)].symbol())
                    .collect();
                line.contains(text)
            })
            .unwrap_or_else(|| panic!("{text:?} is not in {area:?}"));
        buffer[(area.x + 1, row)].bg == Theme::default().selection
    }

    fn assert_hidden(terminal: &Terminal<TestBackend>, text: &str) {
        assert!(
            find(terminal, text).is_none(),
            "{text:?} should not be on screen:\n{}",
            rows(terminal).join("\n")
        );
    }

    fn app_of(repository: FakeRepository) -> App<FakeWorkspace> {
        App::new(FakeWorkspace::default(), repository, NOW, Sizes::default()).unwrap()
    }

    /// The sample repository with twenty more local branches, `topic-00` to
    /// `topic-19`, listed between the local and the remote ones.
    fn many_branches() -> FakeRepository {
        let mut repository = repository();
        let topics = (0..20).map(|number| local(&format!("topic-{number:02}"), "m0", false));
        repository.branches.splice(2..2, topics);
        repository
    }

    /// The sample repository with twenty more tags, `v1.00` to `v1.19`, on
    /// its oldest commit.
    fn many_tags() -> FakeRepository {
        let mut repository = repository();
        repository
            .tags
            .extend((0..20).map(|number| tag(&format!("v1.{number:02}"), "m0")));
        repository
    }

    /// The sample repository whose checked-out commit added `file-00.txt` to
    /// `file-59.txt` at the root.
    fn many_files() -> FakeRepository {
        let mut repository = repository();
        let paths: Vec<PathBuf> = (0..60)
            .map(|number| PathBuf::from(format!("file-{number:02}.txt")))
            .collect();
        let changes = paths
            .iter()
            .map(|path| FileChange {
                path: path.clone(),
                kind: ChangeKind::Added,
                added_lines: 1,
                deleted_lines: 0,
            })
            .collect();
        repository.files.insert(hash("d2"), paths);
        repository.changes.insert(hash("d2"), changes);
        repository
    }

    #[test]
    fn starts_on_the_checked_out_commit_with_the_graph_focused() {
        let mut repository = repository();
        repository.head = Some(hash("m2"));

        let app = App::new(FakeWorkspace::default(), repository, NOW, Sizes::default()).unwrap();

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
            modifiers: KeyModifiers::NONE,
        }
    }

    #[test]
    fn starts_with_the_sizes_it_is_given() {
        let sizes = Sizes {
            proportional: false,
            left: 40,
            right: 50,
            status: 4,
            branches: 8,
            versions: 5,
            commands: 9,
            hide_left: false,
            hide_right: false,
        };
        let mut app = App::new(workspace(), repository(), NOW, sizes).unwrap();

        draw(&mut app);
        let regions = app.regions();

        assert_eq!((regions.status.width, regions.explorer.width), (40, 50));
        let heights = [regions.status, regions.branches, regions.versions].map(|r| r.height);
        assert_eq!(heights, [4, 8, 5]);
        assert_eq!(regions.commands.height, 9);
        assert_eq!(app.sizes(), sizes);
    }

    #[test]
    fn reports_the_sizes_as_the_user_left_them() {
        let mut app = app();
        draw(&mut app);
        assert_eq!(app.sizes(), Sizes::default());
        let border = app.regions().graph.right() - 1;

        app.update(Action::Focus(Panel::Status));
        app.update(Action::Resize(layout::Resize::Taller));
        app.mouse(mouse(MouseEventKind::Down(MouseButton::Left), border, 10));
        app.mouse(mouse(
            MouseEventKind::Drag(MouseButton::Left),
            border - 6,
            10,
        ));

        let sizes = app.sizes();
        assert_eq!(sizes.status, Sizes::default().status + 1);
        assert!(!sizes.proportional, "a column set by hand stays put");
        assert_eq!(sizes.right, 140 - (border - 6));
        // Another session starts exactly where this one ended.
        let mut next = App::new(workspace(), repository(), NOW, sizes).unwrap();
        draw(&mut app);
        draw(&mut next);
        assert_eq!(next.regions(), app.regions());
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

    /// The glyph of the button that hides or shows the column on `side`.
    fn button(terminal: &Terminal<TestBackend>, regions: &Regions, side: Side) -> String {
        let area = regions.column_button(side);
        terminal.backend().buffer()[(area.x + 1, area.y)]
            .symbol()
            .to_owned()
    }

    #[test]
    fn left_bracket_hides_the_left_column_and_shows_it_again() {
        let mut app = app();
        draw(&mut app);
        let before = *app.regions();

        press(&mut app, KeyCode::Char('['));
        let terminal = draw(&mut app);

        for panel in [
            Panel::Status,
            Panel::Branches,
            Panel::Versions,
            Panel::Files,
        ] {
            assert_hidden(&terminal, &panel.title());
            assert!(app.regions().of(panel).is_empty());
        }
        assert_hidden(&terminal, "branch  develop");
        let graph = app.regions().graph;
        assert_eq!(graph.x, 0);
        assert_eq!(graph.width, before.status.width + before.graph.width);
        assert_eq!(find(&terminal, "[0] Graph").unwrap().y, graph.y);
        assert_eq!(app.regions().explorer, before.explorer);
        assert_shown(&terminal, "[5] Explorer");

        press(&mut app, KeyCode::Char('['));
        let terminal = draw(&mut app);
        assert_eq!(*app.regions(), before);
        assert_shown(&terminal, "branch  develop");
    }

    #[test]
    fn right_bracket_hides_the_right_column_and_shows_it_again() {
        let mut app = app();
        draw(&mut app);
        let before = *app.regions();

        press(&mut app, KeyCode::Char(']'));
        let terminal = draw(&mut app);

        assert_hidden(&terminal, "[5] Explorer");
        assert_hidden(&terminal, "1 changed · d2");
        assert!(app.regions().explorer.is_empty());
        let graph = app.regions().graph;
        assert_eq!(graph.right(), 140);
        assert_eq!(graph.width, before.graph.width + before.explorer.width);
        assert_eq!(app.regions().status, before.status);
        assert_shown(&terminal, "[1] Status");

        press(&mut app, KeyCode::Char(']'));
        draw(&mut app);
        assert_eq!(*app.regions(), before);
    }

    #[test]
    fn buttons_on_the_graph_border_hide_and_show_the_columns() {
        let mut app = app();
        let terminal = draw(&mut app);
        let before = *app.regions();
        assert_eq!(button(&terminal, &before, Side::Left), "«");
        assert_eq!(button(&terminal, &before, Side::Right), "»");
        // Each button is at the end of the border next to its column.
        let left = find(&terminal, "«").unwrap();
        let right = find(&terminal, "»").unwrap();
        assert_eq!((left.x, left.y), (before.graph.x + 2, before.graph.y));
        assert_eq!(
            (right.x, right.y),
            (before.graph.right() - 3, before.graph.y)
        );

        left_click(&mut app, left.x, left.y);
        let terminal = draw(&mut app);
        let regions = *app.regions();
        assert!(regions.status.is_empty());
        assert_eq!(regions.graph.x, 0);
        assert_eq!(button(&terminal, &regions, Side::Left), "»");
        assert_eq!(app.focus(), Panel::Graph, "a button is not a panel");

        left_click(&mut app, right.x, right.y);
        let terminal = draw(&mut app);
        let regions = *app.regions();
        assert!(regions.explorer.is_empty());
        assert_eq!(button(&terminal, &regions, Side::Right), "«");

        // The buttons moved with the borders of the graph.
        for side in [Side::Left, Side::Right] {
            let at = app.regions().column_button(side);
            left_click(&mut app, at.x, at.y);
        }
        draw(&mut app);
        assert_eq!(*app.regions(), before);
    }

    #[test]
    fn clicking_a_button_starts_no_drag_and_selects_nothing() {
        let mut app = app();
        draw(&mut app);
        let at = app.regions().column_button(Side::Right);

        app.mouse(mouse(MouseEventKind::Down(MouseButton::Left), at.x, at.y));
        app.mouse(mouse(MouseEventKind::Drag(MouseButton::Left), 60, 12));
        app.mouse(mouse(MouseEventKind::Up(MouseButton::Left), 60, 12));
        draw(&mut app);

        assert_eq!(app.regions().status.width, 41);
        assert_eq!(app.selected(), 0);
        assert!(app.sizes().proportional);
    }

    #[test]
    fn border_of_a_hidden_column_cannot_be_dragged() {
        let mut app = app();
        press(&mut app, KeyCode::Char('['));
        press(&mut app, KeyCode::Char(']'));
        draw(&mut app);
        let before = (*app.regions(), app.sizes());

        // Where the borders of the graph are now: the edges of the screen.
        for edge in [0, 139] {
            app.mouse(mouse(MouseEventKind::Down(MouseButton::Left), edge, 10));
            app.mouse(mouse(MouseEventKind::Drag(MouseButton::Left), 70, 10));
            app.mouse(mouse(MouseEventKind::Up(MouseButton::Left), 70, 10));
        }
        draw(&mut app);

        assert_eq!((*app.regions(), app.sizes()), before);
    }

    #[test]
    fn border_of_the_column_that_is_still_shown_can_be_dragged() {
        let mut app = app();
        press(&mut app, KeyCode::Char('['));
        draw(&mut app);
        let border = app.regions().graph.right() - 1;

        app.mouse(mouse(MouseEventKind::Down(MouseButton::Left), border, 10));
        app.mouse(mouse(
            MouseEventKind::Drag(MouseButton::Left),
            border - 10,
            10,
        ));
        draw(&mut app);

        assert_eq!(app.regions().explorer.x, border - 10);
        assert_eq!(app.regions().graph, Rect::new(0, 1, border - 10, 31));
    }

    #[test]
    fn focus_moves_to_the_graph_when_the_focused_panel_is_hidden() {
        let mut app = app();
        app.update(Action::Focus(Panel::Explorer));

        press(&mut app, KeyCode::Char('['));
        assert_eq!(app.focus(), Panel::Explorer, "its column is still shown");
        press(&mut app, KeyCode::Char(']'));
        assert_eq!(app.focus(), Panel::Graph);

        press(&mut app, KeyCode::Char('['));
        app.update(Action::Focus(Panel::Versions));
        press(&mut app, KeyCode::Char('['));
        assert_eq!(app.focus(), Panel::Graph);
        let terminal = draw(&mut app);
        let title = find(&terminal, "[0] Graph").unwrap();
        assert_eq!(
            terminal.backend().buffer()[title].fg,
            Theme::default().accent
        );
    }

    #[test]
    fn hidden_panel_cannot_take_the_focus() {
        let mut app = app();
        let status = find(&draw(&mut app), "branch  develop").unwrap();
        press(&mut app, KeyCode::Char('['));
        draw(&mut app);

        press(&mut app, KeyCode::Char('2'));
        assert_eq!(app.focus(), Panel::Graph);
        // Tab goes around the panels that are on screen.
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.focus(), Panel::Explorer);
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.focus(), Panel::Graph);
        press(&mut app, KeyCode::BackTab);
        assert_eq!(app.focus(), Panel::Explorer);

        // Where Status was, the graph is now.
        left_click(&mut app, status.x, status.y);
        assert_eq!(app.focus(), Panel::Graph);
    }

    #[test]
    fn hidden_columns_are_remembered_with_the_sizes() {
        let mut app = app();
        press(&mut app, KeyCode::Char(']'));
        draw(&mut app);
        let saved = app.sizes().to_text();
        assert!(
            saved.contains("hide_left=false\nhide_right=true\n"),
            "{saved}"
        );

        // Another session reads what this one saved.
        let mut next = App::new(workspace(), repository(), NOW, Sizes::from_text(&saved)).unwrap();
        let terminal = draw(&mut next);

        assert_eq!(next.regions(), app.regions());
        assert_hidden(&terminal, "[5] Explorer");
        press(&mut next, KeyCode::Char(']'));
        assert_shown(&draw(&mut next), "[5] Explorer");
    }

    #[test]
    fn resizing_with_a_column_hidden_changes_only_what_is_shown() {
        let mut app = app();
        draw(&mut app);
        let before = *app.regions();
        press(&mut app, KeyCode::Char(']'));

        app.update(Action::Resize(layout::Resize::Wider));
        app.update(Action::Focus(Panel::Status));
        app.update(Action::Resize(layout::Resize::Taller));
        press(&mut app, KeyCode::Char(']'));
        draw(&mut app);

        let after = app.regions();
        assert_eq!(after.status.width, before.status.width - 1);
        assert_eq!(after.status.height, before.status.height + 1);
        assert_eq!(after.explorer.width, before.explorer.width);
    }

    #[test]
    fn column_keys_wait_behind_the_list_of_projects_and_are_text_in_a_search() {
        let mut app = app();
        draw(&mut app);
        let before = *app.regions();

        app.update(Action::OpenProjects);
        press(&mut app, KeyCode::Char('['));
        let button = before.column_button(Side::Right);
        left_click(&mut app, button.x, button.y);
        assert!(!app.is_choosing_project(), "the click closed the list");
        type_text(&mut app, "/[]");
        let terminal = draw(&mut app);

        assert_eq!(*app.regions(), before);
        assert_shown(&terminal, "/[]");
    }

    #[test]
    fn key_bar_names_the_keys_that_hide_the_columns() {
        let bar = rows(&draw_sized(&mut app(), 264, 40)).pop().unwrap();

        assert!(bar.contains("[/] side columns"), "{bar}");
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
    fn movement_keys_move_the_cursor_of_the_focused_panel_and_not_the_commit() {
        let mut app = app();
        app.update(Action::Focus(Panel::Branches));
        assert!(is_highlighted(&draw(&mut app), "● * develop"));

        app.update(Action::SelectNext);
        assert!(is_highlighted(&draw(&mut app), "● main"));

        // The REMOTE heading is not a branch: the cursor steps over it.
        app.update(Action::SelectNext);
        let terminal = draw(&mut app);
        assert!(is_highlighted(&terminal, "● origin/develop"));
        assert!(!is_highlighted(&terminal, "REMOTE"));

        app.update(Action::SelectPrevious);
        assert!(is_highlighted(&draw(&mut app), "● main"));
        assert_eq!(app.selected(), 0);
    }

    #[test]
    fn status_has_nothing_to_move() {
        let mut app = app();
        app.update(Action::Focus(Panel::Status));

        app.update(Action::SelectNext);
        app.update(Action::PageDown);
        app.update(Action::SelectLast);

        assert_eq!(app.selected(), 0);
    }

    #[test]
    fn branches_scroll_to_keep_the_cursor_in_view() {
        let mut app = app_of(many_branches());
        app.update(Action::Focus(Panel::Branches));
        let terminal = draw(&mut app);
        assert_shown(&terminal, "● topic-00");
        assert_hidden(&terminal, "● origin/main");
        assert_hidden(&terminal, " more");

        app.update(Action::SelectLast);
        let terminal = draw(&mut app);
        assert!(is_highlighted(&terminal, "● origin/main"));
        assert_hidden(&terminal, "● * develop");

        app.update(Action::SelectFirst);
        let terminal = draw(&mut app);
        assert!(is_highlighted(&terminal, "● * develop"));
        assert_shown(&terminal, "LOCAL");
    }

    #[test]
    fn versions_scroll_to_keep_the_cursor_in_view() {
        let mut app = app_of(many_tags());
        app.update(Action::Focus(Panel::Versions));
        let terminal = draw(&mut app);
        assert!(is_highlighted(&terminal, "* unreleased"));
        assert_hidden(&terminal, " more");

        // The panel shows four rows: one page down is the fifth version row.
        app.update(Action::PageDown);
        let terminal = draw(&mut app);
        assert!(is_highlighted_in(
            &terminal,
            app.regions().versions,
            "v1.18"
        ));

        app.update(Action::SelectLast);
        let terminal = draw(&mut app);
        assert!(is_highlighted_in(
            &terminal,
            app.regions().versions,
            "v1.00"
        ));
        assert_hidden(&terminal, "* unreleased");
    }

    #[test]
    fn files_scroll_to_keep_the_cursor_in_view() {
        let mut app = app_of(many_files());
        app.update(Action::Focus(Panel::Files));
        let terminal = draw(&mut app);
        assert!(is_highlighted(&terminal, "A file-00.txt"));
        assert_hidden(&terminal, " more");

        app.update(Action::SelectLast);
        let terminal = draw(&mut app);
        assert!(is_highlighted(&terminal, "A file-59.txt"));
        assert_hidden(&terminal, "A file-00.txt");

        // Twelve rows fit: one page up from the last file.
        app.update(Action::PageUp);
        assert!(is_highlighted(&draw(&mut app), "A file-47.txt"));
    }

    #[test]
    fn explorer_scrolls_below_its_heading_to_keep_the_cursor_in_view() {
        let mut app = app_of(many_files());
        app.update(Action::Focus(Panel::Explorer));
        let terminal = draw(&mut app);
        assert!(is_highlighted(&terminal, "  file-00.txt"));
        assert_hidden(&terminal, " more");

        app.update(Action::SelectLast);
        let terminal = draw(&mut app);
        assert!(is_highlighted(&terminal, "  file-59.txt"));
        assert_hidden(&terminal, "  file-00.txt");
        assert_shown(&terminal, "60 changed · d2");
    }

    /// The bottom border of the panel drawn in `area`, as text.
    fn bottom_border(terminal: &Terminal<TestBackend>, area: Rect) -> String {
        rows(terminal)[usize::from(area.bottom() - 1)]
            .chars()
            .skip(usize::from(area.x))
            .take(usize::from(area.width))
            .collect()
    }

    #[test]
    fn list_that_overflows_shows_the_cursor_position_on_its_bottom_border() {
        let mut app = app_of(many_files());
        let terminal = draw(&mut app);
        let regions = *app.regions();
        assert!(bottom_border(&terminal, regions.files).ends_with("─ 1/60 ╯"));
        assert!(bottom_border(&terminal, regions.explorer).ends_with("─ 1/60 ╯"));

        app.update(Action::Focus(Panel::Files));
        app.update(Action::SelectNext);
        app.update(Action::SelectNext);
        let terminal = draw(&mut app);
        assert!(bottom_border(&terminal, regions.files).ends_with("─ 3/60 ╯"));
        assert!(bottom_border(&terminal, regions.explorer).ends_with("─ 1/60 ╯"));

        app.update(Action::Focus(Panel::Explorer));
        app.update(Action::SelectLast);
        let terminal = draw(&mut app);
        assert!(bottom_border(&terminal, regions.explorer).ends_with("─ 60/60 ╯"));
    }

    #[test]
    fn position_of_the_branches_counts_branches_and_not_their_headings() {
        let mut app = app_of(many_branches());
        app.update(Action::Focus(Panel::Branches));
        let terminal = draw(&mut app);
        let branches = app.regions().branches;
        assert!(is_highlighted(&terminal, "● * develop"));
        assert!(bottom_border(&terminal, branches).ends_with("─ 1/24 ╯"));

        // Twenty-two local branches, then the first remote one.
        app.update(Action::SelectLast);
        app.update(Action::SelectPrevious);
        let terminal = draw(&mut app);
        assert!(is_highlighted(&terminal, "● origin/develop"));
        assert!(bottom_border(&terminal, branches).ends_with("─ 23/24 ╯"));
    }

    #[test]
    fn position_of_the_versions_counts_every_row() {
        let mut app = app_of(many_tags());
        app.update(Action::Focus(Panel::Versions));
        app.update(Action::SelectNext);

        let terminal = draw(&mut app);

        let border = bottom_border(&terminal, app.regions().versions);
        assert!(border.ends_with("─ 2/23 ╯"), "{border}");
    }

    #[test]
    fn list_that_fits_shows_no_position() {
        let mut app = app();
        let terminal = draw(&mut app);
        let regions = *app.regions();

        for panel in Panel::ALL {
            let border = bottom_border(&terminal, regions.of(panel));
            assert!(!border.contains('/'), "{panel:?}: {border}");
        }
    }

    #[test]
    fn files_cursor_returns_to_the_top_for_another_commit() {
        let mut repository = many_files();
        repository
            .changes
            .insert(hash("d1"), repository.changes[&hash("d2")].clone());
        let mut app = app_of(repository);
        app.update(Action::Focus(Panel::Files));
        app.update(Action::SelectLast);

        app.update(Action::Focus(Panel::Graph));
        app.update(Action::SelectNext);
        app.refresh();
        app.update(Action::Focus(Panel::Files));

        assert!(is_highlighted(&draw(&mut app), "A file-00.txt"));
    }

    #[test]
    fn cursor_shows_only_in_the_focused_panel_and_the_current_rows_stay_marked() {
        let mut app = app();
        let terminal = draw(&mut app);
        assert!(is_highlighted(&terminal, "● * develop"));
        assert!(is_highlighted(&terminal, "* unreleased"));
        assert!(!is_highlighted(&terminal, "M lane.rs"));
        assert!(!is_highlighted(&terminal, "▸ docs/"));

        app.update(Action::Focus(Panel::Files));
        assert!(is_highlighted(&draw(&mut app), "M lane.rs"));

        // A cursor left on another branch does not pass for the current one.
        app.update(Action::Focus(Panel::Branches));
        app.update(Action::SelectNext);
        app.update(Action::Focus(Panel::Graph));
        let terminal = draw(&mut app);
        assert!(is_highlighted(&terminal, "● * develop"));
        assert!(!is_highlighted(&terminal, "● main"));
    }

    #[test]
    fn wheel_scrolls_the_panel_under_the_pointer() {
        let mut app = app_of(many_branches());
        let terminal = draw(&mut app);
        let branches = find(&terminal, "● topic-00").unwrap();
        let status = find(&terminal, "branch  develop").unwrap();

        app.mouse(mouse(MouseEventKind::ScrollDown, branches.x, branches.y));
        assert_hidden(&terminal, "● topic-09");
        let terminal = draw(&mut app);
        assert_hidden(&terminal, "● * develop");
        assert_shown(&terminal, "● topic-09");
        assert_eq!(app.selected(), 0);
        assert_eq!(app.focus(), Panel::Graph);

        app.mouse(mouse(MouseEventKind::ScrollUp, branches.x, branches.y));
        assert_shown(&draw(&mut app), "● * develop");

        app.mouse(mouse(MouseEventKind::ScrollDown, status.x, status.y));
        assert_eq!(app.selected(), 0, "Status has nothing to scroll");
    }

    #[test]
    fn clicking_inside_a_panel_focuses_it() {
        let mut app = app();
        let terminal = draw(&mut app);

        // In Files changed the click goes below its only file, which a
        // click would open: two rows under the title on its border.
        for (text, below, panel) in [
            ("branch  develop", 0, Panel::Status),
            ("REMOTE", 0, Panel::Branches),
            ("+2 since v0.2.0", 0, Panel::Versions),
            ("[4] Files", 2, Panel::Files),
            ("MESSAGE", 0, Panel::Graph),
            ("1 changed · d2", 0, Panel::Explorer),
        ] {
            let at = find(&terminal, text).unwrap();
            left_click(&mut app, at.x, at.y + below);
            assert_eq!(app.focus(), panel, "{text}");
        }
        assert!(!app.is_showing_diff());

        // The Commands menu and the bars are not panels.
        let commands = find(&terminal, "checkout").unwrap();
        left_click(&mut app, commands.x, commands.y);
        left_click(&mut app, 100, 39);
        assert_eq!(app.focus(), Panel::Explorer);
    }

    #[test]
    fn clicking_a_graph_row_selects_that_commit() {
        let mut app = app();
        app.update(Action::Focus(Panel::Files));
        let row = find(&draw(&mut app), "commit m2").unwrap();

        left_click(&mut app, row.x, row.y);

        assert_eq!(app.selected(), 2);
        assert_eq!(app.focus(), Panel::Graph);

        // The headings and the position line are not commits.
        let terminal = draw(&mut app);
        for text in ["MESSAGE", "3 of 5"] {
            let at = find(&terminal, text).unwrap();
            left_click(&mut app, at.x, at.y);
            assert_eq!(app.selected(), 2, "{text}");
        }
    }

    #[test]
    fn clicking_a_list_row_moves_the_cursor_of_that_panel_there() {
        let mut app = app();
        let terminal = draw(&mut app);

        let branch = find(&terminal, "● origin/main").unwrap();
        left_click(&mut app, branch.x, branch.y);
        assert_eq!(app.focus(), Panel::Branches);
        assert!(is_highlighted(&draw(&mut app), "● origin/main"));

        // A heading is not a branch: the cursor stays where it was.
        let heading = find(&terminal, "LOCAL").unwrap();
        left_click(&mut app, heading.x, heading.y);
        assert!(is_highlighted(&draw(&mut app), "● origin/main"));

        let version = find(&terminal, "m1 · 2h").unwrap();
        left_click(&mut app, version.x, version.y);
        assert_eq!(app.focus(), Panel::Versions);
        let drawn = draw(&mut app);
        assert!(is_highlighted_in(&drawn, app.regions().versions, "v0.1.0"));

        let file = find(&terminal, "│   main.rs").unwrap();
        left_click(&mut app, file.x, file.y);
        assert_eq!(app.focus(), Panel::Explorer);
        assert!(is_highlighted(&draw(&mut app), "│   main.rs"));
        assert_eq!(app.selected(), 0);
    }

    #[test]
    fn clicking_a_scrolled_list_counts_the_rows_from_the_top_of_the_view() {
        let mut app = app_of(many_files());
        app.update(Action::Focus(Panel::Files));
        app.update(Action::SelectLast);
        let row = find(&draw(&mut app), "A file-50.txt").unwrap();

        left_click(&mut app, row.x, row.y);

        assert!(is_highlighted(&draw(&mut app), "A file-50.txt"));
    }

    #[test]
    fn pressing_on_a_border_drags_it_and_focuses_nothing() {
        let mut app = app();
        draw(&mut app);
        let border = app.regions().graph.right() - 1;

        left_click(&mut app, border, 10);
        // The far side of the same border belongs to the Explorer.
        left_click(&mut app, border + 1, 10);

        assert_eq!(app.focus(), Panel::Graph);
        assert_eq!(app.selected(), 0);
    }

    #[test]
    fn enter_on_a_branch_selects_its_commit_in_the_graph() {
        let mut repository = repository();
        // A branch whose commit is older than what was loaded.
        repository.branches.insert(2, local("old", "gone", false));
        let mut app = app_of(repository);
        app.update(Action::Focus(Panel::Branches));

        app.update(Action::SelectNext);
        app.update(Action::Confirm);
        assert_eq!(app.selected(), 2, "main is on m2");
        assert_eq!(app.focus(), Panel::Branches);

        app.update(Action::SelectNext);
        app.update(Action::Confirm);
        assert_eq!(app.selected(), 2, "the commit of `old` is not loaded");
        assert_shown(&draw(&mut app), "3 of 5");
    }

    #[test]
    fn enter_on_a_version_selects_its_commit_in_the_graph() {
        let mut app = app();
        app.update(Action::Focus(Panel::Versions));

        app.update(Action::SelectLast);
        app.update(Action::Confirm);
        assert_eq!(app.selected(), 3, "v0.1.0 is on m1");

        // The first row is where the checked-out commit stands.
        app.update(Action::SelectFirst);
        app.update(Action::Confirm);
        assert_eq!(app.selected(), 0);
    }

    #[test]
    fn enter_on_an_unchanged_file_does_nothing() {
        let mut app = app();

        app.update(Action::Focus(Panel::Explorer));
        app.update(Action::SelectLast);
        app.update(Action::Confirm);
        let terminal = draw(&mut app);

        assert!(!app.is_showing_diff());
        assert!(is_highlighted(&terminal, "  README.md"));
        assert_eq!(app.selected(), 0);
        assert!(app.is_running());
        assert_shown(&terminal, "[4] Files changed · d2");
    }

    const LANE_DIFF: &str = "\
diff --git a/src/graph/lane.rs b/src/graph/lane.rs
index 1111111..2222222 100644
--- a/src/graph/lane.rs
+++ b/src/graph/lane.rs
@@ -1,4 +1,5 @@
 pub struct Lane(pub usize);
-// old note
+// new note
+// second note
 
@@ -10,2 +11,2 @@ impl Lane {
-    fn old() {}
+    fn new() {}
";

    /// The sample repository with the diff of the file `d2` changed.
    fn with_diff() -> FakeRepository {
        let mut repository = repository();
        let file = PathBuf::from("src/graph/lane.rs");
        repository
            .diffs
            .insert((Some(hash("d2")), file), LANE_DIFF.to_owned());
        repository
    }

    /// The colors of the first cell of `text` on screen.
    fn colors(terminal: &Terminal<TestBackend>, text: &str) -> (Color, Color) {
        let at = find(terminal, text)
            .unwrap_or_else(|| panic!("{text:?} is not on screen:\n{}", rows(terminal).join("\n")));
        let cell = &terminal.backend().buffer()[at];
        (cell.fg, cell.bg)
    }

    #[test]
    fn enter_on_a_changed_file_opens_its_diff() {
        let mut app = app_of(with_diff());
        app.update(Action::Focus(Panel::Files));
        assert!(!app.is_showing_diff());

        app.update(Action::Confirm);
        let terminal = draw(&mut app);

        assert!(app.is_showing_diff());
        assert_shown(&terminal, " src/graph/lane.rs · d2 ");
        for line in [
            "diff --git a/src/graph/lane.rs b/src/graph/lane.rs",
            "@@ -1,4 +1,5 @@",
            " pub struct Lane(pub usize);",
            "-// old note",
            "+// new note",
            "@@ -10,2 +11,2 @@ impl Lane {",
            "+    fn new() {}",
        ] {
            assert_shown(&terminal, line);
        }
        // The lines keep the order of the diff.
        let removed = find(&terminal, "-// old note").unwrap();
        let added = find(&terminal, "+// new note").unwrap();
        assert_eq!((removed.x, removed.y + 1), (added.x, added.y));
    }

    #[test]
    fn diff_colors_added_and_removed_lines_and_highlights_hunk_headers() {
        let mut app = app_of(with_diff());
        app.update(Action::Focus(Panel::Files));
        app.update(Action::Confirm);
        let terminal = draw(&mut app);
        let theme = Theme::default();

        assert_eq!(colors(&terminal, "+// new note").0, theme.added);
        assert_eq!(colors(&terminal, "+    fn new() {}").0, theme.added);
        assert_eq!(colors(&terminal, "-// old note").0, theme.deleted);
        assert_eq!(
            colors(&terminal, "@@ -1,4 +1,5 @@"),
            (theme.accent, theme.selection)
        );
        assert_eq!(
            colors(&terminal, "@@ -10,2 +11,2 @@"),
            (theme.accent, theme.selection)
        );
        // The names of the two files are not removed and added lines.
        assert_eq!(colors(&terminal, "--- a/src/graph/lane.rs").0, theme.dim);
        assert_eq!(colors(&terminal, "+++ b/src/graph/lane.rs").0, theme.dim);
        assert_eq!(
            colors(&terminal, " pub struct Lane(pub usize);"),
            (theme.text, theme.background)
        );
    }

    #[test]
    fn enter_or_a_click_on_a_changed_file_opens_its_diff_from_either_panel() {
        type Open = fn(&mut App<FakeWorkspace>);
        let ways: [Open; 3] = [
            |app| {
                // `docs/`, `src/`, `graph/`, then the file.
                app.update(Action::Focus(Panel::Explorer));
                for _ in 0..3 {
                    app.update(Action::SelectNext);
                }
                app.update(Action::Confirm);
            },
            |app| {
                let file = find(&draw(app), "│ │   lane.rs").unwrap();
                left_click(app, file.x, file.y);
            },
            |app| {
                let file = find(&draw(app), "M lane.rs").unwrap();
                left_click(app, file.x, file.y);
            },
        ];

        for open in ways {
            let mut app = app_of(with_diff());
            open(&mut app);
            let terminal = draw(&mut app);

            assert!(app.is_showing_diff());
            assert_shown(&terminal, " src/graph/lane.rs · d2 ");
            assert_shown(&terminal, "+// second note");
        }
    }

    #[test]
    fn diff_on_the_wip_row_compares_the_working_tree_with_head() {
        let mut repository = dirty();
        let file = PathBuf::from("README.md");
        repository.diffs.insert(
            (None, file.clone()),
            "@@ -1 +1 @@\n-# gitfork\n+# gitfork, uncommitted\n".to_owned(),
        );
        repository.diffs.insert(
            (Some(hash("d2")), file),
            "@@ -1 +1 @@\n+# as committed in d2\n".to_owned(),
        );
        let mut app = app_of(repository);
        app.update(Action::SelectFirst);
        app.refresh();

        app.update(Action::Focus(Panel::Files));
        app.update(Action::Confirm);
        let terminal = draw(&mut app);

        assert_shown(&terminal, " README.md · WIP ");
        assert_shown(&terminal, "+# gitfork, uncommitted");
        assert_hidden(&terminal, "as committed in d2");
    }

    /// The sample repository whose changed file has a diff of a hundred
    /// lines, `line 001` to `line 100`, under one hunk header.
    fn long_diff() -> FakeRepository {
        let mut repository = repository();
        let lines: String = (1..=100).map(|line| format!("+line {line:03}\n")).collect();
        repository.diffs.insert(
            (Some(hash("d2")), PathBuf::from("src/graph/lane.rs")),
            format!("@@ -0,0 +1,100 @@\n{lines}"),
        );
        repository
    }

    #[test]
    fn diff_scrolls_with_the_movement_keys() {
        let mut app = app_of(long_diff());
        app.update(Action::Focus(Panel::Files));
        app.update(Action::Confirm);
        // A screen of 40 rows leaves the modal 34 lines.
        let terminal = draw(&mut app);
        assert_shown(&terminal, "@@ -0,0 +1,100 @@");
        assert_shown(&terminal, "+line 033");
        assert_hidden(&terminal, "+line 034");
        assert_shown(&terminal, " 34/101 ");

        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Down);
        let terminal = draw(&mut app);
        assert_hidden(&terminal, "+line 001");
        assert_shown(&terminal, "+line 002");
        assert_shown(&terminal, "+line 035");

        press(&mut app, KeyCode::Char('k'));
        assert_shown(&draw(&mut app), "+line 001");
        press(&mut app, KeyCode::PageDown);
        let terminal = draw(&mut app);
        assert_hidden(&terminal, "+line 034");
        assert_shown(&terminal, "+line 035");
        assert_shown(&terminal, "+line 068");
        app.key(&KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
        assert_shown(&draw(&mut app), "+line 001");

        press(&mut app, KeyCode::Char('G'));
        let terminal = draw(&mut app);
        assert_shown(&terminal, "+line 100");
        assert_shown(&terminal, "+line 067");
        assert_hidden(&terminal, "+line 066");
        assert_shown(&terminal, " 101/101 ");
        press(&mut app, KeyCode::Char('j'));
        assert_shown(&draw(&mut app), "+line 067");

        press(&mut app, KeyCode::Char('g'));
        assert_shown(&draw(&mut app), "@@ -0,0 +1,100 @@");
        // Nothing behind the diff moved.
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.selected(), 0);
        assert!(is_highlighted(&draw(&mut app), "M lane.rs"));
    }

    #[test]
    fn diff_scrolls_with_the_wheel() {
        let mut app = app_of(long_diff());
        app.update(Action::Focus(Panel::Files));
        app.update(Action::Confirm);
        draw(&mut app);

        app.mouse(mouse(MouseEventKind::ScrollDown, 70, 20));
        let terminal = draw(&mut app);
        assert_hidden(&terminal, "+line 002");
        assert_shown(&terminal, "+line 003");
        app.mouse(mouse(MouseEventKind::ScrollUp, 70, 20));
        assert_shown(&draw(&mut app), "+line 001");
        assert_eq!(app.selected(), 0);
    }

    #[test]
    fn escape_or_q_closes_the_diff_and_keeps_gitfork_running() {
        for close in [KeyCode::Esc, KeyCode::Char('q')] {
            let mut app = app_of(with_diff());
            app.update(Action::Focus(Panel::Files));
            app.update(Action::Confirm);

            press(&mut app, close);
            let terminal = draw(&mut app);

            assert!(!app.is_showing_diff());
            assert!(app.is_running());
            assert_hidden(&terminal, "+// new note");
            assert_eq!(app.focus(), Panel::Files);
        }

        // With nothing open, `q` quits as before.
        let mut app = app();
        press(&mut app, KeyCode::Char('q'));
        assert!(!app.is_running());
    }

    #[test]
    fn diff_takes_every_key_while_it_is_open() {
        let mut app = app_of(with_diff());
        commit_elsewhere(&mut app.repository);
        app.update(Action::Focus(Panel::Files));
        draw(&mut app);
        let before = (*app.regions(), app.sizes());
        app.update(Action::Confirm);

        for key in ['o', '/', 'x', '[', ']', '2', '>', '+', 'n', ' ', 'l'] {
            press(&mut app, KeyCode::Char(key));
        }
        for key in [KeyCode::Tab, KeyCode::Enter, KeyCode::F(5), KeyCode::Right] {
            press(&mut app, key);
        }
        draw(&mut app);

        assert!(app.is_showing_diff());
        assert!(!app.is_choosing_project());
        assert!(!app.is_typing());
        assert_eq!(app.focus(), Panel::Files);
        assert_eq!((*app.regions(), app.sizes()), before);
        press(&mut app, KeyCode::Esc);
        let terminal = draw(&mut app);
        assert_hidden(&terminal, "commit d3");
        assert_hidden(&terminal, "/x");
    }

    #[test]
    fn diff_takes_every_click_while_it_is_open() {
        // A diff long enough for the modal to cover the panels.
        let mut app = app_of(long_diff());
        let terminal = draw(&mut app);
        let commit = find(&terminal, "commit m2").unwrap();
        let border = app.regions().graph.right() - 1;
        let before = *app.regions();
        let file = find(&terminal, "M lane.rs").unwrap();
        left_click(&mut app, file.x, file.y);
        draw(&mut app);

        // Inside the modal: nothing behind it is clicked or dragged.
        left_click(&mut app, commit.x, commit.y);
        app.mouse(mouse(MouseEventKind::Down(MouseButton::Left), border, 10));
        app.mouse(mouse(MouseEventKind::Drag(MouseButton::Left), 70, 10));
        app.mouse(mouse(MouseEventKind::Up(MouseButton::Left), 70, 10));
        draw(&mut app);
        assert!(app.is_showing_diff());
        assert_eq!(app.selected(), 0);
        assert_eq!(app.focus(), Panel::Files);
        assert_eq!(*app.regions(), before);

        // Outside it, on the top bar: the click only closes the diff.
        let path = find(&terminal, "/work/gitfork").unwrap();
        left_click(&mut app, path.x, path.y);
        assert!(!app.is_showing_diff());
        assert!(!app.is_choosing_project());
        assert_shown(&draw(&mut app), "[4] Files changed · d2");
    }

    #[test]
    fn empty_diff_says_so() {
        // The repository has no diff to give for the file.
        let mut app = app();
        app.update(Action::Focus(Panel::Files));

        app.update(Action::Confirm);
        let terminal = draw(&mut app);

        assert!(app.is_showing_diff());
        assert_shown(&terminal, " src/graph/lane.rs · d2 ");
        assert_shown(&terminal, "no differences to show");
        assert_hidden(&terminal, "/1 ");
    }

    #[test]
    fn diff_that_cannot_be_read_shows_the_reason_in_the_modal() {
        let workspace = Unreliable::default();
        let repository = workspace.repository();
        let mut app = App::new(workspace.clone(), repository, NOW, Sizes::default()).unwrap();
        app.update(Action::Focus(Panel::Files));

        workspace.broken.set(true);
        app.update(Action::Confirm);
        let terminal = draw(&mut app);

        assert!(app.is_showing_diff());
        assert_shown(&terminal, " src/graph/lane.rs · d2 ");
        let reason = "could not read: disk gone";
        assert_eq!(colors(&terminal, reason).0, Theme::default().deleted);
        // It is the modal that says it, not the bottom line of the graph.
        let graph = app.regions().graph;
        assert!(find(&terminal, reason).unwrap().y < graph.bottom() - 2);
        press(&mut app, KeyCode::Esc);
        assert_hidden(&draw(&mut app), reason);
    }

    #[test]
    fn diff_stays_open_when_the_repository_is_read_again() {
        let mut app = app_of(with_diff());
        app.update(Action::Focus(Panel::Files));
        app.update(Action::Confirm);
        let start = Instant::now();
        app.tick(start);
        commit_elsewhere(&mut app.repository);

        app.tick(start + IDLE_CHECK);
        let terminal = draw(&mut app);

        assert!(app.is_showing_diff());
        assert_shown(&terminal, "+// new note");
        press(&mut app, KeyCode::Esc);
        assert_shown(&draw(&mut app), "commit d3");
    }

    #[test]
    fn key_bar_shows_the_keys_of_the_diff_while_it_is_open() {
        let mut app = app_of(with_diff());
        app.update(Action::Focus(Panel::Files));
        let files = rows(&draw(&mut app)).pop().unwrap();
        assert!(files.starts_with(" enter diff   j/k move"), "{files}");

        app.update(Action::Confirm);
        let bar = rows(&draw(&mut app)).pop().unwrap();

        assert!(
            bar.starts_with(" j/k scroll   g/G first/last   ctrl+d/u page   esc close"),
            "{bar}"
        );
        assert!(!bar.contains("q quit"), "q closes the diff: {bar}");
    }

    #[test]
    fn enter_does_nothing_in_an_empty_repository() {
        let mut app = app_of(FakeRepository::default());

        for panel in Panel::ALL {
            app.update(Action::Focus(panel));
            app.update(Action::SelectNext);
            app.update(Action::SelectLast);
            app.update(Action::PageUp);
            app.update(Action::Confirm);
        }
        left_click(&mut app, 10, 10);
        app.mouse(mouse(MouseEventKind::ScrollDown, 10, 10));

        assert_eq!(app.selected(), 0);
        assert_shown(&draw(&mut app), "no branches yet");
    }

    #[test]
    fn clicks_and_the_wheel_stay_on_the_list_of_projects_while_it_is_open() {
        let mut app = app();
        let explorer = find(&draw(&mut app), "│   main.rs").unwrap();
        app.update(Action::OpenProjects);
        draw(&mut app);

        app.mouse(mouse(MouseEventKind::ScrollDown, explorer.x, explorer.y));
        left_click(&mut app, explorer.x, explorer.y);

        assert!(!app.is_choosing_project(), "a click outside closes it");
        assert_eq!(app.focus(), Panel::Graph);
        assert_eq!(app.selected(), 0);
        app.update(Action::Focus(Panel::Explorer));
        assert!(is_highlighted(&draw(&mut app), "▸ docs/"));
    }

    /// The sample repository with the same files at `d1` as at `d2`, where
    /// `d1` changed none of them.
    fn same_tree_in_two_commits() -> FakeRepository {
        let mut repository = repository();
        repository
            .files
            .insert(hash("d1"), repository.files[&hash("d2")].clone());
        repository
    }

    /// Selects the commit at `position` and loads its details, leaving the
    /// focus where it was.
    fn go_to_commit(app: &mut App<FakeWorkspace>, position: usize) {
        let focus = app.focus();
        app.update(Action::Focus(Panel::Graph));
        app.update(Action::SelectFirst);
        for _ in 0..position {
            app.update(Action::SelectNext);
        }
        app.refresh();
        app.update(Action::Focus(focus));
    }

    #[test]
    fn enter_and_space_toggle_the_folder_under_the_cursor() {
        let mut app = app();
        app.update(Action::Focus(Panel::Explorer));
        assert_hidden(&draw(&mut app), "guide.md");

        app.update(Action::Confirm);
        let terminal = draw(&mut app);
        assert_shown(&terminal, "▾ docs/");
        assert_shown(&terminal, "│   guide.md");
        assert!(is_highlighted(&terminal, "▾ docs/"));

        app.update(Action::ToggleFolder);
        let terminal = draw(&mut app);
        assert_shown(&terminal, "▸ docs/");
        assert_hidden(&terminal, "guide.md");

        app.update(Action::ToggleFolder);
        assert_shown(&draw(&mut app), "│   guide.md");
    }

    #[test]
    fn l_opens_and_h_closes_the_folder_under_the_cursor() {
        let mut app = app();
        app.update(Action::Focus(Panel::Explorer));

        app.update(Action::OpenFolder);
        app.update(Action::OpenFolder);
        assert_shown(&draw(&mut app), "│   guide.md");

        app.update(Action::CloseFolder);
        app.update(Action::CloseFolder);
        assert_hidden(&draw(&mut app), "guide.md");

        // `src/` opened by itself because it holds the change; closing it by
        // hand hides the change and keeps the count on the folder.
        app.update(Action::SelectNext);
        app.update(Action::CloseFolder);
        let terminal = draw(&mut app);
        assert_shown(&terminal, "▸ src/");
        assert_hidden(&terminal, "lane.rs  ");
        assert!(is_highlighted(&terminal, "▸ src/"));
    }

    #[test]
    fn folder_keys_do_nothing_on_a_file_or_outside_the_explorer() {
        let mut app = app();
        let before = rows(&draw(&mut app));

        for panel in [Panel::Graph, Panel::Files, Panel::Branches] {
            app.update(Action::Focus(panel));
            app.update(Action::OpenFolder);
            app.update(Action::CloseFolder);
            app.update(Action::ToggleFolder);
        }
        app.update(Action::Focus(Panel::Graph));
        assert_eq!(rows(&draw(&mut app)), before);

        app.update(Action::Focus(Panel::Explorer));
        app.update(Action::SelectLast);
        app.update(Action::ToggleFolder);
        app.update(Action::CloseFolder);
        let terminal = draw(&mut app);
        assert!(is_highlighted(&terminal, "  README.md"));
        assert_shown(&terminal, "│ │   lane.rs");
    }

    #[test]
    fn clicking_a_folder_toggles_it() {
        let mut app = app();
        let folder = find(&draw(&mut app), "▸ docs/").unwrap();

        left_click(&mut app, folder.x, folder.y);
        let terminal = draw(&mut app);
        assert_eq!(app.focus(), Panel::Explorer);
        assert_shown(&terminal, "│   guide.md");

        let file = find(&terminal, "guide.md").unwrap();
        left_click(&mut app, file.x, file.y);
        let terminal = draw(&mut app);
        assert!(is_highlighted(&terminal, "│   guide.md"));
        assert_shown(&terminal, "▾ docs/");

        left_click(&mut app, folder.x, folder.y);
        assert_hidden(&draw(&mut app), "guide.md");
    }

    #[test]
    fn folders_set_by_hand_survive_moving_to_another_commit() {
        let mut app = app_of(same_tree_in_two_commits());
        app.update(Action::Focus(Panel::Explorer));
        app.update(Action::OpenFolder);
        // Past the file that `docs/` now lists, down to `src/`.
        app.update(Action::SelectNext);
        app.update(Action::SelectNext);
        app.update(Action::CloseFolder);

        go_to_commit(&mut app, 1);
        let terminal = draw(&mut app);
        assert_shown(&terminal, "0 changed · d1");
        assert_shown(&terminal, "│   guide.md");
        assert_shown(&terminal, "▸ src/");

        go_to_commit(&mut app, 0);
        let terminal = draw(&mut app);
        assert_shown(&terminal, "│   guide.md");
        assert_shown(&terminal, "▸ src/");
        assert_hidden(&terminal, "lane.rs  ");
    }

    #[test]
    fn folders_set_by_hand_belong_to_their_project() {
        let mut app = app();
        app.update(Action::Focus(Panel::Explorer));
        app.update(Action::OpenFolder);

        for _ in 0..2 {
            app.update(Action::OpenProjects);
            app.update(Action::SelectNext);
            app.update(Action::SelectFirst);
            if app.picker.as_ref().and_then(Picker::selected) == Some(app.repository.root()) {
                app.update(Action::SelectNext);
            }
            app.update(Action::Confirm);
        }

        let terminal = draw(&mut app);
        assert_shown(&terminal, "/work/gitfork");
        assert_shown(&terminal, "│   guide.md");
    }

    #[test]
    fn explorer_cursor_stays_on_its_entry_when_the_tree_changes_around_it() {
        let mut app = app_of(same_tree_in_two_commits());
        app.update(Action::Focus(Panel::Explorer));
        app.update(Action::SelectLast);
        assert!(is_highlighted(&draw(&mut app), "  README.md"));

        // `d1` changed nothing, so `src/` closes and the file moves up.
        go_to_commit(&mut app, 1);
        let terminal = draw(&mut app);

        assert_shown(&terminal, "▸ src/");
        assert!(is_highlighted(&terminal, "  README.md"));
    }

    #[test]
    fn folder_opened_by_hand_lists_every_file_while_the_tree_folds_the_rest() {
        let mut repository = repository();
        let mut files: Vec<PathBuf> = (0..50)
            .map(|number| PathBuf::from(format!("lib/f{number:02}.rs")))
            .collect();
        files.extend(["src/a.rs", "src/b.rs", "src/graph/lane.rs"].map(PathBuf::from));
        repository.files.insert(hash("d2"), files);
        let mut app = app_of(repository);
        app.update(Action::Focus(Panel::Explorer));
        let terminal = draw(&mut app);
        assert_shown(&terminal, "▸ lib/");
        assert_shown(&terminal, "│   b.rs");

        // Fifty more rows do not fit, so the tree folds the unchanged files
        // of `src/`, but not those of the folder opened by hand.
        app.update(Action::OpenFolder);
        let terminal = draw(&mut app);
        assert!(is_highlighted(&terminal, "▾ lib/"));
        assert_shown(&terminal, "│   f00.rs");
        assert_hidden(&terminal, " unchanged file");

        app.update(Action::SelectLast);
        let terminal = draw(&mut app);
        assert_shown(&terminal, "│   f49.rs");
        assert_shown(&terminal, "  · 2 unchanged");
        assert_hidden(&terminal, "b.rs");
    }

    /// The sample repository with sixty more files at the root and forty in
    /// `src/`, none of them changed, at `d2` and at `d1`: too many to list.
    fn crowded_tree() -> FakeRepository {
        let mut repository = repository();
        let mut files = repository.files[&hash("d2")].clone();
        files.extend((0..60).map(|number| PathBuf::from(format!("note-{number:02}.txt"))));
        files.extend((0..40).map(|number| PathBuf::from(format!("src/part-{number:02}.rs"))));
        repository.files.insert(hash("d1"), files.clone());
        repository.files.insert(hash("d2"), files);
        repository
    }

    #[test]
    fn enter_space_or_a_click_on_the_unchanged_files_row_lists_those_files() {
        type Open = fn(&mut App<FakeWorkspace>, Position);
        let ways: [Open; 3] = [
            |app, _| app.update(Action::Confirm),
            |app, _| app.update(Action::ToggleFolder),
            |app, at| left_click(app, at.x, at.y),
        ];

        for open in ways {
            let mut app = app_of(crowded_tree());
            app.update(Action::Focus(Panel::Explorer));
            app.update(Action::SelectLast);
            let terminal = draw(&mut app);
            assert!(is_highlighted(&terminal, "  · 61 unchanged"));
            assert_shown(&terminal, "│   · 41 unchanged");
            assert_hidden(&terminal, "note-00.txt");
            let row = find(&terminal, "  · 61 unchanged").unwrap();

            open(&mut app, row);
            let terminal = draw(&mut app);

            // The first of the files takes the place of the row.
            assert!(is_highlighted(&terminal, "  README.md"));
            assert_shown(&terminal, "  note-00.txt");
            assert_hidden(&terminal, "61 unchanged files");
            // The files of `src/` were not asked for.
            assert_shown(&terminal, "│   · 41 unchanged");
        }
    }

    #[test]
    fn unchanged_files_listed_by_hand_stay_listed_like_a_folder_opened_by_hand() {
        let mut app = app_of(crowded_tree());
        app.update(Action::Focus(Panel::Explorer));
        // `src/`, `graph/`, `lane.rs`, then the unchanged files of `src/`.
        for _ in 0..4 {
            app.update(Action::SelectNext);
        }
        assert!(is_highlighted(&draw(&mut app), "│   · 41 unchanged"));

        app.update(Action::Confirm);
        assert!(is_highlighted(&draw(&mut app), "│   main.rs"));

        // `d1` changed nothing: `src/` would close, but it was opened by hand.
        go_to_commit(&mut app, 1);
        let terminal = draw(&mut app);
        assert_shown(&terminal, "0 changed · d1");
        assert_shown(&terminal, "│   part-00.rs");
        assert_shown(&terminal, "▾ src/");

        // Closing the folder by hand is still possible afterwards.
        app.update(Action::SelectFirst);
        app.update(Action::SelectNext);
        app.update(Action::CloseFolder);
        let terminal = draw(&mut app);
        assert_shown(&terminal, "▸ src/");
        assert_hidden(&terminal, "part-00.rs");
    }

    #[test]
    fn h_and_l_do_nothing_on_the_unchanged_files_row() {
        let mut app = app_of(crowded_tree());
        app.update(Action::Focus(Panel::Explorer));
        app.update(Action::SelectLast);

        app.update(Action::OpenFolder);
        app.update(Action::CloseFolder);

        assert!(is_highlighted(&draw(&mut app), "  · 61 unchanged"));
    }

    fn change(path: &str, kind: ChangeKind, added: u32, deleted: u32) -> FileChange {
        FileChange {
            path: PathBuf::from(path),
            kind,
            added_lines: added,
            deleted_lines: deleted,
        }
    }

    /// Three files modified and one that git does not know.
    fn uncommitted() -> Vec<FileChange> {
        vec![
            change("README.md", ChangeKind::Modified, 2, 1),
            change("notes.txt", ChangeKind::Untracked, 0, 0),
            change("src/graph/lane.rs", ChangeKind::Modified, 3, 0),
            change("src/main.rs", ChangeKind::Modified, 1, 4),
        ]
    }

    /// The sample repository with `uncommitted` changes in its working tree.
    fn dirty() -> FakeRepository {
        let mut repository = repository();
        repository.working_changes = uncommitted();
        repository
    }

    /// The graph row that holds `text`, as text, and nothing of the panels
    /// beside the graph.
    fn graph_row<W: Workspace>(
        app: &App<W>,
        terminal: &Terminal<TestBackend>,
        text: &str,
    ) -> (u16, String) {
        let area = app.regions().graph;
        let (from, width) = (usize::from(area.x), usize::from(area.width));
        (area.top()..area.bottom())
            .map(|y| {
                let row = &rows(terminal)[usize::from(y)];
                (y, row.chars().skip(from).take(width).collect::<String>())
            })
            .find(|(_, row)| row.contains(text))
            .unwrap_or_else(|| panic!("{text:?} is not in the graph"))
    }

    /// Column of `symbol` within a row of text.
    fn column_of(row: &str, symbol: char) -> Option<usize> {
        row.chars().position(|drawn| drawn == symbol)
    }

    #[test]
    fn clean_working_tree_has_no_wip_row_and_the_status_says_clean() {
        let mut app = app();

        let terminal = draw(&mut app);

        assert_hidden(&terminal, "WIP");
        assert_shown(&terminal, "changes clean");
        assert_eq!(app.selected(), 0);
        assert_shown(&terminal, "1 of 5");
    }

    #[test]
    fn uncommitted_changes_add_a_wip_row_above_the_commits() {
        let mut app = app_of(dirty());

        let terminal = draw(&mut app);

        let (wip_y, wip) = graph_row(&app, &terminal, "// WIP · 3 modified · 1 untracked");
        let (head_y, head) = graph_row(&app, &terminal, "commit d2");
        assert_eq!(
            wip_y,
            panels::rows_area(Panel::Graph, app.regions().graph).y
        );
        assert_eq!(wip_y + 1, head_y);
        assert_eq!(column_of(&wip, '/'), column_of(&head, 'c'));
        // A hollow node, right above the one of the checked-out commit.
        let node = column_of(&wip, '○');
        assert!(node.is_some());
        assert_eq!(node, column_of(&head, '●'));
        assert_shown(&terminal, "changes 3 modified · 1 untracked");

        // It starts on the checked-out commit, which is still the first one.
        assert_eq!(app.selected(), 1);
        assert!(is_highlighted(&terminal, "commit d2"));
        assert!(!is_highlighted(&terminal, "// WIP"));
        assert_shown(&terminal, "1 of 5");
        assert_shown(&terminal, "[4] Files changed · d2");
    }

    #[test]
    fn wip_row_and_status_count_the_files_of_each_kind() {
        let mut repository = dirty();
        repository.working_changes.extend([
            change("src/new.rs", ChangeKind::Added, 9, 0),
            change("src/old.rs", ChangeKind::Deleted, 0, 7),
            change("todo.txt", ChangeKind::Untracked, 0, 0),
        ]);
        let mut app = app_of(repository);

        let terminal = draw_sized(&mut app, 264, 40);

        let counts = "1 added · 3 modified · 1 deleted · 2 untracked";
        assert_shown(&terminal, &format!("// WIP · {counts}"));
        assert_shown(&terminal, &format!("changes {counts}"));
    }

    #[test]
    fn wip_row_sits_on_the_lane_of_the_checked_out_commit() {
        // `feature` and `main` both grow from `base`; `main` is checked out
        // and drawn on the second lane.
        let repository = FakeRepository {
            root: PathBuf::from("/work/lanes"),
            head: Some(hash("main")),
            commits: vec![
                commit("base", &[], "jp", 900),
                commit("feature", &["base"], "jp", 300),
                commit("main", &["base"], "jp", 200),
            ],
            branches: vec![local("main", "main", true)],
            working_changes: uncommitted(),
            ..FakeRepository::default()
        };
        let mut app = app_of(repository);

        let terminal = draw(&mut app);

        let (_, wip) = graph_row(&app, &terminal, "// WIP");
        let (_, checked_out) = graph_row(&app, &terminal, "commit main");
        let (_, other) = graph_row(&app, &terminal, "commit feature");
        let node = column_of(&wip, '○');
        assert!(node.is_some());
        assert_eq!(node, column_of(&checked_out, '●'));
        assert_ne!(node, column_of(&other, '●'));
        let graph = app.regions().graph;
        assert!(is_highlighted_in(&terminal, graph, "commit main"));
    }

    #[test]
    fn selecting_the_wip_row_lists_the_uncommitted_files() {
        let mut app = app_of(dirty());

        app.update(Action::SelectPrevious);
        app.refresh();
        let terminal = draw(&mut app);

        assert_eq!(app.selected(), 0);
        assert!(is_highlighted(&terminal, "// WIP"));
        assert_shown(&terminal, " working tree");
        assert_hidden(&terminal, " of 5");
        assert_shown(&terminal, "[4] Files changed · WIP");
        let listed = [
            "M README.md",
            "? notes.txt",
            "M lane.rs src/graph/",
            "M main.rs src/",
        ];
        let mut below = 0;
        for file in listed {
            let at = find(&terminal, file).unwrap();
            assert!(at.y > below, "{file} is out of order");
            below = at.y;
        }
        assert_shown(&terminal, "+2 -1");
        assert_shown(&terminal, "+0 -0");

        // The tree is the one of the checked-out commit plus what is new.
        assert_shown(&terminal, "4 changed · WIP");
        assert_shown(&terminal, "▸ docs/");
        assert_shown(&terminal, "▾ src/");
        assert_shown(&terminal, "│   main.rs");
        let explorer = app.regions().explorer;
        let untracked = rows(&terminal)
            .into_iter()
            .find(|row| row.contains("  notes.txt"))
            .unwrap();
        assert!(untracked.trim_end().ends_with(" ? │"), "{untracked}");
        assert!(find(&terminal, "  notes.txt").unwrap().x > explorer.x);
    }

    #[test]
    fn moving_off_the_wip_row_shows_the_files_of_the_commit_again() {
        let mut app = app_of(dirty());
        app.update(Action::SelectFirst);
        app.refresh();

        app.update(Action::SelectNext);
        assert!(app.details().is_none());
        app.refresh();
        let terminal = draw(&mut app);

        assert_shown(&terminal, "[4] Files changed · d2");
        assert_shown(&terminal, "1 changed · d2");
        assert_hidden(&terminal, "notes.txt");
    }

    #[test]
    fn reload_keeps_the_selected_commit_when_the_wip_row_appears_and_disappears() {
        let mut app = app();
        app.update(Action::SelectNext);
        app.update(Action::SelectNext);
        assert_eq!(app.selected(), 2);

        app.repository.working_changes = uncommitted();
        app.update(Action::Reload);
        let terminal = draw(&mut app);
        assert_shown(&terminal, "// WIP · 3 modified · 1 untracked");
        assert_eq!(app.selected(), 3);
        assert!(is_highlighted(&terminal, "commit m2"));
        assert_shown(&terminal, "3 of 5");
        assert_shown(&terminal, "[4] Files changed · m2");

        app.repository.working_changes.clear();
        app.update(Action::Reload);
        let terminal = draw(&mut app);
        assert_hidden(&terminal, "WIP");
        assert_eq!(app.selected(), 2);
        assert!(is_highlighted(&terminal, "commit m2"));
        assert_shown(&terminal, "changes clean");
    }

    #[test]
    fn reload_keeps_the_wip_row_selected_and_shows_its_files_as_they_are_now() {
        let mut app = app_of(dirty());
        app.update(Action::SelectFirst);
        app.refresh();
        app.update(Action::Focus(Panel::Files));
        app.update(Action::SelectNext);
        assert!(is_highlighted(&draw(&mut app), "? notes.txt"));

        // A file that sorts before the others, saved from the editor.
        app.repository
            .working_changes
            .insert(0, change("Cargo.toml", ChangeKind::Modified, 1, 1));
        app.update(Action::Reload);
        let terminal = draw(&mut app);

        assert_eq!(app.selected(), 0);
        assert_shown(&terminal, "// WIP · 4 modified · 1 untracked");
        assert_shown(&terminal, "M Cargo.toml");
        assert_shown(&terminal, "5 changed · WIP");
        assert!(is_highlighted(&terminal, "? notes.txt"), "the cursor moved");
    }

    #[test]
    fn reload_selects_the_checked_out_commit_once_the_working_tree_is_clean() {
        let mut app = app_of(dirty());
        app.update(Action::SelectFirst);
        app.refresh();

        app.repository.working_changes.clear();
        app.update(Action::Reload);
        let terminal = draw(&mut app);

        assert_hidden(&terminal, "WIP");
        assert_eq!(app.selected(), 0);
        assert!(is_highlighted(&terminal, "commit d2"));
        assert_shown(&terminal, "[4] Files changed · d2");
    }

    #[test]
    fn wip_row_is_never_a_search_match() {
        let mut app = app_of(dirty());

        for query in ["/wip", "/modified", "/untracked", "///"] {
            type_text(&mut app, query);
            let terminal = draw(&mut app);
            assert_shown(&terminal, "no match");
            assert_eq!(app.selected(), 1, "{query}");
            press(&mut app, KeyCode::Esc);
        }

        // Every commit matches, and the first match is the first commit.
        type_text(&mut app, "/commit");
        assert_eq!(app.selected(), 1);
        assert_shown(&draw(&mut app), "match 1 of 5");
        press(&mut app, KeyCode::Enter);
        let mut visited = Vec::new();
        for _ in 0..5 {
            press(&mut app, KeyCode::Char('n'));
            visited.push(app.selected());
        }
        assert_eq!(visited, [2, 3, 4, 5, 1]);
        press(&mut app, KeyCode::Char('N'));
        assert_eq!(app.selected(), 5);
        assert_shown(&draw(&mut app), "match 5 of 5");
    }

    #[test]
    fn search_started_on_the_wip_row_goes_back_to_it() {
        let mut app = app_of(dirty());
        app.update(Action::SelectFirst);

        type_text(&mut app, "/alex");
        assert_eq!(app.selected(), 2);
        type_text(&mut app, "zz");
        assert_eq!(app.selected(), 0, "no match: back where it started");
        press(&mut app, KeyCode::Backspace);
        press(&mut app, KeyCode::Backspace);
        assert_eq!(app.selected(), 2);
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.selected(), 0);

        // From the row of the working tree, the next match is the first one.
        type_text(&mut app, "/jp");
        press(&mut app, KeyCode::Enter);
        app.update(Action::SelectFirst);
        press(&mut app, KeyCode::Char('n'));
        assert_eq!(app.selected(), 1);
        app.update(Action::SelectFirst);
        press(&mut app, KeyCode::Char('N'));
        assert_eq!(app.selected(), 5);
    }

    #[test]
    fn clicks_and_the_wheel_count_the_wip_row_as_a_row_of_the_graph() {
        let mut app = app_of(dirty());
        let terminal = draw(&mut app);
        let wip = find(&terminal, "// WIP").unwrap();
        let older = find(&terminal, "commit m2").unwrap();

        left_click(&mut app, older.x, older.y);
        app.refresh();
        assert_eq!(app.selected(), 3);
        assert_shown(&draw(&mut app), "[4] Files changed · m2");

        left_click(&mut app, wip.x, wip.y);
        assert_eq!(app.selected(), 0);
        assert_eq!(app.focus(), Panel::Graph);

        app.mouse(mouse(MouseEventKind::ScrollDown, wip.x, wip.y));
        app.mouse(mouse(MouseEventKind::ScrollDown, wip.x, wip.y));
        assert_eq!(app.selected(), 5, "the last commit");
        assert!(is_highlighted(&draw(&mut app), "commit m0"));
        app.update(Action::SelectFirst);
        assert_eq!(app.selected(), 0);
        app.update(Action::SelectLast);
        assert_eq!(app.selected(), 5);
    }

    #[test]
    fn enter_on_a_branch_or_a_version_finds_its_commit_below_the_wip_row() {
        let mut app = app_of(dirty());

        app.update(Action::Focus(Panel::Branches));
        app.update(Action::SelectNext);
        app.update(Action::Confirm);
        assert!(is_highlighted(&draw(&mut app), "commit m2"));

        app.update(Action::Focus(Panel::Versions));
        app.update(Action::SelectLast);
        app.update(Action::Confirm);
        assert!(is_highlighted(&draw(&mut app), "commit m1"));
        app.update(Action::SelectFirst);
        app.update(Action::Confirm);
        assert!(is_highlighted(&draw(&mut app), "commit d2"));
    }

    #[test]
    fn repository_without_commits_shows_its_uncommitted_files() {
        let mut app = app_of(FakeRepository {
            root: PathBuf::from("/work/new"),
            working_changes: vec![change("README.md", ChangeKind::Added, 3, 0)],
            ..FakeRepository::default()
        });
        app.update(Action::SelectNext);
        app.update(Action::SelectLast);
        app.update(Action::PageDown);
        app.refresh();

        let terminal = draw(&mut app);

        assert_eq!(app.selected(), 0);
        assert!(is_highlighted(&terminal, "// WIP · 1 added"));
        assert_shown(&terminal, "no commits yet");
        assert_shown(&terminal, "changes 1 added");
        assert_shown(&terminal, "A README.md");
        assert_shown(&terminal, "1 changed · WIP");
    }

    #[test]
    fn another_project_shows_its_own_working_tree() {
        let mut other = other_project();
        other.working_changes = vec![change("draft.md", ChangeKind::Untracked, 0, 0)];
        let workspace = FakeWorkspace {
            repositories: vec![dirty(), other],
        };
        let mut app = App::new(workspace, dirty(), NOW, Sizes::default()).unwrap();
        app.update(Action::SelectFirst);

        app.update(Action::OpenProjects);
        app.update(Action::SelectNext);
        app.update(Action::Confirm);
        let terminal = draw(&mut app);

        assert_shown(&terminal, "// WIP · 1 untracked");
        assert_eq!(app.selected(), 1, "the checked-out commit of the project");
        assert!(is_highlighted(&terminal, "commit p1"));
    }

    #[test]
    fn history_grows_from_the_last_loaded_commit_with_the_wip_row_above() {
        let mut app = long_history(10, 4);
        app.repository.working_changes = uncommitted();
        app.update(Action::Reload);
        assert_shown(&draw(&mut app), "1 of 4");

        // Three commits down is the fourth: the last one loaded.
        for _ in 0..2 {
            app.update(Action::SelectNext);
        }
        assert_shown(&draw(&mut app), "3 of 4");
        app.update(Action::SelectNext);
        let terminal = draw(&mut app);

        assert!(is_highlighted(&terminal, "commit c03"));
        assert_shown(&terminal, "4 of 8");
        assert_shown(&terminal, "[4] Files changed · c03");
        app.update(Action::SelectLast);
        assert_shown(&draw(&mut app), "10 of 10");
    }

    /// A commit made from another terminal on top of the checked-out one.
    fn commit_elsewhere(repository: &mut FakeRepository) {
        repository
            .commits
            .insert(0, commit("d3", &["d2"], "mar", 600));
        repository.head = Some(hash("d3"));
        repository.branches[0] = local("develop", "d3", true);
    }

    #[test]
    fn reload_shows_what_changed_and_keeps_the_selected_commit_by_hash() {
        let mut app = app();
        app.update(Action::SelectNext);
        app.update(Action::SelectNext);
        commit_elsewhere(&mut app.repository);
        assert_hidden(&draw(&mut app), "commit d3");

        app.update(Action::Reload);
        let terminal = draw(&mut app);

        assert_shown(&terminal, "commit d3");
        assert_shown(&terminal, "commit  d3 · ");
        assert_shown(&terminal, "+3 since v0.2.0");
        assert!(is_highlighted(&terminal, "commit m2"));
        assert_shown(&terminal, "4 of 6");
        assert_shown(&terminal, "[4] Files changed · m2");
    }

    #[test]
    fn reload_right_after_moving_does_not_pass_the_old_details_for_the_new_row() {
        let mut app = app_of(dirty());
        // The details on screen are the ones of `d2`; the selection moves on
        // and the reload comes before they are loaded again.
        app.update(Action::SelectNext);
        app.update(Action::Reload);
        let terminal = draw(&mut app);
        assert_shown(&terminal, "[4] Files changed · d1");
        assert_shown(&terminal, "no file changes");

        app.update(Action::SelectFirst);
        app.update(Action::Reload);
        let terminal = draw(&mut app);
        assert_shown(&terminal, "[4] Files changed · WIP");
        assert_shown(&terminal, "? notes.txt");
    }

    #[test]
    fn reload_selects_the_checked_out_commit_when_the_selected_one_is_gone() {
        let mut app = app();
        assert_eq!(app.selected(), 0);
        // `develop` was reset to `d1` and `main` checked out: `d2` is gone.
        app.repository.commits.remove(0);
        app.repository.head = Some(hash("m2"));
        app.repository.branches[0] = local("develop", "d1", false);
        app.repository.branches[1] = local("main", "m2", true);

        app.update(Action::Reload);
        let terminal = draw(&mut app);

        assert_hidden(&terminal, "commit d2");
        assert!(is_highlighted_in(
            &terminal,
            app.regions().graph,
            "commit m2"
        ));
        assert_shown(&terminal, "2 of 4");
        assert_shown(&terminal, "branch  main");
    }

    #[test]
    fn reload_keeps_the_cursors_of_what_is_still_there() {
        let mut app = app_of(many_files());
        app.update(Action::Focus(Panel::Files));
        app.update(Action::SelectLast);
        app.update(Action::Focus(Panel::Branches));
        app.update(Action::SelectLast);
        // A new branch moves the rows below it one down.
        app.repository
            .branches
            .insert(0, local("another", "m1", false));

        app.update(Action::Reload);
        let terminal = draw(&mut app);
        assert_shown(&terminal, "● another");
        assert!(is_highlighted(&terminal, "● origin/main"));

        app.update(Action::Focus(Panel::Files));
        assert!(is_highlighted(&draw(&mut app), "A file-59.txt"));
    }

    #[test]
    fn idle_check_reloads_when_head_the_branches_or_the_tags_changed() {
        type Change = fn(&mut FakeRepository);
        let changes: [(Change, &str); 3] = [
            (|r| r.head = Some(hash("m1")), "commit  m1 · "),
            (
                |r| r.branches.push(local("feature", "m1", false)),
                "● feature",
            ),
            (|r| r.tags.push(tag("v0.3.0", "d1")), "v0.3.0"),
        ];

        for (change, shown) in changes {
            let mut app = app();
            let start = Instant::now();
            app.tick(start);
            change(&mut app.repository);

            app.tick(start + Duration::from_secs(1));
            assert_hidden(&draw(&mut app), shown);

            app.tick(start + IDLE_CHECK);
            assert_shown(&draw(&mut app), shown);
        }
    }

    /// A clock for a check of the repository that takes `took`: it is read
    /// when the check begins and when it ends.
    fn check_taking(took: Duration) -> impl FnMut() -> Instant {
        let begun = Instant::now();
        let mut readings = [begun, begun + took].into_iter();
        move || readings.next().expect("a check reads the clock twice")
    }

    #[test]
    fn pause_after_a_check_grows_only_once_the_check_is_slow() {
        let millis = Duration::from_millis;

        assert_eq!(pause_after(millis(0)), IDLE_CHECK);
        assert_eq!(pause_after(millis(200)), IDLE_CHECK);
        // The check itself, then ten times as long.
        assert_eq!(pause_after(millis(201)), millis(201 + 2010));
        assert_eq!(pause_after(millis(1500)), millis(1500 + 15_000));
    }

    #[test]
    fn idle_check_reloads_when_the_working_tree_changes() {
        let mut app = app();
        let start = Instant::now();
        app.tick(start);
        app.repository.working_changes = uncommitted();

        app.tick(start + Duration::from_secs(1));
        assert_hidden(&draw(&mut app), "WIP");
        app.tick(start + IDLE_CHECK);
        let terminal = draw(&mut app);
        assert_shown(&terminal, "// WIP · 3 modified · 1 untracked");
        assert_shown(&terminal, "changes 3 modified · 1 untracked");

        // The same files with other contents are a change too.
        app.update(Action::SelectFirst);
        app.refresh();
        assert_shown(&draw(&mut app), "+2 -1");
        app.repository.working_changes[0].added_lines = 40;
        app.tick(start + IDLE_CHECK * 2);
        assert_shown(&draw(&mut app), "+40 -1");

        app.repository.working_changes.clear();
        app.tick(start + IDLE_CHECK * 3);
        let terminal = draw(&mut app);
        assert_hidden(&terminal, "WIP");
        assert_shown(&terminal, "changes clean");
    }

    #[test]
    fn slow_check_makes_the_next_one_wait_ten_times_as_long_as_it_took() {
        let mut app = app();
        let start = Instant::now();
        let took = Duration::from_millis(300);
        app.tick_measured(start, check_taking(took));
        app.repository.working_changes = uncommitted();

        // Two seconds would be the usual wait. This one is three seconds,
        // counted from the end of the check.
        let due = start + took + took * 10;
        for early in [start + IDLE_CHECK, due - Duration::from_millis(1)] {
            app.tick(early);
            assert_hidden(&draw(&mut app), "WIP");
        }
        app.tick(due);
        assert_shown(&draw(&mut app), "// WIP");
    }

    #[test]
    fn check_that_is_not_slow_keeps_the_usual_wait() {
        let mut app = app();
        let start = Instant::now();
        app.tick_measured(start, check_taking(Duration::from_millis(200)));
        app.repository.working_changes = uncommitted();

        app.tick(start + IDLE_CHECK - Duration::from_millis(1));
        assert_hidden(&draw(&mut app), "WIP");
        app.tick(start + IDLE_CHECK);
        assert_shown(&draw(&mut app), "// WIP");
    }

    #[test]
    fn wait_goes_back_to_the_usual_one_after_a_check_that_is_fast_again() {
        let mut app = app();
        let start = Instant::now();
        app.tick_measured(start, check_taking(Duration::from_secs(1)));
        let second = start + Duration::from_secs(11);
        app.tick_measured(second, check_taking(Duration::from_millis(5)));
        app.repository.working_changes = uncommitted();

        app.tick(second + IDLE_CHECK - Duration::from_millis(1));
        assert_hidden(&draw(&mut app), "WIP");
        app.tick(second + IDLE_CHECK);
        assert_shown(&draw(&mut app), "// WIP");
    }

    #[test]
    fn slow_check_that_finds_a_change_still_reloads_at_once() {
        let mut app = app();
        let start = Instant::now();
        app.tick(start);
        commit_elsewhere(&mut app.repository);

        app.tick_measured(start + IDLE_CHECK, check_taking(Duration::from_secs(2)));

        assert_shown(&draw(&mut app), "commit d3");
    }

    #[test]
    fn working_tree_that_cannot_be_read_is_asked_again_and_reloads_nothing() {
        let workspace = Unreliable::default();
        let repository = workspace.repository();
        let mut app = App::new(workspace.clone(), repository, NOW, Sizes::default()).unwrap();
        let start = Instant::now();
        app.tick(start);

        workspace.broken.set(true);
        app.tick(start + IDLE_CHECK);
        let terminal = draw(&mut app);
        assert_hidden(&terminal, "disk gone");
        assert_shown(&terminal, "changes clean");

        workspace.broken.set(false);
        app.tick(start + IDLE_CHECK * 2);
        assert_shown(&draw(&mut app), "changes clean");
    }

    #[test]
    fn idle_check_reloads_nothing_while_head_the_branches_and_the_tags_stay() {
        let mut app = app();
        let start = Instant::now();
        // Not reachable from any branch or tag: nothing the check looks at.
        app.repository
            .commits
            .insert(0, commit("loose", &[], "jp", 700));

        app.tick(start);
        app.tick(start + IDLE_CHECK);
        assert_hidden(&draw(&mut app), "commit loose");

        app.update(Action::Reload);
        assert_shown(&draw(&mut app), "commit loose");
    }

    #[test]
    fn idle_check_starts_counting_again_after_each_check() {
        let mut app = app();
        let start = Instant::now();
        app.tick(start);
        app.tick(start + IDLE_CHECK);
        commit_elsewhere(&mut app.repository);

        app.tick(start + IDLE_CHECK + Duration::from_secs(1));
        assert_hidden(&draw(&mut app), "commit d3");

        app.tick(start + IDLE_CHECK * 2);
        assert_shown(&draw(&mut app), "commit d3");
    }

    #[test]
    fn ages_follow_the_clock_while_the_app_stays_open() {
        let mut app = app();
        let start = Instant::now();
        app.tick(start);
        assert_shown(&draw(&mut app), "commit  d2 · 2h · jp");

        app.tick(start + Duration::from_secs(3 * 60 * 60));

        assert_shown(&draw(&mut app), "commit  d2 · 5h · jp");
    }

    #[test]
    fn reload_that_fails_keeps_what_is_shown_and_says_why() {
        let workspace = Unreliable::default();
        let mut app = App::new(
            workspace.clone(),
            workspace.repository(),
            NOW,
            Sizes::default(),
        )
        .unwrap();
        app.update(Action::SelectNext);
        let start = Instant::now();

        workspace.broken.set(true);
        app.tick(start);
        let terminal = draw(&mut app);
        assert_shown(&terminal, "commit d2");
        assert_hidden(&terminal, "disk gone");

        app.update(Action::Reload);
        let terminal = draw(&mut app);
        assert_shown(&terminal, "could not read: disk gone");
        assert!(is_highlighted(&terminal, "commit d1"));

        workspace.broken.set(false);
        app.update(Action::Reload);
        let terminal = draw(&mut app);
        assert_hidden(&terminal, "disk gone");
        assert!(is_highlighted(&terminal, "commit d1"));
    }

    #[test]
    fn reload_key_does_nothing_behind_the_list_of_projects() {
        let mut app = app();
        commit_elsewhere(&mut app.repository);
        app.update(Action::OpenProjects);

        app.update(Action::Reload);
        app.update(Action::Cancel);

        assert_hidden(&draw(&mut app), "commit d3");
    }

    /// `count` commits in one line on `main`, `c00` the newest and checked
    /// out, read `limit` at a time.
    fn long_history(count: usize, limit: usize) -> App<FakeWorkspace> {
        let name = |number: usize| format!("c{number:02}");
        let commits = (0..count)
            .map(|number| {
                let parent = name(number + 1);
                let parents: &[&str] = if number + 1 < count { &[&parent] } else { &[] };
                commit(&name(number), parents, "jp", 1000 - number as i64)
            })
            .collect();
        let mut app = app_of(FakeRepository {
            root: PathBuf::from("/work/long"),
            head: Some(hash("c00")),
            commits,
            branches: vec![local("main", "c00", true)],
            ..FakeRepository::default()
        });
        app.limit = limit;
        app.reload();
        app
    }

    #[test]
    fn reaching_the_last_loaded_commit_doubles_how_many_are_loaded() {
        let mut app = long_history(10, 4);
        let terminal = draw(&mut app);
        assert_shown(&terminal, "1 of 4");
        assert_shown(&terminal, "newest 4 commits loaded");
        assert_hidden(&terminal, "commit c04");

        app.update(Action::SelectNext);
        app.update(Action::SelectNext);
        assert_shown(&draw(&mut app), "3 of 4");

        app.update(Action::SelectNext);
        let terminal = draw(&mut app);
        assert!(is_highlighted(&terminal, "commit c03"));
        assert_shown(&terminal, "4 of 8");
        assert_shown(&terminal, "newest 8 commits loaded");
        assert_shown(&terminal, "commit c07");
        assert_shown(&terminal, "[4] Files changed · c03");
    }

    #[test]
    fn history_stops_growing_once_every_commit_is_loaded() {
        let mut app = long_history(10, 4);
        draw(&mut app);

        // A page holds more than what is loaded: each one ends on the last
        // loaded commit, four, then eight, then all ten.
        app.update(Action::PageDown);
        app.update(Action::PageDown);
        app.update(Action::PageDown);
        let terminal = draw(&mut app);
        assert!(is_highlighted(&terminal, "commit c09"));
        assert_shown(&terminal, "10 of 10");
        assert_hidden(&terminal, "commits loaded");

        app.update(Action::SelectNext);
        assert_shown(&draw(&mut app), "10 of 10");
    }

    #[test]
    fn capital_g_loads_the_whole_history() {
        let mut app = long_history(40, 4);

        app.update(Action::SelectLast);
        let terminal = draw(&mut app);

        assert!(is_highlighted(&terminal, "commit c39"));
        assert_shown(&terminal, "40 of 40");
        assert_hidden(&terminal, "commits loaded");
    }

    #[test]
    fn the_wheel_and_a_click_also_reach_the_last_loaded_commit() {
        let mut app = long_history(10, 4);
        let last = find(&draw(&mut app), "commit c03").unwrap();

        left_click(&mut app, last.x, last.y);
        assert_shown(&draw(&mut app), "4 of 8");

        app.mouse(mouse(MouseEventKind::ScrollDown, last.x, last.y));
        app.mouse(mouse(MouseEventKind::ScrollDown, last.x, last.y));
        let terminal = draw(&mut app);
        assert!(is_highlighted(&terminal, "commit c07"));
        assert_shown(&terminal, "8 of 10");
    }

    #[test]
    fn going_to_the_end_of_another_panel_loads_no_history() {
        let mut app = long_history(10, 4);

        for panel in [Panel::Branches, Panel::Versions, Panel::Explorer] {
            app.update(Action::Focus(panel));
            app.update(Action::SelectLast);
            app.update(Action::PageDown);
        }

        assert_shown(&draw(&mut app), "newest 4 commits loaded");
    }

    #[test]
    fn reload_keeps_the_history_that_was_already_loaded() {
        let mut app = long_history(10, 4);
        draw(&mut app);
        app.update(Action::PageDown);
        assert_shown(&draw(&mut app), "4 of 8");

        app.update(Action::Reload);
        app.tick(Instant::now());

        assert_shown(&draw(&mut app), "4 of 8");
    }

    #[test]
    fn another_project_starts_again_from_the_newest_commits() {
        let mut app = app();
        app.limit = usize::MAX;

        app.update(Action::OpenProjects);
        app.update(Action::SelectNext);
        app.update(Action::Confirm);

        assert_eq!(app.limit, COMMIT_LIMIT);
    }

    fn press<W: Workspace>(app: &mut App<W>, code: KeyCode) {
        app.key(&KeyEvent::new(code, KeyModifiers::NONE));
    }

    /// Presses the key of every character of `text`, one after another.
    fn type_text<W: Workspace>(app: &mut App<W>, text: &str) {
        for character in text.chars() {
            press(app, KeyCode::Char(character));
        }
    }

    #[test]
    fn slash_starts_a_search_typed_into_the_bottom_line_of_the_graph() {
        let mut app = app();
        let position = find(&draw(&mut app), "1 of 5").unwrap();

        type_text(&mut app, "/m1");
        let terminal = draw(&mut app);

        let query = find(&terminal, "/m1").unwrap();
        assert_eq!(query.y, position.y);
        assert_eq!(find(&terminal, "match 1 of 1").unwrap().y, position.y);
        assert!(is_highlighted(&terminal, "commit m1"));
        assert_eq!(app.selected(), 3);
    }

    #[test]
    fn while_a_search_is_typed_every_printable_key_goes_to_the_query() {
        let mut app = app();

        type_text(&mut app, "/qjoG05 nN/<+");
        let terminal = draw(&mut app);

        assert_shown(&terminal, "/qjoG05 nN/<+");
        assert_shown(&terminal, "no match");
        assert!(app.is_running());
        assert!(!app.is_choosing_project());
        assert_eq!(app.focus(), Panel::Graph);
        assert_eq!(app.selected(), 0);
    }

    #[test]
    fn actions_other_than_typing_wait_until_the_search_is_typed() {
        let mut app = app();
        app.update(Action::Search);

        for action in [
            Action::SelectNext,
            Action::SelectLast,
            Action::Focus(Panel::Files),
            Action::OpenProjects,
            Action::SearchNext,
            Action::Resize(layout::Resize::Wider),
        ] {
            app.update(action);
        }

        assert_eq!(app.selected(), 0);
        assert_eq!(app.focus(), Panel::Graph);
        assert!(!app.is_choosing_project());
        assert_shown(&draw(&mut app), " /");
    }

    #[test]
    fn selection_jumps_to_the_first_match_as_the_query_is_typed() {
        let mut app = app();
        app.update(Action::SelectLast);

        // `jp` wrote three commits; the first one from the top is `d2`.
        type_text(&mut app, "/JP");
        let terminal = draw(&mut app);
        assert_eq!(app.selected(), 0);
        assert_shown(&terminal, "match 1 of 3");

        // Each key searches again: only `m2` carries `origin/main`.
        press(&mut app, KeyCode::Backspace);
        press(&mut app, KeyCode::Backspace);
        type_text(&mut app, "origin/m");
        assert_eq!(app.selected(), 2);
        assert_shown(&draw(&mut app), "match 1 of 1");
    }

    #[test]
    fn search_without_a_match_says_so_and_stays_where_it_started() {
        let mut app = app();
        app.update(Action::SelectNext);

        type_text(&mut app, "/m0");
        assert_eq!(app.selected(), 4);
        type_text(&mut app, "x");
        let terminal = draw(&mut app);

        assert_shown(&terminal, "/m0x");
        assert_shown(&terminal, "no match");
        assert_eq!(app.selected(), 1);

        press(&mut app, KeyCode::Backspace);
        assert_eq!(app.selected(), 4);
    }

    #[test]
    fn enter_keeps_the_match_and_n_and_capital_n_wrap_around_the_others() {
        let mut app = app();
        type_text(&mut app, "/jp");
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.selected(), 0);

        let mut visited = Vec::new();
        for _ in 0..3 {
            type_text(&mut app, "n");
            visited.push(app.selected());
        }
        assert_eq!(visited, [2, 4, 0], "after the last match comes the first");

        type_text(&mut app, "N");
        let terminal = draw(&mut app);
        assert_eq!(app.selected(), 4, "before the first match comes the last");
        assert_shown(&terminal, "/jp");
        assert_shown(&terminal, "match 3 of 3");

        type_text(&mut app, "N");
        assert_eq!(app.selected(), 2);
        // Typing is over: the keys act again.
        type_text(&mut app, "k");
        assert_eq!(app.selected(), 1);
        assert_shown(&draw(&mut app), "3 matches");
        type_text(&mut app, "n");
        assert_eq!(app.selected(), 2);
    }

    #[test]
    fn escape_returns_to_where_the_search_started() {
        let mut app = app();
        app.update(Action::SelectNext);

        type_text(&mut app, "/m0");
        assert_eq!(app.selected(), 4);
        press(&mut app, KeyCode::Esc);
        let terminal = draw(&mut app);

        assert_eq!(app.selected(), 1);
        assert_shown(&terminal, "2 of 5");
        assert_hidden(&terminal, "/m0");
        // Nothing is left to move between.
        type_text(&mut app, "n");
        assert_eq!(app.selected(), 1);
        type_text(&mut app, "q");
        assert!(!app.is_running());
    }

    #[test]
    fn escape_after_enter_drops_the_search_and_keeps_the_selection() {
        let mut app = app();
        type_text(&mut app, "/m0");
        press(&mut app, KeyCode::Enter);

        press(&mut app, KeyCode::Esc);
        let terminal = draw(&mut app);

        assert_eq!(app.selected(), 4);
        assert_shown(&terminal, "5 of 5");
        assert_hidden(&terminal, "match");
        type_text(&mut app, "N");
        assert_eq!(app.selected(), 4);
    }

    #[test]
    fn enter_on_an_empty_query_ends_the_search() {
        let mut app = app();
        type_text(&mut app, "/");
        assert_shown(&draw(&mut app), " /");

        press(&mut app, KeyCode::Enter);
        type_text(&mut app, "j");

        assert_eq!(app.selected(), 1);
        assert_shown(&draw(&mut app), "2 of 5");
    }

    #[test]
    fn search_starts_from_any_panel_and_moves_the_focus_to_the_graph() {
        let mut app = app();
        app.update(Action::Focus(Panel::Explorer));

        type_text(&mut app, "/v0.1");
        press(&mut app, KeyCode::Enter);

        assert_eq!(app.focus(), Panel::Graph);
        assert_eq!(app.selected(), 3);
    }

    #[test]
    fn search_cannot_start_behind_the_list_of_projects() {
        let mut app = app();
        app.update(Action::OpenProjects);

        type_text(&mut app, "/m0");
        press(&mut app, KeyCode::Esc);
        let terminal = draw(&mut app);

        assert!(!app.is_choosing_project());
        assert_eq!(app.selected(), 0);
        assert_hidden(&terminal, "/m0");
        type_text(&mut app, "j");
        assert_eq!(app.selected(), 1);
    }

    #[test]
    fn opening_the_list_of_projects_ends_the_typing() {
        let mut app = app();
        let path = find(&draw(&mut app), "/work/gitfork").unwrap();
        type_text(&mut app, "/m1");

        left_click(&mut app, path.x, path.y);
        assert!(app.is_choosing_project());
        // The list takes the keys now: `j` moves it and `q` closes it.
        type_text(&mut app, "jq");
        let terminal = draw(&mut app);

        assert!(!app.is_choosing_project());
        assert!(app.is_running());
        assert_shown(&terminal, "/m1");
        assert_hidden(&terminal, "/m1j");
        assert_eq!(app.selected(), 3);
    }

    #[test]
    fn clicking_a_commit_ends_the_typing_and_keeps_the_search() {
        let mut app = app();
        type_text(&mut app, "/jp");
        let row = find(&draw(&mut app), "commit d1").unwrap();

        left_click(&mut app, row.x, row.y);
        assert_eq!(app.selected(), 1);
        type_text(&mut app, "n");

        assert_eq!(app.selected(), 2);
    }

    #[test]
    fn search_follows_a_reload() {
        let mut app = app();
        type_text(&mut app, "/mar");
        press(&mut app, KeyCode::Enter);
        assert_shown(&draw(&mut app), "match 1 of 1");

        // `mar` commits again from another terminal.
        commit_elsewhere(&mut app.repository);
        app.update(Action::Reload);
        let terminal = draw(&mut app);
        assert!(is_highlighted(&terminal, "commit m1"));
        assert_shown(&terminal, "match 2 of 2");

        type_text(&mut app, "N");
        assert!(is_highlighted(&draw(&mut app), "commit d3"));
    }

    #[test]
    fn escape_returns_to_the_starting_commit_even_after_a_reload() {
        let mut app = app();
        app.update(Action::SelectNext);
        type_text(&mut app, "/m0");
        commit_elsewhere(&mut app.repository);
        app.tick(Instant::now());
        assert_shown(&draw(&mut app), "commit d3");

        press(&mut app, KeyCode::Esc);

        assert!(is_highlighted(&draw(&mut app), "commit d1"));
    }

    #[test]
    fn key_bar_shows_the_keys_of_the_focused_panel_first() {
        let mut app = app();
        let graph = rows(&draw(&mut app)).pop().unwrap();
        assert!(graph.starts_with(" j/k move"), "{graph}");
        assert!(graph.contains("/ search"), "{graph}");

        app.update(Action::Focus(Panel::Explorer));
        let explorer = rows(&draw(&mut app)).pop().unwrap();
        assert!(
            explorer.starts_with(" enter open/close   h/l close/open   j/k move"),
            "{explorer}"
        );

        app.update(Action::Focus(Panel::Branches));
        let branches = rows(&draw(&mut app)).pop().unwrap();
        assert!(
            branches.starts_with(" enter go to commit   j/k move"),
            "{branches}"
        );
    }

    #[test]
    fn key_bar_follows_the_search() {
        let mut app = app();

        type_text(&mut app, "/jp");
        let typing = rows(&draw(&mut app)).pop().unwrap();
        assert!(
            typing.starts_with(" enter keep match   esc back to start   backspace erase"),
            "{typing}"
        );
        assert!(!typing.contains("j/k"), "{typing}");
        assert!(!typing.contains("q quit"), "q is text now: {typing}");

        press(&mut app, KeyCode::Enter);
        let kept = rows(&draw(&mut app)).pop().unwrap();
        assert!(
            kept.starts_with(" n/N next/previous match   esc end search   j/k move"),
            "{kept}"
        );
    }

    #[test]
    fn key_bar_keeps_quit_in_view_on_a_narrow_screen() {
        let mut app = app();
        app.update(Action::Focus(Panel::Explorer));

        let bar = rows(&draw_sized(&mut app, 90, 30)).pop().unwrap();

        assert!(bar.trim_end().ends_with("q quit"), "{bar}");
        assert!(bar.starts_with(" enter open/close"), "{bar}");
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
        assert_eq!(app.details().unwrap().row, 0);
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
        let mut app = App::new(workspace, repository(), NOW, Sizes::default()).unwrap();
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
        let mut app = App::new(
            FakeWorkspace::default(),
            repository(),
            NOW,
            Sizes::default(),
        )
        .unwrap();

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
        assert_eq!(details.row, 1);
        assert!(details.changes.is_empty());
    }

    #[test]
    fn empty_repository_renders_without_commits() {
        let mut app = App::new(
            FakeWorkspace::default(),
            FakeRepository::default(),
            NOW,
            Sizes::default(),
        )
        .unwrap();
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
            "1 changed · d2",
            "▸ docs/",
            "▾ src/",
            "│ ▾ graph/",
            "│ │   lane.rs",
            " M ",
            "│   main.rs",
            "  README.md",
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
        assert_shown(&terminal, "0 changed · d1");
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
