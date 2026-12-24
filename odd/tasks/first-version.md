# first-version

Objective: first read-only version of gitfork showing real repository data in every panel of the approved mockup.
Branch: `feat/first-version` (from `feat/read-repository`). Delivery strategy: ask-on-risk. Test runner: `cargo test`; also `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings`.

## Specs

- S1 Graph: "una aplicacion TUI para teerminal tipo lazygit que nos va a permitir ver de un proyecto un mapa ... ttipo git  kraken". Commits of every branch drawn as colored lanes with merges and branch-offs, plus branch/tag labels, message, author, age and hash. A commit can be selected with the keyboard.
- S2 Status panel: "este debe decir que rama estamso y  ultimo commit".
- S3 Branches panel: "este debe decir las ramas tanto locales como remotas y cyal estamos".
- S4 Versions panel: "esta las versiones del sistem en el que se esta trabajando". Assumption (mine, unconfirmed by the user): versions are the project tags, with the unreleased work on top.
- S5 Files changed panel: "un listado de los archivos modificados en este commit" (the commit selected in the graph).
- S6 Explorer panel: "mostrar es explorador de archivos del proyecto con sus carpetas y archivos cambiados tipo tree".
- S7 Commands panel: "debe ser un menu con lso diferentes comandos  para usar sin tener que escribir el codigo". Out of scope for this version: executing commands that change the repository; the menu is shown but not wired.
- S8 Top bar: "en esa sección debe decir el ultimo commit subido y por quien en que rama nada mas".
- S10 Resizing: "sebe permitir hacer mas pequep o mas grande los paneles". Assumption (mine): by dragging a border with the mouse and with keys on the focused panel; sizes last for the session only.
- S11 Project picker: "cuando le de click en el nombre del proyecto salga un modal que  me permita selecionar proyecto, de mi mi pc". Assumption (mine): projects are the git repositories found under the home directory, a few levels deep.
- S9 Delivery: "cuando tengas la primera versión correlo para yo verlo".

## Tasks

- [x] T1 (S1) inline: lane layout algorithm in `src/graph` (children-first ordering + lanes). RED: 10 failing, GREEN: 45 passing.
- [x] T2 (S1-S4, S8) inline: `app` snapshot: load commits/branches/tags, labels per commit, versions, last push, ages. Also the port and git adapter half of T5 (`changes`, `files`, `head_commit`). RED: 18 failing, GREEN: 67 passing.
- [x] T3 (S1) inline: graph panel with box-drawing lanes, selection and scrolling. Tests alongside (no RED observed); mutation checks on corner, selection band, version text and scroll all caught.
- [x] T4 (S2-S4, S8) inline: status, branches, versions panels and top bar. Tests alongside.
- [x] T5 (S5, S6) inline: commit files and project tree (port + git adapter + panels). Adapter half RED/GREEN in T2; panels tested alongside.
- [x] T6 (S7, S9) inline: commands menu (display only), key bar, run in a Kitty window. Menu shown, not connected; launched in Kitty on a real repository.
- [x] T7 (S10) inline: resizable panels (`tui/layout.rs`, mouse drag, keys). Layout RED: 10 failing, GREEN: 18. App wiring tested alongside; drag and wheel mutations caught.
- [x] T8 (S11) inline: project picker modal (workspace port, home scan, click on the project name). Discovery RED: 6 failing, GREEN with the rest at 143. Modal and wiring tested alongside; name-click and switch mutations caught. Real scan: 16 projects in 2 ms.

Route evidence: all inline; no Writer trigger (units share the port, the snapshot and `App`, so they are not independent).

## Log

- L1 (2026-12-24) User request, verbatim: "sigue con el siguiente paso para dejar listo el sistema  cuando tengas la primera versión correlo para yo verlo"
- L2 Engram mirror `odd/first-version/tasks`: pending. `mem_save` is refused in auto mode because a hook rewrites its input.
- L4 Decision: commit details (`changes`, `files`) use the `git` binary, one process per selected commit; gix stays for the bulk reads. Reason: git already yields per-file line counts.
- L5 Decision: "ultimo commit subido" is read as the newest commit on any remote branch (my interpretation).
- L6 Checked against real repositories with a throwaway text dump of the screen (SYMPHONY, 404 commits); fixes: adaptive label column, compact explorer tree, clipped status line.
- L7 (2026-12-24) User, verbatim, with a screenshot of the border between Graph and Explorer: "sebe permitir hacer mas pequep o mas grande los paneles"
- L8 (2026-12-24) User, verbatim, with a screenshot of the Explorer cutting file names: "esye de  base debe ser amas grande". Default Explorer width raised from 36 to 48 columns (my choice of value). RED: 2 failing, GREEN: 117.
- L9 (2026-12-24) User, verbatim, with a full-screen screenshot after resizing by hand: "por defectos en pantalla completa eesto s deben ser las proporciones". Measured on it: 264x57 cells, left column 78, Explorer 46, heights unchanged (5, 12, 6, commands 7). Default columns now follow 29.5% and 17.4% of the width until resized by hand; floors of 28 and 36 columns are mine. RED: 10 failing, GREEN: 121.
- L10 (2026-12-24) User, verbatim, with a screenshot of the top bar: "cuando le de click en el nombre del proyecto salga un modal que  me permita selecionar proyecto, de mi mi pc"
- L11 (2026-12-24) User, verbatim, with a screenshot of the project list: "este debe ser en ordenn de mas reciente modificado". Modified is read as the newest of the project folder, `.git/HEAD`, `.git/index` and `.git/logs/HEAD` (my definition). RED: 2 failing.
- L12 (2026-12-24) User asked "hagamos comit y puhs del proyecto". Nothing was uncommitted; push is blocked: the repository has no remote and the destination is the user's to give.
- L3 Forecast: well over 400 authored lines; publishing strategy is asked only if the user wants to push.
