# Keymap

Keys that work today. The source of truth is `src/adapters/tui/keymap.rs`.

| Key | Action |
|-----|--------|
| `j`, `Down` | Move down in the focused panel |
| `k`, `Up` | Move up in the focused panel |
| `g`, `Home` | Go to the first row |
| `G`, `End` | Go to the last row; in the graph, load the whole history first |
| `Ctrl+D`, `PageDown` | Move one page down |
| `Ctrl+U`, `PageUp` | Move one page up |
| `Enter` | On a branch or a version: select its commit in the graph. On a folder: open or close it. On an `· N unchanged` row: list those files. On a changed file: open its diff |
| `Space` | Open or close the folder under the cursor of the Explorer; on an `· N unchanged` row, list those files |
| `l`, `Right` | Open the folder under the cursor of the Explorer |
| `h`, `Left` | Close the folder under the cursor of the Explorer |
| `0` | Focus Graph |
| `1` | Focus Status |
| `2` | Focus Branches |
| `3` | Focus Versions |
| `4` | Focus Files changed |
| `5` | Focus Explorer |
| `>` / `<` | Make the focused panel wider / narrower |
| `+` / `-` | Make the focused panel taller / shorter |
| `[` | Hide the left column, or show it again |
| `]` | Hide the right column, or show it again |
| `/` | Search the commits |
| `n` / `N` | Go to the next / previous commit that matches the search |
| `Esc` | Close the diff; otherwise end the search |
| `Ctrl+R`, `F5` | Read the repository again |
| `o` | Open the list of projects |
| `Tab` | Focus the next panel |
| `Shift+Tab` | Focus the previous panel |
| `q`, `Ctrl+C` | Close the diff or the list of projects when one is open; otherwise quit |

## Movement

The movement keys act on the focused panel.

| Focused panel | What moves |
|---------------|------------|
| Graph | The selected row; next is the older commit |
| Branches, Versions, Files changed, Explorer | The cursor row; the list scrolls to keep it in view |
| Status | Nothing |

The cursor row is drawn as a band across the focused panel. While they are
not focused, Branches keeps the band on the checked-out branch and Versions
on its first row, which says where the checked-out commit stands. In
Branches the cursor steps over the `LOCAL` and `REMOTE` headings.

A list that does not fit its panel shows where the cursor is on the bottom
border of the panel, such as `3/27`. Branches counts branches, not headings.
Nothing is shown while the whole list fits.

