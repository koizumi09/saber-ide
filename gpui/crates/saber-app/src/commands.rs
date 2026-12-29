use super::*;

impl SaberApp {
    pub(crate) fn reset_settings_fields_from_config(&mut self) {
        let connection = self.config.opencode_connection();
        self.settings_executable = TextField::new(
            connection
                .executable
                .unwrap_or_else(|| "opencode".to_string()),
        );
        self.settings_server_url = TextField::new(connection.server_url.unwrap_or_default());
        self.settings_password = TextField::new(connection.password.unwrap_or_default());
        self.settings_focus = SettingsField::Executable;
        self.settings_section = SettingsSection::Appearance;
        self.font_picker = None;
        self.font_picker_scroll = ScrollHandle::new();
        self.font_scale_dragging = false;
        self.settings_scroll = ScrollHandle::new();
        self.recording_binding = None;
        self.binding_error = None;
        self.settings_testing = false;
        self.settings_status = None;
    }

    pub(crate) fn open_settings_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reset_settings_fields_from_config();
        self.available_fonts = cx.text_system().all_font_names();
        self.modal = Some(Modal::Settings);
        self.menu_open = false;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    #[cfg(test)]
    pub(crate) fn open_settings_modal_test(&mut self) {
        self.reset_settings_fields_from_config();
        self.modal = Some(Modal::Settings);
    }

    pub(crate) fn current_font_family(&self, target: FontTarget) -> &str {
        match target {
            FontTarget::Ui => self.config.ui_font.as_str(),
            FontTarget::Code => self.config.code_font.as_str(),
        }
    }

    pub(crate) fn font_picker_choices(&self) -> Vec<FontChoice> {
        let Some(picker) = self.font_picker.as_ref() else {
            return Vec::new();
        };
        font_choices(
            &self.available_fonts,
            picker.target,
            self.current_font_family(picker.target),
            &picker.query.value,
        )
    }

    pub(crate) fn open_font_picker(&mut self, target: FontTarget, cx: &mut Context<Self>) {
        let current = self.current_font_family(target).to_string();
        let choices = font_choices(&self.available_fonts, target, &current, "");
        let highlighted = choices
            .iter()
            .position(|choice| choice.value == current)
            .unwrap_or(0);
        self.font_picker = Some(FontPickerState {
            target,
            query: TextField::new(""),
            highlighted,
        });
        self.font_picker_scroll = ScrollHandle::new();
        self.font_picker_scroll.scroll_to_item(highlighted);
        cx.notify();
    }

    pub(crate) fn close_font_picker(&mut self, cx: &mut Context<Self>) {
        if self.font_picker.take().is_some() {
            cx.notify();
        }
    }

    pub(crate) fn toggle_font_picker(&mut self, target: FontTarget, cx: &mut Context<Self>) {
        if self
            .font_picker
            .as_ref()
            .is_some_and(|picker| picker.target == target)
        {
            self.close_font_picker(cx);
        } else {
            self.open_font_picker(target, cx);
        }
    }

    pub(crate) fn set_font_family(
        &mut self,
        target: FontTarget,
        family: &str,
        cx: &mut Context<Self>,
    ) {
        let family = normalize_font_family(family);
        match target {
            FontTarget::Ui => self.config.ui_font = family.clone(),
            FontTarget::Code => self.config.code_font = family.clone(),
        }
        set_active_fonts(&self.config.ui_font, &self.config.code_font);
        self.font_picker = None;
        self.save_config_best_effort();
        let label = match target {
            FontTarget::Ui => "UI font",
            FontTarget::Code => "Code font",
        };
        self.status = if family.is_empty() {
            format!("{label}: {}", target.default_label())
        } else {
            format!("{label}: {family}")
        };
        cx.notify();
    }

    pub(crate) fn reset_font_families(&mut self, cx: &mut Context<Self>) {
        self.config.ui_font.clear();
        self.config.code_font.clear();
        self.config.font_scale = 1.0;
        set_active_fonts(&self.config.ui_font, &self.config.code_font);
        set_active_font_scale(self.config.font_scale);
        self.font_picker = None;
        self.font_picker_scroll = ScrollHandle::new();
        self.font_scale_dragging = false;
        self.save_config_best_effort();
        self.status = "Fonts and text size reset to defaults".into();
        cx.notify();
    }

