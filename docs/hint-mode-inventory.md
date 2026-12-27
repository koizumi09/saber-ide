# Keyboard Hint System — Architecture & Future Cleanup Inventory

Reference for the keyboard hint layer introduced on the experimental branch and merged into `main` after `5de25d4`.

This document has two purposes:

1. Record how the system is currently structured and which conventions should be preserved.
2. Track implementation shortcuts that work today but should be replaced if the system grows or needs broader reuse.

## Module map

| File | Responsibility |
|---|---|
| `gpui/crates/saber-app/src/hint_mode.rs` | Domain model (`HintSurface`, `HintMode`, `HintSession`, `SectionFilter`, `HintEntry`, `HintAction`), entry builders per surface, named filter state/reset, key routing, action dispatch |
| `gpui/crates/saber-app/src/hint_modal.rs` | Per-modal entry definitions, modal-specific action dispatch, modal field focus tokens |
| `gpui/crates/saber-app/src/hint_ui.rs` | Badge rendering helpers, inline section/modal filter rows, HUD hint panel, section palette dropdown, modal field hints |
| `gpui/crates/saber-app/src/shell_ui.rs` | Sidebar section action buttons/filter rows/gutters, top-bar persistent section finder |
| `gpui/crates/saber-app/src/inspector_ui.rs` | Inspector action button badges, inspector filter row/results/gutter |
| `gpui/crates/saber-app/src/modal_ui.rs` | Modal rendering, inline modal filter placement, modal shell |
| `gpui/crates/saber-app/src/input.rs` | Key routing priority: hints → active named section filter → modal/global shortcuts |
| `gpui/crates/saber-app/src/lib.rs` | App state fields, keybinding default merge, mouse-focus hookups, top-level render integration |
| `gpui/crates/saber-core/src/keybindings.rs` | `hintSections` default binding (`Alt+s`) |
| `gpui/crates/saber-app/src/tests.rs` | Interaction/regression tests for hints, filters, modal hints, persistent finder |

## Current behavior and conventions

### Surfaces and slots

- Hintable surfaces: Top Bar, Explorer, Nodes, Variables & Signals, Tabs, Inspector, Terminal, Diagnostics, Status Bar, and Modal.
- The canvas is intentionally not a hint target.
- Numeric slots are `1–9` for actions/results only.
- Filters are opened with `s` while a searchable section/modal is active. The filter row shows an `s` slot badge.
- Modals and mouse-focused sections are armed automatically. Hint state is sticky until another surface is armed or hints are exited.
- `Esc` unwinds one layer at a time: open group → modal/session/palette → filter editing to armed hints.
- Named-section filters reset completely when the section loses focus (switching sections, exiting hints, opening a modal, clicking canvas/terminal, switching filter focus).

### Entry model

- `HintEntry` is either an action or a group of `HintSubEntry` items.
- Entries use stable string keys; numeric display slots are derived from current ordering/visibility.
- Display slots are capped at 9. Groups/filters are preferred over monolithic action lists.
- Named sections expose only section-level actions normally (e.g. `+ Graph`, `+ Node`, `+ New Signal`, `+ New Variable`). Rows only receive numbers while that section's filter query is active.
- Modal filtering flattens matching group items into filter results and replaces the normal dialog body while the query is non-empty.

### Rendering conventions

- **Native section actions** (`render_section_action_button`): fixed three-slot layout (icon left, text centered, badge right) with the badge slot always reserved so hint visibility does not change dimensions.
- **Native badge positioning**: inline actions, HUD badges, and filtered-result gutters use ordinary layout children.
- **Filtered-row gutter**: Explorer/Nodes/Variables/Inspector filtered rows reserve a trailing badge gutter only while actively filtering.
- **Corner overlays**: larger/non-row targets use absolute corner badges:
  - Non-button surfaces (tabs, fields, diagnostics toggle): inside top-right corner.
  - Buttons: badge protrudes roughly halfway outside the top-right edge.
  - Filled/accent buttons use a dark contrasting badge variant.
