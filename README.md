# Saber IDE

Native GPUI desktop IDE for Saber Foundry. The compiler, CLI, runtime, and compiler tests live in the sibling compiler repository (`../saber-foundry`).

The retired Svelte 5 + Tauri 2 IDE is preserved on the `legacy-tauri` branch.

## Requirements

- Rust 1.101+ (`gpui = 0.3.0` uses APIs stabilized in 1.101)
- A built Saber Foundry CLI (`../saber-foundry/target/release/saber` preferred, or `target/debug/saber`), or set `SABER_CLI`. Release is selected first because the runtime overhead per node is much lower.
- Linux Wayland/X11 development libraries (Vulkan/Wayland/X11/XKB/fontconfig) to build and run the GPUI app

## Build and run

From the repository root:

```bash
cd ../saber-foundry && cargo build           # build the compiler/CLI
cd ../saber-ide
./gpui/run.sh [project-path]                 # incremental build + launch
```

`gpui/run.sh` unsets `SABER_FOUNDRY_PYTHONPATH`, auto-detects the sibling Rust `saber` CLI under `../saber-foundry/target/{release,debug}/saber`, and can be overridden with `SABER_CLI`.

Run directly with Cargo:

```bash
cd gpui
cargo run -p saber-app --bin saber-ide-gpui -- [project-path]
```

With no project path, `SABER_PROJECT` is used, then the last project from config, otherwise the welcome/recent-projects view is shown.

Relevant environment overrides: `SABER_CLI`, `SABER_BACKEND` (`rust`/`rust-cli` or legacy `python`/`legacy-python`), `SABER_PYTHON`, `SABER_FOUNDRY_PYTHONPATH` (legacy Python compiler fallback only), `SABER_RUN_TIMEOUT_SECS`, `SABER_OPENCODE_WAIT_TIMEOUT_SECS`, `SABER_IDE_CONFIG_DIR`.

## Tests and checks

```bash
cd gpui
cargo test -p saber-core
SABER_CLI=../../saber-foundry/target/debug/saber cargo test -p saber-host
cargo test -p saber-app --lib
cargo test -p saber-app --test visual -- --nocapture
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
```

- Compiler-dependent host tests skip when the backend is unavailable.
- The visual test captures `gpui/target/tmp/visual/reference_graph.png` using GPUI's headless wgpu renderer.
- IDE-specific fixtures live under `tests/fixtures/`.

## Architecture

- `gpui/crates/saber-core` — pure graph/catalog/type logic: Excalidraw import/serialization, canvas geometry/routing/wiring, validation, diagnostics parsing, `.saber`/`.tests`/`.vars`/`.signals` sidecars, scaffolding, abstract/graph nodes, keybindings, history, clipboard.
- `gpui/crates/saber-host` — workspace file operations, compiler `saber` CLI process integration (check/run/trace/test), docstrings, PTY terminal management, OpenCode integration, JSON config persistence.
- `gpui/crates/saber-app` — GPUI shell, canvas and node authoring, inspector, modals, terminal dock, settings, keyboard/pointer input, and the `saber-ide-gpui` binary.
- `gpui/scripts/` — dev-only Wayland virtual-input tools (`waydrv.py`/`drive.py`) for live UI driving.

The compiler boundary is strictly out-of-process: the IDE invokes the `saber` CLI and consumes its JSON/JSONL output. Graph persistence stays compatible with legacy projects: standard `.excalidraw` files plus `.saber`, `.tests`, `.vars`, and `.signals` sidecars.

App config is stored at `$SABER_IDE_CONFIG_DIR/config.json` if set, else `$XDG_CONFIG_HOME/saber-ide/config.json`, else `$HOME/.config/saber-ide/config.json`.

## Features

