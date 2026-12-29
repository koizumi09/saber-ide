# AGENTS.md — Saber IDE

## Scope and repository layout

This repository is the **GPUI desktop IDE** for Saber Foundry, written in Rust. The compiler, CLI, runtime, and compiler tests live in the separate `../saber-foundry` repository.

The retired Svelte 5 + Tauri 2 UI is preserved on the `legacy-tauri` branch. Main is GPUI-only; do not reintroduce Node/Tauri/Svelte sources here.

Local workspace layout (typical sibling checkout):

- `../saber-ide` — this repository
- `../saber-foundry` — compiler/CLI/runtime repository (Rust `saber` CLI)
- `../saber-schema` — shared language-neutral schema repository
- `schema/` — git submodule pointing at `../saber-schema`
- `gpui/` — Cargo workspace for the desktop app
- `tests/fixtures/` — IDE-owned fixture projects (no longer read from the compiler repo)

Top-level paths:

- `gpui/crates/saber-core` — pure graph/catalog/type logic (no UI or IO)
- `gpui/crates/saber-host` — host services: workspace files, compiler/CLI process integration, terminal PTY, OpenCode, JSON config
- `gpui/crates/saber-app` — GPUI views, input handling, and the `saber-ide-gpui` binary
- `gpui/run.sh` — launcher (incremental build, auto-detects sibling `saber` CLI)
- `gpui/scripts/` — Wayland virtual-input daemon/client for live UI driving (dev only, not part of release builds)
- `tests/fixtures/` — deterministic app/core/host test fixtures
- `.github/workflows/ci.yml` — GPUI Rust CI job

## Compiler boundary and setup

The IDE must not assume a repository-relative compiler checkout. `gpui/crates/saber-host/src/workspace.rs` resolves the backend out of process:

1. `SABER_CLI` — explicit path to the Rust `saber` CLI binary.
2. Otherwise, with `SABER_BACKEND` unset/empty and `SABER_FOUNDRY_PYTHONPATH` unset, it discovers a Rust `saber` CLI from `PATH` or sibling `../saber-foundry/target/{debug,release}/saber`.
3. Legacy fallback: `SABER_BACKEND=python` (or `legacy-python`), or an explicit `SABER_FOUNDRY_PYTHONPATH`, selects the retired Python package via Python (`python -m saber_foundry ...`). `SABER_BACKEND=rust` / `rust-cli` forces the Rust CLI.

It invokes the compiler out of process and consumes CLI JSON / JSONL trace output. Never import or execute compiler code in-process.

For local development:

```bash
# In ../saber-foundry
cargo build
# Then launch the GPUI IDE (run.sh prefers ../saber-foundry/target/release/saber, then target/debug/saber)
./gpui/run.sh [project-path]
# Or point it explicitly:
SABER_CLI=/path/to/saber ./gpui/run.sh [project-path]
```

Relevant environment overrides: `SABER_CLI`, `SABER_BACKEND`, `SABER_PYTHON`, `SABER_FOUNDRY_PYTHONPATH`, `SABER_RUN_TIMEOUT_SECS`, `SABER_OPENCODE_WAIT_TIMEOUT_SECS`.

## Architecture map

### `saber-core` (pure domain model)

