//! Built-in primitive catalog cache and intrinsic picker modal state.
//!
//! The picker lists the compiler CLI's `saber builtins --json` catalog through
//! `saber_host::workspace::builtins_catalog()`. The result is cached for the
//! session; older backends without the command leave the picker in a graceful
//! unavailable state with a retry action.

use super::*;
use saber_core::intrinsics::{IntrinsicCatalog, IntrinsicEntry};

/// Number of entries rendered around the current selection in the picker.
pub(crate) const INTRINSIC_PICKER_WINDOW: usize = 12;
/// Number of entries moved by PageUp/PageDown.
pub(crate) const INTRINSIC_PICKER_PAGE: usize = 8;

#[derive(Clone, Debug)]
pub(crate) enum BuiltinsState {
    NotLoaded,
    Loading,
    Loaded(IntrinsicCatalog),
    Unavailable(String),
}

#[derive(Clone, Debug)]
pub(crate) struct IntrinsicPickerState {
    pub query: TextField,
    pub selected: usize,
    pub error: Option<String>,
}

impl Default for IntrinsicPickerState {
    fn default() -> Self {
        Self::new()
    }
}

impl IntrinsicPickerState {
    pub(crate) fn new() -> Self {
        Self {
            query: TextField::new(""),
            selected: 0,
            error: None,
        }
    }

    pub(crate) fn filtered<'a>(&self, catalog: &'a IntrinsicCatalog) -> Vec<&'a IntrinsicEntry> {
        catalog.search(&self.query.value)
    }

    pub(crate) fn selected_index(&self, count: usize) -> usize {
        if count == 0 {
            0
        } else {
            self.selected.min(count - 1)
        }
    }

    pub(crate) fn selected_entry<'a>(
        &self,
        catalog: &'a IntrinsicCatalog,
    ) -> Option<&'a IntrinsicEntry> {
        let entries = self.filtered(catalog);
        if entries.is_empty() {
            None
        } else {
            entries.get(self.selected_index(entries.len())).copied()
        }
    }

    pub(crate) fn move_selection(&mut self, count: usize, delta: isize) {
        if count == 0 {
            self.selected = 0;
            return;
        }
        let current = self.selected_index(count) as isize;
        let len = count as isize;
        self.selected = (current + delta).rem_euclid(len) as usize;
    }

    pub(crate) fn page_selection(&mut self, count: usize, down: bool) {
        if count == 0 {
            self.selected = 0;
            return;
        }
        let current = self.selected_index(count);
        self.selected = if down {
            (current + INTRINSIC_PICKER_PAGE).min(count - 1)
        } else {
            current.saturating_sub(INTRINSIC_PICKER_PAGE)
        };
    }

    pub(crate) fn end_selection(&mut self, count: usize) {
        self.selected = count.saturating_sub(1);
    }
}

