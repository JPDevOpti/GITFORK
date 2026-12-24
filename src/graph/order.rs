use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use crate::domain::{Commit, Hash};

/// Reorders `commits` so every commit comes before its parents, keeping the
/// given order wherever that rule allows it.
///
/// Repositories are read newest commit date first, which a wrong clock can
/// turn into a parent listed above its child. Lanes need children first.
pub fn children_first(commits: Vec<Commit>) -> Vec<Commit> {
    let index_of: HashMap<&Hash, usize> = commits
        .iter()
        .enumerate()
        .map(|(index, commit)| (&commit.hash, index))
        .collect();

    // Children still to be emitted, per commit. Parents that were not loaded
    // are not in the map and are simply ignored.
    let mut pending_children = vec![0usize; commits.len()];
    for commit in &commits {
        for parent in &commit.parents {
            if let Some(&parent_index) = index_of.get(parent) {
                pending_children[parent_index] += 1;
            }
        }
    }

    // Among the commits whose children are all out, take the one that came
    // first in the input. That is what keeps the original order.
    let mut ready: BinaryHeap<Reverse<usize>> = pending_children
        .iter()
        .enumerate()
        .filter(|(_, pending)| **pending == 0)
        .map(|(index, _)| Reverse(index))
        .collect();

    let mut order = Vec::with_capacity(commits.len());
    while let Some(Reverse(index)) = ready.pop() {
        order.push(index);
        for parent in &commits[index].parents {
            if let Some(&parent_index) = index_of.get(parent) {
                pending_children[parent_index] -= 1;
                if pending_children[parent_index] == 0 {
                    ready.push(Reverse(parent_index));
                }
            }
        }
    }
    drop(index_of);

    let mut slots: Vec<Option<Commit>> = commits.into_iter().map(Some).collect();
    order
        .into_iter()
        .filter_map(|index| slots[index].take())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::testing::commit;

    fn order(commits: Vec<Commit>) -> Vec<String> {
        children_first(commits)
            .into_iter()
            .map(|commit| commit.hash.0)
            .collect()
    }

    #[test]
    fn list_that_already_has_children_first_is_unchanged() {
        let commits = vec![commit("c", &["b"]), commit("b", &["a"]), commit("a", &[])];

        assert_eq!(order(commits), ["c", "b", "a"]);
    }

    #[test]
    fn parent_listed_before_its_child_moves_after_it() {
        let commits = vec![commit("a", &[]), commit("c", &["b"]), commit("b", &["a"])];

        assert_eq!(order(commits), ["c", "b", "a"]);
    }

    #[test]
    fn merge_parents_wait_for_the_merge_and_keep_their_order() {
        let commits = vec![
            commit("left", &["base"]),
            commit("right", &["base"]),
            commit("merge", &["left", "right"]),
            commit("base", &[]),
        ];

        assert_eq!(order(commits), ["merge", "left", "right", "base"]);
    }

    #[test]
    fn unrelated_commits_keep_their_relative_order() {
        let commits = vec![commit("x", &[]), commit("y", &[]), commit("z", &["x"])];

        assert_eq!(order(commits), ["y", "z", "x"]);
    }

    #[test]
    fn parent_missing_from_the_list_is_ignored() {
        let commits = vec![commit("b", &["a"]), commit("a", &["not-loaded"])];

        assert_eq!(order(commits), ["b", "a"]);
    }
}
