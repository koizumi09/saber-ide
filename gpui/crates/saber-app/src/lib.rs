//! GPUI shell for the Saber IDE port: Phase 2 app shell and file workflow.

mod abstract_modal;
pub(crate) use abstract_modal::{
    AbstractEditState, AbstractEditorContext, AbstractField, AbstractInspectorEdit,
    ConfirmAbstractState, LanguageSwitchState,
};
mod canvas_input;
mod canvas_ui;
mod catalog_editor;
pub(crate) use catalog_editor::{CatalogFocus, CatalogNodeField, CatalogState, CatalogViewMode};
mod catalog_types;
pub(crate) use catalog_types::CatalogTypeField;
mod catalog_rename;
pub(crate) use catalog_rename::RenameCatalogNodeState;
mod catalog_ui;
mod commands;
mod sidecar;
mod signals_editor;
#[cfg(test)]
pub(crate) use signals_editor::SignalsFocus;
pub(crate) use signals_editor::SignalsState;
mod tests_editor;
pub(crate) use tests_editor::TestsState;
#[cfg(test)]
pub(crate) use tests_editor::{TestExpectation, TestsFocus};
mod edit_actions;
mod fonts;
mod graph_actions;
mod graph_node_modal;
mod hint_modal;
mod hint_mode;
mod hint_ui;
pub(crate) use graph_node_modal::{UseGraphNodeFocus, UseGraphNodeState};
mod icons;
mod input;
mod inspector_ui;
mod intrinsic_picker;
pub(crate) use intrinsic_picker::{BuiltinsState, IntrinsicPickerState};
mod modal_actions;
mod modal_ui;
mod new_node;
pub(crate) use new_node::{NewNodeFocus, NewNodeLanguage, NewNodeState};
mod node_contract_modal;
pub(crate) use node_contract_modal::{EditContractFocus, EditNodeContractState};
mod settings_ui;
mod shell_ui;
mod signal_modal;
pub(crate) use signal_modal::{SignalEditState, SignalField};
mod terminal;
mod text_buffer;
mod text_editor;
mod theme;
mod variable_modal;
pub(crate) use variable_modal::{
    GENERAL_VARIABLE_TYPES, NewVariableState, VariableCategory, VariableField,
};
mod widgets;
mod window_chrome;

#[cfg(test)]
mod tests;

use gpui::prelude::*;
use gpui::{
    AnyElement, App, AppContext, Bounds, Context, CursorStyle, Decorations, DragMoveEvent,
    FocusHandle, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    PathBuilder, PathPromptOptions, Pixels, Point, QuitMode, Render, Rgba, ScrollDelta,
    ScrollEvent, ScrollHandle, TitlebarOptions, Window, WindowBounds, WindowDecorations,
    WindowOptions, canvas, div, point, px, size,
};
use gpui_platform::application;
use icons::material_icon;
use saber_core::agent_node::{
    AgentNodeInput, agent_editable_paths, agent_session_title, compose_agent_prompt,
    prepare_agent_node, validate_agent_node_input,
};
use saber_core::canvas::{
    CanvasComment, CanvasDiagnostic, CanvasGraph, CanvasNode, CanvasNodeKind, CanvasPin, EventMode,
    GRID_SIZE, HEADER_HEIGHT, MAX_VARIABLE_EXEC_PINS, MIN_VARIABLE_EXEC_PINS, PIN_INSET, PinKind,
    PinSide, Vec2, Viewport, WirePoint, WireStyle, create_node_at, dynamic_exec_side_for_builtin,
    layout_pins, pin_absolute_in_graph, pin_absolute_position, pin_relative_position, row_y,
    snap_to_grid, wire_anchor_points, wire_segments,
};
use saber_core::catalog::{basename, normalize_relative_path, parent_directory};
use saber_core::clipboard::{GraphClipboard, copy_selection, paste_clipboard};
use saber_core::comments::{
    COMMENT_BACKGROUND_COLORS, COMMENT_STROKE_COLORS, comment_background_color,
    comment_stroke_color,
};
use saber_core::diagnostics::parse_check_report_diagnostics;
use saber_core::edge_path::{
    ELBOW_CORNER_RADIUS, ElbowSegment, elbow_path_from_anchors, orthogonal_route,
};
use saber_core::excalidraw::{import_excalidraw_graph, serialize_canvas_graph};
use saber_core::graph_file::{
    CreateGraphInput, default_graph_file_name, prepare_new_graph, prepare_new_text_file,
    renamed_relative_path, validate_new_graph_input, validate_new_text_file, validate_rename_file,
};
use saber_core::graph_node::{
    GraphNodeInput, GraphNodeMode, graph_node_for_path, prepare_new_graph_node,
    validate_graph_node_input, validate_new_graph_node_input,
};
use saber_core::graph_signals::parse_graph_signals_detailed;
use saber_core::graph_vars::parse_graph_vars_detailed;
use saber_core::history::SnapshotHistory;
use saber_core::keybindings::{
    KEYBINDING_ACTIONS, KeyEvent, binding_from_event, default_keybindings, event_matches_binding,
    normalize_binding, normalize_keybindings, validate_binding,
};
use saber_core::model::{
    FileEntry, FileKind, NodeDefinition, NodeKind, NodeTestSuite, ProjectModel, Severity, TestCase,
    WorkspaceFiles,
};
use saber_core::navigation::{DirectionKey, find_directional_node};
use saber_core::node_contract::validate_node_contract_edit;
use saber_core::node_edit::{
    add_break_tuple_output, add_exec_pin, add_return_output, add_start_input,
    remove_break_tuple_output, remove_exec_pin, remove_pin, select_event_signal,
    set_callable_frozen, set_event_mode, set_event_name, set_pin_label, set_pin_type,
    sync_callable_reference, sync_event_node, sync_node_from_definition, sync_variable_node,
    update_literal_value,
};
use saber_core::order::default_node_order;
use saber_core::report::{
    format_blame, format_details_summary, parse_test_report, truncate_summary,
};
use saber_core::scaffold::{
    CreateBaseNodeInput, PinInput, PreparedNodeScaffold, catalog_path_for_directory,
    default_language_version, default_script_file_name, prepare_base_node,
    validate_base_node_input,
};
use saber_core::tests_file::{tests_path_for_catalog, update_tests_json};
use saber_core::validation::{
    CanvasGraphVarsContext, SeverityMaps, severity_map_for_graph, validate_canvas_graph,
};
use saber_core::wiring::{
    build_wire, find_best_effort_wire_pairs, normalize_connection, validate_connection_pins,
};
use saber_host::config::{
    AppConfig, EdgeStyle, config_path, load_config, normalize_font_family, save_config,
};
use saber_host::opencode::OpenCodeConnection;
use saber_host::workspace::{
    BackendStatus, TestRunResult, backend_status, builtins_catalog, create_new_text_file,
    delete_file, python_node_docstring, read_text_file, rename_file, run_node_tests,
    rust_node_docstring, scan_workspace, write_text_file,
};
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use terminal::TerminalDock;
use text_buffer::{
    TextField, TokenKind, clamp_cursor, column_offset, delete_next, delete_prev, delete_selection,
    find_matches, highlight_lines, indent_prefix_at, language_for_path, leading_indent_columns,
    line_index_at, line_range_at, line_selection_range_at, line_start_offset, line_texts,
    move_down, move_end, move_home, move_left, move_right, move_up, next_match_index,
    replace_all_matches, replace_range, selection_range, styled_line_spans, word_range_at,
};

use edit_actions::sync_event_node_pins;
use fonts::{
    FontChoice, FontTarget, code_font_family, font_choices, set_active as set_active_fonts,
    ui_font_family,
};
pub(crate) use hint_mode::HintSurface;
use theme::{
    THEME_OPTIONS, ThemeMode, normalize_theme_id, normalize_theme_mode, pin_connected_color,
    pin_disconnected_color, raw_rgb, rgb, rgba, set_active as set_active_theme,
    syntax_comment_color, syntax_keyword_color, syntax_number_color, syntax_operator_color,
    syntax_property_color, syntax_string_color, syntax_type_color,
};
use widgets::*;

const BG: u32 = 0x0f1115;
const PANEL: u32 = 0x151821;
const PANEL_ALT: u32 = 0x1a1f2b;
const CANVAS: u32 = 0x0c0f15;
const BORDER: u32 = 0x262c3a;
const TEXT: u32 = 0xd8deea;
const MUTED: u32 = 0x8c96ab;
const ACCENT: u32 = 0x7c9cff;
const NODE_BG: u32 = 0x1a202c;
const NODE_HEADER: u32 = 0x24304a;
const NODE_SELECTED: u32 = 0x3a4d78;
const DATA_PIN: u32 = 0x6ea8fe;
const GRID: u32 = 0x161c28;
const WARNING: u32 = 0xf2c14e;
const ERROR: u32 = 0xe06c75;
const OK: u32 = 0x7ec699;

