use super::*;
use saber_core::catalog::{SABER_FILE, basename, parent_directory, resolve_relative};
use saber_core::contract_sync::{
    annotate_script_from_contract, apply_contract_edit_texts, update_catalog_from_script,
};
use saber_core::node_contract::NodeContractEditInput;
use saber_core::node_edit::sync_node_from_definition;
use saber_core::node_rename::{rename_excalidraw_node_title, rename_tests_node_key};

fn rollback_writes(root: &str, written: &[(String, Option<String>)]) {
    for (path, old) in written.iter().rev() {
        match old {
            Some(old) => {
                let _ = write_text_file(root, path, old);
            }
            None => {
                let _ = delete_file(root, path);
            }
        }
    }
}

/// Write every file in `writes` atomically from the caller's perspective: on
/// any failure, restore previously written files (and remove newly created
/// ones). Optionally delete `delete_after` once all writes succeed.
fn apply_file_writes(
    root: &str,
    writes: &[(String, Option<String>, String)],
    delete_after: Option<&str>,
) -> Result<(), String> {
    let mut written: Vec<(String, Option<String>)> = Vec::new();
    for (path, old, content) in writes {
        if let Err(error) = write_text_file(root, path, content) {
            rollback_writes(root, &written);
            return Err(error);
        }
        written.push((path.clone(), old.clone()));
    }
    if let Some(path) = delete_after
        && let Err(error) = delete_file(root, path)
    {
        rollback_writes(root, &written);
        return Err(error);
    }
    Ok(())
}

fn remove_wires_for_removed_pins(graph: &mut CanvasGraph, removed_pins: &[String]) -> bool {
    if removed_pins.is_empty() {
        return false;
    }
    let before = graph.wires.len();
    graph.wires.retain(|wire| {
        !removed_pins.contains(&wire.source_pin_id) && !removed_pins.contains(&wire.target_pin_id)
    });
    graph.wires.len() != before
}

fn refresh_wire_metadata_from_pins(graph: &mut CanvasGraph) {
    let pins: HashMap<String, (PinKind, bool, Option<String>)> = graph
        .nodes
        .iter()
        .flat_map(|node| {
            node.pins.iter().map(|pin| {
                (
                    pin.id.clone(),
                    (pin.kind, pin.is_error, pin.data_type.clone()),
                )
            })
        })
        .collect();
    for wire in &mut graph.wires {
        if let Some((kind, is_error, data_type)) = pins.get(&wire.source_pin_id) {
            wire.kind = *kind;
            wire.is_error = *is_error;
            wire.data_type = data_type.clone();
        }
        if let Some((kind, is_error, data_type)) = pins.get(&wire.target_pin_id) {
            wire.kind = *kind;
            wire.is_error = *is_error;
            wire.data_type = data_type.clone();
        }
    }
}

fn checkpoint_graph_history(graph: &mut GraphState) {
    let snapshot = graph.graph.clone();
    graph.history.checkpoint(snapshot, None);
    graph.dirty = graph.history.is_dirty();
}

fn sync_definition_instances(state: &mut GraphState, definition: &NodeDefinition) {
    let indices: Vec<usize> = state
        .graph
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(index, node)| {
            if node.kind == CanvasNodeKind::Builtin {
                return None;
            }
            let matches = node.definition.as_ref().is_some_and(|candidate| {
                candidate.kind != NodeKind::Builtin
                    && candidate.name == definition.name
                    && candidate.catalog_path == definition.catalog_path
            });
            matches.then_some(index)
        })
        .collect();
    if indices.is_empty() {
        for overlay in &mut state.overlays {
            sync_definition_instances(overlay, definition);
        }
        return;
    }
    let mut changed = false;
    let mut removed_pins: Vec<String> = Vec::new();
    for index in indices {
        let base = state.graph.clone();
        let (node_changed, removed) =
            sync_node_from_definition(&mut state.graph.nodes[index], definition, |prefix| {
                new_entity_id(&base, prefix)
            });
        changed |= node_changed;
        removed_pins.extend(removed);
    }
    changed |= remove_wires_for_removed_pins(&mut state.graph, &removed_pins);
    if changed {
        refresh_wire_metadata_from_pins(&mut state.graph);
        checkpoint_graph_history(state);
    }
    for overlay in &mut state.overlays {
        sync_definition_instances(overlay, definition);
    }
}

