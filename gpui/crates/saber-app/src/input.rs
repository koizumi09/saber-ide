use super::*;

impl SaberApp {
    fn handle_inline_edit_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let keystroke = &event.keystroke;
        let key = keystroke.key.to_ascii_lowercase();
        let ctrl = keystroke.modifiers.control || keystroke.modifiers.platform;
        let alt = keystroke.modifiers.alt;

        let editing_title = self
            .active_graph()
            .is_some_and(|graph| graph.node_title_edit.is_some());
        if editing_title {
            if key == "escape" {
                self.finish_node_title_edit(false, cx);
                return true;
            }
            if key == "enter" || key == "tab" {
                self.finish_node_title_edit(true, cx);
                return true;
            }
            let printable = keystroke
                .key_char
                .as_deref()
                .is_some_and(|text| !text.is_empty())
                && !ctrl
                && !alt;
            let navigation = matches!(
                key.as_str(),
                "backspace" | "delete" | "left" | "right" | "home" | "end"
            );
            if let Some(graph) = self.active_graph_mut()
                && let Some(edit) = graph.node_title_edit.as_mut()
            {
                if edit.replace_on_type && (printable || navigation) {
                    edit.field = TextField::new("");
                    edit.replace_on_type = false;
                    if printable && let Some(text) = keystroke.key_char.as_deref() {
                        edit.field.insert(text);
                    }
                } else if printable || navigation {
                    apply_text_field_key(
                        &mut edit.field,
                        &key,
                        keystroke.key_char.as_deref(),
                        ctrl,
                        alt,
                    );
                }
            }
            cx.notify();
            return true;
        }

        let editing_comment = self
            .active_graph()
            .is_some_and(|graph| graph.editing_comment.is_some());
        if editing_comment {
            let area_comment = self
                .active_graph()
                .and_then(|graph| {
                    let edit = graph.editing_comment.as_ref()?;
                    graph
                        .graph
                        .comments
                        .iter()
                        .find(|comment| comment.id == edit.id)
                })
                .is_some_and(|comment| comment.kind == "area");
            let finish =
                key == "escape" || (ctrl && key == "enter") || (key == "enter" && area_comment);
            if finish {
                self.finish_comment_edit(cx);
                return true;
            }
            let mut changed = false;
            if let Some(graph) = self.active_graph_mut()
                && let Some(edit) = graph.editing_comment.as_mut()
            {
                let field_before = edit.field.value.clone();
                let sidebar_modified = match key.as_str() {
                    "backspace" => {
                        edit.field.backspace();
                        true
                    }
                    "delete" => {
                        edit.field.delete();
                        true
                    }
                    "left" => {
                        edit.field.left();
                        false
                    }
                    "right" => {
                        edit.field.right();
                        false
                    }
                    "home" => {
                        edit.field.home();
                        false
                    }
                    "end" => {
                        edit.field.end();
                        false
                    }
                    "enter" => {
                        edit.field.insert("\n");
                        true
                    }
                    _ => {
                        if let Some(text) = keystroke.key_char.as_deref() {
                            if !ctrl && !alt && !text.is_empty() {
                                edit.field.insert(text);
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        }
                    }
                };
                if sidebar_modified || edit.field.value != field_before {
                    let value = edit.field.value.clone();
                    if let Some(comment) = graph
                        .graph
                        .comments
                        .iter_mut()
                        .find(|comment| comment.id == edit.id)
                        && comment.text != value
                    {
                        comment.text = value;
                        changed = true;
                    }
                }
            }
            if changed {
                self.status = "Editing comment".into();
            }
            cx.notify();
            return true;
        }

        let editing_property = self
            .active_graph()
            .is_some_and(|graph| graph.property_edit.is_some());
        if !editing_property {
            return false;
        }
        if key == "escape" || key == "enter" || key == "tab" {
            self.finish_property_edit();
            self.status = "Finished editing".into();
            cx.notify();
            return true;
        }
        let mut edited = None;
        if let Some(graph) = self.active_graph_mut()
            && let Some(edit) = graph.property_edit.as_mut()
        {
            let before = edit.field.value.clone();
            let mut modified = true;
            match key.as_str() {
                "backspace" => edit.field.backspace(),
                "delete" => edit.field.delete(),
                "left" => {
                    edit.field.left();
                    modified = false;
                }
                "right" => {
                    edit.field.right();
                    modified = false;
                }
                "home" => {
                    edit.field.home();
                    modified = false;
                }
                "end" => {
                    edit.field.end();
                    modified = false;
                }
                _ => {
                    if let Some(text) = keystroke.key_char.as_deref() {
                        if !ctrl && !alt && !text.is_empty() {
                            edit.field.insert(text);
                        } else {
                            modified = false;
                        }
                    } else {
                        modified = false;
                    }
                }
            }
            if modified || edit.field.value != before {
                edited = Some((
                    edit.node_id.clone(),
                    edit.target.clone(),
                    edit.field.value.clone(),
                ));
            }
        }
        if let Some((node_id, target, value)) = edited {
            let applied = {
                let Some(graph) = self.active_graph_mut() else {
                    return true;
                };
                let Some(node) = graph.graph.node_mut(&node_id) else {
                    return true;
                };
                match &target {
                    PropertyTarget::LiteralValue => update_literal_value(node, &value),
                    PropertyTarget::EventName => set_event_name(node, &value),
                    PropertyTarget::StartPinName(pin_id)
                    | PropertyTarget::ReturnPinName(pin_id)
                    | PropertyTarget::BreakPinLabel(pin_id) => set_pin_label(node, pin_id, &value),
                    PropertyTarget::StartPinType(pin_id)
                    | PropertyTarget::ReturnPinType(pin_id) => set_pin_type(node, pin_id, &value),
                }
            };
            let mut pins_changed = false;
            if applied
                && matches!(target, PropertyTarget::EventName)
                && let Some(graph) = self.active_graph_mut()
            {
                let event_info = graph.graph.node(&node_id).and_then(|node| {
                    let has_signal = node
                        .signal_id
                        .as_deref()
                        .is_some_and(|id| !id.trim().is_empty());
                    (!has_signal)
                        .then(|| node.event_name.as_deref().unwrap_or("").trim().to_string())
                });
                if let Some(event_name) = event_info {
                    let signal = if event_name.is_empty() {
                        None
                    } else {
                        graph
                            .signals
                            .iter()
                            .find(|signal| signal.name == event_name)
                            .cloned()
                    };
                    pins_changed = sync_event_node_pins(graph, &node_id, signal.as_ref());
                }
            }
            if applied || pins_changed {
                let coalesce = format!("property:{node_id}:{target:?}");
                self.commit_active_graph(Some(&coalesce));
                self.status = format!("Updated {target:?}");
            }
            cx.notify();
        }
        true
    }

