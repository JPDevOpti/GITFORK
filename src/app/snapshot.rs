use std::collections::HashMap;

use crate::app::ports::{Repository, RepositoryError};
use crate::domain::{Branch, BranchKind, Commit, FileChange, Hash, Tag};
use crate::graph::{self, Row};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelKind {
    LocalBranch,
    RemoteBranch,
    Tag,
}

/// A branch or tag name shown next to the commit it points at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    pub name: String,
    pub kind: LabelKind,
    /// True for the branch that is checked out.
    pub is_head: bool,
}

/// The newest commit that exists on a remote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LastPush<'a> {
    pub commit: &'a Commit,
    /// Remote branch that holds it, such as `origin/develop`.
    pub branch: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub tag: Tag,
    /// Date of the tagged commit, when that commit was loaded.
    pub timestamp: Option<i64>,
}

/// Where the checked-out commit stands relative to the released versions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Current {
    /// Nothing is checked out yet.
    Unknown,
    /// The checked-out commit is exactly this version.
    Released(String),
    /// `ahead` commits on top of the nearest version, if any version is an
    /// ancestor at all.
    Unreleased { ahead: usize, since: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Versions {
    pub current: Current,
    /// Newest tagged commit first.
    pub tags: Vec<Version>,
}

/// Everything read from the repository at one point in time, already ordered
/// and laid out for display: the working tree and the history.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub head: Option<Hash>,
    /// Children before parents; `rows[i]` is the graph row of `commits[i]`.
    pub commits: Vec<Commit>,
    pub rows: Vec<Row>,
    pub branches: Vec<Branch>,
    pub tags: Vec<Tag>,
    /// Files whose working tree state differs from the checked-out commit,
    /// sorted by path. Empty when the working tree is clean.
    pub working: Vec<FileChange>,
    index: HashMap<Hash, usize>,
    labels: HashMap<Hash, Vec<Label>>,
}

impl Snapshot {
    pub fn load(repository: &impl Repository, limit: usize) -> Result<Self, RepositoryError> {
        let commits = graph::children_first(repository.commits(limit)?);
        let rows = graph::layout(&commits);
        let branches = repository.branches()?;
        let tags = repository.tags()?;

        let index = commits
            .iter()
            .enumerate()
            .map(|(position, commit)| (commit.hash.clone(), position))
            .collect();

        // Branches arrive local first, so labels keep that order per commit.
        let mut labels: HashMap<Hash, Vec<Label>> = HashMap::new();
        for branch in &branches {
            labels
                .entry(branch.target.clone())
                .or_default()
                .push(Label {
                    name: branch.name.clone(),
                    kind: match branch.kind {
                        BranchKind::Local => LabelKind::LocalBranch,
                        BranchKind::Remote => LabelKind::RemoteBranch,
                    },
                    is_head: branch.is_head,
                });
        }
        for tag in &tags {
            labels.entry(tag.target.clone()).or_default().push(Label {
                name: tag.name.clone(),
                kind: LabelKind::Tag,
                is_head: false,
            });
        }

        Ok(Self {
            head: repository.head_commit()?,
            commits,
            rows,
            branches,
            tags,
            working: repository.working_changes()?,
            index,
            labels,
        })
    }

    /// Row of the graph that stands for the working tree: the first one,
    /// while there are uncommitted changes. `None` when it is clean.
    pub fn working_row(&self) -> Option<usize> {
        (!self.working.is_empty()).then_some(0)
    }

    /// Rows the graph lists above its first commit. Whatever turns a row of
    /// the graph into a commit, or back, goes through `row_of` and
    /// `commit_at`, which are the only ones to count them.
    fn rows_above_commits(&self) -> usize {
        self.working_row().map_or(0, |row| row + 1)
    }

    /// Rows the graph lists: the working tree while it has changes, then one
    /// per commit.
    pub fn row_count(&self) -> usize {
        self.rows_above_commits() + self.commits.len()
    }

