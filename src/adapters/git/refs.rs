use gix::ObjectId;

use crate::app::ports::RepositoryError;
use crate::domain::{Branch, BranchKind, Hash, Tag};

#[derive(Debug, Clone, Copy)]
pub(super) enum RefGroup {
    LocalBranches,
    RemoteBranches,
    Tags,
}

/// A reference that resolves to a commit.
pub(super) struct CommitRef {
    /// Name without its `refs/...` prefix: `main`, `origin/main`, `v1.0.0`.
    pub short_name: String,
    pub full_name: String,
    pub target: ObjectId,
}

/// Every reference of `group` that resolves to a commit, sorted by name.
///
/// References that resolve to anything else, such as a tag on a tree, are
/// left out: they have no place in a commit graph.
pub(super) fn commit_refs(
    repo: &gix::Repository,
    group: RefGroup,
    context: &'static str,
) -> Result<Vec<CommitRef>, RepositoryError> {
    // Collect first: the iterator holds the packed-refs buffer, and peeling a
    // reference needs that same buffer.
    let references = {
        let platform = repo
            .references()
            .map_err(|error| RepositoryError::new(context, error))?;
        let iter = match group {
            RefGroup::LocalBranches => platform.local_branches(),
            RefGroup::RemoteBranches => platform.remote_branches(),
            RefGroup::Tags => platform.tags(),
        }
        .map_err(|error| RepositoryError::new(context, error))?;
        iter.collect::<Result<Vec<_>, _>>()
            .map_err(|error| RepositoryError::new(context, error))?
    };

    let mut commit_refs = Vec::with_capacity(references.len());
    for mut reference in references {
        // Read the names before peeling: peeling a symbolic reference such as
        // `origin/HEAD` rewrites it into the reference it points to.
        let short_name = reference.name().shorten().to_string();
        let full_name = reference.name().as_bstr().to_string();
        let Ok(commit) = reference.peel_to_commit() else {
            continue;
        };
        commit_refs.push(CommitRef {
            short_name,
            full_name,
            target: commit.id,
        });
    }
    commit_refs.sort_by(|a, b| a.short_name.cmp(&b.short_name));
    Ok(commit_refs)
}

pub(super) fn branches(repo: &gix::Repository) -> Result<Vec<Branch>, RepositoryError> {
    const CONTEXT: &str = "could not list branches";

    // `None` when HEAD is detached.
    let head = repo
        .head_name()
        .map_err(|error| RepositoryError::new(CONTEXT, error))?
        .map(|name| name.as_bstr().to_string());

    let local = commit_refs(repo, RefGroup::LocalBranches, CONTEXT)?
        .into_iter()
        .map(|reference| Branch {
            is_head: head.as_deref() == Some(reference.full_name.as_str()),
            name: reference.short_name,
            kind: BranchKind::Local,
            target: Hash(reference.target.to_string()),
        });

    // `origin/HEAD` only says which branch a clone checks out by default.
    let remote = commit_refs(repo, RefGroup::RemoteBranches, CONTEXT)?
        .into_iter()
        .filter(|reference| !reference.short_name.ends_with("/HEAD"))
        .map(|reference| Branch {
            name: reference.short_name,
            kind: BranchKind::Remote,
            target: Hash(reference.target.to_string()),
            is_head: false,
        });

    Ok(local.chain(remote).collect())
}

pub(super) fn tags(repo: &gix::Repository) -> Result<Vec<Tag>, RepositoryError> {
    let tags = commit_refs(repo, RefGroup::Tags, "could not list tags")?
        .into_iter()
        .map(|reference| Tag {
            name: reference.short_name,
            target: Hash(reference.target.to_string()),
        })
        .collect();
    Ok(tags)
}

#[cfg(test)]
mod tests {
    use crate::adapters::git::GitRepository;
    use crate::adapters::git::testing::TestRepo;
    use crate::app::ports::Repository;
    use crate::domain::{Branch, BranchKind, Hash, Tag};

