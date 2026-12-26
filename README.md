# Saber IDE

Desktop IDE for Saber Foundry. The compiler, CLI, runtime, and compiler tests live in the sibling compiler repository (`../saber-foundry`).

## Requirements

- Node.js 22+
- Rust + Tauri prerequisites
- Python 3.14+ with the Saber Foundry compiler available on `PYTHONPATH` or installed as a package

## Setup

Install the compiler in editable mode (or set `SABER_FOUNDRY_PYTHONPATH`):

```bash
# compiler repo
pip install -e ../saber-foundry
# or:
export SABER_FOUNDRY_PYTHONPATH=/path/to/saber-foundry/src
```

Then install and run the IDE:

```bash
npm install
npm run tauri dev
```

The IDE resolves the compiler from `SABER_FOUNDRY_PYTHONPATH` first, then from the active Python environment (`saber_foundry` package), then from a `saber`-capable installed environment. It no longer assumes a repository-relative compiler checkout.

Environment overrides:

- `SABER_PYTHON` — Python interpreter to use (default probes `python3`, `python`)
- `SABER_FOUNDRY_PYTHONPATH` — explicit compiler `src/` directory
- `SABER_RUN_TIMEOUT_SECS` — graph run timeout (default 30)
- `SABER_OPENCODE_WAIT_TIMEOUT_SECS` — autonomous OpenCode wait timeout (default 1800)

## GPUI desktop port (`gpui-port`)

This branch also contains a native GPUI desktop port under `gpui/`; the Svelte/Tauri app remains on `main`.

- Requires Rust 1.101+ (for `gpui = 0.3.0`).
- Launch with `./gpui/run.sh [project-path]`. The script incrementally rebuilds the app before launching, clears `SABER_FOUNDRY_PYTHONPATH`, and auto-detects a sibling Rust `saber` CLI under `../saber-foundry/target/{debug,release}/saber` (or set `SABER_CLI`).
- The GPUI host uses the same out-of-process compiler boundary and preserves `.excalidraw` plus `.saber`/`.tests`/`.vars`/`.signals` sidecars.
- Config is stored under `$SABER_IDE_CONFIG_DIR/config.json`, else `$XDG_CONFIG_HOME/saber-ide/config.json`.

```bash
cd gpui
cargo test -p saber-core
cargo test -p saber-host
cargo test -p saber-app --lib
cargo test -p saber-app --test visual -- --nocapture
cargo clippy --workspace --all-targets -- -D warnings
```

See `AGENTS.md` for the module layout and testing layers.

## Development tests

```bash
npm test
npm run check
npm run build

cd src-tauri
SABER_FOUNDRY_PYTHONPATH=/path/to/saber-foundry/src cargo test
```

IDE-specific test fixtures live in `tests/fixtures/` in this repository.

## Shared schema

The `schema/` git submodule points at the shared Saber schema repository. It currently provides `type-system.json`, consumed by both this IDE and the compiler for canonical types, resources, containers, Rust mappings, and type-picker options. Update the shared schema repo and bump the submodule pointers in both repositories rather than editing generated copies.

## IDE features

