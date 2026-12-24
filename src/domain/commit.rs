/// A git object id, full or abbreviated, exactly as git prints it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Hash(pub String);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Author {
    pub name: String,
    pub email: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub hash: Hash,
    /// First parent first, as git orders them.
    pub parents: Vec<Hash>,
    pub author: Author,
    /// First line of the commit message.
    pub summary: String,
    /// Author date in seconds since the Unix epoch.
    pub timestamp: i64,
}

impl Commit {
    pub fn is_merge(&self) -> bool {
        self.parents.len() > 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commit_with_parents(parents: &[&str]) -> Commit {
        Commit {
            hash: Hash("a3f9c21".into()),
            parents: parents.iter().map(|p| Hash((*p).into())).collect(),
            author: Author {
                name: "jp".into(),
                email: "jp@example.com".into(),
            },
            summary: "feat(graph): rounded merge corners".into(),
            timestamp: 0,
        }
    }

    #[test]
    fn commit_with_two_parents_is_a_merge() {
        assert!(commit_with_parents(&["2b6d9f0", "9d2ab57"]).is_merge());
    }

    #[test]
    fn commit_with_one_or_no_parent_is_not_a_merge() {
        assert!(!commit_with_parents(&["c41d8e0"]).is_merge());
        assert!(!commit_with_parents(&[]).is_merge());
    }
}
