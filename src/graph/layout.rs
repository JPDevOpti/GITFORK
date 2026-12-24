use super::Lane;
use crate::domain::{Commit, Hash};

/// One line of the graph, for the commit at the same index of the input.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Row {
    /// Lane the commit sits on.
    pub lane: Lane,
    /// Lanes that cross this row on their way to an older commit.
    pub passing: Vec<Lane>,
    /// Lanes that end here: branches that started from this commit.
    pub joining: Vec<Lane>,
    /// Lanes this commit links to going down, one per parent after the first.
    /// A lane listed here and in `passing` was already open before this row.
    pub forking: Vec<Lane>,
}

/// Assigns a lane to every commit. `commits` must list children before
/// parents; see `children_first`.
pub fn layout(commits: &[Commit]) -> Vec<Row> {
    // Each open lane remembers the commit it is waiting for. A freed lane
    // keeps its position, so the lanes to its right never shift sideways.
    let mut lanes: Vec<Option<&Hash>> = Vec::new();
    let mut rows = Vec::with_capacity(commits.len());

    for commit in commits {
        let waiting: Vec<usize> = (0..lanes.len())
            .filter(|&index| lanes[index] == Some(&commit.hash))
            .collect();

        // The leftmost lane waiting for this commit keeps it; the others are
        // branches that started here, and they end on this row.
        let lane = waiting
            .first()
            .copied()
            .unwrap_or_else(|| free_lane(&mut lanes));
        let joining: Vec<Lane> = waiting.iter().skip(1).map(|&index| Lane(index)).collect();
        for joined in &joining {
            lanes[joined.0] = None;
        }

        let passing = (0..lanes.len())
            .filter(|&index| index != lane && lanes[index].is_some())
            .map(Lane)
            .collect();

        // The first parent continues on the same lane.
        lanes[lane] = commit.parents.first();

        let mut forking = Vec::new();
        for parent in commit.parents.iter().skip(1) {
            let open = lanes.iter().position(|waited| *waited == Some(parent));
            let target = match open {
                Some(index) => index,
                None => {
                    let index = free_lane(&mut lanes);
                    lanes[index] = Some(parent);
                    index
                }
            };
            if target != lane {
                forking.push(Lane(target));
            }
        }

        while lanes.last() == Some(&None) {
            lanes.pop();
        }

        rows.push(Row {
            lane: Lane(lane),
            passing,
            joining,
            forking,
        });
    }

    rows
}

/// Index of the leftmost lane nobody uses, opening a new one if needed.
fn free_lane(lanes: &mut Vec<Option<&Hash>>) -> usize {
    match lanes.iter().position(Option::is_none) {
        Some(index) => index,
        None => {
            lanes.push(None);
            lanes.len() - 1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::testing::commit;

    fn row(lane: usize, passing: &[usize], joining: &[usize], forking: &[usize]) -> Row {
        let lanes = |indexes: &[usize]| indexes.iter().map(|i| Lane(*i)).collect();
        Row {
            lane: Lane(lane),
            passing: lanes(passing),
            joining: lanes(joining),
            forking: lanes(forking),
        }
    }

    #[test]
    fn linear_history_stays_on_one_lane() {
        let commits = [commit("c", &["b"]), commit("b", &["a"]), commit("a", &[])];

        assert_eq!(
            layout(&commits),
            [
                row(0, &[], &[], &[]),
                row(0, &[], &[], &[]),
                row(0, &[], &[], &[])
            ]
        );
    }

    #[test]
    fn merged_branch_forks_at_the_merge_and_joins_at_its_base() {
        let commits = [
            commit("merge", &["main", "feature"]),
            commit("feature", &["base"]),
            commit("main", &["base"]),
            commit("base", &[]),
        ];

        assert_eq!(
            layout(&commits),
            [
                row(0, &[], &[], &[1]),
                row(1, &[0], &[], &[]),
                row(0, &[1], &[], &[]),
                row(0, &[], &[1], &[]),
            ]
        );
    }

    #[test]
    fn unmerged_branch_gets_its_own_lane_until_its_base() {
        let commits = [
            commit("main", &["base"]),
            commit("feature", &["base"]),
            commit("base", &[]),
        ];

        assert_eq!(
            layout(&commits),
            [
                row(0, &[], &[], &[]),
                row(1, &[0], &[], &[]),
                row(0, &[], &[1], &[])
            ]
        );
    }

    #[test]
    fn lane_freed_by_a_join_is_reused_by_the_next_branch() {
        let commits = [
            commit("main2", &["main1"]),
            commit("fix", &["main1"]),
            commit("main1", &["root"]),
            commit("docs", &["root"]),
            commit("root", &[]),
        ];

        assert_eq!(
            layout(&commits),
            [
                row(0, &[], &[], &[]),
                row(1, &[0], &[], &[]),
                row(0, &[], &[1], &[]),
                row(1, &[0], &[], &[]),
                row(0, &[], &[1], &[]),
            ]
        );
    }

    #[test]
    fn merge_links_to_a_lane_that_is_already_open_for_its_parent() {
        let commits = [
            commit("release", &["develop"]),
            commit("merge", &["main", "develop"]),
            commit("main", &["root"]),
            commit("develop", &["root"]),
            commit("root", &[]),
        ];

        assert_eq!(
            layout(&commits),
            [
                row(0, &[], &[], &[]),
                row(1, &[0], &[], &[0]),
                row(1, &[0], &[], &[]),
                row(0, &[1], &[], &[]),
                row(0, &[], &[1], &[]),
            ]
        );
    }

    #[test]
    fn unrelated_histories_reuse_the_lane_after_a_root_commit() {
        let commits = [commit("a", &[]), commit("b", &[])];

        assert_eq!(
            layout(&commits),
            [row(0, &[], &[], &[]), row(0, &[], &[], &[])]
        );
    }

    #[test]
    fn parent_that_was_not_loaded_keeps_its_lane_open() {
        let commits = [commit("b", &["not-loaded"]), commit("a", &[])];

        assert_eq!(
            layout(&commits),
            [row(0, &[], &[], &[]), row(1, &[0], &[], &[])]
        );
    }
}
