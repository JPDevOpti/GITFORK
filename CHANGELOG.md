# Changelog

Notable changes to gitfork. Versions follow [Semantic Versioning](https://semver.org).

## 1.0.0 - 2026-12-24

First release. gitfork reads a repository and never changes it.

### Graph

- Commit graph of every branch, drawn as colored lanes with merges and
  branch-offs, next to branch and tag labels, message, author, age and hash.
- A `// WIP` row on top when the working tree has uncommitted changes.
- Search with `/` over message, author, hash, branches and tags; `n` and `N`
  move between matches.
- History beyond the newest 5000 commits loads on demand.

### Panels

- Status: current branch, its last commit and the uncommitted changes.
- Branches: local and remote, with the checked-out one marked.
- Versions: the tags and the unreleased work on top of the latest one.
- Files changed: files of the selected commit with added and deleted lines.
- Explorer: project tree at the selected commit, with folders that open and
  close.
- Diff of any changed file in a modal.
- Top bar: the newest commit on a remote, who made it and on which branch.

### Working with it

- Keyboard and mouse: movement and scrolling in the focused panel, wheel on
  the panel under the pointer, clicks to focus, select and open.
- Panels resize by dragging a border or by key, the side columns hide, and
  the layout is remembered between sessions.
- A list of the git projects on the machine, most recently modified first,
  to switch project without leaving the app.
- The repository is reloaded by key and when it changes on disk.
- `gitfork --version` and `gitfork --help`.

### Not in this release

- The Commands menu is shown but not connected: no commit, checkout, merge,
  rebase or push from inside gitfork yet.
- The graph is drawn with box-drawing characters; a pixel renderer for the
  Kitty graphics protocol is planned.