impl SaberApp {
    fn sync_one_script_definition(
        root: &str,
        project_model: &ProjectModel,
        definition: &NodeDefinition,
        script_source: &str,
    ) -> Result<(bool, Vec<String>), String> {
        if definition.kind != NodeKind::Script {
            return Ok((false, Vec::new()));
        }
        let Some(catalog_path) = definition
            .fragment_path
            .clone()
            .or_else(|| definition.catalog_path.clone())
        else {
            return Ok((false, Vec::new()));
        };
        let existing_catalog = read_text_file(root, &catalog_path)?;
        let result = update_catalog_from_script(
            project_model,
            definition,
            &existing_catalog,
            script_source,
        )?;
        if result.changed {
            write_text_file(root, &catalog_path, &result.catalog_text)?;
        }
        Ok((result.changed, result.warnings))
    }

    /// Parse saved script files and keep their catalog node contracts in sync.
    /// When `paths` is `Some`, only definitions whose script matches one of
    /// those project-relative paths are processed; `None` scans every script
    /// node (used after an agent session finishes editing files on disk).
    fn sync_script_contracts(&mut self, paths: Option<&[String]>) -> (bool, Vec<String>) {
        let Some(root) = self.project_root() else {
            return (false, Vec::new());
        };
        let Some(project_model) = self.project.as_ref().map(|project| project.model.clone()) else {
            return (false, Vec::new());
        };
        let wanted: Option<std::collections::HashSet<String>> = paths.map(|paths| {
            paths
                .iter()
                .map(|path| normalize_relative_path(path))
                .collect()
        });
        let mut any_changed = false;
        let mut changed_definitions: Vec<(String, String)> = Vec::new();
        let mut messages = Vec::new();
        for definition in project_model
            .nodes
            .iter()
            .filter(|definition| definition.kind == NodeKind::Script)
        {
            let Some(script_path) = definition.script.as_deref() else {
                continue;
            };
            let normalized = normalize_relative_path(script_path);
            if let Some(wanted) = &wanted
                && !wanted.contains(&normalized)
            {
                continue;
            }
            let script_source = match read_text_file(&root, script_path) {
                Ok(text) => text,
                Err(error) => {
                    messages.push(format!("{}: {error}", definition.name));
                    continue;
                }
            };
            match Self::sync_one_script_definition(
                &root,
                &project_model,
                definition,
                &script_source,
            ) {
                Ok((changed, warnings)) => {
                    any_changed |= changed;
                    if changed {
                        changed_definitions
                            .push((definition.name.clone(), definition.directory.clone()));
                        messages.push(format!("Synced contract for '{}'", definition.name));
                    }
                    messages.extend(warnings);
                }
                Err(error) => {
                    messages.push(format!("Could not sync '{}': {error}", definition.name));
                }
            }
        }
        if any_changed {
            if let Err(error) = self.reload_project_model_only() {
                messages.push(format!("Contract synced, but rescan failed: {error}"));
            } else {
                self.refresh_open_graph_definitions();
                let updated_definitions: Vec<NodeDefinition> = self
                    .project
                    .as_ref()
                    .map(|project| {
                        project
                            .model
                            .nodes
                            .iter()
                            .filter(|node| {
                                changed_definitions.iter().any(|(name, directory)| {
                                    node.name == *name && node.directory == *directory
                                })
                            })
                            .cloned()
                            .collect()
                    })
                    .unwrap_or_default();
                for updated in updated_definitions {
                    self.sync_definition_instances_in_open_graphs(&updated);
                }
                self.reload_all_graph_diagnostics(true);
                self.refresh_inspected_node();
            }
        }
        (any_changed, messages)
    }