`Enter` on a branch or a version selects its commit in the graph, when that
commit is among the loaded ones. On the first row of Versions it selects the
checked-out commit. On a changed file, in Files changed or in the Explorer,
it opens the [diff](#diff) of that file; on a file that did not change it does
nothing.

## Diff

`Enter` or a click on a changed file, in Files changed or in the Explorer,
opens a modal with the unified diff of that file: what the selected commit
changed in it, compared with its first parent. On the `// WIP` row it is the
working tree compared with the checked-out commit, and a file git does not
know yet is shown as added in full.

Added lines are green, removed lines red, and each hunk header (`@@ … @@`) is
highlighted across the modal. The lines before the first hunk, which name the
file, are dimmed. Lines wider than the modal are cut.

| While the diff is open | Action |
|------------------------|--------|
| `j` / `k`, arrows | Scroll one line |
| `Ctrl+D` / `Ctrl+U`, `PageDown` / `PageUp` | Scroll one page |
| `g` / `G`, `Home` / `End` | Go to the first / last line |
| Wheel | Scroll three lines |
| `Esc`, `q`, `Ctrl+C`, click outside | Close the diff |

Every other key and click waits until the diff is closed. When the diff does
not fit, the bottom border shows the last line in view and the total, such as
`34/101`. A file without differences says `no differences to show`, and a diff
that cannot be read shows the reason in the modal.

## Working tree

While the working tree differs from the checked-out commit, the graph starts
with one more row, above the newest commit:

```text
○   // WIP · 3 modified · 1 untracked
```

It counts the uncommitted files of each kind: added, modified, deleted and
untracked. Staged and unstaged changes count alike, and ignored files never
appear. The node is hollow and sits on the lane of the checked-out commit. The
Status panel shows the same counts on its `changes` line, or `clean`.

The row is selected like a commit: move up to it from the first commit, or
click it. Files changed and Explorer then show the uncommitted files, with `?`
for the ones git does not know yet, on the tree of the checked-out commit. The
bottom line of the graph says `working tree` instead of a position.

gitfork still starts on the checked-out commit. The row is never a match of a
search.

## Search

`/` starts a search, typed into the bottom line of the graph. Ignoring case,
a commit matches when the text is part of its summary, of its author's name
or of the name of a branch or tag on it, or when its hash starts with the
text. Only the loaded commits are searched (see [History](#history)).

| While typing | Action |
|--------------|--------|
| Any printable key | Add it to the search; `q`, `j`, `o` and the rest are text here |
| `Backspace` | Erase the last character |
| `Enter` | Keep the selected match and stop typing |
| `Esc` | Go back to the commit the search started on |
| `Ctrl+C` | Quit |

As each key is typed the selection jumps to the first match from the top of
the graph, and the bottom line shows `match 1 of 17`, or `no match` with the
selection back where the search started.

After `Enter` the search stays on the bottom line: `n` goes to the next match
and `N` to the previous one, both wrapping around, and the line shows which
match is selected, or how many there are once the selection is moved off
them. `Esc` ends the search and leaves the selection where it is. A click
also stops the typing and keeps the search.

## History

gitfork starts with the newest 5000 commits. When the selection reaches the
last loaded commit and older ones exist, twice as many are loaded and the
selection stays on its commit. `G` in the graph loads the whole history and
goes to its oldest commit. While part of the history is left out, the bottom
line of the graph says how many commits are loaded.

## Reloading

gitfork also reloads by itself: while no key or mouse input is waiting it
checks the repository every 2 seconds, and reads it again when the checked-out
commit, the branches, the tags or the uncommitted changes of the working tree
differ from what is shown. A commit made from another terminal, or a file
saved in an editor, shows up without pressing anything.

Checking the working tree runs `git` and looks at the files, which takes
longer in a large project. A check that takes more than 200 ms is not repeated
after 2 seconds: the next one waits ten times as long as that check took.
`Ctrl+R` and `F5` still reload at once.

A reload keeps the selected commit, also when the row of the working tree
appears or disappears above it. If that commit no longer exists, the
checked-out one is selected. The row of the working tree stays selected while
there are uncommitted changes; once the working tree is clean, the checked-out
commit is selected. If the repository cannot be read, what was shown
stays and the bottom line of the graph says why.

## Explorer folders

A folder starts open when it holds a file the selected commit changed, and
closed otherwise. `Enter`, `Space` or a click flips the folder under the
cursor; `l` opens it and `h` closes it.

A folder that holds nothing but another folder shares its row with it, as in
`backend/app/`. The row stands for the innermost folder: that is the one the
keys open and close.

Each changed file shows the lines the commit added and deleted, and the letter
of its change. In kitty and ghostty, folders and files also carry an icon.

When the whole tree does not fit, the unchanged files of each folder are
folded into one `· N unchanged` row. A folder opened by hand is the
exception: it lists every file it holds. `Enter`, `Space` or a click on an
`· N unchanged` row lists those files, and counts as opening their folder
by hand.

What is opened or closed by hand is remembered per project until gitfork
closes, and stays that way when another commit is selected.

## Side columns

`[` hides the left column (Status, Branches, Versions and Files changed) and
`]` the right one (Explorer); the same key shows the column again. The top
border of the Graph carries a button at each end, next to the column it
controls: `«` at the left end hides the left column and turns into `»` to
bring it back, and the right end mirrors it. A click on a button does the same
as its key.

A hidden column gives its room to the graph. Its panels are not drawn and
cannot take the focus: their number keys do nothing and `Tab` passes over
them. If the focused panel is hidden, the focus moves to the Graph. The border
of a hidden column cannot be dragged, and resizing leaves its width alone, so
the column comes back as wide as it was.

## Mouse

| Gesture | Action |
|---------|--------|
| Click the project name in the top bar | Open the list of projects |
| Click `«` or `»` on the top border of the graph | Hide or show the column at that end |
| Drag a border between two panels | Resize the panels on both sides |
| Click inside a panel | Focus it |
| Click a commit or the `// WIP` row in the graph | Select it |
| Click anywhere while a search is typed | Also stop typing, keeping the search |
| Click a row of a list | Move the cursor of that panel to it |
| Click a folder in the Explorer | Open or close it |
| Click a changed file, in Files changed or in the Explorer | Open its diff |
| Click an `· N unchanged` row | List those files |
| Wheel over the graph | Move the selected row three at a time |
| Wheel over a list | Scroll it three rows; the cursor follows only to stay in view |

A border is shared by the panels on both sides, so pressing on it always
starts a drag and never counts as a click on either panel.

## List of projects

Lists the git repositories found under the home directory, up to four folders
deep, most recently modified first. A project counts as modified when its
folder changes or when git commits, switches branch or stages in it. Hidden folders and dependency folders such as `node_modules` and
`target` are not searched.

| Input | Action |
|-------|--------|
| `j` / `k`, arrows, wheel | Move through the list |
| `Enter`, click on a project | Open it |
| `Esc`, `q`, click outside | Close the list and keep the current project |

While it runs the terminal reports the mouse to gitfork, so selecting text
needs the terminal's own override (`Shift` + drag in most terminals).

## Panel sizes

Sizes, and which side columns are hidden, are remembered between sessions.
They are saved on quit to
`$XDG_CONFIG_HOME/gitfork/layout`, or to `~/.config/gitfork/layout` when that
variable is not set, and read at start:

```text
proportional=true
left=78
right=46
status=6
branches=12
versions=6
commands=7
hide_left=false
hide_right=false
```

`left` and `right` are the widths of the side columns, `hide_left` and
`hide_right` say whether each is hidden, and the rest are heights.
While `proportional` is `true` the side columns follow the width of the
screen and `left` and `right` are not used; resizing a column by hand turns it
off. A missing or unreadable file means the default sizes, a missing key its
default, and unknown keys are ignored. Deleting the file restores the
defaults.

Graph has no size of its own: making it wider takes one column from each side,
and making it taller shrinks Commands. Files changed grows by shrinking
Versions. Explorer always takes the full height.