- Project tree, node search, canvas zoom/pan, connect/delete/duplicate-free editing
- Unified open-file tabs for graphs and text files: multiple graphs stay mounted with their own unsaved changes, undo history, viewport, and dirty indicators; switching tabs preserves state, and closing a dirty tab prompts before discarding
- Right-click a canvas node (or a node in the project tree) to open its script or graph in a new tab
- In-place nested graph editing: double-click a graph node (or use **Edit graph in place** in Node Details / the node context menu) to open its inner graph as an inset overlay over the dimmed parent graph. Overlays support nesting, breadcrumb navigation, mounted levels that preserve unsaved changes, cycle/duplicate-editor guards, and a configurable inset in Settings → Canvas
- Material Symbols icons across the tree, toolbars, menus, dialogs, and panels
- **Settings → Appearance**: dark/light mode switch plus themes (Saber, Tokyo Night, Dracula, Nord, Catppuccin, Gruvbox, One Dark, Rosé Pine, Solarized, GitHub), each with dark and light palettes persisted locally
- Start/return graph interface editing in Node Details
- Language selector in node creation: Python or Rust stubs, `.saber` metadata, and `.tests` initialization
- Python docstrings and Rust `///` doc comments shown for selected script nodes
- Script compile checks for Python and Rust in the IDE delegate to the backend preflight compiler, including declared `files` helper scripts/packages and Rust Cargo dependencies (`rustc`/Cargo required for Rust nodes)
- Node contract **Inputs** and **Outputs** type fields in the New Node and Edit Node Contract dialogs use the same searchable recursive type picker as graph variables (canonical Saber pin types, nested `list<T>`/`map<string, T>`, no resource types on script pins)
- `Create Base Node` wizard (`N`) and `New Graph` (`G`) creation
- `Use as Node…` converts a graph into a reusable graph-node catalog entry
- Wire routing: curved by default, orthogonal (Excalidraw `elbowed` + `fixedSegments`) optional; waypoints via double-click
- Undo/redo (`Ctrl/Cmd+Z`, `Ctrl/Cmd+Shift+Z`/`Ctrl+Y`, toolbar buttons) for graph document edits
- Recent projects, custom unsaved-change confirmation
- **Check** toolbar action runs graph preflight (`saber check --json`) without executing nodes and reports per-node compile status, artifact cache keys, diagnostics, and errors in the bottom dock
- Global VS Code-style terminal panel (bottom dock beside the editor, with tabs, new-shell `+`, close, hide, and drag-resize). Terminals are real PTYs powered by `portable-pty` in Tauri and `@xterm/xterm` in the frontend; shells start in the active project root, and the panel toggles with `Ctrl+Backtick` (`Ctrl+Shift+Backtick` opens a new shell)
- **Run** saves the graph, opens a fresh project **Run** terminal tab, and visibly executes `saber run <relative graph>` in the shell, with output streaming directly into the terminal. A generated per-process `saber` shim is prepended to the terminal `PATH`, so the command resolves to the same Python backend used by the IDE
- Structured run reports and live trace streaming remain available from the CLI (`--json`, `--trace-jsonl`) and Tauri backend, but the first terminal Run version shows plain human-readable terminal output only; side-channel reattachment of clickable records/live canvas overlays is deferred
- The `a` insert menu lists each graph variable as **get `<name>`** and **set `<name>`** entries (setters omitted for queues); selecting an entry inserts a pre-bound `var`/`var_set` node, while generic `var`/`var_set` entries are hidden
- Backend status pill + actionable banner when Python/backend is missing

### Keyboard shortcuts and selection

The **Settings → Keyboard Shortcuts** section lets you remap graph/project shortcuts and restore defaults. Fixed shortcuts include Save, Undo/Redo, Run, `Ctrl+Enter`, `F5`, `Ctrl+A` (select all nodes), `Escape`, `Delete`/`Backspace`, and `Tab`.

Default graph shortcuts:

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

Selection and ordering behavior:

- Every node displays its order number badge. With no selection this is the default order in which nodes were added; with a selection it changes to selection order (1, 2, 3…).
- `w` best-effort wires adjacent selected nodes in selection order (1→2, 2→3, …), skipping incompatible or ambiguous pin pairs.
- The search/select menu (`s`) browses nodes already in the graph. `Enter` replaces selection and closes, `Ctrl+Enter` toggles the highlighted node, and `Shift+Enter` replaces selection with the range from the previous anchor to the highlighted node. The highlighted candidate gets high-visibility highlighting in the viewport while selected nodes get medium highlighting.
- `Tab` tap cycles nodes in default order from the beginning; with a group selected it cycles the active node within that selection. Holding `Tab` with no selection selects all orphaned nodes; holding it with a selection collapses the selection to its orphaned nodes. `Shift+Tab` cycles backwards.
- `a` opens the insert palette at the cursor and includes a **Create new node…** item that opens the normal New Node dialog and inserts the newly created node at the original palette position.