    fn handle_font_picker_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let key = keystroke.key.to_ascii_lowercase();
        let ctrl = keystroke.modifiers.control || keystroke.modifiers.platform;
        let alt = keystroke.modifiers.alt;
        let Some(target) = self.font_picker.as_ref().map(|picker| picker.target) else {
            return;
        };
        match key.as_str() {
            "escape" => {
                self.font_picker = None;
                cx.notify();
                return;
            }
            "enter" => {
                let choices = self.font_picker_choices();
                let highlighted = self
                    .font_picker
                    .as_ref()
                    .map(|picker| picker.highlighted)
                    .unwrap_or(0);
                if let Some(choice) = choices.get(highlighted.min(choices.len().saturating_sub(1)))
                {
                    let value = choice.value.clone();
                    self.set_font_family(target, &value, cx);
                }
                return;
            }
            "arrowdown" | "down" | "arrowup" | "up" => {
                let len = self.font_picker_choices().len();
                if len > 0 {
                    let current = self
                        .font_picker
                        .as_ref()
                        .map(|picker| picker.highlighted)
                        .unwrap_or(0);
                    let next = if matches!(key.as_str(), "arrowdown" | "down") {
                        (current + 1) % len
                    } else {
                        (current + len - 1) % len
                    };
                    if let Some(picker) = self.font_picker.as_mut() {
                        picker.highlighted = next;
                    }
                    self.font_picker_scroll.scroll_to_item(next);
                }
                cx.notify();
                return;
            }
            "tab" => {
                self.font_picker = None;
                cx.notify();
                return;
            }
            _ => {}
        }
        let changed = self.font_picker.as_mut().is_some_and(|picker| {
            apply_text_field_key(
                &mut picker.query,
                &key,
                keystroke.key_char.as_deref(),
                ctrl,
                alt,
            )
        });
        if changed {
            if let Some(picker) = self.font_picker.as_mut() {
                picker.highlighted = 0;
            }
            self.font_picker_scroll.set_offset(point(px(0.0), px(0.0)));
            let len = self.font_picker_choices().len();
            if len > 0 {
                self.font_picker_scroll.scroll_to_item(0);
            }
        }
        cx.notify();
    }

    pub(crate) fn on_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keystroke = &event.keystroke;
        let key = keystroke.key.to_ascii_lowercase();
        let ctrl = keystroke.modifiers.control || keystroke.modifiers.platform;
        let alt = keystroke.modifiers.alt;

        if self.handle_hint_key(event, window, cx) {
            cx.stop_propagation();
            return;
        }

        if self.modal.is_none()
            && self.section_palette.is_none()
            && !self.menu_open
            && self.context_menu.is_none()
            && self.canvas_context_menu.is_none()
            && self.sidebar_context_menu.is_none()
            && self.nodes_context_menu.is_none()
            && self.sidebar_file_menu.is_none()
            && let Some(surface) = self.active_section_filter_surface()
            && self.handle_section_filter_key(surface, event, window, cx)
        {
            cx.stop_propagation();
            return;
        }

        if self.modal.is_some() {
            if matches!(self.modal, Some(Modal::Settings)) && self.font_picker.is_some() {
                self.handle_font_picker_key(event, cx);
                cx.stop_propagation();
                return;
            }
            if matches!(self.modal, Some(Modal::Settings)) && self.recording_binding.is_some() {
                self.capture_keybinding(event, cx);
                cx.stop_propagation();
                return;
            }
            let mut close_modal = false;
            let mut cancel_language_switch = false;
            let mut submit_modal = false;
            let mut save_settings = false;
            let new_node_submitting = self.new_node_submitting;
            let edit_contract_submitting = self.edit_contract_submitting;
            let node_search_count = match &self.modal {
                Some(Modal::NodeSearch { mode, query, .. }) => match mode {
                    SearchMode::Insert => self.palette_definitions(&query.value).len() + 1,
                    SearchMode::Select => self.palette_select_nodes(&query.value).len(),
                },
                _ => 0,
            };
            let intrinsic_picker_count = match &self.modal {
                Some(Modal::IntrinsicPicker(state)) => self
                    .loaded_builtins()
                    .map(|catalog| catalog.search(&state.query.value).len())
                    .unwrap_or(0),
                _ => 0,
            };
            match self.modal.as_mut().unwrap() {
                Modal::Confirm { .. } => {
                    if key == "escape" {
                        close_modal = true;
                    }
                }
                Modal::Settings => {
                    let opencode_section = self.settings_section == SettingsSection::OpenCode;
                    let fonts_section = self.settings_section == SettingsSection::Fonts;
                    match key.as_str() {
                        "escape" => close_modal = true,
                        "left" if fonts_section => self.adjust_font_scale_steps(-1, cx),
                        "right" if fonts_section => self.adjust_font_scale_steps(1, cx),
                        "home" if fonts_section => self.set_font_scale(MIN_FONT_SCALE, cx),
                        "end" if fonts_section => self.set_font_scale(MAX_FONT_SCALE, cx),
                        "enter" if opencode_section => save_settings = true,
                        "tab" if opencode_section => {
                            self.settings_focus =
                                match (self.settings_focus, keystroke.modifiers.shift) {
                                    (SettingsField::Executable, true) => SettingsField::Password,
                                    (SettingsField::Executable, false) => SettingsField::ServerUrl,
                                    (SettingsField::ServerUrl, true) => SettingsField::Executable,
                                    (SettingsField::ServerUrl, false) => SettingsField::Password,
                                    (SettingsField::Password, true) => SettingsField::ServerUrl,
                                    (SettingsField::Password, false) => SettingsField::Executable,
                                };
                        }
                        _ if opencode_section => {
                            let field = match self.settings_focus {
                                SettingsField::Executable => &mut self.settings_executable,
                                SettingsField::ServerUrl => &mut self.settings_server_url,
                                SettingsField::Password => &mut self.settings_password,
                            };
                            apply_text_field_key(
                                field,
                                &key,
                                keystroke.key_char.as_deref(),
                                ctrl,
                                alt,
                            );
                        }
                        _ => {}
                    }
                }
                Modal::AgentSession {
                    title,
                    prompt,
                    editable_paths,
                    protected_paths,
                    focus,
                    ..
                } => match key.as_str() {
                    "escape" => close_modal = true,
                    "enter" => submit_modal = true,
                    "tab" => {
                        *focus = match (*focus, keystroke.modifiers.shift) {
                            (AgentField::Title, true) => AgentField::Protected,
                            (AgentField::Title, false) => AgentField::Prompt,
                            (AgentField::Prompt, true) => AgentField::Title,
                            (AgentField::Prompt, false) => AgentField::Editable,
                            (AgentField::Editable, true) => AgentField::Prompt,
                            (AgentField::Editable, false) => AgentField::Protected,
                            (AgentField::Protected, true) => AgentField::Editable,
                            (AgentField::Protected, false) => AgentField::Title,
                        };
                    }
                    _ => {
                        let field = match *focus {
                            AgentField::Title => title,
                            AgentField::Prompt => prompt,
                            AgentField::Editable => editable_paths,
                            AgentField::Protected => protected_paths,
                        };
                        apply_text_field_key(field, &key, keystroke.key_char.as_deref(), ctrl, alt);
                    }
                },
                Modal::Sessions => {
                    if key == "escape" || key == "enter" {
                        close_modal = true;
                    }
                }
                Modal::Output { .. } | Modal::OpenInExcalidraw { .. } => {
                    if key == "escape" || key == "enter" {
                        close_modal = true;
                    }
                }
                Modal::OpenProject { path, .. } => match key.as_str() {
                    "escape" => close_modal = true,
                    "enter" => submit_modal = true,
                    "backspace" => path.backspace(),
                    "delete" => path.delete(),
                    "left" => path.left(),
                    "right" => path.right(),
                    "home" => path.home(),
                    "end" => path.end(),
                    _ => {
                        if let Some(text) = keystroke.key_char.as_deref()
                            && !ctrl
                            && !alt
                            && !text.is_empty()
                        {
                            path.insert(text);
                        }
                    }
                },
                Modal::NewProject {
                    parent,
                    name,
                    focus_name,
                    ..
                } => match key.as_str() {
                    "escape" => close_modal = true,
                    "enter" => submit_modal = true,
                    "tab" => {
                        *focus_name = !*focus_name;
                    }
                    "backspace" => {
                        if *focus_name {
                            name.backspace()
                        } else {
                            parent.backspace()
                        }
                    }
                    "delete" => {
                        if *focus_name {
                            name.delete()
                        } else {
                            parent.delete()
                        }
                    }
                    "left" => {
                        if *focus_name {
                            name.left()
                        } else {
                            parent.left()
                        }
                    }
                    "right" => {
                        if *focus_name {
                            name.right()
                        } else {
                            parent.right()
                        }
                    }
                    "home" => {
                        if *focus_name {
                            name.home()
                        } else {
                            parent.home()
                        }
                    }
                    "end" => {
                        if *focus_name {
                            name.end()
                        } else {
                            parent.end()
                        }
                    }
                    _ => {
                        if let Some(text) = keystroke.key_char.as_deref()
                            && !ctrl
                            && !alt
                            && !text.is_empty()
                        {
                            if *focus_name {
                                name.insert(text)
                            } else {
                                parent.insert(text)
                            }
                        }
                    }
                },
                Modal::NewGraph {
                    name,
                    file_name,
                    directory,
                    focus,
                    file_name_touched,
                    ..
                } => match key.as_str() {
                    "escape" => close_modal = true,
                    "enter" => submit_modal = true,
                    "tab" => {
                        *focus = (*focus + 1) % 3;
                    }
                    _ => {
                        let changed = match *focus {
                            0 => apply_text_field_key(
                                name,
                                &key,
                                keystroke.key_char.as_deref(),
                                ctrl,
                                alt,
                            ),
                            1 => {
                                let changed = apply_text_field_key(
                                    file_name,
                                    &key,
                                    keystroke.key_char.as_deref(),
                                    ctrl,
                                    alt,
                                );
                                if changed {
                                    *file_name_touched = true;
                                }
                                changed
                            }
                            _ => apply_text_field_key(
                                directory,
                                &key,
                                keystroke.key_char.as_deref(),
                                ctrl,
                                alt,
                            ),
                        };
                        if *focus == 0 && !*file_name_touched && changed {
                            *file_name = TextField::new(default_file_name_for_graph(&name.value));
                        }
                    }
                },
                Modal::NewTextFile {
                    file_name,
                    directory,
                    focus,
                    ..
                } => match key.as_str() {
                    "escape" => close_modal = true,
                    "enter" => submit_modal = true,
                    "tab" => {
                        *focus = (*focus + 1) % 2;
                    }
                    _ => {
                        let field = if *focus == 0 { file_name } else { directory };
                        apply_text_field_key(field, &key, keystroke.key_char.as_deref(), ctrl, alt);
                    }
                },
                Modal::NewNode(state) => match key.as_str() {
                    "escape" => {
                        if !new_node_submitting {
                            close_modal = true;
                        }
                    }
                    "enter" if state.focus == NewNodeFocus::Prompt && !ctrl => {
                        state.apply_text_key("enter", None, false, false);
                    }
                    "enter" => {
                        if !new_node_submitting {
                            submit_modal = true;
                        }
                    }
                    "tab" => {
                        if !new_node_submitting {
                            state.cycle_focus(keystroke.modifiers.shift);
                        }
                    }
                    _ => {
                        if !new_node_submitting {
                            state.apply_text_key(&key, keystroke.key_char.as_deref(), ctrl, alt);
                        }
                    }
                },
                Modal::EditAbstract(state) => match key.as_str() {
                    "escape" => close_modal = true,
                    "enter" => submit_modal = true,
                    "tab" => state.cycle_focus(keystroke.modifiers.shift),
                    _ => {
                        state.apply_text_key(&key, keystroke.key_char.as_deref(), ctrl, alt);
                    }
                },
                Modal::ConfirmAbstractRegenerate(_) => match key.as_str() {
                    "escape" => close_modal = true,
                    "enter" => submit_modal = true,
                    _ => {}
                },
                Modal::ConfirmLanguageSwitch(_) => match key.as_str() {
                    "escape" => cancel_language_switch = true,
                    "enter" => submit_modal = true,
                    _ => {}
                },
                Modal::Signal(state) => match key.as_str() {
                    "escape" => close_modal = true,
                    "enter" => submit_modal = true,
                    "tab" => state.cycle_focus(keystroke.modifiers.shift),
                    _ => {
                        state.apply_text_key(&key, keystroke.key_char.as_deref(), ctrl, alt);
                    }
                },
                Modal::RenameCatalogNode(state) => match key.as_str() {
                    "escape" => close_modal = true,
                    "enter" => submit_modal = true,
                    _ => {
                        apply_text_field_key(
                            &mut state.new_name,
                            &key,
                            keystroke.key_char.as_deref(),
                            ctrl,
                            alt,
                        );
                        state.error = None;
                    }
                },
                Modal::NewVariable(state) => match key.as_str() {
                    "escape" => {
                        if state.type_picker_open {
                            state.type_picker_open = false;
                        } else {
                            close_modal = true;
                        }
                    }
                    "enter" => submit_modal = true,
                    "tab" => state.cycle_focus(keystroke.modifiers.shift),
                    "up" | "arrowup"
                        if !state.kind_queue
                            && state.category == VariableCategory::General
                            && state.focus == VariableField::Type =>
                    {
                        state.cycle_general_type(-1);
                    }
                    "down" | "arrowdown"
                        if !state.kind_queue
                            && state.category == VariableCategory::General
                            && state.focus == VariableField::Type =>
                    {
                        state.cycle_general_type(1);
                    }
                    "space"
                        if !state.kind_queue
                            && state.category == VariableCategory::General
                            && state.focus == VariableField::Type =>
                    {
                        state.type_picker_open = !state.type_picker_open;
                    }
                    _ => {
                        state.apply_text_key(&key, keystroke.key_char.as_deref(), ctrl, alt);
                    }
                },
                Modal::EditContract(state) => match key.as_str() {
                    "escape" => {
                        if !edit_contract_submitting {
                            close_modal = true;
                        }
                    }
                    "enter"
                        if state.focus == EditContractFocus::Prompt
                            && !ctrl
                            && !edit_contract_submitting =>
                    {
                        state.apply_text_key("enter", None, false, false);
                    }
                    "enter" => {
                        if !edit_contract_submitting {
                            submit_modal = true;
                        }
                    }
                    "tab" => {
                        if !edit_contract_submitting {
                            state.cycle_focus(keystroke.modifiers.shift);
                        }
                    }
                    _ => {
                        if !edit_contract_submitting {
                            state.apply_text_key(&key, keystroke.key_char.as_deref(), ctrl, alt);
                        }
                    }
                },
                Modal::UseGraphNode(state) => match key.as_str() {
                    "escape" => close_modal = true,
                    "enter" => submit_modal = true,
                    "tab" => state.cycle_focus(keystroke.modifiers.shift),
                    _ => {
                        state.apply_text_key(&key, keystroke.key_char.as_deref(), ctrl, alt);
                    }
                },
                Modal::RenameFile { name, .. } => match key.as_str() {
                    "escape" => close_modal = true,
                    "enter" => submit_modal = true,
                    _ => {
                        apply_text_field_key(name, &key, keystroke.key_char.as_deref(), ctrl, alt);
                    }
                },
                Modal::NodeSearch {
                    query, selected, ..
                } => match key.as_str() {
                    "escape" => close_modal = true,
                    "enter" => submit_modal = true,
                    "arrowdown" | "down" => {
                        if node_search_count > 0 {
                            *selected = (*selected + 1) % node_search_count;
                        }
                    }
                    "arrowup" | "up" => {
                        if node_search_count > 0 {
                            *selected = (*selected + node_search_count - 1) % node_search_count;
                        }
                    }
                    "backspace" => {
                        query.backspace();
                        *selected = 0;
                    }
                    "delete" => {
                        query.delete();
                        *selected = 0;
                    }
                    "left" => query.left(),
                    "right" => query.right(),
                    "home" => query.home(),
                    "end" => query.end(),
                    _ => {
                        if let Some(text) = keystroke.key_char.as_deref()
                            && !ctrl
                            && !alt
                            && !text.is_empty()
                        {
                            query.insert(text);
                            *selected = 0;
                        }
                    }
                },
                Modal::IntrinsicPicker(state) => match key.as_str() {
                    "escape" => close_modal = true,
                    "enter" => submit_modal = true,
                    "arrowdown" | "down" => {
                        state.move_selection(intrinsic_picker_count, 1);
                        state.error = None;
                    }
                    "arrowup" | "up" => {
                        state.move_selection(intrinsic_picker_count, -1);
                        state.error = None;
                    }
                    "pagedown" | "page-down" => {
                        state.page_selection(intrinsic_picker_count, true);
                        state.error = None;
                    }
                    "pageup" | "page-up" => {
                        state.page_selection(intrinsic_picker_count, false);
                        state.error = None;
                    }
                    "home" => {
                        state.selected = 0;
                        state.error = None;
                    }
                    "end" => {
                        state.end_selection(intrinsic_picker_count);
                        state.error = None;
                    }
                    _ => {
                        let changed = apply_text_field_key(
                            &mut state.query,
                            &key,
                            keystroke.key_char.as_deref(),
                            ctrl,
                            alt,
                        );
                        if changed {
                            state.selected = 0;
                            state.error = None;
                        }
                    }
                },
            }
            if cancel_language_switch {
                self.cancel_language_switch(cx);
            } else if close_modal {
                self.modal = None;
                self.font_picker = None;
                self.recording_binding = None;
                self.binding_error = None;
                cx.notify();
            } else if save_settings {
                self.save_opencode_settings(cx);
            } else if submit_modal {
                if matches!(self.modal, Some(Modal::NodeSearch { .. })) {
                    self.submit_node_search(window, cx);
                } else {
                    self.submit_modal(window, cx);
                }
            } else {
                cx.notify();
            }
            cx.stop_propagation();
            return;
        }

        if self.handle_terminal_key(event, cx) {
            cx.stop_propagation();
            return;
        }

        if key == "escape"
            && (self.context_menu.is_some()
                || self.canvas_context_menu.is_some()
                || self.sidebar_context_menu.is_some()
                || self.nodes_context_menu.is_some()
                || self.menu_open)
        {
            let had_menu = self.menu_open;
            self.context_menu = None;
            self.canvas_context_menu = None;
            self.sidebar_context_menu = None;
            self.nodes_context_menu = None;
            self.menu_open = false;
            self.status = if had_menu {
                "Closed menu".into()
            } else {
                "Closed context menu".into()
            };
            cx.notify();
            cx.stop_propagation();
            return;
        }

        if ctrl && key == "s" {
            self.save_active_tab(cx);
            cx.stop_propagation();
            return;
        }
        if ctrl && key == "w" {
            if let Some(path) = self.active_tab().map(|tab| tab.path.clone()) {
                self.request_close_tab(&path, cx);
            }
            cx.stop_propagation();
            return;
        }
        if ctrl && key == "o" {
            self.open_open_project_modal(window, cx);
            cx.stop_propagation();
            return;
        }
        if ctrl && key == "n" {
            self.open_new_project_modal(window, cx);
            cx.stop_propagation();
            return;
        }

        if self.inspector_contract_focused
            && (self.handle_inspector_concrete_key(event, window, cx)
                || self.handle_abstract_inspector_key(event, window, cx))
        {
            cx.stop_propagation();
            return;
        }

        let text_tab = self.active_tab().is_some_and(|tab| {
            matches!(tab.body, TabBody::Text(_))
                || matches!(&tab.body, TabBody::Catalog(state) if state.mode == CatalogViewMode::Raw)
                || matches!(&tab.body, TabBody::Signals(state) if state.document.mode == CatalogViewMode::Raw)
                || matches!(&tab.body, TabBody::Tests(state) if state.document.mode == CatalogViewMode::Raw)
        });
        if text_tab {
            if self.active_text().is_some_and(|text| text.find.is_some()) {
                self.handle_text_find_key(event, cx);
            } else {
                self.handle_text_editor_key(event, cx);
            }
            cx.notify();
            cx.stop_propagation();
            return;
        }

        let catalog_tab = self
            .active_tab()
            .is_some_and(|tab| matches!(tab.body, TabBody::Catalog(_)));
        if catalog_tab {
            self.handle_catalog_key(event, cx);
            cx.stop_propagation();
            return;
        }
        let signals_tab = self
            .active_tab()
            .is_some_and(|tab| matches!(tab.body, TabBody::Signals(_)));
        if signals_tab {
            self.handle_signals_key(event, cx);
            cx.stop_propagation();
            return;
        }
        let tests_tab = self
            .active_tab()
            .is_some_and(|tab| matches!(tab.body, TabBody::Tests(_)));
        if tests_tab {
            self.handle_tests_key(event, cx);
            cx.stop_propagation();
            return;
        }

        let editing_text = self
            .active_tab()
            .is_some_and(|tab| matches!(tab.body, TabBody::Text(_)));
        let editing_inline = self.active_graph().is_some_and(|graph| {
            graph.editing_comment.is_some()
                || graph.node_title_edit.is_some()
                || graph.property_edit.is_some()
        });
        if !editing_text && !editing_inline && self.project.is_some() {
            if self.binding_matches("newGraph", event, false) {
                self.open_new_graph_modal(window, cx);
                cx.stop_propagation();
                return;
            }
            if self.binding_matches("newCatalogNode", event, false) {
                self.open_new_script_modal(window, cx);
                cx.stop_propagation();
                return;
            }
        }
        if !editing_text && self.active_graph().is_some() {
            if self.active_graph().is_some_and(|graph| {
                graph.editing_comment.is_some()
                    || graph.node_title_edit.is_some()
                    || graph.property_edit.is_some()
            }) {
                self.handle_inline_edit_key(event, cx);
                cx.stop_propagation();
                return;
            }
            if ctrl && key == "z" {
                if keystroke.modifiers.shift {
                    self.redo_active_graph(cx);
                } else {
                    self.undo_active_graph(cx);
                }
                cx.stop_propagation();
                return;
            }
            if ctrl && key == "y" {
                self.redo_active_graph(cx);
                cx.stop_propagation();
                return;
            }
            if ctrl && key == "a" {
                let ids = default_node_order(&self.active_graph().unwrap().graph);
                if let Some(graph) = self.active_graph_mut() {
                    graph.selected_nodes = ids.clone();
                    graph.selected_node = ids.first().cloned();
                    graph.selected_wire = None;
                    graph.selected_comment = None;
                }
                self.status = format!("Selected {} node(s)", ids.len());
                cx.notify();
                cx.stop_propagation();
                return;
            }
            if ctrl && key == "c" {
                self.copy_selection_to_clipboard(cx);
                cx.stop_propagation();
                return;
            }
            if ctrl && key == "x" {
                self.cut_selection(cx);
                cx.stop_propagation();
                return;
            }
            if ctrl && key == "v" {
                self.paste_from_clipboard(32.0, 32.0, cx);
                cx.stop_propagation();
                return;
            }
            if ctrl && key == "d" {
                self.duplicate_selection(cx);
                cx.stop_propagation();
                return;
            }
            if (ctrl && key == "enter") || key == "f5" {
                self.start_run(cx);
                cx.stop_propagation();
                return;
            }
            if key == "delete" || key == "backspace" {
                self.delete_selection(cx);
                cx.stop_propagation();
                return;
            }
            if key == "escape" {
                if let Some(graph) = self.active_graph_mut() {
                    graph.clear_selection();
                }
                self.drag = DragState::Idle;
                self.status = "Selection cleared".into();
                cx.notify();
                cx.stop_propagation();
                return;
            }
            if key == "tab" && !ctrl && !alt {
                if event.is_held {
                    self.select_orphan_nodes();
                } else {
                    self.cycle_graph_selection(keystroke.modifiers.shift);
                }
                cx.notify();
                cx.stop_propagation();
                return;
            }
            if self.binding_matches("insertNode", event, false) {
                self.open_node_search(SearchMode::Insert, window, cx);
                cx.stop_propagation();
                return;
            }
            if self.binding_matches("selectNodes", event, false) {
                self.open_node_search(SearchMode::Select, window, cx);
                cx.stop_propagation();
                return;
            }
            if self.binding_matches("wireSelected", event, false) {
                self.wire_selected_nodes(cx);
                cx.stop_propagation();
                return;
            }
            if self.binding_matches("addLabelComment", event, false) {
                self.add_free_comment(cx);
                cx.stop_propagation();
                return;
            }
            if self.binding_matches("addAreaComment", event, false) {
                self.add_area_comment(cx);
                cx.stop_propagation();
                return;
            }
            if self.binding_matches("firstSelected", event, false) {
                let mut center_id = None;
                if let Some(graph) = self.active_graph_mut() {
                    graph.sync_selection();
                    if let Some(id) = graph
                        .selected_nodes
                        .first()
                        .cloned()
                        .or_else(|| default_node_order(&graph.graph).first().cloned())
                    {
                        graph.select_only_node(&id);
                        center_id = Some(id);
                    }
                }
                if let Some(id) = center_id {
                    self.center_graph_node(&id);
                    self.status = format!("Selected {id}");
                }
                cx.notify();
                cx.stop_propagation();
                return;
            }
            if self.binding_matches("lastSelected", event, false) {
                let mut center_id = None;
                if let Some(graph) = self.active_graph_mut() {
                    graph.sync_selection();
                    if let Some(id) = graph
                        .selected_nodes
                        .last()
                        .cloned()
                        .or_else(|| default_node_order(&graph.graph).last().cloned())
                    {
                        graph.select_only_node(&id);
                        center_id = Some(id);
                    }
                }
                if let Some(id) = center_id {
                    self.center_graph_node(&id);
                    self.status = format!("Selected {id}");
                }
                cx.notify();
                cx.stop_propagation();
                return;
            }
            let navigation = [
                ("navigateLeft", DirectionKey::Left),
                ("navigateDown", DirectionKey::Down),
                ("navigateUp", DirectionKey::Up),
                ("navigateRight", DirectionKey::Right),
            ];
            for (action_id, direction) in navigation {
                if self.binding_matches(action_id, event, false) {
                    self.navigate_graph(direction);
                    cx.notify();
                    cx.stop_propagation();
                    return;
                }
            }
            let movement = [
                ("moveLeft", DirectionKey::Left),
                ("moveDown", DirectionKey::Down),
                ("moveUp", DirectionKey::Up),
                ("moveRight", DirectionKey::Right),
            ];
            for (action_id, direction) in movement {
                if self.binding_matches(action_id, event, true) {
                    let step = if keystroke.modifiers.shift { 1.0 } else { 10.0 };
                    let (dx, dy) = match direction {
                        DirectionKey::Left => (-step, 0.0),
                        DirectionKey::Right => (step, 0.0),
                        DirectionKey::Up => (0.0, -step),
                        DirectionKey::Down => (0.0, step),
                    };
                    self.move_selected_nodes(dx, dy);
                    cx.notify();
                    cx.stop_propagation();
                    return;
                }
            }
            return;
        }

        cx.notify();
        cx.stop_propagation();
    }
}

pub(crate) fn apply_text_field_key(
    field: &mut TextField,
    key: &str,
    key_char: Option<&str>,
    ctrl: bool,
    alt: bool,
) -> bool {
    match key {
        "backspace" => {
            field.backspace();
            true
        }
        "delete" => {
            field.delete();
            true
        }
        "left" => {
            field.left();
            false
        }
        "right" => {
            field.right();
            false
        }
        "home" => {
            field.home();
            false
        }
        "end" => {
            field.end();
            false
        }
        _ => {
            if let Some(text) = key_char
                && !ctrl
                && !alt
                && !text.is_empty()
            {
                field.insert(text);
                return true;
            }
            false
        }
    }
}
