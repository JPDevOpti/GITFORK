//! Where each region of the screen goes, and how the user resizes them.

use ratatui::layout::{Position, Rect};

use super::panels::Panel;

/// A side column never gets narrower than this, borders included.
pub const MIN_SIDE_WIDTH: u16 = 16;
/// The graph keeps at least this width when the side columns grow.
pub const MIN_CENTER_WIDTH: u16 = 30;
/// Borders plus one line of content.
pub const MIN_PANEL_HEIGHT: u16 = 3;
/// Borders, headings, one commit and the position line.
pub const MIN_GRAPH_HEIGHT: u16 = 5;

const WIDTH_STEP: u16 = 2;
/// A button on the top border of the graph: its arrow and a space each side.
const BUTTON_WIDTH: u16 = 3;
/// Largest size read from the layout file; beyond any terminal.
const MAX_SAVED_SIZE: u16 = 10_000;

/// Share of the screen width each side column takes by default, in parts per
/// thousand. Measured on the layout the user set on a full-screen terminal.
const LEFT_SHARE: u32 = 295;
const RIGHT_SHARE: u32 = 174;
/// Below these widths the default columns stop shrinking with the screen.
const MIN_DEFAULT_LEFT: u16 = 28;
const MIN_DEFAULT_RIGHT: u16 = 36;

/// The sizes the user can change. Everything else takes the room left over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sizes {
    /// While true the side columns follow the proportions of the screen and
    /// `left` and `right` are ignored. Resizing a column by hand turns it off.
    pub proportional: bool,
    pub left: u16,
    pub right: u16,
    pub status: u16,
    pub branches: u16,
    pub versions: u16,
    pub commands: u16,
    /// A hidden side column gives its room to the graph and keeps its size
    /// for when it is shown again.
    pub hide_left: bool,
    pub hide_right: bool,
}

/// One of the two columns beside the graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    /// The column `panel` is in. The graph is in neither.
    pub fn of(panel: Panel) -> Option<Side> {
        match panel {
            Panel::Graph => None,
            Panel::Status | Panel::Branches | Panel::Versions | Panel::Files => Some(Side::Left),
            Panel::Explorer => Some(Side::Right),
        }
    }
}

impl Default for Sizes {
    fn default() -> Self {
        Self {
            proportional: true,
            left: 78,
            right: 46,
            // Borders and four lines: branch, changes, commit and summary.
            status: 6,
            branches: 12,
            versions: 6,
            commands: 7,
            hide_left: false,
            hide_right: false,
        }
    }
}

/// The rectangle of every region for one screen size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Regions {
    pub top_bar: Rect,
    pub status: Rect,
    pub branches: Rect,
    pub versions: Rect,
    pub files: Rect,
    pub graph: Rect,
    pub commands: Rect,
    pub explorer: Rect,
    pub key_bar: Rect,
}

impl Regions {
    /// Where `panel` is drawn, border included.
    pub fn of(&self, panel: Panel) -> Rect {
        match panel {
            Panel::Graph => self.graph,
            Panel::Status => self.status,
            Panel::Branches => self.branches,
            Panel::Versions => self.versions,
            Panel::Files => self.files,
            Panel::Explorer => self.explorer,
        }
    }

    /// The button on the top border of the graph that hides or shows the
    /// column on `side`, at the end of the border next to that column. Empty
    /// when the graph is too narrow to hold the two of them.
    pub fn column_button(&self, side: Side) -> Rect {
        let graph = self.graph;
        // Both buttons, the corners and a stretch of border between them.
        if graph.height == 0 || graph.width < 2 * BUTTON_WIDTH + 3 {
            return Rect::default();
        }
        let x = match side {
            Side::Left => graph.x + 1,
            Side::Right => graph.right() - 1 - BUTTON_WIDTH,
        };
        Rect::new(x, graph.y, BUTTON_WIDTH, 1)
    }

    /// The button under the mouse position `at`, if any.
    pub fn button_at(&self, at: Position) -> Option<Side> {
        [Side::Left, Side::Right]
            .into_iter()
            .find(|side| self.column_button(*side).contains(at))
    }

    /// The panel under the mouse position `at`. The bars and the Commands
    /// menu are not panels.
    pub fn panel_at(&self, at: Position) -> Option<Panel> {
        Panel::ALL
            .into_iter()
            .find(|panel| self.of(*panel).contains(at))
    }
}

/// A border between two regions that can be dragged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Divider {
    LeftOfGraph,
    RightOfGraph,
    BelowStatus,
    BelowBranches,
    BelowVersions,
    BelowGraph,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resize {
    Wider,
    Narrower,
    Taller,
    Shorter,
}