    fn apply_font_scale(&mut self, scale: f32, save: bool, cx: &mut Context<Self>) {
        let normalized = normalize_font_scale(scale);
        let changed = (self.config.font_scale - normalized).abs() > 1e-6;
        if changed {
            self.config.font_scale = normalized;
            set_active_font_scale(normalized);
            self.status = format!("Text size: {:.0}%", normalized * 100.0);
            if save {
                self.save_config_best_effort();
            }
            cx.notify();
        }
    }

    pub(crate) fn set_font_scale(&mut self, scale: f32, cx: &mut Context<Self>) {
        self.apply_font_scale(scale, true, cx);
    }

    pub(crate) fn preview_font_scale(&mut self, scale: f32, cx: &mut Context<Self>) {
        self.apply_font_scale(scale, false, cx);
    }

    pub(crate) fn begin_font_scale_drag(&mut self, position_x: f32, cx: &mut Context<Self>) {
        self.font_scale_dragging = true;
        self.update_font_scale_from_pointer(position_x, cx);
    }

    pub(crate) fn update_font_scale_from_pointer(
        &mut self,
        position_x: f32,
        cx: &mut Context<Self>,
    ) {
        let (origin_x, width) = self.font_scale_track.get();
        if width <= 0.0 {
            return;
        }
        let fraction = ((position_x - origin_x) / width).clamp(0.0, 1.0);
        let scale = MIN_FONT_SCALE + fraction * (MAX_FONT_SCALE - MIN_FONT_SCALE);
        self.preview_font_scale(scale, cx);
    }

    pub(crate) fn finish_font_scale_drag(&mut self, cx: &mut Context<Self>) {
        if self.font_scale_dragging {
            self.font_scale_dragging = false;
            self.save_config_best_effort();
            self.status = format!("Text size: {:.0}%", self.config.font_scale * 100.0);
            cx.notify();
        }
    }

    pub(crate) fn adjust_font_scale_steps(&mut self, steps: i32, cx: &mut Context<Self>) {
        let scale = self.config.font_scale + steps as f32 * FONT_SCALE_STEP;
        self.set_font_scale(scale, cx);
    }

    pub(crate) fn set_theme(&mut self, theme_id: &str, cx: &mut Context<Self>) {
        self.config.theme = normalize_theme_id(theme_id).to_string();
        set_active_theme(
            &self.config.theme,
            normalize_theme_mode(&self.config.theme_mode),
        );
        self.save_config_best_effort();
        self.status = format!(
            "Theme: {} ({})",
            THEME_OPTIONS
                .iter()
                .find(|option| option.id == self.config.theme)
                .map(|option| option.label)
                .unwrap_or("Saber"),
            normalize_theme_mode(&self.config.theme_mode).label()
        );
        cx.notify();
    }

    pub(crate) fn set_theme_mode(&mut self, mode: ThemeMode, cx: &mut Context<Self>) {
        self.config.theme_mode = mode.as_str().to_string();
        set_active_theme(&self.config.theme, mode);
        self.save_config_best_effort();
        self.status = format!("Color mode: {}", mode.label());
        cx.notify();
    }

    pub(crate) fn start_binding_recording(&mut self, action_id: String, cx: &mut Context<Self>) {
        self.recording_binding = Some(action_id);
        self.binding_error = None;
        cx.notify();
    }

    pub(crate) fn restore_default_keybindings(&mut self, cx: &mut Context<Self>) {
        self.config.keybindings = default_keybindings().into_iter().collect();
        self.recording_binding = None;
        self.binding_error = None;
        self.save_config_best_effort();
        self.status = "Restored default keyboard shortcuts".into();
        cx.notify();
    }