    fn open(fixture: &TestRepo) -> GitRepository {
        GitRepository::open(fixture.path()).unwrap()
    }

    fn branch(name: &str, kind: BranchKind, target: &str, is_head: bool) -> Branch {
        Branch {
            name: name.to_owned(),
            kind,
            target: Hash(target.to_owned()),
            is_head,
        }
    }

    #[test]
    fn branches_list_local_then_remote_and_mark_the_checked_out_one() {
        let mut fixture = TestRepo::new();
        let first = fixture.commit("first");
        fixture.git(&["branch", "develop"]);
        let second = fixture.commit("second");
        fixture.git(&["update-ref", "refs/remotes/origin/main", &first]);
        fixture.git(&["update-ref", "refs/remotes/origin/develop", &first]);
        fixture.git(&[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/main",
        ]);

        let branches = open(&fixture).branches().unwrap();

        assert_eq!(
            branches,
            vec![
                branch("develop", BranchKind::Local, &first, false),
                branch("main", BranchKind::Local, &second, true),
                branch("origin/develop", BranchKind::Remote, &first, false),
                branch("origin/main", BranchKind::Remote, &first, false),
            ]
        );
    }

    #[test]
    fn packed_references_are_read_like_loose_ones() {
        let mut fixture = TestRepo::new();
        let first = fixture.commit("first");
        fixture.git(&["tag", "-a", "v0.1.0", "-m", "release 0.1.0"]);
        fixture.git(&["update-ref", "refs/remotes/origin/main", &first]);
        fixture.git(&["pack-refs", "--all"]);

        let repository = open(&fixture);

        assert_eq!(
            repository.branches().unwrap(),
            vec![
                branch("main", BranchKind::Local, &first, true),
                branch("origin/main", BranchKind::Remote, &first, false),
            ]
        );
        assert_eq!(
            repository.tags().unwrap(),
            vec![Tag {
                name: "v0.1.0".to_owned(),
                target: Hash(first),
            }]
        );
    }

    #[test]
    fn detached_head_marks_no_branch_as_checked_out() {
        let mut fixture = TestRepo::new();
        let first = fixture.commit("first");
        fixture.git(&["switch", "--quiet", "--detach"]);

        let branches = open(&fixture).branches().unwrap();

        assert_eq!(
            branches,
            vec![branch("main", BranchKind::Local, &first, false)]
        );
    }

    #[test]
    fn tags_report_the_commit_for_lightweight_and_annotated_tags() {
        let mut fixture = TestRepo::new();
        let first = fixture.commit("first");
        fixture.git(&["tag", "v0.1.0"]);
        let second = fixture.commit("second");
        fixture.git(&["tag", "-a", "v0.2.0", "-m", "release 0.2.0"]);

        let tags = open(&fixture).tags().unwrap();

        assert_eq!(
            tags,
            vec![
                Tag {
                    name: "v0.1.0".to_owned(),
                    target: Hash(first),
                },
                Tag {
                    name: "v0.2.0".to_owned(),
                    target: Hash(second),
                },
            ]
        );
    }

    #[test]
    fn tag_that_does_not_point_at_a_commit_is_left_out() {
        let mut fixture = TestRepo::new();
        let only = fixture.commit("only");
        fixture.git(&["tag", "a-tree", "HEAD^{tree}"]);

        let repository = open(&fixture);

        assert_eq!(repository.tags().unwrap(), vec![]);
        let commits = repository.commits(10).unwrap();
        assert_eq!(commits.len(), 1);
        assert_eq!(commits[0].hash, Hash(only));
    }

    #[test]
    fn repository_without_commits_has_no_branches_or_tags() {
        let fixture = TestRepo::new();
        let repository = open(&fixture);

        assert_eq!(repository.branches().unwrap(), vec![]);
        assert_eq!(repository.tags().unwrap(), vec![]);
    }
}
