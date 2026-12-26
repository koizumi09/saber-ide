# AGENTS.md — Saber IDE

## Scope and repository layout

This repository is the **desktop IDE** for Saber Foundry: Svelte 5 frontend plus Tauri 2 Rust host. The compiler, CLI, runtime, and compiler tests live in a separate repository.

Local workspace layout (typical sibling checkout):

- `../saber-ide` — this repository
- `../saber-foundry` — compiler/CLI/runtime repository
- `../saber-schema` — shared language-neutral schema repository
- `schema/` — git submodule pointing at `../saber-schema`

Top-level paths:

- `src/` — Svelte/TypeScript frontend
- `src-tauri/` — Rust Tauri host (workspace/process management, terminal PTY, OpenCode integration)
- `tests/fixtures/` — IDE-owned fixtures (no longer read from the compiler repo)
- `.github/workflows/ci.yml` — frontend and Rust CI jobs
- `README.md` — IDE setup, features, shortcuts, and OpenCode handoff docs

## Compiler boundary and setup

The IDE must not assume a repository-relative compiler checkout. The Rust host resolves the compiler from:

1. `SABER_FOUNDRY_PYTHONPATH` (path to compiler `src/`), or
2. an installed Python package importable as `saber_foundry`.

It invokes the compiler out of process (`python -m saber_foundry ...`) and consumes CLI JSON / JSONL trace output. Frontend code must go through `src/lib/tauri.ts`; never import or execute compiler code in-process.

For local development:

```bash
pip install -e ../saber-foundry
# or:
export SABER_FOUNDRY_PYTHONPATH=/path/to/saber-foundry/src

npm install
npm run tauri dev
```

Relevant environment overrides: `SABER_PYTHON`, `SABER_FOUNDRY_PYTHONPATH`, `SABER_RUN_TIMEOUT_SECS`, `SABER_OPENCODE_WAIT_TIMEOUT_SECS`.

## Architecture map

- `src/App.svelte` — app shell: menubar, project sidebar/tree, open graph/text tabs, nested graph overlay stacks, global modals/notifications, settings/terminal visibility. It owns the global `TerminalPanel`.
- `src/components/CanvasInner.svelte` — main graph editor (Svelte Flow): node/edge rendering, selection/wiring, undo/redo, diagnostics, variables/signals, save/check/run wiring, nested graph overlays. This is the main integration point for graph editing behavior.
- `src/components/GraphCanvas.svelte` — Svelte Flow provider wrapper around `CanvasInner`.
- `src/components/SaberNode.svelte`, `SaberEdge.svelte` — custom node/edge rendering; edge paths come from `src/lib/canvas/edgePath.ts`.
- `src/lib/canvas/` — graph document semantics: Excalidraw import/serialize (`excalidraw.ts`), layout, wiring validation, edge style/path, history, overlays, comments, diagnostics, literals, navigation, order. The canvas operates on `CanvasGraph` types and persists standard Excalidraw elements.
- `src/lib/catalog.ts`, `languages.ts`, `canonical.ts`, `variableTypes.ts`, `graphVars.ts`, `graphSignals.ts`, `variableInput.ts`, `variablePalette.ts` — IDE-side mirrors of compiler schema/type/validation behavior for interactive editing.
- `src/lib/scaffold.ts`, `editNode.ts`, `agentNode.ts`, `graphFile.ts`, `graphNode.ts`, `testsFile.ts` — node/graph creation, contract editing, tests, and OpenCode prompt/path construction.
- `src/lib/tauri.ts`, `src/lib/types.ts` — all Tauri command/event wrappers and payload types shared with Rust.
- `src-tauri/src/lib.rs` — Tauri command registration and event emission.
- `src-tauri/src/workspace.rs` — workspace file operations, compiler backend discovery/process spawning, run/check/test/preflight parsing, docstring extraction.
- `src-tauri/src/terminal.rs` — PTY terminal manager (`portable-pty`), shell shim/PATH, output/exit events.
- `src-tauri/src/opencode.rs` — OpenCode API/session/permission handling.
- `src/components/TerminalPanel.svelte` — global xterm.js terminal dock, tabs, fit/resize, Run command injection.