- Project tree and open graph/text tabs with unsaved-change confirmation, save/undo/redo, rename/delete, and recent projects
- Canvas authoring: palette insert/search, pin-drag and best-effort wiring, multi-select/marquee, node drag/move/navigation, Delete/Backspace, node/wire/comment context actions, clipboard copy/cut/paste/duplicate, wire waypoints, straight/curved/orthogonal wire styles with rounded elbows, grid snapping, Alt/middle-drag panning, scroll/two-finger touchpad panning, Ctrl+scroll and pinch zooming, per-node order badges (addition order, or selection order for wiring)
- Nested graph overlays with breadcrumb/back/close, mounted levels, cycle/duplicate-editor guards
- Comments (`C` free note, `Shift+C` area note): inline edit, drag/resize, sticky nodes, color/background styling
- Node contract editing: literal values, event names/signals/mode, `.vars` bindings, start/return/break_tuple pins, multi exec pins with optional `execIn`/`execOut` names, output `emitsOn` ownership for event components, abstract-node contracts and output mocks
- Node identity editing: rename nodes (alias-preserving script function via `function`), optional `displayName` labels, and automatic best-effort canvas pin/wire refresh after contract changes plus a selected-node Regenerate Node action
- Visual `.saber` catalog editor: canvas-style node cards with editable contract/source/pin fields, drag reorder, collapse/all, search filter, inline validation, Visual/JSON toggle, and node rename with previewed reference updates across `.tests`, graphs, scripts, and fragment/script files
- Visual `.signals` and `.tests` sidecar editors with card-based editing, add/remove flows, inline validation, and Visual/JSON toggles
- Signal definitions, value/queue graph variables (`queue<T>` with optional language, capacity, error-only `onFull`), and raw `.vars`/`.signals` sidecar editing with save/reload diagnostics; `add_to_queue`/`close_queue` builtins replace the retired callable/job queue nodes
- Graph nodes: create from graph, use-as-node, remove-as-node flows
- Node creation modals for Python/Rust/abstract script nodes and graph nodes, with scaffolding, `.tests` initialization, and docstring/doc-comment display
- Check action runs `saber check --json` and reports per-node compile status, artifact cache keys, diagnostics, and errors in the inspector/bottom panel
- Node tests inspector with run/add/delete via the CLI test command
- Resizable bottom PTY terminal dock with tabs, ANSI scrollback, bracketed paste/copy, new shells, and Run opening a fresh tab executing `saber run <relative graph>`
- OpenCode integration: Settings connection test/save/clear, selected-node/graph agent session modal with editable/protected paths and permission rules, background session launch/wait/status, external web UI opening
- Appearance: 10 color themes with dark/light modes, configurable UI and code fonts, keyboard-shortcut recording/reset

### Keyboard shortcuts

Default graph shortcuts (remappable in Settings → Keyboard Shortcuts):

| Action | Default |
|---|---|
| Insert node at cursor (catalog picker + **Create new node…**) | `a` |
| Search and select graph nodes | `s` |
| Wire selected nodes in selection order | `w` |
| Focus left/down/up/right | `h` / `j` / `k` / `l` |
| Move selected nodes | `Ctrl+h/j/k/l` |
| Fine move (1 flow unit) | `Ctrl+Shift+h/j/k/l` |
| Select first/last selected node | `[` / `]` |
| Add free comment / area comment | `c` / `Shift+C` |

Fixed shortcuts include Save, Undo/Redo, Run, `Ctrl+Enter`, `F5`, `Ctrl+A`, `Escape`, `Delete`/`Backspace`, and `Tab`.

Every node shows an order number badge: default addition order normally, or selection order (1, 2, 3…) while multiple nodes are selected (matching `w` wiring order). `Tab`/`Shift+Tab` cycles nodes in default order, or the active node within a multi-node selection; holding `Tab` selects orphaned nodes (or narrows an existing selection to its orphaned nodes).

## Creating nodes with OpenCode

Connect OpenCode in **Settings** (executable, optional server URL/password; **Connect** tests via `opencode api get /api/info`). Node creation supports three modes:

1. **Agent (simple)** — scaffolds a single-node `<node_name>.saber` fragment, script stub, and `.tests` entry; the agent fills them in. Fragment merges into the sibling `.saber` on first compilation.
2. **Agent (expanded)** — the IDE writes the contract directly into `.saber`, scaffolds stub/tests, and the agent edits only script and tests.
3. **Manual** — the IDE writes contract, script stub, and tests with no OpenCode session.

Interactive sessions open an OpenCode web deep link with a short-lived pairing code. Autonomous sessions are awaited (`POST /api/experimental/session/<id>/wait`) with a lower-right status indicator, then the project rescans.

Session permissions deny by default: read/glob/grep in project; edits only to scaffolded script, tests, and (simple mode) the new fragment; `.saber` catalog edits and `.env` reads denied; shell/outside-project access denied; `question` allowed only interactively.

## Shared schema

The `schema/` git submodule points at the shared Saber schema repository (`../saber-schema`). It currently provides `type-system.json`, consumed by both this IDE and the compiler for canonical types, resources, containers, Rust mappings, and type-picker options. Update the shared schema repo and bump the submodule pointers in both repositories rather than editing copies.