    /// Hook for `save_tab`: sync catalog contracts from a saved `.py`/`.rs`
    /// file. Never fails the script save; sync problems are reported in status.
    pub(crate) fn sync_contracts_after_script_save(&mut self, path: &str) {
        if !(path.ends_with(".py") || path.ends_with(".rs")) {
            return;
        }
        let (changed, messages) = self.sync_script_contracts(Some(&[path.to_string()]));
        if changed || !messages.is_empty() {
            self.status = if messages.is_empty() {
                format!("Saved {path}")
            } else {
                format!("Saved {path} · {}", messages.join(" · "))
            };
        }
    }

    /// Sync every script node contract from disk (best effort). Used when an
    /// agent session completes or when explicitly refreshing contracts.
    pub(crate) fn sync_all_script_contracts_from_disk(&mut self, cx: &mut Context<Self>) {
        let (changed, messages) = self.sync_script_contracts(None);
        if changed || !messages.is_empty() {
            self.status = if messages.is_empty() {
                "Synced node contracts from scripts".into()
            } else {
                messages.join(" · ")
            };
            cx.notify();
        }
    }

    pub(crate) fn refresh_inspected_node(&mut self) {
        if let Some(current) = &self.inspected_node {
            self.inspected_node = self
                .project
                .as_ref()
                .and_then(|project| {
                    project.model.nodes.iter().find(|candidate| {
                        candidate.name == current.name && candidate.directory == current.directory
                    })
                })
                .cloned();
        }
    }

    pub(crate) fn sync_definition_instances_in_open_graphs(&mut self, definition: &NodeDefinition) {
        for tab in &mut self.tabs {
            if let TabBody::Graph(state) = &mut tab.body {
                sync_definition_instances(state, definition);
            }
        }
    }