    /// Row of the graph that lists the commit at `position`.
    pub fn row_of(&self, position: usize) -> usize {
        self.rows_above_commits() + position
    }

    /// Position of the commit that `row` of the graph lists. `None` for the
    /// row of the working tree and past the last row.
    pub fn commit_at(&self, row: usize) -> Option<usize> {
        row.checked_sub(self.rows_above_commits())
            .filter(|position| *position < self.commits.len())
    }

    pub fn commit(&self, hash: &Hash) -> Option<&Commit> {
        self.index_of(hash).map(|position| &self.commits[position])
    }

    pub fn index_of(&self, hash: &Hash) -> Option<usize> {
        self.index.get(hash).copied()
    }

    /// Branches and tags that point at `hash`: local branches, then remote
    /// ones, then tags.
    pub fn labels(&self, hash: &Hash) -> &[Label] {
        self.labels.get(hash).map_or(&[], Vec::as_slice)
    }

    /// The branch that is checked out, or `None` when HEAD is detached.
    pub fn head_branch(&self) -> Option<&Branch> {
        self.branches.iter().find(|branch| branch.is_head)
    }

    /// Number of lanes the widest row of the graph needs.
    pub fn lane_count(&self) -> usize {
        self.rows
            .iter()
            .flat_map(|row| {
                std::iter::once(&row.lane)
                    .chain(&row.passing)
                    .chain(&row.joining)
                    .chain(&row.forking)
            })
            .map(|lane| lane.0 + 1)
            .max()
            .unwrap_or(0)
    }