#[derive(Clone, Debug)]
struct CommentEdit {
    id: String,
    field: TextField,
}

#[derive(Clone, Debug)]
struct NodeTitleEdit {
    node_id: String,
    field: TextField,
    original_name: String,
    replace_on_type: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum PropertyTarget {
    LiteralValue,
    EventName,
    StartPinName(String),
    StartPinType(String),
    ReturnPinName(String),
    ReturnPinType(String),
    BreakPinLabel(String),
}

#[derive(Clone, Debug)]
struct PropertyEdit {
    node_id: String,
    target: PropertyTarget,
    field: TextField,
}

#[derive(Clone, Debug)]
enum DragState {
    Idle,
    Pan {
        last: Point<Pixels>,
    },
    Node {
        id: String,
        origins: Vec<(String, f32, f32)>,
        start_world: Vec2,
        moved: bool,
    },
    Wire {
        origin_node_id: String,
        origin_pin_id: String,
    },
    Comment {
        id: String,
        origin_x: f32,
        origin_y: f32,
        start_world: Vec2,
        sticky_nodes: Vec<(String, f32, f32)>,
        moved: bool,
    },
    CommentResize {
        id: String,
        start_width: f32,
        start_height: f32,
        start_world: Vec2,
        moved: bool,
    },
    Marquee {
        start_world: Vec2,
        current_world: Vec2,
        additive: bool,
        base_selection: Vec<String>,
        moved: bool,
    },
    Waypoint {
        wire_id: String,
        index: usize,
        moved: bool,
    },
}

#[derive(Clone, Debug)]
struct NodeContextMenu {
    node_id: String,
    x: f32,
    y: f32,
}

#[derive(Clone, Debug)]
struct CanvasContextMenu {
    world: Vec2,
    x: f32,
    y: f32,
}

#[derive(Clone, Debug)]
struct SidebarContextMenu {
    path: String,
    x: f32,
    y: f32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum DocstringState {
    Loading,
    Loaded(Option<String>),
}

#[derive(Clone, Debug)]
enum NodeTestRunState {
    Running,
    Done(Result<TestRunResult, String>),
}

struct GraphState {
    path: String,
    graph: CanvasGraph,
    viewport: Viewport,
    selected_node: Option<String>,
    selected_nodes: Vec<String>,
    selected_wire: Option<String>,
    selected_comment: Option<String>,
    editing_comment: Option<CommentEdit>,
    node_title_edit: Option<NodeTitleEdit>,
    property_edit: Option<PropertyEdit>,
    history: SnapshotHistory<CanvasGraph>,
    pointer_world: Vec2,
    dirty: bool,
    diagnostics: Vec<CanvasDiagnostic>,
    base_diagnostics: Vec<CanvasDiagnostic>,
    check_diagnostics: Vec<CanvasDiagnostic>,
    docstrings: HashMap<String, DocstringState>,
    variables: Vec<saber_core::model::GraphVariableDef>,
    variables_loaded: bool,
    signals: Vec<saber_core::model::GraphSignalDef>,
    signals_loaded: bool,
    overlays: Vec<GraphState>,
    overlay_node_id: Option<String>,
    overlay_node_name: Option<String>,
}

impl GraphState {
    fn any_dirty(&self) -> bool {
        self.dirty || self.overlays.iter().any(GraphState::any_dirty)
    }

    fn active_ref(&self) -> &GraphState {
        self.overlays
            .last()
            .map(GraphState::active_ref)
            .unwrap_or(self)
    }

    fn active_mut(&mut self) -> &mut GraphState {
        if self.overlays.is_empty() {
            self
        } else {
            self.overlays
                .last_mut()
                .expect("checked non-empty")
                .active_mut()
        }
    }

    fn sync_selection(&mut self) {
        let valid: HashSet<String> = self
            .graph
            .nodes
            .iter()
            .map(|node| node.id.clone())
            .collect();
        self.selected_nodes.retain(|id| valid.contains(id));
        if let Some(active) = &self.selected_node {
            if !valid.contains(active) {
                self.selected_node = self.selected_nodes.last().cloned();
            }
        } else {
            self.selected_node = self.selected_nodes.last().cloned();
        }
        if let Some(wire) = &self.selected_wire
            && !self
                .graph
                .wires
                .iter()
                .any(|candidate| candidate.id == *wire)
        {
            self.selected_wire = None;
        }
        if let Some(comment) = &self.selected_comment
            && !self
                .graph
                .comments
                .iter()
                .any(|candidate| candidate.id == *comment)
        {
            self.selected_comment = None;
        }
        if self
            .editing_comment
            .as_ref()
            .is_some_and(|edit| !self.graph.comments.iter().any(|c| c.id == edit.id))
        {
            self.editing_comment = None;
        }
        if self
            .property_edit
            .as_ref()
            .is_some_and(|edit| !self.graph.nodes.iter().any(|node| node.id == edit.node_id))
        {
            self.property_edit = None;
        }
        if self
            .node_title_edit
            .as_ref()
            .is_some_and(|edit| !self.graph.nodes.iter().any(|node| node.id == edit.node_id))
        {
            self.node_title_edit = None;
        }
    }

    fn select_only_node(&mut self, node_id: &str) {
        self.selected_nodes = vec![node_id.to_string()];
        self.selected_node = Some(node_id.to_string());
        self.selected_wire = None;
        self.selected_comment = None;
    }

    fn select_only_comment(&mut self, comment_id: &str) {
        self.selected_nodes.clear();
        self.selected_node = None;
        self.selected_wire = None;
        self.selected_comment = Some(comment_id.to_string());
    }