    pub(crate) fn capture_keybinding(
        &mut self,
        event: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(action_id) = self.recording_binding.clone() else {
            return false;
        };
        let keystroke = &event.keystroke;
        let key_lower = keystroke.key.to_ascii_lowercase();
        if key_lower == "escape" {
            self.recording_binding = None;
            self.binding_error = None;
            cx.notify();
            return true;
        }
        if matches!(
            key_lower.as_str(),
            "control" | "shift" | "alt" | "platform" | "meta" | "function" | "super" | "cmd"
        ) {
            return true;
        }
        let key_event = KeyEvent {
            key: if keystroke.key == " " {
                "Space".into()
            } else {
                keystroke.key.clone()
            },
            ctrl: keystroke.modifiers.control || keystroke.modifiers.platform,
            alt: keystroke.modifiers.alt,
            shift: keystroke.modifiers.shift,
            meta: false,
        };
        let Some(raw_binding) = binding_from_event(&key_event) else {
            return true;
        };
        let normalized = normalize_binding(&raw_binding);
        let bindings: HashMap<String, String> = self
            .config
            .keybindings
            .iter()
            .map(|(action, binding)| (action.clone(), binding.clone()))
            .collect();
        match validate_binding(&bindings, &action_id, &normalized) {
            Some(error) => {
                self.binding_error = Some(error);
            }
            None => {
                self.config
                    .keybindings
                    .insert(action_id.clone(), normalized.clone());
                self.recording_binding = None;
                self.binding_error = None;
                self.save_config_best_effort();
                let action_label = KEYBINDING_ACTIONS
                    .iter()
                    .find(|action| action.id == action_id)
                    .map(|action| action.label)
                    .unwrap_or(action_id.as_str());
                self.status = format!("{action_label}: {normalized}");
            }
        }
        cx.notify();
        true
    }

    pub(crate) fn binding_matches(
        &self,
        action_id: &str,
        event: &KeyDownEvent,
        allow_extra_shift: bool,
    ) -> bool {
        let binding = self
            .config
            .keybindings
            .get(action_id)
            .map(String::as_str)
            .unwrap_or("");
        if binding.trim().is_empty() {
            return false;
        }
        let keystroke = &event.keystroke;
        let key_event = KeyEvent {
            key: if keystroke.key == " " {
                "Space".into()
            } else {
                keystroke.key.clone()
            },
            ctrl: keystroke.modifiers.control || keystroke.modifiers.platform,
            alt: keystroke.modifiers.alt,
            shift: keystroke.modifiers.shift,
            meta: false,
        };
        event_matches_binding(&key_event, binding, allow_extra_shift)
    }

    pub(crate) fn save_opencode_settings(&mut self, cx: &mut Context<Self>) {
        let executable = self.settings_executable.value.trim().to_string();
        let executable = if executable.is_empty() {
            "opencode".to_string()
        } else {
            executable
        };
        let server_url = self.settings_server_url.value.trim().to_string();
        let password = self.settings_password.value.clone();
        self.config
            .set_opencode_connection(&executable, &server_url, &password);
        self.save_config_best_effort();
        let saved = self.config.opencode_connection();
        self.settings_executable =
            TextField::new(saved.executable.unwrap_or_else(|| "opencode".to_string()));
        self.settings_server_url = TextField::new(saved.server_url.unwrap_or_default());
        self.settings_password = TextField::new(saved.password.unwrap_or_default());
        self.settings_status = Some((true, "OpenCode connection saved".into()));
        self.status = "Saved OpenCode connection".into();
        cx.notify();
    }

    pub(crate) fn clear_opencode_settings(&mut self, cx: &mut Context<Self>) {
        self.config.clear_opencode_connection();
        self.save_config_best_effort();
        self.reset_settings_fields_from_config();
        self.settings_status = Some((true, "OpenCode connection cleared".into()));
        self.status = "Cleared OpenCode connection".into();
        cx.notify();
    }

