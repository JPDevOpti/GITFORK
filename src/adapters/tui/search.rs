//! Searching the loaded commits. The query is typed into the bottom line of
//! the graph.

use crate::app::{Label, Snapshot};
use crate::domain::{Commit, Hash};

/// A search over the commits of a snapshot: what was typed, and which commits
/// match it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Search {
    query: String,
    /// True while the query is being typed. Every printable key then belongs
    /// to the query.
    typing: bool,
    /// Commit that was selected when the search started, to go back to.
    /// `None` when it started on the row of the working tree.
    origin: Option<Hash>,
    /// Rows of the graph that list a matching commit, from the top. The row
    /// of the working tree is not a commit, so it is never one of them.
    matches: Vec<usize>,
}

impl Search {
    /// Starts typing an empty query. `origin` is the selected commit, if the
    /// selected row is one.
    pub fn start(origin: Option<Hash>) -> Self {
        Self {
            query: String::new(),
            typing: true,
            origin,
            matches: Vec::new(),
        }
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn is_typing(&self) -> bool {
        self.typing
    }

    /// The query is final: it stays to move between its matches.
    pub fn stop_typing(&mut self) {
        self.typing = false;
    }

    pub fn origin(&self) -> Option<&Hash> {
        self.origin.as_ref()
    }

    pub fn push(&mut self, character: char, snapshot: &Snapshot) {
        self.query.push(character);
        self.find(snapshot);
    }

    /// Removes the last character typed.
    pub fn erase(&mut self, snapshot: &Snapshot) {
        self.query.pop();
        self.find(snapshot);
    }

    /// Looks for the query again, in a snapshot that may have changed.
    pub fn find(&mut self, snapshot: &Snapshot) {
        let query = self.query.to_lowercase();
        self.matches = if query.is_empty() {
            Vec::new()
        } else {
            snapshot
                .commits
                .iter()
                .enumerate()
                .filter(|(_, commit)| is_match(commit, snapshot.labels(&commit.hash), &query))
                .map(|(position, _)| snapshot.row_of(position))
                .collect()
        };
    }

    /// Row of the first matching commit from the top of the graph.
    pub fn first(&self) -> Option<usize> {
        self.matches.first().copied()
    }

    /// The match after the row `selected`, going back to the first one after
    /// the last.
    pub fn next(&self, selected: usize) -> Option<usize> {
        let after = self.matches.iter().find(|position| **position > selected);
        after.or(self.matches.first()).copied()
    }

    /// The match before the row `selected`, going on to the last one before
    /// the first.
    pub fn previous(&self, selected: usize) -> Option<usize> {
        let before = self
            .matches
            .iter()
            .rev()
            .find(|position| **position < selected);
        before.or(self.matches.last()).copied()
    }

    /// What the bottom line says about the matches when the row `selected`
    /// is the selected one. Empty until something is typed.
    pub fn status(&self, selected: usize) -> String {
        let count = self.matches.len();
        if self.query.is_empty() {
            String::new()
        } else if count == 0 {
            "no match".to_owned()
        } else if let Ok(found) = self.matches.binary_search(&selected) {
            format!("match {} of {count}", found + 1)
        } else if count == 1 {
            "1 match".to_owned()
        } else {
            // The selection was moved off the matches by hand.
            format!("{count} matches")
        }
    }
}

/// True when `query`, already in lowercase, is part of the summary of
/// `commit`, of its author's name or of the name of one of its `labels`, or
/// is how its hash starts. Case is ignored.
fn is_match(commit: &Commit, labels: &[Label], query: &str) -> bool {
    let contains = |text: &str| text.to_lowercase().contains(query);
    contains(&commit.summary)
        || contains(&commit.author.name)
        || commit.hash.0.to_lowercase().starts_with(query)
        || labels.iter().any(|label| contains(&label.name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::testing::{hash, sample_repository};
    use crate::domain::{ChangeKind, FileChange};

    fn snapshot() -> Snapshot {
        let mut repository = sample_repository();
        repository.commits[1].summary = "Fix the Lane order".to_owned();
        repository.commits[3].author.name = "Marina".to_owned();
        Snapshot::load(&repository, 100).unwrap()
    }

    /// Positions of the commits that match `query` once it is typed.
    fn found(query: &str) -> Vec<usize> {
        let snapshot = snapshot();
        let mut search = Search::start(None);
        for character in query.chars() {
            search.push(character, &snapshot);
        }
        search.matches
    }

    #[test]
    fn query_matches_the_summary_ignoring_case() {
        assert_eq!(found("lane"), [1]);
        assert_eq!(found("FIX THE"), [1]);
        assert_eq!(found("commit"), [0, 2, 3, 4]);
    }

    #[test]
    fn query_matches_the_author_name() {
        assert_eq!(found("alex"), [1]);
        assert_eq!(found("marin"), [3]);
    }

    #[test]
    fn query_matches_the_start_of_the_hash_only() {
        assert_eq!(found("d1"), [1], "the summary of d1 no longer names it");
        assert_eq!(found("1"), [3], "m1 by its summary, d1 not by its hash");
    }

    #[test]
    fn query_matches_the_branches_and_tags_on_the_commit() {
        assert_eq!(found("origin/dev"), [1]);
        assert_eq!(found("MAIN"), [2]);
        assert_eq!(found("v0.1"), [3]);
    }

    #[test]
    fn nothing_matches_an_empty_query_or_an_unknown_word() {
        assert!(found("").is_empty());
        assert!(found("zzz").is_empty());
    }

    #[test]
    fn erasing_looks_for_the_shorter_query() {
        let snapshot = snapshot();
        let mut search = Search::start(Some(hash("d2")));
        for character in "alexx".chars() {
            search.push(character, &snapshot);
        }
        assert_eq!(search.first(), None);

        search.erase(&snapshot);

        assert_eq!(search.query(), "alex");
        assert_eq!(search.first(), Some(1));
        assert_eq!(search.origin(), Some(&hash("d2")));
    }

    #[test]
    fn next_and_previous_wrap_around_the_matches() {
        let snapshot = snapshot();
        let mut search = Search::start(None);
        search.push('j', &snapshot);
        search.push('p', &snapshot);
        assert_eq!(search.matches, [0, 2, 4]);

        assert_eq!(search.first(), Some(0));
        assert_eq!(search.next(0), Some(2));
        assert_eq!(search.next(3), Some(4), "from a commit that is no match");
        assert_eq!(search.next(4), Some(0));
        assert_eq!(search.previous(4), Some(2));
        assert_eq!(search.previous(1), Some(0));
        assert_eq!(search.previous(0), Some(4));
    }

    #[test]
    fn next_and_previous_have_nowhere_to_go_without_matches() {
        let search = Search::start(None);

        assert_eq!(search.next(0), None);
        assert_eq!(search.previous(0), None);
    }

    #[test]
    fn status_counts_the_matches_and_says_which_one_is_selected() {
        let snapshot = snapshot();
        let mut search = Search::start(None);
        assert_eq!(search.status(0), "");

        search.push('j', &snapshot);
        search.push('p', &snapshot);
        assert_eq!(search.status(0), "match 1 of 3");
        assert_eq!(search.status(4), "match 3 of 3");
        assert_eq!(search.status(1), "3 matches", "the selection moved away");

        search.push('x', &snapshot);
        assert_eq!(search.status(0), "no match");
    }

    #[test]
    fn matches_are_rows_of_the_graph_below_the_one_of_the_working_tree() {
        let mut repository = sample_repository();
        repository.working_changes = vec![FileChange {
            path: "commit jp.txt".into(),
            kind: ChangeKind::Untracked,
            added_lines: 0,
            deleted_lines: 0,
        }];
        let snapshot = Snapshot::load(&repository, 100).unwrap();
        let mut search = Search::start(None);

        search.push('j', &snapshot);
        search.push('p', &snapshot);

        // The commits of `jp` are the first, third and fifth.
        assert_eq!(search.matches, [1, 3, 5]);
        assert_eq!(search.next(0), Some(1));
        assert_eq!(search.previous(0), Some(5));
        assert_eq!(search.status(0), "3 matches");
        assert_eq!(search.status(1), "match 1 of 3");
    }

    #[test]
    fn find_follows_a_snapshot_that_changed() {
        let mut search = Search::start(None);
        search.push('d', &snapshot());
        search.push('1', &snapshot());
        assert_eq!(search.matches, [1]);

        let mut repository = sample_repository();
        repository.commits.remove(0);
        search.find(&Snapshot::load(&repository, 100).unwrap());

        assert_eq!(search.matches, [0]);
        assert_eq!(search.status(0), "match 1 of 1");
    }
}
