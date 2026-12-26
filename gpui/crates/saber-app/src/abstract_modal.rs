use super::*;
use crate::input::apply_text_field_key;
use saber_core::abstract_node::{
    AbstractContract, apply_contract_to_metadata, contract_from_definition,
    regenerate_abstract_stub_files, update_catalog_node_entry, validate_abstract_contract,
};
use saber_core::model::NodeKind;
use saber_core::scaffold::{parse_mock_text, resolve_abstract_mock, validate_mock_value};

#[derive(Clone, Debug)]
pub(crate) struct AbstractPinField {
    pub(crate) name: TextField,
    pub(crate) data_type: TextField,
    pub(crate) mock: TextField,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AbstractField {
    Comment,
    InputName(usize),
    InputType(usize),
    OutputName(usize),
    OutputType(usize),
    OutputMock(usize),
    ErrorName,
    ErrorType,
}

#[derive(Clone, Debug)]
pub(crate) struct AbstractEditState {
    pub(crate) definition: NodeDefinition,
    pub(crate) comment: TextField,
    pub(crate) exec_in: bool,
    pub(crate) exec_out: bool,
    pub(crate) inputs: Vec<AbstractPinField>,
    pub(crate) outputs: Vec<AbstractPinField>,
    pub(crate) error_enabled: bool,
    pub(crate) error_name: TextField,
    pub(crate) error_type: TextField,
    pub(crate) focus: AbstractField,
    pub(crate) error: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct ConfirmAbstractState {
    pub(crate) edit: Box<AbstractEditState>,
    pub(crate) dont_ask: bool,
}

fn mock_text(value: Option<&serde_json::Value>) -> String {
    value
        .and_then(|value| serde_json::to_string(value).ok())
        .unwrap_or_default()
}

impl AbstractEditState {
    pub(crate) fn from_definition(definition: &NodeDefinition) -> Self {
        let contract = contract_from_definition(definition);
        Self {
            definition: definition.clone(),
            comment: TextField::new(contract.comment),
            exec_in: contract.exec_in == 1,
            exec_out: contract.exec_out == 1,
            inputs: contract
                .inputs
                .into_iter()
                .map(|pin| AbstractPinField {
                    name: TextField::new(pin.name),
                    data_type: TextField::new(pin.data_type),
                    mock: TextField::new(""),
                })
                .collect(),
            outputs: contract
                .outputs
                .into_iter()
                .map(|pin| AbstractPinField {
                    name: TextField::new(pin.name),
                    data_type: TextField::new(pin.data_type),
                    mock: TextField::new(mock_text(pin.mock.as_ref())),
                })
                .collect(),
            error_enabled: contract.error_enabled,
            error_name: TextField::new(contract.error_name),
            error_type: TextField::new(contract.error_type),
            focus: AbstractField::Comment,
            error: None,
        }
    }

    pub(crate) fn build_contract(&self) -> Result<AbstractContract, String> {
        let mut outputs = Vec::with_capacity(self.outputs.len());
        for (index, pin) in self.outputs.iter().enumerate() {
            let mock = parse_mock_text(&pin.mock.value)
                .map_err(|error| format!("Output {}: {error}", index + 1))?;
            outputs.push(PinInput {
                name: pin.name.value.trim().to_string(),
                data_type: pin.data_type.value.trim().to_string(),
                mock,
            });
        }
        let inputs = self
            .inputs
            .iter()
            .map(|pin| PinInput {
                name: pin.name.value.trim().to_string(),
                data_type: pin.data_type.value.trim().to_string(),
                mock: None,
            })
            .collect();
        Ok(AbstractContract {
            comment: self.comment.value.trim().to_string(),
            exec_in: u8::from(self.exec_in),
            exec_out: u8::from(self.exec_out),
            inputs,
            outputs,
            error_enabled: self.error_enabled,
            error_name: self.error_name.value.trim().to_string(),
            error_type: self.error_type.value.trim().to_string(),
        })
    }

