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

/// The sizes the user can change. Everything else takes the room left over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sizes {
    pub left: u16,
    pub right: u16,
    pub status: u16,
    pub branches: u16,
    pub versions: u16,
    pub commands: u16,
}

impl Default for Sizes {
    fn default() -> Self {
        Self {
            left: 32,
            right: 36,
            status: 5,
            branches: 12,
            versions: 6,
            commands: 7,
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
    /// Lays the regions out on `screen`. Sizes too big for it are reduced for
    /// this layout only, so they come back when the terminal grows again.
    pub fn regions(&self, screen: Rect) -> Regions {
        let sizes = self.fitted(screen);
        let bar = screen.height.min(1);
        let body_height = body_height(screen);
        let body_y = screen.y + bar;

        let left_width = sizes.left.min(screen.width);
        let right_width = sizes.right.min(screen.width - left_width);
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
        let in_left_column = matches!(
            panel,
            Panel::Status | Panel::Branches | Panel::Versions | Panel::Files
        );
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

    fn set_left(&mut self, width: u16, screen: Rect) {
        let most = screen.width.saturating_sub(MIN_CENTER_WIDTH + self.right);
        self.left = width.clamp(MIN_SIDE_WIDTH, most.max(MIN_SIDE_WIDTH));
    }

    fn set_right(&mut self, width: u16, screen: Rect) {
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

    if on_edge(regions.status.right(), regions.graph.x, at.x) {
        return Some(Divider::LeftOfGraph);
    }
    if on_edge(regions.graph.right(), regions.explorer.x, at.x) {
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
        assert_eq!(regions.status, Rect::new(0, 1, 32, 5));
        assert_eq!(regions.branches, Rect::new(0, 6, 32, 12));
        assert_eq!(regions.versions, Rect::new(0, 18, 32, 6));
        assert_eq!(regions.files, Rect::new(0, 24, 32, 15));
        assert_eq!(regions.graph, Rect::new(32, 1, 72, 31));
        assert_eq!(regions.commands, Rect::new(32, 32, 72, 7));
        assert_eq!(regions.explorer, Rect::new(104, 1, 36, 38));
    }

    #[test]
    fn wider_and_narrower_change_the_column_of_the_focused_panel() {
        let default = Sizes::default();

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
        let default = Sizes::default();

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
        let default = Sizes::default();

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
        assert_eq!(sizes_after(Panel::Explorer, &[Resize::Taller]), default);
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

        assert_eq!(at(31, 10), Some(Divider::LeftOfGraph));
        assert_eq!(at(32, 10), Some(Divider::LeftOfGraph));
        assert_eq!(at(103, 20), Some(Divider::RightOfGraph));
        assert_eq!(at(104, 20), Some(Divider::RightOfGraph));
        assert_eq!(at(10, 5), Some(Divider::BelowStatus));
        assert_eq!(at(10, 6), Some(Divider::BelowStatus));
        assert_eq!(at(10, 17), Some(Divider::BelowBranches));
        assert_eq!(at(10, 24), Some(Divider::BelowVersions));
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
        assert_eq!(at(31, 0), None);
        assert_eq!(at(32, 39), None);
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
