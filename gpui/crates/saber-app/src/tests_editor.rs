use super::*;
use crate::input::apply_text_field_key;
use crate::sidecar::{SidecarDocument, parse_tests_visual_document};
use serde_json::{Map, Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TestExpectation {
    Outputs,
    Raises,
    Error,
}

impl TestExpectation {
    fn key(self) -> &'static str {
        match self {
            TestExpectation::Outputs => "outputs",
            TestExpectation::Raises => "raises",
            TestExpectation::Error => "error",
        }
    }

    fn label(self) -> &'static str {
        match self {
            TestExpectation::Outputs => "Outputs",
            TestExpectation::Raises => "Raises",
            TestExpectation::Error => "Error",
        }
    }

    fn default_value(self) -> Value {
        match self {
            TestExpectation::Outputs => json!({}),
            TestExpectation::Raises => json!({ "type": "Error" }),
            TestExpectation::Error => json!({}),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TestsFocus {
    CaseName {
        suite: usize,
        case: usize,
    },
    InputKey {
        suite: usize,
        case: usize,
        row: usize,
    },
    InputValue {
        suite: usize,
        case: usize,
        row: usize,
    },
    OutputKey {
        suite: usize,
        case: usize,
        row: usize,
    },
    OutputValue {
        suite: usize,
        case: usize,
        row: usize,
    },
    RaiseType {
        suite: usize,
        case: usize,
    },
    RaiseMessage {
        suite: usize,
        case: usize,
    },
    ErrorMessage {
        suite: usize,
        case: usize,
    },
}

#[derive(Clone, Debug)]
pub(crate) struct TestsState {
    pub path: String,
    pub document: SidecarDocument,
    pub focus: Option<TestsFocus>,
    pub field: TextField,
    pub issues: Vec<String>,
}

fn set_map_key(map: &mut Map<String, Value>, row: usize, new_key: &str) {
    let keys: Vec<String> = map.keys().cloned().collect();
    let Some(old_key) = keys.get(row) else {
        return;
    };
    if old_key == new_key {
        return;
    }
    if map.contains_key(new_key) && new_key != old_key {
        return;
    }
    let mut rebuilt = Map::new();
    for (index, (key, value)) in map.iter().enumerate() {
        if index == row {
            rebuilt.insert(new_key.to_string(), value.clone());
        } else {
            rebuilt.insert(key.clone(), value.clone());
        }
    }
    *map = rebuilt;
}

impl TestsState {
    pub(crate) fn new(path: &str, content: &str) -> Self {
        let document = SidecarDocument::new(content, parse_tests_visual_document);
        let mut state = Self {
            path: path.to_string(),
            document,
            focus: None,
            field: TextField::new(""),
            issues: Vec::new(),
        };
        if state.document.mode == CatalogViewMode::Visual {
            state.revalidate();
        }
        state
    }

    pub(crate) fn is_dirty(&self) -> bool {
        self.document.is_dirty()
    }

    pub(crate) fn suite_names(&self) -> Vec<String> {
        self.document
            .doc
            .get("nodes")
            .and_then(Value::as_object)
            .map(|nodes| nodes.keys().cloned().collect())
            .unwrap_or_default()
    }

    pub(crate) fn suite_cases(&self, suite: &str) -> &[Value] {
        self.document
            .doc
            .get("nodes")
            .and_then(|nodes| nodes.get(suite))
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    fn suite_name(&self, suite: usize) -> Option<String> {
        self.suite_names().get(suite).cloned()
    }

    fn case_value(&self, suite: usize, case: usize) -> Option<&Value> {
        let name = self.suite_name(suite)?;
        self.suite_cases(&name).get(case)
    }

    fn case_map_mut(&mut self, suite: usize, case: usize) -> Option<&mut Map<String, Value>> {
        let name = self.suite_name(suite)?;
        self.document
            .doc
            .get_mut("nodes")?
            .get_mut(&name)?
            .as_array_mut()?
            .get_mut(case)?
            .as_object_mut()
    }

    pub(crate) fn revalidate(&mut self) {
        let parsed = saber_core::tests_file::parse_tests_document(&self.document.serialized_doc());
        self.issues = parsed
            .issues
            .into_iter()
            .map(|issue| issue.message)
            .collect();
    }

    pub(crate) fn expectation(&self, suite: usize, case: usize) -> TestExpectation {
        let Some(obj) = self.case_value(suite, case).and_then(Value::as_object) else {
            return TestExpectation::Outputs;
        };
        if obj.contains_key("raises") {
            TestExpectation::Raises
        } else if obj.contains_key("error") {
            TestExpectation::Error
        } else {
            TestExpectation::Outputs
        }
    }

    fn map_at_case(value: Option<&Value>) -> Option<&Map<String, Value>> {
        value.and_then(Value::as_object)
    }

    pub(crate) fn field_value(&self, focus: &TestsFocus) -> String {
        match focus {
            TestsFocus::CaseName { suite, case } => self
                .case_value(*suite, *case)
                .and_then(|value| value.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            TestsFocus::InputKey { suite, case, row }
            | TestsFocus::InputValue { suite, case, row } => {
                let Some(obj) = self.case_value(*suite, *case) else {
                    return String::new();
                };
                let map = Self::map_at_case(obj.get("inputs"));
                Self::map_field_value(map, *row, matches!(focus, TestsFocus::InputValue { .. }))
            }
            TestsFocus::OutputKey { suite, case, row }
            | TestsFocus::OutputValue { suite, case, row } => {
                let Some(obj) = self.case_value(*suite, *case) else {
                    return String::new();
                };
                let map = Self::map_at_case(obj.get("outputs"));
                Self::map_field_value(map, *row, matches!(focus, TestsFocus::OutputValue { .. }))
            }
            TestsFocus::RaiseType { suite, case } => {
                let Some(raises) = self.case_value(*suite, *case).and_then(|v| v.get("raises"))
                else {
                    return String::new();
                };
                if let Some(text) = raises.as_str() {
                    return text.to_string();
                }
                raises
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string()
            }
            TestsFocus::RaiseMessage { suite, case } => self
                .case_value(*suite, *case)
                .and_then(|v| v.get("raises"))
                .and_then(|raises| raises.get("messageContains"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            TestsFocus::ErrorMessage { suite, case } => {
                let Some(error) = self.case_value(*suite, *case).and_then(|v| v.get("error"))
                else {
                    return String::new();
                };
                if let Some(text) = error.as_str() {
                    return text.to_string();
                }
                error
                    .get("messageContains")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string()
            }
        }
    }

    fn map_field_value(map: Option<&Map<String, Value>>, row: usize, value: bool) -> String {
        let Some(map) = map else {
            return String::new();
        };
        let Some((key, val)) = map.iter().nth(row) else {
            return String::new();
        };
        if value {
            serde_json::to_string(val).unwrap_or_default()
        } else {
            key.clone()
        }
    }

    pub(crate) fn apply_focus_field(&mut self) {
        let Some(focus) = self.focus.clone() else {
            return;
        };
        let value = self.field.value.clone();
        match focus {
            TestsFocus::CaseName { suite, case } => {
                if let Some(obj) = self.case_map_mut(suite, case) {
                    obj.insert("name".into(), Value::String(value));
                }
            }
            TestsFocus::InputKey { suite, case, row }
            | TestsFocus::InputValue { suite, case, row } => {
                let is_value = matches!(focus, TestsFocus::InputValue { .. });
                if let Some(obj) = self.case_map_mut(suite, case) {
                    let entry = obj
                        .entry("inputs")
                        .or_insert_with(|| Value::Object(Map::new()));
                    if !entry.is_object() {
                        *entry = Value::Object(Map::new());
                    }
                    if let Some(map) = entry.as_object_mut() {
                        if is_value {
                            if let Ok(parsed) = serde_json::from_str::<Value>(value.trim())
                                && let Some((key, _)) =
                                    map.iter().nth(row).map(|(k, v)| (k.clone(), v.clone()))
                            {
                                map.insert(key, parsed);
                            }
                        } else {
                            set_map_key(map, row, &value);
                        }
                    }
                }
            }
            TestsFocus::OutputKey { suite, case, row }
            | TestsFocus::OutputValue { suite, case, row } => {
                let is_value = matches!(focus, TestsFocus::OutputValue { .. });
                if let Some(obj) = self.case_map_mut(suite, case) {
                    if !obj.contains_key("outputs") {
                        return;
                    }
                    let entry = obj
                        .entry("outputs")
                        .or_insert_with(|| Value::Object(Map::new()));
                    if !entry.is_object() {
                        *entry = Value::Object(Map::new());
                    }
                    if let Some(map) = entry.as_object_mut() {
                        if is_value {
                            if let Ok(parsed) = serde_json::from_str::<Value>(value.trim())
                                && let Some((key, _)) =
                                    map.iter().nth(row).map(|(k, v)| (k.clone(), v.clone()))
                            {
                                map.insert(key, parsed);
                            }
                        } else {
                            set_map_key(map, row, &value);
                        }
                    }
                }
            }
            TestsFocus::RaiseType { suite, case } => {
                if let Some(obj) = self.case_map_mut(suite, case) {
                    let existing = obj.get("raises").cloned().unwrap_or_else(|| json!({}));
                    let mut raises = match existing {
                        Value::Object(map) => map,
                        Value::String(text) => {
                            let mut map = Map::new();
                            map.insert("type".into(), Value::String(text));
                            map
                        }
                        _ => Map::new(),
                    };
                    if value.trim().is_empty() {
                        raises.remove("type");
                    } else {
                        raises.insert("type".into(), Value::String(value));
                    }
                    obj.insert("raises".into(), Value::Object(raises));
                }
            }
            TestsFocus::RaiseMessage { suite, case } => {
                if let Some(obj) = self.case_map_mut(suite, case) {
                    let existing = obj.get("raises").cloned().unwrap_or_else(|| json!({}));
                    let mut raises = match existing {
                        Value::Object(map) => map,
                        Value::String(text) => {
                            let mut map = Map::new();
                            map.insert("type".into(), Value::String(text));
                            map
                        }
                        _ => Map::new(),
                    };
                    if value.trim().is_empty() {
                        raises.remove("messageContains");
                    } else {
                        raises.insert("messageContains".into(), Value::String(value));
                    }
                    obj.insert("raises".into(), Value::Object(raises));
                }
            }
            TestsFocus::ErrorMessage { suite, case } => {
                if let Some(obj) = self.case_map_mut(suite, case) {
                    let mut error = Map::new();
                    if !value.trim().is_empty() {
                        error.insert("messageContains".into(), Value::String(value));
                    }
                    obj.insert("error".into(), Value::Object(error));
                }
            }
        }
    }

    pub(crate) fn add_suite(&mut self, name: &str) -> bool {
        let Some(nodes) = self
            .document
            .doc
            .get_mut("nodes")
            .and_then(Value::as_object_mut)
        else {
            return false;
        };
        if nodes.contains_key(name) {
            return false;
        }
        nodes.insert(name.to_string(), Value::Array(Vec::new()));
        true
    }

    pub(crate) fn remove_suite(&mut self, suite: usize) {
        let Some(name) = self.suite_name(suite) else {
            return;
        };
        if let Some(nodes) = self
            .document
            .doc
            .get_mut("nodes")
            .and_then(Value::as_object_mut)
        {
            // Rebuild to preserve the remaining suites' order.
            let mut next = Map::new();
            for (key, value) in nodes.iter() {
                if key != &name {
                    next.insert(key.clone(), value.clone());
                }
            }
            *nodes = next;
        }
        self.focus = None;
    }

    pub(crate) fn add_case(&mut self, suite: usize) {
        let Some(name) = self.suite_name(suite) else {
            return;
        };
        let Some(cases) = self
            .document
            .doc
            .get_mut("nodes")
            .and_then(Value::as_object_mut)
            .and_then(|nodes| nodes.get_mut(&name))
            .and_then(Value::as_array_mut)
        else {
            return;
        };
        let mut number = cases.len() + 1;
        let case_name = loop {
            let candidate = format!("case_{number}");
            if !cases
                .iter()
                .any(|case| case.get("name").and_then(Value::as_str) == Some(candidate.as_str()))
            {
                break candidate;
            }
            number += 1;
        };
        cases.push(json!({
            "name": case_name,
            "inputs": {},
            "outputs": {}
        }));
        self.focus = None;
    }

    pub(crate) fn remove_case(&mut self, suite: usize, case: usize) {
        let Some(name) = self.suite_name(suite) else {
            return;
        };
        if let Some(cases) = self
            .document
            .doc
            .get_mut("nodes")
            .and_then(Value::as_object_mut)
            .and_then(|nodes| nodes.get_mut(&name))
            .and_then(Value::as_array_mut)
            && case < cases.len()
        {
            cases.remove(case);
        }
        self.focus = None;
    }

    pub(crate) fn set_expectation(
        &mut self,
        suite: usize,
        case: usize,
        expectation: TestExpectation,
    ) {
        let Some(obj) = self.case_map_mut(suite, case) else {
            return;
        };
        for key in ["outputs", "raises", "error"] {
            obj.remove(key);
        }
        let key = expectation.key();
        obj.insert(key.into(), expectation.default_value());
        self.focus = None;
    }

    pub(crate) fn add_row(&mut self, suite: usize, case: usize, outputs: bool) {
        let Some(obj) = self.case_map_mut(suite, case) else {
            return;
        };
        let key = if outputs { "outputs" } else { "inputs" };
        if outputs && !obj.contains_key("outputs") {
            return;
        }
        let entry = obj.entry(key).or_insert_with(|| Value::Object(Map::new()));
        if !entry.is_object() {
            *entry = Value::Object(Map::new());
        }
        let Some(map) = entry.as_object_mut() else {
            return;
        };
        let prefix = if outputs { "output" } else { "input" };
        let mut number = map.len() + 1;
        let name = loop {
            let candidate = format!("{prefix}{number}");
            if !map.contains_key(&candidate) {
                break candidate;
            }
            number += 1;
        };
        map.insert(name, Value::Null);
        self.focus = None;
    }

    pub(crate) fn remove_row(&mut self, suite: usize, case: usize, outputs: bool, row: usize) {
        let Some(obj) = self.case_map_mut(suite, case) else {
            return;
        };
        let key = if outputs { "outputs" } else { "inputs" };
        let Some(map) = obj.get_mut(key).and_then(Value::as_object_mut) else {
            return;
        };
        let Some(row_key) = map.keys().nth(row).cloned() else {
            return;
        };
        let mut next = Map::new();
        for (k, v) in map.iter() {
            if k != &row_key {
                next.insert(k.clone(), v.clone());
            }
        }
        *map = next;
        self.focus = None;
    }
}

impl SaberApp {
    pub(crate) fn active_tests(&self) -> Option<&TestsState> {
        self.active_tab().and_then(|tab| match &tab.body {
            TabBody::Tests(state) => Some(state),
            _ => None,
        })
    }

    pub(crate) fn active_tests_mut(&mut self) -> Option<&mut TestsState> {
        self.active_tab_mut().and_then(|tab| match &mut tab.body {
            TabBody::Tests(state) => Some(state),
            _ => None,
        })
    }

    pub(crate) fn with_active_tests(&mut self, f: impl FnOnce(&mut TestsState)) -> bool {
        if let Some(state) = self.active_tests_mut() {
            f(state);
            state.revalidate();
            true
        } else {
            false
        }
    }

    pub(crate) fn set_tests_view_mode(&mut self, mode: CatalogViewMode, cx: &mut Context<Self>) {
        let result = if let Some(state) = self.active_tests_mut() {
            let changed = state.document.set_mode(mode, parse_tests_visual_document);
            if changed.is_ok() && mode == CatalogViewMode::Visual {
                state.revalidate();
            }
            changed
        } else {
            return;
        };
        match result {
            Ok(()) => {
                self.status = match mode {
                    CatalogViewMode::Visual => "Tests visual editor".into(),
                    CatalogViewMode::Raw => "Tests JSON editor".into(),
                };
            }
            Err(error) => self.status = format!("Cannot switch to Visual: {error}"),
        }
        cx.notify();
    }

    pub(crate) fn focus_tests_field(&mut self, focus: TestsFocus, cx: &mut Context<Self>) {
        if let Some(state) = self.active_tests_mut() {
            let same = state.focus.as_ref() == Some(&focus);
            if !same {
                let value = state.field_value(&focus);
                state.field = TextField::new(value);
                state.focus = Some(focus);
            }
        }
        cx.notify();
    }

    pub(crate) fn handle_tests_key(
        &mut self,
        event: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let keystroke = &event.keystroke;
        let key = keystroke.key.to_ascii_lowercase();
        let ctrl = keystroke.modifiers.control || keystroke.modifiers.platform;
        let alt = keystroke.modifiers.alt;
        if key == "escape" {
            if let Some(state) = self.active_tests_mut() {
                state.focus = None;
            }
            cx.notify();
            return true;
        }
        let Some(state) = self.active_tests_mut() else {
            return false;
        };
        let Some(_) = state.focus.clone() else {
            cx.notify();
            return true;
        };
        let changed = apply_text_field_key(
            &mut state.field,
            &key,
            keystroke.key_char.as_deref(),
            ctrl,
            alt,
        );
        if changed {
            state.apply_focus_field();
            state.revalidate();
            self.status = "Editing tests".into();
        }
        cx.notify();
        true
    }

    pub(crate) fn tests_add_suite(&mut self, cx: &mut Context<Self>) {
        let Some(tests_path) = self.active_tests().map(|state| state.path.clone()) else {
            return;
        };
        let catalog_path = saber_core::tests_file::sibling_catalog_path(&tests_path);
        let existing: HashSet<String> = self
            .active_tests()
            .map(|state| state.suite_names().into_iter().collect())
            .unwrap_or_default();
        let candidate = self.project.as_ref().and_then(|project| {
            project
                .model
                .nodes
                .iter()
                .filter(|node| node.catalog_path.as_deref() == Some(catalog_path.as_str()))
                .find(|node| !existing.contains(&node.name))
                .map(|node| node.name.clone())
        });
        let name = candidate.unwrap_or_else(|| {
            let mut number = existing.len() + 1;
            loop {
                let candidate = format!("node_{number}");
                if !existing.contains(&candidate) {
                    break candidate;
                }
                number += 1;
            }
        });
        if self.with_active_tests(|state| {
            state.add_suite(&name);
        }) {
            self.status = format!("Added tests suite for '{name}'");
        }
        cx.notify();
    }

    pub(crate) fn save_tests_tab(&mut self, path: &str) -> Result<(), String> {
        let Some(root) = self.project_root() else {
            return Err("No project open".into());
        };
        {
            let Some(state) = self
                .tabs
                .iter_mut()
                .find(|tab| tab.path == path)
                .and_then(|tab| match &mut tab.body {
                    TabBody::Tests(state) => Some(state),
                    _ => None,
                })
            else {
                return Ok(());
            };
            let content = state.document.current_content();
            write_text_file(&root, path, &content)?;
            state
                .document
                .mark_saved(content, parse_tests_visual_document);
            state.revalidate();
        }
        if let Err(error) = self.reload_project_model_only() {
            self.status = format!("Saved '{path}', but project rescan failed: {error}");
            return Ok(());
        }
        self.status = format!("Saved {path}");
        Ok(())
    }

    fn tests_input(
        &self,
        state: &TestsState,
        focus: TestsFocus,
        id: String,
        placeholder: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let focused = state.focus.as_ref() == Some(&focus);
        let current = state.field_value(&focus);
        let (display, cursor) = if focused {
            (state.field.value.clone(), state.field.cursor)
        } else {
            (current.clone(), current.len())
        };
        input_box(id, &display, cursor, focused, placeholder)
            .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                cx.stop_propagation();
                app.focus_tests_field(focus.clone(), cx);
            }))
            .into_any_element()
    }

    pub(crate) fn render_tests_tab(
        &self,
        tab: &OpenTab,
        state: &TestsState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let suites = state.suite_names();
        let mode = state.document.mode;
        let toolbar = div()
            .id("tests-toolbar")
            .h(px(36.0))
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .bg(rgb(PANEL))
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(
                div()
                    .text_size(px(11.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(TEXT))
                    .child(state.path.clone()),
            )
            .child(
                div()
                    .text_size(px(10.0))
                    .text_color(rgb(MUTED))
                    .child(format!(
                        "{} node suite{}",
                        suites.len(),
                        if suites.len() == 1 { "" } else { "s" }
                    )),
            )
            .child(div().flex_1())
            .child(self.small_button(
                "tests-mode-visual".into(),
                "Visual".into(),
                mode == CatalogViewMode::Visual,
                cx,
                |app, _window, cx| {
                    app.set_tests_view_mode(CatalogViewMode::Visual, cx);
                },
            ))
            .child(self.small_button(
                "tests-mode-json".into(),
                "JSON".into(),
                mode == CatalogViewMode::Raw,
                cx,
                |app, _window, cx| {
                    app.set_tests_view_mode(CatalogViewMode::Raw, cx);
                },
            ))
            .when(mode == CatalogViewMode::Visual, |bar| {
                bar.child(self.small_button(
                    "tests-add-suite".into(),
                    "+ Add suite".into(),
                    false,
                    cx,
                    |app, _window, cx| app.tests_add_suite(cx),
                ))
            })
            .when(!state.issues.is_empty(), |bar| {
                bar.child(
                    div()
                        .text_size(px(10.0))
                        .text_color(rgb(ERROR))
                        .child(format!(
                            "{} issue{}",
                            state.issues.len(),
                            if state.issues.len() == 1 { "" } else { "s" }
                        )),
                )
            });

        let mut container = div()
            .id("tests-editor")
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .bg(rgb(CANVAS))
            .child(toolbar);
        if let Some(error) = state.document.load_error.clone() {
            container = container.child(
                div()
                    .px_3()
                    .py_1()
                    .bg(rgba(0xe06c7522))
                    .text_size(px(11.0))
                    .text_color(rgb(ERROR))
                    .child(error),
            );
        }
        if mode == CatalogViewMode::Raw {
            return container
                .child(self.render_text_editor(tab, &state.document.raw, cx))
                .into_any_element();
        }
        if !state.issues.is_empty() {
            let mut banner = div()
                .px_3()
                .py_1()
                .flex()
                .flex_col()
                .gap_0p5()
                .bg(rgba(0xe06c7522));
            for issue in &state.issues {
                banner = banner.child(
                    div()
                        .text_size(px(10.5))
                        .text_color(rgb(ERROR))
                        .child(issue.clone()),
                );
            }
            container = container.child(banner);
        }
        if suites.is_empty() {
            container = container.child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(11.0))
                    .text_color(rgb(MUTED))
                    .child("No node test suites. Use + Add suite to create one."),
            );
            return container.into_any_element();
        }
        let mut cards: Vec<AnyElement> = Vec::new();
        for (suite_index, suite_name) in suites.iter().enumerate() {
            let cases = state.suite_cases(suite_name);
            let mut card_body = div().flex().flex_col().gap_2();
            for (case_index, _case) in cases.iter().enumerate() {
                let expectation = state.expectation(suite_index, case_index);
                let mut case_card = div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_2()
                    .relative()
                    .child(chamfer_surface(
                        Some(rgb(PANEL_ALT)),
                        Some((1.0, rgb(BORDER))),
                        4.0,
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().flex_1().child(self.tests_input(
                                state,
                                TestsFocus::CaseName {
                                    suite: suite_index,
                                    case: case_index,
                                },
                                format!("tests-case-name-{suite_index}-{case_index}"),
                                "case name",
                                cx,
                            )))
                            .child(self.small_button(
                                format!("tests-case-delete-{suite_index}-{case_index}"),
                                "×".into(),
                                false,
                                cx,
                                move |app, _window, cx| {
                                    if app.with_active_tests(|state| {
                                        state.remove_case(suite_index, case_index)
                                    }) {
                                        cx.notify();
                                    }
                                },
                            )),
                    );
                // Inputs map.
                let input_rows = state
                    .case_value(suite_index, case_index)
                    .and_then(Value::as_object)
                    .and_then(|obj| obj.get("inputs"))
                    .and_then(Value::as_object)
                    .map(|map| map.keys().cloned().collect::<Vec<_>>())
                    .unwrap_or_default();
                let mut inputs_section = div().flex().flex_col().gap_1().child(
                    div()
                        .text_size(px(9.5))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(MUTED))
                        .child("INPUTS"),
                );
                for row in 0..input_rows.len() {
                    inputs_section = inputs_section.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(div().w(px(130.0)).child(self.tests_input(
                                state,
                                TestsFocus::InputKey {
                                    suite: suite_index,
                                    case: case_index,
                                    row,
                                },
                                format!("tests-input-key-{suite_index}-{case_index}-{row}"),
                                "input",
                                cx,
                            )))
                            .child(div().flex_1().child(self.tests_input(
                                state,
                                TestsFocus::InputValue {
                                    suite: suite_index,
                                    case: case_index,
                                    row,
                                },
                                format!("tests-input-value-{suite_index}-{case_index}-{row}"),
                                "JSON value",
                                cx,
                            )))
                            .child(self.small_button(
                                format!("tests-input-remove-{suite_index}-{case_index}-{row}"),
                                "×".into(),
                                false,
                                cx,
                                move |app, _window, cx| {
                                    if app.with_active_tests(|state| {
                                        state.remove_row(suite_index, case_index, false, row)
                                    }) {
                                        cx.notify();
                                    }
                                },
                            )),
                    );
                }
                inputs_section = inputs_section.child(self.small_button(
                    format!("tests-input-add-{suite_index}-{case_index}"),
                    "+ Add input".into(),
                    false,
                    cx,
                    move |app, _window, cx| {
                        if app.with_active_tests(|state| {
                            state.add_row(suite_index, case_index, false)
                        }) {
                            cx.notify();
                        }
                    },
                ));
                case_card = case_card.child(inputs_section);

                // Expectation switch.
                let mut expectation_row = div().flex().items_center().gap_1().child(
                    div()
                        .text_size(px(9.5))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(MUTED))
                        .child("EXPECTS"),
                );
                for option in [
                    TestExpectation::Outputs,
                    TestExpectation::Raises,
                    TestExpectation::Error,
                ] {
                    let active = expectation == option;
                    expectation_row = expectation_row.child(self.small_button(
                        format!("tests-expect-{suite_index}-{case_index}-{}", option.key()),
                        option.label().into(),
                        active,
                        cx,
                        move |app, _window, cx| {
                            if app.with_active_tests(|state| {
                                state.set_expectation(suite_index, case_index, option)
                            }) {
                                cx.notify();
                            }
                        },
                    ));
                }
                case_card = case_card.child(expectation_row);

                match expectation {
                    TestExpectation::Outputs => {
                        let output_rows = state
                            .case_value(suite_index, case_index)
                            .and_then(Value::as_object)
                            .and_then(|obj| obj.get("outputs"))
                            .and_then(Value::as_object)
                            .map(|map| map.keys().cloned().collect::<Vec<_>>())
                            .unwrap_or_default();
                        let mut outputs_section = div().flex().flex_col().gap_1().child(
                            div()
                                .text_size(px(9.5))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(MUTED))
                                .child("OUTPUTS"),
                        );
                        for row in 0..output_rows.len() {
                            outputs_section = outputs_section.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(div().w(px(130.0)).child(self.tests_input(
                                        state,
                                        TestsFocus::OutputKey {
                                            suite: suite_index,
                                            case: case_index,
                                            row,
                                        },
                                        format!(
                                            "tests-output-key-{suite_index}-{case_index}-{row}"
                                        ),
                                        "output",
                                        cx,
                                    )))
                                    .child(div().flex_1().child(self.tests_input(
                                        state,
                                        TestsFocus::OutputValue {
                                            suite: suite_index,
                                            case: case_index,
                                            row,
                                        },
                                        format!(
                                            "tests-output-value-{suite_index}-{case_index}-{row}"
                                        ),
                                        "JSON value",
                                        cx,
                                    )))
                                    .child(self.small_button(
                                        format!(
                                            "tests-output-remove-{suite_index}-{case_index}-{row}"
                                        ),
                                        "×".into(),
                                        false,
                                        cx,
                                        move |app, _window, cx| {
                                            if app.with_active_tests(|state| {
                                                state.remove_row(suite_index, case_index, true, row)
                                            }) {
                                                cx.notify();
                                            }
                                        },
                                    )),
                            );
                        }
                        outputs_section = outputs_section.child(self.small_button(
                            format!("tests-output-add-{suite_index}-{case_index}"),
                            "+ Add output".into(),
                            false,
                            cx,
                            move |app, _window, cx| {
                                if app.with_active_tests(|state| {
                                    state.add_row(suite_index, case_index, true)
                                }) {
                                    cx.notify();
                                }
                            },
                        ));
                        case_card = case_card.child(outputs_section);
                    }
                    TestExpectation::Raises => {
                        case_card = case_card.child(
                            div()
                                .flex()
                                .gap_2()
                                .child(div().w(px(170.0)).child(self.tests_input(
                                    state,
                                    TestsFocus::RaiseType {
                                        suite: suite_index,
                                        case: case_index,
                                    },
                                    format!("tests-raise-type-{suite_index}-{case_index}"),
                                    "exception type",
                                    cx,
                                )))
                                .child(div().flex_1().child(self.tests_input(
                                    state,
                                    TestsFocus::RaiseMessage {
                                        suite: suite_index,
                                        case: case_index,
                                    },
                                    format!("tests-raise-message-{suite_index}-{case_index}"),
                                    "message contains",
                                    cx,
                                ))),
                        );
                    }
                    TestExpectation::Error => {
                        case_card = case_card.child(self.tests_input(
                            state,
                            TestsFocus::ErrorMessage {
                                suite: suite_index,
                                case: case_index,
                            },
                            format!("tests-error-message-{suite_index}-{case_index}"),
                            "error message contains",
                            cx,
                        ));
                    }
                }
                card_body = card_body.child(case_card);
            }
            card_body = card_body.child(self.small_button(
                format!("tests-case-add-{suite_index}"),
                "+ Add test case".into(),
                false,
                cx,
                move |app, _window, cx| {
                    if app.with_active_tests(|state| state.add_case(suite_index)) {
                        cx.notify();
                    }
                },
            ));
            let suite_name_for_delete = suite_name.clone();
            cards.push(
                div()
                    .id(format!("tests-suite-{suite_index}"))
                    .relative()
                    .p_3()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(chamfer_surface(
                        Some(rgb(NODE_BG)),
                        Some((1.0, rgb(BORDER))),
                        6.0,
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(rgb(TEXT))
                                    .child(suite_name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(rgb(MUTED))
                                    .child(format!(
                                        "{} case{}",
                                        cases.len(),
                                        if cases.len() == 1 { "" } else { "s" }
                                    )),
                            )
                            .child(div().flex_1())
                            .child(self.small_button(
                                format!("tests-suite-delete-{suite_index}"),
                                "×".into(),
                                false,
                                cx,
                                move |app, _window, cx| {
                                    let _ = &suite_name_for_delete;
                                    if app
                                        .with_active_tests(|state| state.remove_suite(suite_index))
                                    {
                                        cx.notify();
                                    }
                                },
                            )),
                    )
                    .child(card_body)
                    .into_any_element(),
            );
        }
        container = container.child(
            div()
                .id("tests-scroll")
                .flex_1()
                .min_h(px(0.0))
                .overflow_y_scroll()
                .px_3()
                .py_3()
                .child(
                    div()
                        .max_w(px(900.0))
                        .flex()
                        .flex_col()
                        .gap_3()
                        .children(cards),
                ),
        );
        container.into_any_element()
    }
}
