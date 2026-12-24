# daily-use

Objective: make gitfork usable every day (the eight gaps the user pasted) and release it as 1.0.0.
Branch: `feat/daily-use` (from `feat/first-version`). Delivery strategy: ask-on-risk. Checks: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.

## Specs

Quoted text is the user's, verbatim. "Decision" lines are the parent's and bind every task.

- S1 Refresh: "Refrescar: lee el repo una sola vez al abrir. Si haces un commit desde otra terminal, no se entera hasta que la reabras."
  - Decision: `Ctrl+R` and `F5` reload at once. While idle the app checks every 2 seconds and reloads when HEAD, the branches or the tags differ from what is shown (and, after T3, when the working tree changes differ).
  - Decision: a reload keeps the selected commit by hash; if it is gone, the checked-out commit is selected.
- S2 Working tree: "Cambios sin commitear: no muestra archivos modificados ni sin seguimiento del working tree."
  - Decision: when the working tree differs from HEAD the graph gets one extra first row, `// WIP · 3 modified · 1 untracked`, drawn as a hollow node on the lane of the checked-out commit. Selecting it shows the uncommitted files in Files changed and Explorer. The Status panel gains a `changes` line with the same counts, or `clean`.
  - Decision: untracked files are a kind of their own, shown with `?`; ignored files never appear.
- S3 Scrolling: "Scroll en los paneles laterales: si no cabe todo, solo dice "+N more". El foco en esos paneles hoy solo sirve para redimensionarlos."
  - Decision: movement keys (`j` `k` arrows `g` `G` `Ctrl+D` `Ctrl+U` PageUp PageDown) act on the focused panel. Graph keeps moving the selected commit. Branches, Versions, Files changed and Explorer each have a cursor row and scroll to keep it in view; "+N more" goes away there. Status has nothing to move.
  - Decision: the mouse wheel scrolls the panel under the pointer. A click inside a panel focuses it; a click on a graph row selects that commit; a click on a list row moves that panel's cursor there.
  - Decision: `Enter` on a branch or a version selects its commit in the graph, when that commit is loaded.
- S4 Explorer: "Explorer interactivo: no puedes abrir o cerrar carpetas a mano."
  - Decision: `Enter`, `Space` or a click on a folder toggles it; `l`/Right opens and `h`/Left closes. A folder opened by hand lists every file in it, even when the tree is folding unchanged files. Choices made by hand last until gitfork closes and survive moving to another commit.
- S5 Diff: "Ver el diff de un archivo."
  - Decision: `Enter` or a click on a changed file, in Files changed or Explorer, opens a modal with its unified diff: added lines green, removed lines red, hunk headers highlighted. It scrolls with the movement keys and closes with `Esc` or `q`. For the WIP row the diff is working tree against HEAD.
- S6 Search: "Buscar commits o ramas."
  - Decision: `/` starts a search typed into the graph's bottom line. It matches, ignoring case, the commit summary, the author name, the hash prefix and the names of the branches and tags on the commit. The selection jumps to the first match as the user types; `Enter` keeps it, `Esc` returns to where the search started. `n` and `N` go to the next and previous match and wrap around. The bottom line shows `match 3 of 17` or `no match`.
- S7 History: "Historial completo: carga solo los 5000 commits más nuevos."
  - Decision: reaching the last loaded commit while older ones exist doubles how many are loaded and keeps the selection. `G` loads the whole history.
- S8 Sizes: "Recordar tamaños de los paneles entre sesiones."
  - Decision: sizes are saved on quit to `$XDG_CONFIG_HOME/gitfork/layout`, falling back to `~/.config/gitfork/layout`, as `key=value` lines, and read at start. A missing or unreadable file means the defaults; unknown keys are ignored. No new dependency.
- S10 Hide columns: "agrgea boton y comando para ocultar los paneles de la derehc o de la izquierda".
  - Decision: `[` hides or shows the left column and `]` the right one. The Graph panel's top border carries a button at each end, next to the column it controls: `«` hides the left column and turns into `»` to bring it back; the right end mirrors it. A click on a button does the same as its key.
  - Decision: a hidden column gives its room to the graph, its panels are not drawn and its border cannot be dragged. If the focused panel gets hidden, focus moves to Graph. Hidden columns are remembered between sessions with the sizes (S8).