    pub(crate) fn validation_errors(&self) -> Vec<String> {
        let mut errors = Vec::new();
        for (index, pin) in self.outputs.iter().enumerate() {
            let prefix = format!("Output {}", index + 1);
            match parse_mock_text(&pin.mock.value) {
                Err(error) => errors.push(format!("{prefix}: {error}")),
                Ok(Some(value)) => {
                    if let Err(error) = validate_mock_value(&pin.data_type.value, &value) {
                        errors.push(format!("{prefix}: {error}"));
                    }
                }
                Ok(None) => {
                    if let Err(error) = resolve_abstract_mock(&pin.data_type.value, None) {
                        errors.push(format!("{prefix} needs a mock value: {error}"));
                    }
                }
            }
        }
        if !errors.is_empty() {
            return errors;
        }
        let Ok(contract) = self.build_contract() else {
            return errors;
        };
        validate_abstract_contract(&self.definition, &contract)
    }

    pub(crate) fn fields(&self) -> Vec<AbstractField> {
        let mut fields = vec![AbstractField::Comment];
        for index in 0..self.inputs.len() {
            fields.push(AbstractField::InputName(index));
            fields.push(AbstractField::InputType(index));
        }
        for index in 0..self.outputs.len() {
            fields.push(AbstractField::OutputName(index));
            fields.push(AbstractField::OutputType(index));
            fields.push(AbstractField::OutputMock(index));
        }
        if self.error_enabled {
            fields.push(AbstractField::ErrorName);
            fields.push(AbstractField::ErrorType);
        }
        fields
    }

    pub(crate) fn cycle_focus(&mut self, backwards: bool) {
        let fields = self.fields();
        let Some(current) = fields.iter().position(|field| *field == self.focus) else {
            self.focus = fields.first().copied().unwrap_or(AbstractField::Comment);
            return;
        };
        let next = if backwards {
            (current + fields.len() - 1) % fields.len()
        } else {
            (current + 1) % fields.len()
        };
        self.focus = fields[next];
    }

    pub(crate) fn add_pin(&mut self, outputs: bool) {
        let pin = AbstractPinField {
            name: TextField::new(""),
            data_type: TextField::new("int"),
            mock: TextField::new(""),
        };
        if outputs {
            self.outputs.push(pin);
            self.focus = AbstractField::OutputName(self.outputs.len() - 1);
        } else {
            self.inputs.push(pin);
            self.focus = AbstractField::InputName(self.inputs.len() - 1);
        }
    }

    pub(crate) fn remove_pin(&mut self, outputs: bool, index: usize) {
        if outputs && index < self.outputs.len() {
            self.outputs.remove(index);
            if let AbstractField::OutputName(i)
            | AbstractField::OutputType(i)
            | AbstractField::OutputMock(i) = self.focus
            {
                if i == index {
                    self.focus = AbstractField::Comment;
                } else if i > index {
                    self.focus = match self.focus {
                        AbstractField::OutputName(_) => AbstractField::OutputName(i - 1),
                        AbstractField::OutputType(_) => AbstractField::OutputType(i - 1),
                        other => other,
                    };
                }
            }
        } else if !outputs && index < self.inputs.len() {
            self.inputs.remove(index);
            self.focus = AbstractField::Comment;
        }
    }

