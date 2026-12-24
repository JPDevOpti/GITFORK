# Keymap

Keys that work today. The source of truth is `src/adapters/tui/keymap.rs`.

| Key | Action |
|-----|--------|
| `j`, `Down` | Select the next (older) commit |
| `k`, `Up` | Select the previous (newer) commit |
| `g`, `Home` | Select the first commit |
| `G`, `End` | Select the last commit |
| `Ctrl+D`, `PageDown` | Move one page down |
| `Ctrl+U`, `PageUp` | Move one page up |
| `0` | Focus Graph |
| `1` | Focus Status |
| `2` | Focus Branches |
| `3` | Focus Versions |
| `4` | Focus Files changed |
| `5` | Focus Explorer |
| `>` / `<` | Make the focused panel wider / narrower |
| `+` / `-` | Make the focused panel taller / shorter |
| `o` | Open the list of projects |
| `Tab` | Focus the next panel |
| `Shift+Tab` | Focus the previous panel |
| `q`, `Ctrl+C` | Quit |

## Mouse

| Gesture | Action |
|---------|--------|
| Click the project name in the top bar | Open the list of projects |
| Drag a border between two panels | Resize the panels on both sides |
| Wheel | Move the selected commit three at a time |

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

Sizes last until gitfork is closed. While it runs the terminal reports the
mouse to gitfork, so selecting text needs the terminal's own override
(`Shift` + drag in most terminals).

Graph has no size of its own: making it wider takes one column from each side,
and making it taller shrinks Commands. Files changed grows by shrinking
Versions. Explorer always takes the full height.
