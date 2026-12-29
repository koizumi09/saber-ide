use super::*;
use crate::input::apply_text_field_key;
use crate::shell_ui::{custom_nodes_for_panel, graph_languages_in_graph};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HintSurface {
    TopBar,
    Explorer,
    Nodes,
    Variables,
    Tabs,
    Inspector,
    Terminal,
    Diagnostics,
    StatusBar,
    Modal,
}

impl HintSurface {
    const NAMED_FILTERS: [HintSurface; 4] = [
        HintSurface::Explorer,
        HintSurface::Nodes,
        HintSurface::Variables,
        HintSurface::Inspector,
    ];

    pub(crate) const SECTIONS: [HintSurface; 9] = [
        HintSurface::TopBar,
        HintSurface::Explorer,
        HintSurface::Nodes,
        HintSurface::Variables,
        HintSurface::Tabs,
        HintSurface::Inspector,
        HintSurface::Terminal,
        HintSurface::Diagnostics,
        HintSurface::StatusBar,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::TopBar => "Top Bar",
            Self::Explorer => "Explorer",
            Self::Nodes => "Nodes",
            Self::Variables => "Variables & Signals",
            Self::Tabs => "Tabs",
            Self::Inspector => "Inspector",
            Self::Terminal => "Terminal",
            Self::Diagnostics => "Diagnostics",
            Self::StatusBar => "Status Bar",
            Self::Modal => "Dialog",
        }
    }

    pub(crate) fn keywords(self) -> &'static str {
        match self {
            Self::TopBar => "toolbar header run save file settings actions",
            Self::Explorer => "files project tree sidebar explorer",
            Self::Nodes => "catalog custom nodes sidebar graph scripts",
            Self::Variables => "graph variables signals sidebar scope",
            Self::Tabs => "tabs documents open files",
            Self::Inspector => "inspector properties details selection panels",
            Self::Terminal => "terminal shell pty console dock",
            Self::Diagnostics => "diagnostics errors warnings issues problems",
            Self::StatusBar => "status bar diagnostics issues",
            Self::Modal => "dialog modal",
        }
    }

    pub(crate) fn is_modal(self) -> bool {
        matches!(self, Self::Modal)
    }

    pub(crate) fn is_named_filter(self) -> bool {
        Self::NAMED_FILTERS.contains(&self)
    }

    pub(crate) fn filter_placeholder(self) -> &'static str {
        match self {
            Self::Explorer => "Filter files…",
            Self::Nodes => "Search custom nodes…",
            Self::Variables => "Filter variables & signals…",
            Self::Inspector => "Filter inspector actions…",
            _ => "Filter this surface…",
        }
    }

    pub(crate) fn available(self, app: &SaberApp) -> bool {
        match self {
            Self::TopBar | Self::StatusBar => true,
            Self::Explorer | Self::Nodes | Self::Variables => app.project.is_some(),
            Self::Tabs => !app.tabs.is_empty(),
            Self::Inspector => app.project.is_some(),
            Self::Terminal => app.terminal.visible,
            Self::Diagnostics => app.active_graph().is_some(),
            Self::Modal => app.modal.is_some(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HintMode {
    Armed,
    EditingFilter,
    EditingField,
}

#[derive(Clone, Debug)]
pub(crate) struct SectionFilter {
    pub(crate) query: TextField,
    pub(crate) focused: bool,
    pub(crate) selected: usize,
}

impl SectionFilter {
    pub(crate) fn new() -> Self {
        Self {
            query: TextField::new(""),
            focused: false,
            selected: 0,
        }
    }
}

pub(crate) struct HintSession {
    pub(crate) surface: HintSurface,
    pub(crate) query: TextField,
    pub(crate) mode: HintMode,
    pub(crate) active_group: Option<String>,
    pub(crate) group_cursor: usize,
    pub(crate) result_selected: usize,
}

impl HintSession {
    pub(crate) fn new(surface: HintSurface) -> Self {
        Self {
            surface,
            query: TextField::new(""),
            mode: HintMode::Armed,
            active_group: None,
            group_cursor: 0,
            result_selected: 0,
        }
    }

    pub(crate) fn filter_text(&self) -> &str {
        self.query.value.trim()
    }

    pub(crate) fn has_filter(&self) -> bool {
        !self.filter_text().is_empty()
    }
}

pub(crate) struct SectionPalette {
    pub(crate) query: TextField,
    pub(crate) selected: usize,
}

impl SectionPalette {
    pub(crate) fn new() -> Self {
        Self {
            query: TextField::new(""),
            selected: 0,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct HintSubEntry {
    pub(crate) key: String,
    pub(crate) label: String,
    pub(crate) detail: Option<String>,
    pub(crate) action: HintAction,
}

#[derive(Clone, Debug)]
pub(crate) enum HintEntryKind {
    Action(HintAction),
    Group { items: Vec<HintSubEntry> },
}

#[derive(Clone, Debug)]
pub(crate) struct HintEntry {
    pub(crate) key: String,
    pub(crate) label: String,
    pub(crate) detail: Option<String>,
    pub(crate) kind: HintEntryKind,
}

impl HintEntry {
    pub(crate) fn action(
        key: impl Into<String>,
        label: impl Into<String>,
        detail: Option<String>,
        action: HintAction,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            detail,
            kind: HintEntryKind::Action(action),
        }
    }

    pub(crate) fn group(
        key: impl Into<String>,
        label: impl Into<String>,
        detail: Option<String>,
        items: Vec<HintSubEntry>,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            detail,
            kind: HintEntryKind::Group { items },
        }
    }
}

fn explorer_hint_entry(entry: &FileEntry) -> HintEntry {
    let label = entry.name.clone();
    let detail = Some(entry.relative_path.clone());
    match entry.kind {
        FileKind::Dir => HintEntry::action(
            format!("dir-{}", entry.relative_path),
            label,
            detail,
            HintAction::ExplorerToggleDir(entry.relative_path.clone()),
        ),
        FileKind::File => HintEntry::action(
            format!("file-{}", entry.relative_path),
            label,
            detail,
            HintAction::ExplorerOpen(entry.relative_path.clone()),
        ),
    }
}

fn node_hint_entry(definition: &NodeDefinition) -> HintEntry {
    let key = format!("sidebar-node-{}", definition.name);
    let detail = definition
        .language
        .clone()
        .or_else(|| definition.catalog_path.clone())
        .or_else(|| (definition.kind == NodeKind::Graph).then(|| "graph".to_string()));
    HintEntry::action(
        key,
        definition.name.clone(),
        detail,
        HintAction::NodeInspect(definition.name.clone()),
    )
}

fn variable_hint_entry(variable: &saber_core::model::GraphVariableDef) -> HintEntry {
    let key = format!("graph-variable-{}", variable.name);
    let type_label = crate::variable_modal::variable_type_display(variable);
    let detail = if variable.is_queue() {
        format!(
            "queue variable · {} · {type_label} · cap {}",
            variable.language.as_deref().unwrap_or("neutral"),
            variable
                .capacity
                .unwrap_or(saber_core::graph_vars::DEFAULT_QUEUE_CAPACITY)
        )
    } else {
        match variable.language.as_deref() {
            Some(language) => format!("variable · {language} · {type_label}"),
            None => format!("variable · {type_label}"),
        }
    };
    HintEntry::action(
        key,
        variable.name.clone(),
        Some(detail),
        HintAction::VariableOpen(variable.name.clone()),
    )
}

fn signal_hint_entry(signal: &saber_core::model::GraphSignalDef) -> HintEntry {
    HintEntry::action(
        format!("graph-signal-{}", signal.id),
        signal.name.clone(),
        Some(format!("signal · {} output(s)", signal.outputs.len())),
        HintAction::SignalEdit(signal.id.clone()),
    )
}

fn hint_entry_matches(query: &str, entry: &HintEntry) -> bool {
    hint_matches(query, &entry.label, entry.detail.as_deref(), &entry.key)
}

#[derive(Clone, Debug)]
pub(crate) enum HintAction {
    TopBar(String),
    ExplorerOpen(String),
    ExplorerToggleDir(String),
    ExplorerNewGraph,
    ExplorerNewScript,
    NodeInspect(String),
    VariableOpen(String),
    SignalEdit(String),
    VariableAdd(&'static str),
    TabSelect(usize),
    Inspector(String),
    TerminalSelect(usize),
    TerminalNewShell,
    TerminalHide,
    DiagnosticsToggle,
    DiagnosticsSelect(usize),
    Modal(String),
}

#[derive(Clone, Debug)]
pub(crate) struct DisplayHint {
    pub(crate) number: u8,
    pub(crate) key: String,
    pub(crate) label: String,
    pub(crate) detail: Option<String>,
    pub(crate) action: Option<HintAction>,
    pub(crate) group_items: Option<Vec<HintSubEntry>>,
}

fn hint_matches(query: &str, label: &str, detail: Option<&str>, key: &str) -> bool {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return true;
    }
    let haystack = format!(
        "{} {} {}",
        label.to_lowercase(),
        detail.unwrap_or("").to_lowercase(),
        key.to_lowercase()
    );
    needle
        .split_whitespace()
        .all(|token| haystack.contains(token))
}

impl SaberApp {
    pub(crate) fn hint_entries_for(&self, surface: HintSurface) -> Vec<HintEntry> {
        match surface {
            HintSurface::TopBar => self.hint_entries_top_bar(),
            HintSurface::Explorer => self.hint_entries_explorer(),
            HintSurface::Nodes => self.hint_entries_nodes(),
            HintSurface::Variables => self.hint_entries_variables(),
            HintSurface::Tabs => self.hint_entries_tabs(),
            HintSurface::Inspector => self.hint_entries_inspector(),
            HintSurface::Terminal => self.hint_entries_terminal(),
            HintSurface::Diagnostics => self.hint_entries_diagnostics(),
            HintSurface::StatusBar => self.hint_entries_status_bar(),
            HintSurface::Modal => self.hint_entries_modal(),
        }
    }

    fn hint_entries_top_bar(&self) -> Vec<HintEntry> {
        let mut entries = Vec::new();
        let active_graph = self.active_graph().is_some();
        if active_graph {
            entries.push(HintEntry::action(
                "action-Run",
                "Run active graph",
                None,
                HintAction::TopBar("run".into()),
            ));
        }
        if self.active_tab().is_some_and(|tab| tab.is_dirty()) {
            entries.push(HintEntry::action(
                "action-Save",
                "Save active tab",
                None,
                HintAction::TopBar("save".into()),
            ));
        }
        entries.push(HintEntry::action(
            "top-File",
            "File menu",
            None,
            HintAction::TopBar("file-menu".into()),
        ));
        entries.push(HintEntry::action(
            "action-Terminal",
            "Terminal dock",
            None,
            HintAction::TopBar("terminal".into()),
        ));
        entries.push(HintEntry::action(
            "action-Settings",
            "Settings",
            None,
            HintAction::TopBar("settings".into()),
        ));
        if active_graph {
            entries.push(HintEntry::action(
                "action-Check",
                "Check active graph",
                None,
                HintAction::TopBar("check".into()),
            ));
            entries.push(HintEntry::action(
                "action-Undo",
                "Undo",
                None,
                HintAction::TopBar("undo".into()),
            ));
            entries.push(HintEntry::action(
                "action-Redo",
                "Redo",
                None,
                HintAction::TopBar("redo".into()),
            ));
        }
        entries
    }

    fn hint_entries_explorer(&self) -> Vec<HintEntry> {
        if self.project.is_none() {
            return Vec::new();
        }
        vec![
            HintEntry::action(
                "sidebar-new-graph",
                "New graph",
                None,
                HintAction::ExplorerNewGraph,
            ),
            HintEntry::action(
                "sidebar-new-script",
                "New script node",
                None,
                HintAction::ExplorerNewScript,
            ),
        ]
    }

    fn hint_entries_nodes(&self) -> Vec<HintEntry> {
        // Nodes rows only get hint slots while the section filter is actively filtering.
        Vec::new()
    }

    fn hint_entries_variables(&self) -> Vec<HintEntry> {
        let Some(graph) = self.active_graph() else {
            return Vec::new();
        };
        let mut entries = vec![
            HintEntry::action(
                "add-signal",
                "New signal",
                None,
                HintAction::VariableAdd("signal"),
            ),
            HintEntry::action(
                "add-general-variable",
                "New general variable",
                None,
                HintAction::VariableAdd("general"),
            ),
        ];
        for language in graph_languages_in_graph(&graph.graph) {
            let (key, label, kind) = match language {
                "rust" => ("add-rust-variable", "New Rust variable", "rust"),
                _ => ("add-python-variable", "New Python variable", "python"),
            };
            entries.push(HintEntry::action(
                key,
                label,
                None,
                HintAction::VariableAdd(kind),
            ));
        }
        entries
    }

    fn hint_entries_tabs(&self) -> Vec<HintEntry> {
        self.tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| {
                HintEntry::action(
                    format!("tab-{index}"),
                    basename(&tab.path).to_string(),
                    Some(tab.path.clone()),
                    HintAction::TabSelect(index),
                )
            })
            .collect()
    }

    fn hint_entries_inspector(&self) -> Vec<HintEntry> {
        let mut entries = Vec::new();
        if let Some(definition) = self.inspected_node.as_ref() {
            if matches!(definition.kind, NodeKind::Script | NodeKind::Graph)
                && !definition.abstract_node
            {
                let key = format!("def:{}:{}", definition.name, definition.directory);
                let expanded = self
                    .inspector_concrete_contract
                    .as_ref()
                    .is_some_and(|binding| binding.key == key && binding.expanded);
                entries.push(HintEntry::action(
                    format!("inspector-contract-toggle-{key}"),
                    if expanded {
                        "Fold contract"
                    } else {
                        "Expand contract"
                    },
                    Some(format!(
                        "{} · {} in/{} out",
                        definition.name, definition.exec.exec_in, definition.exec.exec_out
                    )),
                    HintAction::Inspector("contract-toggle".into()),
                ));
                if expanded {
                    entries.push(HintEntry::action(
                        "inspector-contract-save",
                        "Save contract",
                        None,
                        HintAction::Inspector("contract-save".into()),
                    ));
                    entries.push(HintEntry::action(
                        "inspector-contract-discard",
                        "Discard contract edits",
                        None,
                        HintAction::Inspector("contract-discard".into()),
                    ));
                }
            }
            entries.push(HintEntry::action(
                "inspector-edit-contract",
                if definition.abstract_node {
                    "Edit Contract & Mocks"
                } else {
                    "Edit Contract"
                },
                Some(format!("{} · {}", definition.name, definition.directory)),
                HintAction::Inspector("edit-contract".into()),
            ));
            if definition.script.is_some() {
                entries.push(HintEntry::action(
                    "inspector-open-script",
                    "Open Script",
                    definition.script.clone(),
                    HintAction::Inspector("open-script".into()),
                ));
            }
            if definition.graph.is_some() {
                entries.push(HintEntry::action(
                    "inspector-open-graph",
                    "Open Graph",
                    definition.graph.clone(),
                    HintAction::Inspector("open-graph".into()),
                ));
            }
            let catalog = definition
                .fragment_path
                .clone()
                .or_else(|| definition.catalog_path.clone());
            if catalog.is_some() {
                entries.push(HintEntry::action(
                    "inspector-open-catalog",
                    "Open Catalog",
                    catalog,
                    HintAction::Inspector("open-catalog".into()),
                ));
            }
            return entries;
        }
        let Some(graph) = self.active_graph() else {
            return entries;
        };
        if let Some(comment) = graph
            .selected_comment
            .as_deref()
            .and_then(|id| graph.graph.comments.iter().find(|comment| comment.id == id))
        {
            entries.push(HintEntry::action(
                format!("comment-edit-{}", comment.id),
                "Edit comment text",
                None,
                HintAction::Inspector("comment-edit".into()),
            ));
            entries.push(HintEntry::action(
                format!("comment-delete-btn-{}", comment.id),
                "Delete comment",
                None,
                HintAction::Inspector("comment-delete".into()),
            ));
            if comment.kind == "area" {
                entries.push(HintEntry::action(
                    format!("comment-sticky-{}", comment.id),
                    format!(
                        "Stick nodes: {}",
                        if comment.stick_to_nodes { "on" } else { "off" }
                    ),
                    None,
                    HintAction::Inspector("comment-sticky".into()),
                ));
            }
            return entries;
        }
        if let Some(wire) = graph
            .selected_wire
            .as_deref()
            .and_then(|id| graph.graph.wires.iter().find(|wire| wire.id == id))
        {
            entries.push(HintEntry::action(
                format!("wire-style-straight-{}", wire.id),
                "Straight wire",
                None,
                HintAction::Inspector("wire-style-straight".into()),
            ));
            entries.push(HintEntry::action(
                format!("wire-style-curved-{}", wire.id),
                "Curved wire",
                None,
                HintAction::Inspector("wire-style-curved".into()),
            ));
            entries.push(HintEntry::action(
                format!("wire-style-orthogonal-{}", wire.id),
                "Orthogonal wire",
                None,
                HintAction::Inspector("wire-style-orthogonal".into()),
            ));
            entries.push(HintEntry::action(
                format!("wire-clear-waypoints-{}", wire.id),
                "Clear waypoints",
                None,
                HintAction::Inspector("wire-clear-waypoints".into()),
            ));
            entries.push(HintEntry::action(
                format!("wire-delete-{}", wire.id),
                "Delete wire",
                None,
                HintAction::Inspector("wire-delete".into()),
            ));
            return entries;
        }
        if let Some(node) = graph
            .selected_node
            .as_deref()
            .and_then(|id| graph.graph.node(id))
        {
            let node_id = node.id.clone();
            if let Some((_, Some(graph_path))) = im_node_definition(node) {
                entries.push(HintEntry::action(
                    format!("node-edit-graph-{node_id}"),
                    "Edit Graph In Place",
                    Some(graph_path.clone()),
                    HintAction::Inspector("node-edit-graph".into()),
                ));
                entries.push(HintEntry::action(
                    format!("node-open-graph-{node_id}"),
                    "Open Graph in New Tab",
                    Some(graph_path),
                    HintAction::Inspector("node-open-graph".into()),
                ));
            }
            if let Some(is_abstract) = node
                .definition
                .as_ref()
                .filter(|definition| definition.kind != NodeKind::Builtin)
                .map(|definition| definition.abstract_node)
            {
                entries.push(HintEntry::action(
                    format!("abstract-toggle-{node_id}"),
                    format!(
                        "Toggle abstract node: {}",
                        if is_abstract { "on" } else { "off" }
                    ),
                    None,
                    HintAction::Inspector("abstract-toggle".into()),
                ));
            }
            if let Some(definition) = node.definition.as_ref()
                && !definition.abstract_node
                && matches!(definition.kind, NodeKind::Script | NodeKind::Graph)
            {
                let key = format!("node:{node_id}");
                let expanded = self
                    .inspector_concrete_contract
                    .as_ref()
                    .is_some_and(|binding| binding.key == key && binding.expanded);
                entries.push(HintEntry::action(
                    format!("inspector-contract-toggle-{key}"),
                    if expanded {
                        "Fold contract"
                    } else {
                        "Expand contract"
                    },
                    Some(format!(
                        "{} · {} in/{} out",
                        definition.name, definition.exec.exec_in, definition.exec.exec_out
                    )),
                    HintAction::Inspector("contract-toggle".into()),
                ));
                if expanded {
                    entries.push(HintEntry::action(
                        "inspector-contract-save",
                        "Save contract",
                        None,
                        HintAction::Inspector("contract-save".into()),
                    ));
                    entries.push(HintEntry::action(
                        "inspector-contract-discard",
                        "Discard contract edits",
                        None,
                        HintAction::Inspector("contract-discard".into()),
                    ));
                }
            }
            if let Some(binding) = self
                .inspector_contract_edit
                .as_ref()
                .filter(|binding| binding.node_id == node_id)
            {
                let disabled = !binding
                    .state
                    .validation_errors(self.project.as_ref().map(|project| &project.model))
                    .is_empty();
                if !disabled {
                    entries.push(HintEntry::action(
                        "inspector-abstract-save",
                        "Save & Regenerate contract",
                        None,
                        HintAction::Inspector("abstract-save".into()),
                    ));
                }
            }
            if node.definition.as_ref().is_some_and(can_run_node_tests) {
                entries.push(HintEntry::action(
                    format!("run-node-tests-{node_id}"),
                    "Run node tests",
                    None,
                    HintAction::Inspector("run-tests".into()),
                ));
                if let Some(definition) = node.definition.as_ref() {
                    let has_tests = self
                        .project
                        .as_ref()
                        .and_then(|project| find_test_suite(&project.model, definition))
                        .is_some();
                    if has_tests {
                        entries.push(HintEntry::action(
                            format!("open-node-tests-{node_id}"),
                            "Open tests",
                            None,
                            HintAction::Inspector("open-tests".into()),
                        ));
                        entries.push(HintEntry::action(
                            format!("add-test-case-{node_id}"),
                            "Add test case",
                            None,
                            HintAction::Inspector("add-test-case".into()),
                        ));
                    }
                }
            }
            entries.push(HintEntry::action(
                "action-Agent session…",
                "Agent session",
                None,
                HintAction::Inspector("agent-session".into()),
            ));
        }
        entries
    }

    fn hint_entries_terminal(&self) -> Vec<HintEntry> {
        let mut entries = Vec::new();
        for (index, tab) in self.terminal.tabs.iter().enumerate() {
            entries.push(HintEntry::action(
                format!("terminal-tab-{index}"),
                tab.title.clone(),
                Some(if tab.exited.is_some() {
                    "exited".into()
                } else {
                    "running".into()
                }),
                HintAction::TerminalSelect(index),
            ));
        }
        entries.push(HintEntry::action(
            "terminal-new-shell",
            "New shell tab",
            None,
            HintAction::TerminalNewShell,
        ));
        entries.push(HintEntry::action(
            "terminal-hide",
            "Hide terminal dock",
            None,
            HintAction::TerminalHide,
        ));
        entries
    }

    fn hint_entries_diagnostics(&self) -> Vec<HintEntry> {
        let mut entries = vec![HintEntry::action(
            "diagnostics-toggle",
            "Toggle diagnostics panel",
            None,
            HintAction::DiagnosticsToggle,
        )];
        if let Some(graph) = self.active_graph() {
            for (index, diagnostic) in graph.diagnostics.iter().enumerate() {
                entries.push(HintEntry::action(
                    format!("diagnostic-{index}"),
                    diagnostic.message.clone(),
                    diagnostic
                        .element_id
                        .clone()
                        .or_else(|| Some(diagnostic.code.clone())),
                    HintAction::DiagnosticsSelect(index),
                ));
            }
        }
        entries
    }

    fn hint_entries_status_bar(&self) -> Vec<HintEntry> {
        vec![HintEntry::action(
            "diagnostics-toggle",
            "Toggle diagnostics panel",
            None,
            HintAction::DiagnosticsToggle,
        )]
    }

    pub(crate) fn hint_entries_modal(&self) -> Vec<HintEntry> {
        hint_modal::modal_hint_entries(self)
    }

    pub(crate) fn filtered_section_entries(
        &self,
        surface: HintSurface,
        query: &str,
    ) -> Vec<HintEntry> {
        let needle = query.trim();
        if needle.is_empty() {
            return Vec::new();
        }
        match surface {
            HintSurface::Explorer => {
                let Some(project) = self.project.as_ref() else {
                    return Vec::new();
                };
                project
                    .model
                    .entries
                    .iter()
                    .filter_map(|entry| {
                        let item = explorer_hint_entry(entry);
                        hint_entry_matches(needle, &item).then_some(item)
                    })
                    .collect()
            }
            HintSurface::Nodes => {
                let Some(project) = self.project.as_ref() else {
                    return Vec::new();
                };
                custom_nodes_for_panel(&project.model.nodes, needle)
                    .iter()
                    .map(node_hint_entry)
                    .collect()
            }
            HintSurface::Variables => {
                let Some(graph) = self.active_graph() else {
                    return Vec::new();
                };
                let mut entries = Vec::new();
                for signal in &graph.signals {
                    let item = signal_hint_entry(signal);
                    if hint_entry_matches(needle, &item) {
                        entries.push(item);
                    }
                }
                for variable in graph
                    .variables
                    .iter()
                    .filter(|variable| variable.language.is_none())
                {
                    let item = variable_hint_entry(variable);
                    if hint_entry_matches(needle, &item) {
                        entries.push(item);
                    }
                }
                for language in graph_languages_in_graph(&graph.graph) {
                    for variable in graph
                        .variables
                        .iter()
                        .filter(|variable| variable.language.as_deref() == Some(language))
                    {
                        let item = variable_hint_entry(variable);
                        if hint_entry_matches(needle, &item) {
                            entries.push(item);
                        }
                    }
                }
                entries
            }
            HintSurface::Inspector => self
                .hint_entries_inspector()
                .into_iter()
                .filter(|entry| hint_entry_matches(needle, entry))
                .collect(),
            _ => Vec::new(),
        }
    }

    pub(crate) fn named_section_filter(&self, surface: HintSurface) -> Option<&SectionFilter> {
        match surface {
            HintSurface::Explorer => Some(&self.explorer_filter),
            HintSurface::Nodes => Some(&self.node_filter),
            HintSurface::Variables => Some(&self.variables_filter),
            HintSurface::Inspector => Some(&self.inspector_filter),
            _ => None,
        }
    }

    pub(crate) fn named_section_filter_mut(
        &mut self,
        surface: HintSurface,
    ) -> Option<&mut SectionFilter> {
        match surface {
            HintSurface::Explorer => Some(&mut self.explorer_filter),
            HintSurface::Nodes => Some(&mut self.node_filter),
            HintSurface::Variables => Some(&mut self.variables_filter),
            HintSurface::Inspector => Some(&mut self.inspector_filter),
            _ => None,
        }
    }

    fn reset_section_filter(&mut self, surface: HintSurface) -> bool {
        let Some(filter) = self.named_section_filter_mut(surface) else {
            return false;
        };
        let changed = !filter.query.value.is_empty() || filter.focused || filter.selected != 0;
        if changed {
            *filter = SectionFilter::new();
        }
        changed
    }

    /// Reset named-section filters when their section loses focus.
    pub(crate) fn reset_section_filters_except(&mut self, keep: Option<HintSurface>) -> bool {
        let mut changed = false;
        for surface in HintSurface::NAMED_FILTERS {
            if Some(surface) != keep {
                changed |= self.reset_section_filter(surface);
            }
        }
        changed
    }

    pub(crate) fn reset_section_filters(&mut self) -> bool {
        self.reset_section_filters_except(None)
    }

    fn defocus_section_filters(&mut self) -> bool {
        let mut changed = false;
        for surface in HintSurface::NAMED_FILTERS {
            if let Some(filter) = self.named_section_filter_mut(surface)
                && (filter.focused || filter.selected != 0)
            {
                filter.focused = false;
                filter.selected = 0;
                changed = true;
            }
        }
        changed
    }

    pub(crate) fn active_section_filter_surface(&self) -> Option<HintSurface> {
        HintSurface::NAMED_FILTERS.into_iter().find(|surface| {
            self.named_section_filter(*surface)
                .is_some_and(|filter| filter.focused)
        })
    }

    pub(crate) fn focus_section_filter(&mut self, surface: HintSurface, cx: &mut Context<Self>) {
        if !surface.is_named_filter() {
            return;
        }
        self.reset_section_filters_except(Some(surface));
        if let Some(filter) = self.named_section_filter_mut(surface) {
            filter.focused = true;
            filter.selected = 0;
        }
        let query = self
            .named_section_filter(surface)
            .map(|filter| filter.query.clone())
            .unwrap_or_default();
        match self.hint_session.as_mut() {
            Some(session) if session.surface == surface => {
                session.mode = HintMode::EditingFilter;
                session.active_group = None;
                session.group_cursor = 0;
                session.result_selected = 0;
                session.query = query;
            }
            Some(session) if !session.surface.is_modal() => {
                let mut next = HintSession::new(surface);
                next.mode = HintMode::EditingFilter;
                next.query = query;
                self.hint_session = Some(next);
            }
            _ => {}
        }
        cx.notify();
    }

    pub(crate) fn section_filter_key_set(&self, surface: HintSurface) -> Option<HashSet<String>> {
        let filter = self.named_section_filter(surface)?;
        let query = filter.query.value.trim();
        if query.is_empty() {
            return None;
        }
        Some(
            self.filtered_section_entries(surface, query)
                .into_iter()
                .map(|entry| entry.key)
                .collect(),
        )
    }

    pub(crate) fn section_filter_selected_key(&self, surface: HintSurface) -> Option<String> {
        let filter = self.named_section_filter(surface)?;
        let query = filter.query.value.trim();
        if query.is_empty() {
            return None;
        }
        let entries = self.filtered_section_entries(surface, query);
        if entries.is_empty() {
            return None;
        }
        let index = filter.selected.min(entries.len() - 1);
        Some(entries[index].key.clone())
    }

    fn move_section_filter_selection(&mut self, surface: HintSurface, delta: isize) {
        let len = self
            .named_section_filter(surface)
            .map(|filter| {
                let query = filter.query.value.trim();
                if query.is_empty() {
                    0
                } else {
                    self.filtered_section_entries(surface, query).len()
                }
            })
            .unwrap_or(0);
        let Some(filter) = self.named_section_filter_mut(surface) else {
            return;
        };
        if len == 0 {
            filter.selected = 0;
            return;
        }
        let current = filter.selected.min(len - 1);
        filter.selected = if delta < 0 {
            (current + len - 1) % len
        } else {
            (current + 1) % len
        };
    }

    fn activate_section_filter_selection(
        &mut self,
        surface: HintSurface,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let action = self.named_section_filter(surface).and_then(|filter| {
            let query = filter.query.value.trim();
            if query.is_empty() {
                return None;
            }
            let entries = self.filtered_section_entries(surface, query);
            let entry = entries.get(filter.selected.min(entries.len().saturating_sub(1)))?;
            match &entry.kind {
                HintEntryKind::Action(action) => Some(action.clone()),
                HintEntryKind::Group { .. } => None,
            }
        });
        if let Some(action) = action {
            self.dispatch_hint_action(action, window, cx);
            self.ensure_modal_hint_session();
            true
        } else {
            false
        }
    }

    pub(crate) fn handle_section_filter_key(
        &mut self,
        surface: HintSurface,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let keystroke = &event.keystroke;
        let key = keystroke.key.to_ascii_lowercase();
        let ctrl = keystroke.modifiers.control || keystroke.modifiers.platform;
        let alt = keystroke.modifiers.alt;
        match key.as_str() {
            "escape" => {
                if let Some(filter) = self.named_section_filter_mut(surface) {
                    filter.focused = false;
                }
                cx.notify();
            }
            "arrowdown" | "down" => {
                self.move_section_filter_selection(surface, 1);
                cx.notify();
            }
            "arrowup" | "up" => {
                self.move_section_filter_selection(surface, -1);
                cx.notify();
            }
            "enter" => {
                if self.activate_section_filter_selection(surface, window, cx) {
                    cx.notify();
                }
            }
            _ => {
                let changed = self
                    .named_section_filter_mut(surface)
                    .is_some_and(|filter| {
                        let changed = apply_text_field_key(
                            &mut filter.query,
                            &key,
                            keystroke.key_char.as_deref(),
                            ctrl,
                            alt,
                        );
                        if changed {
                            filter.selected = 0;
                        }
                        changed
                    });
                let query = self
                    .named_section_filter(surface)
                    .map(|filter| filter.query.clone());
                if changed
                    && let Some(session) = self.hint_session.as_mut()
                    && session.surface == surface
                {
                    session.query = query.unwrap_or_default();
                }
                cx.notify();
            }
        }
        true
    }

    fn handle_named_filter_editing_key(
        &mut self,
        surface: HintSurface,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let keystroke = &event.keystroke;
        let key = keystroke.key.to_ascii_lowercase();
        let ctrl = keystroke.modifiers.control || keystroke.modifiers.platform;
        let alt = keystroke.modifiers.alt;
        match key.as_str() {
            "escape" => {
                let query = self
                    .named_section_filter(surface)
                    .map(|filter| filter.query.clone());
                if let Some(session) = self.hint_session.as_mut() {
                    session.mode = HintMode::Armed;
                    session.active_group = None;
                    if let Some(query) = query {
                        session.query = query;
                    }
                }
                if let Some(filter) = self.named_section_filter_mut(surface) {
                    filter.focused = false;
                }
                cx.notify();
            }
            "arrowdown" | "down" => {
                self.move_section_filter_selection(surface, 1);
                cx.notify();
            }
            "arrowup" | "up" => {
                self.move_section_filter_selection(surface, -1);
                cx.notify();
            }
            "enter" => {
                self.activate_section_filter_selection(surface, window, cx);
                cx.notify();
            }
            _ => {
                let changed = self
                    .named_section_filter_mut(surface)
                    .is_some_and(|filter| {
                        let changed = apply_text_field_key(
                            &mut filter.query,
                            &key,
                            keystroke.key_char.as_deref(),
                            ctrl,
                            alt,
                        );
                        if changed {
                            filter.selected = 0;
                        }
                        changed
                    });
                let query = self
                    .named_section_filter(surface)
                    .map(|filter| filter.query.clone());
                if let Some(session) = self.hint_session.as_mut() {
                    if changed {
                        session.active_group = None;
                        session.group_cursor = 0;
                        session.result_selected = 0;
                    }
                    if let Some(query) = query {
                        session.query = query;
                    }
                }
                cx.notify();
            }
        }
        true
    }

    pub(crate) fn hint_display_entries(&self, session: &HintSession) -> Vec<DisplayHint> {
        if session.surface.is_named_filter() {
            let query = self
                .named_section_filter(session.surface)
                .map(|filter| filter.query.value.trim())
                .unwrap_or("");
            let entries = if query.is_empty() {
                self.hint_entries_for(session.surface)
            } else {
                self.filtered_section_entries(session.surface, query)
            };
            return entries
                .into_iter()
                .take(9)
                .enumerate()
                .map(|(index, entry)| {
                    let (action, group_items) = match entry.kind {
                        HintEntryKind::Action(action) => (Some(action), None),
                        HintEntryKind::Group { items } => (None, Some(items)),
                    };
                    DisplayHint {
                        number: index as u8 + 1,
                        key: entry.key,
                        label: entry.label,
                        detail: entry.detail,
                        action,
                        group_items,
                    }
                })
                .collect();
        }
        let entries = self.hint_entries_for(session.surface);
        let query = session.query.value.as_str();
        if query.trim().is_empty() {
            return entries
                .into_iter()
                .take(9)
                .enumerate()
                .map(|(index, entry)| {
                    let (action, group_items) = match entry.kind {
                        HintEntryKind::Action(action) => (Some(action), None),
                        HintEntryKind::Group { items } => (None, Some(items)),
                    };
                    DisplayHint {
                        number: index as u8 + 1,
                        key: entry.key,
                        label: entry.label,
                        detail: entry.detail,
                        action,
                        group_items,
                    }
                })
                .collect();
        }
        let mut display = Vec::new();
        for entry in entries {
            match entry.kind {
                HintEntryKind::Action(action) => {
                    if hint_matches(query, &entry.label, entry.detail.as_deref(), &entry.key) {
                        display.push(DisplayHint {
                            number: display.len() as u8 + 1,
                            key: entry.key,
                            label: entry.label,
                            detail: entry.detail,
                            action: Some(action),
                            group_items: None,
                        });
                    }
                }
                HintEntryKind::Group { items } => {
                    for item in items {
                        if hint_matches(query, &item.label, item.detail.as_deref(), &item.key) {
                            display.push(DisplayHint {
                                number: display.len() as u8 + 1,
                                key: item.key,
                                label: item.label,
                                detail: item.detail,
                                action: Some(item.action),
                                group_items: None,
                            });
                        }
                    }
                }
            }
            if display.len() == 9 {
                break;
            }
        }
        display
    }

    pub(crate) fn begin_modal_field_editing(&mut self) {
        if let Some(session) = self.hint_session.as_mut()
            && session.surface == HintSurface::Modal
            && session.mode == HintMode::Armed
        {
            session.mode = HintMode::EditingField;
            session.active_group = None;
        }
    }

    pub(crate) fn active_hint_number(&self, key: &str) -> Option<u8> {
        let session = self.hint_session.as_ref()?;
        self.hint_display_entries(session)
            .into_iter()
            .find(|entry| entry.key == key)
            .map(|entry| entry.number)
    }

    pub(crate) fn hint_surface_active(&self, surface: HintSurface) -> bool {
        self.hint_session
            .as_ref()
            .is_some_and(|session| session.surface == surface && !surface.is_modal())
    }

    pub(crate) fn hint_overlay_badge(&self, key: &str) -> Option<AnyElement> {
        let number = self.active_hint_number(key)?;
        Some(hint_ui::hint_overlay_badge_element(number))
    }

    pub(crate) fn hint_button_badge(&self, key: &str) -> Option<AnyElement> {
        let number = self.active_hint_number(key)?;
        Some(hint_ui::hint_button_badge_element(number))
    }

    pub(crate) fn hint_button_badge_contrast(&self, key: &str) -> Option<AnyElement> {
        let number = self.active_hint_number(key)?;
        Some(hint_ui::hint_button_badge_contrast_element(number))
    }

    pub(crate) fn hint_slot_badge(&self, key: &str) -> Option<AnyElement> {
        let number = self.active_hint_number(key)?;
        Some(hint_ui::hint_slot_badge_element(number))
    }

    pub(crate) fn section_filter_is_filtering(&self, surface: HintSurface) -> bool {
        self.named_section_filter(surface)
            .is_some_and(|filter| !filter.query.value.trim().is_empty())
    }

    pub(crate) fn section_filter_gutter_badge(
        &self,
        surface: HintSurface,
        key: &str,
    ) -> Option<AnyElement> {
        let filter = self.named_section_filter(surface)?;
        let query = filter.query.value.trim();
        if query.is_empty() {
            return None;
        }
        let index = self
            .filtered_section_entries(surface, query)
            .into_iter()
            .take(9)
            .position(|entry| entry.key == key)?;
        Some(hint_ui::hint_slot_badge_element(index as u8 + 1))
    }

    pub(crate) fn arm_hint_surface(&mut self, surface: HintSurface, cx: &mut Context<Self>) {
        if surface.is_modal() || self.modal.is_some() {
            return;
        }
        if self.menu_open
            || self.context_menu.is_some()
            || self.canvas_context_menu.is_some()
            || self.sidebar_context_menu.is_some()
            || self.nodes_context_menu.is_some()
            || self.sidebar_file_menu.is_some()
        {
            return;
        }
        if self.section_palette.is_some() {
            return;
        }
        let editing_field = surface == HintSurface::Inspector && self.inspector_contract_focused;
        let session_same = self
            .hint_session
            .as_ref()
            .is_some_and(|session| session.surface == surface);
        let filter_active_here = self
            .named_section_filter(surface)
            .is_some_and(|filter| filter.focused || !filter.query.value.trim().is_empty());
        let preserve_target = session_same || filter_active_here;
        self.reset_section_filters_except(preserve_target.then_some(surface));
        let filter_query = preserve_target
            .then(|| {
                self.named_section_filter(surface)
                    .map(|filter| filter.query.clone())
            })
            .flatten();
        if preserve_target && let Some(filter) = self.named_section_filter_mut(surface) {
            filter.focused = false;
            filter.selected = 0;
        }
        match self.hint_session.as_mut() {
            Some(session) if session.surface == surface => {
                session.mode = if editing_field {
                    HintMode::EditingField
                } else {
                    HintMode::Armed
                };
                session.active_group = None;
                session.group_cursor = 0;
                session.result_selected = 0;
                if let Some(query) = filter_query {
                    session.query = query;
                }
            }
            _ => {
                let mut session = HintSession::new(surface);
                if let Some(query) = filter_query {
                    session.query = query;
                }
                if editing_field {
                    session.mode = HintMode::EditingField;
                }
                self.hint_session = Some(session);
            }
        }
        cx.notify();
    }

    pub(crate) fn modal_wants_hints(&self) -> bool {
        self.modal.is_some() && !matches!(self.modal, Some(Modal::NodeSearch { .. }))
    }

    pub(crate) fn ensure_modal_hint_session(&mut self) {
        if self.modal.is_some() {
            self.reset_section_filters();
        }
        if self.modal_wants_hints() {
            self.section_palette = None;
            if self
                .hint_session
                .as_ref()
                .is_none_or(|session| session.surface != HintSurface::Modal)
            {
                self.hint_session = Some(HintSession::new(HintSurface::Modal));
            }
        } else if self
            .hint_session
            .as_ref()
            .is_some_and(|session| session.surface == HintSurface::Modal)
        {
            self.hint_session = None;
        }
    }

    pub(crate) fn palette_sections(&self, query: &str) -> Vec<HintSurface> {
        HintSurface::SECTIONS
            .into_iter()
            .filter(|surface| surface.available(self))
            .filter(|surface| {
                hint_matches(
                    query,
                    surface.label(),
                    Some(surface.keywords()),
                    &format!("{surface:?}"),
                )
            })
            .collect()
    }

    pub(crate) fn open_section_palette(&mut self, cx: &mut Context<Self>) {
        self.ensure_modal_hint_session();
        if matches!(self.modal, Some(Modal::NodeSearch { .. })) {
            return;
        }
        if let Some(session) = self.hint_session.as_mut()
            && session.surface.is_modal()
        {
            session.mode = HintMode::Armed;
            session.active_group = None;
            self.section_palette = None;
            cx.notify();
            return;
        }
        self.defocus_section_filters();
        if let Some(session) = self.hint_session.as_mut() {
            session.mode = HintMode::Armed;
            session.active_group = None;
        }
        self.section_palette = Some(SectionPalette::new());
        cx.notify();
    }

    pub(crate) fn select_palette_section(&mut self, surface: HintSurface, cx: &mut Context<Self>) {
        if !surface.available(self) || surface.is_modal() {
            return;
        }
        let session_same = self
            .hint_session
            .as_ref()
            .is_some_and(|session| session.surface == surface);
        let filter_active_here = self
            .named_section_filter(surface)
            .is_some_and(|filter| filter.focused || !filter.query.value.trim().is_empty());
        let preserve_target = session_same || filter_active_here;
        self.reset_section_filters_except(preserve_target.then_some(surface));
        let filter_query = preserve_target
            .then(|| {
                self.named_section_filter(surface)
                    .map(|filter| filter.query.clone())
            })
            .flatten();
        if preserve_target && let Some(filter) = self.named_section_filter_mut(surface) {
            filter.focused = false;
            filter.selected = 0;
        }
        let mut session = HintSession::new(surface);
        if let Some(query) = filter_query {
            session.query = query;
        }
        self.hint_session = Some(session);
        self.section_palette = None;
        cx.notify();
    }
}

impl SaberApp {
    pub(crate) fn handle_hint_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.ensure_modal_hint_session();
        if self.inspector_contract_focused
            && let Some(session) = self.hint_session.as_mut()
            && session.surface == HintSurface::Inspector
            && session.mode == HintMode::Armed
        {
            session.mode = HintMode::EditingField;
        }
        let keystroke = &event.keystroke;
        let key = keystroke.key.to_ascii_lowercase();
        let ctrl = keystroke.modifiers.control || keystroke.modifiers.platform;
        let alt = keystroke.modifiers.alt;

        if matches!(self.modal, Some(Modal::Settings))
            && (self.font_picker.is_some() || self.recording_binding.is_some())
        {
            return false;
        }
        if self.modal.is_none()
            && (self.menu_open
                || self.context_menu.is_some()
                || self.canvas_context_menu.is_some()
                || self.sidebar_context_menu.is_some()
                || self.nodes_context_menu.is_some()
                || self.sidebar_file_menu.is_some())
        {
            return false;
        }

        if self.binding_matches("hintSections", event, false) {
            self.open_section_palette(cx);
            return true;
        }

        if let Some(mut palette) = self.section_palette.take() {
            let mut keep_palette = true;
            match key.as_str() {
                "escape" => {
                    keep_palette = false;
                }
                "enter" => {
                    let query = palette.query.value.clone();
                    let surfaces = self.palette_sections(&query);
                    if let Some(surface) = surfaces.get(palette.selected).copied() {
                        self.select_palette_section(surface, cx);
                        keep_palette = false;
                    }
                }
                "arrowdown" | "down" => {
                    let query = palette.query.value.clone();
                    let count = self.palette_sections(&query).len();
                    if count > 0 {
                        palette.selected = (palette.selected + 1) % count;
                    }
                }
                "arrowup" | "up" => {
                    let query = palette.query.value.clone();
                    let count = self.palette_sections(&query).len();
                    if count > 0 {
                        palette.selected = (palette.selected + count - 1) % count;
                    }
                }
                _ => {
                    let changed = apply_text_field_key(
                        &mut palette.query,
                        &key,
                        keystroke.key_char.as_deref(),
                        ctrl,
                        alt,
                    );
                    if changed {
                        palette.selected = 0;
                    }
                }
            }
            if keep_palette {
                self.section_palette = Some(palette);
            }
            cx.notify();
            return true;
        }

        if let Some(session) = self.hint_session.as_ref() {
            let surface = session.surface;
            if surface.is_named_filter() {
                if session.mode == HintMode::EditingFilter {
                    return self.handle_named_filter_editing_key(surface, event, window, cx);
                }
                let has_filter = self
                    .named_section_filter(surface)
                    .is_some_and(|filter| !filter.query.value.trim().is_empty());
                if session.mode == HintMode::Armed && has_filter {
                    if matches!(key.as_str(), "arrowdown" | "down") {
                        self.move_section_filter_selection(surface, 1);
                        cx.notify();
                        return true;
                    }
                    if matches!(key.as_str(), "arrowup" | "up") {
                        self.move_section_filter_selection(surface, -1);
                        cx.notify();
                        return true;
                    }
                    if key == "enter" {
                        self.activate_section_filter_selection(surface, window, cx);
                        cx.notify();
                        return true;
                    }
                }
            }
        }

        let Some(session) = self.hint_session.as_ref() else {
            return false;
        };
        let surface = session.surface;
        let is_modal = surface.is_modal();
        let mode = session.mode;

        match mode {
            HintMode::EditingField => {
                if key == "escape" {
                    if let Some(session) = self.hint_session.as_mut() {
                        session.mode = HintMode::Armed;
                        session.active_group = None;
                    }
                    if surface == HintSurface::Inspector {
                        if let Some(binding) = self.inspector_concrete_contract.as_mut() {
                            binding.expanded = false;
                        }
                        self.inspector_contract_focused = false;
                    }
                    cx.notify();
                    return true;
                }
                return false;
            }
            HintMode::EditingFilter => {
                if key == "escape" {
                    if let Some(session) = self.hint_session.as_mut() {
                        session.mode = HintMode::Armed;
                        session.active_group = None;
                    }
                    cx.notify();
                    return true;
                }
                if matches!(key.as_str(), "arrowdown" | "down" | "arrowup" | "up") {
                    let delta = if matches!(key.as_str(), "arrowup" | "up") {
                        -1
                    } else {
                        1
                    };
                    let len = self.hint_display_entries(session).len();
                    if len > 0
                        && let Some(session) = self.hint_session.as_mut()
                    {
                        let current = session.result_selected.min(len - 1);
                        session.result_selected = if delta < 0 {
                            (current + len - 1) % len
                        } else {
                            (current + 1) % len
                        };
                    }
                    cx.notify();
                    return true;
                }
                if key == "enter" {
                    let display = self.hint_display_entries(session);
                    let action = display
                        .get(session.result_selected.min(display.len().saturating_sub(1)))
                        .and_then(|entry| entry.action.clone());
                    if let Some(action) = action {
                        if let Some(session) = self.hint_session.as_mut() {
                            session.mode = HintMode::Armed;
                            session.active_group = None;
                        }
                        self.dispatch_hint_action(action, window, cx);
                        self.ensure_modal_hint_session();
                        cx.notify();
                    }
                    return true;
                }
                if let Some(session) = self.hint_session.as_mut() {
                    let changed = apply_text_field_key(
                        &mut session.query,
                        &key,
                        keystroke.key_char.as_deref(),
                        ctrl,
                        alt,
                    );
                    if changed {
                        session.active_group = None;
                        session.group_cursor = 0;
                        session.result_selected = 0;
                    }
                }
                cx.notify();
                return true;
            }
            HintMode::Armed => {}
        }

        if key == "escape" {
            if let Some(session) = self.hint_session.as_mut()
                && session.active_group.take().is_some()
            {
                session.group_cursor = 0;
                cx.notify();
                return true;
            }
            if is_modal {
                self.modal = None;
                self.font_picker = None;
                self.recording_binding = None;
                self.binding_error = None;
                self.section_palette = None;
                self.hint_session = None;
                cx.notify();
                return true;
            }
            self.hint_session = None;
            self.reset_section_filters();
            cx.notify();
            return true;
        }

        if key == "s" && !ctrl && !alt {
            if let Some(surface) = self.hint_session.as_ref().map(|session| session.surface) {
                if surface.is_named_filter() {
                    self.focus_section_filter(surface, cx);
                } else if let Some(session) = self.hint_session.as_mut() {
                    session.mode = HintMode::EditingFilter;
                    session.active_group = None;
                    session.group_cursor = 0;
                    session.result_selected = 0;
                    cx.notify();
                }
            }
            return true;
        }

        if let Some(digit) = key
            .chars()
            .next()
            .filter(|_| key.chars().count() == 1 && !ctrl && !alt)
            .and_then(|ch| ch.to_digit(10))
            .filter(|digit| (1..=9).contains(digit))
        {
            let selected = self.hint_session.as_ref().and_then(|session| {
                let display = self.hint_display_entries(session);
                display.get((digit - 1) as usize).cloned()
            });
            if let Some(entry) = selected {
                if let Some(items) = entry.group_items {
                    if let Some(session) = self.hint_session.as_mut() {
                        session.active_group = Some(entry.key);
                        session.group_cursor = 0;
                        if items.is_empty() {
                            session.active_group = None;
                        }
                    }
                    cx.notify();
                    return true;
                }
                if let Some(action) = entry.action {
                    self.dispatch_hint_action(action, window, cx);
                    self.ensure_modal_hint_session();
                    cx.notify();
                    return true;
                }
            }
            return true;
        }

        if key == "tab" {
            let group_len = self.hint_session.as_ref().and_then(|session| {
                let group_key = session.active_group.as_ref()?;
                let display = self.hint_display_entries(session);
                let items = display
                    .iter()
                    .find(|entry| &entry.key == group_key)
                    .and_then(|entry| entry.group_items.as_ref())?;
                Some(items.len())
            });
            if let Some(len) = group_len
                && len > 0
                && let Some(session) = self.hint_session.as_mut()
            {
                let backwards = keystroke.modifiers.shift;
                session.group_cursor = if backwards {
                    (session.group_cursor + len - 1) % len
                } else {
                    (session.group_cursor + 1) % len
                };
                cx.notify();
                return true;
            }
        }

        if key == "enter" {
            let action = self.hint_session.as_ref().and_then(|session| {
                let group_key = session.active_group.as_ref()?;
                let display = self.hint_display_entries(session);
                let items = display
                    .iter()
                    .find(|entry| &entry.key == group_key)
                    .and_then(|entry| entry.group_items.as_ref())?;
                items
                    .get(session.group_cursor)
                    .map(|item| item.action.clone())
            });
            if let Some(action) = action {
                self.dispatch_hint_action(action, window, cx);
                self.ensure_modal_hint_session();
                cx.notify();
                return true;
            }
        }

        if is_modal {
            let text_input_key = keystroke
                .key_char
                .as_deref()
                .is_some_and(|text| !text.is_empty())
                && !ctrl
                && !alt
                || matches!(
                    key.as_str(),
                    "backspace" | "delete" | "left" | "right" | "home" | "end" | "space"
                );
            if text_input_key && self.modal_has_focused_input() {
                if let Some(session) = self.hint_session.as_mut() {
                    session.mode = HintMode::EditingField;
                    session.active_group = None;
                }
                cx.notify();
            }
            false
        } else {
            true
        }
    }

    fn modal_has_focused_input(&self) -> bool {
        match self.modal.as_ref() {
            Some(
                Modal::OpenProject { .. }
                | Modal::NewProject { .. }
                | Modal::NewGraph { .. }
                | Modal::NewTextFile { .. }
                | Modal::NewNode(_)
                | Modal::EditAbstract(_)
                | Modal::EditContract(_)
                | Modal::UseGraphNode(_)
                | Modal::NewVariable(_)
                | Modal::Signal(_)
                | Modal::RenameCatalogNode(_)
                | Modal::RenameFile { .. }
                | Modal::IntrinsicPicker(_)
                | Modal::AgentSession { .. },
            ) => true,
            Some(Modal::Settings) => {
                self.settings_section == SettingsSection::OpenCode
                    && self.font_picker.is_none()
                    && self.recording_binding.is_none()
            }
            _ => false,
        }
    }

    pub(crate) fn dispatch_hint_action(
        &mut self,
        action: HintAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            HintAction::TopBar(kind) => match kind.as_str() {
                "run" => self.start_run(cx),
                "save" => self.save_active_tab(cx),
                "check" => self.start_check(cx),
                "undo" => self.undo_active_graph(cx),
                "redo" => self.redo_active_graph(cx),
                "terminal" => {
                    self.terminal.focused = false;
                    self.show_terminal_dock(cx);
                }
                "settings" => {
                    self.open_settings_modal(window, cx);
                    self.menu_open = false;
                    window.focus(&self.focus_handle, cx);
                }
                "file-menu" => {
                    self.terminal.focused = false;
                    self.menu_open = !self.menu_open;
                    window.focus(&self.focus_handle, cx);
                }
                _ => {}
            },
            HintAction::ExplorerOpen(path) => {
                self.open_file(&path, cx);
            }
            HintAction::ExplorerToggleDir(path) => {
                if let Some(project) = self.project.as_mut() {
                    if !project.collapsed.remove(&path) {
                        project.collapsed.insert(path.clone());
                    }
                    project.selected_directory = path;
                }
            }
            HintAction::ExplorerNewGraph => {
                self.open_new_graph_modal(window, cx);
            }
            HintAction::ExplorerNewScript => {
                self.open_new_script_modal(window, cx);
            }
            HintAction::NodeInspect(name) => {
                let definition = self.project.as_ref().and_then(|project| {
                    project
                        .model
                        .nodes
                        .iter()
                        .find(|definition| definition.name == name)
                        .cloned()
                });
                if let Some(definition) = definition {
                    self.inspect_sidebar_node(definition, cx);
                }
            }
            HintAction::VariableOpen(_name) => {
                self.open_sidecar(".vars", cx);
            }
            HintAction::SignalEdit(id) => {
                self.open_edit_signal_modal(&id, window, cx);
            }
            HintAction::VariableAdd(kind) => {
                let category = match kind {
                    "python" => VariableCategory::Python,
                    "rust" => VariableCategory::Rust,
                    _ if kind == "signal" => {
                        self.open_new_signal_modal(window, cx);
                        return;
                    }
                    _ => VariableCategory::General,
                };
                self.open_new_variable_modal(category, window, cx);
            }
            HintAction::TabSelect(index) => {
                self.activate_tab(index, window, cx);
            }
            HintAction::Inspector(kind) => {
                self.dispatch_inspector_hint(&kind, window, cx);
            }
            HintAction::TerminalSelect(index) => {
                self.activate_terminal_tab(index, window, cx);
            }
            HintAction::TerminalNewShell => {
                self.open_new_shell_tab(cx);
            }
            HintAction::TerminalHide => {
                self.hide_terminal_dock(cx);
            }
            HintAction::DiagnosticsToggle => {
                self.diagnostics_open = !self.diagnostics_open;
                cx.notify();
            }
            HintAction::DiagnosticsSelect(index) => {
                let element_id = self
                    .active_graph()
                    .and_then(|graph| graph.diagnostics.get(index))
                    .and_then(|diagnostic| diagnostic.element_id.clone());
                if let Some(element_id) = element_id
                    && let Some(graph) = self.active_graph_mut()
                    && graph.graph.node(&element_id).is_some()
                {
                    graph.selected_comment = None;
                    graph.selected_wire = None;
                    graph.select_only_node(&element_id);
                    self.status = format!("Selected {element_id}");
                }
                cx.notify();
            }
            HintAction::Modal(kind) => {
                hint_modal::dispatch_modal_hint(self, &kind, window, cx);
            }
        }
        cx.notify();
    }

    fn dispatch_inspector_hint(&mut self, kind: &str, window: &mut Window, cx: &mut Context<Self>) {
        match kind {
            "edit-contract" => {
                if let Some(definition) = self.inspected_node.clone() {
                    self.open_edit_contract_for_definition(&definition, window, cx);
                }
            }
            "open-script" => {
                if let Some(script) = self
                    .inspected_node
                    .as_ref()
                    .and_then(|definition| definition.script.clone())
                {
                    self.open_file(&script, cx);
                }
            }
            "open-graph" => {
                if let Some(graph) = self
                    .inspected_node
                    .as_ref()
                    .and_then(|definition| definition.graph.clone())
                {
                    self.open_file(&graph, cx);
                }
            }
            "open-catalog" => {
                if let Some(catalog) = self.inspected_node.as_ref().and_then(|definition| {
                    definition
                        .fragment_path
                        .clone()
                        .or_else(|| definition.catalog_path.clone())
                }) {
                    self.open_file(&catalog, cx);
                }
            }
            "comment-edit" => {
                if let Some(id) = self
                    .active_graph()
                    .and_then(|graph| graph.selected_comment.clone())
                {
                    self.begin_comment_edit(&id, cx);
                }
            }
            "comment-delete" => {
                if let Some(id) = self
                    .active_graph()
                    .and_then(|graph| graph.selected_comment.clone())
                {
                    self.delete_comment(&id, cx);
                }
            }
            "comment-sticky" => {
                self.update_selected_comment(
                    |comment| comment.stick_to_nodes = !comment.stick_to_nodes,
                    cx,
                );
            }
            "wire-style-straight" => self.set_selected_wire_style(WireStyle::Straight, cx),
            "wire-style-curved" => self.set_selected_wire_style(WireStyle::Curved, cx),
            "wire-style-orthogonal" => self.set_selected_wire_style(WireStyle::Orthogonal, cx),
            "wire-clear-waypoints" => self.clear_selected_wire_waypoints(cx),
            "wire-delete" => self.delete_selected_wire(cx),
            "node-edit-graph" => {
                if let Some((graph_path, node_id, title)) = self.active_graph().and_then(|graph| {
                    let node = graph
                        .selected_node
                        .as_deref()
                        .and_then(|id| graph.graph.node(id))?;
                    let (_, graph_path) = im_node_definition(node)?;
                    Some((graph_path?, node.id.clone(), node.title.clone()))
                }) {
                    self.open_graph_in_place(graph_path, Some(node_id), Some(title), cx);
                }
            }
            "node-open-graph" => {
                let graph_path = self.active_graph().and_then(|graph| {
                    let node = graph
                        .selected_node
                        .as_deref()
                        .and_then(|id| graph.graph.node(id))?;
                    im_node_definition(node).and_then(|(_, path)| path)
                });
                if let Some(graph_path) = graph_path {
                    if let Some(resolved) = self.resolve_graph_path(&graph_path) {
                        self.open_file(&resolved, cx);
                    } else {
                        self.status = format!("Graph file '{graph_path}' is not in the project");
                    }
                }
            }
            "abstract-save" => {
                self.submit_abstract_contract(AbstractEditorContext::Inspector, window, cx);
            }
            "contract-toggle" => {
                if let Some(definition) = self.inspected_node.clone()
                    && matches!(definition.kind, NodeKind::Script | NodeKind::Graph)
                    && !definition.abstract_node
                {
                    let key = format!("def:{}:{}", definition.name, definition.directory);
                    self.toggle_inspector_concrete_contract(key, &definition, cx);
                } else if let Some((node_id, definition)) = self.active_graph().and_then(|graph| {
                    let node_id = graph.selected_node.clone()?;
                    let node = graph.graph.node(&node_id)?;
                    let definition = node.definition.as_ref()?.clone();
                    (matches!(definition.kind, NodeKind::Script | NodeKind::Graph)
                        && !definition.abstract_node)
                        .then_some((node_id, definition))
                }) {
                    let key = format!("node:{node_id}");
                    self.toggle_inspector_concrete_contract(key, &definition, cx);
                }
            }
            "contract-save" => {
                self.inspector_contract_focused = false;
                self.submit_inspector_concrete_contract(cx);
            }
            "contract-discard" => {
                self.discard_inspector_concrete_contract(cx);
            }
            "abstract-toggle" => {
                if let Some(node_id) = self
                    .active_graph()
                    .and_then(|graph| graph.selected_node.clone())
                {
                    self.toggle_node_abstract(&node_id, cx);
                }
            }
            "run-tests" => {
                if let Some(node_id) = self
                    .active_graph()
                    .and_then(|graph| graph.selected_node.clone())
                {
                    self.start_node_tests(&node_id, cx);
                }
            }
            "open-tests" => {
                if let Some(node_id) = self
                    .active_graph()
                    .and_then(|graph| graph.selected_node.clone())
                {
                    self.open_tests_for_node(&node_id, cx);
                }
            }
            "add-test-case" => {
                if let Some(node_id) = self
                    .active_graph()
                    .and_then(|graph| graph.selected_node.clone())
                {
                    self.add_test_case_for_node(&node_id, cx);
                }
            }
            "agent-session" => {
                self.open_agent_modal(window, cx);
            }
            _ => {}
        }
    }
}

impl SaberApp {
    pub(crate) fn activate_hint_display(
        &mut self,
        entry: &DisplayHint,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(items) = entry.group_items.as_ref() {
            if !items.is_empty()
                && let Some(session) = self.hint_session.as_mut()
            {
                session.active_group = Some(entry.key.clone());
                session.group_cursor = 0;
                session.mode = HintMode::Armed;
            }
            cx.notify();
            return;
        }
        if let Some(action) = entry.action.clone() {
            self.dispatch_hint_action(action, window, cx);
            self.ensure_modal_hint_session();
            cx.notify();
        }
    }

    pub(crate) fn activate_group_item(
        &mut self,
        key: &str,
        action: &HintAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(session) = self.hint_session.as_mut() {
            session.active_group = Some(key.to_string());
            session.mode = HintMode::Armed;
        }
        let action = action.clone();
        self.dispatch_hint_action(action, window, cx);
        self.ensure_modal_hint_session();
        cx.notify();
    }

    pub(crate) fn active_group_details(
        &self,
    ) -> Option<(String, String, Vec<HintSubEntry>, usize)> {
        let session = self.hint_session.as_ref()?;
        let group_key = session.active_group.as_ref()?;
        let display = self.hint_display_entries(session);
        let entry = display.iter().find(|entry| &entry.key == group_key)?;
        let items = entry.group_items.clone()?;
        let cursor = session.group_cursor.min(items.len().saturating_sub(1));
        Some((group_key.clone(), entry.label.clone(), items, cursor))
    }
}
