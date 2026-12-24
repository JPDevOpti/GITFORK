use gix::revision::walk::Sorting;
use gix::traverse::commit::simple::CommitTimeOrder;

use super::refs::{self, RefGroup};
use crate::app::ports::RepositoryError;
use crate::domain::{Author, Commit, Hash};

const CONTEXT: &str = "could not read commits";

pub(super) fn commits(
    repo: &gix::Repository,
    limit: usize,
) -> Result<Vec<Commit>, RepositoryError> {
    let mut tips = Vec::new();
    for group in [
        RefGroup::LocalBranches,
        RefGroup::RemoteBranches,
        RefGroup::Tags,
    ] {
        let references = refs::commit_refs(repo, group, CONTEXT)?;
        tips.extend(references.into_iter().map(|reference| reference.target));
    }
    // A detached HEAD may sit on a commit no branch or tag reaches. A
    // repository without commits has no HEAD commit at all.
    if let Ok(head) = repo.head_commit() {
        tips.push(head.id);
    }
    tips.sort_unstable();
    tips.dedup();
    if tips.is_empty() {
        return Ok(Vec::new());
    }

    let walk = repo
        .rev_walk(tips)
        .sorting(Sorting::ByCommitTime(CommitTimeOrder::NewestFirst))
        .all()
        .map_err(|error| RepositoryError::new(CONTEXT, error))?;

    walk.take(limit)
        .map(|info| {
            let info = info.map_err(|error| RepositoryError::new(CONTEXT, error))?;
            to_commit(&info)
        })
        .collect()
}

fn to_commit(info: &gix::revision::walk::Info<'_>) -> Result<Commit, RepositoryError> {
    let failed = |error| RepositoryError::new(CONTEXT, error);
    let object = info
        .object()
        .map_err(|error| RepositoryError::new(CONTEXT, error))?;
    let author = object.author().map_err(failed)?;
    let message = object.message().map_err(failed)?;
    let authored = author
        .time()
        .map_err(|error| RepositoryError::new(CONTEXT, error))?;

    Ok(Commit {
        hash: Hash(info.id.to_string()),
        parents: info
            .parent_ids()
            .map(|parent| Hash(parent.to_string()))
            .collect(),
        author: Author {
            name: author.name.to_string(),
            email: author.email.to_string(),
        },
        summary: message.summary().to_string(),
        timestamp: authored.seconds,
    })
}

#[cfg(test)]
mod tests {
    use crate::adapters::git::GitRepository;
    use crate::adapters::git::testing::TestRepo;
    use crate::app::ports::Repository;
    use crate::domain::{Author, Commit, Hash};

    fn open(fixture: &TestRepo) -> GitRepository {
        GitRepository::open(fixture.path()).unwrap()
    }

    fn hashes(commits: &[Commit]) -> Vec<&str> {
        commits
            .iter()
            .map(|commit| commit.hash.0.as_str())
            .collect()
    }

    fn author(name: &str) -> Author {
        Author {
            name: name.to_owned(),
            email: format!("{name}@example.com"),
        }
    }

    #[test]
    fn commits_are_listed_newest_first_with_their_details() {
        let mut fixture = TestRepo::new();
        let first_time = fixture.next_timestamp();
        let first = fixture.commit_as("alex", "chore: initial commit");
        let second_time = fixture.next_timestamp();
        let second = fixture.commit("feat: add graph\n\nBody that is not part of the summary.");

        let commits = open(&fixture).commits(10).unwrap();

        assert_eq!(
            commits,
            vec![
                Commit {
                    hash: Hash(second),
                    parents: vec![Hash(first.clone())],
                    author: author("jp"),
                    summary: "feat: add graph".to_owned(),
                    timestamp: second_time,
                },
                Commit {
                    hash: Hash(first),
                    parents: vec![],
                    author: author("alex"),
                    summary: "chore: initial commit".to_owned(),
                    timestamp: first_time,
                },
            ]
        );
    }

    #[test]
    fn merge_commit_lists_its_first_parent_first() {
        let mut fixture = TestRepo::new();
        fixture.commit("base");
        fixture.git(&["switch", "--quiet", "-c", "feature"]);
        let merged_in = fixture.commit("feature work");
        fixture.git(&["switch", "--quiet", "main"]);
        let merged_into = fixture.commit("main work");
        fixture.git(&[
            "merge",
            "--quiet",
            "--no-ff",
            "-m",
            "Merge feature",
            "feature",
        ]);
        let merge = fixture.git(&["rev-parse", "HEAD"]);

        let commits = open(&fixture).commits(10).unwrap();

        let merge_commit = commits
            .iter()
            .find(|commit| commit.hash.0 == merge)
            .unwrap();
        assert_eq!(
            merge_commit.parents,
            vec![Hash(merged_into), Hash(merged_in)]
        );
        assert!(merge_commit.is_merge());
    }

    #[test]
    fn commits_reachable_only_from_a_branch_a_tag_or_a_remote_appear_once() {
        let mut fixture = TestRepo::new();
        let base = fixture.commit("base");

        fixture.git(&["switch", "--quiet", "-c", "feature"]);
        let on_branch = fixture.commit("only on a local branch");

        fixture.git(&["switch", "--quiet", "-c", "tagged", "main"]);
        let on_tag = fixture.commit("only under a tag");
        fixture.git(&["tag", "v1"]);

        fixture.git(&["switch", "--quiet", "-c", "pushed", "main"]);
        let on_remote = fixture.commit("only on a remote branch");
        fixture.git(&["update-ref", "refs/remotes/origin/pushed", &on_remote]);

        fixture.git(&["switch", "--quiet", "main"]);
        fixture.git(&["branch", "--quiet", "-D", "tagged", "pushed"]);

        let commits = open(&fixture).commits(10).unwrap();

        let mut found = hashes(&commits);
        found.sort_unstable();
        let mut expected = vec![base.as_str(), &on_branch, &on_tag, &on_remote];
        expected.sort_unstable();
        assert_eq!(found, expected);
    }

    #[test]
    fn commit_made_on_a_detached_head_is_included() {
        let mut fixture = TestRepo::new();
        let base = fixture.commit("base");
        fixture.git(&["switch", "--quiet", "--detach"]);
        let detached = fixture.commit("made without a branch");

        let commits = open(&fixture).commits(10).unwrap();

        assert_eq!(hashes(&commits), vec![detached.as_str(), &base]);
    }

    #[test]
    fn limit_keeps_only_the_newest_commits() {
        let mut fixture = TestRepo::new();
        fixture.commit("one");
        let two = fixture.commit("two");
        let three = fixture.commit("three");

        let commits = open(&fixture).commits(2).unwrap();

        assert_eq!(hashes(&commits), vec![three.as_str(), &two]);
    }

    #[test]
    fn repository_without_commits_has_no_commits() {
        let fixture = TestRepo::new();

        assert_eq!(open(&fixture).commits(10).unwrap(), vec![]);
    }
}