    fn replace_open_script_tab(&mut self, path: &str, content: &str) {
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.path == path)
            && let TabBody::Text(text) = &mut tab.body
        {
            text.content = content.to_string();
            text.saved_content = content.to_string();
        }
    }

    fn dirty_tab(&self, paths: &[&str]) -> Option<String> {
        self.tabs
            .iter()
            .find(|tab| tab.is_dirty() && paths.iter().any(|path| tab.path == *path))
            .map(|tab| tab.path.clone())
    }

    /// Apply an edited node contract to its catalog entry and (for script
    /// nodes) rewrite the script function signature. Renaming the node also
    /// updates tests keys, graph instance titles, and fragment file names.
    /// All writes are transactional with rollback on failure.
    pub(crate) fn apply_contract_edit_to_files(
        &mut self,
        definition: &NodeDefinition,
        input: &NodeContractEditInput,
    ) -> Result<Vec<String>, String> {
        let Some(root) = self.project_root() else {
            return Err("No project open".into());
        };
        let Some(project_model) = self.project.as_ref().map(|project| project.model.clone()) else {
            return Err("No project open".into());
        };
        let Some(catalog_path) = definition
            .fragment_path
            .clone()
            .or_else(|| definition.catalog_path.clone())
        else {
            return Err("Node has no catalog or fragment file.".into());
        };
        let script_path = if definition.kind == NodeKind::Script {
            definition.script.clone()
        } else {
            None
        };
        let old_name = definition.name.clone();
        let new_name = input.name.trim().to_string();
        let renamed = new_name != old_name;
        let references = if renamed {
            Some(self.scan_node_rename_references(&catalog_path, &old_name))
        } else {
            None
        };
        let mut related_tabs = vec![catalog_path.as_str()];
        if let Some(script) = script_path.as_deref() {
            related_tabs.push(script);
        }
        if let Some(references) = references.as_ref() {
            if let Some(tests_path) = references.tests_path.as_deref() {
                related_tabs.push(tests_path);
            }
            for graph_ref in &references.graph_refs {
                related_tabs.push(graph_ref.path.as_str());
            }
        }
        if let Some(dirty) = self.dirty_tab(&related_tabs) {
            return Err(format!(
                "'{}' has unsaved changes; save or discard it first.",
                dirty
            ));
        }
        let final_catalog_path = if renamed
            && (definition.fragment_path.is_some() || basename(&catalog_path) != SABER_FILE)
        {
            let directory = parent_directory(&catalog_path);
            let target = resolve_relative(&directory, &format!("{new_name}.saber"));
            Self::ensure_rename_target_available(
                &root,
                &project_model.entries,
                &target,
                &catalog_path,
            )?;
            target
        } else {
            catalog_path.clone()
        };
        let existing_catalog = read_text_file(&root, &catalog_path)?;
        let existing_script = match script_path.as_deref() {
            Some(path) => Some(read_text_file(&root, path)?),
            None => None,
        };
        let result = apply_contract_edit_texts(
            &project_model,
            definition,
            &existing_catalog,
            existing_script.as_deref(),
            input,
        )?;
        let mut writes: Vec<(String, Option<String>, String)> = Vec::new();
        let script_changed = definition.kind == NodeKind::Script
            && existing_script
                .as_deref()
                .is_some_and(|old| old != result.script_text);
        if let Some(path) = script_path.as_deref()
            && script_changed
        {
            writes.push((
                path.to_string(),
                existing_script.clone(),
                result.script_text.clone(),
            ));
        }
        writes.push((
            final_catalog_path.clone(),
            (final_catalog_path == catalog_path).then(|| existing_catalog.clone()),
            result.catalog_text.clone(),
        ));
        let mut updated_references = 0usize;
        if let Some(references) = references.as_ref() {
            if let Some(tests_path) = references.tests_path.as_deref()
                && let Ok(raw) = read_text_file(&root, tests_path)
                && let Some(updated) = rename_tests_node_key(&raw, &old_name, &new_name)?
                && updated != raw
            {
                writes.push((tests_path.to_string(), Some(raw), updated));
                updated_references += 1;
            }
            for graph_ref in &references.graph_refs {
                if let Ok(raw) = read_text_file(&root, &graph_ref.path)
                    && let Some((updated, count)) =
                        rename_excalidraw_node_title(&raw, &old_name, &new_name)?
                    && count > 0
                    && updated != raw
                {
                    writes.push((graph_ref.path.clone(), Some(raw), updated));
                    updated_references += 1;
                }
            }
        }
        apply_file_writes(
            &root,
            &writes,
            (final_catalog_path != catalog_path).then_some(catalog_path.as_str()),
        )?;
        if let Some(path) = script_path.as_deref()
            && script_changed
        {
            self.replace_open_script_tab(path, &result.script_text);
        }
        if renamed {
            for (path, _, content) in &writes {
                if path.ends_with(".tests") {
                    self.update_clean_text_tab(path, content);
                }
            }
        }
        for tab in &mut self.tabs {
            if tab.path == catalog_path && final_catalog_path != catalog_path {
                tab.path = final_catalog_path.clone();
            }
            if renamed && let TabBody::Graph(graph) = &mut tab.body {
                crate::catalog_rename::rename_graph_titles(graph, &old_name, &new_name);
            }
        }
        let mut messages = vec![if renamed {
            format!(
                "Renamed node '{old_name}' to '{new_name}' and updated contract for '{new_name}'"
            )
        } else {
            format!("Updated contract for '{}'", definition.name)
        }];
        if updated_references > 0 {
            messages.push(format!("updated {updated_references} reference(s)"));
        }
        if script_changed {
            messages.push("updated script signature".into());
        }
        if renamed
            && let Some(current) = self.inspected_node.as_mut()
            && current.name == old_name
            && current.directory == definition.directory
        {
            current.name = new_name.clone();
        }
        match self.reload_project_model_only() {
            Ok(()) => {
                self.reload_clean_catalog_tab(&final_catalog_path);
                self.refresh_open_graph_definitions();
                let updated_definition = self
                    .project
                    .as_ref()
                    .and_then(|project| {
                        project.model.nodes.iter().find(|node| {
                            node.name == new_name
                                && node.directory == definition.directory
                                && node.kind == definition.kind
                        })
                    })
                    .cloned();
                if let Some(updated_definition) = updated_definition {
                    self.sync_definition_instances_in_open_graphs(&updated_definition);
                }
                self.reload_all_graph_diagnostics(true);
                self.refresh_inspected_node();
            }
            Err(error) => {
                self.reload_clean_catalog_tab(&final_catalog_path);
                messages.push(format!("contract saved, but rescan failed: {error}"));
            }
        }
        Ok(messages)
    }

    /// Re-render the selected canvas node from its latest catalog contract,
    /// preserving pin ids for matching pins and dropping wires to removed pins.
    pub(crate) fn regenerate_selected_node(&mut self, cx: &mut Context<Self>) {
        let Some(graph) = self.active_graph() else {
            self.status = "No active graph".into();
            cx.notify();
            return;
        };
        let Some(node_id) = graph.selected_node.clone() else {
            self.status = "Select a node to regenerate".into();
            cx.notify();
            return;
        };
        let Some(node) = graph.graph.node(&node_id) else {
            self.status = "Selected node no longer exists".into();
            cx.notify();
            return;
        };
        let definition = self
            .project
            .as_ref()
            .and_then(|project| {
                project.model.nodes.iter().find(|candidate| {
                    candidate.name == node.title
                        && node.definition.as_ref().is_none_or(|current| {
                            candidate.directory == current.directory
                                && candidate.catalog_path == current.catalog_path
                        })
                })
            })
            .cloned()
            .or_else(|| node.definition.clone());
        let Some(definition) = definition else {
            self.status = format!(
                "Node '{}' has no catalog contract to regenerate from",
                node.title
            );
            cx.notify();
            return;
        };
        let Some(graph) = self.active_graph_mut() else {
            return;
        };
        let before = graph.graph.clone();
        let Some(node) = graph.graph.node_mut(&node_id) else {
            return;
        };
        let (mut changed, removed_pins) =
            sync_node_from_definition(node, &definition, |prefix| new_entity_id(&before, prefix));
        changed |= remove_wires_for_removed_pins(&mut graph.graph, &removed_pins);
        if changed {
            refresh_wire_metadata_from_pins(&mut graph.graph);
            checkpoint_graph_history(graph);
        }
        self.reload_all_graph_diagnostics(true);
        self.status = if changed {
            let dropped = if removed_pins.is_empty() {
                String::new()
            } else {
                format!(", removed {} pin(s)", removed_pins.len())
            };
            format!(
                "Regenerated node '{}' from its contract{dropped}",
                definition.name
            )
        } else {
            format!("Node '{}' is already up to date", definition.name)
        };
        cx.notify();
    }

    /// Migration helper: add Python annotations matching the current catalog
    /// contract so a subsequent script sync preserves existing concrete types.
    pub(crate) fn annotate_node_script_from_contract(
        &mut self,
        definition: &NodeDefinition,
    ) -> Result<String, String> {
        let Some(root) = self.project_root() else {
            return Err("No project open".into());
        };
        let Some(script_path) = definition.script.as_deref() else {
            return Err("Node has no script.".into());
        };
        if let Some(dirty) = self.dirty_tab(&[script_path]) {
            return Err(format!(
                "'{}' has unsaved changes; save or discard it first.",
                dirty
            ));
        }
        let source = read_text_file(&root, script_path)?;
        let updated = annotate_script_from_contract(definition, &source)?;
        if updated != source {
            write_text_file(&root, script_path, &updated)?;
            self.replace_open_script_tab(script_path, &updated);
        }
        Ok(updated)
    }
}
