# gitfork

A terminal UI that maps a git repository as a branch graph: colored lanes per
branch, with the branches, versions, changed files and project tree around it.

> **Status: early.** The app opens a repository and draws the panel layout.
> Commits, branches and tags are already read from disk, but the panels do not
> show them yet (see [Roadmap](#roadmap)).

## Quick path

1. Build and run inside any git repository:

   ```sh
   cargo run            # current directory
   cargo run -- <path>  # another repository
   ```

2. Press `0`-`5` or `Tab` to move between panels, `q` to quit.
3. Run the checks:

   ```sh
   cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
   ```

Requires Rust 1.89 or newer. `git` on `PATH` is only needed to run the tests.

## Screen layout

| Region | Shows |
|--------|-------|
| Top bar | App badge and repository path |
| `[1]` Status | Current branch and its last commit |
| `[2]` Branches | Local and remote branches, current one marked |
| `[3]` Versions | Project tags and the unreleased work on top |
| `[4]` Files changed | Files touched by the selected commit |
| `[0]` Graph | Commit graph of every branch |
| Commands | Menu of git actions, no typing needed |
| `[5]` Explorer | Project tree with changed files marked |
| Key bar | Keys available right now |

## Where things live

| Path | Responsibility |
|------|----------------|
| `src/domain` | Pure git concepts: commits, branches, tags, file changes |
| `src/graph` | Lane layout of the commit graph, no I/O |
| `src/app` | Use cases and the `Repository` port |
| `src/adapters/git` | `Repository` implemented with gitoxide (`gix`), no `git` process |
| `src/adapters/tui` | Ratatui interface, one module per panel |

Details and the dependency rule: [docs/architecture.md](docs/architecture.md).
Keys: [docs/keymap.md](docs/keymap.md).

## Roadmap

- [x] Read commits, branches and tags from the repository
- [ ] Lane layout algorithm in `src/graph`
- [ ] Graph drawn with box-drawing characters
- [ ] Status, Branches, Versions, Files changed and Explorer panels
- [ ] Commands menu
- [ ] Pixel renderer for terminals with the Kitty graphics protocol