- **Section frame**: the active section border remains an absolute overlay so it never changes layout. It is intentionally subtle (`1px`, translucent accent).
- **No dimming**: hints do not dim the rest of the app.
- **Badges are fully opaque**; transparency was removed once badges had dedicated layout space.

### Persistent section finder

- A centered top-bar finder is always visible with search icon, `Jump to section…` placeholder, and an `Alt + S` shortcut keycap.
- Clicking it or pressing `Alt + S` opens the section palette dropdown beneath the top bar.
- While open, the finder itself displays the palette query/caret with an active border; the overlay card contains results/footer only.
- The overlay starts below the top bar so the finder remains visible and active.

### Filters and modal behavior

- Named sections use persistent `SectionFilter` state stored on `SaberApp` (`explorer_filter`, `node_filter`, `variables_filter`, `inspector_filter`), supporting arrow-key navigation, wrap-around selection, and `Enter` activation in both hint and normal filter use.
- Modal filtering uses `HintSession.query`.
- Modal filter row is rendered immediately after the dialog title; filtered results replace the modal contents while the query is active.
- Modal hints still use field/button corner badges.

### Tests

Run from `gpui/`:

```bash
cargo test -p saber-app --lib
cargo test -p saber-app --test visual -- --nocapture
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
```

Hint tests currently include:

- `section_hint_palette_filters_explorer_and_actions_are_sticky`
- `modal_hints_are_armed_by_default_with_filter_editing_and_tab_groups`
- `clicking_a_section_auto_arms_hints`
- `section_builtin_filters_navigate_with_arrows_and_activate_results`
- `switching_hint_sections_resets_the_previous_filter`
- `persistent_top_bar_finder_opens_section_palette`

## Completed cleanup baseline (`5de25d4`)

Already cleaned up and worth preserving:

- Badge styling is centralized through `hint_badge_box` + placement wrappers (`hint_overlay_badge`, `hint_button_badge`, `hint_button_badge_contrast`, `hint_slot_badge`, `hint_hud_badge`).
- Section and modal inline filter rows share `inline_filter_row`.
- `render_hint_panel` is HUD-only; the old modal HUD branch was removed.
- Modal outside shell is centralized in `render_modal_shell`; filter-active dialogs return early.
- Named filter surfaces are listed once in `HintSurface::NAMED_FILTERS`.
- Named filter reset helpers have clear names (`reset_section_filters`, `reset_section_filters_except`, `defocus_section_filters`).
- Modal directory-group entries are generated by `directory_group_entry`.

## Future replacement inventory

These are working implementations that should be revisited if the hint system grows or needs broader reuse. None are required for correctness today.

### 1. Modal filter row is injected manually at every modal renderer

**Where:** `modal_ui.rs`, `abstract_modal.rs`, `catalog_rename.rs`, `settings_ui.rs`

- `render_modal_filter_row` is placed manually after each modal's title element in ~20 modal branches/helpers.
- A newly added modal can silently omit the filter row.
- Title placement and spacing can drift between modals.

**Better implementation:** a shared modal frame/header component that accepts the modal body and owns the title, title-adjacent filter row, and filter-active content swap. New modals should get this automatically.

### 2. Modal titles are duplicated

**Where:** `modal_ui.rs::modal_title_text` and each modal renderer/helper

- `modal_title_text` repeats the title strings rendered inside modal bodies (e.g. `New Graph`, `Edit Abstract Contract · …`, `Start agent session`).
- Changing a modal title requires updating both places.

**Better implementation:** have the modal frame render the title once, or attach a title descriptor/accessor to each modal variant that both normal and filtered views use.

### 3. Modal hint groups lack visible badges

**Where:** `hint_modal.rs` group entries vs modal UI

- Modal groups (`Project folders`, `Fields`, `Mode`, `Type`, `Themes`, `Sessions`, etc.) exist in hint entries and are activated by number, but after removing the modal hint HUD they no longer have an element visibly showing their badge.
- Users cannot discover the group number from the dialog alone.

**Better implementation:** attach native group badges to the relevant group header/list container, or flatten group contents into filterable/numbered modal actions.