    fn clear_selection(&mut self) {
        self.selected_nodes.clear();
        self.selected_node = None;
        self.selected_wire = None;
        self.selected_comment = None;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TextFindFocus {
    Query,
    Replace,
}

#[derive(Clone, Debug)]
struct TextFindState {
    query: TextField,
    replacement: TextField,
    focus: TextFindFocus,
}

#[derive(Clone, Debug)]
struct TextState {
    content: String,
    saved_content: String,
    cursor: usize,
    anchor: usize,
    scroll_line: usize,
    mouse_selecting: bool,
    find: Option<TextFindState>,
}

impl TextState {
    fn new(content: String, saved_content: String) -> Self {
        Self {
            content,
            saved_content,
            cursor: 0,
            anchor: 0,
            scroll_line: 0,
            mouse_selecting: false,
            find: None,
        }
    }
}

// GraphState is the dominant active-tab payload; boxing it would add noise
// at every canvas access for no practical memory win.
#[allow(clippy::large_enum_variant)]
enum TabBody {
    Graph(GraphState),
    Text(TextState),
    Catalog(CatalogState),
    Signals(SignalsState),
    Tests(TestsState),
}

struct OpenTab {
    path: String,
    body: TabBody,
    load_error: Option<String>,
}

impl OpenTab {
    fn is_dirty(&self) -> bool {
        match &self.body {
            TabBody::Graph(graph) => graph.any_dirty(),
            TabBody::Text(text) => text.content != text.saved_content,
            TabBody::Catalog(catalog) => catalog.is_dirty(),
            TabBody::Signals(signals) => signals.is_dirty(),
            TabBody::Tests(tests) => tests.is_dirty(),
        }
    }
}

struct ProjectState {
    model: ProjectModel,
    collapsed: HashSet<String>,
    selected_directory: String,
}

#[derive(Clone, Debug)]
enum PendingAction {
    CloseTab(String),
    OpenProject(String),
    DeleteFile(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DirectoryPickerTarget {
    NewGraph,
    NewTextFile,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SettingsField {
    Executable,
    ServerUrl,
    Password,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SettingsSection {
    Appearance,
    Fonts,
    Shortcuts,
    OpenCode,
    General,
}

impl SettingsSection {
    const ALL: [SettingsSection; 5] = [
        SettingsSection::Appearance,
        SettingsSection::Fonts,
        SettingsSection::Shortcuts,
        SettingsSection::OpenCode,
        SettingsSection::General,
    ];

    fn label(self) -> &'static str {
        match self {
            SettingsSection::Appearance => "Appearance",
            SettingsSection::Fonts => "Fonts",
            SettingsSection::Shortcuts => "Shortcuts",
            SettingsSection::OpenCode => "OpenCode",
            SettingsSection::General => "General",
        }
    }
}

#[derive(Clone, Debug)]
struct FontPickerState {
    target: FontTarget,
    query: TextField,
    highlighted: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AgentField {
    Title,
    Prompt,
    Editable,
    Protected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AgentSessionState {
    PromptSubmitted,
    Waiting,
    Succeeded,
    Failed,
}

#[derive(Clone, Debug)]
struct AgentSessionEntry {
    title: String,
    session_id: String,
    server_url: Option<String>,
    frontend_url: Option<String>,
    state: AgentSessionState,
    outcome: Option<String>,
    message: Option<String>,
    connection: OpenCodeConnection,
}

enum Modal {
    Confirm {
        message: String,
        action: PendingAction,
    },
    OpenProject {
        path: TextField,
        error: Option<String>,
    },
    NewProject {
        parent: TextField,
        name: TextField,
        focus_name: bool,
        error: Option<String>,
    },
    NewGraph {
        name: TextField,
        file_name: TextField,
        directory: TextField,
        focus: u8,
        file_name_touched: bool,
        error: Option<String>,
    },
    NewTextFile {
        file_name: TextField,
        directory: TextField,
        focus: u8,
        error: Option<String>,
    },
    NewNode(NewNodeState),
    EditAbstract(Box<AbstractEditState>),
    EditContract(Box<EditNodeContractState>),
    ConfirmAbstractRegenerate(Box<ConfirmAbstractState>),
    ConfirmLanguageSwitch(Box<LanguageSwitchState>),
    UseGraphNode(UseGraphNodeState),
    NewVariable(NewVariableState),
    Signal(SignalEditState),
    RenameCatalogNode(Box<RenameCatalogNodeState>),
    RenameFile {
        path: String,
        name: TextField,
        error: Option<String>,
    },
    Settings,
    AgentSession {
        title: TextField,
        prompt: TextField,
        editable_paths: TextField,
        protected_paths: TextField,
        focus: AgentField,
        autonomous: bool,
        target_title: String,
        error: Option<String>,
    },
    Sessions,
    Output {
        title: String,
        ok: bool,
        lines: Vec<String>,
    },
    OpenInExcalidraw {
        source_path: String,
        snapshot_path: String,
        browser_error: Option<String>,
    },
    NodeSearch {
        mode: SearchMode,
        query: TextField,
        selected: usize,
        world: Vec2,
        screen: Vec2,
    },
    IntrinsicPicker(IntrinsicPickerState),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SearchMode {
    Insert,
    Select,
}

pub struct SaberApp {
    project: Option<ProjectState>,
    tabs: Vec<OpenTab>,
    active_tab: Option<usize>,
    config: AppConfig,
    persist_config: bool,
    backend: BackendStatus,
    drag: DragState,
    canvas_origin: Rc<Cell<Vec2>>,
    canvas_size: Rc<Cell<Vec2>>,
    text_editor_origin: Rc<Cell<Vec2>>,
    text_editor_size: Rc<Cell<Vec2>>,
    focus_handle: FocusHandle,
    status: String,
    menu_open: bool,
    diagnostics_open: bool,
    modal: Option<Modal>,
    job_running: bool,
    clipboard: GraphClipboard,
    context_menu: Option<NodeContextMenu>,
    canvas_context_menu: Option<CanvasContextMenu>,
    sidebar_context_menu: Option<SidebarContextMenu>,
    terminal: TerminalDock,
    settings_executable: TextField,
    settings_server_url: TextField,
    settings_password: TextField,
    settings_focus: SettingsField,
    settings_section: SettingsSection,
    available_fonts: Vec<String>,
    font_picker: Option<FontPickerState>,
    font_picker_scroll: ScrollHandle,
    recording_binding: Option<String>,
    binding_error: Option<String>,
    settings_testing: bool,
    settings_status: Option<(bool, String)>,
    agent_sessions: Vec<AgentSessionEntry>,
    agent_creating: bool,
    new_node_submitting: bool,
    builtins: BuiltinsState,
    node_test_runs: HashMap<String, NodeTestRunState>,
    sidebar_file_menu: Option<String>,
    explorer_filter: hint_mode::SectionFilter,
    node_filter: hint_mode::SectionFilter,
    variables_filter: hint_mode::SectionFilter,
    inspector_filter: hint_mode::SectionFilter,
    hovered_control: Option<String>,
    hovered_comment: Option<String>,
    inspected_node: Option<NodeDefinition>,
    inspector_contract_edit: Option<AbstractInspectorEdit>,
    inspector_contract_focused: bool,
    sidebar_drag_world: Option<Vec2>,
    variables_panel_collapsed: bool,
    nodes_panel_collapsed: bool,
    hint_session: Option<hint_mode::HintSession>,
    section_palette: Option<hint_mode::SectionPalette>,
}

fn fixture_root() -> String {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../tests/fixtures/project")
        .to_string_lossy()
        .to_string()
}

fn project_display_name(root: &str) -> String {
    let trimmed = root.trim_end_matches(['/', '\\']);
    basename(trimmed)
}

fn scan_project_model(root: &str) -> Result<ProjectModel, String> {
    let files = scan_workspace(root)?;
    let entries: Vec<FileEntry> = files
        .entries
        .iter()
        .map(|entry| FileEntry {
            relative_path: entry.relative_path.clone(),
            name: entry.name.clone(),
            kind: if entry.kind == "dir" {
                FileKind::Dir
            } else {
                FileKind::File
            },
        })
        .collect();
    let workspace = WorkspaceFiles {
        root: files.root.clone(),
        entries,
    };
    Ok(saber_core::catalog::load_project_model(
        &workspace,
        |relative| read_text_file(&files.root, relative),
    ))
}

fn sidecar_path(graph_path: &str, suffix: &str) -> String {
    let base = graph_path.strip_suffix(".excalidraw").unwrap_or(graph_path);
    format!("{base}{suffix}")
}

static ENTITY_COUNTER: AtomicU64 = AtomicU64::new(1);

fn graph_id_in_use(graph: &CanvasGraph, id: &str) -> bool {
    graph
        .nodes
        .iter()
        .any(|node| node.id == id || node.pins.iter().any(|pin| pin.id == id))
        || graph.wires.iter().any(|wire| wire.id == id)
        || graph.comments.iter().any(|comment| comment.id == id)
}

fn new_entity_id(graph: &CanvasGraph, prefix: &str) -> String {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or_default();
    loop {
        let counter = ENTITY_COUNTER.fetch_add(1, Ordering::Relaxed);
        let id = format!("{prefix}-{stamp:x}{counter:x}");
        if !graph_id_in_use(graph, &id) {
            return id;
        }
    }
}

fn graph_history_key(graph: &CanvasGraph) -> String {
    serde_json::to_string(graph).unwrap_or_default()
}

fn now_millis() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs_f64() * 1000.0)
        .unwrap_or_default()
}

fn new_graph_history(graph: &CanvasGraph) -> SnapshotHistory<CanvasGraph> {
    SnapshotHistory::new(graph.clone(), graph_history_key, 120, 900.0, now_millis)
}

fn point_segment_distance(point: Vec2, start: Vec2, end: Vec2) -> f32 {
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let length_sq = dx * dx + dy * dy;
    if length_sq <= f32::EPSILON {
        return ((point.x - start.x).powi(2) + (point.y - start.y).powi(2)).sqrt();
    }
    let t = (((point.x - start.x) * dx + (point.y - start.y) * dy) / length_sq).clamp(0.0, 1.0);
    let projection = Vec2::new(start.x + t * dx, start.y + t * dy);
    ((point.x - projection.x).powi(2) + (point.y - projection.y).powi(2)).sqrt()
}

fn sample_wire_polyline(graph: &CanvasGraph, wire: &saber_core::canvas::CanvasWire) -> Vec<Vec2> {
    let anchors = wire_anchor_points(graph, wire);
    if anchors.len() < 2 {
        return anchors;
    }
    match wire.style {
        WireStyle::Straight => anchors,
        WireStyle::Orthogonal => {
            let source = anchors[0];
            let target = *anchors.last().expect("at least two anchors");
            let waypoints = &anchors[1..anchors.len() - 1];
            orthogonal_route(source, waypoints, target)
        }
        WireStyle::Curved => {
            let segments = wire_segments(graph, wire);
            let mut points = Vec::new();
            for segment in segments {
                let steps = 10;
                for step in 0..=steps {
                    let t = step as f32 / steps as f32;
                    let one_minus = 1.0 - t;
                    let x = one_minus.powi(3) * segment.start.x
                        + 3.0 * one_minus.powi(2) * t * segment.c1.x
                        + 3.0 * one_minus * t * t * segment.c2.x
                        + t.powi(3) * segment.end.x;
                    let y = one_minus.powi(3) * segment.start.y
                        + 3.0 * one_minus.powi(2) * t * segment.c1.y
                        + 3.0 * one_minus * t * t * segment.c2.y
                        + t.powi(3) * segment.end.y;
                    if points.last().is_none_or(|last: &Vec2| {
                        (last.x - x).abs() > 0.01 || (last.y - y).abs() > 0.01
                    }) {
                        points.push(Vec2::new(x, y));
                    }
                }
            }
            points
        }
    }
}

fn wire_hit_distance(
    graph: &CanvasGraph,
    wire: &saber_core::canvas::CanvasWire,
    point: Vec2,
) -> f32 {
    let points = sample_wire_polyline(graph, wire);
    if points.len() < 2 {
        return f32::MAX;
    }
    points
        .windows(2)
        .map(|pair| point_segment_distance(point, pair[0], pair[1]))
        .fold(f32::MAX, f32::min)
}

fn fresh_entity_id(base: &CanvasGraph, prefix: &str, reserved: &mut HashSet<String>) -> String {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or_default();
    loop {
        let counter = ENTITY_COUNTER.fetch_add(1, Ordering::Relaxed);
        let id = format!("{prefix}-{stamp:x}{counter:x}");
        if !graph_id_in_use(base, &id) && reserved.insert(id.clone()) {
            return id;
        }
    }
}

fn nearest_point_on_polyline(polyline: &[Vec2], point: Vec2) -> Option<(Vec2, f32)> {
    if polyline.len() < 2 {
        return None;
    }
    let mut best: Option<(Vec2, f32, f32)> = None;
    for (index, pair) in polyline.windows(2).enumerate() {
        let start = pair[0];
        let end = pair[1];
        let dx = end.x - start.x;
        let dy = end.y - start.y;
        let length_sq = dx * dx + dy * dy;
        let t = if length_sq <= f32::EPSILON {
            0.0
        } else {
            (((point.x - start.x) * dx + (point.y - start.y) * dy) / length_sq).clamp(0.0, 1.0)
        };
        let projected = Vec2::new(start.x + t * dx, start.y + t * dy);
        let distance = ((point.x - projected.x).powi(2) + (point.y - projected.y).powi(2)).sqrt();
        let parameter = index as f32 + t;
        if best.is_none_or(|(_, _, best_distance)| distance < best_distance) {
            best = Some((projected, parameter, distance));
        }
    }
    best.map(|(projected, parameter, _)| (projected, parameter))
}

fn nearest_wire_projection(
    graph: &CanvasGraph,
    wire: &saber_core::canvas::CanvasWire,
    point: Vec2,
) -> Option<(Vec2, usize)> {
    let polyline = sample_wire_polyline(graph, wire);
    let (projected, hit_parameter) = nearest_point_on_polyline(&polyline, point)?;
    let mut insert_index = 0usize;
    for waypoint in &wire.waypoints {
        let waypoint_point = Vec2::new(waypoint.x, waypoint.y);
        if nearest_point_on_polyline(&polyline, waypoint_point)
            .is_some_and(|(_, parameter)| parameter < hit_parameter)
        {
            insert_index += 1;
        }
    }
    Some((projected, insert_index.min(wire.waypoints.len())))
}

fn im_node_definition(node: &CanvasNode) -> Option<(Option<String>, Option<String>)> {
    let definition = node.definition.as_ref()?;
    Some((definition.script.clone(), definition.graph.clone()))
}

fn parse_hex_rgb(value: &str) -> Option<u32> {
    let trimmed = value.trim().trim_start_matches('#');
    let expanded = if trimmed.len() == 3 {
        trimmed
            .chars()
            .map(|ch| format!("{ch}{ch}"))
            .collect::<String>()
    } else {
        trimmed.to_string()
    };
    if expanded.len() == 6 {
        u32::from_str_radix(&expanded, 16).ok()
    } else {
        None
    }
}

fn with_alpha(rgb_value: u32, alpha: u8) -> u32 {
    ((rgb_value & 0x00ff_ffff) << 8) | alpha as u32
}

fn comment_stroke_rgb(comment: &CanvasComment) -> u32 {
    let value = comment_stroke_color(comment);
    parse_hex_rgb(&value).unwrap_or(if comment.kind == "area" {
        0xc99a2e
    } else {
        0xffe19a
    })
}

fn comment_background_rgba(comment: &CanvasComment) -> Option<u32> {
    let value = comment_background_color(comment);
    if value.eq_ignore_ascii_case("transparent") || value.eq_ignore_ascii_case("none") {
        return None;
    }
    let base = parse_hex_rgb(&value)?;
    let alpha = if comment.kind == "area" { 38 } else { 56 };
    Some(with_alpha(base, alpha))
}

fn issue_diagnostic(issue: &saber_core::model::NodeIssue) -> CanvasDiagnostic {
    CanvasDiagnostic {
        code: issue.code.clone(),
        message: issue.message.clone(),
        severity: match issue.severity {
            saber_core::model::IssueSeverity::Error => Severity::Error,
            saber_core::model::IssueSeverity::Warning => Severity::Warning,
        },
        element_id: None,
        structured: None,
    }
}

fn strip_sidecar_diagnostics(mut diagnostics: Vec<CanvasDiagnostic>) -> Vec<CanvasDiagnostic> {
    diagnostics.retain(|diagnostic| {
        !diagnostic.message.starts_with("flow.vars:")
            && !diagnostic.message.starts_with("flow.signals:")
    });
    diagnostics
}

#[allow(clippy::too_many_arguments)] // Mirrors the validation context; call sites pass GraphState fields directly.
fn recompute_graph_diagnostics(
    project: Option<&ProjectModel>,
    path: &str,
    graph: &CanvasGraph,
    base: &[CanvasDiagnostic],
    check: &[CanvasDiagnostic],
    variables: &[saber_core::model::GraphVariableDef],
    variables_loaded: bool,
    signals: &[saber_core::model::GraphSignalDef],
    signals_loaded: bool,
) -> Vec<CanvasDiagnostic> {
    let context = CanvasGraphVarsContext {
        variables,
        loaded: variables_loaded,
        signals: if signals_loaded { Some(signals) } else { None },
        signals_loaded,
    };
    let mut diagnostics: Vec<CanvasDiagnostic> = base.to_vec();
    diagnostics.extend(validate_canvas_graph(
        graph,
        project,
        Some(path),
        Some(&context),
    ));
    diagnostics.extend(check.to_vec());
    diagnostics
}

fn docstring_key(definition: &NodeDefinition) -> Option<String> {
    if definition.kind != saber_core::model::NodeKind::Script {
        return None;
    }
    let language = definition.language.as_deref()?;
    if language != "python" && language != "rust" {
        return None;
    }
    let script = definition.script.as_deref()?.trim();
    if script.is_empty() {
        return None;
    }
    Some(format!("{language}:{script}:{}", definition.name))
}

fn node_test_key(definition: &NodeDefinition) -> Option<String> {
    let catalog_path = definition.catalog_path.as_deref()?;
    Some(format!("{catalog_path}::{}", definition.name))
}

/// Node tests apply to concrete executable node definitions: non-abstract
/// scripts and compiler built-in primitives (runtime `.tests` supports both).
pub(crate) fn can_run_node_tests(definition: &NodeDefinition) -> bool {
    !definition.abstract_node && matches!(definition.kind, NodeKind::Script | NodeKind::Primitive)
}

fn find_test_suite<'a>(
    model: &'a ProjectModel,
    definition: &NodeDefinition,
) -> Option<&'a NodeTestSuite> {
    let catalog_path = definition.catalog_path.as_deref()?;
    let tests_path = tests_path_for_catalog(catalog_path);
    model.test_suites.iter().find(|suite| {
        suite.node_name == definition.name
            && (suite.tests_path == tests_path || suite.catalog_path == catalog_path)
    })
}

fn default_test_value(ty: &str) -> serde_json::Value {
    match ty.trim().to_ascii_lowercase().as_str() {
        "int" | "int64" | "i64" | "u64" | "i32" | "u32" => serde_json::json!(0),
        "float" | "float64" | "f64" | "f32" | "double" => serde_json::json!(0.0),
        "bool" | "boolean" => serde_json::json!(false),
        "string" | "str" | "text" => serde_json::json!(""),
        _ => serde_json::Value::Null,
    }
}

fn default_test_case(definition: &NodeDefinition, index: usize) -> TestCase {
    let mut inputs = serde_json::Map::new();
    for pin in &definition.inputs {
        inputs.insert(pin.name.clone(), default_test_value(&pin.data_type));
    }
    let mut outputs = serde_json::Map::new();
    for pin in &definition.outputs {
        outputs.insert(pin.name.clone(), default_test_value(&pin.data_type));
    }
    TestCase {
        name: format!("case {}", index + 1),
        inputs,
        outputs: Some(outputs),
        raises: None,
        error: None,
    }
}

fn summarize_test_case(case: &TestCase) -> String {
    let mut parts = Vec::new();
    if !case.inputs.is_empty() {
        parts.push(format!(
            "in {}",
            serde_json::to_string(&case.inputs).unwrap_or_default()
        ));
    } else {
        parts.push("in {}".into());
    }
    if let Some(outputs) = &case.outputs {
        parts.push(format!(
            "out {}",
            serde_json::to_string(outputs).unwrap_or_default()
        ));
    } else if let Some(raises) = &case.raises {
        let mut text = String::from("raises");
        if let Some(kind) = &raises.raise_type {
            text.push(' ');
            text.push_str(kind);
        }
        if let Some(message) = &raises.message_contains {
            text.push_str(&format!(" containing '{message}'"));
        }
        parts.push(text);
    } else if let Some(error) = &case.error {
        parts.push(match &error.message_contains {
            Some(message) => format!("error containing '{message}'"),
            None => "error".into(),
        });
    }
    format!("{} · {}", case.name, parts.join(" · "))
}

fn brief_json(value: Option<&serde_json::Value>, max_chars: usize) -> String {
    match value {
        None => "—".into(),
        Some(value) => {
            let text = serde_json::to_string(value).unwrap_or_else(|_| value.to_string());
            truncate_summary(&text, max_chars)
        }
    }
}

/// Structured error detail lines shared by the Node Tests output modal and the
/// inspector's inline test results.
#[allow(clippy::too_many_arguments)]
pub(crate) fn format_test_error_lines(
    category: Option<&str>,
    code: Option<&str>,
    error_type: Option<&str>,
    blame: Option<&saber_core::canvas::CanvasBlame>,
    details: Option<&serde_json::Value>,
    trace: Option<&str>,
    stack: Option<&str>,
) -> Vec<String> {
    let clean = |value: Option<&str>| {
        value
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_string)
    };
    let mut lines = Vec::new();
    let category = clean(category);
    let code = clean(code);
    let error_type = clean(error_type);
    let mut label = String::new();
    if let Some(category) = category.as_deref() {
        label.push_str(category);
    }
    if let Some(code) = code.as_deref() {
        if !label.is_empty() {
            label.push_str(" · ");
        }
        label.push_str(code);
    }
    if let Some(error_type) = error_type
        .as_deref()
        .filter(|value| code.as_deref() != Some(*value))
    {
        if !label.is_empty() {
            label.push_str(" · ");
        }
        label.push_str(error_type);
    }
    if !label.is_empty() {
        lines.push(format!("error: {label}"));
    }
    if let Some(blame) = blame.and_then(format_blame) {
        lines.push(format!("blame: {blame}"));
    }
    if let Some(details) = details.and_then(|details| format_details_summary(details, 200)) {
        lines.push(format!("details: {details}"));
    }
    if let Some(trace) = clean(trace) {
        lines.push(format!(
            "trace: {}",
            truncate_summary(&trace.replace('\n', " ⏎ "), 240)
        ));
    } else if let Some(stack) = clean(stack) {
        lines.push(format!(
            "stack: {}",
            truncate_summary(&stack.replace('\n', " ⏎ "), 240)
        ));
    }
    lines
}

pub(crate) fn format_test_case_io(case: &saber_core::report::NodeTestCaseResult) -> Option<String> {
    if case.passed() || (case.expected.is_none() && case.actual.is_none()) {
        return None;
    }
    Some(format!(
        "expected: {} · actual: {}",
        brief_json(case.expected.as_ref(), 110),
        brief_json(case.actual.as_ref(), 110)
    ))
}

fn format_node_tests_result(result: Result<TestRunResult, String>) -> (bool, Vec<String>) {
    match result {
        Err(error) => (false, vec![format!("Node tests error: {error}")]),
        Ok(result) => {
            let mut lines = Vec::new();
            if let Some(message) = &result.message {
                lines.push(message.clone());
            }
            if let Some(report) = &result.report {
                let summary = parse_test_report(report);
                for error in &summary.errors {
                    lines.push(format!("error: {error}"));
                }
                for suite in &summary.nodes {
                    lines.push(format!(
                        "{}: {} ({:.1} ms)",
                        suite.node, suite.status, suite.duration_ms
                    ));
                    if let Some(message) = suite
                        .message
                        .as_deref()
                        .map(str::trim)
                        .filter(|text| !text.is_empty())
                    {
                        lines.push(format!("  {message}"));
                    }
                    for detail in format_test_error_lines(
                        suite.category.as_deref(),
                        suite.code.as_deref(),
                        suite.error_type.as_deref(),
                        suite.blame.as_ref(),
                        suite.details.as_ref(),
                        suite.trace.as_deref(),
                        suite.stack.as_deref(),
                    ) {
                        lines.push(format!("  {detail}"));
                    }
                    for case in &suite.cases {
                        match case
                            .message
                            .as_deref()
                            .map(str::trim)
                            .filter(|text| !text.is_empty())
                        {
                            Some(message) => {
                                lines.push(format!("  {} {}: {message}", case.status, case.name))
                            }
                            None => lines.push(format!("  {} {}", case.status, case.name)),
                        }
                        if let Some(io) = format_test_case_io(case) {
                            lines.push(format!("    {io}"));
                        }
                        for detail in format_test_error_lines(
                            case.category.as_deref(),
                            case.code.as_deref(),
                            case.error_type.as_deref(),
                            case.blame.as_ref(),
                            case.details.as_ref(),
                            case.trace.as_deref(),
                            case.stack.as_deref(),
                        ) {
                            lines.push(format!("    {detail}"));
                        }
                        if case.setup_error {
                            lines.push("    setup error".into());
                        }
                    }
                }
                if lines.is_empty()
                    && let Ok(pretty) = serde_json::to_string_pretty(report)
                {
                    lines.extend(pretty.lines().map(str::to_string));
                }
            }
            if !result.stderr.trim().is_empty() {
                lines.push("--- stderr ---".into());
                lines.extend(result.stderr.lines().map(str::to_string));
            }
            if !result.stdout.trim().is_empty() {
                lines.push("--- stdout ---".into());
                lines.extend(result.stdout.lines().map(str::to_string));
            }
            if lines.is_empty() {
                lines.push(if result.ok {
                    "Node tests passed.".into()
                } else {
                    format!("Node tests failed (exit code {:?})", result.exit_code)
                });
            }
            (result.ok, lines)
        }
    }
}

fn build_graph_state_from_raw(
    root_dir: &str,
    model: &ProjectModel,
    path: &str,
    raw: serde_json::Value,
) -> GraphState {
    let vars_path = sidecar_path(path, ".vars");
    let vars_raw = read_text_file(root_dir, &vars_path).ok();
    let vars = parse_graph_vars_detailed(vars_raw.as_deref());
    let signals_path = sidecar_path(path, ".signals");
    let signals_raw = read_text_file(root_dir, &signals_path).ok();
    let signals = parse_graph_signals_detailed(signals_raw.as_deref());
    let imported = import_excalidraw_graph(
        &raw,
        Some(model),
        if signals.loaded {
            &signals.signals
        } else {
            &[]
        },
        if vars.loaded { &vars.variables } else { &[] },
    );
    let mut base: Vec<CanvasDiagnostic> = imported.diagnostics;
    base.extend(vars.issues.iter().map(issue_diagnostic));
    base.extend(signals.issues.iter().map(issue_diagnostic));
    let viewport = Viewport {
        zoom: 0.62,
        pan: Vec2::new(16.0, 24.0),
    };
    let history = new_graph_history(&imported.graph);
    let mut graph_state = GraphState {
        path: path.to_string(),
        graph: imported.graph,
        viewport,
        selected_node: None,
        selected_nodes: Vec::new(),
        selected_wire: None,
        selected_comment: None,
        editing_comment: None,
        node_title_edit: None,
        property_edit: None,
        history,
        pointer_world: Vec2::new(420.0, 260.0),
        dirty: false,
        diagnostics: Vec::new(),
        base_diagnostics: base,
        check_diagnostics: Vec::new(),
        docstrings: HashMap::new(),
        variables: vars.variables,
        variables_loaded: vars.loaded,
        signals: signals.signals,
        signals_loaded: signals.loaded,
        overlays: Vec::new(),
        overlay_node_id: None,
        overlay_node_name: None,
    };
    graph_state.diagnostics = recompute_graph_diagnostics(
        Some(model),
        path,
        &graph_state.graph,
        &graph_state.base_diagnostics,
        &graph_state.check_diagnostics,
        &graph_state.variables,
        graph_state.variables_loaded,
        &graph_state.signals,
        graph_state.signals_loaded,
    );
    graph_state
}

fn load_graph_state_from_disk(
    root_dir: &str,
    model: &ProjectModel,
    path: &str,
) -> Result<GraphState, String> {
    let text = read_text_file(root_dir, path)?;
    let raw = serde_json::from_str::<serde_json::Value>(&text)
        .map_err(|error| format!("Invalid Excalidraw JSON: {error}"))?;
    Ok(build_graph_state_from_raw(root_dir, model, path, raw))
}

fn default_file_name_for_graph(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        String::new()
    } else {
        format!("{trimmed}.excalidraw")
    }
}

/// Format a run trace JSONL stream into concise summary lines (pure helper for
/// future Run trace UI; not wired into the terminal dock yet).
#[allow(dead_code)]
fn format_trace_summary(trace_jsonl: &str) -> Vec<String> {
    let mut lines = Vec::new();
    for line in trace_jsonl.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) else {
            lines.push(trimmed.to_string());
            continue;
        };
        let kind = value
            .get("kind")
            .and_then(|value| value.as_str())
            .unwrap_or("event");
        let node = value
            .get("nodeName")
            .or_else(|| value.get("node"))
            .and_then(|value| value.as_str());
        let event = value
            .get("event")
            .or_else(|| value.get("name"))
            .and_then(|value| value.as_str());
        let mut parts = vec![kind.to_string()];
        if let Some(node) = node {
            parts.push(node.to_string());
        }
        if let Some(event) = event {
            parts.push(event.to_string());
        }
        lines.push(parts.join(" · "));
    }
    lines
}

fn split_agent_paths(value: &str) -> Vec<String> {
    let mut paths = Vec::new();
    for item in value.split(',') {
        let trimmed = item.trim();
        if trimmed.is_empty() || paths.iter().any(|existing| existing == trimmed) {
            continue;
        }
        paths.push(trimmed.to_string());
    }
    paths
}

/// Default agent-session fields for the active graph and optional selected node.
/// Script nodes edit the script plus tests sidecar and protect the catalog
/// contract; graph nodes edit their graph file and protect the catalog contract.
fn agent_defaults_for_graph(
    graph_path: &str,
    node: Option<&CanvasNode>,
) -> (String, Vec<String>, Vec<String>) {
    if let Some(node) = node {
        match node.kind {
            CanvasNodeKind::Script => {
                if let Some(definition) = &node.definition {
                    let title = format!("Saber · edit node {}", definition.name);
                    let mut editable = Vec::new();
                    if let Some(script) = definition.script.as_deref() {
                        editable.push(script.to_string());
                    }
                    if let Some(catalog) = definition.catalog_path.as_deref() {
                        let tests = tests_path_for_catalog(catalog);
                        if !editable.contains(&tests) {
                            editable.push(tests);
                        }
                    }
                    if editable.is_empty() {
                        editable.push(graph_path.to_string());
                    }
                    let mut protected = Vec::new();
                    if let Some(contract) = definition
                        .fragment_path
                        .as_deref()
                        .or(definition.catalog_path.as_deref())
                        && !editable.iter().any(|path| path == contract)
                    {
                        protected.push(contract.to_string());
                    }
                    return (title, editable, protected);
                }
            }
            CanvasNodeKind::Graph => {
                if let Some(definition) = &node.definition {
                    let title = format!("Saber · edit graph {}", definition.name);
                    let mut editable: Vec<String> = definition.graph.iter().cloned().collect();
                    if editable.is_empty() {
                        editable.push(graph_path.to_string());
                    }
                    let mut protected = Vec::new();
                    if let Some(contract) = definition
                        .fragment_path
                        .as_deref()
                        .or(definition.catalog_path.as_deref())
                        && !editable.iter().any(|path| path == contract)
                    {
                        protected.push(contract.to_string());
                    }
                    return (title, editable, protected);
                }
            }
            _ => {}
        }
    }
    (
        format!("Saber · edit graph {}", basename(graph_path)),
        vec![graph_path.to_string()],
        Vec::new(),
    )
}

#[allow(clippy::too_many_arguments)]
fn compose_agent_session_prompt(
    root: &str,
    context: &str,
    editable: &[String],
    protected: &[String],
    prompt: &str,
    autonomous: bool,
) -> String {
    let editable_text = if editable.is_empty() {
        "(none — read-only session)".to_string()
    } else {
        editable
            .iter()
            .map(|path| format!("- {path}"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let protected_text = if protected.is_empty() {
        "(none)".to_string()
    } else {
        protected
            .iter()
            .map(|path| format!("- {path}"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    [
        "You are working inside a Saber Foundry project.".to_string(),
        String::new(),
        format!("Project root: {root}"),
        format!("Context: {context}"),
        String::new(),
        "Files you are allowed to edit:".to_string(),
        editable_text,
        String::new(),
        "Protected files (do NOT edit):".to_string(),
        protected_text,
        String::new(),
        "Hard constraints:".to_string(),
        "- Only edit the allowed files listed above.".to_string(),
        "- Shell access is disabled; do not attempt to run commands.".to_string(),
        "- Preserve unrelated catalog entries, graph nodes, and tests.".to_string(),
        String::new(),
        "Task:".to_string(),
        prompt.trim().to_string(),
        String::new(),
        "Mode:".to_string(),
        if autonomous {
            "Make the requested changes completely autonomously in one pass. Do not ask the user questions; make reasonable assumptions and finish the implementation and tests."
                .to_string()
        } else {
            "Work with the user interactively. If the requirements are ambiguous, ask clarifying questions in this session before making major assumptions."
                .to_string()
        },
    ]
    .join("\n")
}

#[allow(clippy::too_many_arguments)]
fn agent_modal_restore(
    title: TextField,
    prompt: TextField,
    editable_paths: TextField,
    protected_paths: TextField,
    focus: AgentField,
    autonomous: bool,
    target_title: String,
    error: String,
) -> Modal {
    Modal::AgentSession {
        title,
        prompt,
        editable_paths,
        protected_paths,
        focus,
        autonomous,
        target_title,
        error: Some(error),
    }
}

fn merge_default_keybindings(existing: BTreeMap<String, String>) -> BTreeMap<String, String> {
    let raw = serde_json::to_value(&existing).ok();
    normalize_keybindings(raw.as_ref()).into_iter().collect()
}

impl SaberApp {
    /// Deterministic fixture-backed constructor used by the visual test harness.
    pub fn new(cx: &mut Context<Self>) -> Self {
        let mut app = Self::empty(false, cx);
        if let Err(error) = app.load_project_root(&fixture_root()) {
            app.status = format!("Could not load fixture project: {error}");
        } else {
            app.open_file("reference.excalidraw", cx);
        }
        app.status = "Ready · drag background to select · Alt/middle-drag pan · scroll to zoom · drag a node".into();
        app
    }

    /// Production constructor: optional startup path, else last project from config.
    pub fn open_startup(cx: &mut Context<Self>, startup: Option<String>) -> Self {
        let mut app = Self::empty(true, cx);
        let target = startup.or_else(|| app.config.last_project.clone());
        if let Some(root) = target {
            if let Err(error) = app.load_project_root(&root) {
                app.status = format!("Could not open project '{root}': {error}");
                app.modal = Some(Modal::OpenProject {
                    path: TextField::new(root),
                    error: Some(error),
                });
            }
        } else {
            app.status = "Open or create a project to get started".into();
        }
        app
    }

    fn empty(persist_config: bool, cx: &mut Context<Self>) -> Self {
        let mut config = if persist_config {
            load_config()
        } else {
            AppConfig::default()
        };
        config.normalize();
        config.theme = normalize_theme_id(&config.theme).to_string();
        config.theme_mode = normalize_theme_mode(&config.theme_mode)
            .as_str()
            .to_string();
        set_active_theme(&config.theme, normalize_theme_mode(&config.theme_mode));
        set_active_fonts(&config.ui_font, &config.code_font);
        config.keybindings = merge_default_keybindings(config.keybindings);
        let initial_connection = config.opencode_connection();
        let backend = backend_status();
        Self {
            project: None,
            tabs: Vec::new(),
            active_tab: None,
            config,
            persist_config,
            backend,
            drag: DragState::Idle,
            canvas_origin: Rc::new(Cell::new(Vec2::default())),
            canvas_size: Rc::new(Cell::new(Vec2::new(700.0, 520.0))),
            text_editor_origin: Rc::new(Cell::new(Vec2::default())),
            text_editor_size: Rc::new(Cell::new(Vec2::new(0.0, 0.0))),
            focus_handle: cx.focus_handle(),
            status: "Ready".into(),
            menu_open: false,
            diagnostics_open: false,
            modal: None,
            job_running: false,
            clipboard: GraphClipboard::default(),
            context_menu: None,
            canvas_context_menu: None,
            sidebar_context_menu: None,
            terminal: TerminalDock::new(),
            settings_executable: TextField::new(
                initial_connection
                    .executable
                    .unwrap_or_else(|| "opencode".into()),
            ),
            settings_server_url: TextField::new(initial_connection.server_url.unwrap_or_default()),
            settings_password: TextField::new(initial_connection.password.unwrap_or_default()),
            settings_focus: SettingsField::Executable,
            settings_section: SettingsSection::Appearance,
            available_fonts: cx.text_system().all_font_names(),
            font_picker: None,
            font_picker_scroll: ScrollHandle::new(),
            recording_binding: None,
            binding_error: None,
            settings_testing: false,
            settings_status: None,
            agent_sessions: Vec::new(),
            agent_creating: false,
            new_node_submitting: false,
            builtins: BuiltinsState::NotLoaded,
            node_test_runs: HashMap::new(),
            sidebar_file_menu: None,
            explorer_filter: hint_mode::SectionFilter::new(),
            node_filter: hint_mode::SectionFilter::new(),
            variables_filter: hint_mode::SectionFilter::new(),
            inspector_filter: hint_mode::SectionFilter::new(),
            hovered_control: None,
            hovered_comment: None,
            inspected_node: None,
            inspector_contract_edit: None,
            inspector_contract_focused: false,
            sidebar_drag_world: None,
            variables_panel_collapsed: false,
            nodes_panel_collapsed: false,
            hint_session: None,
            section_palette: None,
        }
    }

    fn save_config_best_effort(&mut self) {
        if !self.persist_config {
            return;
        }
        if let Err(error) = save_config(&self.config) {
            self.status = format!("Config save failed: {error}");
        }
    }

    fn load_project_root(&mut self, root: &str) -> Result<(), String> {
        let model = scan_project_model(root)?;
        let canonical_root = model.root.clone();
        self.project = Some(ProjectState {
            model,
            collapsed: HashSet::new(),
            selected_directory: String::new(),
        });
        self.config.add_recent_project(&canonical_root);
        self.save_config_best_effort();
        self.reload_all_graph_diagnostics(true);
        Ok(())
    }

    fn reload_project_model_only(&mut self) -> Result<(), String> {
        let Some(current) = self.project.as_ref() else {
            return Ok(());
        };
        let root = current.model.root.clone();
        let model = scan_project_model(&root)?;
        let collapsed = std::mem::take(&mut self.project.as_mut().unwrap().collapsed);
        let selected_directory =
            std::mem::take(&mut self.project.as_mut().unwrap().selected_directory);
        self.project = Some(ProjectState {
            model,
            collapsed,
            selected_directory,
        });
        self.reload_all_graph_diagnostics(true);
        Ok(())
    }

    fn reload_project(&mut self, cx: &mut Context<Self>) {
        match self.reload_project_model_only() {
            Ok(()) => {
                self.status = "Project reloaded".into();
                self.menu_open = false;
            }
            Err(error) => {
                self.status = format!("Reload failed: {error}");
                self.menu_open = false;
            }
        }
        cx.notify();
    }

    fn refresh_graph_diagnostics(project: Option<&ProjectModel>, state: &mut GraphState) {
        state.diagnostics = recompute_graph_diagnostics(
            project,
            &state.path,
            &state.graph,
            &state.base_diagnostics,
            &state.check_diagnostics,
            &state.variables,
            state.variables_loaded,
            &state.signals,
            state.signals_loaded,
        );
        for overlay in &mut state.overlays {
            Self::refresh_graph_diagnostics(project, overlay);
        }
    }

    fn clear_graph_checks(state: &mut GraphState, clear_docstrings: bool) {
        state.check_diagnostics.clear();
        if clear_docstrings {
            state.docstrings.clear();
        }
        for overlay in &mut state.overlays {
            Self::clear_graph_checks(overlay, clear_docstrings);
        }
    }

    fn reload_all_graph_diagnostics(&mut self, clear_checks: bool) {
        let project = self.project.as_ref().map(|project| &project.model);
        for tab in &mut self.tabs {
            if let TabBody::Graph(graph) = &mut tab.body {
                if clear_checks {
                    Self::clear_graph_checks(graph, true);
                }
                Self::refresh_graph_diagnostics(project, graph);
            }
        }
    }

    fn has_dirty_tabs(&self) -> bool {
        self.tabs.iter().any(OpenTab::is_dirty)
    }

    fn dirty_paths(&self) -> Vec<String> {
        self.tabs
            .iter()
            .filter(|tab| tab.is_dirty())
            .map(|tab| tab.path.clone())
            .collect()
    }

    fn request_open_project(&mut self, root: String, cx: &mut Context<Self>) {
        if self.has_dirty_tabs() {
            let dirty = self.dirty_paths();
            let message = if dirty.len() == 1 {
                format!(
                    "Opening another project requires discarding unsaved changes to '{}'.",
                    dirty[0]
                )
            } else {
                format!(
                    "Opening another project requires discarding unsaved changes to {} files: {}.",
                    dirty.len(),
                    dirty.join(", ")
                )
            };
            self.modal = Some(Modal::Confirm {
                message,
                action: PendingAction::OpenProject(root),
            });
        } else {
            self.do_open_project(root, cx);
        }
    }

    fn do_open_project(&mut self, root: String, cx: &mut Context<Self>) {
        match self.load_project_root(&root) {
            Ok(()) => {
                self.tabs.clear();
                self.active_tab = None;
                self.drag = DragState::Idle;
                self.modal = None;
                self.menu_open = false;
                self.diagnostics_open = false;
                self.status = format!("Opened {}", self.project_root().unwrap_or_default());
            }
            Err(error) => {
                self.status = format!("Could not open project '{root}': {error}");
                self.modal = Some(Modal::OpenProject {
                    path: TextField::new(root),
                    error: Some(error),
                });
            }
        }
        cx.notify();
    }

    fn project_root(&self) -> Option<String> {
        self.project
            .as_ref()
            .map(|project| project.model.root.clone())
    }

    fn active_tab(&self) -> Option<&OpenTab> {
        self.active_tab.and_then(|index| self.tabs.get(index))
    }

    fn active_tab_mut(&mut self) -> Option<&mut OpenTab> {
        self.active_tab.and_then(|index| self.tabs.get_mut(index))
    }

    fn active_graph(&self) -> Option<&GraphState> {
        self.active_tab().and_then(|tab| match &tab.body {
            TabBody::Graph(graph) => Some(graph.active_ref()),
            _ => None,
        })
    }

    fn active_root_graph(&self) -> Option<&GraphState> {
        self.active_tab().and_then(|tab| match &tab.body {
            TabBody::Graph(graph) => Some(graph),
            _ => None,
        })
    }

    fn active_root_graph_mut(&mut self) -> Option<&mut GraphState> {
        self.active_tab_mut().and_then(|tab| match &mut tab.body {
            TabBody::Graph(graph) => Some(graph),
            _ => None,
        })
    }

    fn active_graph_mut(&mut self) -> Option<&mut GraphState> {
        self.active_tab_mut().and_then(|tab| match &mut tab.body {
            TabBody::Graph(graph) => Some(graph.active_mut()),
            _ => None,
        })
    }

    fn active_text(&self) -> Option<&TextState> {
        self.active_tab().and_then(|tab| match &tab.body {
            TabBody::Text(text) => Some(text),
            TabBody::Catalog(catalog) if catalog.mode == CatalogViewMode::Raw => Some(&catalog.raw),
            TabBody::Signals(signals) if signals.document.mode == CatalogViewMode::Raw => {
                Some(&signals.document.raw)
            }
            TabBody::Tests(tests) if tests.document.mode == CatalogViewMode::Raw => {
                Some(&tests.document.raw)
            }
            _ => None,
        })
    }

    fn active_text_mut(&mut self) -> Option<&mut TextState> {
        self.active_tab_mut().and_then(|tab| match &mut tab.body {
            TabBody::Text(text) => Some(text),
            TabBody::Catalog(catalog) if catalog.mode == CatalogViewMode::Raw => {
                Some(&mut catalog.raw)
            }
            TabBody::Signals(signals) if signals.document.mode == CatalogViewMode::Raw => {
                Some(&mut signals.document.raw)
            }
            TabBody::Tests(tests) if tests.document.mode == CatalogViewMode::Raw => {
                Some(&mut tests.document.raw)
            }
            _ => None,
        })
    }

    fn find_graph_state<'a>(tabs: &'a [OpenTab], path: &str) -> Option<&'a GraphState> {
        for tab in tabs {
            if let TabBody::Graph(root) = &tab.body {
                if root.path == path {
                    return Some(root);
                }
                if let Some(overlay) = root.overlays.iter().find(|state| state.path == path) {
                    return Some(overlay);
                }
            }
        }
        None
    }

    fn find_graph_state_mut<'a>(tabs: &'a mut [OpenTab], path: &str) -> Option<&'a mut GraphState> {
        for tab in tabs {
            if let TabBody::Graph(root) = &mut tab.body {
                if root.path == path {
                    return Some(root);
                }
                if let Some(overlay) = root.overlays.iter_mut().find(|state| state.path == path) {
                    return Some(overlay);
                }
            }
        }
        None
    }
}

impl Render for SaberApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        set_active_theme(
            &self.config.theme,
            normalize_theme_mode(&self.config.theme_mode),
        );
        self.ensure_selected_docstring(cx);
        self.sync_inspector_abstract_edit();
        self.ensure_modal_hint_session();
        let active_graph_for_panel = self.active_graph().map(|graph| {
            (
                graph.path.clone(),
                graph.diagnostics.len(),
                self.diagnostics_open,
            )
        });
        let main_content = if let Some(project) = self.project.as_ref() {
            let _ = project;
            if let Some(active_index) = self.active_tab {
                if let Some(tab) = self.tabs.get(active_index) {
                    match &tab.body {
                        TabBody::Graph(graph) => self.render_graph_tab(graph, cx),
                        TabBody::Text(text) => self.render_text_editor(tab, text, cx),
                        TabBody::Catalog(catalog) => self.render_catalog_tab(tab, catalog, cx),
                        TabBody::Signals(signals) => self.render_signals_tab(tab, signals, cx),
                        TabBody::Tests(tests) => self.render_tests_tab(tab, tests, cx),
                    }
                } else {
                    div().flex_1().bg(rgb(CANVAS)).into_any_element()
                }
            } else {
                self.render_project_landing(cx)
            }
        } else {
            self.render_welcome(cx)
        };

        let diagnostics_panel = self
            .diagnostics_open
            .then(|| {
                self.active_graph()
                    .map(|graph| self.render_diagnostics_panel(graph, cx))
            })
            .flatten()
            .map(|panel| {
                div()
                    .relative()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|app, _: &MouseDownEvent, _window, cx| {
                            app.arm_hint_surface(HintSurface::Diagnostics, cx);
                        }),
                    )
                    .when(
                        self.hint_surface_active(HintSurface::Diagnostics),
                        |container| container.child(hint_ui::section_highlight_frame()),
                    )
                    .child(panel)
                    .into_any_element()
            });