impl Sizes {
    /// The sizes as text, one `key=value` line each, for the file that
    /// remembers them between sessions.
    pub fn to_text(&self) -> String {
        let Sizes {
            proportional,
            left,
            right,
            status,
            branches,
            versions,
            commands,
            hide_left,
            hide_right,
        } = self;
        format!(
            "proportional={proportional}\nleft={left}\nright={right}\nstatus={status}\n\
             branches={branches}\nversions={versions}\ncommands={commands}\n\
             hide_left={hide_left}\nhide_right={hide_right}\n"
        )
    }

    /// Reads what `to_text` wrote. A key that is missing, or whose value
    /// cannot be read, keeps its default; a key that is not known is ignored.
    pub fn from_text(text: &str) -> Sizes {
        let mut sizes = Sizes::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            let flag = match key.trim() {
                "proportional" => Some(&mut sizes.proportional),
                "hide_left" => Some(&mut sizes.hide_left),
                "hide_right" => Some(&mut sizes.hide_right),
                _ => None,
            };
            if let Some(flag) = flag {
                *flag = value.parse().unwrap_or(*flag);
                continue;
            }
            let size = match key.trim() {
                "left" => &mut sizes.left,
                "right" => &mut sizes.right,
                "status" => &mut sizes.status,
                "branches" => &mut sizes.branches,
                "versions" => &mut sizes.versions,
                "commands" => &mut sizes.commands,
                _ => continue,
            };
            if let Ok(cells) = value.parse::<u16>() {
                // Resizing adds sizes up; a file edited by hand must not be
                // able to make that overflow.
                *size = cells.min(MAX_SAVED_SIZE);
            }
        }
        sizes
    }

    pub fn is_hidden(&self, side: Side) -> bool {
        match side {
            Side::Left => self.hide_left,
            Side::Right => self.hide_right,
        }
    }

    /// True when `panel` is in a hidden column.
    pub fn hides(&self, panel: Panel) -> bool {
        Side::of(panel).is_some_and(|side| self.is_hidden(side))
    }

    /// Hides the column on `side`, or shows it again.
    pub fn toggle(&mut self, side: Side) {
        match side {
            Side::Left => self.hide_left = !self.hide_left,
            Side::Right => self.hide_right = !self.hide_right,
        }
    }

    /// These sizes with the side columns worked out for `screen`.
    pub fn resolved(&self, screen: Rect) -> Sizes {
        if !self.proportional {
            return *self;
        }
        let share =
            |per_thousand: u32| ((u32::from(screen.width) * per_thousand + 500) / 1000) as u16;
        Sizes {
            proportional: false,
            left: share(LEFT_SHARE).max(MIN_DEFAULT_LEFT),
            right: share(RIGHT_SHARE).max(MIN_DEFAULT_RIGHT),
            ..*self
        }
    }

    /// Lays the regions out on `screen`. Sizes too big for it are reduced for
    /// this layout only, so they come back when the terminal grows again.
    pub fn regions(&self, screen: Rect) -> Regions {
        let sizes = self.resolved(screen).fitted(screen);
        let bar = screen.height.min(1);
        let body_height = body_height(screen);
        let body_y = screen.y + bar;

        // A hidden column takes no room, so its panels come out empty and
        // the graph reaches the edge of the screen.
        let shown = |side: Side, width: u16| if sizes.is_hidden(side) { 0 } else { width };
        let left_width = shown(Side::Left, sizes.left.min(screen.width));
        let right_width = shown(Side::Right, sizes.right.min(screen.width - left_width));
        let center_width = screen.width - left_width - right_width;
        let center_x = screen.x + left_width;

        // Stacks the left column: each panel takes its height from what is left.
        let mut next_y = body_y;
        let mut remaining = body_height;
        let mut stack = |wanted: u16| {
            let height = wanted.min(remaining);
            let area = Rect::new(screen.x, next_y, left_width, height);
            next_y += height;
            remaining -= height;
            area
        };
        let status = stack(sizes.status);
        let branches = stack(sizes.branches);
        let versions = stack(sizes.versions);
        let files = stack(u16::MAX);

        let commands_height = sizes.commands.min(body_height);
        let graph_height = body_height - commands_height;

        Regions {
            top_bar: Rect::new(screen.x, screen.y, screen.width, bar),
            status,
            branches,
            versions,
            files,
            graph: Rect::new(center_x, body_y, center_width, graph_height),
            commands: Rect::new(
                center_x,
                body_y + graph_height,
                center_width,
                commands_height,
            ),
            explorer: Rect::new(center_x + center_width, body_y, right_width, body_height),
            key_bar: Rect::new(
                screen.x,
                body_y + body_height,
                screen.width,
                screen.height - bar - body_height,
            ),
        }
    }

    /// Grows or shrinks `panel`, taking the room from its neighbours.
    pub fn resize(&mut self, panel: Panel, change: Resize, screen: Rect) {
        // A width set by hand starts from what is on screen and stays put.
        if matches!(change, Resize::Wider | Resize::Narrower) {
            *self = self.resolved(screen);
        }
        let in_left_column = Side::of(panel) == Some(Side::Left);
        match (change, panel) {
            (Resize::Wider, _) if in_left_column => self.set_left(self.left + WIDTH_STEP, screen),
            (Resize::Narrower, _) if in_left_column => {
                self.set_left(self.left.saturating_sub(WIDTH_STEP), screen);
            }
            (Resize::Wider, Panel::Explorer) => self.set_right(self.right + WIDTH_STEP, screen),
            (Resize::Narrower, Panel::Explorer) => {
                self.set_right(self.right.saturating_sub(WIDTH_STEP), screen);
            }
            // The graph has no width of its own: it trades with both columns.
            (Resize::Wider, Panel::Graph) => {
                self.set_left(self.left.saturating_sub(1), screen);
                self.set_right(self.right.saturating_sub(1), screen);
            }
            (Resize::Narrower, Panel::Graph) => {
                self.set_left(self.left + 1, screen);
                self.set_right(self.right + 1, screen);
            }

            (Resize::Taller, Panel::Status) => self.set_status(self.status + 1, screen),
            (Resize::Shorter, Panel::Status) => {
                self.set_status(self.status.saturating_sub(1), screen)
            }
            (Resize::Taller, Panel::Branches) => self.set_branches(self.branches + 1, screen),
            (Resize::Shorter, Panel::Branches) => {
                self.set_branches(self.branches.saturating_sub(1), screen);
            }
            (Resize::Taller, Panel::Versions) => self.set_versions(self.versions + 1, screen),
            (Resize::Shorter, Panel::Versions) => {
                self.set_versions(self.versions.saturating_sub(1), screen);
            }
            // Files changed and Graph take the leftover room, so they grow by
            // shrinking the panel on the other side of their border.
            (Resize::Taller, Panel::Files) => {
                self.set_versions(self.versions.saturating_sub(1), screen)
            }
            (Resize::Shorter, Panel::Files) => self.set_versions(self.versions + 1, screen),
            (Resize::Taller, Panel::Graph) => {
                self.set_commands(self.commands.saturating_sub(1), screen)
            }
            (Resize::Shorter, Panel::Graph) => self.set_commands(self.commands + 1, screen),
            // Explorer already takes the full height.
            (Resize::Taller | Resize::Shorter, Panel::Explorer) => {}
            (Resize::Wider | Resize::Narrower, _) => {}
        }
    }

    /// Moves `divider` to the mouse position `to`.
    pub fn drag(&mut self, divider: Divider, to: Position, screen: Rect) {
        let regions = self.regions(screen);
        if matches!(divider, Divider::LeftOfGraph | Divider::RightOfGraph) {
            *self = self.resolved(screen);
        }
        // Distance from `edge` to the mouse, counting the cell under it.
        let through = |edge: u16, mouse: u16| (mouse + 1).saturating_sub(edge);
        match divider {
            Divider::LeftOfGraph => self.set_left(through(screen.x, to.x), screen),
            Divider::RightOfGraph => self.set_right(screen.right().saturating_sub(to.x), screen),
            Divider::BelowStatus => self.set_status(through(regions.status.y, to.y), screen),
            Divider::BelowBranches => self.set_branches(through(regions.branches.y, to.y), screen),
            Divider::BelowVersions => self.set_versions(through(regions.versions.y, to.y), screen),
            Divider::BelowGraph => {
                self.set_commands(regions.commands.bottom().saturating_sub(to.y), screen);
            }
        }
    }

    /// A hidden column keeps the width it had: nothing on screen shows what
    /// a change to it would do.
    fn set_left(&mut self, width: u16, screen: Rect) {
        if self.hide_left {
            return;
        }
        let most = screen.width.saturating_sub(MIN_CENTER_WIDTH + self.right);
        self.left = width.clamp(MIN_SIDE_WIDTH, most.max(MIN_SIDE_WIDTH));
    }

    fn set_right(&mut self, width: u16, screen: Rect) {
        if self.hide_right {
            return;
        }
        let most = screen.width.saturating_sub(MIN_CENTER_WIDTH + self.left);
        self.right = width.clamp(MIN_SIDE_WIDTH, most.max(MIN_SIDE_WIDTH));
    }

    fn set_status(&mut self, height: u16, screen: Rect) {
        self.status = height.clamp(
            MIN_PANEL_HEIGHT,
            left_panel_limit(screen, self.branches + self.versions),
        );
    }

    fn set_branches(&mut self, height: u16, screen: Rect) {
        self.branches = height.clamp(
            MIN_PANEL_HEIGHT,
            left_panel_limit(screen, self.status + self.versions),
        );
    }

    fn set_versions(&mut self, height: u16, screen: Rect) {
        self.versions = height.clamp(
            MIN_PANEL_HEIGHT,
            left_panel_limit(screen, self.status + self.branches),
        );
    }

    fn set_commands(&mut self, height: u16, screen: Rect) {
        let most = body_height(screen).saturating_sub(MIN_GRAPH_HEIGHT);
        self.commands = height.clamp(MIN_PANEL_HEIGHT, most.max(MIN_PANEL_HEIGHT));
    }

    /// These sizes squeezed into `screen`, giving up room from the right
    /// column first and from the lower panels first.
    fn fitted(mut self, screen: Rect) -> Self {
        let widest_side = screen
            .width
            .saturating_sub(MIN_CENTER_WIDTH + MIN_SIDE_WIDTH);
        self.right = self
            .right
            .clamp(MIN_SIDE_WIDTH, widest_side.max(MIN_SIDE_WIDTH));
        self.set_left(self.left, screen);

        self.status = self.status.clamp(
            MIN_PANEL_HEIGHT,
            left_panel_limit(screen, 2 * MIN_PANEL_HEIGHT),
        );
        self.branches = self.branches.clamp(
            MIN_PANEL_HEIGHT,
            left_panel_limit(screen, self.status + MIN_PANEL_HEIGHT),
        );
        self.set_versions(self.versions, screen);
        self.set_commands(self.commands, screen);
        self
    }
}