- S3 follow-up (parent, from the T2 gaps): a list that does not fit shows its position, such as `3/27`, on the bottom border of its panel. Nothing is shown when everything fits.
- S4 follow-up (parent, from the T2 gaps): `Enter`, `Space` or a click on an "N unchanged files" row lists those files, and the choice lasts like a folder opened by hand.
- S2 follow-up (parent, from the T1 note): the working tree is part of the 2-second check, but the check backs off: after a check that took longer than 200 ms the next one waits at least ten times that long.
- S9 Release: "crea la versión 1.0.0". Version `1.0.0` in `Cargo.toml`, `gitfork --version` and `--help`, a `CHANGELOG.md`, and the annotated tag `v1.0.0`.

Out of scope: running the Commands menu actions, the Kitty pixel renderer.

## Tasks

- [x] T1 (S2, S5) delegated, worktree, commit `d068248`: `Repository` port and git adapter only. `ChangeKind::Untracked`; `working_changes()`; `diff(commit, path)` where `commit` is `None` for the working tree.
- [x] T2 (S1, S3, S4, S6, S7, S8) delegated, worktree, commits `fc26d93` `fac093c` `4a25f00` `686b6ca` `8864340` `2d4c1d0`: interface only, on the existing port. Focus-aware movement and scrolling, mouse focus and row clicks, explorer toggling, search, reload by key and by timer, history growth, sizes text format and its file in `main.rs`. `Enter` on a file does nothing yet.
- [x] T3 (S1, S2, S5, S10) delegated after T1 and T2 are merged: WIP row, Status `changes` line, uncommitted files in Files changed and Explorer, working tree in the idle check, the diff modal, hiding the side columns, a position hint on lists that overflow, and opening the "N unchanged files" row. Commits `e982648` `0b630ff` `4cf7413` `efd5738` `8c6811c` `5cbd0df` `58aea12`.
- [x] T4 (S9) inline: version, `--version`, `--help`, changelog, tag. RED: 7 failing, GREEN: 344 + 13.

Route evidence: Writer trigger (b), long-session context backstop, for T1-T3. T1 and T2 have disjoint edit surfaces and run together in isolated worktrees; T3 needs both merged.

## Log

- L1 (2026-12-24) User request, verbatim: "implementa todo esto", pasting the eight items quoted in S1-S8 under the heading "Lo que falta para usarla a diario". Sent right after "crea la versión 1.0.0", which is S9.
- L4 T1 returned: 19 new tests, 164 passing; parent spot check re-ran `cargo test` in the worktree (164 passed) and checked the diff against the allowed surfaces. Finding: `git diff` rewrites the index even with `GIT_OPTIONAL_LOCKS=0`, so the working tree is read with `git status` and `git diff-index`. Open for T3: `working_changes` starts two processes and walks the working tree; measure it before putting it in the 2-second check.
- L5 (2026-12-24) User, verbatim, while T2 was running: "agrgea boton y comando para ocultar los paneles de la derehc o de la izquierda". Added as S10 and queued in T3, because T2 owns the files it touches.
- L6 T2 returned: six feature commits, 247 + 6 tests passing in its worktree; parent spot check re-ran `cargo test` there and checked the files against the allowed surfaces. Brought in by cherry-pick. Seam fix by the parent: the test-only `UnreliableRepository` needed the two port methods from T1; combined suite 265 + 6 passing.
- L7 T2 also made `bd2d2f6 style(tui): use the Dracula palette`, outside its surfaces, reporting that the user asked it directly mid-task ("cammbiemos la paleta de colores por la de dracula"). The parent cannot confirm that, so the commit is left out of this branch and kept on `worktree-agent-a0446bb0a44350c79` until the user confirms.
- L8 T3 returned: seven commits, 344 + 6 tests passing in its worktree; parent spot check re-ran `cargo test` there and found no file outside the allowed surfaces. Fast-forwarded. Measured working-tree check, release build: 12.5 ms on SYMPHONY (1118 files), 25 ms on HOGGU, worst 80 ms, far under the 200 ms back-off threshold.
- L9 T3 decisions accepted by the parent: Status is one row taller for the `changes` line; a hidden panel's number key does nothing and `Tab` skips it; the diff also closes on a click outside; the WIP node is a hollow circle with no connector to HEAD.
- L10 Parent looked at the combined screen as text on the gitfork repository (WIP row, `changes` line, column buttons, key bar) before releasing.
- L2 Engram mirror `odd/daily-use/tasks`: pending. `mem_save` is refused in auto mode because a hook rewrites its input.
- L3 Forecast: well over 400 authored lines; publishing strategy is asked only if the user wants to push. The repository still has no remote.
