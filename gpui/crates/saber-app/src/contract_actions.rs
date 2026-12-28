use super::*;
use saber_core::contract_sync::{
    annotate_script_from_contract, apply_contract_edit_texts, update_catalog_from_script,
};
use saber_core::node_contract::NodeContractEditInput;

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
    /// nodes) rewrite the script function signature. Both files are written
    /// together with rollback of the script if the catalog write fails.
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
        let mut related_tabs = vec![catalog_path.as_str()];
        if let Some(script) = script_path.as_deref() {
            related_tabs.push(script);
        }
        if let Some(dirty) = self.dirty_tab(&related_tabs) {
            return Err(format!(
                "'{}' has unsaved changes; save or discard it first.",
                dirty
            ));
        }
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
        if let (Some(path), Some(old_script)) = (script_path.as_deref(), existing_script.as_deref())
            && result.script_text != old_script
        {
            write_text_file(&root, path, &result.script_text)?;
            if let Err(error) = write_text_file(&root, &catalog_path, &result.catalog_text) {
                let _ = write_text_file(&root, path, old_script);
                return Err(error);
            }
            self.replace_open_script_tab(path, &result.script_text);
        } else {
            write_text_file(&root, &catalog_path, &result.catalog_text)?;
        }
        let mut messages = vec![format!("Updated contract for '{}'", definition.name)];
        if definition.kind == NodeKind::Script
            && existing_script
                .as_deref()
                .is_some_and(|old| old != result.script_text)
        {
            messages.push("updated script signature".into());
        }
        match self.reload_project_model_only() {
            Ok(()) => {
                self.refresh_open_graph_definitions();
                self.refresh_inspected_node();
            }
            Err(error) => messages.push(format!("contract saved, but rescan failed: {error}")),
        }
        Ok(messages)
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