    pub fn last_push(&self) -> Option<LastPush<'_>> {
        self.branches
            .iter()
            .filter(|branch| branch.kind == BranchKind::Remote)
            .filter_map(|branch| {
                let commit = self.commit(&branch.target)?;
                Some(LastPush {
                    commit,
                    branch: &branch.name,
                })
            })
            .max_by_key(|push| push.commit.timestamp)
    }

    pub fn versions(&self) -> Versions {
        let mut tags: Vec<Version> = self
            .tags
            .iter()
            .map(|tag| Version {
                tag: tag.clone(),
                timestamp: self.commit(&tag.target).map(|commit| commit.timestamp),
            })
            .collect();
        // Tags whose commit was not loaded have no date and go last.
        tags.sort_by(|a, b| {
            b.timestamp
                .cmp(&a.timestamp)
                .then_with(|| b.tag.name.cmp(&a.tag.name))
        });

        Versions {
            current: self.current_version(),
            tags,
        }
    }

    fn current_version(&self) -> Current {
        let Some(head) = self.head.as_ref().and_then(|hash| self.index_of(hash)) else {
            return Current::Unknown;
        };
        if let Some(name) = self.tag_at(head) {
            return Current::Released(name.to_owned());
        }

        let reachable = self.ancestors(head);
        // Commits are listed children first, so the first tagged ancestor
        // found is the nearest one.
        let nearest = (0..self.commits.len())
            .filter(|&position| reachable[position])
            .find_map(|position| Some((position, self.tag_at(position)?)));

        match nearest {
            Some((position, name)) => {
                let released = self.ancestors(position);
                let ahead = (0..self.commits.len())
                    .filter(|&commit| reachable[commit] && !released[commit])
                    .count();
                Current::Unreleased {
                    ahead,
                    since: Some(name.to_owned()),
                }
            }
            None => Current::Unreleased {
                ahead: reachable.iter().filter(|reached| **reached).count(),
                since: None,
            },
        }
    }

    /// Name of the tag on the commit at `position`; the highest name wins
    /// when a commit carries several.
    fn tag_at(&self, position: usize) -> Option<&str> {
        let hash = &self.commits[position].hash;
        self.tags
            .iter()
            .filter(|tag| &tag.target == hash)
            .map(|tag| tag.name.as_str())
            .max()
    }

    /// Marks the commit at `start` and every loaded commit it descends from.
    fn ancestors(&self, start: usize) -> Vec<bool> {
        let mut reached = vec![false; self.commits.len()];
        let mut pending = vec![start];
        while let Some(position) = pending.pop() {
            if std::mem::replace(&mut reached[position], true) {
                continue;
            }
            pending.extend(
                self.commits[position]
                    .parents
                    .iter()
                    .filter_map(|parent| self.index_of(parent)),
            );
        }
        reached
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::testing::{
        FakeRepository, commit, hash, local, remote, sample_repository, tag,
    };
    use crate::domain::ChangeKind;
    use crate::graph::Lane;

    fn load(repository: &FakeRepository) -> Snapshot {
        Snapshot::load(repository, 100).unwrap()
    }

    #[test]
    fn load_puts_children_first_and_lays_out_one_row_per_commit() {
        let repository = FakeRepository {
            commits: vec![
                commit("base", &[], "jp", 900),
                commit("feature", &["base"], "jp", 300),
                commit("main", &["base"], "jp", 200),
            ],
            ..FakeRepository::default()
        };

        let snapshot = load(&repository);

        let order: Vec<&str> = snapshot.commits.iter().map(|c| c.hash.0.as_str()).collect();
        assert_eq!(order, ["feature", "main", "base"]);
        let lanes: Vec<Lane> = snapshot.rows.iter().map(|row| row.lane).collect();
        assert_eq!(lanes, [Lane(0), Lane(1), Lane(0)]);
        assert_eq!(snapshot.lane_count(), 2);
        assert_eq!(snapshot.index_of(&hash("main")), Some(1));
        assert_eq!(snapshot.commit(&hash("base")).unwrap().timestamp, 900);
        assert_eq!(snapshot.commit(&hash("missing")), None);
    }

    fn modified(path: &str) -> FileChange {
        FileChange {
            path: path.into(),
            kind: ChangeKind::Modified,
            added_lines: 1,
            deleted_lines: 0,
        }
    }

    #[test]
    fn clean_working_tree_lists_one_row_per_commit() {
        let snapshot = load(&sample_repository());

        assert!(snapshot.working.is_empty());
        assert_eq!(snapshot.working_row(), None);
        assert_eq!(snapshot.row_count(), 5);
        assert_eq!(snapshot.row_of(0), 0);
        assert_eq!(snapshot.commit_at(0), Some(0));
        assert_eq!(snapshot.commit_at(4), Some(4));
        assert_eq!(snapshot.commit_at(5), None);
    }

    #[test]
    fn uncommitted_changes_put_the_working_tree_on_a_row_above_the_commits() {
        let mut repository = sample_repository();
        repository.working_changes = vec![modified("README.md")];

        let snapshot = load(&repository);

        assert_eq!(snapshot.working, [modified("README.md")]);
        assert_eq!(snapshot.working_row(), Some(0));
        assert_eq!(snapshot.row_count(), 6);
        assert_eq!(snapshot.row_of(0), 1);
        assert_eq!(snapshot.row_of(4), 5);
        assert_eq!(snapshot.commit_at(0), None);
        assert_eq!(snapshot.commit_at(1), Some(0));
        assert_eq!(snapshot.commit_at(5), Some(4));
        assert_eq!(snapshot.commit_at(6), None);
    }

    #[test]
    fn repository_without_commits_still_lists_its_uncommitted_changes() {
        let repository = FakeRepository {
            working_changes: vec![modified("README.md")],
            ..FakeRepository::default()
        };

        let snapshot = load(&repository);

        assert_eq!(snapshot.row_count(), 1);
        assert_eq!(snapshot.working_row(), Some(0));
        assert_eq!(snapshot.commit_at(0), None);
        assert_eq!(snapshot.commit_at(1), None);
    }

    #[test]
    fn load_respects_the_limit() {
        let snapshot = Snapshot::load(&sample_repository(), 2).unwrap();

        assert_eq!(snapshot.commits.len(), 2);
        assert_eq!(snapshot.rows.len(), 2);
    }

    #[test]
    fn labels_list_local_branches_then_remote_ones_then_tags() {
        let snapshot = load(&sample_repository());

        let names: Vec<(&str, LabelKind, bool)> = snapshot
            .labels(&hash("m2"))
            .iter()
            .map(|label| (label.name.as_str(), label.kind, label.is_head))
            .collect();

        assert_eq!(
            names,
            [
                ("main", LabelKind::LocalBranch, false),
                ("origin/main", LabelKind::RemoteBranch, false),
                ("v0.2.0", LabelKind::Tag, false),
            ]
        );
        assert!(snapshot.labels(&hash("d2"))[0].is_head);
        assert!(snapshot.labels(&hash("m0")).is_empty());
    }

    #[test]
    fn head_branch_is_the_checked_out_one() {
        let snapshot = load(&sample_repository());

        assert_eq!(snapshot.head_branch().unwrap().name, "develop");
        assert_eq!(snapshot.head, Some(hash("d2")));
    }

    #[test]
    fn head_branch_is_none_when_head_is_detached() {
        let mut repository = sample_repository();
        repository.branches = vec![local("main", "m2", false)];

        assert_eq!(load(&repository).head_branch(), None);
    }

    #[test]
    fn last_push_is_the_newest_commit_on_any_remote_branch() {
        let snapshot = load(&sample_repository());

        let push = snapshot.last_push().unwrap();

        assert_eq!(push.commit.hash, hash("d1"));
        assert_eq!(push.commit.author.name, "alex");
        assert_eq!(push.branch, "origin/develop");
    }

    #[test]
    fn last_push_is_none_without_remote_branches() {
        let mut repository = sample_repository();
        repository.branches = vec![local("develop", "d2", true)];

        assert_eq!(load(&repository).last_push(), None);
    }

    #[test]
    fn versions_count_the_commits_since_the_nearest_tagged_ancestor() {
        let versions = load(&sample_repository()).versions();

        assert_eq!(
            versions.current,
            Current::Unreleased {
                ahead: 2,
                since: Some("v0.2.0".to_owned()),
            }
        );
        let listed: Vec<(&str, Option<i64>)> = versions
            .tags
            .iter()
            .map(|version| (version.tag.name.as_str(), version.timestamp))
            .collect();
        assert_eq!(listed, [("v0.2.0", Some(300)), ("v0.1.0", Some(200))]);
    }

    #[test]
    fn versions_ignore_a_tag_that_is_not_an_ancestor_of_head() {
        let mut repository = sample_repository();
        // A hotfix released from main after develop branched off.
        repository
            .commits
            .insert(0, commit("hotfix", &["m2"], "jp", 600));
        repository.tags.push(tag("v0.2.1", "hotfix"));

        let versions = load(&repository).versions();

        assert_eq!(
            versions.current,
            Current::Unreleased {
                ahead: 2,
                since: Some("v0.2.0".to_owned()),
            }
        );
        assert_eq!(versions.tags[0].tag.name, "v0.2.1");
    }

    #[test]
    fn versions_report_a_release_when_head_is_exactly_on_a_tag() {
        let mut repository = sample_repository();
        repository.head = Some(hash("m2"));

        assert_eq!(
            load(&repository).versions().current,
            Current::Released("v0.2.0".to_owned())
        );
    }

    #[test]
    fn versions_without_tags_count_every_commit_as_unreleased() {
        let mut repository = sample_repository();
        repository.tags.clear();

        let versions = load(&repository).versions();

        assert_eq!(
            versions.current,
            Current::Unreleased {
                ahead: 5,
                since: None,
            }
        );
        assert!(versions.tags.is_empty());
    }

    #[test]
    fn versions_are_unknown_in_a_repository_without_commits() {
        let versions = load(&FakeRepository::default()).versions();

        assert_eq!(versions.current, Current::Unknown);
    }

    #[test]
    fn remote_only_branch_still_labels_its_commit() {
        let mut repository = sample_repository();
        repository.branches.push(remote("origin/hotfix", "m1"));

        let snapshot = load(&repository);

        assert_eq!(snapshot.labels(&hash("m1"))[0].name, "origin/hotfix");
    }
}
