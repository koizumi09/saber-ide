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