fn pins_signature(pins: &[saber_core::model::PinSpec]) -> String {
    if pins.is_empty() {
        return "—".into();
    }
    pins.iter()
        .map(|pin| format!("{}: {}", pin.name, pin.data_type))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Compact input/output signature for one built-in entry.
pub(crate) fn intrinsic_signature(entry: &IntrinsicEntry) -> String {
    format!(
        "({}) → ({})",
        pins_signature(&entry.inputs),
        pins_signature(&entry.outputs)
    )
}

/// Compact metadata hint shown under an entry id (signature, exec, type
/// params/constraints, partial marker, effects).
pub(crate) fn intrinsic_hint(entry: &IntrinsicEntry) -> String {
    let mut parts = vec![intrinsic_signature(entry)];
    if entry.exec.exec_in > 0 || entry.exec.exec_out > 0 {
        parts.push(format!(
            "exec {}/{}",
            entry.exec.exec_in, entry.exec.exec_out
        ));
    }
    if !entry.type_params.is_empty() {
        parts.push(format!("typeParams: {}", entry.type_params.join(", ")));
    }
    if !entry.type_constraints.is_empty() {
        let constraints = entry
            .type_constraints
            .iter()
            .map(|(param, values)| format!("{param}: {}", values.join(" | ")))
            .collect::<Vec<_>>()
            .join("; ");
        parts.push(format!("constraints: {constraints}"));
    }
    if entry.partial {
        parts.push("partial".into());
    }
    if !entry.effects.is_empty() {
        parts.push(format!("effects: {}", entry.effects.join(", ")));
    }
    parts.join(" · ")
}

impl SaberApp {
    /// Kick off the background `saber builtins --json` query unless the
    /// catalog is already loading or cached. An unavailable result is cached
    /// until an explicit retry.
    pub(crate) fn load_builtins(&mut self, cx: &mut Context<Self>) {
        if matches!(
            self.builtins,
            BuiltinsState::Loading | BuiltinsState::Loaded(_)
        ) {
            return;
        }
        self.builtins = BuiltinsState::Loading;
        self.status = "Loading built-in primitive catalog…".into();
        if let Some(Modal::IntrinsicPicker(state)) = self.modal.as_mut() {
            state.selected = 0;
            state.error = None;
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { builtins_catalog() })
                .await;
            this.update(cx, |app, cx| {
                match result {
                    Ok(result) if result.ok => match result.catalog {
                        Some(catalog) => {
                            let count = catalog.len();
                            app.builtins = BuiltinsState::Loaded(catalog);
                            app.status = format!("Loaded built-in catalog ({count} primitives)");
                        }
                        None => {
                            let message = result
                                .message
                                .unwrap_or_else(|| "built-in catalog unavailable".into());
                            app.builtins = BuiltinsState::Unavailable(message.clone());
                            app.status = message;
                        }
                    },
                    Ok(result) => {
                        let message = result
                            .message
                            .unwrap_or_else(|| "built-in catalog unavailable".into());
                        app.builtins = BuiltinsState::Unavailable(message.clone());
                        app.status = message;
                    }
                    Err(error) => {
                        let message = format!("built-in catalog unavailable: {error}");
                        app.builtins = BuiltinsState::Unavailable(message.clone());
                        app.status = message;
                    }
                }
                let loaded_count = app.loaded_builtins().map(|catalog| catalog.len());
                if let Some(Modal::IntrinsicPicker(state)) = app.modal.as_mut() {
                    state.selected = 0;
                    state.error = None;
                    if let Some(count) = loaded_count {
                        state.selected = state.selected_index(count);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn loaded_builtins(&self) -> Option<&IntrinsicCatalog> {
        match &self.builtins {
            BuiltinsState::Loaded(catalog) => Some(catalog),
            _ => None,
        }
    }

    /// Retry a previously unavailable/not-loaded catalog query.
    pub(crate) fn retry_builtins(&mut self, cx: &mut Context<Self>) {
        if matches!(
            self.builtins,
            BuiltinsState::Loading | BuiltinsState::Loaded(_)
        ) {
            return;
        }
        self.builtins = BuiltinsState::NotLoaded;
        self.load_builtins(cx);
    }

    /// Open the "Add primitive node" picker for the active catalog editor tab.
    pub(crate) fn open_intrinsic_picker(&mut self, cx: &mut Context<Self>) {
        let Some(catalog) = self.active_catalog() else {
            self.status = "Open a .saber catalog before adding a primitive".into();
            cx.notify();
            return;
        };
        if catalog.is_fragment {
            self.status =
                "Primitives cannot be added to fragments; open the directory's .saber catalog"
                    .into();
            cx.notify();
            return;
        }
        if catalog.mode != CatalogViewMode::Visual {
            self.status = "Switch to Visual mode to add a primitive".into();
            cx.notify();
            return;
        }
        if matches!(self.builtins, BuiltinsState::NotLoaded) {
            self.load_builtins(cx);
        }
        self.modal = Some(Modal::IntrinsicPicker(IntrinsicPickerState::new()));
        self.menu_open = false;
        cx.notify();
    }

    /// Insert an intrinsic entry into the active catalog and revalidate the
    /// document immediately (same flow as other catalog add-node actions).
    pub(crate) fn catalog_insert_primitive(
        &mut self,
        entry: &IntrinsicEntry,
        cx: &mut Context<Self>,
    ) -> Result<String, String> {
        let entries = self.catalog_entries();
        let result = if let Some(state) = self.active_catalog_mut() {
            let outcome = state.insert_primitive(entry);
            state.revalidate(&entries);
            outcome
        } else {
            Err("Open a .saber catalog before adding a primitive".into())
        };
        match &result {
            Ok(key) => {
                self.status = format!("Added primitive '{key}' ({})", entry.id);
            }
            Err(error) => {
                self.status = error.clone();
            }
        }
        cx.notify();
        result
    }

    /// Submit the picker: retries an unavailable catalog or inserts the
    /// selected intrinsic into the active catalog.
    pub(crate) fn submit_intrinsic_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.builtins {
            BuiltinsState::Unavailable(_) => {
                self.retry_builtins(cx);
                self.status = "Retrying built-in catalog…".into();
                cx.notify();
                return;
            }
            BuiltinsState::NotLoaded => {
                self.load_builtins(cx);
                return;
            }
            BuiltinsState::Loading => return,
            BuiltinsState::Loaded(_) => {}
        }
        let selected_entry = self.loaded_builtins().and_then(|catalog| {
            let Modal::IntrinsicPicker(state) = self.modal.as_ref()? else {
                return None;
            };
            state.selected_entry(catalog).cloned()
        });
        let Some(entry) = selected_entry else {
            if let Some(Modal::IntrinsicPicker(state)) = self.modal.as_mut() {
                state.error = Some("No matching primitive selected.".into());
            }
            cx.notify();
            return;
        };
        match self.catalog_insert_primitive(&entry, cx) {
            Ok(_) => {
                self.modal = None;
            }
            Err(error) => {
                if let Some(Modal::IntrinsicPicker(state)) = self.modal.as_mut() {
                    state.error = Some(error);
                }
            }
        }
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }
}
