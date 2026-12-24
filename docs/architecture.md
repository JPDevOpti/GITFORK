# Architecture

gitfork is hexagonal: the core knows nothing about git processes or the
terminal, and both are plugged in from the outside.

## Dependency rule

Dependencies only point inwards.

```
adapters/tui ─┐
              ├─▶ app ─▶ domain
adapters/git ─┘       └▶ graph ─▶ domain
```

| Layer | May import | Must not import |
|-------|-----------|-----------------|
| `domain` | the standard library | anything else in the crate |
| `graph` | `domain` | `app`, `adapters`, Ratatui |
| `app` | `domain`, `graph` | `adapters`, Ratatui |
| `adapters/git` | `app`, `domain` | `adapters/tui` |
| `adapters/tui` | `app`, `domain`, `graph` | `adapters/git` |

`src/main.rs` is the only place that names both adapters: it opens the
repository and hands it to the interface as a `Repository`, together with a
`Workspace` that finds and opens the other projects of the machine. It also
owns the one file gitfork writes outside a repository: the panel sizes, read
at start and saved on quit as the text `layout::Sizes` produces.

## Interface: state apart from drawing

| File | Role |
|------|------|
| `adapters/tui/app.rs` | Holds state; `update` and `mouse` change it, `refresh` loads the selected row and `tick` reloads a repository that changed |
| `adapters/tui/cursor.rs` | Cursor row and scroll of the panels that list rows |
| `adapters/tui/details.rs` | Files and project tree of the selected row: a commit, or the working tree |
| `adapters/tui/keymap.rs` | Translates a key press into an `Action`; while a search is typed, into text |
| `adapters/tui/search.rs` | The search being typed and the commits that match it |
| `adapters/tui/picker.rs` | The modal that lists the projects of the machine |
| `adapters/tui/diff.rs` | The modal that shows the diff of one file |
| `adapters/tui/layout.rs` | Where each region goes; resizing by key or by dragging a border; hiding a side column; the sizes as text |
| `adapters/tui/panels/*.rs` | Pure `render` functions, one per screen region |
| `adapters/tui/theme.rs` | Colors |

A key press flows one way: `App::key` → `keymap::action_for` → `App::update` →
`App::render`. `App::key` only picks the keymap: `typing_action_for` while a
search is typed, so that no printable key acts. `App::update` gives the action
to whatever is on top: the list of projects, then the diff, then the search
being typed, then the panels. Nothing acts behind what is on top, and
`App::mouse` follows the same order.
The mouse goes through `App::mouse`, which finds what is under the pointer
with `layout::Regions` and `panels::rows_area`, the same rectangles the panels
draw in.

The repository is read into `app::Snapshot`, the single source of what is
shown: the history and the uncommitted changes of the working tree. Panels
never touch the repository. A reload replaces the snapshot whole.

The graph lists one row per commit and, while there are uncommitted changes,
the working tree on a row above them. The selection is a row of the graph, so
a row and a commit are told apart in one place: `Snapshot::row_of` and
`Snapshot::commit_at`. Nothing else adds or subtracts that row. `App::tick` is called with the current time whenever no input is
waiting, and reloads when `has_changed` finds the repository different from
the snapshot. It measures how long that check takes and spaces the checks out
when it is slow, so a large working tree is not read every two seconds.

## Decisions

| Topic | Decision | Why |
|-------|----------|-----|
| Language and UI | Rust with Ratatui | No garbage collector; only changed cells are redrawn |
| Reading history | gitoxide (`gix`) behind the `Repository` port | Commits, branches and tags are read in process, with no `git` process |
| Reading one commit | The system `git` (`diff-tree`, `ls-tree`) | Runs once per selected commit and already yields per-file line counts |
| Reading the working tree | The system `git` (`status`, `diff-index`), without optional locks | Never writes the index, so a viewer cannot disturb another git process |
| Writing (merge, rebase, push) | The system `git` | Respects the user's config, hooks and credentials |
| Graph rendering | Box-drawing characters first, Kitty graphics later | Characters work in every terminal; pixels need protocol support |

## Adding a panel

1. Add a variant to `Panel` in `adapters/tui/panels/mod.rs`, with its number and label.
2. Create `adapters/tui/panels/<name>.rs` with a `render` function.
3. Give it an area in `layout::Regions` (and in `Regions::of`) and draw it in
   `App::render`. If it lists rows, say where in `panels::rows_area`, give it
   a cursor in `cursor::Cursors` and draw the rows with `panels::draw_rows`.
4. Extend the layout tests in `adapters/tui/app.rs`.
