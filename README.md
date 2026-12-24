# gitfork

A terminal UI that maps a git repository as a branch graph: colored lanes per
branch, with the branches, versions, changed files and project tree around it.

> **Status: read-only.** Every panel shows real data from the repository and
> from its working tree. Nothing changes the repository yet: the Commands menu
> is shown but not connected (see [Roadmap](#roadmap)).

## Install

```sh
cargo install --path .   # puts `gitfork` in ~/.cargo/bin
gitfork --version
```

## Quick path

1. Build and run inside any git repository:

   ```sh
   cargo run            # current directory
   cargo run -- <path>  # another repository
   ```

2. Press `j`/`k` to move through the commits, `q` to quit. `Tab` or a click
   moves the focus to another panel, where the same keys move through its
   list. `Enter` on a changed file opens its diff. `/` searches the commits by
   message, author, hash, branch or tag.
   Drag a border with the mouse to resize panels (the sizes are remembered),
   press `[` or `]` to hide a side column and give its room to the graph,
   and click the project name or press `o` to open another project. All keys:
   [docs/keymap.md](docs/keymap.md).
3. Run the checks:

   ```sh
   cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
   ```

Requires Rust 1.89 or newer and `git` on `PATH`.

## Screen layout

| Region | Shows |
|--------|-------|
| Top bar | Repository path (click it to switch project) and the newest commit on a remote: who made it and on which branch |
| `[1]` Status | Current branch, how many files have uncommitted changes, and the last commit |
| `[2]` Branches | Local and remote branches, current one marked |
| `[3]` Versions | Project tags and the unreleased work on top |
| `[4]` Files changed | Files touched by the selected commit, or the uncommitted ones on the `// WIP` row, with added and deleted lines |
| `[0]` Graph | Commit graph of every branch: lanes, labels, message, author, age, hash. A `// WIP` row comes first while there are uncommitted changes. Its bottom line holds the position, or the search |
| Commands | Menu of git actions (not connected yet) |
| `[5]` Explorer | Project tree at the selected commit, or the working tree on the `// WIP` row; folders holding a change start open, and any folder opens or closes by hand |
| Diff | A modal with the unified diff of a changed file, opened with `Enter` or a click on it |
| Key bar | Keys available right now: those of the focused panel, of the search or of the diff first |

## Where things live

| Path | Responsibility |
|------|----------------|
| `src/domain` | Pure git concepts: commits, branches, tags, file changes |
| `src/graph` | Lane layout of the commit graph, no I/O |
| `src/app` | `Repository` port and the snapshot the panels read: labels, versions, last push, uncommitted changes |
| `src/adapters/git` | `Repository` with gitoxide (`gix`) for history; the `git` binary for one commit's files, the working tree and diffs; `Workspace` that finds the projects under the home directory |
| `src/adapters/tui` | Ratatui interface, one module per panel |

Details and the dependency rule: [docs/architecture.md](docs/architecture.md).
Keys: [docs/keymap.md](docs/keymap.md).

## Roadmap

- [x] Read commits, branches and tags from the repository
- [x] Lane layout algorithm in `src/graph`
- [x] Graph drawn with box-drawing characters
- [x] Status, Branches, Versions, Files changed and Explorer panels
- [ ] Commands menu connected to git (checkout, merge, rebase, push...)
- [x] Working tree status: modified and untracked files
- [x] Scrolling inside the side panels
- [x] History beyond the newest 5000 commits
- [ ] Pixel renderer for terminals with the Kitty graphics protocol
