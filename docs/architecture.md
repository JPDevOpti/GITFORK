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
repository and hands it to the interface as a `Repository`.

## Interface: state apart from drawing

| File | Role |
|------|------|
| `adapters/tui/app.rs` | Holds state; `update` is the only function that changes it |
| `adapters/tui/keymap.rs` | Translates a key press into an `Action` |
| `adapters/tui/panels/*.rs` | Pure `render` functions, one per screen region |
| `adapters/tui/theme.rs` | Colors |

A key press flows one way: `keymap::action_for` → `App::update` → `App::render`.

## Decisions

| Topic | Decision | Why |
|-------|----------|-----|
| Language and UI | Rust with Ratatui | No garbage collector; only changed cells are redrawn |
| Reading the repository | gitoxide (`gix`) behind the `Repository` port | Reads in process, with no `git` process per query; the port keeps the interface unaware of it |
| Writing (merge, rebase, push) | The system `git` | Respects the user's config, hooks and credentials |
| Graph rendering | Box-drawing characters first, Kitty graphics later | Characters work in every terminal; pixels need protocol support |

## Adding a panel

1. Add a variant to `Panel` in `adapters/tui/panels/mod.rs`, with its number and label.
2. Create `adapters/tui/panels/<name>.rs` with a `render` function.
3. Give it an area in `App::render`.
4. Extend the layout tests in `adapters/tui/app.rs`.
