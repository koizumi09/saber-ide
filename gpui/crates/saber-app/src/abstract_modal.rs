use super::*;
use crate::input::apply_text_field_key;
use saber_core::abstract_node::{
    AbstractContract, abstract_target_files, abstract_target_metadata, contract_from_definition,
    implementation_language, implementation_path, target_definition, update_catalog_node_entry,
    validate_abstract_contract, validate_abstract_language_target,
};
use saber_core::model::NodeKind;
use saber_core::node_contract::{graph_relative_name, script_relative_name};
use saber_core::scaffold::{parse_mock_text, resolve_abstract_mock, validate_mock_value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AbstractEditorContext {
    Modal,
    Inspector,
}

#[derive(Clone, Debug)]
pub(crate) struct AbstractPinField {
    pub(crate) name: TextField,
    pub(crate) data_type: TextField,
    pub(crate) mock: TextField,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AbstractField {
    LanguageVersion,
    ScriptFile,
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
    pub(crate) language: NewNodeLanguage,
    pub(crate) language_version: TextField,
    pub(crate) script_file: TextField,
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
    pub(crate) context: AbstractEditorContext,
}

#[derive(Clone, Debug)]
pub(crate) struct LanguageSwitchState {
    pub(crate) edit: AbstractEditState,
    pub(crate) target_language: NewNodeLanguage,
    pub(crate) source: AbstractEditorContext,
    pub(crate) dont_ask: bool,
    pub(crate) error: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct AbstractInspectorEdit {
    pub(crate) node_id: String,
    pub(crate) state: AbstractEditState,
}

fn mock_text(value: Option<&serde_json::Value>) -> String {
    value
        .and_then(|value| serde_json::to_string(value).ok())
        .unwrap_or_default()
}

impl AbstractEditState {
    pub(crate) fn from_definition(definition: &NodeDefinition) -> Self {
        let language = if definition.kind == NodeKind::Graph {
            NewNodeLanguage::Graph
        } else if definition.language.as_deref() == Some("rust") {
            NewNodeLanguage::Rust
        } else {
            NewNodeLanguage::Python
        };
        let contract = contract_from_definition(definition);
        let script_file = if language == NewNodeLanguage::Graph {
            graph_relative_name(definition)
        } else {
            script_relative_name(definition)
        };
        let language_version = if language == NewNodeLanguage::Graph {
            String::new()
        } else {
            definition
                .language_version
                .clone()
                .unwrap_or_else(|| language.default_version().to_string())
        };
        Self {
            definition: definition.clone(),
            language,
            language_version: TextField::new(language_version),
            script_file: TextField::new(script_file),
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

    pub(crate) fn target_file_for_language(&self, target: NewNodeLanguage) -> String {
        let current = self.script_file.value.trim();
        let source = if current.is_empty() {
            self.definition.name.trim()
        } else {
            current
        };
        let stem = source
            .strip_suffix(".py")
            .or_else(|| source.strip_suffix(".rs"))
            .or_else(|| source.strip_suffix(".excalidraw"))
            .unwrap_or(source);
        format!("{stem}{}", target.extension())
    }

    pub(crate) fn with_language_target(&self, target: NewNodeLanguage) -> Self {
        let mut next = self.clone();
        if next.language != target {
            next.language = target;
            next.language_version = TextField::new(target.default_version());
            next.script_file = TextField::new(self.target_file_for_language(target));
            next.error = None;
        }
        next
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
                value_class: None,
            });
        }
        let inputs = self
            .inputs
            .iter()
            .map(|pin| PinInput {
                name: pin.name.value.trim().to_string(),
                data_type: pin.data_type.value.trim().to_string(),
                mock: None,
                value_class: None,
            })
            .collect();
        let (exec_in, exec_out) = if self.language == NewNodeLanguage::Graph {
            let control = self.exec_in && self.exec_out;
            (u8::from(control), u8::from(control))
        } else {
            (u8::from(self.exec_in), u8::from(self.exec_out))
        };
        Ok(AbstractContract {
            comment: self.comment.value.trim().to_string(),
            exec_in,
            exec_out,
            inputs,
            outputs,
            error_enabled: self.error_enabled,
            error_name: self.error_name.value.trim().to_string(),
            error_type: self.error_type.value.trim().to_string(),
        })
    }

    pub(crate) fn validation_errors(&self, project: Option<&ProjectModel>) -> Vec<String> {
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
        let target_language = self.language.as_str();
        let target_version = if self.language == NewNodeLanguage::Graph {
            ""
        } else {
            self.language_version.value.trim()
        };
        if let Some(project) = project {
            errors.extend(validate_abstract_language_target(
                project,
                &self.definition,
                target_language,
                target_version,
                self.script_file.value.trim(),
                &contract,
            ));
        } else if let Ok(target) = target_definition(
            &self.definition,
            target_language,
            target_version,
            self.script_file.value.trim(),
        ) {
            errors.extend(validate_abstract_contract(&target, &contract));
        }
        errors
    }

    pub(crate) fn fields(&self) -> Vec<AbstractField> {
        let mut fields = Vec::new();
        if self.language != NewNodeLanguage::Graph {
            fields.push(AbstractField::LanguageVersion);
        }
        fields.push(AbstractField::ScriptFile);
        fields.push(AbstractField::Comment);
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
            AbstractField::LanguageVersion => {
                apply_text_field_key(&mut self.language_version, key, key_char, ctrl, alt);
            }
            AbstractField::ScriptFile => {
                apply_text_field_key(&mut self.script_file, key, key_char, ctrl, alt);
            }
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
        self.error = None;
    }
}

impl SaberApp {
    pub(crate) fn abstract_edit_state(
        &self,
        context: AbstractEditorContext,
    ) -> Option<&AbstractEditState> {
        match context {
            AbstractEditorContext::Modal => match self.modal.as_ref() {
                Some(Modal::EditAbstract(state)) => Some(state.as_ref()),
                _ => None,
            },
            AbstractEditorContext::Inspector => self
                .inspector_contract_edit
                .as_ref()
                .map(|binding| &binding.state),
        }
    }

    pub(crate) fn abstract_edit_state_mut(
        &mut self,
        context: AbstractEditorContext,
    ) -> Option<&mut AbstractEditState> {
        match context {
            AbstractEditorContext::Modal => match self.modal.as_mut() {
                Some(Modal::EditAbstract(state)) => Some(state.as_mut()),
                _ => None,
            },
            AbstractEditorContext::Inspector => self
                .inspector_contract_edit
                .as_mut()
                .map(|binding| &mut binding.state),
        }
    }

    pub(crate) fn sync_inspector_abstract_edit(&mut self) {
        if self.inspected_node.is_some() {
            if self.inspector_contract_edit.take().is_some() {
                self.inspector_contract_focused = false;
            }
            return;
        }
        let selected = self.active_graph().and_then(|graph| {
            let node_id = graph.selected_node.as_deref()?;
            let node = graph.graph.node(node_id)?;
            let definition = node
                .definition
                .as_ref()
                .filter(|definition| {
                    definition.abstract_node && definition.kind != NodeKind::Builtin
                })?
                .clone();
            Some((node_id.to_string(), definition))
        });
        match selected {
            Some((node_id, definition)) => {
                let matches = self
                    .inspector_contract_edit
                    .as_ref()
                    .is_some_and(|binding| {
                        binding.node_id == node_id && binding.state.definition == definition
                    });
                if !matches {
                    self.inspector_contract_edit = Some(AbstractInspectorEdit {
                        node_id,
                        state: AbstractEditState::from_definition(&definition),
                    });
                    self.inspector_contract_focused = false;
                }
            }
            None => {
                if self.inspector_contract_edit.take().is_some() {
                    self.inspector_contract_focused = false;
                }
            }
        }
    }

    pub(crate) fn refresh_inspector_abstract_edit_from_project(&mut self) {
        let Some(binding) = self.inspector_contract_edit.as_ref() else {
            return;
        };
        let node_id = binding.node_id.clone();
        let definition = self.active_graph().and_then(|graph| {
            graph
                .graph
                .node(&node_id)
                .and_then(|node| node.definition.clone())
        });
        if let Some(definition) = definition
            && definition.abstract_node
            && definition.kind != NodeKind::Builtin
        {
            let next = AbstractEditState::from_definition(&definition);
            if binding.state.definition != definition {
                self.inspector_contract_edit = Some(AbstractInspectorEdit {
                    node_id,
                    state: next,
                });
            }
        } else {
            self.inspector_contract_edit = None;
            self.inspector_contract_focused = false;
        }
    }

    pub(crate) fn handle_abstract_inspector_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.inspector_contract_focused {
            return false;
        }
        if self.inspector_contract_edit.is_none() {
            self.inspector_contract_focused = false;
            return false;
        }
        let keystroke = &event.keystroke;
        let key = keystroke.key.to_ascii_lowercase();
        let ctrl = keystroke.modifiers.control || keystroke.modifiers.platform;
        let alt = keystroke.modifiers.alt;
        match key.as_str() {
            "escape" => {
                self.inspector_contract_focused = false;
            }
            "enter" => {
                self.inspector_contract_focused = false;
                self.submit_abstract_contract(AbstractEditorContext::Inspector, window, cx);
            }
            "tab" => {
                if let Some(binding) = self.inspector_contract_edit.as_mut() {
                    binding.state.cycle_focus(keystroke.modifiers.shift);
                }
            }
            _ => {
                if let Some(binding) = self.inspector_contract_edit.as_mut() {
                    binding
                        .state
                        .apply_text_key(&key, keystroke.key_char.as_deref(), ctrl, alt);
                }
                cx.notify();
            }
        }
        cx.notify();
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn abstract_text_field(
        &self,
        id: String,
        field: &TextField,
        focused: bool,
        placeholder: &'static str,
        target: AbstractField,
        context: AbstractEditorContext,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        input_box(id, &field.value, field.cursor, focused, placeholder)
            .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                if let Some(state) = app.abstract_edit_state_mut(context) {
                    state.focus = target;
                    state.error = None;
                }
                if context == AbstractEditorContext::Inspector {
                    app.inspector_contract_focused = true;
                }
                if context == AbstractEditorContext::Modal {
                    app.begin_modal_field_editing();
                }
                cx.notify();
            }))
            .into_any_element()
    }

    fn abstract_checkbox(
        &self,
        id: String,
        label: &'static str,
        checked: bool,
        context: AbstractEditorContext,
        cx: &mut Context<Self>,
        f: impl Fn(&mut AbstractEditState) + 'static,
    ) -> AnyElement {
        div()
            .id(id)
            .flex()
            .items_center()
            .gap_1()
            .cursor_pointer()
            .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                if let Some(state) = app.abstract_edit_state_mut(context) {
                    f(state);
                    state.error = None;
                }
                if context == AbstractEditorContext::Inspector {
                    app.inspector_contract_focused = false;
                }
                cx.notify();
            }))
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(rgb(if checked { ACCENT } else { MUTED }))
                    .child(if checked { "☑" } else { "☐" }),
            )
            .child(div().text_size(px(11.0)).text_color(rgb(TEXT)).child(label))
            .into_any_element()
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
        self.submit_abstract_contract(AbstractEditorContext::Modal, window, cx);
    }

    pub(crate) fn submit_abstract_contract(
        &mut self,
        context: AbstractEditorContext,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(edit) = self.abstract_edit_state(context).cloned() else {
            return;
        };
        let errors = edit.validation_errors(self.project.as_ref().map(|project| &project.model));
        if !errors.is_empty() {
            if let Some(state) = self.abstract_edit_state_mut(context) {
                state.error = Some(errors.join("\n"));
            }
            cx.notify();
            return;
        }
        if self.config.abstract_regenerate_dont_ask {
            match self.apply_abstract_contract_update(&edit, false, cx) {
                Ok(()) => {
                    if context == AbstractEditorContext::Modal {
                        self.modal = None;
                    }
                    self.inspector_contract_focused = false;
                    self.status = format!(
                        "Updated abstract contract and regenerated stub for '{}'",
                        edit.definition.name
                    );
                    window.focus(&self.focus_handle, cx);
                }
                Err(error) => {
                    if let Some(state) = self.abstract_edit_state_mut(context) {
                        state.error = Some(error);
                    }
                }
            }
        } else {
            self.inspector_contract_focused = false;
            self.modal = Some(Modal::ConfirmAbstractRegenerate(Box::new(
                ConfirmAbstractState {
                    edit: Box::new(edit),
                    dont_ask: false,
                    context,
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
        match self.apply_abstract_contract_update(&state.edit, false, cx) {
            Ok(()) => {
                self.modal = None;
                self.inspector_contract_focused = false;
                self.status = format!(
                    "Updated abstract contract and regenerated stub for '{}'",
                    state.edit.definition.name
                );
            }
            Err(error) => {
                if state.context == AbstractEditorContext::Modal {
                    let mut edit = *state.edit;
                    edit.error = Some(error);
                    self.modal = Some(Modal::EditAbstract(Box::new(edit)));
                } else {
                    self.modal = None;
                    if let Some(binding) = self.inspector_contract_edit.as_mut() {
                        binding.state.error = Some(error);
                    }
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn cancel_abstract_regenerate(
        &mut self,
        edit: AbstractEditState,
        context: AbstractEditorContext,
        cx: &mut Context<Self>,
    ) {
        if context == AbstractEditorContext::Modal {
            self.modal = Some(Modal::EditAbstract(Box::new(edit)));
        } else {
            self.modal = None;
        }
        cx.notify();
    }

    pub(crate) fn request_abstract_language_change(
        &mut self,
        target: NewNodeLanguage,
        context: AbstractEditorContext,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(edit) = self.abstract_edit_state(context).cloned() else {
            return;
        };
        if edit.language == target {
            return;
        }
        if context == AbstractEditorContext::Inspector {
            self.inspector_contract_focused = false;
        }
        if self.config.language_switch_dont_ask {
            let target_edit = edit.with_language_target(target);
            match self.apply_abstract_contract_update(&target_edit, false, cx) {
                Ok(()) => {
                    if context == AbstractEditorContext::Modal {
                        self.modal = None;
                    }
                    self.inspector_contract_focused = false;
                    window.focus(&self.focus_handle, cx);
                }
                Err(error) => {
                    if let Some(state) = self.abstract_edit_state_mut(context) {
                        state.error = Some(error);
                    }
                }
            }
            cx.notify();
            return;
        }
        self.modal = Some(Modal::ConfirmLanguageSwitch(Box::new(
            LanguageSwitchState {
                edit,
                target_language: target,
                source: context,
                dont_ask: false,
                error: None,
            },
        )));
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(crate) fn confirm_language_switch(
        &mut self,
        state: LanguageSwitchState,
        delete_old: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if state.dont_ask {
            self.config.language_switch_dont_ask = true;
            self.save_config_best_effort();
        }
        let target_edit = state.edit.with_language_target(state.target_language);
        match self.apply_abstract_contract_update(&target_edit, delete_old, cx) {
            Ok(()) => {
                self.modal = None;
                self.inspector_contract_focused = false;
                window.focus(&self.focus_handle, cx);
            }
            Err(error) => {
                if let Some(Modal::ConfirmLanguageSwitch(pending)) = self.modal.as_mut() {
                    pending.error = Some(error);
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn cancel_language_switch(&mut self, cx: &mut Context<Self>) {
        if let Some(Modal::ConfirmLanguageSwitch(state)) = self.modal.take()
            && state.source == AbstractEditorContext::Modal
        {
            self.modal = Some(Modal::EditAbstract(Box::new(state.edit)));
        }
        cx.notify();
    }

    fn apply_abstract_contract_update(
        &mut self,
        edit: &AbstractEditState,
        delete_old: bool,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let model = self
            .project
            .as_ref()
            .map(|project| project.model.clone())
            .ok_or_else(|| "No project open".to_string())?;
        let root = self
            .project_root()
            .ok_or_else(|| "No project open".to_string())?;
        let definition = edit.definition.clone();
        let contract = edit.build_contract()?;
        let target_language = edit.language.as_str();
        let target_version = if edit.language == NewNodeLanguage::Graph {
            ""
        } else {
            edit.language_version.value.trim()
        };
        let target_file = edit.script_file.value.trim();
        let errors = validate_abstract_language_target(
            &model,
            &definition,
            target_language,
            target_version,
            target_file,
            &contract,
        );
        if !errors.is_empty() {
            return Err(errors.join("\n"));
        }
        let catalog_path = definition
            .fragment_path
            .clone()
            .or_else(|| definition.catalog_path.clone())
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
        let metadata = abstract_target_metadata(
            existing,
            &definition,
            target_language,
            target_version,
            target_file,
            &contract,
        )?;
        let updated_catalog =
            update_catalog_node_entry(&catalog_text, &definition.name, &metadata)?;
        let files = abstract_target_files(
            &definition,
            target_language,
            target_version,
            target_file,
            &contract,
        )?;
        let new_paths: HashSet<String> = files.iter().map(|(path, _)| path.clone()).collect();
        let mut backups: Vec<(String, Option<String>)> = Vec::new();
        for (path, _) in &files {
            backups.push((path.clone(), read_text_file(&root, path).ok()));
        }
        let mut written: Vec<String> = Vec::new();
        let write_result = (|| -> Result<(), String> {
            for (path, content) in &files {
                write_text_file(&root, path, content)
                    .map_err(|error| format!("Failed to write {path}: {error}"))?;
                written.push(path.clone());
            }
            write_text_file(&root, &catalog_path, &updated_catalog)
                .map_err(|error| format!("Failed to update {catalog_path}: {error}"))?;
            Ok(())
        })();
        if let Err(error) = write_result {
            for path in &written {
                if let Some((_, previous)) = backups.iter().find(|(candidate, _)| candidate == path)
                {
                    if let Some(previous) = previous {
                        let _ = write_text_file(&root, path, previous);
                    } else {
                        let _ = delete_file(&root, path);
                    }
                }
            }
            return Err(error);
        }

        let old_language = implementation_language(&definition).to_string();
        let old_path = implementation_path(&definition).map(str::to_string);
        let mut removed_old = false;
        if delete_old
            && let Some(old_path) = old_path
            && !new_paths.contains(&old_path)
        {
            let mut removal_paths = vec![old_path.clone()];
            if old_path.ends_with(".excalidraw") {
                let base = old_path
                    .strip_suffix(".excalidraw")
                    .unwrap_or(old_path.as_str());
                removal_paths.push(format!("{base}.vars"));
                removal_paths.push(format!("{base}.signals"));
            }
            for path in &removal_paths {
                if delete_file(&root, path).is_ok() {
                    removed_old = true;
                }
            }
            for path in &removal_paths {
                while self.tabs.iter().any(|tab| tab.path == *path) {
                    self.close_tab_now(path);
                }
            }
        }

        let generated_paths: Vec<String> = files.iter().map(|(path, _)| path.clone()).collect();
        if let Err(error) = self.reload_project_model_only() {
            return Err(format!(
                "Regenerated files but project rescan failed: {error}"
            ));
        }
        self.refresh_open_generated_files(&files);
        let updated_definition = self.project.as_ref().and_then(|project| {
            project
                .model
                .nodes
                .iter()
                .find(|candidate| {
                    candidate.name == definition.name
                        && candidate.directory == definition.directory
                        && candidate.catalog_path == definition.catalog_path
                })
                .cloned()
        });
        if let Some(updated_definition) = updated_definition {
            self.sync_definition_instances_in_open_graphs(&updated_definition);
        }
        self.reload_clean_catalog_tab(&catalog_path);
        self.refresh_open_graph_definitions();
        let _ = generated_paths;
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
        self.refresh_inspector_abstract_edit_from_project();
        let new_language = target_language.to_string();
        self.status = if old_language != new_language {
            let old_label = if old_language == "graph" {
                "graph"
            } else {
                "script"
            };
            if removed_old {
                format!(
                    "Switched '{}' to {} and deleted old {}",
                    definition.name, new_language, old_label
                )
            } else {
                format!(
                    "Switched '{}' to {} (old {} kept)",
                    definition.name, new_language, old_label
                )
            }
        } else {
            format!("Regenerated abstract stub for '{}'", definition.name)
        };
        cx.notify();
        Ok(())
    }

    fn refresh_open_generated_files(&mut self, files: &[(String, String)]) {
        let Some(root) = self.project_root() else {
            return;
        };
        let Some(model) = self.project.as_ref().map(|project| project.model.clone()) else {
            return;
        };
        for (path, content) in files {
            if path.ends_with(".excalidraw") {
                let Some(raw) = serde_json::from_str::<serde_json::Value>(content).ok() else {
                    continue;
                };
                let mut location: Option<(usize, Option<usize>)> = None;
                for (tab_index, tab) in self.tabs.iter().enumerate() {
                    let TabBody::Graph(state) = &tab.body else {
                        continue;
                    };
                    if state.path == *path {
                        location = Some((tab_index, None));
                        break;
                    }
                    if let Some(overlay_index) = state.overlays.iter().position(|o| o.path == *path)
                    {
                        location = Some((tab_index, Some(overlay_index)));
                        break;
                    }
                }
                let Some((tab_index, overlay_index)) = location else {
                    continue;
                };
                let mut replacement = build_graph_state_from_raw(&root, &model, path, raw);
                self.tabs[tab_index].load_error = None;
                let TabBody::Graph(state) = &mut self.tabs[tab_index].body else {
                    continue;
                };
                if let Some(overlay_index) = overlay_index {
                    if let Some(old) = state.overlays.get(overlay_index) {
                        replacement.viewport = old.viewport;
                        replacement.overlay_node_id = old.overlay_node_id.clone();
                        replacement.overlay_node_name = old.overlay_node_name.clone();
                    }
                    if let Some(overlay) = state.overlays.get_mut(overlay_index) {
                        *overlay = replacement;
                    }
                } else {
                    replacement.viewport = state.viewport;
                    *state = replacement;
                }
                continue;
            }
            for tab in &mut self.tabs {
                if tab.path != *path {
                    continue;
                }
                match &mut tab.body {
                    TabBody::Text(text) => {
                        text.content = content.clone();
                        text.saved_content = content.clone();
                        text.cursor = text.cursor.min(text.content.len());
                        text.anchor = text.anchor.min(text.content.len());
                        tab.load_error = None;
                    }
                    TabBody::Tests(tests) => {
                        tests.document.raw.content = content.clone();
                        tests.document.raw.saved_content = content.clone();
                        if let Ok(doc) = crate::sidecar::parse_tests_visual_document(content) {
                            tests.document.doc = doc.clone();
                            tests.document.saved_doc = Some(doc);
                        }
                    }
                    TabBody::Signals(signals) => {
                        signals.document.raw.content = content.clone();
                        signals.document.raw.saved_content = content.clone();
                        if let Ok(doc) = crate::sidecar::parse_signals_visual_document(content) {
                            signals.document.doc = doc.clone();
                            signals.document.saved_doc = Some(doc);
                        }
                    }
                    TabBody::Catalog(_) | TabBody::Graph(_) => {}
                }
            }
        }
    }

    pub(crate) fn sync_definition_instances_in_open_graphs(&mut self, definition: &NodeDefinition) {
        fn sync_state(state: &mut GraphState, definition: &NodeDefinition) {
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
                    sync_state(overlay, definition);
                }
                return;
            }
            let mut changed = false;
            let mut removed_pins: HashSet<String> = HashSet::new();
            for index in indices {
                let base = state.graph.clone();
                let (node_changed, removed) = sync_node_from_definition(
                    &mut state.graph.nodes[index],
                    definition,
                    |prefix| new_entity_id(&base, prefix),
                );
                changed |= node_changed;
                removed_pins.extend(removed);
            }
            if !removed_pins.is_empty() {
                let before = state.graph.wires.len();
                state.graph.wires.retain(|wire| {
                    !removed_pins.contains(&wire.source_pin_id)
                        && !removed_pins.contains(&wire.target_pin_id)
                });
                changed |= state.graph.wires.len() != before;
            }
            if changed {
                let pins: HashMap<String, (PinKind, bool, Option<String>)> = state
                    .graph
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
                for wire in &mut state.graph.wires {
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
                let snapshot = state.graph.clone();
                state.history.checkpoint(snapshot, None);
                state.dirty = state.history.is_dirty();
            }
            for overlay in &mut state.overlays {
                sync_state(overlay, definition);
            }
        }
        for tab in &mut self.tabs {
            if let TabBody::Graph(state) = &mut tab.body {
                sync_state(state, definition);
            }
        }
    }

    pub(crate) fn render_abstract_contract_form(
        &self,
        state: &AbstractEditState,
        context: AbstractEditorContext,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let live_errors =
            state.validation_errors(self.project.as_ref().map(|project| &project.model));
        let active = if context == AbstractEditorContext::Modal || self.inspector_contract_focused {
            Some(state.focus)
        } else {
            None
        };
        let is_narrow = context == AbstractEditorContext::Inspector;
        let id_prefix = if context == AbstractEditorContext::Modal {
            "abstract"
        } else {
            "inspector-abstract"
        };
        let mut body = div().flex().flex_col().gap_2();

        // Language selector.
        let mut language_row = div().flex().gap_1();
        for language in [
            NewNodeLanguage::Graph,
            NewNodeLanguage::Python,
            NewNodeLanguage::Rust,
        ] {
            language_row = language_row.child(self.small_button(
                format!("{id_prefix}-lang-{}", language.as_str()),
                language.label().into(),
                state.language == language,
                cx,
                move |app, window, cx| {
                    app.request_abstract_language_change(language, context, window, cx);
                },
            ));
        }
        body = body.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_size(px(10.5))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(MUTED))
                        .child("LANGUAGE"),
                )
                .child(language_row),
        );

        let script_file_field = self.abstract_text_field(
            format!("{id_prefix}-script-file"),
            &state.script_file,
            active == Some(AbstractField::ScriptFile),
            if state.language == NewNodeLanguage::Graph {
                "node.excalidraw"
            } else {
                "node.py"
            },
            AbstractField::ScriptFile,
            context,
            cx,
        );
        if state.language == NewNodeLanguage::Graph {
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(rgb(MUTED))
                            .child("Graph file"),
                    )
                    .child(script_file_field),
            );
        } else {
            let version_field = self.abstract_text_field(
                format!("{id_prefix}-language-version"),
                &state.language_version,
                active == Some(AbstractField::LanguageVersion),
                "3.14",
                AbstractField::LanguageVersion,
                context,
                cx,
            );
            let row = if is_narrow {
                div().flex().flex_col().gap_1()
            } else {
                div().flex().gap_2()
            };
            body = body.child(
                row.child(
                    div()
                        .when(!is_narrow, |column| column.w(px(110.0)))
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(rgb(MUTED))
                                .child("Language version"),
                        )
                        .child(version_field),
                )
                .child(
                    div()
                        .when(!is_narrow, |column| column.flex_1())
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(rgb(MUTED))
                                .child("Script file"),
                        )
                        .child(script_file_field),
                ),
            );
        }

        // Exec pins / graph mode.
        let mut exec_section = div().flex().flex_col().gap_1().child(
            div()
                .text_size(px(10.5))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(MUTED))
                .child("EXEC"),
        );
        if state.language == NewNodeLanguage::Graph {
            let control = state.exec_in && state.exec_out;
            exec_section = exec_section.child(
                div()
                    .flex()
                    .gap_1()
                    .child(self.small_button(
                        format!("{id_prefix}-mode-pure"),
                        "Pure (exec 0/0)".into(),
                        !control,
                        cx,
                        move |app, _window, cx| {
                            if let Some(state) = app.abstract_edit_state_mut(context) {
                                state.exec_in = false;
                                state.exec_out = false;
                                state.error = None;
                            }
                            cx.notify();
                        },
                    ))
                    .child(self.small_button(
                        format!("{id_prefix}-mode-control"),
                        "Control (exec 1/1)".into(),
                        control,
                        cx,
                        move |app, _window, cx| {
                            if let Some(state) = app.abstract_edit_state_mut(context) {
                                state.exec_in = true;
                                state.exec_out = true;
                                state.error = None;
                            }
                            cx.notify();
                        },
                    )),
            );
        } else {
            let exec_in = state.exec_in;
            let exec_out = state.exec_out;
            exec_section = exec_section.child(
                div()
                    .flex()
                    .gap_3()
                    .child(self.abstract_checkbox(
                        format!("{id_prefix}-exec-in"),
                        "Exec input",
                        exec_in,
                        context,
                        cx,
                        |state| {
                            state.exec_in = !state.exec_in;
                            if !state.exec_in && !state.exec_out {
                                state.error_enabled = false;
                            }
                        },
                    ))
                    .child(self.abstract_checkbox(
                        format!("{id_prefix}-exec-out"),
                        "Exec output",
                        exec_out,
                        context,
                        cx,
                        |state| {
                            state.exec_out = !state.exec_out;
                            if !state.exec_in && !state.exec_out {
                                state.error_enabled = false;
                            }
                        },
                    )),
            );
        }
        body = body.child(exec_section);

        let comment = self.abstract_text_field(
            format!("{id_prefix}-comment"),
            &state.comment,
            active == Some(AbstractField::Comment),
            "optional comment…",
            AbstractField::Comment,
            context,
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

        for (label, outputs) in [("INPUTS", false), ("OUTPUTS", true)] {
            let mut section = div().flex().flex_col().gap_1().child(
                div()
                    .text_size(px(10.5))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(MUTED))
                    .child(label),
            );
            let count = if outputs {
                state.outputs.len()
            } else {
                state.inputs.len()
            };
            for index in 0..count {
                let (name, data_type, mock, name_target, type_target, mock_target) = if outputs {
                    let pin = &state.outputs[index];
                    (
                        &pin.name,
                        &pin.data_type,
                        Some(&pin.mock),
                        AbstractField::OutputName(index),
                        AbstractField::OutputType(index),
                        Some(AbstractField::OutputMock(index)),
                    )
                } else {
                    let pin = &state.inputs[index];
                    (
                        &pin.name,
                        &pin.data_type,
                        None,
                        AbstractField::InputName(index),
                        AbstractField::InputType(index),
                        None,
                    )
                };
                let kind_label = if outputs { "output" } else { "input" };
                let name_field = self.abstract_text_field(
                    format!("{id_prefix}-{kind_label}-name-{index}"),
                    name,
                    active == Some(name_target),
                    "name",
                    name_target,
                    context,
                    cx,
                );
                let type_field = self.abstract_text_field(
                    format!("{id_prefix}-{kind_label}-type-{index}"),
                    data_type,
                    active == Some(type_target),
                    "int",
                    type_target,
                    context,
                    cx,
                );
                let mut row = div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(div().flex_1().child(name_field))
                    .child(
                        div()
                            .w(px(if is_narrow { 64.0 } else { 140.0 }))
                            .child(type_field),
                    )
                    .child(self.small_button(
                        format!("{id_prefix}-remove-{kind_label}-{index}"),
                        "×".into(),
                        false,
                        cx,
                        move |app, _window, cx| {
                            if let Some(state) = app.abstract_edit_state_mut(context) {
                                state.remove_pin(outputs, index);
                            }
                            cx.notify();
                        },
                    ));
                if let (Some(mock_field), Some(mock_target)) = (mock, mock_target) {
                    let mock_input = self.abstract_text_field(
                        format!("{id_prefix}-output-mock-{index}"),
                        mock_field,
                        active == Some(mock_target),
                        "mock JSON (optional)",
                        mock_target,
                        context,
                        cx,
                    );
                    row = div().flex().flex_col().gap_1().child(row).child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .w(px(30.0))
                                    .text_size(px(9.5))
                                    .text_color(rgb(MUTED))
                                    .child("mock"),
                            )
                            .child(div().flex_1().child(mock_input)),
                    );
                }
                section = section.child(row);
            }
            section = section.child(self.small_button(
                format!(
                    "{id_prefix}-add-{}",
                    if outputs { "output" } else { "input" }
                ),
                if outputs {
                    "+ Add output".into()
                } else {
                    "+ Add input".into()
                },
                false,
                cx,
                move |app, _window, cx| {
                    if let Some(state) = app.abstract_edit_state_mut(context) {
                        state.add_pin(outputs);
                    }
                    if context == AbstractEditorContext::Inspector {
                        app.inspector_contract_focused = false;
                    }
                    cx.notify();
                },
            ));
            body = body.child(section);
        }

        let error_toggle_label = if state.error_enabled {
            "☑ Error pin"
        } else {
            "☐ Error pin"
        };
        body = body.child(self.abstract_checkbox(
            format!("{id_prefix}-error-toggle"),
            error_toggle_label,
            state.error_enabled,
            context,
            cx,
            |state| {
                if state.language != NewNodeLanguage::Graph || (state.exec_in && state.exec_out) {
                    state.error_enabled = !state.error_enabled;
                }
            },
        ));
        if state.language == NewNodeLanguage::Graph && !(state.exec_in && state.exec_out) {
            body = body.child(
                div()
                    .text_size(px(10.0))
                    .text_color(rgb(MUTED))
                    .child("Error pins are only available for control graph nodes."),
            );
        }
        if state.error_enabled {
            let error_name = self.abstract_text_field(
                format!("{id_prefix}-error-name"),
                &state.error_name,
                active == Some(AbstractField::ErrorName),
                "error",
                AbstractField::ErrorName,
                context,
                cx,
            );
            let error_type = self.abstract_text_field(
                format!("{id_prefix}-error-type"),
                &state.error_type,
                active == Some(AbstractField::ErrorType),
                "string",
                AbstractField::ErrorType,
                context,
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
                        Some(rgb(0x1a1f2b)),
                        Some((1.0, rgb(ERROR))),
                        4.0,
                    ))
                    .flex()
                    .flex_col()
                    .gap_0p5()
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
        body.into_any_element()
    }

    pub(crate) fn render_abstract_edit_modal(
        &self,
        state: &AbstractEditState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let disabled = !state
            .validation_errors(self.project.as_ref().map(|project| &project.model))
            .is_empty();
        let body = self.render_abstract_contract_form(state, AbstractEditorContext::Modal, cx);
        let scroll = div()
            .id("abstract-modal-scroll")
            .max_h(px(390.0))
            .overflow_y_scroll()
            .pr_1()
            .child(body);
        div()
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
            .child(self.render_modal_filter_row(cx))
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
            )
            .child(scroll)
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(self.secondary_button("Cancel", cx, |app, window, cx| {
                        app.modal = None;
                        app.inspector_contract_focused = false;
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
        let context = state.context;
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
            .child(self.render_modal_filter_row(cx))
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(rgb(0xc4ccda))
                    .child(format!(
                        "Saving this contract will overwrite the stub implementation for '{}' ({}). Any custom logic inside it will be replaced.",
                        state.edit.definition.name,
                        edit.definition
                            .script
                            .as_deref()
                            .or(edit.definition.graph.as_deref())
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
                            .child("Don't display again"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(self.secondary_button("Cancel", cx, move |app, window, cx| {
                        app.cancel_abstract_regenerate((*edit).clone(), context, cx);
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

    pub(crate) fn render_confirm_language_switch(
        &self,
        state: &LanguageSwitchState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let definition = &state.edit.definition;
        let target = state.target_language;
        let target_file = state.edit.target_file_for_language(target);
        let old_is_graph = definition.kind == NodeKind::Graph;
        let old_label = if old_is_graph { "graph" } else { "script" };
        let old_path = implementation_path(definition)
            .unwrap_or("implementation file")
            .to_string();
        let new_label = match target {
            NewNodeLanguage::Graph => "graph",
            NewNodeLanguage::Python => "Python script",
            NewNodeLanguage::Rust => "Rust script",
        };
        let dont_ask = state.dont_ask;
        let delete_label = if old_is_graph {
            "Switch and Delete Graph"
        } else {
            "Switch and Delete Script"
        };
        let error = state.error.clone();
        let summary = if old_is_graph {
            format!(
                "Switching '{}' from graph to {} will lose work in the current implementation. Switch creates a new {} and updates .saber, but keeps the existing graph. Switch and Delete also removes the old graph ({old_path}).",
                definition.name, new_label, target_file
            )
        } else {
            format!(
                "Switching '{}' from {} to {} may lose work in the current implementation. Switch creates a new {} and updates .saber, but keeps the existing script ({old_path}). Switch and Delete also removes that old script.",
                definition.name, old_label, new_label, target_file
            )
        };
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .text_size(px(14.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(TEXT))
                    .child("Switch node language"),
            )
            .child(self.render_modal_filter_row(cx))
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(rgb(0xc4ccda))
                    .child(summary),
            )
            .child(
                div()
                    .text_size(px(10.5))
                    .font_family(code_font_family())
                    .text_color(rgb(MUTED))
                    .child(format!("{} → {target_file}", old_path)),
            )
            .when_some(error.clone(), |column, error| {
                column.child(
                    div()
                        .text_size(px(10.5))
                        .text_color(rgb(ERROR))
                        .child(error),
                )
            })
            .child(
                div()
                    .id("language-switch-dont-ask")
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .on_click(cx.listener(|app, _: &gpui::ClickEvent, _window, cx| {
                        if let Some(Modal::ConfirmLanguageSwitch(state)) = app.modal.as_mut() {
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
                            .child("Don't display again"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .gap_2()
                    .child(self.secondary_button("Cancel", cx, |app, window, cx| {
                        app.cancel_language_switch(cx);
                        window.focus(&app.focus_handle, cx);
                        cx.notify();
                    }))
                    .child(self.warning_action_button(
                        "language-switch-confirm".into(),
                        "Switch".into(),
                        WARNING,
                        cx,
                        move |app, window, cx| {
                            if let Some(Modal::ConfirmLanguageSwitch(state)) = app.modal.take() {
                                app.confirm_language_switch(*state, false, window, cx);
                            }
                        },
                    ))
                    .child(self.warning_action_button(
                        "language-switch-delete".into(),
                        delete_label.into(),
                        ERROR,
                        cx,
                        move |app, window, cx| {
                            if let Some(Modal::ConfirmLanguageSwitch(state)) = app.modal.take() {
                                app.confirm_language_switch(*state, true, window, cx);
                            }
                        },
                    )),
            )
            .into_any_element()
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

    pub(crate) fn cleanup_unused_abstract_nodes(
        &mut self,
        candidates: Vec<NodeDefinition>,
    ) -> Vec<String> {
        let Some(root) = self.project_root() else {
            return Vec::new();
        };
        let Some(model) = self.project.as_ref().map(|project| project.model.clone()) else {
            return Vec::new();
        };
        if candidates.is_empty() {
            return Vec::new();
        }
        // Build the complete graph title index from open graph states (which
        // include unsaved edits) plus project graph files not currently open.
        let mut graph_titles: HashMap<String, Vec<String>> = HashMap::new();
        fn collect_state(state: &GraphState, out: &mut HashMap<String, Vec<String>>) {
            let entry = out.entry(state.path.clone()).or_default();
            entry.extend(
                state
                    .graph
                    .nodes
                    .iter()
                    .map(|node| node.title.trim().to_string()),
            );
            for overlay in &state.overlays {
                collect_state(overlay, out);
            }
        }
        for tab in &self.tabs {
            if let TabBody::Graph(root_state) = &tab.body {
                collect_state(root_state, &mut graph_titles);
            }
        }
        for entry in &model.graph_files {
            if graph_titles.contains_key(&entry.relative_path) {
                continue;
            }
            let Ok(raw) = read_text_file(&root, &entry.relative_path) else {
                continue;
            };
            let Ok(titles) = saber_core::node_rename::excalidraw_node_titles(&raw) else {
                // If any project graph cannot be parsed, stay conservative and
                // avoid deleting definitions that may still be referenced.
                return Vec::new();
            };
            graph_titles.insert(
                entry.relative_path.clone(),
                titles
                    .into_iter()
                    .map(|title| title.trim().to_string())
                    .collect(),
            );
        }

        fn state_path_dirty(state: &GraphState, path: &str) -> bool {
            if state.path == path && state.dirty {
                return true;
            }
            state
                .overlays
                .iter()
                .any(|overlay| state_path_dirty(overlay, path))
        }
        let path_has_dirty_open_tab = |app: &SaberApp, path: &str| -> bool {
            app.tabs.iter().any(|tab| {
                if tab.path == path && tab.is_dirty() {
                    return true;
                }
                matches!(&tab.body, TabBody::Graph(state) if state_path_dirty(state, path))
            })
        };
        let normalise =
            |content: &str| -> String { content.replace("\r\n", "\n").trim_end().to_string() };
        let mut cleaned = Vec::new();
        for candidate in candidates {
            if !candidate.abstract_node || candidate.kind == NodeKind::Builtin {
                continue;
            }
            let Some(definition) = model
                .nodes
                .iter()
                .find(|node| {
                    node.name == candidate.name
                        && node.directory == candidate.directory
                        && node.catalog_path == candidate.catalog_path
                        && node.fragment_path == candidate.fragment_path
                })
                .cloned()
            else {
                continue;
            };
            let name = definition.name.clone();
            let referenced = graph_titles
                .values()
                .any(|titles| titles.iter().any(|title| title == &name));
            if referenced {
                continue;
            }
            if !definition.files.is_empty() {
                continue;
            }
            let Ok(default_files) =
                saber_core::abstract_node::default_abstract_stub_files(&definition)
            else {
                continue;
            };
            let own_paths: HashSet<String> =
                default_files.iter().map(|(path, _)| path.clone()).collect();
            let shared_with_other_node = model.nodes.iter().any(|other| {
                !(other.name == definition.name
                    && other.directory == definition.directory
                    && other.catalog_path == definition.catalog_path
                    && other.fragment_path == definition.fragment_path)
                    && (other
                        .script
                        .as_deref()
                        .is_some_and(|path| own_paths.contains(path))
                        || other
                            .graph
                            .as_deref()
                            .is_some_and(|path| own_paths.contains(path)))
            });
            if shared_with_other_node {
                continue;
            }
            let mut unmodified = true;
            for (path, expected) in &default_files {
                if path.ends_with(".excalidraw") {
                    let vars_path = sidecar_path(path, ".vars");
                    let expected_vars = default_files
                        .iter()
                        .find(|(candidate, _)| candidate == &vars_path)
                        .map(|(_, content)| content.as_str());
                    let vars = parse_graph_vars_detailed(expected_vars).variables;
                    let Ok(actual_raw) = read_text_file(&root, path).and_then(|text| {
                        serde_json::from_str::<serde_json::Value>(&text)
                            .map_err(|error| error.to_string())
                    }) else {
                        unmodified = false;
                        break;
                    };
                    let Ok(expected_raw) = serde_json::from_str::<serde_json::Value>(expected)
                    else {
                        unmodified = false;
                        break;
                    };
                    let actual_graph =
                        import_excalidraw_graph(&actual_raw, Some(&model), &[], &vars);
                    let expected_graph =
                        import_excalidraw_graph(&expected_raw, Some(&model), &[], &vars);
                    if !actual_graph.diagnostics.is_empty()
                        || !expected_graph.diagnostics.is_empty()
                        || actual_graph.graph != expected_graph.graph
                    {
                        unmodified = false;
                        break;
                    }
                } else {
                    match read_text_file(&root, path) {
                        Ok(actual) if normalise(&actual) == normalise(expected) => {}
                        _ => {
                            unmodified = false;
                            break;
                        }
                    }
                }
            }
            if !unmodified {
                continue;
            }
            let mut extra_removals: Vec<String> = Vec::new();
            if definition.kind == NodeKind::Graph
                && let Some(graph_path) = definition.graph.as_deref()
            {
                let signals_path = sidecar_path(graph_path, ".signals");
                if let Ok(raw) = read_text_file(&root, &signals_path) {
                    let parsed = parse_graph_signals_detailed(Some(&raw));
                    if !parsed.signals.is_empty() {
                        continue;
                    }
                    extra_removals.push(signals_path);
                }
                let tests_sidecar = sidecar_path(graph_path, ".tests");
                if read_text_file(&root, &tests_sidecar).is_ok() {
                    extra_removals.push(tests_sidecar);
                }
            }
            let catalog_path = definition
                .fragment_path
                .clone()
                .or_else(|| definition.catalog_path.clone())
                .unwrap_or_else(|| catalog_path_for_directory(&definition.directory));
            let sibling_catalog = definition
                .catalog_path
                .clone()
                .unwrap_or_else(|| catalog_path_for_directory(&definition.directory));
            let tests_path = tests_path_for_catalog(&sibling_catalog);
            let mut touched_paths = own_paths.clone();
            touched_paths.extend(extra_removals.iter().cloned());
            touched_paths.insert(catalog_path.clone());
            touched_paths.insert(tests_path.clone());
            if touched_paths
                .iter()
                .any(|path| path_has_dirty_open_tab(self, path))
            {
                continue;
            }

            // Update or remove the catalog entry/fragment.
            let catalog_result = if definition.fragment_path.is_some() {
                delete_file(&root, &catalog_path)
            } else {
                read_text_file(&root, &catalog_path).and_then(|raw| {
                    let updated =
                        saber_core::abstract_node::remove_catalog_node_entry(&raw, &name)?;
                    let parsed: serde_json::Value = serde_json::from_str(&updated)
                        .map_err(|error| format!("Invalid updated catalog JSON: {error}"))?;
                    let empty = parsed
                        .get("nodes")
                        .and_then(serde_json::Value::as_object)
                        .is_none_or(|nodes| nodes.is_empty());
                    if empty {
                        delete_file(&root, &catalog_path)
                    } else {
                        write_text_file(&root, &catalog_path, &updated)
                    }
                })
            };
            if let Err(error) = catalog_result {
                self.status = format!(
                    "Could not remove unused abstract node '{}': {error}",
                    definition.name
                );
                continue;
            }

            // Remove the node's test key (and the sidecar when it becomes empty).
            let mut tests_removed = false;
            if let Ok(raw) = read_text_file(&root, &tests_path)
                && let Ok(Some((updated, empty))) =
                    saber_core::tests_file::remove_tests_node_entry(&raw, &name)
            {
                if empty {
                    if delete_file(&root, &tests_path).is_ok() {
                        tests_removed = true;
                    }
                } else if write_text_file(&root, &tests_path, &updated).is_ok() {
                    self.update_clean_text_tab(&tests_path, &updated);
                }
            }

            let mut removed_files: Vec<String> = Vec::new();
            for (path, _) in &default_files {
                if delete_file(&root, path).is_ok() {
                    removed_files.push(path.clone());
                }
            }
            for path in &extra_removals {
                if delete_file(&root, path).is_ok() {
                    removed_files.push(path.clone());
                }
            }
            for path in &removed_files {
                while self.tabs.iter().any(|tab| tab.path == *path) {
                    self.close_tab_now(path);
                }
            }
            if tests_removed || definition.fragment_path.is_some() {
                while self.tabs.iter().any(|tab| tab.path == tests_path) {
                    self.close_tab_now(&tests_path);
                }
                while self.tabs.iter().any(|tab| tab.path == catalog_path) {
                    self.close_tab_now(&catalog_path);
                }
            } else {
                self.reload_clean_catalog_tab(&catalog_path);
            }
            cleaned.push(name);
        }
        if !cleaned.is_empty() {
            if let Err(error) = self.reload_project_model_only() {
                self.status = format!("Cleanup rescan failed: {error}");
            }
            self.refresh_open_graph_definitions();
        }
        cleaned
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
                        NodeKind::Primitive | NodeKind::Builtin => CanvasNodeKind::Builtin,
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
}
