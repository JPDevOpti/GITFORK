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
| `Tab` | Focus the next panel |
| `Shift+Tab` | Focus the previous panel |
| `q`, `Ctrl+C` | Quit |

## Mouse

| Gesture | Action |
|---------|--------|
| Drag a border between two panels | Resize the panels on both sides |
| Wheel | Move the selected commit three at a time |

Sizes last until gitfork is closed. While it runs the terminal reports the
mouse to gitfork, so selecting text needs the terminal's own override
(`Shift` + drag in most terminals).

Graph has no size of its own: making it wider takes one column from each side,
and making it taller shrinks Commands. Files changed grows by shrinking
Versions. Explorer always takes the full height.