    pub(crate) fn test_opencode_connection_from_settings(&mut self, cx: &mut Context<Self>) {
        if self.settings_testing {
            return;
        }
        let executable = self.settings_executable.value.trim().to_string();
        let connection = OpenCodeConnection {
            executable: Some(if executable.is_empty() {
                "opencode".to_string()
            } else {
                executable
            }),
            server_url: Some(self.settings_server_url.value.trim().to_string()),
            password: Some(self.settings_password.value.clone()),
        };
        self.settings_testing = true;
        self.settings_status = None;
        self.status = "Testing OpenCode connection…".into();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { saber_host::opencode::test_connection(&connection) })
                .await;
            this.update(cx, |app, cx| {
                app.settings_testing = false;
                match result {
                    Ok(status) if status.ok => {
                        let version = status.version.unwrap_or_default();
                        let server = status.server_url.unwrap_or_default();
                        let mut message = "Connected to OpenCode".to_string();
                        if !version.is_empty() {
                            message.push_str(&format!(" {version}"));
                        }
                        if !server.is_empty() {
                            message.push_str(&format!(" · {server}"));
                        }
                        app.settings_status = Some((true, message.clone()));
                        app.status = message;
                    }
                    Ok(status) => {
                        let message = status
                            .message
                            .unwrap_or_else(|| "Connection test failed".into());
                        app.settings_status = Some((false, message.clone()));
                        app.status = format!("OpenCode connection failed: {message}");
                    }
                    Err(error) => {
                        app.settings_status = Some((false, error.clone()));
                        app.status = format!("OpenCode connection failed: {error}");
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn open_agent_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.project_root().is_none() {
            self.status = "Open a project before starting an agent session".into();
            cx.notify();
            return;
        }
        let Some(graph) = self.active_graph() else {
            self.status = "Open a graph before starting an agent session".into();
            cx.notify();
            return;
        };
        let graph_path = graph.path.clone();
        let node = graph
            .selected_node
            .as_deref()
            .and_then(|id| graph.graph.node(id));
        let (title, editable, protected) = agent_defaults_for_graph(&graph_path, node);
        self.modal = Some(Modal::AgentSession {
            title: TextField::new(title.clone()),
            prompt: TextField::new(""),
            editable_paths: TextField::new(editable.join(", ")),
            protected_paths: TextField::new(protected.join(", ")),
            focus: AgentField::Prompt,
            autonomous: false,
            target_title: title,
            error: None,
        });
        self.menu_open = false;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(crate) fn wait_agent_session(&mut self, session_id: String, cx: &mut Context<Self>) {
        let Some(index) = self
            .agent_sessions
            .iter()
            .position(|session| session.session_id == session_id)
        else {
            return;
        };
        if matches!(self.agent_sessions[index].state, AgentSessionState::Waiting) {
            return;
        }
        let connection = self.agent_sessions[index].connection.clone();
        self.agent_sessions[index].state = AgentSessionState::Waiting;
        self.agent_sessions[index].message = None;
        self.status = format!("Waiting for OpenCode session {session_id}…");
        cx.notify();
        cx.spawn(async move |this, cx| {
            let wait_session_id = session_id.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    saber_host::opencode::wait_for_session(&connection, &wait_session_id)
                })
                .await;
            this.update(cx, |app, cx| {
                if let Some(index) = app
                    .agent_sessions
                    .iter()
                    .position(|session| session.session_id == session_id)
                {
                    match result {
                        Ok(wait) => {
                            app.agent_sessions[index].state = if wait.ok {
                                AgentSessionState::Succeeded
                            } else {
                                AgentSessionState::Failed
                            };
                            app.agent_sessions[index].outcome = wait.outcome;
                            app.agent_sessions[index].message = wait.message.clone();
                            let succeeded = wait.ok;
                            app.status = if succeeded {
                                format!("OpenCode session {session_id} succeeded")
                            } else {
                                format!(
                                    "OpenCode session {session_id} failed: {}",
                                    wait.message.unwrap_or_default()
                                )
                            };
                            if succeeded {
                                app.sync_all_script_contracts_from_disk(cx);
                            }
                        }
                        Err(error) => {
                            app.agent_sessions[index].state = AgentSessionState::Failed;
                            app.agent_sessions[index].message = Some(error.clone());
                            app.status = format!("OpenCode wait failed: {error}");
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn ensure_selected_docstring(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.project_root() else {
            return;
        };
        let Some(graph) = self.active_graph() else {
            return;
        };
        let Some(node) = graph
            .selected_node
            .as_deref()
            .and_then(|id| graph.graph.node(id))
        else {
            return;
        };
        let Some(definition) = node.definition.as_ref() else {
            return;
        };
        let Some(key) = docstring_key(definition) else {
            return;
        };
        if graph.docstrings.contains_key(&key) {
            return;
        }
        let language = definition.language.clone().unwrap_or_default();
        let function_name = definition.name.clone();
        let script = definition.script.clone().unwrap_or_default();
        if let Some(graph) = self.active_graph_mut() {
            graph
                .docstrings
                .insert(key.clone(), DocstringState::Loading);
        }
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    if language == "rust" {
                        rust_node_docstring(&root, &script, &function_name)
                    } else {
                        python_node_docstring(&root, &script, &function_name)
                    }
                })
                .await;
            this.update(cx, |app, cx| {
                let state = DocstringState::Loaded(result.ok().flatten());
                for tab in &mut app.tabs {
                    if let TabBody::Graph(graph) = &mut tab.body
                        && let Some(entry) = graph.docstrings.get_mut(&key)
                    {
                        *entry = state.clone();
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn start_node_tests(&mut self, node_id: &str, cx: &mut Context<Self>) {
        let Some(root) = self.project_root() else {
            self.status = "Open a project before running tests".into();
            cx.notify();
            return;
        };
        let Some((key, node_name)) = self.active_graph().and_then(|graph| {
            let node = graph.graph.node(node_id)?;
            let definition = node.definition.as_ref()?;
            if !can_run_node_tests(definition) {
                return None;
            }
            Some((node_test_key(definition)?, definition.name.clone()))
        }) else {
            self.status = "Select a node before running tests".into();
            cx.notify();
            return;
        };
        if matches!(
            self.node_test_runs.get(&key),
            Some(NodeTestRunState::Running)
        ) {
            return;
        }
        self.node_test_runs
            .insert(key.clone(), NodeTestRunState::Running);
        self.status = format!("Running tests for {node_name}…");
        cx.notify();
        cx.spawn(async move |this, cx| {
            let run_name = node_name.clone();
            let result = cx
                .background_executor()
                .spawn(async move { run_node_tests(&root, &[run_name], Some(30)) })
                .await;
            this.update(cx, |app, cx| {
                let (ok, lines) = format_node_tests_result(result.clone());
                app.node_test_runs
                    .insert(key.clone(), NodeTestRunState::Done(result));
                app.status = if ok {
                    format!("Node tests passed for {node_name}")
                } else {
                    format!("Node tests failed for {node_name}")
                };
                app.modal = Some(Modal::Output {
                    title: format!("Node tests · {node_name}"),
                    ok,
                    lines,
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn add_test_case_for_node(&mut self, node_id: &str, cx: &mut Context<Self>) {
        let Some(root) = self.project_root() else {
            return;
        };
        let Some(definition) = self.active_graph().and_then(|graph| {
            graph
                .graph
                .node(node_id)
                .and_then(|node| node.definition.clone())
                .filter(can_run_node_tests)
        }) else {
            return;
        };
        let Some(catalog_path) = definition.catalog_path.clone() else {
            self.status = "This node has no sibling catalog file".into();
            cx.notify();
            return;
        };
        let tests_path = tests_path_for_catalog(&catalog_path);
        let existing = read_text_file(&root, &tests_path).ok();
        let existing_cases = self
            .project
            .as_ref()
            .and_then(|project| find_test_suite(&project.model, &definition))
            .map(|suite| suite.cases.clone())
            .unwrap_or_default();
        let mut cases = existing_cases;
        cases.push(default_test_case(&definition, cases.len()));
        match update_tests_json(existing.as_deref(), &definition.name, &cases) {
            Ok(content) => {
                if let Err(error) = write_text_file(&root, &tests_path, &content) {
                    self.status = format!("Could not save {tests_path}: {error}");
                } else if let Err(error) = self.reload_project_model_only() {
                    self.status = format!("Saved {tests_path}, but rescan failed: {error}");
                } else {
                    self.status =
                        format!("Added test case to {tests_path} for {}", definition.name);
                }
            }
            Err(error) => self.status = format!("Could not update tests: {error}"),
        }
        cx.notify();
    }

    pub(crate) fn delete_test_case_for_node(
        &mut self,
        node_id: &str,
        index: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.project_root() else {
            return;
        };
        let Some(definition) = self.active_graph().and_then(|graph| {
            graph
                .graph
                .node(node_id)
                .and_then(|node| node.definition.clone())
        }) else {
            return;
        };
        let Some(catalog_path) = definition.catalog_path.clone() else {
            return;
        };
        let tests_path = tests_path_for_catalog(&catalog_path);
        let existing = read_text_file(&root, &tests_path).ok();
        let mut cases = self
            .project
            .as_ref()
            .and_then(|project| find_test_suite(&project.model, &definition))
            .map(|suite| suite.cases.clone())
            .unwrap_or_default();
        if index >= cases.len() {
            return;
        }
        cases.remove(index);
        match update_tests_json(existing.as_deref(), &definition.name, &cases) {
            Ok(content) => {
                if let Err(error) = write_text_file(&root, &tests_path, &content) {
                    self.status = format!("Could not save {tests_path}: {error}");
                } else if let Err(error) = self.reload_project_model_only() {
                    self.status = format!("Saved {tests_path}, but rescan failed: {error}");
                } else {
                    self.status = format!("Removed test case from {tests_path}");
                }
            }
            Err(error) => self.status = format!("Could not update tests: {error}"),
        }
        cx.notify();
    }

    pub(crate) fn open_tests_for_node(&mut self, node_id: &str, cx: &mut Context<Self>) {
        let Some(root) = self.project_root() else {
            return;
        };
        let Some(definition) = self.active_graph().and_then(|graph| {
            graph
                .graph
                .node(node_id)
                .and_then(|node| node.definition.clone())
        }) else {
            return;
        };
        let Some(catalog_path) = definition.catalog_path.clone() else {
            self.status = "This node has no sibling catalog file".into();
            cx.notify();
            return;
        };
        let tests_path = tests_path_for_catalog(&catalog_path);
        if read_text_file(&root, &tests_path).is_err() {
            let content = match update_tests_json(None, &definition.name, &[]) {
                Ok(content) => content,
                Err(error) => {
                    self.status = format!("Could not create {tests_path}: {error}");
                    cx.notify();
                    return;
                }
            };
            if let Err(error) = write_text_file(&root, &tests_path, &content) {
                self.status = format!("Could not create {tests_path}: {error}");
                cx.notify();
                return;
            }
            let _ = self.reload_project_model_only();
        }
        self.open_file(&tests_path, cx);
    }

    fn prompt_for_directory<F>(&mut self, title: &'static str, cx: &mut Context<Self>, on_result: F)
    where
        F: FnOnce(&mut Self, Result<Option<String>, String>, &mut Context<Self>) + Send + 'static,
    {
        cx.spawn(async move |this, cx| {
            let options = PathPromptOptions {
                files: false,
                directories: true,
                multiple: false,
                prompt: Some(title.into()),
            };
            let receiver = cx.update(|cx| cx.prompt_for_paths(options));
            let result = match receiver.await {
                Ok(Ok(Some(paths))) => Ok(paths
                    .into_iter()
                    .next()
                    .map(|path| path.to_string_lossy().to_string())),
                Ok(Ok(None)) => Ok(None),
                Ok(Err(error)) => Err(format!("Folder picker failed: {error}")),
                Err(_) => Err("Folder picker closed unexpectedly".into()),
            };
            this.update(cx, |app, cx| {
                on_result(app, result, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn browse_open_project(&mut self, cx: &mut Context<Self>) {
        self.prompt_for_directory("Open Project", cx, |app, result, cx| match result {
            Ok(Some(path)) => app.request_open_project(path, cx),
            Ok(None) => {}
            Err(error) => {
                if let Some(Modal::OpenProject {
                    error: modal_error, ..
                }) = &mut app.modal
                {
                    *modal_error = Some(error);
                } else {
                    app.status = error;
                }
            }
        });
    }

    pub(crate) fn set_new_project_parent_location(&mut self, path: String, cx: &mut Context<Self>) {
        if let Some(Modal::NewProject {
            parent,
            focus_name,
            error,
            ..
        }) = &mut self.modal
        {
            *parent = TextField::new(path);
            *focus_name = true;
            *error = None;
        }
        cx.notify();
    }

    pub(crate) fn browse_new_project_parent(&mut self, cx: &mut Context<Self>) {
        self.prompt_for_directory("Select Parent Folder", cx, |app, result, cx| match result {
            Ok(Some(path)) => app.set_new_project_parent_location(path, cx),
            Ok(None) => {}
            Err(error) => {
                if let Some(Modal::NewProject {
                    error: modal_error, ..
                }) = &mut app.modal
                {
                    *modal_error = Some(error);
                } else {
                    app.status = error;
                }
            }
        });
    }

    fn relative_project_directory(&self, selected: &str) -> Result<String, String> {
        let root = self
            .project_root()
            .ok_or_else(|| "No project open".to_string())?;
        let root = std::fs::canonicalize(&root)
            .map_err(|error| format!("Cannot resolve project root '{root}': {error}"))?;
        let selected = std::fs::canonicalize(selected)
            .map_err(|error| format!("Cannot resolve folder '{selected}': {error}"))?;
        let relative = selected.strip_prefix(&root).map_err(|_| {
            format!(
                "Choose a folder inside the current project ({}).",
                root.display()
            )
        })?;
        let parts: Vec<String> = relative
            .components()
            .map(|component| component.as_os_str().to_string_lossy().to_string())
            .collect();
        Ok(parts.join("/"))
    }

    pub(crate) fn select_modal_directory(
        &mut self,
        target: DirectoryPickerTarget,
        directory_path: String,
        cx: &mut Context<Self>,
    ) {
        match (target, &mut self.modal) {
            (
                DirectoryPickerTarget::NewGraph,
                Some(Modal::NewGraph {
                    directory, error, ..
                }),
            ) => {
                *directory = TextField::new(directory_path);
                *error = None;
            }
            (
                DirectoryPickerTarget::NewTextFile,
                Some(Modal::NewTextFile {
                    directory, error, ..
                }),
            ) => {
                *directory = TextField::new(directory_path);
                *error = None;
            }
            _ => {}
        }
        cx.notify();
    }

    fn prompt_for_project_directory(
        &mut self,
        title: &'static str,
        target: DirectoryPickerTarget,
        cx: &mut Context<Self>,
    ) {
        self.prompt_for_directory(title, cx, move |app, result, cx| match result {
            Ok(Some(path)) => match app.relative_project_directory(&path) {
                Ok(relative) => app.select_modal_directory(target, relative, cx),
                Err(error) => match (target, &mut app.modal) {
                    (
                        DirectoryPickerTarget::NewGraph,
                        Some(Modal::NewGraph {
                            error: modal_error, ..
                        }),
                    )
                    | (
                        DirectoryPickerTarget::NewTextFile,
                        Some(Modal::NewTextFile {
                            error: modal_error, ..
                        }),
                    ) => *modal_error = Some(error),
                    _ => app.status = error,
                },
            },
            Ok(None) => {}
            Err(error) => match (target, &mut app.modal) {
                (
                    DirectoryPickerTarget::NewGraph,
                    Some(Modal::NewGraph {
                        error: modal_error, ..
                    }),
                )
                | (
                    DirectoryPickerTarget::NewTextFile,
                    Some(Modal::NewTextFile {
                        error: modal_error, ..
                    }),
                ) => *modal_error = Some(error),
                _ => app.status = error,
            },
        });
    }

    pub(crate) fn browse_new_graph_directory(&mut self, cx: &mut Context<Self>) {
        self.prompt_for_project_directory(
            "Select Graph Folder",
            DirectoryPickerTarget::NewGraph,
            cx,
        );
    }

    pub(crate) fn browse_new_text_file_directory(&mut self, cx: &mut Context<Self>) {
        self.prompt_for_project_directory(
            "Select File Folder",
            DirectoryPickerTarget::NewTextFile,
            cx,
        );
    }

    pub(crate) fn open_new_graph_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let directory = self
            .project
            .as_ref()
            .map(|project| project.selected_directory.clone())
            .unwrap_or_default();
        self.modal = Some(Modal::NewGraph {
            name: TextField::new(""),
            file_name: TextField::new(""),
            directory: TextField::new(directory),
            focus: 0,
            file_name_touched: false,
            error: None,
        });
        self.menu_open = false;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(crate) fn open_new_text_file_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let directory = self
            .project
            .as_ref()
            .map(|project| project.selected_directory.clone())
            .unwrap_or_default();
        self.modal = Some(Modal::NewTextFile {
            file_name: TextField::new(""),
            directory: TextField::new(directory),
            focus: 0,
            error: None,
        });
        self.menu_open = false;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(crate) fn open_new_script_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let directory = self
            .project
            .as_ref()
            .map(|project| project.selected_directory.clone())
            .unwrap_or_default();
        self.open_new_script_modal_in(directory, None, window, cx);
    }

    pub(crate) fn open_new_script_modal_in(
        &mut self,
        directory: String,
        insert_world: Option<Vec2>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_new_node_modal_in(directory, insert_world, window, cx);
    }

    pub(crate) fn open_sidebar_file_context_menu(
        &mut self,
        path: String,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        self.open_sidebar_context_menu_at(
            path,
            event.position.x.as_f32(),
            event.position.y.as_f32(),
            window,
            cx,
        );
    }

    pub(crate) fn open_sidebar_context_menu_at(
        &mut self,
        path: String,
        screen_x: f32,
        screen_y: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let viewport = window.viewport_size();
        let menu_width = 180.0f32;
        let menu_height = 68.0f32;
        let x = screen_x.clamp(4.0, (viewport.width.as_f32() - menu_width - 4.0).max(4.0));
        let y = screen_y.clamp(4.0, (viewport.height.as_f32() - menu_height - 4.0).max(4.0));
        self.context_menu = None;
        self.canvas_context_menu = None;
        self.nodes_context_menu = None;
        self.sidebar_file_menu = None;
        self.sidebar_context_menu = Some(SidebarContextMenu { path, x, y });
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(crate) fn sidebar_context_menu_rename(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = self.sidebar_context_menu.take() else {
            return;
        };
        self.open_rename_file_modal(&menu.path, window, cx);
    }

    pub(crate) fn sidebar_context_menu_delete(&mut self, cx: &mut Context<Self>) {
        let Some(menu) = self.sidebar_context_menu.take() else {
            return;
        };
        self.request_delete_file(&menu.path, cx);
    }

    pub(crate) fn open_rename_file_modal(
        &mut self,
        path: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.modal = Some(Modal::RenameFile {
            path: path.to_string(),
            name: TextField::new(basename(path)),
            error: None,
        });
        self.sidebar_file_menu = None;
        self.sidebar_context_menu = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(crate) fn request_delete_file(&mut self, path: &str, cx: &mut Context<Self>) {
        if self
            .tabs
            .iter()
            .any(|tab| tab.path == path && tab.is_dirty())
        {
            self.status =
                format!("Cannot delete '{path}': save or discard its unsaved changes first");
            self.sidebar_file_menu = None;
            cx.notify();
            return;
        }
        self.sidebar_file_menu = None;
        self.sidebar_context_menu = None;
        self.modal = Some(Modal::Confirm {
            message: format!("Delete '{path}'? This cannot be undone."),
            action: PendingAction::DeleteFile(path.to_string()),
        });
        cx.notify();
    }

    pub(crate) fn delete_file_now(&mut self, path: &str, cx: &mut Context<Self>) {
        let Some(root) = self.project_root() else {
            return;
        };
        match delete_file(&root, path) {
            Ok(()) => {
                while self.tabs.iter().any(|tab| tab.path == path) {
                    self.close_tab_now(path);
                }
                self.sidebar_file_menu = None;
                self.modal = None;
                match self.reload_project_model_only() {
                    Ok(()) => self.status = format!("Deleted {path}"),
                    Err(error) => {
                        self.status = format!("Deleted {path}, but project rescan failed: {error}")
                    }
                }
            }
            Err(error) => {
                self.modal = None;
                self.status = format!("Could not delete {path}: {error}");
            }
        }
        cx.notify();
    }

    pub(crate) fn rename_file_to(&mut self, path: &str, new_name: &str) -> Result<String, String> {
        let Some(root) = self.project_root() else {
            return Err("No project open".into());
        };
        let validation = {
            let Some(project) = self.project.as_ref() else {
                return Err("No project open".into());
            };
            validate_rename_file(&project.model, path, new_name)
        };
        if !validation.valid {
            return Err(validation.errors.join("\n"));
        }
        let new_path = renamed_relative_path(path, new_name);
        rename_file(&root, path, &new_path)?;
        for tab in &mut self.tabs {
            if tab.path == path {
                tab.path = new_path.clone();
                if let TabBody::Graph(graph) = &mut tab.body {
                    graph.path = new_path.clone();
                }
            }
        }
        self.sidebar_file_menu = None;
        if let Err(error) = self.reload_project_model_only() {
            return Err(format!("Renamed to {new_path}, but rescan failed: {error}"));
        }
        self.status = format!("Renamed {path} to {new_path}");
        Ok(new_path)
    }

    pub(crate) fn open_open_project_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let initial = self
            .project_root()
            .or_else(|| std::env::var("HOME").ok())
            .unwrap_or_default();
        self.modal = Some(Modal::OpenProject {
            path: TextField::new(initial),
            error: None,
        });
        self.menu_open = false;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(crate) fn open_new_project_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let parent = self
            .project_root()
            .and_then(|root| {
                std::path::Path::new(&root)
                    .parent()
                    .map(|parent| parent.to_string_lossy().to_string())
            })
            .or_else(|| std::env::var("HOME").ok())
            .unwrap_or_default();
        self.modal = Some(Modal::NewProject {
            parent: TextField::new(parent),
            name: TextField::new(""),
            focus_name: true,
            error: None,
        });
        self.menu_open = false;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }
}
