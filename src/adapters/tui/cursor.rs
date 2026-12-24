//! The cursor of a list that may not fit its panel, and the rows in view.

use super::panels::Panel;

/// Where the user is in a list and which part of it is drawn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cursor {
    /// Row the cursor is on.
    pub row: usize,
    /// First row drawn.
    pub scroll: usize,
}

impl Cursor {
    /// Moves the cursor `rows` down, or up when negative, stopping at the
    /// ends of a list of `len` rows.
    pub fn move_by(&mut self, rows: isize, len: usize) {
        let last = len.saturating_sub(1);
        self.row = self.row.saturating_add_signed(rows).min(last);
    }

    /// Puts the cursor on `row`, or on the last row when the list is shorter.
    pub fn move_to(&mut self, row: usize, len: usize) {
        self.row = row.min(len.saturating_sub(1));
    }

    /// Moves the view `rows` down, or up when negative, the way the mouse
    /// wheel does. The cursor follows only as far as it must to stay in view.
    pub fn scroll_by(&mut self, rows: isize, len: usize, height: usize) {
        if height == 0 || len == 0 {
            return;
        }
        let furthest = len.saturating_sub(height);
        self.scroll = self.scroll.saturating_add_signed(rows).min(furthest);
        let last_drawn = (self.scroll + height - 1).min(len - 1);
        self.row = self.row.clamp(self.scroll, last_drawn);
    }

    /// Keeps the cursor inside a list of `len` rows and the view on the
    /// cursor, for a panel that draws `height` rows. The view never runs
    /// past the end of a list that could fill it.
    pub fn fit(&mut self, len: usize, height: usize) {
        self.row = self.row.min(len.saturating_sub(1));
        if self.row < self.scroll {
            self.scroll = self.row;
        } else if height > 0 && self.row >= self.scroll + height {
            self.scroll = self.row + 1 - height;
        }
        self.scroll = self.scroll.min(len.saturating_sub(height.max(1)));
    }

    /// The row drawn `offset` rows below the top of the view, when the list
    /// reaches that far.
    pub fn row_at(&self, offset: usize, len: usize) -> Option<usize> {
        Some(self.scroll + offset).filter(|row| *row < len)
    }

    /// Moves the cursor off a row that cannot hold it, such as a heading:
    /// onwards in the direction it was moving, or back when the list ends
    /// before a free row.
    pub fn skip(&mut self, forward: bool, len: usize, blocked: impl Fn(usize) -> bool) {
        if !blocked(self.row) {
            return;
        }
        let free = |row: &usize| !blocked(*row);
        let below = (self.row..len).find(free);
        let above = (0..self.row.min(len)).rev().find(free);
        let found = if forward {
            below.or(above)
        } else {
            above.or(below)
        };
        self.row = found.unwrap_or(self.row);
    }
}

/// The cursor of every panel that lists rows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cursors {
    pub branches: Cursor,
    pub versions: Cursor,
    pub files: Cursor,
    pub explorer: Cursor,
}

impl Cursors {
    /// The cursor of `panel`, or `None` for a panel that lists nothing.
    pub fn of(&mut self, panel: Panel) -> Option<&mut Cursor> {
        match panel {
            Panel::Branches => Some(&mut self.branches),
            Panel::Versions => Some(&mut self.versions),
            Panel::Files => Some(&mut self.files),
            Panel::Explorer => Some(&mut self.explorer),
            Panel::Graph | Panel::Status => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(row: usize, scroll: usize) -> Cursor {
        Cursor { row, scroll }
    }

    #[test]
    fn cursor_moves_and_stops_at_both_ends_of_the_list() {
        let mut cursor = Cursor::default();

        cursor.move_by(-1, 5);
        assert_eq!(cursor.row, 0);
        cursor.move_by(2, 5);
        assert_eq!(cursor.row, 2);
        cursor.move_by(10, 5);
        assert_eq!(cursor.row, 4);
        cursor.move_to(1, 5);
        assert_eq!(cursor.row, 1);
        cursor.move_to(9, 5);
        assert_eq!(cursor.row, 4);
    }

    #[test]
    fn cursor_of_an_empty_list_stays_on_the_first_row() {
        let mut cursor = Cursor::default();

        cursor.move_by(3, 0);
        cursor.move_to(2, 0);
        cursor.scroll_by(3, 0, 4);
        cursor.fit(0, 4);

        assert_eq!(cursor, at(0, 0));
        assert_eq!(cursor.row_at(0, 0), None);
    }

    #[test]
    fn view_follows_the_cursor_just_enough_to_show_it() {
        let mut cursor = at(7, 0);

        cursor.fit(10, 4);
        assert_eq!(cursor, at(7, 4));

        cursor.move_to(5, 10);
        cursor.fit(10, 4);
        assert_eq!(cursor, at(5, 4), "already in view: the list does not move");

        cursor.move_to(1, 10);
        cursor.fit(10, 4);
        assert_eq!(cursor, at(1, 1));
    }

    #[test]
    fn view_fills_the_panel_again_when_the_list_or_the_panel_changes() {
        let mut cursor = at(9, 6);

        // The panel grew to eight rows: the last ten rows no longer need a
        // view that starts at the seventh.
        cursor.fit(10, 8);
        assert_eq!(cursor, at(9, 2));

        // The list shrank under the cursor.
        cursor.fit(3, 8);
        assert_eq!(cursor, at(2, 0));
    }

    #[test]
    fn wheel_moves_the_view_and_drags_the_cursor_along() {
        let mut cursor = at(0, 0);

        cursor.scroll_by(3, 10, 4);
        assert_eq!(cursor, at(3, 3));

        cursor.scroll_by(3, 10, 4);
        cursor.scroll_by(3, 10, 4);
        assert_eq!(cursor, at(6, 6), "stops when the last row is in view");

        cursor.move_to(9, 10);
        cursor.scroll_by(-1, 10, 4);
        assert_eq!(cursor, at(8, 5), "the cursor stays on the last row drawn");

        cursor.scroll_by(-1, 10, 4);
        cursor.scroll_by(1, 10, 4);
        assert_eq!(cursor, at(7, 5), "inside the view the cursor does not move");
    }

    #[test]
    fn wheel_does_nothing_in_a_list_that_fits() {
        let mut cursor = at(1, 0);

        cursor.scroll_by(3, 3, 8);

        assert_eq!(cursor, at(1, 0));
    }

    #[test]
    fn row_at_counts_from_the_top_of_the_view() {
        let cursor = at(0, 4);

        assert_eq!(cursor.row_at(0, 10), Some(4));
        assert_eq!(cursor.row_at(5, 10), Some(9));
        assert_eq!(cursor.row_at(6, 10), None);
    }

    #[test]
    fn skip_leaves_a_blocked_row_in_the_direction_of_travel() {
        // Rows 0 and 3 are headings.
        let heading = |row: usize| row == 0 || row == 3;
        let moved = |row: usize, forward: bool| {
            let mut cursor = at(row, 0);
            cursor.skip(forward, 6, heading);
            cursor.row
        };

        assert_eq!(moved(3, true), 4);
        assert_eq!(moved(3, false), 2);
        assert_eq!(moved(0, false), 1, "nothing above: the next row below");
        assert_eq!(moved(2, false), 2, "a free row is kept");
    }
}