- `schema.rs`, `intrinsics.rs`, `report.rs`, `node_authoring.rs`, `format.rs`, `json.rs` — embedded `schema/type-system.json` + `intrinsics.json` lookups, `saber builtins --json` parser/model + project primitive entry builder, structured run/test report parsers, shared authoring validation helpers (error pin normalization, execIn/execOut naming, emitsOn ownership, effects, valueClass, contextual pin types), pure contract/pin/intrinsic display formatters, and shared duplicate-key-checked JSON parsing.
- `excalidraw.rs` — Excalidraw import/serialization; `.excalidraw` remains a standard Excalidraw document with Saber metadata carried by element/config conventions plus sidecars (`.saber`, `.tests`, `.vars`, `.signals`).
- `model.rs`, `catalog/` (`mod`, `nominal`, `node`, `pins`, `metadata`, `primitive`) — project/catalog types and `.saber` parsing/validation, including pending single-node fragments, abstract-node `mock` pins, nominal `types`, node metadata, and embedded-intrinsic primitive contract checks.
- `canvas.rs`, `edge_path.rs`, `wiring.rs`, `order.rs`, `navigation.rs`, `comments.rs` — canvas geometry, pin layout, edge routing (straight/curved/orthogonal with rounded elbows and waypoints), connection validation, node ordering, directional navigation, comment/sticky styling.
- `validation.rs`, `diagnostics.rs` — interactive graph validation and compiler check diagnostic parsing.
- `graph_vars.rs`, `graph_signals.rs`, `tests_file.rs` — `.vars`, `.signals`, and `.tests` sidecar parsing/updating.
- `node_edit.rs`, `node_contract.rs`, `script_contract.rs`, `contract_sync.rs`, `abstract_node.rs`, `graph_node.rs`, `scaffold.rs`, `agent_node.rs` — node/graph contract editing, Python/Rust top-level function signature parsing/rewriting (preserving bodies and shared script files), bidirectional catalog↔script contract synchronization, abstract-node contracts/mocks/stubs, graph-node conversion, Python/Rust/abstract script scaffolding, OpenCode prompt/path preparation.
- `excalidraw.rs`, `graph_file.rs`, `history.rs`, `clipboard.rs`, `literals.rs`, `keybindings.rs` — file helpers, snapshot undo/redo history, copy/paste, literal handling, keybinding model.
- Shared schema is consumed from `schema/type-system.json` and `schema/intrinsics.json`; do not duplicate canonical types/Rust mappings or intrinsic contracts. Do not edit submodule contents from this repo — update `../saber-schema`, push, and bump this repo's and the compiler's `schema` pointers to the same commit.

### `saber-host` (headless services)

- `workspace.rs` — workspace scan/read/write/create/delete/rename, project directory creation, compiler backend discovery/spawning, check/run/trace/test parsing, `builtins_catalog()` (`saber builtins --json` for the intrinsic picker with graceful older-backend errors), docstrings, backend status.
- `terminal.rs` — PTY terminal management (`portable-pty`) with shell/PATH helpers and output/exit streams.
- `opencode.rs` — OpenCode CLI wrapper (connection test, permission rules, session create/wait).
- `config.rs` — JSON config persistence (recent projects, last project, edge style, grid snap, theme id/mode, fonts, app-wide `fontScale` text-size multiplier, keybindings, OpenCode connection settings). Config lives at `$SABER_IDE_CONFIG_DIR/config.json` if set, else `$XDG_CONFIG_HOME/saber-ide/config.json`, else `$HOME/.config/saber-ide/config.json`.

### `saber-app` (GPUI shell and views)

Keep code split by concern; add new behavior to the matching module instead of growing `lib.rs`:

- `lib.rs` — app state, project loading/diagnostics, `SaberApp`, `Render` root.
- `contract_actions.rs` — app-side contract sync helpers (apply contract edits to script+catalog with rename/reference updates and rollback, refresh open canvas instances, re-derive catalog contracts after script saves and agent sessions, annotation migration, selected-node regeneration).
- `graph_actions.rs` — graph/tab/file/check/run commands.
- `commands.rs` — Settings/OpenCode/node-test/file/modal workflows.
- `modal_actions.rs` — dialog submit/confirm/sidecar actions.
- `edit_actions.rs` — comment/property/pin edits.
- `input.rs`, `canvas_input.rs` — keyboard and pointer routing.
- `canvas_ui.rs` — canvas/nodes/text/welcome; `shell_ui.rs` — top bar/menus/sidebar/tabs; `inspector_ui.rs` — inspector; `settings_ui.rs` — settings; `modal_ui.rs` — modal rendering.
- Dedicated modals: `abstract_modal.rs`, `signal_modal.rs`, `variable_modal.rs`, `node_contract_modal.rs`, `graph_node_modal.rs`, `new_node.rs`.
- `terminal.rs` — terminal dock (real PTYs, tabs, ANSI scrollback via `vt100`, one-shot Run sessions); keep it dark and isolated from theme remapping.
- `hint_mode.rs`, `hint_modal.rs`, `hint_ui.rs` — keyboard hint layer: persistent centered top-bar section finder (`Alt+S` opens its dropdown palette in place, typing filters sections), per-section/per-modal filter opened with `s` (Explorer, Nodes, Variables & Signals, and Inspector use built-in in-section filters with arrow-key result navigation; dialogs render the filter row right after the title and replace dialog contents with filtered results while filtering) and sticky numbered actions/groups (`1–9`, `Tab` cycles modal groups), auto-armed modals and mouse-focused sections; named-section filters reset when the section loses focus. Sidebar Explorer/Nodes/Variables sections hint only section actions (reserved native icon/text/badge slots) and give filtered rows a native trailing badge gutter only while a filter is active; larger/filled buttons keep corner overlay badges that poke outside the top-right edge, with a contrasting style on filled buttons. Keep hint surfaces to ≤9 numbered slots by grouping or filtering instead of creating monolithic modals; modals default to armed hints and `Esc` steps back to armed hints before closing.
- `theme.rs`, `fonts.rs`, `widgets.rs`, `icons.rs` — shared rendering/theming/icons/font helpers; `fonts.rs` holds active UI/code font families and the app-wide accessibility font scale (`font_px`/`font_metric`).
- `text_buffer.rs`, `text_editor.rs` — editor buffers, syntax highlighting, selection, find/replace.
- `catalog_editor.rs`, `catalog_ui.rs`, `catalog_types.rs`, `catalog_rename.rs` — visual `.saber` catalog editor (canvas-style node cards, drag reorder, Visual/JSON toggle, validation), inline node/pin metadata editing (execIn/execOut arrays, output emitsOn ownership, effects, typeParams, valueClass, read-only `Error` pins, fixed-contract primitive cards), structured top-level `types` editor (record/enum/alias over the JSON model), and node rename with reference preview/update across `.tests`, graphs, script functions and fragment/script files.
- `intrinsic_picker.rs` — `+ Add primitive` picker backed by `saber_host::workspace::builtins_catalog()` (`saber builtins --json`), inserting compiler-valid project primitive entries under unique local keys.
- `sidecar.rs`, `signals_editor.rs`, `tests_editor.rs` — shared visual/raw JSON sidecar state plus visual editors for `.signals` and `.tests` with validation, add/remove/edit flows, and Visual/JSON toggles.
- Unit tests live in `src/tests.rs`.

Core invariants and gotchas:

- **Shared schema is consumed, not duplicated** (see above).
- **Python dynamic pins:** `dynamicPinType` in the shared schema (`dynamic`, distinct from canonical `Value`) is a top-level pin type allowed only on non-abstract Python script nodes. Unannotated/ambiguous Python params/returns map to `dynamic`; explicit scalar/`list[T]`/`dict[str, T]` annotations are optional runtime assertions. `dynamic` never binds type params or nests in containers. Static wires allow concrete→dynamic and dynamic→dynamic; dynamic→concrete is permitted only Python-script→Python-script with runtime coercion/validation at the target boundary; dynamic→non-Python/resources/errors is rejected. IDE catalog validation, canvas wiring, compiler binding, wire codec, and runtime mirror this policy.
- **Node identity (`name` / `displayName` / `function`):** the catalog key is the canonical node name (graph/tests/trace identity); optional `displayName` is a presentational label; optional `function` names the script entry point and defaults to the node name. Contract edits from the Edit node details modal support renaming the node: the catalog key, fragment filename, `.tests` key, and graph instance titles are updated transactionally while the script function is preserved through `function` unless the function field itself is changed (which renames the declaration). UI surfaces show `displayName` when present and keep canonical names for graph references and diagnostics.
- **Node contract editing:** manual edits from the Edit node details modal, right-click canvas/Nodes-panel entry, or folded Inspector Contract field rewrite the script signature together with the catalog; saving a script re-derives the catalog contract automatically. Python annotations are authoritative on sync (absence/unrecognized → `dynamic`); the modal exposes an annotation-migration action for legacy concrete pins. Agentic edits let OpenCode edit script + tests with the catalog protected, then sync from the rewritten script after the session. Contract/script syncs refresh matching canvas node instances in open graphs (best-effort pin/wire reconciliation); the selected-node inspector also exposes a manual Regenerate Node action.
- **Graph persistence** stays compatible with legacy files: `.excalidraw` + `.saber`/`.tests`/`.vars`/`.signals` sidecars; preserve legacy import normalization (variable pin labels, `var_set` output pin synthesis, etc.).
- **Variables:** `var`/`var_set` nodes are persisted; Python variable initial values use Python literals, Rust/agnostic use JSON/canonical. Queue variables are declared as explicit `queue<T>` with optional `language` (`python` requires `queue<Value>`, `rust` stores the Rust element type and canonical mapping, neutral uses canonical/nominal types), `onFull: "error"` is error-only in v1, and the `.vars` editor/modal round-trips type/language/element type/capacity. `var` yields the live queue handle; `var_set` cannot target queue variables (use `add_to_queue`/`close_queue`). Node pin types use the canonical type picker; `queue<T>` capability pins are allowed on script inputs only, and the removed `callable`/`job` resources are no longer accepted.
- **Node lifetime and event components:** there is no persistent/stateless invocation toggle or `"invocation"` metadata; the drawn node instance is the activation-local component. Script contracts support multi exec pins plus optional `execIn`/`execOut` name arrays and output `emitsOn` ownership (execOut name or zero-based index) for event components; scaffolds generate the single-`ctx` event-component ABI (`ctx.recv`/`try_recv`/`set_wakeup`/`emit`/`emit_at`; `cmd.queue`/`typed_queue`) when queues, multi exec pins, or `emitsOn` are present, otherwise the plain one-shot call shape. Graph nodes keep pure 0/0 or control 1/1 contracts.
- **Abstract nodes** are marked `"abstract": true` in `.saber`; output pins carry `mock` values; runtime/failures and contract validation must stay in sync with the compiler repo.
- **Sidecar editors:** `.saber`, `.tests`, and `.signals` open in visual editors by default with a per-tab Visual/JSON toggle; invalid JSON or malformed top-level shape opens in raw JSON mode. Saves preserve node order where applicable (node catalogs require `serde_json` `preserve_order`) and refresh the project model/open graph definitions/diagnostics. Renaming a catalog node previews and optionally updates `.tests` keys, graph node titles, script function declarations, script/fragment filenames.
- **Run behavior:** Run opens a fresh PTY terminal tab visibly executing `saber run <relative graph>`. Structured run/test/check reports are parsed in `saber-core` (`report.rs`, `diagnostics.rs`) and surfaced through diagnostics and Node Tests; a dedicated run report viewer is deferred, so terminal output stays plain.
- **Minimal dependencies.** Prefer GPUI (`gpui` + `gpui_platform`) and small purpose-built widgets over large component toolkits. Add dependencies deliberately and document non-obvious ones here.
- **Linux first.** Target Wayland and X11 (`gpui_platform` features `wayland`, `x11`); use the existing XWayland/Xvfb setup for automated visual checks.
- **GPUI toolchain note:** `gpui = 0.3.0` requires Rust **1.101+** (`gpui-macros 0.3.0` uses `str::trim_prefix`). Use the system `cargo`/`rustc` directly (no standalone toolchain override needed).
- Do not commit `target/`, local caches, or generated build outputs.