        let workspace = div()
            .flex_1()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .overflow_hidden()
            .flex()
            .flex_row()
            .child(self.render_sidebar(cx))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(self.render_tabs(cx))
                    .child(
                        div()
                            .flex_1()
                            .min_h(px(0.0))
                            .flex()
                            .flex_col()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|app, _: &MouseDownEvent, _window, cx| {
                                    let had_section_hints = app
                                        .hint_session
                                        .as_ref()
                                        .is_some_and(|session| !session.surface.is_modal());
                                    if had_section_hints {
                                        app.hint_session = None;
                                    }
                                    if app.reset_section_filters() || had_section_hints {
                                        cx.notify();
                                    }
                                }),
                            )
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(|app, _: &MouseDownEvent, _window, cx| {
                                    let had_section_hints = app
                                        .hint_session
                                        .as_ref()
                                        .is_some_and(|session| !session.surface.is_modal());
                                    if had_section_hints {
                                        app.hint_session = None;
                                    }
                                    if app.reset_section_filters() || had_section_hints {
                                        cx.notify();
                                    }
                                }),
                            )
                            .child(main_content),
                    )
                    .when_some(diagnostics_panel, |column, panel| column.child(panel))
                    .child(
                        div()
                            .relative()
                            .h(px(24.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_3()
                            .bg(rgb(PANEL))
                            .border_t_1()
                            .border_color(rgb(BORDER))
                            .text_size(px(10.0))
                            .text_color(rgb(MUTED))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|app, _: &MouseDownEvent, _window, cx| {
                                    app.arm_hint_surface(HintSurface::StatusBar, cx);
                                }),
                            )
                            .when(self.hint_surface_active(HintSurface::StatusBar), |bar| {
                                bar.child(hint_ui::section_highlight_frame())
                            })
                            .child(self.status.clone())
                            .child(
                                div()
                                    .id("diagnostics-toggle")
                                    .relative()
                                    .cursor_pointer()
                                    .hover(|style| style.text_color(rgb(TEXT)))
                                    .when_some(
                                        self.hint_overlay_badge("diagnostics-toggle"),
                                        |el, badge| el.child(badge),
                                    )
                                    .on_click(cx.listener(
                                        |app, _: &gpui::ClickEvent, _window, cx| {
                                            app.diagnostics_open = !app.diagnostics_open;
                                            cx.notify();
                                        },
                                    ))
                                    .child(match &active_graph_for_panel {
                                        Some((_, count, _)) => format!("Diagnostics ({count})"),
                                        None => "Diagnostics (—)".into(),
                                    }),
                            ),
                    ),
            );

        let body = div()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_row()
            .child(workspace)
            .child(self.render_inspector(cx));

        let client_tiling = match window.window_decorations() {
            Decorations::Client { tiling } => Some(tiling),
            Decorations::Server => None,
        };
        window.set_client_inset(px(if client_tiling.is_some() {
            window_chrome::CLIENT_FRAME_BORDER
        } else {
            0.0
        }));
        let titlebar = client_tiling.map(|tiling| self.render_window_titlebar(window, tiling, cx));

        let shell = div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(BG))
            .font_family(ui_font_family())
            .text_color(rgb(TEXT))
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|app, _: &MouseDownEvent, window, cx| {
                    window.focus(&app.focus_handle, cx);
                    if app.context_menu.is_some()
                        || app.canvas_context_menu.is_some()
                        || app.sidebar_context_menu.is_some()
                        || app.menu_open
                    {
                        app.context_menu = None;
                        app.canvas_context_menu = None;
                        app.sidebar_context_menu = None;
                        app.menu_open = false;
                        cx.notify();
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|app, _: &MouseDownEvent, window, cx| {
                    window.focus(&app.focus_handle, cx);
                    if app.context_menu.is_some()
                        || app.canvas_context_menu.is_some()
                        || app.sidebar_context_menu.is_some()
                        || app.menu_open
                    {
                        app.context_menu = None;
                        app.canvas_context_menu = None;
                        app.sidebar_context_menu = None;
                        app.menu_open = false;
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(Self::on_root_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_root_mouse_up))
            .when_some(titlebar, |root, titlebar| root.child(titlebar))
            .child(self.render_top_bar(cx))
            .child(body)
            .child(self.render_terminal_dock(window, cx))
            .child(self.render_sidebar_context_menu(cx))
            .when(self.menu_open, |root| root.child(self.render_file_menu(cx)))
            .child(self.render_modal(cx))
            .child(self.render_section_hint_overlay(cx));

        match client_tiling {
            Some(tiling) => self.render_client_frame(shell.into_any_element(), tiling, cx),
            None => shell.into_any_element(),
        }
    }
}

pub fn run() {
    application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(|cx: &mut App| {
            let startup = std::env::args()
                .nth(1)
                .filter(|arg| !arg.trim().is_empty())
                .or_else(|| {
                    std::env::var("SABER_PROJECT")
                        .ok()
                        .filter(|arg| !arg.trim().is_empty())
                });
            let bounds = Bounds::centered(None, size(px(1180.0), px(680.0)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_decorations: Some(WindowDecorations::Client),
                    titlebar: Some(TitlebarOptions {
                        title: Some("Saber IDE".into()),
                        ..Default::default()
                    }),
                    app_id: Some("saber-ide".into()),
                    ..Default::default()
                },
                move |window, cx| {
                    let app = cx.new(|cx| SaberApp::open_startup(cx, startup));
                    let focus = app.read(cx).focus_handle.clone();
                    window.focus(&focus, cx);
                    app
                },
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