## Core invariants and gotchas

- **Shared schema is consumed, not duplicated.** `schema/type-system.json` drives `languages.ts` and `variableTypes.ts` for canonical types, resources, containers, Rust mappings, defaults, and picker options. Do not edit submodule contents from this repo; update `../saber-schema`, push, then bump this repo's `schema` pointer and the compiler's pointer to the same commit.
- **IDE test fixtures are repo-local** under `tests/fixtures/`. Frontend and Rust tests must not reach into `../saber-foundry`.
- **Svelte Flow edge connections:** `Handle` auto-adds the edge returned by `onbeforeconnect` to the bound edge list. `CanvasInner` builds/validates the custom `saber` edge in `handleBeforeConnect` and only commits in `handleConnect`; do not also append a second edge in `handleConnect`. Connection preview line type follows the configured `edgeStyle` (`SmoothStep` for orthogonal, `Bezier` for curved).
- **Run behavior:** Run runs in the terminal panel as a fresh `Run <graph>` terminal visibly executing `saber run <relative graph>`. Canvas Run popup/live trace listeners were removed from that path; structured run records/trace remain available in CLI/Tauri backend but terminal output is plain until a side-channel is added.
- **Svelte 5 + strict TypeScript:** use runes (`$state`, `$derived`, `$props`, `$bindable`, `$effect`) and Svelte 5 attachments (`{@attach ...}`) rather than legacy stores/actions where the codebase does. `npm run check` must stay clean.
- **Tauri payload naming:** Rust serde structs use `#[serde(rename_all = "camelCase")]`; keep `src/lib/types.ts` and `src/lib/tauri.ts` in sync with Rust command/event payloads. Events currently include `saber-graph-trace`, `terminal-output`, and `terminal-exit`.
- **Graph persistence:** graphs are standard `.excalidraw` documents; Saber metadata is carried in Excalidraw element/config conventions plus sidecars (`.saber`, `.tests`, `.vars`, `.signals`). Preserve legacy import normalization (variable pin labels, `var_set` output pin synthesis, etc.).
- **Variables:** `var`/`var_set` nodes are persisted; Python variable initial values use Python literals, Rust/agnostic use JSON/canonical; queues use getter entries only. Node pin types use the canonical `VariableTypePicker` with resources (`queue`) hidden.
- **Styling:** prefer theme CSS variables (`src/themes.css`, `src/app.css`). Terminal uses a dedicated dark xterm palette.
- Do not commit `node_modules`, `dist`, `src-tauri/target`, `src-tauri/gen`, or caches.

## GPUI port (branch `gpui-port`)

The desktop UI is being ported from Svelte/Tauri to GPUI on the `gpui-port` branch. The Tauri app stays alive on `main`; do not delete or rewrite the Svelte/Tauri sources while the port is in progress.

Port scope and decisions:

- Reasonably reproduce core IDE features; this is not a pixel-parity rewrite.
- Work lives in a separate Cargo workspace under `gpui/` with three crates: `saber-core` (pure graph/catalog/type logic), `saber-host` (workspace/compiler/OpenCode process integration extracted from `src-tauri/src`, without Tauri types), and `saber-app` (GPUI views and binary).
- **Minimal dependencies.** Prefer GPUI (`gpui` + `gpui_platform`) and small purpose-built widgets over large component toolkits. Add dependencies deliberately and document non-obvious ones here.
- **Linux first.** Target Wayland and X11 (`gpui_platform` features `wayland`, `x11`), using the existing XWayland/Xvfb setup for automated visual checks.
- **Canvas and node management first.** Nested overlays, variables/signals, validation, persistence, compile/check feedback, canvas authoring, and Settings are implemented.
- **Terminal dock is implemented** with real PTYs, tabs, ANSI scrollback, and one-shot Run sessions; keep it dark and isolated from theme remapping.
- **OpenCode agent authoring is implemented** through the CLI/web-UI flow; an embedded ACP transcript remains an optional follow-up.
- The compiler boundary is unchanged: invoke the compiler/CLI out of process and consume CLI JSON/JSONL; never import compiler code in-process.
- **Keep `saber-app` split by concern.** `src/lib.rs` owns app state, project loading/diagnostics, and the `Render` root; `graph_actions.rs` holds graph/tab/file/check/run commands; `commands.rs` holds Settings/OpenCode/node-test/file/modal workflows; `modal_actions.rs` handles dialog submit/confirm/sidecars; `edit_actions.rs` edits comments/properties/pins; `input.rs` and `canvas_input.rs` route keyboard and pointer input; `canvas_ui.rs` (canvas/nodes/text/welcome), `shell_ui.rs` (top bar/menus/sidebar/tabs), `inspector_ui.rs`, `settings_ui.rs`, and `modal_ui.rs` contain inherent `impl SaberApp` view methods; `widgets.rs` holds shared rendering/chamfer/input helpers; `terminal.rs`, `theme.rs`, `text_buffer.rs` are focused subsystems; unit tests live in `src/tests.rs`. Add new behavior/view code to the matching module instead of growing `lib.rs`.
- Graph persistence must stay compatible with the Tauri app: `.excalidraw` plus `.saber`, `.tests`, `.vars`, `.signals` sidecars.
- Settings currently stored in browser `localStorage` move to a JSON config file in the platform config directory (not required to share storage with Tauri).