/// Rows between the top bar and the key bar.
fn body_height(screen: Rect) -> u16 {
    screen.height.saturating_sub(2)
}

/// Tallest a left panel can be while `others` rows go to its neighbours and
/// Files changed keeps its minimum.
fn left_panel_limit(screen: Rect, others: u16) -> u16 {
    body_height(screen)
        .saturating_sub(others + MIN_PANEL_HEIGHT)
        .max(MIN_PANEL_HEIGHT)
}

/// The divider under the mouse position `at`, if any. A border shared by two
/// panels is two cells thick, one drawn by each, and both count.
pub fn divider_at(regions: &Regions, at: Position) -> Option<Divider> {
    let on_edge =
        |end: u16, start: u16, value: u16| end > 0 && (value == end - 1 || value == start);
    let body = regions.status.y..regions.explorer.bottom();
    if !body.contains(&at.y) {
        return None;
    }

    // A hidden column is empty: the graph ends at the screen, not at a
    // border shared with it.
    if !regions.status.is_empty() && on_edge(regions.status.right(), regions.graph.x, at.x) {
        return Some(Divider::LeftOfGraph);
    }
    if !regions.explorer.is_empty() && on_edge(regions.graph.right(), regions.explorer.x, at.x) {
        return Some(Divider::RightOfGraph);
    }

    if (regions.status.x..regions.status.right()).contains(&at.x) {
        let stacked = [
            (regions.status, regions.branches, Divider::BelowStatus),
            (regions.branches, regions.versions, Divider::BelowBranches),
            (regions.versions, regions.files, Divider::BelowVersions),
        ];
        return stacked
            .into_iter()
            .find(|(above, below, _)| on_edge(above.bottom(), below.y, at.y))
            .map(|(_, _, divider)| divider);
    }
    if (regions.graph.x..regions.graph.right()).contains(&at.x)
        && on_edge(regions.graph.bottom(), regions.commands.y, at.y)
    {
        return Some(Divider::BelowGraph);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect::new(0, 0, 140, 40);

    /// The terminal of the reference screenshot the proportions come from.
    const FULL_SCREEN: Rect = Rect::new(0, 0, 264, 57);

    #[test]
    fn default_columns_follow_the_proportions_of_the_reference_screen() {
        let regions = Sizes::default().regions(FULL_SCREEN);

        assert_eq!(regions.status.width, 78);
        assert_eq!(regions.graph.width, 140);
        assert_eq!(regions.explorer.width, 46);
        // Heights are fixed: they hold a known number of lines.
        let heights = [
            regions.status,
            regions.branches,
            regions.versions,
            regions.files,
        ]
        .map(|r| r.height);
        assert_eq!(heights, [6, 12, 6, 31]);
        assert_eq!((regions.graph.height, regions.commands.height), (48, 7));
    }

    #[test]
    fn default_columns_keep_a_usable_width_on_a_narrow_screen() {
        let regions = Sizes::default().regions(Rect::new(0, 0, 100, 40));

        // 29.5% of 100 columns, and the Explorer at its 36-column floor.
        assert_eq!(regions.status.width, 30);
        assert_eq!(regions.explorer.width, 36);
        assert_eq!(regions.graph.width, 34);
    }

    #[test]
    fn columns_resized_by_hand_stop_following_the_screen() {
        let mut by_key = Sizes::default();
        by_key.resize(Panel::Explorer, Resize::Wider, FULL_SCREEN);
        let mut by_mouse = Sizes::default();
        by_mouse.drag(Divider::LeftOfGraph, Position::new(59, 10), FULL_SCREEN);

        let smaller = Rect::new(0, 0, 200, 50);

        assert_eq!(by_key.regions(smaller).explorer.width, 48);
        assert_eq!(by_key.regions(smaller).status.width, 78);
        assert_eq!(by_mouse.regions(smaller).status.width, 60);
        assert_eq!(by_mouse.regions(smaller).explorer.width, 46);
    }

    #[test]
    fn changing_a_height_keeps_the_columns_following_the_screen() {
        let mut sizes = Sizes::default();
        sizes.resize(Panel::Status, Resize::Taller, FULL_SCREEN);
        sizes.drag(Divider::BelowGraph, Position::new(100, 30), FULL_SCREEN);

        let regions = sizes.regions(Rect::new(0, 0, 200, 50));

        assert_eq!(regions.status.width, 59);
        assert_eq!(regions.explorer.width, 36);
        assert_eq!(regions.status.height, 7);
    }

    fn sizes_after(panel: Panel, changes: &[Resize]) -> Sizes {
        let mut sizes = Sizes::default();
        for change in changes {
            sizes.resize(panel, *change, SCREEN);
        }
        sizes
    }

    #[test]
    fn default_layout_follows_the_mockup() {
        let regions = Sizes::default().regions(SCREEN);

        assert_eq!(regions.top_bar, Rect::new(0, 0, 140, 1));
        assert_eq!(regions.key_bar, Rect::new(0, 39, 140, 1));
        assert_eq!(regions.status, Rect::new(0, 1, 41, 6));
        assert_eq!(regions.branches, Rect::new(0, 7, 41, 12));
        assert_eq!(regions.versions, Rect::new(0, 19, 41, 6));
        assert_eq!(regions.files, Rect::new(0, 25, 41, 14));
        assert_eq!(regions.graph, Rect::new(41, 1, 63, 31));
        assert_eq!(regions.commands, Rect::new(41, 32, 63, 7));
        assert_eq!(regions.explorer, Rect::new(104, 1, 36, 38));
    }

    #[test]
    fn wider_and_narrower_change_the_column_of_the_focused_panel() {
        let default = Sizes::default().resolved(SCREEN);

        assert_eq!(
            sizes_after(Panel::Branches, &[Resize::Wider]).left,
            default.left + 2
        );
        assert_eq!(
            sizes_after(Panel::Files, &[Resize::Narrower]).left,
            default.left - 2
        );
        assert_eq!(
            sizes_after(Panel::Explorer, &[Resize::Wider]).right,
            default.right + 2
        );
        assert_eq!(
            sizes_after(Panel::Explorer, &[Resize::Narrower]).right,
            default.right - 2
        );
    }

    #[test]
    fn graph_grows_by_taking_from_both_side_columns() {
        let default = Sizes::default().resolved(SCREEN);

        let wider = sizes_after(Panel::Graph, &[Resize::Wider]);
        assert_eq!(
            (wider.left, wider.right),
            (default.left - 1, default.right - 1)
        );

        let narrower = sizes_after(Panel::Graph, &[Resize::Narrower]);
        assert_eq!(
            (narrower.left, narrower.right),
            (default.left + 1, default.right + 1)
        );
    }

    #[test]
    fn taller_and_shorter_change_the_height_of_the_focused_panel() {
        let default = Sizes::default().resolved(SCREEN);

        assert_eq!(
            sizes_after(Panel::Status, &[Resize::Taller]).status,
            default.status + 1
        );
        assert_eq!(
            sizes_after(Panel::Branches, &[Resize::Shorter]).branches,
            default.branches - 1
        );
        assert_eq!(
            sizes_after(Panel::Versions, &[Resize::Taller]).versions,
            default.versions + 1
        );
        // Files changed and Graph take the leftover room: they grow by
        // shrinking the panel they share a border with.
        assert_eq!(
            sizes_after(Panel::Files, &[Resize::Taller]).versions,
            default.versions - 1
        );
        assert_eq!(
            sizes_after(Panel::Graph, &[Resize::Taller]).commands,
            default.commands - 1
        );
        assert_eq!(
            sizes_after(Panel::Graph, &[Resize::Shorter]).commands,
            default.commands + 1
        );
        // Explorer already takes the full height.
        assert_eq!(
            sizes_after(Panel::Explorer, &[Resize::Taller]),
            Sizes::default()
        );
    }

    #[test]
    fn resizing_stops_at_the_limits() {
        let narrowest = sizes_after(Panel::Status, &[Resize::Narrower; 40]);
        assert_eq!(narrowest.left, MIN_SIDE_WIDTH);

        let widest = sizes_after(Panel::Status, &[Resize::Wider; 80]);
        assert_eq!(widest.left, SCREEN.width - MIN_CENTER_WIDTH - widest.right);

        let shortest = sizes_after(Panel::Branches, &[Resize::Shorter; 40]);
        assert_eq!(shortest.branches, MIN_PANEL_HEIGHT);

        // 38 body rows; Status, Versions and Files changed keep their room.
        let tallest = sizes_after(Panel::Branches, &[Resize::Taller; 80]);
        assert_eq!(
            tallest.branches,
            38 - tallest.status - tallest.versions - MIN_PANEL_HEIGHT
        );

        let graph = sizes_after(Panel::Graph, &[Resize::Shorter; 80]);
        assert_eq!(graph.commands, 38 - MIN_GRAPH_HEIGHT);
        let commands = sizes_after(Panel::Graph, &[Resize::Taller; 80]);
        assert_eq!(commands.commands, MIN_PANEL_HEIGHT);
    }

    #[test]
    fn dragging_a_vertical_divider_moves_the_column_edge_to_the_mouse() {
        let mut sizes = Sizes::default();

        sizes.drag(Divider::LeftOfGraph, Position::new(45, 10), SCREEN);
        assert_eq!(sizes.regions(SCREEN).status.right(), 46);

        sizes.drag(Divider::RightOfGraph, Position::new(90, 10), SCREEN);
        assert_eq!(sizes.regions(SCREEN).explorer.x, 90);
        assert_eq!(sizes.right, 50);
    }

    #[test]
    fn dragging_a_horizontal_divider_moves_the_panel_edge_to_the_mouse() {
        let mut sizes = Sizes::default();

        sizes.drag(Divider::BelowStatus, Position::new(5, 9), SCREEN);
        assert_eq!(sizes.status, 9);
        sizes.drag(Divider::BelowBranches, Position::new(5, 15), SCREEN);
        assert_eq!(sizes.regions(SCREEN).branches.bottom(), 16);
        sizes.drag(Divider::BelowVersions, Position::new(5, 25), SCREEN);
        assert_eq!(sizes.regions(SCREEN).versions.bottom(), 26);
        sizes.drag(Divider::BelowGraph, Position::new(60, 20), SCREEN);
        assert_eq!(sizes.regions(SCREEN).commands.y, 20);
    }

    #[test]
    fn dragging_past_a_limit_stops_at_the_limit() {
        let mut sizes = Sizes::default();

        sizes.drag(Divider::LeftOfGraph, Position::new(0, 10), SCREEN);
        assert_eq!(sizes.left, MIN_SIDE_WIDTH);
        sizes.drag(Divider::LeftOfGraph, Position::new(139, 10), SCREEN);
        assert_eq!(sizes.left, SCREEN.width - MIN_CENTER_WIDTH - sizes.right);
        sizes.drag(Divider::BelowGraph, Position::new(60, 0), SCREEN);
        assert_eq!(sizes.commands, 38 - MIN_GRAPH_HEIGHT);
    }

    #[test]
    fn dividers_are_found_on_either_side_of_a_shared_border() {
        let regions = Sizes::default().regions(SCREEN);
        let at = |x, y| divider_at(&regions, Position::new(x, y));

        assert_eq!(at(40, 10), Some(Divider::LeftOfGraph));
        assert_eq!(at(41, 10), Some(Divider::LeftOfGraph));
        assert_eq!(at(103, 20), Some(Divider::RightOfGraph));
        assert_eq!(at(104, 20), Some(Divider::RightOfGraph));
        assert_eq!(at(10, 6), Some(Divider::BelowStatus));
        assert_eq!(at(10, 7), Some(Divider::BelowStatus));
        assert_eq!(at(10, 18), Some(Divider::BelowBranches));
        assert_eq!(at(10, 25), Some(Divider::BelowVersions));
        assert_eq!(at(60, 31), Some(Divider::BelowGraph));
        assert_eq!(at(60, 32), Some(Divider::BelowGraph));
    }

    #[test]
    fn no_divider_inside_a_panel_or_on_the_bars() {
        let regions = Sizes::default().regions(SCREEN);
        let at = |x, y| divider_at(&regions, Position::new(x, y));

        assert_eq!(at(10, 3), None);
        assert_eq!(at(60, 15), None);
        assert_eq!(at(120, 20), None);
        assert_eq!(at(40, 0), None);
        assert_eq!(at(41, 39), None);
    }

    /// Sizes that differ from the defaults in every field.
    fn custom_sizes() -> Sizes {
        Sizes {
            proportional: false,
            left: 60,
            right: 52,
            status: 4,
            branches: 9,
            versions: 8,
            commands: 5,
            hide_left: true,
            hide_right: true,
        }
    }

    #[test]
    fn sizes_are_written_as_one_key_value_line_each() {
        assert_eq!(
            custom_sizes().to_text(),
            "proportional=false\nleft=60\nright=52\nstatus=4\nbranches=9\nversions=8\ncommands=5\n\
             hide_left=true\nhide_right=true\n"
        );
    }

    #[test]
    fn file_written_before_columns_could_be_hidden_still_loads() {
        let text =
            "proportional=false\nleft=60\nright=52\nstatus=4\nbranches=9\nversions=8\ncommands=5\n";

        assert_eq!(
            Sizes::from_text(text),
            Sizes {
                hide_left: false,
                hide_right: false,
                ..custom_sizes()
            }
        );
    }

    #[test]
    fn hidden_columns_are_read_one_by_one_and_a_bad_value_shows_the_column() {
        let sizes = Sizes::from_text("hide_right = true\nhide_left=perhaps\n");

        assert_eq!(
            sizes,
            Sizes {
                hide_right: true,
                ..Sizes::default()
            }
        );
    }

    fn hiding(sides: &[Side]) -> Sizes {
        let mut sizes = Sizes::default();
        for side in sides {
            sizes.toggle(*side);
        }
        sizes
    }

    #[test]
    fn hidden_column_gives_its_room_to_the_graph() {
        let shown = Sizes::default().regions(SCREEN);

        let left = hiding(&[Side::Left]).regions(SCREEN);
        assert_eq!(left.graph, Rect::new(0, 1, 41 + 63, 31));
        assert_eq!(left.commands, Rect::new(0, 32, 41 + 63, 7));
        assert_eq!(left.explorer, shown.explorer);
        for hidden in [left.status, left.branches, left.versions, left.files] {
            assert!(hidden.is_empty(), "{hidden:?}");
        }

        let right = hiding(&[Side::Right]).regions(SCREEN);
        assert_eq!(right.graph, Rect::new(41, 1, 63 + 36, 31));
        assert_eq!(right.status, shown.status);
        assert!(right.explorer.is_empty());

        let both = hiding(&[Side::Left, Side::Right]).regions(SCREEN);
        assert_eq!(both.graph, Rect::new(0, 1, 140, 31));
        assert_eq!(both.key_bar, shown.key_bar);
    }

    #[test]
    fn showing_a_column_again_brings_its_size_back() {
        let mut sizes = Sizes::default();
        sizes.drag(Divider::LeftOfGraph, Position::new(59, 10), SCREEN);
        let before = sizes.regions(SCREEN);

        sizes.toggle(Side::Left);
        assert!(sizes.is_hidden(Side::Left) && !sizes.is_hidden(Side::Right));
        assert!(sizes.hides(Panel::Branches) && !sizes.hides(Panel::Explorer));
        assert!(!sizes.hides(Panel::Graph));
        sizes.toggle(Side::Left);

        assert_eq!(sizes.regions(SCREEN), before);
        assert_eq!(sizes.left, 60);
    }

    #[test]
    fn hidden_column_has_no_panel_and_no_border_to_drag() {
        let regions = hiding(&[Side::Left, Side::Right]).regions(SCREEN);

        for y in 1..39 {
            for x in [0, 1, 40, 41, 103, 104, 138, 139] {
                let at = Position::new(x, y);
                let found = divider_at(&regions, at);
                assert!(
                    matches!(found, None | Some(Divider::BelowGraph)),
                    "{at:?}: {found:?}"
                );
                assert!(matches!(regions.panel_at(at), None | Some(Panel::Graph)));
            }
        }
        // The border under the graph is still there, now across the screen.
        assert_eq!(
            divider_at(&regions, Position::new(5, 31)),
            Some(Divider::BelowGraph)
        );
    }

    #[test]
    fn hidden_column_is_left_alone_by_resizing_and_dragging() {
        let mut sizes = hiding(&[Side::Right]).resolved(SCREEN);
        let before = sizes;

        sizes.resize(Panel::Explorer, Resize::Wider, SCREEN);
        sizes.drag(Divider::RightOfGraph, Position::new(90, 10), SCREEN);
        assert_eq!(sizes, before);

        // The graph trades width only with the column that is shown.
        sizes.resize(Panel::Graph, Resize::Wider, SCREEN);
        assert_eq!((sizes.left, sizes.right), (before.left - 1, before.right));
    }

    #[test]
    fn column_buttons_sit_at_both_ends_of_the_top_border_of_the_graph() {
        let regions = Sizes::default().regions(SCREEN);

        assert_eq!(regions.column_button(Side::Left), Rect::new(42, 1, 3, 1));
        assert_eq!(regions.column_button(Side::Right), Rect::new(100, 1, 3, 1));
        assert_eq!(regions.button_at(Position::new(43, 1)), Some(Side::Left));
        assert_eq!(regions.button_at(Position::new(102, 1)), Some(Side::Right));
        assert_eq!(regions.button_at(Position::new(43, 2)), None);
        assert_eq!(regions.button_at(Position::new(60, 1)), None);
        // The corners belong to the borders that are dragged.
        assert_eq!(regions.button_at(Position::new(41, 1)), None);
        assert_eq!(regions.button_at(Position::new(103, 1)), None);
    }

    #[test]
    fn graph_too_narrow_for_two_buttons_has_none() {
        let mut regions = Sizes::default().regions(SCREEN);
        regions.graph.width = 8;

        assert!(regions.column_button(Side::Left).is_empty());
        assert_eq!(regions.button_at(Position::new(43, 1)), None);
    }

    #[test]
    fn sizes_survive_being_written_and_read_back() {
        for sizes in [Sizes::default(), custom_sizes()] {
            assert_eq!(Sizes::from_text(&sizes.to_text()), sizes);
        }
    }

    #[test]
    fn missing_keys_keep_their_defaults() {
        let sizes = Sizes::from_text("right=52\ncommands=5\n");

        assert_eq!(
            sizes,
            Sizes {
                right: 52,
                commands: 5,
                ..Sizes::default()
            }
        );
        assert_eq!(Sizes::from_text(""), Sizes::default());
    }

    #[test]
    fn unknown_keys_and_lines_that_are_not_sizes_are_ignored() {
        let text = "theme=dark\nleft=60\n\nnot a size\n# a note\nzoom=3\nstatus=4\n";

        assert_eq!(
            Sizes::from_text(text),
            Sizes {
                left: 60,
                status: 4,
                ..Sizes::default()
            }
        );
    }

    #[test]
    fn values_that_cannot_be_read_keep_their_defaults() {
        let text = "left=wide\nright=-3\nstatus=\nproportional=maybe\nbranches=9\n";

        assert_eq!(
            Sizes::from_text(text),
            Sizes {
                branches: 9,
                ..Sizes::default()
            }
        );
    }

    #[test]
    fn spaces_around_keys_and_values_do_not_matter() {
        let sizes = Sizes::from_text("  left = 60 \r\nproportional =false\n");

        assert_eq!(
            sizes,
            Sizes {
                proportional: false,
                left: 60,
                ..Sizes::default()
            }
        );
    }

    #[test]
    fn sizes_too_big_for_any_screen_still_lay_out_and_resize() {
        let text = "proportional=false\nleft=65535\nright=65535\nstatus=65535\nbranches=65535\nversions=65535\ncommands=65535\n";
        let mut sizes = Sizes::from_text(text);

        let regions = sizes.regions(SCREEN);
        assert!(regions.graph.width >= MIN_CENTER_WIDTH);
        assert!(regions.files.height >= MIN_PANEL_HEIGHT);
        for panel in Panel::ALL {
            for change in [
                Resize::Wider,
                Resize::Taller,
                Resize::Narrower,
                Resize::Shorter,
            ] {
                sizes.resize(panel, change, SCREEN);
            }
        }
        assert_eq!(sizes.regions(SCREEN).key_bar.height, 1);
    }

    #[test]
    fn panel_at_finds_the_panel_under_the_mouse_border_included() {
        let regions = Sizes::default().regions(SCREEN);

        for panel in Panel::ALL {
            let area = regions.of(panel);
            let corner = Position::new(area.x, area.y);
            let middle = Position::new(area.x + area.width / 2, area.y + area.height / 2);
            assert_eq!(regions.panel_at(corner), Some(panel));
            assert_eq!(regions.panel_at(middle), Some(panel));
        }
    }

    #[test]
    fn no_panel_on_the_bars_or_on_the_commands_menu() {
        let regions = Sizes::default().regions(SCREEN);

        for area in [regions.top_bar, regions.key_bar, regions.commands] {
            let middle = Position::new(area.x + area.width / 2, area.y + area.height / 2);
            assert_eq!(regions.panel_at(middle), None);
        }
    }

    #[test]
    fn screen_too_small_shrinks_the_layout_but_keeps_the_sizes() {
        let sizes = Sizes::default();
        let small = Rect::new(0, 0, 60, 12);

        let regions = sizes.regions(small);

        assert_eq!(
            regions.status.width + regions.graph.width + regions.explorer.width,
            60
        );
        assert!(regions.files.bottom() <= 11 && regions.commands.bottom() <= 11);
        assert_eq!(sizes, Sizes::default());
    }
}