## Creating nodes with OpenCode

The IDE can hand node authoring off to an OpenCode session instead of editing the script itself.

### Connect OpenCode

Open **Settings** in the top bar (or **File → Settings…**):

- **OpenCode executable** — defaults to `opencode`
- **Server URL** — optional; leave blank to use the local OpenCode background service discovered by the CLI, or enter an explicit server such as `http://127.0.0.1:49374`
- **Password** — optional; passed as `OPENCODE_PASSWORD` when using an explicit server
- **Connect** tests the connection with `opencode api get /api/info` and stores the connection app-side (never in the project)

### Create Node

Use **+ Node** in the sidebar, **New Node…** in the directory context menu, or `N`. The top-level **Build node with Agent** toggle defaults on and yields three modes:

1. **Agent (simple)** — Agent toggle on, contract fold closed. Fill **Node name**, **Language**, **Prompt**, and optionally **Build autonomously**. The IDE scaffolds:
   - `<node_name>.saber` (single-node fragment with an empty starter contract)
   - the script stub (`<node_name>.py` or `<node_name>.rs`)
   - the node entry in the sibling `.tests`

   The agent is instructed to populate/edit those three files and define the final contract (exec pins, inputs, outputs, optional error pin), code, and tests. The existing `.saber` is protected and receives the node only when the fragment is consumed on first compilation.

2. **Agent (expanded)** — Agent toggle on, unfold **Define node contract manually**. The full contract form is revealed, and the IDE writes the contract directly into `.saber` (same as before), scaffolds the script stub and `.tests`, then opens an OpenCode session that edits only the script and `.tests`. `.saber` is protected.

3. **Manual** — Toggle **Build node with Agent** off. Define the node contract directly; the IDE writes the `.saber` entry, script stub, and `.tests` entry, with no OpenCode session, and opens the new script in the default editor.

In all agent modes the IDE writes scaffold files before starting the session. If OpenCode reports a failure, the scaffold remains and the error is shown in the dialog. The session is titled `Saber · create node <name>`.

**Opening the session:** interactive handoff opens an OpenCode web deep link for that exact session, including a short-lived single-use pairing code from `/api/pair` so the browser authenticates and lands directly in the new session.

**Autonomous handoff:** when **Build autonomously** is checked, the IDE does not open a browser. It shows a lower-right `Building <node_name>...` status with a spinner while waiting for the OpenCode session to finish (`POST /api/experimental/session/<id>/wait`), rescans the project, and then shows `Node <node_name> built!` (or a build-failure notification). The wait timeout defaults to 1800 seconds and can be overridden with `SABER_OPENCODE_WAIT_TIMEOUT_SECS`.

The session prompt is submitted via the OpenCode v2 API (`/api/session` and `/api/session/<id>/prompt`). The wait command uses `/api/experimental/session/<id>/wait`; this endpoint is part of OpenCode's experimental API surface.

OpenCode session permissions are built from explicit path lists:

- deny everything by default
- allow reads, glob, and grep in the project
- allow edits only to the exact scaffolded script, tests file, and (in simple mode) the new fragment file
- explicitly deny editing the existing `.saber` catalog (and protect `.env` reads)
- deny shell and outside-project directory access
- allow `question` only in interactive mode (omitted in autonomous mode)

For interactive sessions the IDE does not stream agent output: interact with the session in OpenCode, then return to the IDE and reload the project to see the agent's changes. Autonomous sessions are awaited as described above and refresh the project when they finish. Pending simple-mode fragments appear immediately after scaffolding; running the graph or tests compiles them into `.saber` and refreshes the project view.
