use super::*;

impl SaberApp {
    pub(crate) fn submit_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(modal) = self.modal.take() else {
            return;
        };
        match modal {
            Modal::OpenProject { path, .. } => {
                let root = path.value.trim().to_string();
                if root.is_empty() {
                    self.modal = Some(Modal::OpenProject {
                        path,
                        error: Some("Project path is required".into()),
                    });
                    return;
                }
                if self.has_dirty_tabs() {
                    self.request_open_project(root, cx);
                } else {
                    self.do_open_project(root, cx);
                }
            }
            Modal::NewProject { parent, name, .. } => {
                let parent_value = parent.value.trim().to_string();
                let name_value = name.value.trim().to_string();
                if parent_value.is_empty() || name_value.is_empty() {
                    self.modal = Some(Modal::NewProject {
                        parent,
                        name,
                        focus_name: name_value.is_empty(),
                        error: Some("Parent location and project name are required".into()),
                    });
                    return;
                }
                match saber_host::workspace::create_project_directory(&parent_value, &name_value) {
                    Ok(created) => {
                        if self.has_dirty_tabs() {
                            self.request_open_project(created, cx);
                        } else {
                            self.do_open_project(created, cx);
                        }
                    }
                    Err(error) => {
                        self.modal = Some(Modal::NewProject {
                            parent,
                            name,
                            focus_name: true,
                            error: Some(error),
                        });
                    }
                }
            }
            Modal::NewGraph {
                name,
                file_name,
                directory,
                focus,
                file_name_touched,
                ..
            } => {
                let directory_value = directory.value.trim().to_string();
                let input = CreateGraphInput {
                    name: name.value.trim().to_string(),
                    file_name: file_name.value.trim().to_string(),
                };
                let root = match self.project_root() {
                    Some(root) => root,
                    None => {
                        self.modal = Some(Modal::NewGraph {
                            name,
                            file_name,
                            directory,
                            focus,
                            file_name_touched,
                            error: Some("No project open".into()),
                        });
                        return;
                    }
                };
                let validation = match self.project.as_ref() {
                    Some(project) => {
                        validate_new_graph_input(&project.model, &directory_value, &input)
                    }
                    None => return,
                };
                if !validation.valid {
                    self.modal = Some(Modal::NewGraph {
                        name,
                        file_name,
                        directory,
                        focus,
                        file_name_touched,
                        error: Some(validation.errors.join("\n")),
                    });
                    return;
                }
                let prepared = match self.project.as_ref() {
                    Some(project) => prepare_new_graph(&project.model, &directory_value, &input),
                    None => return,
                };
                match prepared {
                    Ok(prepared) => {
                        if let Err(error) = create_new_text_file(
                            &root,
                            &prepared.created.relative_path,
                            &prepared.content,
                        ) {
                            self.modal = Some(Modal::NewGraph {
                                name,
                                file_name,
                                directory,
                                focus,
                                file_name_touched,
                                error: Some(error),
                            });
                            return;
                        }
                        if let Err(error) = self.reload_project_model_only() {
                            self.status = format!(
                                "Created {}, but rescan failed: {error}",
                                prepared.created.relative_path
                            );
                        } else {
                            self.status = format!("Created {}", prepared.created.relative_path);
                        }
                        self.open_file(&prepared.created.relative_path, cx);
                        self.status = format!("Created {}", prepared.created.relative_path);
                    }
                    Err(error) => {
                        self.modal = Some(Modal::NewGraph {
                            name,
                            file_name,
                            directory,
                            focus,
                            file_name_touched,
                            error: Some(error),
                        });
                        return;
                    }
                }
            }
            Modal::NewTextFile {
                file_name,
                directory,
                focus,
                ..
            } => {
                let directory_value = directory.value.trim().to_string();
                let file_name_value = file_name.value.trim().to_string();
                let root = match self.project_root() {
                    Some(root) => root,
                    None => {
                        self.modal = Some(Modal::NewTextFile {
                            file_name,
                            directory,
                            focus,
                            error: Some("No project open".into()),
                        });
                        return;
                    }
                };
                let validation = match self.project.as_ref() {
                    Some(project) => {
                        validate_new_text_file(&project.model, &directory_value, &file_name_value)
                    }
                    None => return,
                };
                if !validation.valid {
                    self.modal = Some(Modal::NewTextFile {
                        file_name,
                        directory,
                        focus,
                        error: Some(validation.errors.join("\n")),
                    });
                    return;
                }
                let prepared = match self.project.as_ref() {
                    Some(project) => prepare_new_text_file(
                        &project.model,
                        &directory_value,
                        &file_name_value,
                        "",
                    ),
                    None => return,
                };
                match prepared {
                    Ok(prepared) => {
                        if let Err(error) =
                            create_new_text_file(&root, &prepared.relative_path, &prepared.content)
                        {
                            self.modal = Some(Modal::NewTextFile {
                                file_name,
                                directory,
                                focus,
                                error: Some(error),
                            });
                            return;
                        }
                        if let Err(error) = self.reload_project_model_only() {
                            self.status = format!(
                                "Created {}, but rescan failed: {error}",
                                prepared.relative_path
                            );
                        }
                        self.open_file(&prepared.relative_path, cx);
                        self.status = format!("Created {}", prepared.relative_path);
                    }
                    Err(error) => {
                        self.modal = Some(Modal::NewTextFile {
                            file_name,
                            directory,
                            focus,
                            error: Some(error),
                        });
                    }
                }
            }
            Modal::NewScript {
                name,
                directory,
                focus,
                insert_world,
                ..
            } => {
                let directory_value = directory.value.trim().to_string();
                let name_value = name.value.trim().to_string();
                let root = match self.project_root() {
                    Some(root) => root,
                    None => {
                        self.modal = Some(Modal::NewScript {
                            name,
                            directory,
                            focus,
                            error: Some("No project open".into()),
                            insert_world,
                        });
                        return;
                    }
                };
                let catalog_path = if directory_value.is_empty() {
                    ".saber".to_string()
                } else {
                    format!("{directory_value}/.saber")
                };
                let tests_path = tests_path_for_catalog(&catalog_path);
                let existing_tests = read_text_file(&root, &tests_path).ok();
                let prepared = match self.project.as_ref() {
                    Some(project) => prepare_simple_node(
                        &project.model,
                        &directory_value,
                        &name_value,
                        "python",
                        existing_tests.as_deref(),
                    ),
                    None => return,
                };
                match prepared {
                    Ok(prepared) => {
                        let mut failure: Option<String> = None;
                        if let Err(error) = create_new_text_file(
                            &root,
                            &prepared.script_path,
                            &prepared.script_content,
                        ) {
                            failure = Some(error);
                        } else if let Err(error) = create_new_text_file(
                            &root,
                            &prepared.fragment_path,
                            &prepared.fragment_content,
                        ) {
                            let _ = delete_file(&root, &prepared.script_path);
                            failure = Some(error);
                        } else {
                            let test_result = if existing_tests.is_some() {
                                write_text_file(
                                    &root,
                                    &prepared.tests_path,
                                    &prepared.tests_content,
                                )
                            } else {
                                create_new_text_file(
                                    &root,
                                    &prepared.tests_path,
                                    &prepared.tests_content,
                                )
                            };
                            if let Err(error) = test_result {
                                let _ = delete_file(&root, &prepared.fragment_path);
                                let _ = delete_file(&root, &prepared.script_path);
                                failure = Some(error);
                            }
                        }
                        if let Some(error) = failure {
                            self.modal = Some(Modal::NewScript {
                                name,
                                directory,
                                focus,
                                error: Some(error),
                                insert_world,
                            });
                            return;
                        }
                        let _ = self.reload_project_model_only();
                        let inserted = insert_world.is_some_and(|world| {
                            let definition = self
                                .project
                                .as_ref()
                                .and_then(|project| {
                                    project
                                        .model
                                        .nodes
                                        .iter()
                                        .find(|node| node.name == prepared.node_name)
                                })
                                .cloned();
                            if let Some(definition) = definition {
                                self.insert_definition_at(definition, world, cx);
                                true
                            } else {
                                false
                            }
                        });
                        self.open_file(&prepared.script_path, cx);
                        self.status = if inserted {
                            format!("Created and inserted node {}", prepared.node_name)
                        } else {
                            format!("Created node {}", prepared.node_name)
                        };
                    }
                    Err(error) => {
                        self.modal = Some(Modal::NewScript {
                            name,
                            directory,
                            focus,
                            error: Some(error),
                            insert_world,
                        });
                    }
                }
            }
            Modal::RenameFile { path, name, .. } => match self.rename_file_to(&path, &name.value) {
                Ok(_) => {
                    self.modal = None;
                }
                Err(error) => {
                    self.modal = Some(Modal::RenameFile {
                        path,
                        name,
                        error: Some(error),
                    });
                }
            },
            Modal::Confirm { action, .. } => match action {
                PendingAction::CloseTab(path) => {
                    self.close_tab_now(&path);
                    self.status = format!("Closed {path}");
                    cx.notify();
                }
                PendingAction::OpenProject(root) => self.do_open_project(root, cx),
                PendingAction::DeleteFile(path) => self.delete_file_now(&path, cx),
            },
            Modal::AgentSession {
                title,
                prompt,
                editable_paths,
                protected_paths,
                focus,
                autonomous,
                target_title,
                error: _,
            } => {
                if prompt.value.trim().is_empty() {
                    self.modal = Some(agent_modal_restore(
                        title,
                        prompt,
                        editable_paths,
                        protected_paths,
                        AgentField::Prompt,
                        autonomous,
                        target_title,
                        "Agent prompt is required".into(),
                    ));
                    return;
                }
                if self.agent_creating {
                    self.modal = Some(agent_modal_restore(
                        title,
                        prompt,
                        editable_paths,
                        protected_paths,
                        focus,
                        autonomous,
                        target_title,
                        "An agent session request is already running".into(),
                    ));
                    return;
                }
                let Some(root) = self.project_root() else {
                    self.modal = Some(agent_modal_restore(
                        title,
                        prompt,
                        editable_paths,
                        protected_paths,
                        focus,
                        autonomous,
                        target_title,
                        "Open a project before starting an agent session".into(),
                    ));
                    return;
                };
                if let Some(path) = self.active_graph().map(|graph| graph.path.clone()) {
                    let dirty = self
                        .tabs
                        .iter()
                        .any(|tab| tab.path == path && tab.is_dirty());
                    if dirty && let Err(error) = self.save_tab(&path) {
                        self.modal = Some(agent_modal_restore(
                            title,
                            prompt,
                            editable_paths,
                            protected_paths,
                            focus,
                            autonomous,
                            target_title,
                            format!("Could not save '{path}' before starting agent: {error}"),
                        ));
                        return;
                    }
                }
                let editable = split_agent_paths(&editable_paths.value);
                let protected = split_agent_paths(&protected_paths.value);
                let prompt_text = prompt.value.trim().to_string();
                let title_text = if title.value.trim().is_empty() {
                    target_title.clone()
                } else {
                    title.value.trim().to_string()
                };
                let combined_prompt = compose_agent_session_prompt(
                    &root,
                    &target_title,
                    &editable,
                    &protected,
                    &prompt_text,
                    autonomous,
                );
                let connection = self.config.opencode_connection();
                self.agent_creating = true;
                self.status = format!("Starting OpenCode session: {title_text}…");
                cx.notify();
                cx.spawn(async move |this, cx| {
                    let create_connection = connection.clone();
                    let result = cx
                        .background_executor()
                        .spawn(async move {
                            saber_host::opencode::create_session(
                                &root,
                                &create_connection,
                                &title_text,
                                &combined_prompt,
                                autonomous,
                                &editable,
                                &protected,
                            )
                        })
                        .await;
                    this.update(cx, |app, cx| {
                        app.agent_creating = false;
                        match result {
                            Ok(session) => {
                                let frontend_url = session.frontend_url.clone();
                                let session_title = session.title.clone();
                                app.agent_sessions.push(AgentSessionEntry {
                                    title: session.title,
                                    session_id: session.session_id,
                                    server_url: session.server_url,
                                    frontend_url: frontend_url.clone(),
                                    state: AgentSessionState::PromptSubmitted,
                                    outcome: None,
                                    message: None,
                                    connection,
                                });
                                app.status = format!("OpenCode session ready: {session_title}");
                                if !autonomous
                                    && let Some(url) = &frontend_url
                                    && let Err(error) =
                                        saber_host::workspace::open_external_url(url)
                                {
                                    app.status =
                                        format!("{} (could not open browser: {error})", app.status);
                                }
                            }
                            Err(error) => {
                                app.status = format!("OpenCode session failed: {error}");
                                if app.modal.is_none() {
                                    app.modal = Some(Modal::Output {
                                        title: "Start OpenCode session".into(),
                                        ok: false,
                                        lines: vec![error],
                                    });
                                }
                            }
                        }
                        cx.notify();
                    })
                    .ok();
                })
                .detach();
            }
            Modal::Sessions => {
                window.focus(&self.focus_handle, cx);
            }
            Modal::Settings | Modal::Output { .. } | Modal::NodeSearch { .. } => {
                window.focus(&self.focus_handle, cx);
            }
        }
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(crate) fn confirm_action(
        &mut self,
        action: PendingAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.modal = None;
        match action {
            PendingAction::CloseTab(path) => {
                if let Err(error) = self.save_tab(&path) {
                    self.status = format!("Save failed: {error}");
                    return;
                }
                if self
                    .tabs
                    .iter()
                    .any(|tab| tab.path == path && !tab.is_dirty())
                {
                    self.close_tab_now(&path);
                    self.status = format!("Saved and closed {path}");
                }
            }
            PendingAction::OpenProject(root) => self.do_open_project(root, cx),
            PendingAction::DeleteFile(path) => self.delete_file_now(&path, cx),
        }
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(crate) fn discard_action(
        &mut self,
        action: PendingAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.modal = None;
        match action {
            PendingAction::CloseTab(path) => {
                self.close_tab_now(&path);
                self.status = format!("Closed {path} without saving");
            }
            PendingAction::OpenProject(root) => self.do_open_project(root, cx),
            PendingAction::DeleteFile(path) => self.delete_file_now(&path, cx),
        }
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(crate) fn open_sidecar(&mut self, suffix: &str, cx: &mut Context<Self>) {
        let Some(root) = self.project_root() else {
            self.status = "Open a project first".into();
            cx.notify();
            return;
        };
        let graph_path = self
            .active_graph()
            .map(|graph| graph.path.clone())
            .or_else(|| {
                let active_path = self.active_tab().map(|tab| tab.path.as_str())?;
                for candidate_suffix in [".vars", ".signals"] {
                    if let Some(base) = active_path.strip_suffix(candidate_suffix) {
                        return Some(format!("{base}.excalidraw"));
                    }
                }
                None
            })
            .or_else(|| {
                self.tabs.iter().find_map(|tab| match &tab.body {
                    TabBody::Graph(graph) => Some(graph.path.clone()),
                    TabBody::Text(_) => None,
                })
            });
        let Some(graph_path) = graph_path else {
            self.status = "Open a graph first".into();
            cx.notify();
            return;
        };
        let path = sidecar_path(&graph_path, suffix);
        let exists = self.project.as_ref().is_some_and(|project| {
            project
                .model
                .entries
                .iter()
                .any(|entry| entry.relative_path == path)
        }) || read_text_file(&root, &path).is_ok();
        if !exists {
            let default_content = match suffix {
                ".vars" => "{\n  \"version\": 1,\n  \"variables\": []\n}\n",
                ".signals" => "{\n  \"version\": 1,\n  \"signals\": []\n}\n",
                _ => "{}\n",
            };
            if let Err(error) = write_text_file(&root, &path, default_content) {
                self.status = format!("Could not create {path}: {error}");
                cx.notify();
                return;
            }
            let _ = self.reload_project_model_only();
            self.status = format!("Created {path}");
        }
        self.open_file(&path, cx);
        cx.notify();
    }

    pub(crate) fn reload_sidecar_for_graph(
        &mut self,
        graph_path: &str,
        suffix: &str,
        raw: Option<&str>,
    ) {
        let mut sidecar_diagnostics: Vec<CanvasDiagnostic> = Vec::new();
        let mut variables: Option<Vec<saber_core::model::GraphVariableDef>> = None;
        let mut signals: Option<Vec<saber_core::model::GraphSignalDef>> = None;
        let mut vars_loaded = false;
        let mut signals_loaded = false;
        match suffix {
            ".vars" => {
                let parsed = parse_graph_vars_detailed(raw);
                sidecar_diagnostics.extend(parsed.issues.iter().map(issue_diagnostic));
                vars_loaded = parsed.loaded;
                variables = Some(parsed.variables);
            }
            ".signals" => {
                let parsed = parse_graph_signals_detailed(raw);
                sidecar_diagnostics.extend(parsed.issues.iter().map(issue_diagnostic));
                signals_loaded = parsed.loaded;
                signals = Some(parsed.signals);
            }
            _ => return,
        }
        let Some(graph) = Self::find_graph_state_mut(&mut self.tabs, graph_path) else {
            return;
        };
        let pins_changed = {
            if let Some(variables) = variables.as_ref() {
                graph.variables = variables.clone();
                graph.variables_loaded = vars_loaded;
            }
            if let Some(signals) = signals.as_ref() {
                graph.signals = signals.clone();
                graph.signals_loaded = signals_loaded;
            }
            graph.check_diagnostics.clear();
            let mut base = strip_sidecar_diagnostics(graph.base_diagnostics.clone());
            base.extend(sidecar_diagnostics);
            graph.base_diagnostics = base;
            let mut pins_changed = false;
            if let Some(variables) = variables.as_ref() {
                let node_ids: Vec<String> = graph
                    .graph
                    .nodes
                    .iter()
                    .filter(|node| node.title == "var" || node.title == "var_set")
                    .map(|node| node.id.clone())
                    .collect();
                for node_id in node_ids {
                    let pin_id = new_entity_id(&graph.graph, "pin");
                    let Some(node) = graph.graph.node_mut(&node_id) else {
                        continue;
                    };
                    let variable_name = node.variable_name.clone().unwrap_or_default();
                    let mut next_id = Some(pin_id);
                    if sync_variable_node(node, &variable_name, variables, |_| {
                        next_id.take().unwrap_or_else(|| "pin-extra".into())
                    }) {
                        pins_changed = true;
                    }
                }
            }
            if pins_changed {
                graph.sync_selection();
                let snapshot = graph.graph.clone();
                graph.history.checkpoint(snapshot, None);
                graph.dirty = graph.history.is_dirty();
            }
            pins_changed
        };
        let _ = pins_changed;
        self.reload_all_graph_diagnostics(false);
    }
}