### 4. Modal entries and dispatch manually mirror modal controls

**Where:** `hint_modal.rs::modal_hint_entries`, `dispatch_modal_hint`, focus-token helpers

- Each modal's fields/actions are described again for hints and mapped back through string action tokens.
- This is a high-drift area whenever a modal field/action is added or renamed.

**Better implementation:** derive hint entries from a modal action/field descriptor table shared with dispatch, or co-locate modal hint metadata near each modal's render/state definitions.

### 5. `handle_hint_key` is a large monolithic router

**Where:** `hint_mode.rs::handle_hint_key`

- One function handles section palette, named filter editing, modal field editing, armed digits, groups, `s` filter opening, and fallback behavior.
- It is readable but expensive to modify safely.

**Better implementation:** split into focused handlers such as `handle_section_palette_key`, `handle_modal_filter_key`, `handle_armed_key`, `handle_group_key`. Keep routing itself small and test each handler.

### 6. Surface metadata and wiring are spread across several layers

**Where:** `hint_mode.rs`, `hint_ui.rs`, `shell_ui.rs`, `inspector_ui.rs`, `modal_ui.rs`, `lib.rs`

- Adding a surface/action requires coordinating availability, labels/keywords, entry generation, rendering hooks, mouse auto-arm wrappers, and tests.
- Some dispatch is still typed matches (`HintAction`), while modal dispatch uses string tokens.

**Better implementation:** a `HintSurface` descriptor/registry for static metadata and rendering hooks, plus typed modal actions. Consider this if another targetable region or major modal family is added.

### 7. Named filter state is partially mirrored into `HintSession.query`

**Where:** `hint_mode.rs` focus/arm/select/sync paths

- Named sections persist filters in `SectionFilter`; the active hint session also copies the query because HUD/modal surfaces use `HintSession.query`.
- Sync assignments are needed after filter edits and during section arming/selection.

**Better implementation:** a single active-filter source per surface/session (e.g. store `SectionFilter` for every surface, or pass a filter handle into panels) so `session.query` does not duplicate named-section text.

### 8. Hardcoded layout values, colors, and shortcut labels

**Where:** `hint_ui.rs`, `shell_ui.rs`, `modal_ui.rs`

Examples:

- Top-bar height `42`, finder width `340`, dropdown offset `52`.
- Action button widths `84`, `112`, `124`.
- Badge dimensions (`14`, `18`), offsets (`1`, `-7`), text sizes, and repeated dark/outline colors.
- Finder keycap text `"Alt + S"` is literal rather than derived from the `hintSections` keybinding.
- Section highlight uses `rgba(0x7c9cffb3)` directly.

**Better implementation:** shared layout constants and theme-aware badge/surface tokens; format the finder shortcut from the effective keybinding so rebinding updates the label automatically.

### 9. Similar result-row UI is built in several places

**Where:** `hint_ui.rs` HUD rows, `render_modal_filter_results`, `inspector_ui.rs` filtered rows

- Selected/hover border, background, badge placement, and text truncation are repeated with small variations.

**Better implementation:** a reusable `HintResultRow`/slot component parameterized by badge placement (leading vs trailing) and optional detail/trailing hint.

### 10. Hint tests live in the main `tests.rs`

**Where:** `gpui/crates/saber-app/src/tests.rs`

- Coverage is solid, but hint tests now form a sizable contiguous block in an already large test module.

**Better implementation:** move hint integration tests into `tests/hint.rs` or a dedicated `hint_tests` module to keep navigation and ownership clear.

## Guidance for future hint work

- Keep numeric slots capped at 9; add grouping/filtering instead of growing flat lists.
- Prefer native reserved layout slots for section actions and filtered rows; only use corner overlays where an element has no natural gutter/action row.
- Keep the section highlight as an absolute overlay and avoid layout shift.
- Keep badge styling centralized in `hint_ui.rs` rather than reintroducing per-widget copies.
- When adding a modal, remember both `modal_title_text` and `render_modal_filter_row` until inventory item 1/2 is addressed.