    pub(crate) fn apply_text_key(
        &mut self,
        key: &str,
        key_char: Option<&str>,
        ctrl: bool,
        alt: bool,
    ) {
        match self.focus {
            AbstractField::Comment => {
                apply_text_field_key(&mut self.comment, key, key_char, ctrl, alt);
            }
            AbstractField::InputName(index) => {
                if let Some(pin) = self.inputs.get_mut(index) {
                    apply_text_field_key(&mut pin.name, key, key_char, ctrl, alt);
                }
            }
            AbstractField::InputType(index) => {
                if let Some(pin) = self.inputs.get_mut(index) {
                    apply_text_field_key(&mut pin.data_type, key, key_char, ctrl, alt);
                }
            }
            AbstractField::OutputName(index) => {
                if let Some(pin) = self.outputs.get_mut(index) {
                    apply_text_field_key(&mut pin.name, key, key_char, ctrl, alt);
                }
            }
            AbstractField::OutputType(index) => {
                if let Some(pin) = self.outputs.get_mut(index) {
                    apply_text_field_key(&mut pin.data_type, key, key_char, ctrl, alt);
                }
            }
            AbstractField::OutputMock(index) => {
                if let Some(pin) = self.outputs.get_mut(index) {
                    apply_text_field_key(&mut pin.mock, key, key_char, ctrl, alt);
                }
            }
            AbstractField::ErrorName => {
                apply_text_field_key(&mut self.error_name, key, key_char, ctrl, alt);
            }
            AbstractField::ErrorType => {
                apply_text_field_key(&mut self.error_type, key, key_char, ctrl, alt);
            }
        }
    }
}

impl SaberApp {
    fn abstract_text_field(
        &self,
        id: String,
        field: &TextField,
        focused: bool,
        placeholder: &'static str,
        target: AbstractField,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        input_box(id, &field.value, field.cursor, focused, placeholder)
            .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                if let Some(Modal::EditAbstract(state)) = app.modal.as_mut() {
                    state.focus = target;
                    cx.notify();
                }
            }))
            .into_any_element()
    }

    pub(crate) fn open_abstract_contract_modal(
        &mut self,
        node_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(definition) = self.active_graph().and_then(|graph| {
            graph
                .graph
                .node(node_id)
                .and_then(|node| node.definition.clone())
        }) else {
            self.status = "Select an abstract node first".into();
            cx.notify();
            return;
        };
        if !definition.abstract_node {
            self.status = "Only abstract nodes have editable contracts".into();
            cx.notify();
            return;
        }
        self.open_abstract_contract_modal_for_definition(&definition, window, cx);
    }

    pub(crate) fn open_abstract_contract_modal_for_definition(
        &mut self,
        definition: &NodeDefinition,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.modal = Some(Modal::EditAbstract(Box::new(
            AbstractEditState::from_definition(definition),
        )));
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(crate) fn submit_abstract_contract_modal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Modal::EditAbstract(state)) = self.modal.as_ref() else {
            return;
        };
        let errors = state.validation_errors();
        if !errors.is_empty() {
            if let Some(Modal::EditAbstract(state)) = self.modal.as_mut() {
                state.error = Some(errors.join("\n"));
            }
            cx.notify();
            return;
        }
        let edit = (**state).clone();
        if self.config.abstract_regenerate_dont_ask {
            match self.apply_abstract_contract_update(&edit, cx) {
                Ok(()) => {
                    self.modal = None;
                    self.status = format!(
                        "Updated abstract contract and regenerated stub for '{}'",
                        edit.definition.name
                    );
                    window.focus(&self.focus_handle, cx);
                }
                Err(error) => {
                    if let Some(Modal::EditAbstract(state)) = self.modal.as_mut() {
                        state.error = Some(error);
                    }
                }
            }
        } else {
            self.modal = Some(Modal::ConfirmAbstractRegenerate(Box::new(
                ConfirmAbstractState {
                    edit: Box::new(edit),
                    dont_ask: false,
                },
            )));
            window.focus(&self.focus_handle, cx);
        }
        cx.notify();
    }

    pub(crate) fn confirm_abstract_regenerate(
        &mut self,
        state: ConfirmAbstractState,
        cx: &mut Context<Self>,
    ) {
        if state.dont_ask {
            self.config.abstract_regenerate_dont_ask = true;
            self.save_config_best_effort();
        }
        match self.apply_abstract_contract_update(&state.edit, cx) {
            Ok(()) => {
                self.modal = None;
                self.status = format!(
                    "Updated abstract contract and regenerated stub for '{}'",
                    state.edit.definition.name
                );
            }
            Err(error) => {
                let mut edit = *state.edit;
                edit.error = Some(error);
                self.modal = Some(Modal::EditAbstract(Box::new(edit)));
            }
        }
        cx.notify();
    }

    pub(crate) fn cancel_abstract_regenerate(
        &mut self,
        edit: AbstractEditState,
        cx: &mut Context<Self>,
    ) {
        self.modal = Some(Modal::EditAbstract(Box::new(edit)));
        cx.notify();
    }

    fn apply_abstract_contract_update(
        &mut self,
        edit: &AbstractEditState,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let root = self
            .project_root()
            .ok_or_else(|| "No project open".to_string())?;
        let definition = &edit.definition;
        let contract = edit.build_contract()?;
        let errors = validate_abstract_contract(definition, &contract);
        if !errors.is_empty() {
            return Err(errors.join("\n"));
        }
        let catalog_path = definition
            .catalog_path
            .clone()
            .unwrap_or_else(|| catalog_path_for_directory(&definition.directory));
        let catalog_text = read_text_file(&root, &catalog_path)?;
        let parsed: serde_json::Value = serde_json::from_str(&catalog_text)
            .map_err(|error| format!("Invalid .saber JSON: {error}"))?;
        let existing = parsed
            .get("nodes")
            .and_then(|nodes| nodes.get(&definition.name))
            .ok_or_else(|| {
                format!(
                    "Node '{}' was not found in {}",
                    definition.name, catalog_path
                )
            })?;
        let metadata = apply_contract_to_metadata(existing, definition, &contract)?;
        let updated_catalog =
            update_catalog_node_entry(&catalog_text, &definition.name, &metadata)?;
        let files = regenerate_abstract_stub_files(definition, &contract)?;
        write_text_file(&root, &catalog_path, &updated_catalog)?;
        for (path, content) in &files {
            if let Err(error) = write_text_file(&root, path, content) {
                return Err(format!("Failed to regenerate {}: {error}", path));
            }
        }
        let _ = self.reload_project_model_only();
        self.refresh_open_graph_definitions();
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
        self.status = format!("Regenerated abstract stub for '{}'", definition.name);
        cx.notify();
        Ok(())
    }

    pub(crate) fn toggle_node_abstract(&mut self, node_id: &str, cx: &mut Context<Self>) {
        let Some(definition) = self.active_graph().and_then(|graph| {
            graph
                .graph
                .node(node_id)
                .and_then(|node| node.definition.clone())
        }) else {
            return;
        };
        if definition.kind == NodeKind::Builtin {
            return;
        }
        let Some(root) = self.project_root() else {
            self.status = "No project open".into();
            cx.notify();
            return;
        };
        let catalog_path = definition
            .catalog_path
            .clone()
            .unwrap_or_else(|| catalog_path_for_directory(&definition.directory));
        let result = (|| -> Result<bool, String> {
            let catalog_text = read_text_file(&root, &catalog_path)?;
            let parsed: serde_json::Value = serde_json::from_str(&catalog_text)
                .map_err(|error| format!("Invalid .saber JSON: {error}"))?;
            let existing = parsed
                .get("nodes")
                .and_then(|nodes| nodes.get(&definition.name))
                .ok_or_else(|| {
                    format!(
                        "Node '{}' was not found in {}",
                        definition.name, catalog_path
                    )
                })?;
            let next = !definition.abstract_node;
            let metadata = saber_core::abstract_node::set_abstract_flag_in_metadata(existing, next);
            let updated = update_catalog_node_entry(&catalog_text, &definition.name, &metadata)?;
            write_text_file(&root, &catalog_path, &updated)?;
            Ok(next)
        })();
        match result {
            Ok(next) => {
                let _ = self.reload_project_model_only();
                self.refresh_open_graph_definitions();
                self.status = if next {
                    format!("Marked '{}' as abstract", definition.name)
                } else {
                    format!("Cleared abstract tag from '{}'", definition.name)
                };
            }
            Err(error) => {
                self.status = format!("Could not update abstract tag: {error}");
            }
        }
        cx.notify();
    }

    pub(crate) fn abstract_file_paths(&self) -> HashSet<String> {
        let mut paths = HashSet::new();
        let Some(project) = self.project.as_ref() else {
            return paths;
        };
        for definition in &project.model.nodes {
            if !definition.abstract_node {
                continue;
            }
            if let Some(script) = &definition.script {
                paths.insert(script.clone());
            }
            if let Some(graph) = &definition.graph {
                paths.insert(graph.clone());
                let base = graph.strip_suffix(".excalidraw").unwrap_or(graph.as_str());
                for suffix in [".vars", ".signals", ".tests"] {
                    paths.insert(format!("{base}{suffix}"));
                }
            }
        }
        paths
    }

    pub(crate) fn refresh_open_graph_definitions(&mut self) {
        let Some(project) = self.project.as_ref() else {
            return;
        };
        let lookup: HashMap<String, NodeDefinition> = project
            .model
            .nodes
            .iter()
            .map(|definition| (definition.name.clone(), definition.clone()))
            .collect();
        fn refresh_state(state: &mut GraphState, lookup: &HashMap<String, NodeDefinition>) {
            for node in &mut state.graph.nodes {
                if node.kind == CanvasNodeKind::Builtin {
                    continue;
                }
                if let Some(definition) = lookup.get(&node.title).cloned() {
                    node.kind = match definition.kind {
                        NodeKind::Script => CanvasNodeKind::Script,
                        NodeKind::Graph => CanvasNodeKind::Graph,
                        NodeKind::Builtin => CanvasNodeKind::Builtin,
                    };
                    node.definition = Some(definition);
                }
            }
            for overlay in &mut state.overlays {
                refresh_state(overlay, lookup);
            }
        }
        for tab in &mut self.tabs {
            if let TabBody::Graph(graph) = &mut tab.body {
                refresh_state(graph, &lookup);
            }
        }
    }

    pub(crate) fn render_abstract_edit_modal(
        &self,
        state: &AbstractEditState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let live_errors = state.validation_errors();
        let active = state.focus;
        let mut body = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_size(px(14.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(TEXT))
                    .child(format!(
                        "Edit Abstract Contract · {}",
                        state.definition.name
                    )),
            )
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(rgb(MUTED))
                    .child(format!(
                        "{} · {}",
                        match state.definition.kind {
                            NodeKind::Graph => "graph",
                            _ => state.definition.language.as_deref().unwrap_or("script"),
                        },
                        state.definition.catalog_path.clone().unwrap_or_default()
                    )),
            );
        let comment = self.abstract_text_field(
            "abstract-comment".into(),
            &state.comment,
            active == AbstractField::Comment,
            "optional comment…",
            AbstractField::Comment,
            cx,
        );
        body = body.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(rgb(MUTED))
                        .child("Comment"),
                )
                .child(comment),
        );
        let mut exec_row = div().flex().gap_3().items_center().child(
            div()
                .text_size(px(10.5))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(MUTED))
                .child("EXEC"),
        );
        for (label, value, target) in [
            ("Exec input", state.exec_in, true),
            ("Exec output", state.exec_out, false),
        ] {
            let id = format!(
                "abstract-{}-{}",
                if target { "exec-in" } else { "exec-out" },
                value
            );
            exec_row = exec_row.child(
                div()
                    .id(id)
                    .flex()
                    .items_center()
                    .gap_1()
                    .cursor_pointer()
                    .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                        if let Some(Modal::EditAbstract(state)) = app.modal.as_mut() {
                            if target {
                                state.exec_in = !state.exec_in;
                            } else {
                                state.exec_out = !state.exec_out;
                            }
                            state.error = None;
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgb(if value { ACCENT } else { MUTED }))
                            .child(if value { "☑" } else { "☐" }),
                    )
                    .child(div().text_size(px(11.0)).text_color(rgb(TEXT)).child(label)),
            );
        }
        body = body.child(exec_row);

        for (label, outputs) in [("Inputs", false), ("Outputs", true)] {
            let mut section = div().flex().flex_col().gap_1().child(
                div()
                    .text_size(px(10.5))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(MUTED))
                    .child(label),
            );
            let pins: Vec<(usize, String, String, String)> = if outputs {
                state
                    .outputs
                    .iter()
                    .enumerate()
                    .map(|(i, pin)| {
                        (
                            i,
                            pin.name.value.clone(),
                            pin.data_type.value.clone(),
                            pin.mock.value.clone(),
                        )
                    })
                    .collect()
            } else {
                state
                    .inputs
                    .iter()
                    .enumerate()
                    .map(|(i, pin)| {
                        (
                            i,
                            pin.name.value.clone(),
                            pin.data_type.value.clone(),
                            String::new(),
                        )
                    })
                    .collect()
            };
            for (index, _name, _data_type, _mock) in pins {
                let name_target = if outputs {
                    AbstractField::OutputName(index)
                } else {
                    AbstractField::InputName(index)
                };
                let type_target = if outputs {
                    AbstractField::OutputType(index)
                } else {
                    AbstractField::InputType(index)
                };
                // Render from state fields directly so focus/cursor are live.
                let name_field = if outputs {
                    self.abstract_text_field(
                        format!("abstract-output-name-{index}"),
                        &state.outputs[index].name,
                        active == name_target,
                        "name",
                        name_target,
                        cx,
                    )
                } else {
                    self.abstract_text_field(
                        format!("abstract-input-name-{index}"),
                        &state.inputs[index].name,
                        active == name_target,
                        "name",
                        name_target,
                        cx,
                    )
                };
                let type_field = if outputs {
                    self.abstract_text_field(
                        format!("abstract-output-type-{index}"),
                        &state.outputs[index].data_type,
                        active == type_target,
                        "int",
                        type_target,
                        cx,
                    )
                } else {
                    self.abstract_text_field(
                        format!("abstract-input-type-{index}"),
                        &state.inputs[index].data_type,
                        active == type_target,
                        "int",
                        type_target,
                        cx,
                    )
                };
                let mut row = div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().child(name_field))
                    .child(div().w(px(140.0)).child(type_field));
                if outputs {
                    let mock_target = AbstractField::OutputMock(index);
                    let mock_field = self.abstract_text_field(
                        format!("abstract-output-mock-{index}"),
                        &state.outputs[index].mock,
                        active == mock_target,
                        "mock JSON (optional)",
                        mock_target,
                        cx,
                    );
                    row = row.child(div().w(px(170.0)).child(mock_field));
                }
                row = row.child(self.small_button(
                    format!(
                        "abstract-remove-{}-{index}",
                        if outputs { "output" } else { "input" }
                    ),
                    "×".into(),
                    false,
                    cx,
                    move |app, _window, cx| {
                        if let Some(Modal::EditAbstract(state)) = app.modal.as_mut() {
                            state.remove_pin(outputs, index);
                            cx.notify();
                        }
                    },
                ));
                section = section.child(row);
            }
            section = section.child(self.small_button(
                if outputs {
                    "abstract-add-output".into()
                } else {
                    "abstract-add-input".into()
                },
                if outputs {
                    "+ Add output".into()
                } else {
                    "+ Add input".into()
                },
                false,
                cx,
                move |app, _window, cx| {
                    if let Some(Modal::EditAbstract(state)) = app.modal.as_mut() {
                        state.add_pin(outputs);
                        cx.notify();
                    }
                },
            ));
            body = body.child(section);
        }
        let error_toggle_label = if state.error_enabled {
            "☑ Error pin"
        } else {
            "☐ Error pin"
        };
        body = body.child(
            div()
                .id("abstract-error-toggle")
                .text_size(px(11.0))
                .text_color(rgb(TEXT))
                .cursor_pointer()
                .child(error_toggle_label)
                .on_click(cx.listener(|app, _: &gpui::ClickEvent, _window, cx| {
                    if let Some(Modal::EditAbstract(state)) = app.modal.as_mut() {
                        state.error_enabled = !state.error_enabled;
                        cx.notify();
                    }
                })),
        );
        if state.error_enabled {
            let error_name = self.abstract_text_field(
                "abstract-error-name".into(),
                &state.error_name,
                active == AbstractField::ErrorName,
                "error",
                AbstractField::ErrorName,
                cx,
            );
            let error_type = self.abstract_text_field(
                "abstract-error-type".into(),
                &state.error_type,
                active == AbstractField::ErrorType,
                "string",
                AbstractField::ErrorType,
                cx,
            );
            body = body.child(
                div()
                    .flex()
                    .gap_2()
                    .child(div().flex_1().child(error_name))
                    .child(div().flex_1().child(error_type)),
            );
        }
        if !live_errors.is_empty() {
            body = body.child(
                div()
                    .p_2()
                    .relative()
                    .child(chamfer_surface(
                        Some(rgb(0x2a1a1f)),
                        Some((1.0, rgb(ERROR))),
                        4.0,
                    ))
                    .children(live_errors.into_iter().map(|error| {
                        div()
                            .text_size(px(10.5))
                            .text_color(rgb(ERROR))
                            .child(error)
                            .into_any_element()
                    })),
            );
        }
        if let Some(error) = state.error.clone() {
            body = body.child(
                div()
                    .text_size(px(10.5))
                    .text_color(rgb(ERROR))
                    .child(error),
            );
        }
        let disabled = !state.validation_errors().is_empty();
        body.child(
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
                    self.primary_button("Save & Regenerate", cx, move |app, window, cx| {
                        if !disabled {
                            app.submit_abstract_contract_modal(window, cx);
                        }
                    }),
                ),
        )
        .into_any_element()
    }

    pub(crate) fn render_confirm_abstract_modal(
        &self,
        state: &ConfirmAbstractState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let edit = state.edit.clone();
        let dont_ask = state.dont_ask;
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .text_size(px(14.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(TEXT))
                    .child("Regenerate abstract stub"),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(rgb(0xc4ccda))
                    .child(format!(
                        "Saving this contract will overwrite the stub implementation for '{}' ({}). Any custom logic inside it will be replaced.",
                        state.edit.definition.name,
                        state
                            .edit
                            .definition
                            .script
                            .as_deref()
                            .or(state.edit.definition.graph.as_deref())
                            .unwrap_or("implementation file")
                    )),
            )
            .child(
                div()
                    .id("abstract-dont-ask")
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .on_click(cx.listener(|app, _: &gpui::ClickEvent, _window, cx| {
                        if let Some(Modal::ConfirmAbstractRegenerate(state)) =
                            app.modal.as_mut()
                        {
                            state.dont_ask = !state.dont_ask;
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(rgb(if dont_ask { ACCENT } else { MUTED }))
                            .child(if dont_ask { "☑" } else { "☐" }),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(TEXT))
                            .child("Don't ask again"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(self.secondary_button("Cancel", cx, move |app, window, cx| {
                        app.cancel_abstract_regenerate((*edit).clone(), cx);
                        window.focus(&app.focus_handle, cx);
                    }))
                    .child(self.primary_button("Regenerate Stub", cx, move |app, _window, cx| {
                        if let Some(Modal::ConfirmAbstractRegenerate(state)) = app.modal.take() {
                            app.confirm_abstract_regenerate(*state, cx);
                        }
                    })),
            )
            .into_any_element()
    }
}
