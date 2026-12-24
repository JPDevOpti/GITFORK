use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use super::{Panel, bordered, draw_rows, fit, rows_area, with_position};
use crate::adapters::tui::cursor::Cursor;
use crate::adapters::tui::theme::Theme;
use crate::app::Snapshot;
use crate::domain::{Branch, BranchKind};

/// One row of the list. The cursor only ever rests on a branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row<'a> {
    Heading(&'static str),
    Branch(&'a Branch),
}

impl Row<'_> {
    pub fn is_heading(&self) -> bool {
        matches!(self, Row::Heading(_))
    }

    fn is_current_branch(&self) -> bool {
        matches!(self, Row::Branch(branch) if branch.is_head)
    }
}

/// The local branches under their heading, then the remote ones under
/// theirs. A kind without branches gets no heading.
pub fn rows(snapshot: &Snapshot) -> Vec<Row<'_>> {
    let mut rows = Vec::new();
    for (kind, heading) in [(BranchKind::Local, "LOCAL"), (BranchKind::Remote, "REMOTE")] {
        let mut branches = snapshot
            .branches
            .iter()
            .filter(|branch| branch.kind == kind)
            .peekable();
        if branches.peek().is_some() {
            rows.push(Row::Heading(heading));
            rows.extend(branches.map(Row::Branch));
        }
    }
    rows
}

/// Row the cursor starts on: the checked-out branch, or the first branch
/// when HEAD is detached.
pub fn starting_row(rows: &[Row]) -> usize {
    rows.iter()
        .position(Row::is_current_branch)
        .or_else(|| rows.iter().position(|row| !row.is_heading()))
        .unwrap_or(0)
}

/// Local and remote branches, with the checked-out one marked. The band
/// across the panel is the cursor while the panel is focused, and the
/// checked-out branch otherwise.
pub fn render(
    frame: &mut Frame,
    area: Rect,
    focused: bool,
    snapshot: &Snapshot,
    rows: &[Row],
    cursor: Cursor,
    theme: &Theme,
) {
    let list = rows_area(Panel::Branches, area);
    // The position counts branches: a heading is a row but not a place.
    let is_branch = |row: &&Row| !row.is_heading();
    let position = rows.iter().take(cursor.row).filter(is_branch).count();
    let branches = rows.iter().filter(is_branch).count();
    let block = bordered(Panel::Branches.title(), focused, theme);
    frame.render_widget(
        with_position(block, (position, branches), rows.len(), list),
        area,
    );
    let dim = Style::new().fg(theme.dim);
    if rows.is_empty() {
        frame.render_widget(Line::styled("no branches yet", dim), list);
        return;
    }

    let width = usize::from(list.width);
    let highlighted = if focused {
        Some(cursor.row)
    } else {
        rows.iter().position(Row::is_current_branch)
    };
    draw_rows(
        frame,
        list,
        (rows.len(), cursor.scroll),
        highlighted,
        theme,
        |row| match rows[row] {
            Row::Heading(text) => Line::styled(text, dim),
            Row::Branch(branch) => branch_line(branch, snapshot, width, theme),
        },
    );
}

/// A dot in the color of the branch's lane, then its name. The current
/// branch is starred and bold.
fn branch_line<'a>(branch: &Branch, snapshot: &Snapshot, width: usize, theme: &Theme) -> Line<'a> {
    let dot_color = snapshot
        .index_of(&branch.target)
        .map_or(theme.dim, |position| {
            theme.lane(snapshot.rows[position].lane)
        });
    let dot = Span::styled("● ", Style::new().fg(dot_color));

    let name = if branch.is_head {
        Span::styled(
            fit(&format!("* {}", branch.name), width.saturating_sub(2)),
            Style::new().add_modifier(Modifier::BOLD),
        )
    } else {
        Span::raw(fit(&branch.name, width.saturating_sub(2)))
    };
    Line::from(vec![dot, name])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::testing::{FakeRepository, local, remote, sample_repository};

    fn snapshot(repository: &FakeRepository) -> Snapshot {
        Snapshot::load(repository, 100).unwrap()
    }

    fn names(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .map(|row| match row {
                Row::Heading(text) => format!("[{text}]"),
                Row::Branch(branch) => branch.name.clone(),
            })
            .collect()
    }

    #[test]
    fn rows_put_each_kind_of_branch_under_its_heading() {
        let snapshot = snapshot(&sample_repository());

        let rows = rows(&snapshot);

        assert_eq!(
            names(&rows),
            [
                "[LOCAL]",
                "develop",
                "main",
                "[REMOTE]",
                "origin/develop",
                "origin/main"
            ]
        );
        assert_eq!(starting_row(&rows), 1);
    }

    #[test]
    fn kind_without_branches_gets_no_heading() {
        let mut repository = sample_repository();
        repository.branches = vec![remote("origin/main", "m2")];
        let snapshot = snapshot(&repository);

        assert_eq!(names(&rows(&snapshot)), ["[REMOTE]", "origin/main"]);
        assert!(rows(&Snapshot::default()).is_empty());
    }

    #[test]
    fn cursor_starts_on_the_first_branch_when_head_is_detached() {
        let mut repository = sample_repository();
        repository.branches = vec![local("main", "m2", false), remote("origin/main", "m2")];
        let snapshot = snapshot(&repository);

        assert_eq!(starting_row(&rows(&snapshot)), 1);
        assert_eq!(starting_row(&[]), 0);
    }
}