## Visual driving and testing

There is no DOM or browser DevTools in GPUI. Use these layers:

1. **In-process headless screenshots and interaction tests (primary).** `gpui/crates/saber-app/tests/visual.rs` opens the real app view in GPUI's `HeadlessAppContext` with the wgpu headless renderer and captures a PNG without a desktop session or compositor. Run:
   ```bash
   cd gpui
   cargo test -p saber-app --test visual -- --nocapture
   ```
   The image is written to `gpui/target/tmp/visual/reference_graph.png` (GPUI's test platform renders at 2x scale, so 1180x680 logical is 2360x1360 pixels). Enable GPUI's `test-support` feature in dev-dependencies when extending this harness. Keep pure canvas transform, hit-testing, routing, and interaction state machines in `saber-core` so most behavior is testable without rendering; `saber-app` unit tests use `#[gpui::test]` with `VisualTestContext` to drive keyboard/mouse interactions via `cargo test -p saber-app --lib`. Pure core tests run without GPUI rendering: `cd gpui && cargo test -p saber-core`.
2. **Live app on the development desktop (Wayland).** GPUI opens natively on the COSMIC Wayland session. Run either the launcher at the repo root (`./gpui/run.sh [project-path]`, which runs an incremental `cargo build` before launch and auto-detects the sibling Rust `saber` CLI) or Cargo directly:
   ```bash
   cd gpui
   cargo run -p saber-app --bin saber-ide-gpui -- [project-path]
   ```
   Snapshot the desktop with `cosmic-screenshot --interactive=false --modal=false --notify=false --save-dir /tmp/opencode`; it prints the saved `Screenshot_*.png` path. Crop/resize with Python PIL or ffmpeg before inspecting. `xdotool` cannot drive native Wayland windows, and `ffmpeg -f x11grab` on `:1` does not capture the Wayland window (XWayland root is black), so do not use those for live snapshots. For agent-driven live interaction use the virtual-input daemon below.
3. **Headless Linux / interactive automation.** For CI or isolated runs use `xvfb-run -a` with Mesa lavapipe for software Vulkan. Verify X11-under-Xvfb input automation when it is first needed; prefer the in-process GPUI test context for deterministic interaction tests rather than OS-level coordinate clicking.
4. **`gpui-agent` MCP is optional, not the default.** It provides element snapshots with refs, clicks, typing, drags, screenshots, and probes, but requires a patched GPUI checkout and a dev-only in-app crate. Do not introduce it unless coordinate-based driving and headless tests prove insufficient; if adopted, keep it behind a non-default feature and document the branch/version patch here.

### Driving the live Wayland app with the virtual-input daemon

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

When adding scripts, test harnesses, fixture generators, debug overlays, or feature-gated instrumentation for the GPUI app, document the command, environment requirements, and any release-build exclusions in this section. Do not leave test/automation hooks enabled in release builds.

## Tests and verification

Run from `gpui/`:

```bash
cargo test -p saber-core
cargo test -p saber-host          # compiler-dependent tests skip when backend unavailable
cargo test -p saber-app --lib
cargo test -p saber-app --test visual -- --nocapture
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
```

To exercise host compiler-dependent tests fully, build the sibling compiler CLI and pass it explicitly:

```bash
cd gpui
SABER_CLI=../../saber-foundry/target/debug/saber cargo test -p saber-host
```

When changing compiler semantics mirrored by the IDE, run the compiler suite too:

```bash
cd ../saber-foundry && cargo test --workspace
```

## Shared schema / contract drift

The shared schema covers the type system (`type-system.json`). CLI report payloads (`RunGraphResult`, `CheckGraphResult`, `TestRunResult`, traces) are still mirrored manually between the IDE and compiler Rust types. If you touch those shapes, update both repositories and tests; expanding the shared schema to cover them is planned.
