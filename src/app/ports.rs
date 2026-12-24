use std::path::Path;

/// What the application needs from a git repository.
///
/// The TUI only ever talks to this trait, so it can be tested with a fake
/// repository and the real implementation can be swapped without touching it.
pub trait Repository {
    /// Absolute path of the working tree root.
    fn root(&self) -> &Path;
}
