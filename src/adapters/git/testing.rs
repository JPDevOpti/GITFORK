//! Builds throwaway repositories with the real `git` binary, so the adapter is
//! checked against what git itself writes to disk.

use std::fs::File;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, SystemTime};

use tempfile::TempDir;

pub struct TestRepo {
    dir: TempDir,
    /// Seconds added to the base date; grows by a minute with every commit.
    clock: u64,
}

impl TestRepo {
    const BASE_DATE: u64 = 1_700_000_000;

    /// An empty repository whose first branch is `main`.
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        Self::git_in(dir.path(), &["init", "--quiet", "--initial-branch=main"]);
        Self { dir, clock: 0 }
    }

    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    /// Runs git in the repository and returns its trimmed standard output.
    pub fn git(&self, args: &[&str]) -> String {
        Self::git_in(self.dir.path(), args)
    }

    /// Creates an empty commit by `author`, one minute after the previous one,
    /// and returns its hash.
    pub fn commit_as(&mut self, author: &str, message: &str) -> String {
        self.clock += 60;
        let date = format!("{} +0000", Self::BASE_DATE + self.clock);
        let email = format!("{author}@example.com");
        Self::run(
            self.dir.path(),
            &["commit", "--quiet", "--allow-empty", "-m", message],
            &[
                ("GIT_AUTHOR_NAME", author),
                ("GIT_AUTHOR_EMAIL", &email),
                ("GIT_AUTHOR_DATE", &date),
                ("GIT_COMMITTER_DATE", &date),
            ],
        );
        self.git(&["rev-parse", "HEAD"])
    }

    pub fn commit(&mut self, message: &str) -> String {
        self.commit_as("jp", message)
    }

    /// Writes `content` to `path`, relative to the repository root.
    pub fn write(&self, path: &str, content: &str) {
        let file = self.dir.path().join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, content).unwrap();
    }

    pub fn remove(&self, path: &str) {
        std::fs::remove_file(self.dir.path().join(path)).unwrap();
    }

    /// Moves the modification time of `path` an hour back. git then has to
    /// read the file to learn that its content is the one it knows.
    pub fn backdate(&self, path: &str) {
        let file = File::options()
            .write(true)
            .open(self.dir.path().join(path))
            .unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(3600))
            .unwrap();
    }

    /// Stages every change in the working tree and commits it.
    pub fn commit_all(&mut self, message: &str) -> String {
        self.git(&["add", "--all"]);
        self.commit(message)
    }

    /// Author timestamp the next `commit` call will use.
    pub fn next_timestamp(&self) -> i64 {
        (Self::BASE_DATE + self.clock + 60) as i64
    }

    pub fn git_in(dir: &Path, args: &[&str]) -> String {
        Self::run(dir, args, &[])
    }

    fn run(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> String {
        let output = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            // Ignore the developer's own git configuration and hooks.
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "jp")
            .env("GIT_AUTHOR_EMAIL", "jp@example.com")
            .env("GIT_COMMITTER_NAME", "jp")
            .env("GIT_COMMITTER_EMAIL", "jp@example.com")
            .envs(env.iter().copied())
            .output()
            .expect("git must be installed to run these tests");

        assert!(
            output.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    }
}