### Visual driving and testing

There is no DOM or browser DevTools in GPUI. Use these layers:

1. **In-process headless screenshots and interaction tests (primary).** `gpui/crates/saber-app/tests/visual.rs` opens the real app view in GPUI's `HeadlessAppContext` with the wgpu headless renderer and captures a PNG without a desktop session or compositor. Run:
   ```bash
   cd gpui
   cargo test -p saber-app --test visual -- --nocapture
   ```
   The image is written to `gpui/target/tmp/visual/reference_graph.png` (GPUI's test platform renders at 2x scale, so 1180x680 logical is 2360x1360 pixels). Enable GPUI's `test-support` feature in dev-dependencies when extending this harness. Keep pure canvas transform, hit-testing, routing, and interaction state machines in `saber-core` so most behavior is testable without rendering; `saber-app` unit tests use `#[gpui::test]` with `VisualTestContext` to drive keyboard/mouse interactions (palette insertion, wiring, comments, property editing, sidecars, marquee/clipboard/context menu, waypoint/style editing, nested overlays, terminal key/state helpers, OpenCode settings/agent modal, check diagnostics/docstrings/tests UI, file operations) via `cargo test -p saber-app --lib`. Pure core tests run without GPUI rendering: `cd gpui && cargo test -p saber-core`.
2. **Live app on the development desktop (Wayland).** GPUI opens natively on the COSMIC Wayland session. Run either the launcher at the repo root (`./gpui/run.sh [project-path]`, which runs an incremental `cargo build` before launch and auto-detects the sibling Rust `saber` CLI) or Cargo directly:
   ```bash
   cd gpui
   cargo run -p saber-app --bin saber-ide-gpui -- [project-path]
   ```
   Snapshot the desktop with `cosmic-screenshot --interactive=false --modal=false --notify=false --save-dir /tmp/opencode`; it prints the saved `Screenshot_*.png` path. Crop/resize with Python PIL or ffmpeg before inspecting. `xdotool` cannot drive native Wayland windows, and `ffmpeg -f x11grab` on `:1` does not capture the Wayland window (XWayland root is black), so do not use those for live snapshots. For agent-driven live interaction use the virtual-input daemon below.
3. **Headless Linux / interactive automation.** For CI or isolated runs use `xvfb-run -a` with Mesa lavapipe for software Vulkan. Verify X11-under-Xvfb input automation when it is first needed; prefer the in-process GPUI test context for deterministic interaction tests rather than OS-level coordinate clicking.
4. **`gpui-agent` MCP is optional, not the default.** It provides element snapshots with refs, clicks, typing, drags, screenshots, and probes, but requires a patched GPUI checkout and a dev-only in-app crate. Do not introduce it unless coordinate-based driving and headless tests prove insufficient; if adopted, keep it behind a non-default feature and document the branch/version patch here.

#### Driving the live Wayland app with the virtual-input daemon

`gpui/scripts/waydrv.py` (daemon) and `gpui/scripts/drive.py` (CLI client) let an agent drive the live GPUI window with real pointer and keyboard input on the COSMIC Wayland desktop. Neither tool is part of a release build; they live outside the Cargo crates and use only the Python standard library. They require write access to `/dev/uinput` (udev ACL or the `input`/`uinput` group) and do not depend on `wtype`, `ydotool`, or `xdotool` (none of which can inject input into native Wayland surfaces reliably here).

Start a session against a scratch copy of the fixture project so ad hoc edits do not dirty `tests/fixtures/`:

```bash
rm -rf /tmp/opencode/saber-demo && cp -r tests/fixtures/project /tmp/opencode/saber-demo
mkdir -p /tmp/opencode/shots
python3 gpui/scripts/waydrv.py &          # prints "ready"; socket: /tmp/opencode/waydrv.sock
SABER_CLI=../saber-foundry/target/debug/saber \
  ./gpui/run.sh /tmp/opencode/saber-demo &  # or run the built binary directly
```

Take screenshots and send input:

```bash
cosmic-screenshot --interactive=false --modal=false --notify=false --save-dir /tmp/opencode/shots
python3 gpui/scripts/drive.py "combo ALT+TAB" "sleep 0.5"
python3 gpui/scripts/drive.py "click 960 590" "sleep 0.8"
python3 gpui/scripts/drive.py "type my_double" "key ESC"
```

Inspect the printed `Screenshot_*.png` with the image viewer/read tool. For coordinate targeting, annotate crops with a PIL grid (e.g. say `1920x1080` screenshot pixels map 1:1 to pointer coordinates; crop the window region and draw 100px grid lines). Screenshots do **not** include the cursor, so target widgets from the rendered image and confirm actions by the resulting UI/status change. Tools live in `gpui/scripts/`; both default to `/tmp/opencode/waydrv.sock` (`$WAYDRV_SOCK` overrides it). The daemon assumes a 1920x1080 logical screen by default (`$WAYDRV_SCREEN=WIDTHxHEIGHT` overrides it).

`drive.py` forwards each argument as one newline-delimited command to `waydrv.py` (see the `waydrv.py` docstring for the full list): `move X Y`, `click X Y [left|right|middle]`, `down`/`up [btn]`, `scroll N`, `key NAME` (Linux key name from the script's `KEYMAP`), `combo MOD+KEY` (aliases `ALT`, `CTRL`, `SHIFT`, `SUPER`/`META`), `type TEXT` (ASCII only), and `sleep SECONDS`. For drags, issue `move` then `down`, intermediate `move` steps, and `up`; for text entry, click the field first and `sleep` briefly before typing. `Alt+Tab` switches/raises windows when the GPUI window is behind another window. Stop both processes when finished (the daemon destroys the virtual input device and removes the socket on exit) and keep automated scenarios reproducible with headless `#[gpui::test]`/visual tests where possible; live driving is for exploratory UI checks and debugging.

Run formatting and linting before committing GPUI changes:
```bash
cd gpui
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
```

`saber-core` holds the pure Phase 1 model: Excalidraw import/serialization, graph validation, compiler check diagnostic parsing (`diagnostics`), `.vars`/`.signals`/`.tests` sidecars, snapshot history, routing/wiring/order/navigation, node creation from catalog/builtin definitions (`canvas::create_node_at`), node configuration/pin edit helpers (`node_edit`), comment color helpers, graph/text file helpers (`graph_file`), Python/Rust simple script-node scaffolding (`scaffold`), clipboard copy/paste (`clipboard`), and the keybinding model, with fixture and unit tests. `saber-host` holds extracted host services: workspace scan/read/write/create/delete/rename, project directory creation, compiler check/run/trace/test/status, docstrings, PTY terminal management (`terminal` using `portable-pty`, with `vt100` screen parsing in `saber-app`), OpenCode CLI wrapper (`opencode`: connection test, permission rules, session create/wait), external URL opening, and JSON config persistence (including OpenCode connection settings). `saber-app` is the app shell plus canvas authoring: directory tree and graph/text tabs with dirty confirmations, save/undo/redo, validation and compiler-check diagnostics in inspector/bottom panel, async Check popup and terminal Run, cached docstrings, node tests inspector/run/add/delete, new graph/text/script-node modals, and rename/delete sidebar actions. Canvas authoring supports palette insert/search, pin-drag and best-effort wiring, multi-select, marquee selection (Alt/middle-drag pans), node drag/move/navigation, Delete/Backspace, node/wire/comment context actions, clipboard copy/cut/paste/duplicate, wire waypoint drag add/remove, straight/curved/orthogonal wire styles with rounded elbows, and node grid snapping, nested graph overlays with breadcrumb/back/close, comments (`C` free note, `Shift+C` area, inline edit, drag/resize, sticky nodes, color/background styling), property editing (literal values, event names/signals/mode, `.vars` variable bindings, start/return/break_tuple pins, dynamic exec pins, callable reference/frozen), and raw `.vars`/`.signals` sidecar editing with save/reload diagnostics. A resizable bottom PTY terminal dock provides tabs, ANSI cell rendering with scrollback, key encoding, bracketed paste/copy, new shells, and Run opening a terminal tab executing `saber run <graph>`. OpenCode parity provides Settings connection test/save/clear, selected-node/graph agent session modal with editable/protected paths and permission rules, background session launch/wait/status, and external web UI opening. Settings also provides live appearance switching (10 themes from `src/themes.css`, each dark/light) and keyboard-shortcut recording/reset that drives the canvas and global shortcuts. The fixture project is still used by `SaberApp::new` for the deterministic visual test; the production binary uses a CLI path argument, `SABER_PROJECT`, or the `lastProject` from config and shows a welcome/recent-projects view otherwise.

App config lives at `$SABER_IDE_CONFIG_DIR/config.json` if set, else `$XDG_CONFIG_HOME/saber-ide/config.json`, else `$HOME/.config/saber-ide/config.json`. It currently persists recent projects, last project, edge style, grid snap, theme id + theme mode, and normalized keybindings as camelCase JSON. Host tests:
```bash
cd gpui
SABER_FOUNDRY_PYTHONPATH=../saber-foundry/src cargo test -p saber-host
```
Compiler-dependent host tests skip only when the backend is unavailable; set `SABER_FOUNDRY_PYTHONPATH` to exercise check/run/tests/docstring paths. Headless visual tests do not set this variable unless explicitly requested, so the live screenshot may show `backend unavailable`.

GPUI toolchain note: `gpui = 0.3.0` requires Rust **1.101+** (`gpui-macros 0.3.0` uses `str::trim_prefix`). The system Arch `rust` package is now 1.101.0; use the system `cargo`/`rustc` directly (no standalone toolchain override is needed).

When adding scripts, test harnesses, fixture generators, debug overlays, or feature-gated instrumentation for the GPUI port, document the command, environment requirements, and any release-build exclusions in this section. Do not leave test/automation hooks enabled in release builds.

## Tests and verification

Run from repository root:

```bash
npm test          # Vitest (node env by default; jsdom via per-file directive)
npm run check     # svelte-check / TypeScript
npm run build     # Vite production build
```

Rust/Tauri host tests (from `src-tauri/`):

```bash
SABER_FOUNDRY_PYTHONPATH=../saber-foundry/src cargo test
```

Rust tests skip compiler-dependent cases only when the compiler/backend is unavailable; set `SABER_FOUNDRY_PYTHONPATH` or install the compiler to exercise them fully. When changing compiler semantics that the IDE mirrors, run the compiler suite too:

```bash
cd ../saber-foundry && PYTHONPATH=src python3 -m unittest discover -s tests -q
```

No Playwright suite is checked in. For visual canvas bugs, you can run the Vite app in a browser with mocked Tauri IPC, but keep any test harness out of committed production code unless the task asks for it.

## Shared schema / contract drift

Currently the shared schema covers the type system. CLI report payloads (`RunGraphResult`, `CheckGraphResult`, `TestRunResult`, traces) are still mirrored manually between Rust/TypeScript and compiler Python. If you touch those shapes, update both repositories and tests; expanding the shared schema to cover them is planned.
