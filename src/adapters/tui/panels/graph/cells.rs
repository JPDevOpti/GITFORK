use crate::graph::{Lane, Row};

/// One terminal cell of the graph column. `lane` picks the color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub symbol: char,
    pub lane: Option<Lane>,
}

const BLANK: Cell = Cell {
    symbol: ' ',
    lane: None,
};

/// Draws a row with box-drawing characters. Every lane takes two columns: the
/// lane itself and the gap that links it to the next one.
pub fn cells(row: &Row, is_merge: bool) -> Vec<Cell> {
    let column = |lane: Lane| lane.0 * 2;
    let commit = column(row.lane);

    let mut linked: Vec<Lane> = row.joining.iter().chain(&row.forking).copied().collect();
    linked.sort_unstable();
    linked.dedup();

    let widest = row
        .passing
        .iter()
        .chain(&linked)
        .copied()
        .max()
        .map_or(row.lane, |lane| lane.max(row.lane));
    let mut cells = vec![BLANK; column(widest) + 1];

    for &lane in &row.passing {
        cells[column(lane)] = Cell {
            symbol: '│',
            lane: Some(lane),
        };
    }

    // Horizontal links, farthest first so the stretch next to the commit ends
    // up in the color of the nearest lane.
    let mut by_distance = linked.clone();
    by_distance.sort_unstable_by_key(|lane| std::cmp::Reverse(column(*lane).abs_diff(commit)));
    for &lane in &by_distance {
        let (start, end) = (commit.min(column(lane)), commit.max(column(lane)));
        for cell in &mut cells[start + 1..end] {
            *cell = match cell.symbol {
                '│' | '┼' => Cell {
                    symbol: '┼',
                    lane: cell.lane,
                },
                _ => Cell {
                    symbol: '─',
                    lane: Some(lane),
                },
            };
        }
    }

    for &lane in &linked {
        let passes = row.passing.contains(&lane);
        let from_above = passes || row.joining.contains(&lane);
        let goes_below = passes || row.forking.contains(&lane);
        let on_the_right = lane > row.lane;
        // Another link continues past this lane, away from the commit.
        let crossed = linked.iter().any(|other| {
            (*other > row.lane) == on_the_right
                && column(*other).abs_diff(commit) > column(lane).abs_diff(commit)
        });

        let symbol = match (from_above, goes_below, crossed, on_the_right) {
            (true, true, true, _) => '┼',
            (true, true, false, true) => '┤',
            (true, true, false, false) => '├',
            (true, false, true, _) => '┴',
            (true, false, false, true) => '╯',
            (true, false, false, false) => '╰',
            (false, _, true, _) => '┬',
            (false, _, false, true) => '╮',
            (false, _, false, false) => '╭',
        };
        cells[column(lane)] = Cell {
            symbol,
            lane: Some(lane),
        };
    }

    cells[commit] = Cell {
        symbol: if is_merge { '○' } else { '●' },
        lane: Some(row.lane),
    };
    cells
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(lane: usize, passing: &[usize], joining: &[usize], forking: &[usize]) -> Row {
        let lanes = |indexes: &[usize]| indexes.iter().map(|i| Lane(*i)).collect();
        Row {
            lane: Lane(lane),
            passing: lanes(passing),
            joining: lanes(joining),
            forking: lanes(forking),
        }
    }

    fn drawn(row: &Row, is_merge: bool) -> String {
        cells(row, is_merge)
            .iter()
            .map(|cell| cell.symbol)
            .collect()
    }

    #[test]
    fn draws_each_shape_of_the_graph() {
        let cases = [
            ("commit alone", row(0, &[], &[], &[]), false, "●"),
            ("merge commit", row(0, &[], &[], &[]), true, "○"),
            (
                "lane passing on the left",
                row(1, &[0], &[], &[]),
                false,
                "│ ●",
            ),
            (
                "lane passing on the right",
                row(0, &[1], &[], &[]),
                false,
                "● │",
            ),
            (
                "branch joining its base",
                row(0, &[], &[1], &[]),
                false,
                "●─╯",
            ),
            ("merge opening a lane", row(0, &[], &[], &[1]), true, "○─╮"),
            (
                "merge into an open lane on the left",
                row(1, &[0], &[], &[0]),
                true,
                "├─○",
            ),
            (
                "merge into an open lane on the right",
                row(0, &[1], &[], &[1]),
                true,
                "○─┤",
            ),
            (
                "merge opening a lane on the left",
                row(2, &[1], &[], &[0]),
                true,
                "╭─┼─○",
            ),
            (
                "link crossing a passing lane",
                row(0, &[1], &[2], &[]),
                false,
                "●─┼─╯",
            ),
            (
                "two branches joining",
                row(0, &[], &[1, 2], &[]),
                false,
                "●─┴─╯",
            ),
            (
                "join and fork on the same lane",
                row(0, &[], &[1], &[1]),
                true,
                "○─┤",
            ),
            (
                "two lanes opening",
                row(0, &[], &[], &[1, 2]),
                true,
                "○─┬─╮",
            ),
        ];

        for (name, row, is_merge, expected) in cases {
            assert_eq!(drawn(&row, is_merge), expected, "{name}");
        }
    }

    #[test]
    fn every_symbol_takes_the_color_of_its_lane() {
        let lanes: Vec<Option<Lane>> = cells(&row(0, &[1], &[2], &[]), false)
            .iter()
            .map(|cell| cell.lane)
            .collect();

        // commit, link, crossed lane, link, corner
        assert_eq!(
            lanes,
            [
                Some(Lane(0)),
                Some(Lane(2)),
                Some(Lane(1)),
                Some(Lane(2)),
                Some(Lane(2))
            ]
        );
    }

    #[test]
    fn gap_between_unlinked_lanes_stays_blank() {
        assert_eq!(cells(&row(1, &[0], &[], &[]), false)[1], BLANK);
    }
}
