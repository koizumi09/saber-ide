use super::*;
use saber_core::node_rename::{
    excalidraw_node_titles, rename_excalidraw_node_title, rename_script_function,
    rename_tests_node_key, script_function_reference, tests_node_keys,
};
use serde_json::{Map, Value, json};

#[derive(Clone, Debug)]
pub(crate) struct GraphRenameRef {
    pub path: String,
    pub count: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct ScriptRenameRef {
    pub path: String,
    pub language: String,
    pub line: usize,
    pub line_text: String,
}

#[derive(Clone, Debug)]
pub(crate) struct ScriptFileRename {
    pub old_path: String,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct NodeRenameReferences {
    pub tests_path: Option<String>,
    pub graph_refs: Vec<GraphRenameRef>,
    pub script_function: Option<ScriptRenameRef>,
    pub script_file: Option<ScriptFileRename>,
    pub fragment_path: Option<String>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct RenameCatalogNodeState {
    pub catalog_path: String,
    pub old_name: String,
    pub new_name: TextField,
    pub references: NodeRenameReferences,
    pub include_tests: bool,
    pub include_graphs: bool,
    pub include_script_function: bool,
    pub include_script_file: bool,
    pub error: Option<String>,
}

fn count_graph_refs(state: &GraphState, old_name: &str) -> usize {
    let own = state
        .graph
        .nodes
        .iter()
        .filter(|node| node.title == old_name)
        .count();
    own + state
        .overlays
        .iter()
        .map(|overlay| count_graph_refs(overlay, old_name))
        .sum::<usize>()
}

fn rename_graph_titles(state: &mut GraphState, old_name: &str, new_name: &str) -> usize {
    let before_dirty = state.history.is_dirty();
    let mut count = 0usize;
    for node in &mut state.graph.nodes {
        if node.title == old_name {
            node.title = new_name.to_string();
            count += 1;
        }
    }
    if count > 0 {
        let snapshot = state.graph.clone();
        if before_dirty {
            state.history.checkpoint(snapshot, None);
        } else {
            state.history.reset(snapshot, true);
        }
        state.dirty = state.history.is_dirty();
    }
    for overlay in &mut state.overlays {
        count += rename_graph_titles(overlay, old_name, new_name);
    }
    count
}

impl SaberApp {
    fn scan_node_rename_references(
        &self,
        catalog_path: &str,
        old_name: &str,
    ) -> NodeRenameReferences {
        let mut refs = NodeRenameReferences::default();
        let Some(root) = self.project_root() else {
            return refs;
        };
        let Some(entries) = self
            .project
            .as_ref()
            .map(|project| project.model.entries.clone())
        else {
            return refs;
        };
        // Tests key in the sibling .tests.
        let tests_path = saber_core::tests_file::tests_path_for_catalog(catalog_path);
        if let Ok(raw) = read_text_file(&root, &tests_path) {
            match tests_node_keys(&raw) {
                Ok(keys) if keys.iter().any(|key| key == old_name) => {
                    refs.tests_path = Some(tests_path);
                }
                Ok(_) => {}
                Err(error) => refs.warnings.push(format!("{tests_path}: {error}")),
            }
        }
        // Graph node titles on disk, merged with unsaved open graph tabs.
        let mut graph_counts: HashMap<String, usize> = HashMap::new();
        for entry in entries
            .iter()
            .filter(|entry| entry.kind == FileKind::File && entry.name.ends_with(".excalidraw"))
        {
            let Ok(raw) = read_text_file(&root, &entry.relative_path) else {
                continue;
            };
            let Ok(titles) = excalidraw_node_titles(&raw) else {
                continue;
            };
            let count = titles
                .iter()
                .filter(|title| title.trim() == old_name)
                .count();
            if count > 0 {
                graph_counts.insert(entry.relative_path.clone(), count);
            }
        }
        for tab in &self.tabs {
            if let TabBody::Graph(graph) = &tab.body {
                let count = count_graph_refs(graph, old_name);
                if count > 0 {
                    let entry = graph_counts.entry(graph.path.clone()).or_insert(0);
                    *entry = (*entry).max(count);
                }
            }
        }
        let mut refs_list: Vec<GraphRenameRef> = graph_counts
            .into_iter()
            .map(|(path, count)| GraphRenameRef { path, count })
            .collect();
        refs_list.sort_by(|a, b| a.path.cmp(&b.path));
        refs.graph_refs = refs_list;

        // Script function + optional script file rename.
        let node_meta = self
            .active_catalog()
            .filter(|state| state.path == catalog_path)
            .and_then(|state| state.node_value(old_name).cloned())
            .or_else(|| {
                self.project.as_ref().and_then(|project| {
                    project
                        .model
                        .nodes
                        .iter()
                        .find(|node| {
                            node.name == old_name
                                && (node.catalog_path.as_deref() == Some(catalog_path)
                                    || node.fragment_path.as_deref() == Some(catalog_path))
                        })
                        .map(|node| serde_json::to_value(node).unwrap_or(json!({})))
                })
            });
        let language = node_meta
            .as_ref()
            .and_then(|meta| meta.get("language"))
            .and_then(Value::as_str)
            .unwrap_or("python")
            .to_string();
        let script_raw = node_meta
            .as_ref()
            .and_then(|meta| meta.get("script"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if !script_raw.is_empty() {
            let directory = saber_core::catalog::parent_directory(catalog_path);
            let resolved = saber_core::catalog::resolve_relative(&directory, &script_raw);
            if let Ok(content) = read_text_file(&root, &resolved)
                && let Some(found) = script_function_reference(&content, &language, old_name)
            {
                refs.script_function = Some(ScriptRenameRef {
                    path: resolved.clone(),
                    language: language.clone(),
                    line: found.line,
                    line_text: found.text,
                });
            }
            let expected_base = saber_core::scaffold::default_script_file_name(old_name, &language);
            let script_base = saber_core::catalog::basename(&script_raw);
            if script_base == expected_base {
                let shared = self.project.as_ref().is_some_and(|project| {
                    project.model.nodes.iter().any(|node| {
                        node.script.as_deref() == Some(resolved.as_str())
                            && !(node.name == old_name
                                && (node.catalog_path.as_deref() == Some(catalog_path)
                                    || node.fragment_path.as_deref() == Some(catalog_path)))
                    })
                });
                if !shared {
                    let extension = if language == "rust" { ".rs" } else { ".py" };
                    let _ = extension;
                    refs.script_file = Some(ScriptFileRename {
                        old_path: resolved.clone(),
                    });
                }
            }
        }
        if catalog_path != saber_core::catalog::SABER_FILE && catalog_path.ends_with(".saber") {
            refs.fragment_path = Some(catalog_path.to_string());
        }
        refs
    }

    pub(crate) fn open_rename_catalog_node_modal(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(catalog_path) = self.active_catalog().map(|state| state.path.clone()) else {
            return;
        };
        let references = self.scan_node_rename_references(&catalog_path, name);
        let include_tests = references.tests_path.is_some();
        let include_graphs = !references.graph_refs.is_empty();
        let include_script_function = references.script_function.is_some();
        let state = RenameCatalogNodeState {
            catalog_path,
            old_name: name.to_string(),
            new_name: TextField::new(""),
            references,
            include_tests,
            include_graphs,
            include_script_function,
            include_script_file: false,
            error: None,
        };
        self.modal = Some(Modal::RenameCatalogNode(Box::new(state)));
        cx.notify();
    }

    fn rename_validation_error(&self, state: &RenameCatalogNodeState) -> Option<String> {
        let new_name = state.new_name.value.trim();
        if new_name.is_empty() {
            return Some("New node name is required.".into());
        }
        if new_name == state.old_name {
            return Some("New name must differ from the current node name.".into());
        }
        if !saber_core::scaffold::is_node_identifier(new_name) {
            return Some("Node name must be a valid identifier.".into());
        }
        if saber_core::catalog::builtin_nodes()
            .iter()
            .any(|builtin| builtin.name == new_name)
        {
            return Some(format!("'{new_name}' is reserved for a built-in node."));
        }
        let Some(meta) = self
            .active_catalog()
            .filter(|catalog| catalog.path == state.catalog_path)
            .and_then(|catalog| catalog.node_value(&state.old_name))
        else {
            return Some("The node no longer exists in this catalog.".into());
        };
        let is_graph = super::catalog_editor::node_is_graph(meta);
        if !is_graph {
            let language = super::catalog_editor::node_language(meta);
            if saber_core::scaffold::is_language_keyword(language, new_name) {
                return Some(format!(
                    "'{new_name}' is a {} keyword.",
                    if language == "rust" { "Rust" } else { "Python" }
                ));
            }
        }
        if let Some(catalog) = self
            .active_catalog()
            .filter(|catalog| catalog.path == state.catalog_path)
            && catalog
                .node_names()
                .iter()
                .any(|name| name != &state.old_name && name == new_name)
        {
            return Some(format!(
                "A node named '{new_name}' already exists in this catalog."
            ));
        }
        if let Some(project) = self.project.as_ref() {
            let conflict = project.model.nodes.iter().any(|node| {
                node.name == new_name
                    && !(node.name == state.old_name
                        && (node.catalog_path.as_deref() == Some(state.catalog_path.as_str())
                            || node.fragment_path.as_deref() == Some(state.catalog_path.as_str())))
            });
            if conflict {
                return Some(format!(
                    "Another node named '{new_name}' already exists in the project."
                ));
            }
        }
        None
    }

    pub(crate) fn submit_rename_catalog_node_modal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Modal::RenameCatalogNode(mut state)) = self.modal.take() else {
            return;
        };
        if let Some(error) = self.rename_validation_error(&state) {
            state.error = Some(error);
            self.modal = Some(Modal::RenameCatalogNode(state));
            return;
        }
        match self.apply_node_rename(&state) {
            Ok(summary) => {
                self.modal = None;
                self.status = summary;
                window.focus(&self.focus_handle, cx);
            }
            Err(error) => {
                state.error = Some(error);
                self.modal = Some(Modal::RenameCatalogNode(state));
            }
        }
        cx.notify();
    }

    fn update_clean_text_tab(&mut self, path: &str, content: &str) {
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.path == path)
            && let TabBody::Text(text) = &mut tab.body
            && text.content == text.saved_content
        {
            text.content = content.to_string();
            text.saved_content = content.to_string();
            text.cursor = text.cursor.min(text.content.len());
            text.anchor = text.anchor.min(text.content.len());
        }
    }

    fn apply_node_rename(&mut self, state: &RenameCatalogNodeState) -> Result<String, String> {
        let root = self
            .project_root()
            .ok_or_else(|| "No project open".to_string())?;
        let entries = self
            .project
            .as_ref()
            .map(|project| project.model.entries.clone())
            .unwrap_or_default();
        let old_name = state.old_name.clone();
        let new_name = state.new_name.value.trim().to_string();
        let catalog_path = state.catalog_path.clone();
        let is_fragment =
            saber_core::catalog::basename(&catalog_path) != saber_core::catalog::SABER_FILE;
        let new_fragment_path = if is_fragment {
            let directory = saber_core::catalog::parent_directory(&catalog_path);
            let file_name = format!("{new_name}.saber");
            Some(saber_core::catalog::resolve_relative(
                &directory, &file_name,
            ))
        } else {
            None
        };
        let final_catalog_path = new_fragment_path
            .clone()
            .unwrap_or_else(|| catalog_path.clone());

        // 1. Rename the key in the catalog document (preserving order).
        let doc: Value;
        {
            let Some(catalog) = self.active_catalog_mut().filter(|c| c.path == catalog_path) else {
                return Err("The catalog tab is no longer open.".into());
            };
            let current_doc = catalog.doc.clone();
            let serialized = serde_json::to_string_pretty(&current_doc)
                .map_err(|error| format!("Could not serialize catalog: {error}"))?;
            let renamed_text = saber_core::abstract_node::rename_catalog_node_entry(
                &serialized,
                &old_name,
                &new_name,
            )?;
            let mut parsed: Value = serde_json::from_str(&renamed_text)
                .map_err(|error| format!("Could not parse renamed catalog: {error}"))?;
            if state.include_script_file
                && let Some(rename) = state.references.script_file.as_ref()
            {
                let parent = saber_core::catalog::parent_directory(&rename.old_path);
                let new_base = format!(
                    "{}{}",
                    new_name,
                    if rename.old_path.ends_with(".rs") {
                        ".rs"
                    } else {
                        ".py"
                    }
                );
                let new_script_path = saber_core::catalog::resolve_relative(&parent, &new_base);
                let catalog_dir = saber_core::catalog::parent_directory(&catalog_path);
                let relative_script = if catalog_dir.is_empty() {
                    new_script_path.clone()
                } else if let Some(rest) = new_script_path.strip_prefix(&format!("{catalog_dir}/"))
                {
                    rest.to_string()
                } else {
                    new_script_path.clone()
                };
                if let Some(entry) = parsed
                    .get_mut("nodes")
                    .and_then(Value::as_object_mut)
                    .and_then(|nodes| nodes.get_mut(&new_name))
                    .and_then(Value::as_object_mut)
                {
                    entry.insert("script".into(), Value::String(relative_script));
                }
            }
            doc = parsed.clone();
            catalog.doc = parsed;
            catalog.path = final_catalog_path.clone();
            catalog.load_error = None;
            catalog.focus = None;
        }
        let catalog_content = serde_json::to_string_pretty(&doc)
            .map_err(|error| format!("Could not serialize catalog: {error}"))?
            + "\n";
        // Write catalog file (and rename fragment file if needed).
        if is_fragment && final_catalog_path != catalog_path {
            write_text_file(&root, &final_catalog_path, &catalog_content)?;
            delete_file(&root, &catalog_path)?;
            for tab in &mut self.tabs {
                if tab.path == catalog_path {
                    tab.path = final_catalog_path.clone();
                }
            }
        } else {
            write_text_file(&root, &catalog_path, &catalog_content)?;
        }
        if let Some(catalog) = self.active_catalog_mut() {
            catalog.saved_doc = Some(doc.clone());
            catalog.raw.content = catalog_content.clone();
            catalog.raw.saved_content = catalog_content.clone();
            catalog.raw.cursor = catalog.raw.content.len();
            catalog.raw.anchor = catalog.raw.cursor;
            catalog.revalidate(&entries);
        }

        let mut updated_count = 0usize;
        // 2. Sibling .tests key.
        if state.include_tests
            && let Some(tests_path) = state.references.tests_path.as_ref()
        {
            let raw = read_text_file(&root, tests_path)?;
            if let Some(updated) = rename_tests_node_key(&raw, &old_name, &new_name)? {
                write_text_file(&root, tests_path, &updated)?;
                self.update_clean_text_tab(tests_path, &updated);
                updated_count += 1;
            }
        }
        // 3. Script function declaration.
        if state.include_script_function
            && let Some(script_ref) = state.references.script_function.as_ref()
        {
            let raw = read_text_file(&root, &script_ref.path)?;
            if let Some((updated, _)) =
                rename_script_function(&raw, &script_ref.language, &old_name, &new_name)?
            {
                write_text_file(&root, &script_ref.path, &updated)?;
                self.update_clean_text_tab(&script_ref.path, &updated);
                updated_count += 1;
            }
        }
        // 4. Optional script file rename.
        if state.include_script_file
            && let Some(rename) = state.references.script_file.as_ref()
        {
            let parent = saber_core::catalog::parent_directory(&rename.old_path);
            let new_base = format!(
                "{}{}",
                new_name,
                if rename.old_path.ends_with(".rs") {
                    ".rs"
                } else {
                    ".py"
                }
            );
            let new_path = saber_core::catalog::resolve_relative(&parent, &new_base);
            if new_path != rename.old_path {
                rename_file(&root, &rename.old_path, &new_path)?;
                for tab in &mut self.tabs {
                    if tab.path == rename.old_path {
                        tab.path = new_path.clone();
                    }
                }
                updated_count += 1;
            }
        }
        // 5. Graph titles on disk.
        if state.include_graphs {
            for graph_ref in &state.references.graph_refs {
                if let Ok(raw) = read_text_file(&root, &graph_ref.path)
                    && let Some((updated, count)) =
                        rename_excalidraw_node_title(&raw, &old_name, &new_name)?
                    && count > 0
                    && updated != raw
                {
                    write_text_file(&root, &graph_ref.path, &updated)?;
                    updated_count += 1;
                }
            }
            // Update open graph tabs in memory as well.
            for tab in &mut self.tabs {
                if let TabBody::Graph(graph) = &mut tab.body {
                    updated_count += rename_graph_titles(graph, &old_name, &new_name);
                }
            }
        }

        if let Err(error) = self.reload_project_model_only() {
            return Err(format!("Renamed node but project rescan failed: {error}"));
        }
        if let Some(catalog) = self.active_catalog_mut() {
            catalog.path = final_catalog_path.clone();
            catalog.revalidate(&entries);
        }
        self.refresh_open_graph_definitions();
        let _ = json!({});
        Ok(format!(
            "Renamed '{old_name}' to '{new_name}' and updated {updated_count} reference(s)"
        ))
    }

    pub(crate) fn render_rename_catalog_modal(
        &self,
        state: &RenameCatalogNodeState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let validation = self
            .rename_validation_error(state)
            .or_else(|| state.error.clone());
        let new_name = state.new_name.value.trim();
        let mut rows: Vec<AnyElement> = Vec::new();
        rows.push(
            div()
                .text_size(px(11.0))
                .text_color(rgb(MUTED))
                .child(format!(
                    "{}  ·  catalog key {}",
                    state.catalog_path, state.old_name
                ))
                .into_any_element(),
        );
        rows.push(self.render_modal_field_hinted("New node name", &state.new_name, true));

        let mut changes = div()
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .relative()
            .child(chamfer_surface(
                Some(rgb(PANEL_ALT)),
                Some((1.0, rgb(BORDER))),
                4.0,
            ))
            .child(
                div()
                    .text_size(px(10.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(MUTED))
                    .child("REFERENCES TO UPDATE"),
            );
        changes = changes.child(
            div()
                .text_size(px(10.5))
                .text_color(rgb(TEXT))
                .child(format!(
                    "• Catalog key in {} (required)",
                    state.catalog_path
                )),
        );
        if let Some(fragment) = state.references.fragment_path.as_ref() {
            let target = if new_name.is_empty() {
                "<new_name>.saber".to_string()
            } else {
                format!(
                    "{}.saber",
                    saber_core::catalog::resolve_relative(
                        &saber_core::catalog::parent_directory(fragment),
                        new_name
                    )
                    .rsplit('/')
                    .next()
                    .unwrap_or(new_name)
                )
            };
            changes = changes.child(div().text_size(px(10.5)).text_color(rgb(TEXT)).child(
                format!("• Fragment file {} → {} (required)", fragment, target),
            ));
        }
        if let Some(tests_path) = state.references.tests_path.as_ref() {
            let include = state.include_tests;
            changes = changes.child(rename_checkbox(
                "rename-include-tests".into(),
                format!("Update .tests key in {tests_path}"),
                include,
                cx,
                move |app, cx| {
                    if let Some(Modal::RenameCatalogNode(state)) = app.modal.as_mut() {
                        state.include_tests = !state.include_tests;
                    }
                    cx.notify();
                },
            ));
        }
        if !state.references.graph_refs.is_empty() {
            let include = state.include_graphs;
            changes = changes.child(rename_checkbox(
                "rename-include-graphs".into(),
                format!(
                    "Update graph node title(s) in {} file(s)",
                    state.references.graph_refs.len()
                ),
                include,
                cx,
                move |app, cx| {
                    if let Some(Modal::RenameCatalogNode(state)) = app.modal.as_mut() {
                        state.include_graphs = !state.include_graphs;
                    }
                    cx.notify();
                },
            ));
            for graph_ref in &state.references.graph_refs {
                changes = changes.child(
                    div()
                        .pl_3()
                        .text_size(px(10.0))
                        .text_color(rgb(MUTED))
                        .child(format!(
                            "{}  ({} node{})",
                            graph_ref.path,
                            graph_ref.count,
                            if graph_ref.count == 1 { "" } else { "s" }
                        )),
                );
            }
        }
        if let Some(script_ref) = state.references.script_function.as_ref() {
            let include = state.include_script_function;
            changes = changes.child(rename_checkbox(
                "rename-include-script-function".into(),
                format!("Rename function in {}:{}", script_ref.path, script_ref.line),
                include,
                cx,
                move |app, cx| {
                    if let Some(Modal::RenameCatalogNode(state)) = app.modal.as_mut() {
                        state.include_script_function = !state.include_script_function;
                    }
                    cx.notify();
                },
            ));
            changes = changes.child(
                div()
                    .pl_3()
                    .font_family(code_font_family())
                    .text_size(px(10.0))
                    .text_color(rgb(0xc4ccda))
                    .child(script_ref.line_text.trim().to_string()),
            );
        }
        if let Some(script_file) = state.references.script_file.as_ref() {
            let include = state.include_script_file;
            let extension = if script_file.old_path.ends_with(".rs") {
                ".rs"
            } else {
                ".py"
            };
            let new_path = if new_name.is_empty() {
                format!("<new_name>{extension}")
            } else {
                let parent = saber_core::catalog::parent_directory(&script_file.old_path);
                saber_core::catalog::resolve_relative(&parent, &format!("{new_name}{extension}"))
            };
            changes = changes.child(rename_checkbox(
                "rename-include-script-file".into(),
                format!(
                    "Also rename script file {} → {} (optional)",
                    script_file.old_path, new_path
                ),
                include,
                cx,
                move |app, cx| {
                    if let Some(Modal::RenameCatalogNode(state)) = app.modal.as_mut() {
                        state.include_script_file = !state.include_script_file;
                    }
                    cx.notify();
                },
            ));
        }
        if state.references.tests_path.is_none()
            && state.references.graph_refs.is_empty()
            && state.references.script_function.is_none()
        {
            changes = changes.child(
                div()
                    .text_size(px(10.0))
                    .text_color(rgb(MUTED))
                    .child("No other references were found."),
            );
        }
        for warning in &state.references.warnings {
            changes = changes.child(
                div()
                    .text_size(px(10.0))
                    .text_color(rgb(WARNING))
                    .child(warning.clone()),
            );
        }
        rows.push(changes.into_any_element());
        if let Some(error) = validation {
            rows.push(
                div()
                    .text_size(px(10.5))
                    .text_color(rgb(ERROR))
                    .child(error)
                    .into_any_element(),
            );
        }
        rows.push(
            div()
                .flex()
                .justify_end()
                .gap_2()
                .child(self.secondary_button("Cancel", cx, |app, window, cx| {
                    app.modal = None;
                    window.focus(&app.focus_handle, cx);
                    cx.notify();
                }))
                .child(
                    self.primary_button("Rename & Update", cx, |app, window, cx| {
                        app.submit_rename_catalog_node_modal(window, cx);
                    }),
                )
                .into_any_element(),
        );

        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_size(px(14.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(TEXT))
                    .child(format!("Rename Node '{}'", state.old_name)),
            )
            .child(self.render_modal_filter_row(cx))
            .children(rows)
            .into_any_element()
    }
}

fn rename_checkbox<F>(
    id: String,
    label: String,
    checked: bool,
    cx: &mut Context<SaberApp>,
    f: F,
) -> AnyElement
where
    F: Fn(&mut SaberApp, &mut Context<SaberApp>) + 'static,
{
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_1()
        .cursor_pointer()
        .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
            cx.stop_propagation();
            f(app, cx);
        }))
        .child(
            div()
                .text_size(px(12.0))
                .text_color(rgb(if checked { ACCENT } else { MUTED }))
                .child(if checked { "☑" } else { "☐" }),
        )
        .child(div().text_size(px(10.5)).text_color(rgb(TEXT)).child(label))
        .into_any_element()
}

// Keep these maps ordered for callers that need to patch rename JSON directly.
#[allow(dead_code)]
fn rename_map_key(map: &Map<String, Value>, old: &str, new: &str) -> Map<String, Value> {
    let mut next = Map::new();
    for (key, value) in map {
        if key == old {
            next.insert(new.to_string(), value.clone());
        } else {
            next.insert(key.clone(), value.clone());
        }
    }
    next
}
