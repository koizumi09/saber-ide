//! GPUI shell for the Saber IDE port: Phase 2 app shell and file workflow.

mod text_buffer;

use gpui::prelude::*;
use gpui::{
    AnyElement, App, AppContext, Bounds, Context, CursorStyle, FocusHandle, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, Pixels, Point,
    QuitMode, Render, ScrollDelta, ScrollEvent, Window, WindowBounds, WindowOptions, canvas, div,
    point, px, rgb, rgba, size,
};
use gpui_platform::application;
use saber_core::canvas::{
    CanvasComment, CanvasDiagnostic, CanvasGraph, CanvasNode, CanvasNodeKind, CanvasPin, EventMode,
    HEADER_HEIGHT, MAX_VARIABLE_EXEC_PINS, MIN_VARIABLE_EXEC_PINS, PIN_INSET, PinKind, PinSide,
    Vec2, Viewport, create_node_at, dynamic_exec_side_for_builtin, layout_pins,
    pin_absolute_in_graph, pin_absolute_position, pin_relative_position, row_y, wire_segments,
};
use saber_core::catalog::{basename, parent_directory};
use saber_core::comments::{
    COMMENT_BACKGROUND_COLORS, COMMENT_STROKE_COLORS, comment_background_color,
    comment_stroke_color,
};
use saber_core::excalidraw::{import_excalidraw_graph, serialize_canvas_graph};
use saber_core::graph_signals::parse_graph_signals_detailed;
use saber_core::graph_vars::parse_graph_vars_detailed;
use saber_core::history::SnapshotHistory;
use saber_core::keybindings::default_keybindings;
use saber_core::model::{
    FileEntry, FileKind, NodeDefinition, ProjectModel, Severity, WorkspaceFiles,
};
use saber_core::navigation::{DirectionKey, find_directional_node};
use saber_core::node_edit::{
    add_break_tuple_output, add_exec_pin, add_return_output, add_start_input,
    remove_break_tuple_output, remove_exec_pin, remove_pin, select_event_signal,
    set_callable_frozen, set_event_mode, set_event_name, set_pin_label, set_pin_type,
    sync_callable_reference, sync_variable_node, update_literal_value,
};
use saber_core::order::default_node_order;
use saber_core::tests_file::tests_path_for_catalog;
use saber_core::validation::{
    CanvasGraphVarsContext, SeverityMaps, severity_map_for_graph, validate_canvas_graph,
};
use saber_core::wiring::{
    build_wire, find_best_effort_wire_pairs, normalize_connection, validate_connection_pins,
};
use saber_host::config::{AppConfig, EdgeStyle, config_path, load_config, save_config};
use saber_host::opencode::OpenCodeConnection;
use saber_host::workspace::{
    BackendStatus, backend_status, read_text_file, scan_workspace, write_text_file,
};
use std::cell::Cell;
use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use text_buffer::{
    TextField, clamp_cursor, delete_next, delete_prev, insert_text, line_index_at,
    line_start_offset, line_texts, move_down, move_end, move_home, move_left, move_right, move_up,
};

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
const EXEC_PIN: u32 = 0xaeb8cb;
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
    property_edit: Option<PropertyEdit>,
    history: SnapshotHistory<CanvasGraph>,
    pointer_world: Vec2,
    dirty: bool,
    diagnostics: Vec<CanvasDiagnostic>,
    base_diagnostics: Vec<CanvasDiagnostic>,
    variables: Vec<saber_core::model::GraphVariableDef>,
    variables_loaded: bool,
    signals: Vec<saber_core::model::GraphSignalDef>,
    signals_loaded: bool,
}

impl GraphState {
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
        if let Some(wire) = &self.selected_wire {
            if !self
                .graph
                .wires
                .iter()
                .any(|candidate| candidate.id == *wire)
            {
                self.selected_wire = None;
            }
        }
        if let Some(comment) = &self.selected_comment {
            if !self
                .graph
                .comments
                .iter()
                .any(|candidate| candidate.id == *comment)
            {
                self.selected_comment = None;
            }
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

struct TextState {
    content: String,
    saved_content: String,
    cursor: usize,
    scroll_line: usize,
}

enum TabBody {
    Graph(GraphState),
    Text(TextState),
}

struct OpenTab {
    path: String,
    body: TabBody,
    load_error: Option<String>,
}

impl OpenTab {
    fn is_dirty(&self) -> bool {
        match &self.body {
            TabBody::Graph(graph) => graph.dirty,
            TabBody::Text(text) => text.content != text.saved_content,
        }
    }

    fn is_graph(&self) -> bool {
        matches!(self.body, TabBody::Graph(_))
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SettingsField {
    Executable,
    ServerUrl,
    Password,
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
    NodeSearch {
        mode: SearchMode,
        query: TextField,
        selected: usize,
        world: Vec2,
    },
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
    focus_handle: FocusHandle,
    status: String,
    menu_open: bool,
    diagnostics_open: bool,
    modal: Option<Modal>,
    job_running: bool,
    settings_executable: TextField,
    settings_server_url: TextField,
    settings_password: TextField,
    settings_focus: SettingsField,
    settings_testing: bool,
    settings_status: Option<(bool, String)>,
    agent_sessions: Vec<AgentSessionEntry>,
    agent_creating: bool,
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
    if wire.elbowed {
        return wire_points(graph, wire);
    }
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
            if points
                .last()
                .is_none_or(|last: &Vec2| (last.x - x).abs() > 0.01 || (last.y - y).abs() > 0.01)
            {
                points.push(Vec2::new(x, y));
            }
        }
    }
    points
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
    }
}

fn strip_sidecar_diagnostics(mut diagnostics: Vec<CanvasDiagnostic>) -> Vec<CanvasDiagnostic> {
    diagnostics.retain(|diagnostic| {
        !diagnostic.message.starts_with("flow.vars:")
            && !diagnostic.message.starts_with("flow.signals:")
    });
    diagnostics
}

fn recompute_graph_diagnostics(
    project: Option<&ProjectModel>,
    path: &str,
    graph: &CanvasGraph,
    base: &[CanvasDiagnostic],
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
    diagnostics
}

fn apply_text_field_key(
    field: &mut TextField,
    key: &str,
    key_char: Option<&str>,
    ctrl: bool,
    alt: bool,
) -> bool {
    match key {
        "backspace" => field.backspace(),
        "delete" => field.delete(),
        "left" => field.left(),
        "right" => field.right(),
        "home" => field.home(),
        "end" => field.end(),
        _ => {
            if let Some(text) = key_char {
                if !ctrl && !alt && !text.is_empty() {
                    field.insert(text);
                    return true;
                }
            }
            return false;
        }
    }
    true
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
                    {
                        if !editable.iter().any(|path| path == contract) {
                            protected.push(contract.to_string());
                        }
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
                    {
                        if !editable.iter().any(|path| path == contract) {
                            protected.push(contract.to_string());
                        }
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

impl SaberApp {
    /// Deterministic fixture-backed constructor used by the visual test harness.
    pub fn new(cx: &mut Context<Self>) -> Self {
        let mut app = Self::empty(false, cx);
        if let Err(error) = app.load_project_root(&fixture_root()) {
            app.status = format!("Could not load fixture project: {error}");
        } else {
            app.open_file("reference.excalidraw", cx);
        }
        app.status = "Ready · drag background to pan · scroll to zoom · drag a node".into();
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
        if config.theme.is_empty() {
            config.theme = "dark".into();
        }
        if config.keybindings.is_empty() {
            config.keybindings = default_keybindings()
                .into_iter()
                .collect::<BTreeMap<_, _>>();
        }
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
            focus_handle: cx.focus_handle(),
            status: "Ready".into(),
            menu_open: false,
            diagnostics_open: false,
            modal: None,
            job_running: false,
            settings_executable: TextField::new(
                initial_connection
                    .executable
                    .unwrap_or_else(|| "opencode".into()),
            ),
            settings_server_url: TextField::new(initial_connection.server_url.unwrap_or_default()),
            settings_password: TextField::new(initial_connection.password.unwrap_or_default()),
            settings_focus: SettingsField::Executable,
            settings_testing: false,
            settings_status: None,
            agent_sessions: Vec::new(),
            agent_creating: false,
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
        self.reload_all_graph_diagnostics();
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
        self.reload_all_graph_diagnostics();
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

    fn reload_all_graph_diagnostics(&mut self) {
        let project = self.project.as_ref().map(|project| &project.model);
        for tab in &mut self.tabs {
            if let TabBody::Graph(graph) = &mut tab.body {
                graph.diagnostics = recompute_graph_diagnostics(
                    project,
                    &graph.path,
                    &graph.graph,
                    &graph.base_diagnostics,
                    &graph.variables,
                    graph.variables_loaded,
                    &graph.signals,
                    graph.signals_loaded,
                );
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
            TabBody::Graph(graph) => Some(graph),
            TabBody::Text(_) => None,
        })
    }

    fn active_graph_mut(&mut self) -> Option<&mut GraphState> {
        self.active_tab_mut().and_then(|tab| match &mut tab.body {
            TabBody::Graph(graph) => Some(graph),
            TabBody::Text(_) => None,
        })
    }

    fn commit_active_graph(&mut self, coalesce: Option<&str>) -> bool {
        let changed = {
            let Some(graph) = self.active_graph_mut() else {
                return false;
            };
            graph.sync_selection();
            let snapshot = graph.graph.clone();
            let changed = graph.history.checkpoint(snapshot, coalesce);
            graph.dirty = graph.history.is_dirty();
            changed
        };
        if changed {
            self.reload_all_graph_diagnostics();
        }
        changed
    }

    fn undo_active_graph(&mut self, cx: &mut Context<Self>) {
        let snapshot = self
            .active_graph_mut()
            .and_then(|graph| graph.history.undo().cloned());
        if let Some(snapshot) = snapshot {
            if let Some(graph) = self.active_graph_mut() {
                graph.graph = snapshot;
                graph.editing_comment = None;
                graph.property_edit = None;
                graph.sync_selection();
                graph.dirty = graph.history.is_dirty();
            }
            self.reload_all_graph_diagnostics();
            self.status = "Undo".into();
        } else {
            self.status = "Nothing to undo".into();
        }
        cx.notify();
    }

    fn redo_active_graph(&mut self, cx: &mut Context<Self>) {
        let snapshot = self
            .active_graph_mut()
            .and_then(|graph| graph.history.redo().cloned());
        if let Some(snapshot) = snapshot {
            if let Some(graph) = self.active_graph_mut() {
                graph.graph = snapshot;
                graph.editing_comment = None;
                graph.property_edit = None;
                graph.sync_selection();
                graph.dirty = graph.history.is_dirty();
            }
            self.reload_all_graph_diagnostics();
            self.status = "Redo".into();
        } else {
            self.status = "Nothing to redo".into();
        }
        cx.notify();
    }

    fn insert_definition_at(
        &mut self,
        definition: NodeDefinition,
        world: Vec2,
        cx: &mut Context<Self>,
    ) {
        let inserted_id = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            let node = create_node_at(&definition, world.x, world.y, |prefix| {
                new_entity_id(&graph.graph, prefix)
            });
            let node_id = node.id.clone();
            graph.graph.nodes.push(node);
            graph.select_only_node(&node_id);
            Some(node_id)
        };
        if inserted_id.is_some() {
            self.modal = None;
            self.commit_active_graph(None);
            self.status = format!("Inserted {}", definition.name);
        }
        cx.notify();
    }

    fn delete_selection(&mut self, cx: &mut Context<Self>) {
        if let Some(comment_id) = self
            .active_graph()
            .and_then(|graph| graph.selected_comment.clone())
        {
            self.delete_comment(&comment_id, cx);
            return;
        }
        let (removed_nodes, removed_wires) = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            graph.sync_selection();
            let node_ids: HashSet<String> = graph.selected_nodes.iter().cloned().collect();
            let selected_wire = graph.selected_wire.clone();
            let before_nodes = graph.graph.nodes.len();
            let before_wires = graph.graph.wires.len();
            graph
                .graph
                .nodes
                .retain(|node| !node_ids.contains(&node.id));
            graph.graph.wires.retain(|wire| {
                let explicitly_selected = selected_wire.as_deref().is_some_and(|id| id == wire.id);
                !explicitly_selected
                    && !node_ids.contains(&wire.source_node_id)
                    && !node_ids.contains(&wire.target_node_id)
            });
            let removed_nodes = before_nodes - graph.graph.nodes.len();
            let removed_wires = before_wires - graph.graph.wires.len();
            graph.clear_selection();
            (removed_nodes, removed_wires)
        };
        if removed_nodes == 0 && removed_wires == 0 {
            self.status = "Select a node or wire to delete".into();
            cx.notify();
            return;
        }
        self.commit_active_graph(None);
        self.status = format!(
            "Deleted {} node{} and {} wire{}",
            removed_nodes,
            if removed_nodes == 1 { "" } else { "s" },
            removed_wires,
            if removed_wires == 1 { "" } else { "s" },
        );
        cx.notify();
    }

    fn wire_selected_nodes(&mut self, cx: &mut Context<Self>) {
        let elbowed = self.config.edge_style == EdgeStyle::Orthogonal;
        let (added, skipped_pairs, skipped_ambiguous, selected_count) = {
            let Some(graph_state) = self.active_graph_mut() else {
                return;
            };
            graph_state.sync_selection();
            let ids: Vec<String> = graph_state
                .selected_nodes
                .iter()
                .filter(|id| graph_state.graph.node(id).is_some())
                .cloned()
                .collect();
            if ids.len() < 2 {
                self.status = "Select at least two nodes to wire in order".into();
                cx.notify();
                return;
            }
            let mut added = 0usize;
            let mut skipped_pairs = 0usize;
            let mut skipped_ambiguous = 0usize;
            for pair in ids.windows(2) {
                let result = find_best_effort_wire_pairs(&graph_state.graph, &pair[0], &pair[1]);
                if result.skipped_reason.is_some() {
                    skipped_pairs += 1;
                    continue;
                }
                for candidate in result.wires {
                    let check = validate_connection_pins(
                        &graph_state.graph,
                        &candidate.source_pin_id,
                        &candidate.target_pin_id,
                    );
                    if !check.ok {
                        continue;
                    }
                    let wire_id = new_entity_id(&graph_state.graph, "wire");
                    let Some(wire) = build_wire(
                        &graph_state.graph,
                        &wire_id,
                        &candidate.source_pin_id,
                        &candidate.target_pin_id,
                        elbowed,
                    ) else {
                        continue;
                    };
                    graph_state.graph.wires.push(wire);
                    added += 1;
                }
                skipped_ambiguous += result.skipped_ambiguous.len();
            }
            (added, skipped_pairs, skipped_ambiguous, ids.len())
        };
        if added == 0 {
            self.status = if skipped_pairs > 0 || skipped_ambiguous > 0 {
                "No unambiguous compatible pairs to wire in selection order".into()
            } else {
                "No compatible pairs to wire in selection order".into()
            };
            cx.notify();
            return;
        }
        self.commit_active_graph(None);
        let mut message = format!(
            "Wired {added} connection{} across {selected_count} selected nodes",
            if added == 1 { "" } else { "s" }
        );
        if skipped_pairs > 0 {
            message.push_str(&format!(" · skipped {skipped_pairs} incompatible pair(s)"));
        }
        if skipped_ambiguous > 0 {
            message.push_str(&format!(" · skipped {skipped_ambiguous} ambiguous pair(s)"));
        }
        self.status = message;
        cx.notify();
    }

    fn move_selected_nodes(&mut self, dx: f32, dy: f32) {
        let moved = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            graph.sync_selection();
            let ids: HashSet<String> = if graph.selected_nodes.is_empty() {
                graph.selected_node.iter().cloned().collect()
            } else {
                graph.selected_nodes.iter().cloned().collect()
            };
            let mut moved = false;
            for node in &mut graph.graph.nodes {
                if ids.contains(&node.id) {
                    node.x += dx;
                    node.y += dy;
                    moved = true;
                }
            }
            moved
        };
        if moved {
            self.commit_active_graph(Some("keyboard-move"));
        }
    }

    fn navigate_graph(&mut self, direction: DirectionKey) {
        let size = self.canvas_size.get();
        let moved = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            let selected = graph.selected_node.clone();
            let target = if selected.is_none() {
                let center = graph
                    .viewport
                    .screen_to_world(Vec2::new(size.x * 0.5, size.y * 0.5));
                saber_core::navigation::nearest_node_to_point(
                    &graph.graph.nodes,
                    center.x,
                    center.y,
                )
            } else {
                find_directional_node(&graph.graph.nodes, selected.as_deref(), direction)
            };
            if let Some(target) = target {
                graph.select_only_node(&target);
                if let Some(node) = graph.graph.node(&target) {
                    let zoom = graph.viewport.zoom;
                    graph.viewport.pan = Vec2::new(
                        size.x * 0.5 - (node.x + node.width * 0.5) * zoom,
                        size.y * 0.5 - (node.y + node.height * 0.5) * zoom,
                    );
                }
                Some(target)
            } else {
                None
            }
        };
        if let Some(target) = moved {
            self.status = format!("Selected {target}");
        }
    }

    fn palette_definitions(&self, query: &str) -> Vec<NodeDefinition> {
        let Some(project) = self.project.as_ref() else {
            return Vec::new();
        };
        let needle = query.trim().to_lowercase();
        let mut definitions: Vec<NodeDefinition> = project
            .model
            .builtins
            .iter()
            .chain(project.model.nodes.iter())
            .filter(|definition| {
                if needle.is_empty() {
                    return true;
                }
                definition.name.to_lowercase().contains(&needle)
                    || format!("{:?}", definition.kind)
                        .to_lowercase()
                        .contains(&needle)
                    || definition
                        .language
                        .as_deref()
                        .is_some_and(|language| language.to_lowercase().contains(&needle))
                    || definition
                        .catalog_path
                        .as_deref()
                        .is_some_and(|path| path.to_lowercase().contains(&needle))
            })
            .cloned()
            .collect();
        definitions.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.catalog_path.cmp(&b.catalog_path))
        });
        definitions
    }

    fn palette_select_nodes(&self, query: &str) -> Vec<(String, String)> {
        let Some(graph) = self.active_graph() else {
            return Vec::new();
        };
        let needle = query.trim().to_lowercase();
        let mut nodes: Vec<(String, String)> = graph
            .graph
            .nodes
            .iter()
            .filter(|node| {
                needle.is_empty()
                    || node.title.to_lowercase().contains(&needle)
                    || node.id.to_lowercase().contains(&needle)
            })
            .map(|node| (node.id.clone(), node.title.clone()))
            .collect();
        nodes.sort_by(|a, b| {
            a.1.to_lowercase()
                .cmp(&b.1.to_lowercase())
                .then_with(|| a.0.cmp(&b.0))
        });
        nodes
    }

    fn open_node_search(&mut self, mode: SearchMode, cx: &mut Context<Self>) {
        let world = self
            .active_graph()
            .map(|graph| graph.pointer_world)
            .unwrap_or_else(|| Vec2::new(420.0, 260.0));
        self.modal = Some(Modal::NodeSearch {
            mode,
            query: TextField::new(""),
            selected: 0,
            world,
        });
        self.status = match mode {
            SearchMode::Insert => "Add node…".into(),
            SearchMode::Select => "Select graph node…".into(),
        };
        cx.notify();
    }

    fn submit_node_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Modal::NodeSearch {
            mode,
            query,
            selected,
            world,
        }) = self.modal.take()
        else {
            return;
        };
        match mode {
            SearchMode::Insert => {
                let definitions = self.palette_definitions(&query.value);
                if let Some(definition) = definitions.get(selected).cloned() {
                    self.insert_definition_at(definition, world, cx);
                } else {
                    self.modal = Some(Modal::NodeSearch {
                        mode,
                        query,
                        selected,
                        world,
                    });
                    self.status = "No matching node definition".into();
                    window.focus(&self.focus_handle, cx);
                    cx.notify();
                }
            }
            SearchMode::Select => {
                let nodes = self.palette_select_nodes(&query.value);
                if let Some((id, _)) = nodes.get(selected) {
                    if let Some(graph) = self.active_graph_mut() {
                        graph.select_only_node(id);
                    }
                    self.status = format!("Selected {id}");
                    cx.notify();
                } else {
                    self.modal = Some(Modal::NodeSearch {
                        mode,
                        query,
                        selected,
                        world,
                    });
                    self.status = "No matching graph node".into();
                    window.focus(&self.focus_handle, cx);
                    cx.notify();
                }
            }
        }
    }

    fn choose_node_search_result(&mut self, index: usize, cx: &mut Context<Self>) {
        let (mode, world, query, ix) = match &mut self.modal {
            Some(Modal::NodeSearch {
                mode,
                query,
                selected,
                world,
            }) => {
                *selected = index;
                (*mode, *world, query.value.clone(), *selected)
            }
            _ => return,
        };
        match mode {
            SearchMode::Insert => {
                if let Some(definition) = self.palette_definitions(&query).get(ix).cloned() {
                    self.insert_definition_at(definition, world, cx);
                }
            }
            SearchMode::Select => {
                if let Some((id, _)) = self.palette_select_nodes(&query).get(ix).cloned() {
                    if let Some(graph) = self.active_graph_mut() {
                        graph.select_only_node(&id);
                        graph.sync_selection();
                    }
                    self.modal = None;
                    self.status = format!("Selected {id}");
                    cx.notify();
                }
            }
        }
    }

    fn open_file(&mut self, path: &str, cx: &mut Context<Self>) {
        let Some(project) = self.project.as_ref() else {
            return;
        };
        let root = project.model.root.clone();
        if let Some(index) = self.tabs.iter().position(|tab| tab.path == path) {
            self.active_tab = Some(index);
            self.modal = None;
            self.menu_open = false;
            cx.notify();
            return;
        }
        self.menu_open = false;
        self.modal = None;
        let tab = if path.ends_with(".excalidraw") {
            match read_text_file(&root, path) {
                Ok(text) => match serde_json::from_str::<serde_json::Value>(&text) {
                    Ok(raw) => {
                        let vars_path = sidecar_path(path, ".vars");
                        let vars_raw = read_text_file(&root, &vars_path).ok();
                        let vars = parse_graph_vars_detailed(vars_raw.as_deref());
                        let signals_path = sidecar_path(path, ".signals");
                        let signals_raw = read_text_file(&root, &signals_path).ok();
                        let signals = parse_graph_signals_detailed(signals_raw.as_deref());
                        let imported = import_excalidraw_graph(
                            &raw,
                            Some(&project.model),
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
                        let mut viewport = Viewport::default();
                        viewport.zoom = 0.62;
                        viewport.pan = Vec2::new(16.0, 24.0);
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
                            property_edit: None,
                            history,
                            pointer_world: Vec2::new(420.0, 260.0),
                            dirty: false,
                            diagnostics: Vec::new(),
                            base_diagnostics: base,
                            variables: vars.variables,
                            variables_loaded: vars.loaded,
                            signals: signals.signals,
                            signals_loaded: signals.loaded,
                        };
                        graph_state.diagnostics = recompute_graph_diagnostics(
                            Some(&project.model),
                            path,
                            &graph_state.graph,
                            &graph_state.base_diagnostics,
                            &graph_state.variables,
                            graph_state.variables_loaded,
                            &graph_state.signals,
                            graph_state.signals_loaded,
                        );
                        OpenTab {
                            path: path.to_string(),
                            body: TabBody::Graph(graph_state),
                            load_error: None,
                        }
                    }
                    Err(error) => OpenTab {
                        path: path.to_string(),
                        body: TabBody::Text(TextState {
                            content: text.clone(),
                            saved_content: text,
                            cursor: 0,
                            scroll_line: 0,
                        }),
                        load_error: Some(format!("Invalid Excalidraw JSON: {error}")),
                    },
                },
                Err(error) => {
                    self.status = format!("Could not open '{path}': {error}");
                    cx.notify();
                    return;
                }
            }
        } else {
            match read_text_file(&root, path) {
                Ok(content) => OpenTab {
                    path: path.to_string(),
                    body: TabBody::Text(TextState {
                        cursor: 0,
                        saved_content: content.clone(),
                        content,
                        scroll_line: 0,
                    }),
                    load_error: None,
                },
                Err(error) => {
                    self.status = format!("Could not open '{path}': {error}");
                    cx.notify();
                    return;
                }
            }
        };
        if let Some(error) = &tab.load_error {
            self.status = error.clone();
        } else {
            self.status = format!("Opened {path}");
        }
        self.tabs.push(tab);
        self.active_tab = Some(self.tabs.len() - 1);
        cx.notify();
    }

    fn activate_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index < self.tabs.len() {
            self.active_tab = Some(index);
            self.drag = DragState::Idle;
            self.status = format!("Active: {}", self.tabs[index].path);
            window.focus(&self.focus_handle, cx);
            cx.notify();
        }
    }

    fn close_tab_now(&mut self, path: &str) {
        let Some(index) = self.tabs.iter().position(|tab| tab.path == path) else {
            return;
        };
        self.tabs.remove(index);
        self.active_tab = match self.active_tab {
            Some(active) if active > index => Some(active - 1),
            Some(active) if active == index => {
                if self.tabs.is_empty() {
                    None
                } else {
                    Some(index.min(self.tabs.len() - 1))
                }
            }
            other => other,
        };
        self.drag = DragState::Idle;
    }

    fn request_close_tab(&mut self, path: &str, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.iter().find(|tab| tab.path == path) else {
            return;
        };
        if tab.is_dirty() {
            self.modal = Some(Modal::Confirm {
                message: format!("You have unsaved changes to '{path}'. Save before closing?"),
                action: PendingAction::CloseTab(path.to_string()),
            });
        } else {
            self.close_tab_now(path);
            self.status = format!("Closed {path}");
        }
        cx.notify();
    }

    fn save_tab(&mut self, path: &str) -> Result<(), String> {
        let Some(root) = self.project_root() else {
            return Err("No project open".into());
        };
        let Some(index) = self.tabs.iter().position(|tab| tab.path == path) else {
            return Ok(());
        };
        let content_to_write = match &self.tabs[index].body {
            TabBody::Graph(graph) => {
                let value = serialize_canvas_graph(&graph.graph);
                serde_json::to_string_pretty(&value)
                    .map_err(|error| format!("cannot serialize graph: {error}"))?
            }
            TabBody::Text(text) => text.content.clone(),
        };
        write_text_file(&root, path, &content_to_write)?;
        if path.ends_with(".vars") || path.ends_with(".signals") {
            let suffix = if path.ends_with(".vars") {
                ".vars"
            } else {
                ".signals"
            };
            if let Some(base) = path.strip_suffix(suffix) {
                let graph_path = format!("{base}.excalidraw");
                self.reload_sidecar_for_graph(&graph_path, suffix, Some(&content_to_write));
            }
        }
        match &mut self.tabs[index].body {
            TabBody::Graph(graph) => {
                graph.history.mark_saved();
                graph.dirty = graph.history.is_dirty();
            }
            TabBody::Text(text) => {
                text.saved_content = text.content.clone();
            }
        }
        let is_graph = self.tabs[index].is_graph();
        if !is_graph {
            if let Err(error) = self.reload_project_model_only() {
                self.status = format!("Saved '{path}', but project rescan failed: {error}");
                return Ok(());
            }
        }
        self.status = format!("Saved {path}");
        Ok(())
    }

    fn save_active_tab(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.active_tab().map(|tab| tab.path.clone()) else {
            cx.notify();
            return;
        };
        if let Err(error) = self.save_tab(&path) {
            self.status = format!("Save failed: {error}");
        }
        cx.notify();
    }

    fn active_graph_path_for_job(
        &mut self,
        action: &str,
        cx: &mut Context<Self>,
    ) -> Option<(String, String)> {
        if self.job_running {
            self.status = "A compiler job is already running".into();
            cx.notify();
            return None;
        }
        let Some(root) = self.project_root() else {
            self.status = format!("Open a project before running {action}");
            cx.notify();
            return None;
        };
        let Some(path) = self.active_tab().and_then(|tab| match &tab.body {
            TabBody::Graph(graph) => Some(graph.path.clone()),
            TabBody::Text(_) => None,
        }) else {
            self.status = format!("Open a graph before running {action}");
            cx.notify();
            return None;
        };
        if let Err(error) = self.save_tab(&path) {
            self.modal = Some(Modal::Output {
                title: format!("{action} failed"),
                ok: false,
                lines: vec![format!("Could not save '{path}': {error}")],
            });
            cx.notify();
            return None;
        }
        Some((root, path))
    }

    fn start_check(&mut self, cx: &mut Context<Self>) {
        let Some((root, path)) = self.active_graph_path_for_job("check", cx) else {
            return;
        };
        self.job_running = true;
        self.status = format!("Checking {path}…");
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { saber_host::workspace::check_graph(&root, &path) })
                .await;
            this.update(cx, |app, cx| {
                app.job_running = false;
                let (ok, lines) = format_check_result(result);
                app.status = if ok {
                    "Check passed".into()
                } else {
                    "Check failed".into()
                };
                app.modal = Some(Modal::Output {
                    title: "Check graph".into(),
                    ok,
                    lines,
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn start_run(&mut self, cx: &mut Context<Self>) {
        let Some((root, path)) = self.active_graph_path_for_job("run", cx) else {
            return;
        };
        self.job_running = true;
        self.status = format!("Running {path}…");
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { saber_host::workspace::run_graph(&root, &path) })
                .await;
            this.update(cx, |app, cx| {
                app.job_running = false;
                let (ok, lines) = format_run_result(result);
                app.status = if ok {
                    "Run finished".into()
                } else {
                    "Run failed".into()
                };
                app.modal = Some(Modal::Output {
                    title: "Run graph".into(),
                    ok,
                    lines,
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn reset_settings_fields_from_config(&mut self) {
        let connection = self.config.opencode_connection();
        self.settings_executable = TextField::new(
            connection
                .executable
                .unwrap_or_else(|| "opencode".to_string()),
        );
        self.settings_server_url = TextField::new(connection.server_url.unwrap_or_default());
        self.settings_password = TextField::new(connection.password.unwrap_or_default());
        self.settings_focus = SettingsField::Executable;
        self.settings_testing = false;
        self.settings_status = None;
    }

    fn open_settings_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reset_settings_fields_from_config();
        self.modal = Some(Modal::Settings);
        self.menu_open = false;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn save_opencode_settings(&mut self, cx: &mut Context<Self>) {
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

    fn clear_opencode_settings(&mut self, cx: &mut Context<Self>) {
        self.config.clear_opencode_connection();
        self.save_config_best_effort();
        self.reset_settings_fields_from_config();
        self.settings_status = Some((true, "OpenCode connection cleared".into()));
        self.status = "Cleared OpenCode connection".into();
        cx.notify();
    }

    fn test_opencode_connection_from_settings(&mut self, cx: &mut Context<Self>) {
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

    fn open_agent_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    fn wait_agent_session(&mut self, session_id: String, cx: &mut Context<Self>) {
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
                            app.status = if wait.ok {
                                format!("OpenCode session {session_id} succeeded")
                            } else {
                                format!(
                                    "OpenCode session {session_id} failed: {}",
                                    wait.message.unwrap_or_default()
                                )
                            };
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

    fn open_open_project_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    fn open_new_project_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    fn submit_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
            Modal::Confirm { action, .. } => match action {
                PendingAction::CloseTab(path) => {
                    self.close_tab_now(&path);
                    self.status = format!("Closed {path}");
                    cx.notify();
                }
                PendingAction::OpenProject(root) => self.do_open_project(root, cx),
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
                    if dirty {
                        if let Err(error) = self.save_tab(&path) {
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
                                if !autonomous {
                                    if let Some(url) = &frontend_url {
                                        if let Err(error) =
                                            saber_host::workspace::open_external_url(url)
                                        {
                                            app.status = format!(
                                                "{} (could not open browser: {error})",
                                                app.status
                                            );
                                        }
                                    }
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

    fn confirm_action(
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
        }
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn discard_action(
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
        }
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn open_sidecar(&mut self, suffix: &str, cx: &mut Context<Self>) {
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

    fn reload_sidecar_for_graph(&mut self, graph_path: &str, suffix: &str, raw: Option<&str>) {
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
        let Some(tab_index) = self.tabs.iter().position(|tab| tab.path == graph_path) else {
            return;
        };
        let pins_changed = {
            let Some(TabBody::Graph(graph)) = self.tabs.get_mut(tab_index).map(|tab| &mut tab.body)
            else {
                return;
            };
            if let Some(variables) = variables.as_ref() {
                graph.variables = variables.clone();
                graph.variables_loaded = vars_loaded;
            }
            if let Some(signals) = signals.as_ref() {
                graph.signals = signals.clone();
                graph.signals_loaded = signals_loaded;
            }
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
        self.reload_all_graph_diagnostics();
    }

    fn comment_anchor_world(&self) -> Vec2 {
        let Some(graph) = self.active_graph() else {
            return Vec2::new(420.0, 260.0);
        };
        let size = self.canvas_size.get();
        let screen = graph.viewport.world_to_screen(graph.pointer_world);
        if screen.x >= 0.0 && screen.y >= 0.0 && screen.x <= size.x && screen.y <= size.y {
            graph.pointer_world
        } else {
            graph
                .viewport
                .screen_to_world(Vec2::new(size.x * 0.5, size.y * 0.5))
        }
    }

    fn finish_comment_edit(&mut self, cx: &mut Context<Self>) {
        let Some((id, text)) = self.active_graph_mut().and_then(|graph| {
            let edit = graph.editing_comment.take()?;
            Some((edit.id, edit.field.value))
        }) else {
            return;
        };
        let mut changed = false;
        if let Some(graph) = self.active_graph_mut() {
            if let Some(comment) = graph.graph.comments.iter_mut().find(|c| c.id == id) {
                let trimmed = text.trim();
                let fallback = if comment.kind == "area" {
                    "# Area"
                } else {
                    "# Comment"
                };
                let normalized = if trimmed.is_empty() {
                    fallback.to_string()
                } else if trimmed.starts_with('#') {
                    trimmed.to_string()
                } else {
                    format!("# {trimmed}")
                };
                if comment.text != normalized {
                    comment.text = normalized;
                    changed = true;
                }
            }
        }
        let _ = changed;
        let coalesce = format!("comment-text:{id}");
        self.commit_active_graph(Some(&coalesce));
        self.status = "Finished editing comment".into();
        cx.notify();
    }

    fn finish_property_edit(&mut self) {
        if let Some(graph) = self.active_graph_mut() {
            if graph.property_edit.take().is_some() {
                // property edits are committed live as text changes
            }
        }
    }

    fn finish_inline_edits(&mut self, cx: &mut Context<Self>) {
        let had_comment = self
            .active_graph()
            .is_some_and(|graph| graph.editing_comment.is_some());
        if had_comment {
            self.finish_comment_edit(cx);
        }
        self.finish_property_edit();
    }

    fn begin_comment_edit(&mut self, comment_id: &str, cx: &mut Context<Self>) {
        self.finish_property_edit();
        let Some(text) = self.active_graph().and_then(|graph| {
            graph
                .graph
                .comments
                .iter()
                .find(|comment| comment.id == comment_id)
                .map(|comment| comment.text.clone())
        }) else {
            return;
        };
        if let Some(graph) = self.active_graph_mut() {
            graph.select_only_comment(comment_id);
            graph.editing_comment = Some(CommentEdit {
                id: comment_id.to_string(),
                field: TextField::new(text),
            });
        }
        self.status = "Editing comment · Esc or Ctrl+Enter to finish".into();
        cx.notify();
    }

    fn add_free_comment(&mut self, cx: &mut Context<Self>) {
        let anchor = self.comment_anchor_world();
        let Some(graph) = self.active_graph_mut() else {
            return;
        };
        let id = new_entity_id(&graph.graph, "comment");
        graph.graph.comments.push(CanvasComment {
            id: id.clone(),
            kind: "label".into(),
            text: "# Comment".into(),
            x: anchor.x.round(),
            y: anchor.y.round(),
            width: 220.0,
            height: 44.0,
            stroke_color: None,
            background_color: None,
            stick_to_nodes: false,
        });
        graph.select_only_comment(&id);
        self.commit_active_graph(None);
        self.begin_comment_edit(&id, cx);
        self.status = "Added comment".into();
        cx.notify();
    }

    fn add_area_comment(&mut self, cx: &mut Context<Self>) {
        let Some(graph) = self.active_graph() else {
            return;
        };
        let selected_nodes: Vec<&CanvasNode> = graph
            .graph
            .nodes
            .iter()
            .filter(|node| graph.selected_nodes.contains(&node.id))
            .collect();
        let (x, y, width, height) = if !selected_nodes.is_empty() {
            let padding = 36.0;
            let header = 26.0;
            let left = selected_nodes
                .iter()
                .map(|node| node.x)
                .fold(f32::INFINITY, f32::min);
            let top = selected_nodes
                .iter()
                .map(|node| node.y)
                .fold(f32::INFINITY, f32::min);
            let right = selected_nodes
                .iter()
                .map(|node| node.x + node.width)
                .fold(f32::NEG_INFINITY, f32::max);
            let bottom = selected_nodes
                .iter()
                .map(|node| node.y + node.height)
                .fold(f32::NEG_INFINITY, f32::max);
            (
                (left - padding).round(),
                (top - padding - header).round(),
                (right - left + padding * 2.0).round(),
                (bottom - top + padding * 2.0 + header).round(),
            )
        } else {
            let anchor = self.comment_anchor_world();
            (
                (anchor.x - 160.0).round(),
                (anchor.y - 90.0).round(),
                320.0,
                180.0,
            )
        };
        let Some(graph) = self.active_graph_mut() else {
            return;
        };
        let id = new_entity_id(&graph.graph, "comment");
        graph.graph.comments.push(CanvasComment {
            id: id.clone(),
            kind: "area".into(),
            text: "# Area".into(),
            x,
            y,
            width,
            height,
            stroke_color: None,
            background_color: None,
            stick_to_nodes: false,
        });
        graph.select_only_comment(&id);
        self.commit_active_graph(None);
        self.begin_comment_edit(&id, cx);
        self.status = "Added area comment".into();
        cx.notify();
    }

    fn delete_comment(&mut self, comment_id: &str, cx: &mut Context<Self>) {
        let removed = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            let before = graph.graph.comments.len();
            graph
                .graph
                .comments
                .retain(|comment| comment.id != comment_id);
            if graph
                .editing_comment
                .as_ref()
                .is_some_and(|edit| edit.id == comment_id)
            {
                graph.editing_comment = None;
            }
            if graph.selected_comment.as_deref() == Some(comment_id) {
                graph.selected_comment = None;
            }
            before != graph.graph.comments.len()
        };
        if removed {
            self.commit_active_graph(None);
            self.status = "Deleted comment".into();
        }
        cx.notify();
    }

    fn update_selected_comment(
        &mut self,
        updater: impl FnOnce(&mut CanvasComment),
        cx: &mut Context<Self>,
    ) {
        let Some(comment_id) = self
            .active_graph()
            .and_then(|graph| graph.selected_comment.clone())
        else {
            return;
        };
        let changed = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            let Some(comment) = graph
                .graph
                .comments
                .iter_mut()
                .find(|comment| comment.id == comment_id)
            else {
                return;
            };
            let before = comment.clone();
            updater(comment);
            *comment != before
        };
        if changed {
            let coalesce = format!("comment-style:{comment_id}");
            self.commit_active_graph(Some(&coalesce));
            self.status = "Updated comment style".into();
        }
        cx.notify();
    }

    fn begin_property_edit(
        &mut self,
        node_id: String,
        target: PropertyTarget,
        value: String,
        cx: &mut Context<Self>,
    ) {
        let had_comment = self
            .active_graph()
            .is_some_and(|graph| graph.editing_comment.is_some());
        if had_comment {
            self.finish_comment_edit(cx);
        }
        let label = format!("{target:?}");
        if let Some(graph) = self.active_graph_mut() {
            graph.selected_nodes = vec![node_id.clone()];
            graph.selected_node = Some(node_id.clone());
            graph.selected_wire = None;
            graph.selected_comment = None;
            graph.property_edit = Some(PropertyEdit {
                node_id,
                target,
                field: TextField::new(value),
            });
        }
        self.status = format!("Editing {label} · Enter to finish");
        cx.notify();
    }

    fn handle_inline_edit_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let keystroke = &event.keystroke;
        let key = keystroke.key.to_ascii_lowercase();
        let ctrl = keystroke.modifiers.control || keystroke.modifiers.platform;
        let alt = keystroke.modifiers.alt;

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
            if let Some(graph) = self.active_graph_mut() {
                if let Some(edit) = graph.editing_comment.as_mut() {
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
                        {
                            if comment.text != value {
                                comment.text = value;
                                changed = true;
                            }
                        }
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
        if let Some(graph) = self.active_graph_mut() {
            if let Some(edit) = graph.property_edit.as_mut() {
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
            if applied {
                let coalesce = format!("property:{node_id}:{target:?}");
                self.commit_active_graph(Some(&coalesce));
                self.status = format!("Updated {target:?}");
            }
            cx.notify();
        }
        true
    }

    fn set_node_event_signal(
        &mut self,
        node_id: &str,
        signal_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let signal = signal_id.and_then(|id| {
            self.active_graph()
                .and_then(|graph| graph.signals.iter().find(|signal| signal.id == id).cloned())
        });
        let changed = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            graph
                .graph
                .node_mut(node_id)
                .is_some_and(|node| select_event_signal(node, signal.as_ref()))
        };
        if changed {
            let coalesce = format!("event-config:{node_id}");
            self.commit_active_graph(Some(&coalesce));
            self.status = match &signal {
                Some(signal) => format!("Bound event signal '{}'", signal.name),
                None => "Using legacy event name".into(),
            };
        }
        cx.notify();
    }

    fn set_node_event_mode(&mut self, node_id: &str, mode: EventMode, cx: &mut Context<Self>) {
        let changed = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            graph
                .graph
                .node_mut(node_id)
                .is_some_and(|node| set_event_mode(node, mode))
        };
        if changed {
            let coalesce = format!("event-config:{node_id}");
            self.commit_active_graph(Some(&coalesce));
            self.status = format!("Listener dispatch: {mode:?}");
        }
        cx.notify();
    }

    fn set_node_variable_name(&mut self, node_id: &str, name: String, cx: &mut Context<Self>) {
        let Some(variables) = self.active_graph().map(|graph| graph.variables.clone()) else {
            return;
        };
        let Some(pin_id) = self.active_graph().and_then(|graph| {
            graph
                .graph
                .node(node_id)
                .map(|_| new_entity_id(&graph.graph, "pin"))
        }) else {
            return;
        };
        let changed = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            graph.graph.node_mut(node_id).is_some_and(|node| {
                let mut next_id = Some(pin_id);
                sync_variable_node(node, &name, &variables, |_| {
                    next_id.take().unwrap_or_else(|| "pin-extra".into())
                })
            })
        };
        if changed {
            let coalesce = format!("node-config:{node_id}");
            self.commit_active_graph(Some(&coalesce));
            self.status = if name.trim().is_empty() {
                "Cleared graph variable binding".into()
            } else {
                format!("Bound variable '{}'", name.trim())
            };
        }
        cx.notify();
    }

    fn add_node_exec_pin(&mut self, node_id: &str, side: PinSide, cx: &mut Context<Self>) {
        let Some(pin_id) = self
            .active_graph()
            .map(|graph| new_entity_id(&graph.graph, "pin"))
        else {
            return;
        };
        let outcome = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            graph
                .graph
                .node_mut(node_id)
                .map(|node| add_exec_pin(node, side, |_| pin_id.clone()))
        };
        match outcome {
            Some(Ok(true)) => {
                let coalesce = format!("exec-pins:{node_id}");
                self.commit_active_graph(Some(&coalesce));
                self.status = format!("Added exec {side:?} pin");
            }
            Some(Err(message)) => self.status = message,
            _ => {}
        }
        cx.notify();
    }

    fn remove_node_exec_pin(&mut self, node_id: &str, pin_id: &str, cx: &mut Context<Self>) {
        let outcome = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            let result = graph
                .graph
                .node_mut(node_id)
                .map(|node| remove_exec_pin(node, pin_id));
            match result {
                Some(Ok(true)) => {
                    graph.graph.wires.retain(|wire| {
                        wire.source_pin_id != pin_id && wire.target_pin_id != pin_id
                    });
                    Some(Ok(()))
                }
                Some(Ok(false)) => Some(Ok(())),
                Some(Err(message)) => Some(Err(message)),
                None => None,
            }
        };
        match outcome {
            Some(Ok(())) => {
                self.commit_active_graph(None);
                self.status = "Removed exec pin".into();
            }
            Some(Err(message)) => self.status = message,
            None => {}
        }
        cx.notify();
    }

    fn add_node_break_output(&mut self, node_id: &str, cx: &mut Context<Self>) {
        let Some(pin_id) = self
            .active_graph()
            .map(|graph| new_entity_id(&graph.graph, "pin"))
        else {
            return;
        };
        let changed = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            graph
                .graph
                .node_mut(node_id)
                .is_some_and(|node| add_break_tuple_output(node, |_| pin_id.clone()))
        };
        if changed {
            self.commit_active_graph(None);
            self.status = "Added tuple output".into();
        }
        cx.notify();
    }

    fn remove_node_break_output(&mut self, node_id: &str, pin_id: &str, cx: &mut Context<Self>) {
        let changed = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            let changed = graph
                .graph
                .node_mut(node_id)
                .is_some_and(|node| remove_break_tuple_output(node, pin_id));
            if changed {
                graph
                    .graph
                    .wires
                    .retain(|wire| wire.source_pin_id != pin_id && wire.target_pin_id != pin_id);
            }
            changed
        };
        if changed {
            self.commit_active_graph(None);
            self.status = "Removed tuple output".into();
        } else {
            self.status = "At least one tuple output is required".into();
        }
        cx.notify();
    }

    fn add_graph_io_pin(&mut self, node_id: &str, title: &str, cx: &mut Context<Self>) {
        let Some(pin_id) = self
            .active_graph()
            .map(|graph| new_entity_id(&graph.graph, "pin"))
        else {
            return;
        };
        let changed = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            graph.graph.node_mut(node_id).is_some_and(|node| {
                if title == "start" {
                    add_start_input(node, |_| pin_id.clone())
                } else {
                    add_return_output(node, |_| pin_id.clone())
                }
            })
        };
        if changed {
            self.commit_active_graph(None);
            self.status = if title == "start" {
                "Added graph input".into()
            } else {
                "Added graph output".into()
            };
        }
        cx.notify();
    }

    fn remove_graph_io_pin(&mut self, node_id: &str, pin_id: &str, cx: &mut Context<Self>) {
        let changed = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            let changed = graph
                .graph
                .node_mut(node_id)
                .is_some_and(|node| remove_pin(node, pin_id));
            if changed {
                graph
                    .graph
                    .wires
                    .retain(|wire| wire.source_pin_id != pin_id && wire.target_pin_id != pin_id);
            }
            changed
        };
        if changed {
            self.commit_active_graph(None);
            self.status = "Removed graph interface pin".into();
        }
        cx.notify();
    }

    fn toggle_node_callable_reference(
        &mut self,
        node_id: &str,
        expose: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(pin_id) = self
            .active_graph()
            .map(|graph| new_entity_id(&graph.graph, "pin"))
        else {
            return;
        };
        let (changed, removed) = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            let mut next_id = Some(pin_id);
            let result = graph.graph.node_mut(node_id).map(|node| {
                sync_callable_reference(node, expose, |_| {
                    next_id.take().unwrap_or_else(|| "pin-extra".into())
                })
            });
            let Some((changed, removed)) = result else {
                return;
            };
            if changed && !removed.is_empty() {
                graph.graph.wires.retain(|wire| {
                    !removed.contains(&wire.source_pin_id) && !removed.contains(&wire.target_pin_id)
                });
            }
            (changed, removed)
        };
        let _ = removed;
        if changed {
            let coalesce = format!("node-config:{node_id}");
            self.commit_active_graph(Some(&coalesce));
            self.status = if expose {
                "Exposed callable reference".into()
            } else {
                "Removed callable reference".into()
            };
        }
        cx.notify();
    }

    fn toggle_node_callable_frozen(&mut self, node_id: &str, frozen: bool, cx: &mut Context<Self>) {
        let changed = {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            graph
                .graph
                .node_mut(node_id)
                .is_some_and(|node| set_callable_frozen(node, frozen))
        };
        if changed {
            let coalesce = format!("node-config:{node_id}");
            self.commit_active_graph(Some(&coalesce));
            self.status = if frozen {
                "Callable inputs frozen at enqueue".into()
            } else {
                "Callable inputs read live".into()
            };
        }
        cx.notify();
    }

    fn on_comment_mouse_down(
        &mut self,
        comment_id: String,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button != MouseButton::Left {
            return;
        }
        window.focus(&self.focus_handle, cx);
        let editing_same = self
            .active_graph()
            .and_then(|graph| graph.editing_comment.as_ref())
            .is_some_and(|edit| edit.id == comment_id);
        if editing_same {
            cx.stop_propagation();
            return;
        }
        self.finish_inline_edits(cx);
        let canvas_pos = self.canvas_local(event.position);
        let Some(graph) = self.active_graph_mut() else {
            return;
        };
        graph.select_only_comment(&comment_id);
        if event.click_count >= 2 {
            self.drag = DragState::Idle;
            self.begin_comment_edit(&comment_id, cx);
            cx.stop_propagation();
            cx.notify();
            return;
        }
        let start_world = graph.viewport.screen_to_world(canvas_pos);
        graph.pointer_world = start_world;
        let Some(comment) = graph
            .graph
            .comments
            .iter()
            .find(|comment| comment.id == comment_id)
            .cloned()
        else {
            return;
        };
        let sticky_nodes = if comment.kind == "area" && comment.stick_to_nodes {
            graph
                .graph
                .nodes
                .iter()
                .filter(|node| {
                    let center_x = node.x + node.width / 2.0;
                    let center_y = node.y + node.height / 2.0;
                    center_x >= comment.x
                        && center_x <= comment.x + comment.width
                        && center_y >= comment.y
                        && center_y <= comment.y + comment.height
                })
                .map(|node| (node.id.clone(), node.x, node.y))
                .collect()
        } else {
            Vec::new()
        };
        self.drag = DragState::Comment {
            id: comment_id.clone(),
            origin_x: comment.x,
            origin_y: comment.y,
            start_world,
            sticky_nodes,
            moved: false,
        };
        self.status = format!("Selected comment {comment_id}");
        cx.stop_propagation();
        cx.notify();
    }

    fn on_comment_resize_mouse_down(
        &mut self,
        comment_id: String,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button != MouseButton::Left {
            return;
        }
        window.focus(&self.focus_handle, cx);
        let editing_same = self
            .active_graph()
            .and_then(|graph| graph.editing_comment.as_ref())
            .is_some_and(|edit| edit.id == comment_id);
        if editing_same {
            cx.stop_propagation();
            return;
        }
        self.finish_inline_edits(cx);
        let canvas_pos = self.canvas_local(event.position);
        let Some(graph) = self.active_graph_mut() else {
            return;
        };
        graph.select_only_comment(&comment_id);
        let start_world = graph.viewport.screen_to_world(canvas_pos);
        graph.pointer_world = start_world;
        let Some((start_width, start_height)) = graph
            .graph
            .comments
            .iter()
            .find(|comment| comment.id == comment_id)
            .map(|comment| (comment.width, comment.height))
        else {
            return;
        };
        self.drag = DragState::CommentResize {
            id: comment_id,
            start_width,
            start_height,
            start_world,
            moved: false,
        };
        cx.stop_propagation();
        cx.notify();
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let key = keystroke.key.to_ascii_lowercase();
        let ctrl = keystroke.modifiers.control || keystroke.modifiers.platform;
        let alt = keystroke.modifiers.alt;

        if self.modal.is_some() {
            let mut close_modal = false;
            let mut submit_modal = false;
            let mut save_settings = false;
            let node_search_count = match &self.modal {
                Some(Modal::NodeSearch { mode, query, .. }) => match mode {
                    SearchMode::Insert => self.palette_definitions(&query.value).len(),
                    SearchMode::Select => self.palette_select_nodes(&query.value).len(),
                },
                _ => 0,
            };
            match self.modal.as_mut().unwrap() {
                Modal::Confirm { .. } => {
                    if key == "escape" {
                        close_modal = true;
                    }
                }
                Modal::Settings => match key.as_str() {
                    "escape" => close_modal = true,
                    "enter" => save_settings = true,
                    "tab" => {
                        self.settings_focus = match (self.settings_focus, keystroke.modifiers.shift)
                        {
                            (SettingsField::Executable, true) => SettingsField::Password,
                            (SettingsField::Executable, false) => SettingsField::ServerUrl,
                            (SettingsField::ServerUrl, true) => SettingsField::Executable,
                            (SettingsField::ServerUrl, false) => SettingsField::Password,
                            (SettingsField::Password, true) => SettingsField::ServerUrl,
                            (SettingsField::Password, false) => SettingsField::Executable,
                        };
                    }
                    _ => {
                        let field = match self.settings_focus {
                            SettingsField::Executable => &mut self.settings_executable,
                            SettingsField::ServerUrl => &mut self.settings_server_url,
                            SettingsField::Password => &mut self.settings_password,
                        };
                        apply_text_field_key(field, &key, keystroke.key_char.as_deref(), ctrl, alt);
                    }
                },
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
                Modal::Output { .. } => {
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
                        if let Some(text) = keystroke.key_char.as_deref() {
                            if !ctrl && !alt && !text.is_empty() {
                                path.insert(text);
                            }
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
                        if let Some(text) = keystroke.key_char.as_deref() {
                            if !ctrl && !alt && !text.is_empty() {
                                if *focus_name {
                                    name.insert(text)
                                } else {
                                    parent.insert(text)
                                }
                            }
                        }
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
                        if let Some(text) = keystroke.key_char.as_deref() {
                            if !ctrl && !alt && !text.is_empty() {
                                query.insert(text);
                                *selected = 0;
                            }
                        }
                    }
                },
            }
            if close_modal {
                self.modal = None;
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

        let editing_text = self
            .active_tab()
            .is_some_and(|tab| matches!(tab.body, TabBody::Text(_)));
        if !editing_text && self.active_graph().is_some() {
            if self.active_graph().is_some_and(|graph| {
                graph.editing_comment.is_some() || graph.property_edit.is_some()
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
            if !ctrl && !alt && key == "a" {
                self.open_node_search(SearchMode::Insert, cx);
                cx.stop_propagation();
                return;
            }
            if !ctrl && !alt && key == "s" {
                self.open_node_search(SearchMode::Select, cx);
                cx.stop_propagation();
                return;
            }
            if !ctrl && !alt && key == "w" {
                self.wire_selected_nodes(cx);
                cx.stop_propagation();
                return;
            }
            if !ctrl && !alt && key == "c" {
                if keystroke.modifiers.shift {
                    self.add_area_comment(cx);
                } else {
                    self.add_free_comment(cx);
                }
                cx.stop_propagation();
                return;
            }
            if !ctrl && !alt && key == "[" {
                if let Some(graph) = self.active_graph_mut() {
                    if let Some(id) = graph
                        .selected_nodes
                        .first()
                        .cloned()
                        .or_else(|| default_node_order(&graph.graph).first().cloned())
                    {
                        graph.select_only_node(&id);
                    }
                }
                cx.notify();
                cx.stop_propagation();
                return;
            }
            if !ctrl && !alt && key == "]" {
                if let Some(graph) = self.active_graph_mut() {
                    if let Some(id) = graph
                        .selected_nodes
                        .last()
                        .cloned()
                        .or_else(|| default_node_order(&graph.graph).last().cloned())
                    {
                        graph.select_only_node(&id);
                    }
                }
                cx.notify();
                cx.stop_propagation();
                return;
            }
            let navigation = if ctrl {
                match key.as_str() {
                    "h" => Some((DirectionKey::Left, true)),
                    "j" => Some((DirectionKey::Down, true)),
                    "k" => Some((DirectionKey::Up, true)),
                    "l" => Some((DirectionKey::Right, true)),
                    _ => None,
                }
            } else if !alt {
                match key.as_str() {
                    "h" => Some((DirectionKey::Left, false)),
                    "j" => Some((DirectionKey::Down, false)),
                    "k" => Some((DirectionKey::Up, false)),
                    "l" => Some((DirectionKey::Right, false)),
                    _ => None,
                }
            } else {
                None
            };
            if let Some((direction, movement)) = navigation {
                if movement {
                    let step = if keystroke.modifiers.shift { 1.0 } else { 10.0 };
                    let (dx, dy) = match direction {
                        DirectionKey::Left => (-step, 0.0),
                        DirectionKey::Right => (step, 0.0),
                        DirectionKey::Up => (0.0, -step),
                        DirectionKey::Down => (0.0, step),
                    };
                    self.move_selected_nodes(dx, dy);
                } else {
                    self.navigate_graph(direction);
                }
                cx.notify();
                cx.stop_propagation();
                return;
            }
            return;
        }

        let changed = match self.active_tab_mut() {
            Some(OpenTab {
                body: TabBody::Text(text),
                ..
            }) => match key.as_str() {
                "backspace" => {
                    delete_prev(&mut text.content, &mut text.cursor);
                    true
                }
                "delete" => {
                    delete_next(&mut text.content, &mut text.cursor);
                    true
                }
                "left" => {
                    move_left(&text.content, &mut text.cursor);
                    false
                }
                "right" => {
                    move_right(&text.content, &mut text.cursor);
                    false
                }
                "up" => {
                    move_up(&text.content, &mut text.cursor);
                    false
                }
                "down" => {
                    move_down(&text.content, &mut text.cursor);
                    false
                }
                "home" => {
                    move_home(&text.content, &mut text.cursor);
                    false
                }
                "end" => {
                    move_end(&text.content, &mut text.cursor);
                    false
                }
                "enter" => {
                    insert_text(&mut text.content, &mut text.cursor, "\n");
                    true
                }
                "tab" => {
                    insert_text(&mut text.content, &mut text.cursor, "    ");
                    true
                }
                _ => {
                    if let Some(insert) = keystroke.key_char.as_deref() {
                        if !ctrl && !alt && !insert.is_empty() && !event.prefer_character_input {
                            insert_text(&mut text.content, &mut text.cursor, insert);
                            true
                        } else if let Some(insert) = keystroke.key_char.as_deref() {
                            if !ctrl && !alt && !insert.is_empty() {
                                insert_text(&mut text.content, &mut text.cursor, insert);
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        }
                    } else {
                        false
                    }
                }
            },
            _ => false,
        };
        if changed {
            if let Some(OpenTab {
                body: TabBody::Text(text),
                ..
            }) = self.active_tab_mut()
            {
                let line = line_index_at(&text.content, text.cursor);
                if line < text.scroll_line {
                    text.scroll_line = line;
                } else if line > text.scroll_line + 30 {
                    text.scroll_line = line.saturating_sub(30);
                }
            }
            self.status = "Modified".into();
        }
        cx.notify();
        cx.stop_propagation();
    }

    fn canvas_local(&self, position: Point<Pixels>) -> Vec2 {
        let origin = self.canvas_origin.get();
        Vec2::new(
            position.x.as_f32() - origin.x,
            position.y.as_f32() - origin.y,
        )
    }

    fn hit_test_node(&self, graph: &GraphState, position: Point<Pixels>) -> Option<String> {
        let world = graph.viewport.screen_to_world(self.canvas_local(position));
        graph
            .graph
            .nodes
            .iter()
            .rev()
            .find(|node| {
                world.x >= node.x
                    && world.x <= node.x + node.width
                    && world.y >= node.y
                    && world.y <= node.y + node.height
            })
            .map(|node| node.id.clone())
    }

    fn hit_test_pin_world(
        graph: &GraphState,
        world: Vec2,
        exclude: Option<(&str, &str)>,
    ) -> Option<(String, String)> {
        let mut best: Option<(String, String, f32)> = None;
        for node in graph.graph.nodes.iter().rev() {
            for pin in &node.pins {
                if exclude.is_some_and(|(node_id, pin_id)| node_id == node.id && pin_id == pin.id) {
                    continue;
                }
                let Some(position) = pin_absolute_position(node, &pin.id) else {
                    continue;
                };
                let distance =
                    ((position.x - world.x).powi(2) + (position.y - world.y).powi(2)).sqrt();
                if distance <= 18.0
                    && best
                        .as_ref()
                        .is_none_or(|(_, _, best_distance)| distance < *best_distance)
                {
                    best = Some((node.id.clone(), pin.id.clone(), distance));
                }
            }
        }
        best.map(|(node_id, pin_id, _)| (node_id, pin_id))
    }

    fn hit_test_wire_world(graph: &GraphState, world: Vec2) -> Option<String> {
        let mut best: Option<(String, f32)> = None;
        for wire in &graph.graph.wires {
            let distance = wire_hit_distance(&graph.graph, wire, world);
            if distance <= 12.0
                && best
                    .as_ref()
                    .is_none_or(|(_, best_distance)| distance < *best_distance)
            {
                best = Some((wire.id.clone(), distance));
            }
        }
        best.map(|(id, _)| id)
    }

    fn begin_node_interaction(
        &mut self,
        node_id: String,
        event: &MouseDownEvent,
        cx: &mut Context<Self>,
    ) {
        self.finish_inline_edits(cx);
        let toggle = event.modifiers.shift || event.modifiers.control || event.modifiers.platform;
        let start_world;
        let origins;
        {
            let Some(graph) = self.active_graph() else {
                return;
            };
            start_world = graph
                .viewport
                .screen_to_world(self.canvas_local(event.position));
        }
        {
            let Some(graph) = self.active_graph_mut() else {
                return;
            };
            graph.pointer_world = start_world;
            if toggle {
                if let Some(index) = graph
                    .selected_nodes
                    .iter()
                    .position(|candidate| candidate == &node_id)
                {
                    graph.selected_nodes.remove(index);
                } else {
                    graph.selected_nodes.push(node_id.clone());
                }
                graph.selected_node = graph.selected_nodes.last().cloned();
            } else {
                if !graph.selected_nodes.contains(&node_id) {
                    graph.selected_nodes = vec![node_id.clone()];
                }
                graph.selected_node = Some(node_id.clone());
            }
            graph.selected_wire = None;
            graph.selected_comment = None;
            origins = if graph.selected_nodes.contains(&node_id) {
                graph
                    .selected_nodes
                    .iter()
                    .filter_map(|id| {
                        graph
                            .graph
                            .node(id)
                            .map(|node| (id.clone(), node.x, node.y))
                    })
                    .collect::<Vec<_>>()
            } else {
                Vec::new()
            };
        }
        if origins.is_empty() {
            self.drag = DragState::Idle;
            self.status = format!("Deselected {node_id}");
        } else {
            self.drag = DragState::Node {
                id: node_id.clone(),
                origins: origins.clone(),
                start_world,
                moved: false,
            };
            self.status = if origins.len() > 1 {
                format!("Selected {} nodes", origins.len())
            } else {
                format!("Selected {node_id}")
            };
        }
        cx.notify();
    }

    fn on_canvas_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle, cx);
        if event.button != MouseButton::Left {
            return;
        }
        self.finish_inline_edits(cx);
        let Some(graph) = self.active_graph() else {
            return;
        };
        let world = graph
            .viewport
            .screen_to_world(self.canvas_local(event.position));
        let node_hit = self.hit_test_node(graph, event.position);
        let wire_hit = if node_hit.is_none() {
            Self::hit_test_wire_world(graph, world)
        } else {
            None
        };
        if let Some(node_id) = node_hit {
            if let Some(graph) = self.active_graph_mut() {
                graph.pointer_world = world;
            }
            self.begin_node_interaction(node_id, event, cx);
            cx.notify();
            return;
        }
        if let Some(wire_id) = wire_hit {
            if let Some(graph) = self.active_graph_mut() {
                graph.pointer_world = world;
                graph.selected_wire = Some(wire_id.clone());
                graph.selected_nodes.clear();
                graph.selected_node = None;
                graph.selected_comment = None;
            }
            self.drag = DragState::Idle;
            self.status = format!("Selected wire {wire_id}");
            cx.notify();
            return;
        }
        if let Some(graph) = self.active_graph_mut() {
            graph.clear_selection();
            graph.pointer_world = world;
        }
        self.drag = DragState::Pan {
            last: event.position,
        };
        self.status = "Panning canvas".into();
        cx.notify();
    }

    fn on_node_mouse_down(
        &mut self,
        node_id: String,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button != MouseButton::Left {
            return;
        }
        window.focus(&self.focus_handle, cx);
        self.begin_node_interaction(node_id, event, cx);
        cx.stop_propagation();
        cx.notify();
    }

    fn on_pin_mouse_down(
        &mut self,
        node_id: String,
        pin_id: String,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button != MouseButton::Left {
            return;
        }
        window.focus(&self.focus_handle, cx);
        self.drag = DragState::Wire {
            origin_node_id: node_id,
            origin_pin_id: pin_id,
        };
        self.status = "Drag to a compatible pin to connect".into();
        cx.stop_propagation();
        cx.notify();
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let world = self.active_graph().map(|graph| {
            graph
                .viewport
                .screen_to_world(self.canvas_local(event.position))
        });
        if let (Some(graph), Some(world)) = (self.active_graph_mut(), world) {
            graph.pointer_world = world;
        }
        if matches!(self.drag, DragState::Idle) {
            return;
        }
        match self.drag.clone() {
            DragState::Idle => return,
            DragState::Pan { last } => {
                let delta = Vec2::new(
                    (event.position.x - last.x).as_f32(),
                    (event.position.y - last.y).as_f32(),
                );
                if let Some(graph) = self.active_graph_mut() {
                    graph.viewport.pan_by(delta);
                }
                self.drag = DragState::Pan {
                    last: event.position,
                };
            }
            DragState::Node {
                id,
                origins,
                start_world,
                moved,
            } => {
                let world = world.unwrap_or(start_world);
                let delta = Vec2::new(world.x - start_world.x, world.y - start_world.y);
                if let Some(graph) = self.active_graph_mut() {
                    for (node_id, origin_x, origin_y) in &origins {
                        if let Some(node) = graph.graph.node_mut(node_id) {
                            node.x = origin_x + delta.x;
                            node.y = origin_y + delta.y;
                        }
                    }
                    if delta.x.abs() > 0.01 || delta.y.abs() > 0.01 {
                        graph.dirty = true;
                    }
                }
                self.drag = DragState::Node {
                    id,
                    origins,
                    start_world,
                    moved: moved || delta.x.abs() > 0.01 || delta.y.abs() > 0.01,
                };
            }
            DragState::Wire { .. } => {}
            DragState::Comment {
                id,
                origin_x,
                origin_y,
                start_world,
                sticky_nodes,
                moved,
            } => {
                let world = world.unwrap_or(start_world);
                let x = (origin_x + world.x - start_world.x).round();
                let y = (origin_y + world.y - start_world.y).round();
                let delta = Vec2::new(x - origin_x, y - origin_y);
                let did_move = delta.x.abs() > 0.01 || delta.y.abs() > 0.01;
                if let Some(graph) = self.active_graph_mut() {
                    if let Some(comment) = graph
                        .graph
                        .comments
                        .iter_mut()
                        .find(|comment| comment.id == id)
                    {
                        comment.x = x;
                        comment.y = y;
                    }
                    if !sticky_nodes.is_empty() {
                        for (node_id, node_origin_x, node_origin_y) in &sticky_nodes {
                            if let Some(node) = graph.graph.node_mut(node_id) {
                                node.x = (node_origin_x + delta.x).round();
                                node.y = (node_origin_y + delta.y).round();
                            }
                        }
                    }
                    if did_move {
                        graph.dirty = true;
                    }
                }
                self.drag = DragState::Comment {
                    id,
                    origin_x,
                    origin_y,
                    start_world,
                    sticky_nodes,
                    moved: moved || did_move,
                };
            }
            DragState::CommentResize {
                id,
                start_width,
                start_height,
                start_world,
                moved,
            } => {
                let world = world.unwrap_or(start_world);
                let width = (start_width + world.x - start_world.x).max(140.0).round();
                let height = (start_height + world.y - start_world.y).max(80.0).round();
                let did_resize =
                    (width - start_width).abs() > 0.01 || (height - start_height).abs() > 0.01;
                if let Some(graph) = self.active_graph_mut() {
                    if let Some(comment) = graph
                        .graph
                        .comments
                        .iter_mut()
                        .find(|comment| comment.id == id)
                    {
                        comment.width = width;
                        comment.height = height;
                    }
                    if did_resize {
                        graph.dirty = true;
                    }
                }
                self.drag = DragState::CommentResize {
                    id,
                    start_width,
                    start_height,
                    start_world,
                    moved: moved || did_resize,
                };
            }
        }
        cx.notify();
    }

    fn on_mouse_up(&mut self, event: &MouseUpEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.drag, DragState::Idle) {
            return;
        }
        let drag = std::mem::replace(&mut self.drag, DragState::Idle);
        let world = self.active_graph().map(|graph| {
            graph
                .viewport
                .screen_to_world(self.canvas_local(event.position))
        });
        if let (Some(graph), Some(world)) = (self.active_graph_mut(), world) {
            graph.pointer_world = world;
        }
        match drag {
            DragState::Idle => {}
            DragState::Pan { .. } => {}
            DragState::Node { moved, origins, .. } => {
                if moved {
                    self.commit_active_graph(Some("node-drag"));
                    self.status = if origins.len() > 1 {
                        format!("Moved {} nodes", origins.len())
                    } else {
                        "Moved node".into()
                    };
                } else {
                    let selected = self
                        .active_graph()
                        .and_then(|graph| graph.selected_node.clone());
                    self.status = match selected {
                        Some(node) => format!("Selected {node}"),
                        None => {
                            "Ready · drag background to pan · scroll to zoom · drag a node".into()
                        }
                    };
                }
            }
            DragState::Wire {
                origin_node_id,
                origin_pin_id,
            } => {
                let target = self
                    .active_graph()
                    .map(|graph| graph.pointer_world)
                    .and_then(|world| {
                        self.active_graph().and_then(|graph| {
                            Self::hit_test_pin_world(
                                graph,
                                world,
                                Some((origin_node_id.as_str(), origin_pin_id.as_str())),
                            )
                        })
                    });
                let elbowed = self.config.edge_style == EdgeStyle::Orthogonal;
                let outcome = {
                    let Some(graph) = self.active_graph_mut() else {
                        return;
                    };
                    if let Some((target_node_id, target_pin_id)) = target {
                        let normalized = normalize_connection(
                            &graph.graph,
                            &origin_node_id,
                            &origin_pin_id,
                            &target_node_id,
                            &target_pin_id,
                        );
                        match normalized {
                            None => Some(Err("Connect an output pin to an input pin".to_string())),
                            Some((source_pin_id, target_pin_id)) => {
                                let check = validate_connection_pins(
                                    &graph.graph,
                                    &source_pin_id,
                                    &target_pin_id,
                                );
                                if !check.ok {
                                    Some(Err(check
                                        .reason
                                        .unwrap_or("Invalid connection")
                                        .to_string()))
                                } else {
                                    let wire_id = new_entity_id(&graph.graph, "wire");
                                    if let Some(wire) = build_wire(
                                        &graph.graph,
                                        &wire_id,
                                        &source_pin_id,
                                        &target_pin_id,
                                        elbowed,
                                    ) {
                                        graph.graph.wires.push(wire);
                                        Some(Ok((source_pin_id, target_pin_id)))
                                    } else {
                                        Some(Err("Could not build wire".to_string()))
                                    }
                                }
                            }
                        }
                    } else {
                        None
                    }
                };
                match outcome {
                    Some(Ok((source, target))) => {
                        self.commit_active_graph(None);
                        self.status = format!("Connected {source} → {target}");
                    }
                    Some(Err(message)) => {
                        self.status = message;
                    }
                    None => {
                        self.status = "Connection cancelled".into();
                    }
                }
            }
            DragState::Comment { moved, .. } => {
                if moved {
                    self.commit_active_graph(Some("comment-drag"));
                    self.status = "Moved comment".into();
                }
            }
            DragState::CommentResize { moved, .. } => {
                if moved {
                    self.commit_active_graph(Some("comment-resize"));
                    self.status = "Resized comment".into();
                }
            }
        }
        cx.notify();
    }

    fn on_scroll(&mut self, event: &ScrollEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let scroll_y = match event.delta {
            ScrollDelta::Pixels(delta) => delta.y.as_f32(),
            ScrollDelta::Lines(delta) => delta.y * 14.0,
        };
        let anchor = self.canvas_local(event.position);
        let factor = (-scroll_y * 0.002).exp();
        if let Some(graph) = self.active_graph_mut() {
            graph.viewport.zoom_at(anchor, factor);
            graph.pointer_world = graph.viewport.screen_to_world(anchor);
            self.status = format!("Zoom {:.0}%", graph.viewport.zoom * 100.0);
        }
        cx.notify();
    }

    fn render_comment(
        &self,
        comment: &CanvasComment,
        graph: &GraphState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let zoom = graph.viewport.zoom;
        let screen = graph
            .viewport
            .world_to_screen(Vec2::new(comment.x, comment.y));
        let width = (comment.width * zoom).max(60.0);
        let height = (comment.height * zoom).max(24.0);
        let selected = graph.selected_comment.as_deref() == Some(comment.id.as_str());
        let editing = graph
            .editing_comment
            .as_ref()
            .filter(|edit| edit.id == comment.id);
        let is_area = comment.kind == "area";
        let stroke = comment_stroke_rgb(comment);
        let background = comment_background_rgba(comment);
        let card_bg = match background {
            Some(color) => rgba(color),
            None if is_area => rgba(0x0f1219cc),
            None => rgba(0x0c0f15dd),
        };
        let border = if selected { rgb(ACCENT) } else { rgb(stroke) };
        let text = editing
            .map(|edit| format!("{}▌", edit.field.value))
            .unwrap_or_else(|| comment.text.clone());
        let text_size = (if is_area { 11.5 } else { 13.0 } * zoom).clamp(8.0, 20.0);
        let comment_id = comment.id.clone();
        let delete_id = comment.id.clone();
        let resize_id = comment.id.clone();

        let mut card = div()
            .id(format!("comment-{}", comment.id))
            .absolute()
            .left(px(screen.x))
            .top(px(screen.y))
            .w(px(width))
            .h(px(height))
            .rounded(px(if is_area { 8.0 } else { 4.0 }))
            .bg(card_bg)
            .border_1()
            .when(selected, |card| card.border_2())
            .border_color(border)
            .overflow_hidden()
            .cursor(if is_area {
                CursorStyle::OpenHand
            } else {
                CursorStyle::PointingHand
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.on_comment_mouse_down(comment_id.clone(), event, window, cx);
                }),
            );

        if is_area {
            card = card.child(
                div()
                    .absolute()
                    .left(px(10.0))
                    .top(px(8.0))
                    .max_w(px((width - 48.0).max(20.0)))
                    .px_1()
                    .py_0p5()
                    .rounded(px(3.0))
                    .bg(rgba(0x0c0f15bb))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .text_size(px(text_size))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(stroke))
                    .child(text),
            );
            card = card.child(
                div()
                    .id(format!("comment-resize-{}", comment.id))
                    .absolute()
                    .right_0()
                    .bottom_0()
                    .w(px(16.0))
                    .h(px(16.0))
                    .border_r_2()
                    .border_b_2()
                    .border_color(rgb(stroke))
                    .cursor(CursorStyle::ResizeRight)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            this.on_comment_resize_mouse_down(resize_id.clone(), event, window, cx);
                        }),
                    ),
            );
        } else {
            card = card.child(
                div()
                    .size_full()
                    .px(px((8.0 * zoom).max(4.0)))
                    .py(px((5.0 * zoom).max(3.0)))
                    .border_l_2()
                    .border_color(rgb(stroke))
                    .text_size(px(text_size))
                    .text_color(rgb(stroke))
                    .child(text),
            );
        }

        card = card.child(
            div()
                .id(format!("comment-delete-{}", comment.id))
                .absolute()
                .right_1()
                .top_1()
                .w(px(16.0))
                .h(px(16.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(3.0))
                .text_size(px(11.0))
                .text_color(rgb(MUTED))
                .hover(|style| style.bg(rgba(0xe06c7533)).text_color(rgb(ERROR)))
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|_, _: &MouseDownEvent, _window, cx| {
                        cx.stop_propagation();
                    }),
                )
                .child("×")
                .on_click(cx.listener(move |this, _: &gpui::ClickEvent, _window, cx| {
                    cx.stop_propagation();
                    this.delete_comment(&delete_id, cx);
                })),
        );

        card.into_any_element()
    }

    fn render_node(
        &self,
        node: &CanvasNode,
        graph: &GraphState,
        severity: Option<Severity>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let zoom = graph.viewport.zoom;
        let screen = graph.viewport.world_to_screen(Vec2::new(node.x, node.y));
        let selected = graph.selected_nodes.iter().any(|id| id == &node.id);
        let border_color = if selected {
            rgb(ACCENT)
        } else {
            match severity {
                Some(Severity::Error) => rgb(ERROR),
                Some(Severity::Warning) => rgb(WARNING),
                None => rgb(BORDER),
            }
        };
        let header_bg = if selected {
            rgb(NODE_SELECTED)
        } else {
            rgb(NODE_HEADER)
        };
        let kind_label = match node.kind {
            CanvasNodeKind::Script => "script",
            CanvasNodeKind::Graph => "graph",
            CanvasNodeKind::Builtin => "builtin",
            CanvasNodeKind::Unresolved => "unresolved",
        };
        let layout = layout_pins(&node.pins);

        let mut pins: Vec<AnyElement> = Vec::new();
        for (index, pin) in layout.left.iter().enumerate() {
            pins.push(self.render_pin(node, pin, true, index, zoom, cx));
        }
        for (index, pin) in layout.right.iter().enumerate() {
            pins.push(self.render_pin(node, pin, false, index, zoom, cx));
        }

        let title_size = (13.0 * zoom).clamp(8.0, 22.0);
        let kind_size = (9.0 * zoom).clamp(7.0, 14.0);
        let badge = match severity {
            Some(Severity::Error) => Some(("!", ERROR)),
            Some(Severity::Warning) => Some(("!", WARNING)),
            None => None,
        };

        let node_id = node.id.clone();
        let mut header = div()
            .flex_1()
            .min_w_0()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_size(px(title_size))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(rgb(TEXT))
            .child(node.title.clone());
        if let Some((glyph, color)) = badge {
            header = header.child(div().ml_1().text_color(rgb(color)).child(glyph));
        }

        div()
            .absolute()
            .left(px(screen.x))
            .top(px(screen.y))
            .w(px(node.width * zoom))
            .h(px(node.height * zoom))
            .rounded(px(8.0 * zoom))
            .bg(rgb(NODE_BG))
            .border_1()
            .border_color(border_color)
            .overflow_hidden()
            .cursor(CursorStyle::PointingHand)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.on_node_mouse_down(node_id.clone(), event, window, cx);
                }),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .right_0()
                    .h(px(HEADER_HEIGHT * zoom))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px(px(10.0 * zoom))
                    .bg(header_bg)
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .child(header)
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(kind_size))
                            .text_color(rgb(MUTED))
                            .child(kind_label),
                    ),
            )
            .children(pins)
            .into_any_element()
    }

    fn render_pin(
        &self,
        node: &CanvasNode,
        pin: &CanvasPin,
        is_left: bool,
        index: usize,
        zoom: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let relative = pin_relative_position(node, &pin.id).unwrap_or(Vec2::new(
            if is_left {
                PIN_INSET
            } else {
                node.width - PIN_INSET
            },
            row_y(index),
        ));
        let dot_size = (10.0 * zoom).clamp(6.0, 16.0);
        let hit_size = (dot_size + 12.0 * zoom).clamp(14.0, 32.0);
        let pin_color = match pin.kind {
            PinKind::Exec => rgb(EXEC_PIN),
            PinKind::Data => rgb(DATA_PIN),
        };
        let node_id = node.id.clone();
        let pin_id = pin.id.clone();
        let mut children: Vec<AnyElement> = vec![
            div()
                .id(format!("pin-{}-{}", node.id, pin.id))
                .absolute()
                .left(px(relative.x * zoom - hit_size / 2.0))
                .top(px(relative.y * zoom - hit_size / 2.0))
                .w(px(hit_size))
                .h(px(hit_size))
                .flex()
                .items_center()
                .justify_center()
                .cursor(CursorStyle::Crosshair)
                .hover(|style| style.opacity(0.8))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        this.on_pin_mouse_down(node_id.clone(), pin_id.clone(), event, window, cx);
                    }),
                )
                .child(
                    div()
                        .w(px(dot_size))
                        .h(px(dot_size))
                        .rounded_full()
                        .bg(pin_color)
                        .border_1()
                        .border_color(rgb(NODE_BG)),
                )
                .into_any_element(),
        ];

        if pin.kind == PinKind::Data {
            if let Some(label) = &pin.label {
                let text_size = (10.0 * zoom).clamp(7.0, 16.0);
                let label_child = div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .whitespace_nowrap()
                            .text_size(px(text_size))
                            .text_color(rgb(TEXT))
                            .child(label.clone()),
                    )
                    .child(
                        div()
                            .whitespace_nowrap()
                            .text_size(px((9.0 * zoom).clamp(7.0, 14.0)))
                            .text_color(rgb(MUTED))
                            .child(pin.data_type.clone().unwrap_or_else(|| "any".into())),
                    );
                let positioner = if is_left {
                    div()
                        .absolute()
                        .left(px(relative.x * zoom + 9.0 * zoom))
                        .top(px(relative.y * zoom - 9.0 * zoom))
                        .h(px(18.0 * zoom))
                } else {
                    div()
                        .absolute()
                        .right(px((node.width - relative.x) * zoom + 9.0 * zoom))
                        .top(px(relative.y * zoom - 9.0 * zoom))
                        .h(px(18.0 * zoom))
                };
                children.push(positioner.child(label_child).into_any_element());
            }
        }
        let _ = pin.side;
        div().children(children).into_any_element()
    }

    fn render_top_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let project_label = self
            .project
            .as_ref()
            .map(|project| project_display_name(&project.model.root))
            .unwrap_or_else(|| "no project".into());
        let project_issues = self
            .project
            .as_ref()
            .map(|project| {
                project
                    .model
                    .nodes
                    .iter()
                    .filter(|node| !node.issues.is_empty())
                    .count()
                    + project.model.catalog_issues.len()
            })
            .unwrap_or(0);
        let backend_label = if self.backend.ok {
            format!(
                "Python {}",
                self.backend.python_version.as_deref().unwrap_or("ready")
            )
        } else {
            "backend unavailable".into()
        };
        let backend_color = if self.backend.ok { OK } else { ERROR };
        div()
            .h(px(42.0))
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .bg(rgb(PANEL))
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(
                div()
                    .text_size(px(14.0))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(rgb(ACCENT))
                    .child("SABER"),
            )
            .child(
                self.top_button("File", self.menu_open, cx, |app, window, cx| {
                    app.menu_open = !app.menu_open;
                    window.focus(&app.focus_handle, cx);
                    cx.notify();
                }),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(rgb(TEXT))
                    .child(project_label),
            )
            .child(
                div()
                    .min_w_0()
                    .max_w(px(360.0))
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .text_size(px(10.0))
                    .text_color(rgb(MUTED))
                    .child(
                        self.project
                            .as_ref()
                            .map(|project| project.model.root.clone())
                            .unwrap_or_else(|| "—".into()),
                    ),
            )
            .when(project_issues > 0, |row| {
                row.child(
                    div()
                        .px_2()
                        .py_0p5()
                        .rounded(px(4.0))
                        .bg(rgba(0xf2c14e22))
                        .text_size(px(10.0))
                        .text_color(rgb(WARNING))
                        .child(format!("{project_issues} catalog issues")),
                )
            })
            .child(div().flex_1())
            .when(self.active_tab().is_some(), |row| {
                row.child(
                    self.top_action_button("Save", "Ctrl+S", cx, |app, _window, cx| {
                        app.save_active_tab(cx);
                    }),
                )
            })
            .when(self.active_graph().is_some(), |row| {
                row.child(
                    self.top_action_button("Undo", "Ctrl+Z", cx, |app, _window, cx| {
                        app.undo_active_graph(cx);
                    }),
                )
                .child(self.top_action_button(
                    "Redo",
                    "Ctrl+Shift+Z",
                    cx,
                    |app, _window, cx| {
                        app.redo_active_graph(cx);
                    },
                ))
            })
            .child(
                self.top_action_button("Check", "Check graph", cx, |app, _window, cx| {
                    app.start_check(cx);
                }),
            )
            .child(
                self.top_action_button("Run", "Run graph", cx, |app, _window, cx| {
                    app.start_run(cx);
                }),
            )
            .child(
                self.top_action_button("Agent", "Start agent session", cx, |app, window, cx| {
                    app.open_agent_modal(window, cx);
                }),
            )
            .child(self.top_action_button(
                "Sessions",
                "OpenCode agent sessions",
                cx,
                |app, window, cx| {
                    app.modal = Some(Modal::Sessions);
                    app.menu_open = false;
                    window.focus(&app.focus_handle, cx);
                    cx.notify();
                },
            ))
            .child(
                self.top_action_button("Settings", "Settings", cx, |app, window, cx| {
                    app.open_settings_modal(window, cx);
                }),
            )
            .child(
                div()
                    .px_2()
                    .py_1()
                    .rounded(px(4.0))
                    .border_1()
                    .border_color(rgb(BORDER))
                    .text_size(px(10.0))
                    .text_color(rgb(backend_color))
                    .child(backend_label)
                    .into_any_element(),
            )
            .into_any_element()
    }

    fn top_button<F>(
        &self,
        label: &'static str,
        active: bool,
        cx: &mut Context<Self>,
        f: F,
    ) -> AnyElement
    where
        F: Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    {
        div()
            .id(format!("top-{label}"))
            .px_2()
            .py_1()
            .rounded(px(4.0))
            .when(active, |button| button.bg(rgb(PANEL_ALT)))
            .hover(|style| style.bg(rgb(0x263046)))
            .cursor_pointer()
            .text_size(px(11.0))
            .text_color(rgb(TEXT))
            .child(label)
            .on_click(cx.listener(move |this, _: &gpui::ClickEvent, window, cx| {
                f(this, window, cx);
            }))
            .into_any_element()
    }

    fn top_action_button<F>(
        &self,
        label: &'static str,
        _tooltip: &'static str,
        cx: &mut Context<Self>,
        f: F,
    ) -> AnyElement
    where
        F: Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    {
        div()
            .id(format!("action-{label}"))
            .px_3()
            .py_1()
            .rounded(px(5.0))
            .bg(rgb(PANEL_ALT))
            .border_1()
            .border_color(rgb(BORDER))
            .hover(|style| style.bg(rgb(0x263046)))
            .cursor_pointer()
            .text_size(px(11.0))
            .text_color(rgb(TEXT))
            .child(label)
            .on_click(cx.listener(move |this, _: &gpui::ClickEvent, window, cx| {
                f(this, window, cx);
            }))
            .into_any_element()
    }

    fn render_file_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut items: Vec<AnyElement> = Vec::new();
        items.push(self.menu_item("New Project…", cx, |app, window, cx| {
            app.open_new_project_modal(window, cx);
        }));
        items.push(self.menu_item("Open Project…", cx, |app, window, cx| {
            app.open_open_project_modal(window, cx);
        }));
        items.push(self.menu_item("Reload Project", cx, |app, _window, cx| {
            app.reload_project(cx);
        }));
        items.push(
            self.menu_item("Start Agent Session…", cx, |app, window, cx| {
                app.open_agent_modal(window, cx);
            }),
        );
        items.push(self.menu_item("Agent Sessions…", cx, |app, window, cx| {
            app.modal = Some(Modal::Sessions);
            app.menu_open = false;
            window.focus(&app.focus_handle, cx);
            cx.notify();
        }));
        items.push(
            div()
                .mt_1()
                .px_3()
                .py_1()
                .text_size(px(10.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(MUTED))
                .child("RECENT PROJECTS")
                .into_any_element(),
        );
        if self.config.recent_projects.is_empty() {
            items.push(
                div()
                    .px_3()
                    .py_1()
                    .text_size(px(11.0))
                    .text_color(rgb(MUTED))
                    .child("No recent projects")
                    .into_any_element(),
            );
        } else {
            for root in &self.config.recent_projects {
                let root_copy = root.clone();
                items.push(
                    div()
                        .id(format!("recent-{root}"))
                        .flex()
                        .flex_col()
                        .px_3()
                        .py_1()
                        .cursor_pointer()
                        .hover(|style| style.bg(rgb(0x263046)))
                        .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                            app.menu_open = false;
                            app.request_open_project(root_copy.clone(), cx);
                        }))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(rgb(TEXT))
                                .child(project_display_name(root)),
                        )
                        .child(
                            div()
                                .text_size(px(9.0))
                                .text_color(rgb(MUTED))
                                .whitespace_nowrap()
                                .child(root.clone()),
                        )
                        .into_any_element(),
                );
            }
            items.push(
                div()
                    .id("clear-recent-projects")
                    .mt_1()
                    .px_3()
                    .py_1()
                    .cursor_pointer()
                    .text_size(px(11.0))
                    .text_color(rgb(MUTED))
                    .hover(|style| style.bg(rgb(0x263046)))
                    .child("Clear Recent Projects")
                    .on_click(cx.listener(|app, _: &gpui::ClickEvent, _window, cx| {
                        app.config.clear_recent_projects();
                        app.save_config_best_effort();
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }

        div()
            .id("file-menu")
            .occlude()
            .absolute()
            .top(px(42.0))
            .left(px(8.0))
            .w(px(320.0))
            .py_1()
            .rounded(px(6.0))
            .bg(rgb(PANEL))
            .border_1()
            .border_color(rgb(BORDER))
            .shadow_lg()
            .children(items)
            .into_any_element()
    }

    fn menu_item<F>(&self, label: &'static str, cx: &mut Context<Self>, f: F) -> AnyElement
    where
        F: Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    {
        div()
            .id(format!("menu-{label}"))
            .px_3()
            .py_1()
            .cursor_pointer()
            .text_size(px(12.0))
            .text_color(rgb(TEXT))
            .hover(|style| style.bg(rgb(0x263046)))
            .child(label)
            .on_click(cx.listener(move |this, _: &gpui::ClickEvent, window, cx| {
                f(this, window, cx);
            }))
            .into_any_element()
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(project) = self.project.as_ref() else {
            return div()
                .w(px(250.0))
                .h_full()
                .flex_none()
                .flex()
                .flex_col()
                .bg(rgb(PANEL))
                .border_r_1()
                .border_color(rgb(BORDER))
                .child(
                    div()
                        .h(px(34.0))
                        .flex()
                        .items_center()
                        .px_3()
                        .border_b_1()
                        .border_color(rgb(BORDER))
                        .text_size(px(11.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(MUTED))
                        .child("PROJECT"),
                )
                .child(
                    div()
                        .p_3()
                        .text_size(px(11.0))
                        .text_color(rgb(MUTED))
                        .child("No project open. Use File → Open Project or New Project."),
                )
                .into_any_element();
        };
        let active_path = self.active_tab().map(|tab| tab.path.clone());
        let mut combined: Vec<(String, AnyElement)> = Vec::new();
        for entry in &project.model.entries {
            let hidden = project
                .collapsed
                .iter()
                .any(|dir| entry.relative_path.starts_with(&format!("{dir}/")));
            if hidden {
                continue;
            }
            match entry.kind {
                FileKind::Dir => {
                    let is_collapsed = project.collapsed.contains(&entry.relative_path);
                    let dir_path = entry.relative_path.clone();
                    let depth = entry.relative_path.matches('/').count();
                    combined.push((
                        entry.relative_path.clone(),
                        div()
                            .id(format!("dir-{}", entry.relative_path))
                            .flex()
                            .items_center()
                            .gap_1()
                            .h(px(26.0))
                            .pl(px(8.0 + depth as f32 * 12.0))
                            .pr_3()
                            .cursor_pointer()
                            .hover(|style| style.bg(rgb(0x1d2331)))
                            .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                                if let Some(project) = app.project.as_mut() {
                                    if !project.collapsed.remove(&dir_path) {
                                        project.collapsed.insert(dir_path.clone());
                                    }
                                    project.selected_directory = dir_path.clone();
                                }
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .w(px(12.0))
                                    .text_size(px(10.0))
                                    .text_color(rgb(MUTED))
                                    .child(if is_collapsed { "▶" } else { "▼" }),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(rgb(0xc9d2e3))
                                    .child(entry.name.clone()),
                            )
                            .into_any_element(),
                    ));
                }
                FileKind::File => {
                    let active = active_path.as_deref() == Some(entry.relative_path.as_str());
                    let path = entry.relative_path.clone();
                    let parent = parent_directory(&entry.relative_path);
                    let depth = entry.relative_path.matches('/').count();
                    let kind = if entry.name.ends_with(".excalidraw") {
                        "graph"
                    } else if entry.name.ends_with(".py") || entry.name.ends_with(".rs") {
                        "script"
                    } else if entry.name == ".saber" || entry.name.ends_with(".saber") {
                        "catalog"
                    } else if entry.name.ends_with(".vars") {
                        "vars"
                    } else if entry.name.ends_with(".signals") {
                        "signals"
                    } else if entry.name == ".tests" {
                        "tests"
                    } else {
                        "file"
                    };
                    combined.push((
                        entry.relative_path.clone(),
                        div()
                            .id(format!("file-{}", entry.relative_path))
                            .flex()
                            .items_center()
                            .justify_between()
                            .h(px(26.0))
                            .pl(px(20.0 + depth as f32 * 12.0))
                            .pr_3()
                            .when(active, |row| row.bg(rgba(0x7c9cff22)))
                            .border_l_2()
                            .border_color(if active {
                                rgb(ACCENT)
                            } else {
                                rgba(0x00000000)
                            })
                            .cursor_pointer()
                            .hover(|style| style.bg(rgb(0x1d2331)))
                            .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                                app.open_file(&path, cx);
                            }))
                            .child(
                                div()
                                    .min_w_0()
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .text_size(px(12.0))
                                    .text_color(if active { rgb(TEXT) } else { rgb(0xb9c1d0) })
                                    .child(entry.name.clone()),
                            )
                            .when(!parent.is_empty(), |row| {
                                row.child(
                                    div()
                                        .ml_2()
                                        .text_size(px(9.0))
                                        .text_color(rgb(MUTED))
                                        .child(kind),
                                )
                            })
                            .into_any_element(),
                    ));
                }
            }
        }
        div()
            .w(px(250.0))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .bg(rgb(PANEL))
            .border_r_1()
            .border_color(rgb(BORDER))
            .child(
                div()
                    .h(px(34.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(MUTED))
                            .child(format!(
                                "PROJECT · {}",
                                project_display_name(&project.model.root)
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(rgb(MUTED))
                            .child(format!("{} entries", project.model.entries.len())),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .children(combined.into_iter().map(|(_, row)| row)),
            )
            .into_any_element()
    }

    fn render_tabs(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut tabs: Vec<AnyElement> = Vec::new();
        for (index, tab) in self.tabs.iter().enumerate() {
            let active = self.active_tab == Some(index);
            let path_for_select = tab.path.clone();
            let path_for_close = tab.path.clone();
            let dirty = tab.is_dirty();
            let kind_label = if tab.is_graph() { "graph" } else { "text" };
            let parent = parent_directory(&tab.path);
            let label = basename(&tab.path);
            let mut label_row = div()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .text_size(px(9.0))
                        .text_color(rgb(MUTED))
                        .child(kind_label),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(if active { rgb(TEXT) } else { rgb(0xaeb8cb) })
                        .child(label),
                );
            if !parent.is_empty() {
                label_row = label_row.child(
                    div()
                        .text_size(px(9.0))
                        .text_color(rgb(MUTED))
                        .child(parent),
                );
            }
            if dirty {
                label_row = label_row.child(
                    div()
                        .text_size(px(10.0))
                        .text_color(rgb(WARNING))
                        .child("●"),
                );
            }
            tabs.push(
                div()
                    .id(format!("tab-{index}"))
                    .h_full()
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .when(active, |row| row.bg(rgb(CANVAS)))
                    .border_t_2()
                    .border_color(if active {
                        rgb(ACCENT)
                    } else {
                        rgba(0x00000000)
                    })
                    .border_r_1()
                    .border_color(rgb(BORDER))
                    .cursor_pointer()
                    .on_click(cx.listener(move |app, _: &gpui::ClickEvent, window, cx| {
                        app.activate_tab(index, window, cx);
                        let _ = &path_for_select;
                    }))
                    .child(label_row)
                    .child(
                        div()
                            .id(format!("tab-close-{index}"))
                            .ml_1()
                            .px_1()
                            .rounded(px(3.0))
                            .text_size(px(11.0))
                            .text_color(rgb(MUTED))
                            .hover(|style| style.bg(rgb(0x2c3445)).text_color(rgb(TEXT)))
                            .child("×")
                            .on_click(cx.listener(
                                move |app, _: &gpui::ClickEvent, _window, cx| {
                                    cx.stop_propagation();
                                    app.request_close_tab(&path_for_close, cx);
                                },
                            )),
                    )
                    .into_any_element(),
            );
        }
        div()
            .h(px(32.0))
            .flex_none()
            .flex()
            .items_center()
            .bg(rgb(BG))
            .border_b_1()
            .border_color(rgb(BORDER))
            .children(tabs)
            .into_any_element()
    }

    fn render_canvas(&self, graph_state: &GraphState, cx: &mut Context<Self>) -> AnyElement {
        let graph = &graph_state.graph;
        let paint_graph = graph_state.graph.clone();
        let viewport = graph_state.viewport;
        let origin_slot = self.canvas_origin.clone();
        let size_slot = self.canvas_size.clone();
        let severity_maps: SeverityMaps = severity_map_for_graph(graph, &graph_state.diagnostics);
        let edge_severity_map = severity_maps.edge_severity.clone();
        let selected_wire = graph_state.selected_wire.clone();
        let wire_preview = match &self.drag {
            DragState::Wire {
                origin_node_id,
                origin_pin_id,
            } => pin_absolute_in_graph(graph, origin_node_id, origin_pin_id)
                .map(|start| (start, graph_state.pointer_world)),
            _ => None,
        };

        let wire_layer = canvas(
            move |bounds: Bounds<Pixels>, _window: &mut Window, _cx: &mut App| {
                origin_slot.set(Vec2::new(
                    bounds.origin.x.as_f32(),
                    bounds.origin.y.as_f32(),
                ));
                size_slot.set(Vec2::new(
                    bounds.size.width.as_f32(),
                    bounds.size.height.as_f32(),
                ));
            },
            move |bounds, _, window, _| {
                let origin = bounds.origin;
                let spacing = 36.0 * viewport.zoom;
                if spacing >= 10.0 {
                    let mut grid = PathBuilder::stroke(px(1.0));
                    let start_x = viewport.pan.x.rem_euclid(spacing);
                    let start_y = viewport.pan.y.rem_euclid(spacing);
                    let mut x = start_x;
                    while x <= bounds.size.width.as_f32() {
                        grid.move_to(point(origin.x + px(x), origin.y));
                        grid.line_to(point(origin.x + px(x), origin.y + bounds.size.height));
                        x += spacing;
                    }
                    let mut y = start_y;
                    while y <= bounds.size.height.as_f32() {
                        grid.move_to(point(origin.x, origin.y + px(y)));
                        grid.line_to(point(origin.x + bounds.size.width, origin.y + px(y)));
                        y += spacing;
                    }
                    if let Ok(path) = grid.build() {
                        window.paint_path(path, rgb(GRID));
                    }
                }

                for wire in &paint_graph.wires {
                    let selected = selected_wire.as_deref() == Some(wire.id.as_str());
                    let color = if selected {
                        rgb(0xc4d4ff)
                    } else {
                        match edge_severity_map.get(&wire.id) {
                            Some(Severity::Error) => rgb(ERROR),
                            Some(Severity::Warning) => rgb(WARNING),
                            None if wire.is_error => rgb(ERROR),
                            None if wire.kind == PinKind::Exec => rgb(0x8892a6),
                            None => rgb(ACCENT),
                        }
                    };
                    let width = if selected {
                        3.6
                    } else {
                        (2.0 * viewport.zoom).clamp(1.2, 4.0)
                    };
                    let mut builder = PathBuilder::stroke(px(width));

                    if wire.elbowed {
                        let points = wire_points(&paint_graph, wire);
                        if let Some(first) = points.first() {
                            let first = viewport.world_to_screen(*first);
                            builder.move_to(point(origin.x + px(first.x), origin.y + px(first.y)));
                            for point_world in points.iter().skip(1) {
                                let screen = viewport.world_to_screen(*point_world);
                                builder.line_to(point(
                                    origin.x + px(screen.x),
                                    origin.y + px(screen.y),
                                ));
                            }
                        }
                    } else {
                        let segments = wire_segments(&paint_graph, wire);
                        if let Some(first) = segments.first() {
                            let start = viewport.world_to_screen(first.start);
                            builder.move_to(point(origin.x + px(start.x), origin.y + px(start.y)));
                        }
                        for segment in &segments {
                            let c1 = viewport.world_to_screen(segment.c1);
                            let c2 = viewport.world_to_screen(segment.c2);
                            let end = viewport.world_to_screen(segment.end);
                            builder.cubic_bezier_to(
                                point(origin.x + px(end.x), origin.y + px(end.y)),
                                point(origin.x + px(c1.x), origin.y + px(c1.y)),
                                point(origin.x + px(c2.x), origin.y + px(c2.y)),
                            );
                        }
                    }
                    if let Ok(path) = builder.build() {
                        window.paint_path(path, color);
                    }
                }

                if let Some((start_world, end_world)) = wire_preview {
                    let start = viewport.world_to_screen(start_world);
                    let end = viewport.world_to_screen(end_world);
                    let mut builder = PathBuilder::stroke(px(2.4));
                    let mid_x = (start.x + end.x) * 0.5;
                    builder.move_to(point(origin.x + px(start.x), origin.y + px(start.y)));
                    builder.cubic_bezier_to(
                        point(origin.x + px(end.x), origin.y + px(end.y)),
                        point(origin.x + px(mid_x), origin.y + px(start.y)),
                        point(origin.x + px(mid_x), origin.y + px(end.y)),
                    );
                    if let Ok(path) = builder.build() {
                        window.paint_path(path, rgb(0x9fb8ff));
                    }
                }
            },
        )
        .size_full();

        let mut canvas_div = div()
            .id("canvas")
            .flex_1()
            .min_h(px(0.0))
            .relative()
            .overflow_hidden()
            .bg(rgb(CANVAS))
            .cursor(CursorStyle::Crosshair)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_canvas_mouse_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .capture_any_mouse_up(cx.listener(Self::on_mouse_up))
            .on_scroll(cx.listener(Self::on_scroll))
            .child(wire_layer);

        for comment in graph
            .comments
            .iter()
            .filter(|comment| comment.kind == "area")
        {
            canvas_div = canvas_div.child(self.render_comment(comment, graph_state, cx));
        }

        for node in &graph.nodes {
            let severity = severity_maps.node_severity.get(&node.id).copied();
            canvas_div = canvas_div.child(self.render_node(node, graph_state, severity, cx));
        }

        for comment in graph
            .comments
            .iter()
            .filter(|comment| comment.kind != "area")
        {
            canvas_div = canvas_div.child(self.render_comment(comment, graph_state, cx));
        }

        canvas_div
            .child(
                div()
                    .absolute()
                    .left_3()
                    .top_3()
                    .px_2()
                    .py_1()
                    .rounded(px(4.0))
                    .bg(rgba(0x0c0f15cc))
                    .border_1()
                    .border_color(rgb(BORDER))
                    .text_size(px(10.0))
                    .text_color(rgb(MUTED))
                    .child(format!(
                        "{:.0}%  ·  {} nodes · {} wires · {} comments · {} diagnostics · {} selected",
                        graph_state.viewport.zoom * 100.0,
                        graph.nodes.len(),
                        graph.wires.len(),
                        graph.comments.len(),
                        graph_state.diagnostics.len(),
                        graph_state.selected_nodes.len()
                    )),
            )
            .child(
                div()
                    .absolute()
                    .left_3()
                    .bottom_3()
                    .px_2()
                    .py_1()
                    .rounded(px(4.0))
                    .bg(rgba(0x0c0f15cc))
                    .text_size(px(9.5))
                    .text_color(rgb(MUTED))
                    .child(
                        "A add node · S select · C note · Shift+C area · W wire · Del delete · drag pins to connect · Ctrl+Z undo",
                    ),
            )
            .child(
                div()
                    .absolute()
                    .right_3()
                    .top_3()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(self.small_button(
                        "canvas-open-vars".into(),
                        format!("Vars ({})", graph_state.variables.len()),
                        graph_state.variables_loaded,
                        cx,
                        |app, _window, cx| app.open_sidecar(".vars", cx),
                    ))
                    .child(self.small_button(
                        "canvas-open-signals".into(),
                        format!("Signals ({})", graph_state.signals.len()),
                        graph_state.signals_loaded,
                        cx,
                        |app, _window, cx| app.open_sidecar(".signals", cx),
                    )),
            )
            .into_any_element()
    }

    fn render_text_editor(
        &self,
        tab: &OpenTab,
        text: &TextState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let lines = line_texts(&text.content);
        let cursor_line = line_index_at(&text.content, text.cursor);
        let start_line = text.scroll_line.min(cursor_line);
        let visible_lines = 34usize;
        let end_line = (start_line + visible_lines).min(lines.len());
        let mut rows: Vec<AnyElement> = Vec::new();
        for line_index in start_line..end_line {
            let line_text = lines[line_index];
            let line_offset = line_start_offset(&text.content, line_index);
            let is_cursor = line_index == cursor_line;
            let number_size = 48.0;
            let mut content_row = div()
                .flex()
                .items_center()
                .font_family("monospace")
                .text_size(px(12.5));
            if is_cursor {
                let relative = clamp_cursor(line_text, text.cursor.saturating_sub(line_offset));
                let (before, after) = line_text.split_at(relative);
                content_row = content_row
                    .child(div().text_color(rgb(0xd8deea)).child(before.to_string()))
                    .child(div().w(px(1.5)).h(px(16.0)).bg(rgb(ACCENT)))
                    .child(div().text_color(rgb(0xd8deea)).child(after.to_string()));
            } else {
                content_row =
                    content_row.child(div().text_color(rgb(0xb9c1d0)).child(line_text.to_string()));
            }
            rows.push(
                div()
                    .flex()
                    .items_center()
                    .h(px(19.0))
                    .child(
                        div()
                            .w(px(number_size))
                            .pr_3()
                            .text_right()
                            .font_family("monospace")
                            .text_size(px(10.5))
                            .text_color(rgb(0x5c6678))
                            .child(format!("{}", line_index + 1)),
                    )
                    .child(content_row)
                    .into_any_element(),
            );
        }
        let path_for_focus = tab.path.clone();
        div()
            .id("text-editor")
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .bg(rgb(CANVAS))
            .cursor(CursorStyle::IBeam)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |app, _: &MouseDownEvent, window, cx| {
                    window.focus(&app.focus_handle, cx);
                    app.status = format!("Editing {}", path_for_focus);
                    cx.notify();
                }),
            )
            .child(
                div()
                    .h(px(28.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .bg(rgb(PANEL))
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(MUTED))
                            .child(format!(
                                "{}  ·  UTF-8  ·  Ln {}, Col {}",
                                tab.path,
                                cursor_line + 1,
                                text.cursor
                                    .saturating_sub(line_start_offset(&text.content, cursor_line))
                                    + 1
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(rgb(if text.content != text.saved_content {
                                WARNING
                            } else {
                                MUTED
                            }))
                            .child(if text.content != text.saved_content {
                                "unsaved ×"
                            } else {
                                "saved"
                            }),
                    ),
            )
            .when_some(tab.load_error.clone(), |editor, error| {
                editor.child(
                    div()
                        .px_3()
                        .py_1()
                        .bg(rgba(0xe06c7522))
                        .text_size(px(11.0))
                        .text_color(rgb(ERROR))
                        .child(error),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .p_2()
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .children(rows),
            )
            .into_any_element()
    }

    fn render_welcome(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut recent: Vec<AnyElement> = Vec::new();
        for root in &self.config.recent_projects {
            let root_copy = root.clone();
            recent.push(
                div()
                    .id(format!("welcome-recent-{root}"))
                    .w_full()
                    .px_3()
                    .py_2()
                    .rounded(px(5.0))
                    .bg(rgb(PANEL_ALT))
                    .border_1()
                    .border_color(rgb(BORDER))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(0x263046)))
                    .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                        app.request_open_project(root_copy.clone(), cx);
                    }))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgb(TEXT))
                            .child(project_display_name(root)),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(rgb(MUTED))
                            .child(root.clone()),
                    )
                    .into_any_element(),
            );
        }
        div()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .bg(rgb(CANVAS))
            .child(
                div()
                    .w(px(460.0))
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .text_size(px(24.0))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(rgb(ACCENT))
                            .child("Saber IDE"),
                    )
                    .child(
                        div().text_size(px(12.0)).text_color(rgb(MUTED)).child(
                            "Open or create a project to browse graphs, catalogs, and scripts.",
                        ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(self.primary_button("Open Project…", cx, |app, window, cx| {
                                app.open_open_project_modal(window, cx);
                            }))
                            .child(self.secondary_button(
                                "New Project…",
                                cx,
                                |app, window, cx| {
                                    app.open_new_project_modal(window, cx);
                                },
                            )),
                    )
                    .child(
                        div()
                            .mt_2()
                            .text_size(px(10.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(MUTED))
                            .child("RECENT PROJECTS"),
                    )
                    .when(recent.is_empty(), |column| {
                        column.child(
                            div()
                                .text_size(px(11.0))
                                .text_color(rgb(MUTED))
                                .child("No recent projects yet."),
                        )
                    })
                    .children(recent),
            )
            .into_any_element()
    }

    fn primary_button<F>(&self, label: &'static str, cx: &mut Context<Self>, f: F) -> AnyElement
    where
        F: Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    {
        div()
            .id(format!("primary-{label}"))
            .px_3()
            .py_1()
            .rounded(px(5.0))
            .bg(rgb(ACCENT))
            .cursor_pointer()
            .text_size(px(12.0))
            .text_color(rgb(0x0c0f15))
            .child(label)
            .on_click(cx.listener(move |this, _: &gpui::ClickEvent, window, cx| {
                f(this, window, cx);
            }))
            .into_any_element()
    }

    fn secondary_button<F>(&self, label: &'static str, cx: &mut Context<Self>, f: F) -> AnyElement
    where
        F: Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    {
        div()
            .id(format!("action-{label}"))
            .px_3()
            .py_1()
            .rounded(px(5.0))
            .bg(rgb(PANEL_ALT))
            .border_1()
            .border_color(rgb(BORDER))
            .cursor_pointer()
            .text_size(px(12.0))
            .text_color(rgb(TEXT))
            .child(label)
            .on_click(cx.listener(move |this, _: &gpui::ClickEvent, window, cx| {
                f(this, window, cx);
            }))
            .into_any_element()
    }

    fn small_button<F>(
        &self,
        id: String,
        label: String,
        active: bool,
        cx: &mut Context<Self>,
        f: F,
    ) -> AnyElement
    where
        F: Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    {
        div()
            .id(id)
            .px_2()
            .py_0p5()
            .rounded(px(4.0))
            .bg(if active {
                rgb(0x263452)
            } else {
                rgb(PANEL_ALT)
            })
            .border_1()
            .border_color(if active { rgb(ACCENT) } else { rgb(BORDER) })
            .hover(|style| style.bg(rgb(0x263046)))
            .cursor_pointer()
            .text_size(px(10.0))
            .text_color(if active { rgb(TEXT) } else { rgb(0xb9c1d0) })
            .child(label)
            .on_click(cx.listener(move |this, _: &gpui::ClickEvent, window, cx| {
                f(this, window, cx);
            }))
            .into_any_element()
    }

    fn inspector_field(
        &self,
        graph: &GraphState,
        node_id: &str,
        target: PropertyTarget,
        value: &str,
        placeholder: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let editing = graph
            .property_edit
            .as_ref()
            .filter(|edit| edit.node_id == node_id && edit.target == target);
        let (display, color) = if let Some(edit) = editing {
            let (before, after) = render_field_parts(&edit.field.value, edit.field.cursor);
            (format!("{before}▌{after}"), TEXT)
        } else if value.is_empty() {
            (placeholder.to_string(), MUTED)
        } else {
            (value.to_string(), TEXT)
        };
        let field_id = format!("field-{node_id}-{target:?}");
        let node_id_owned = node_id.to_string();
        let value_owned = value.to_string();
        div()
            .id(field_id)
            .flex_1()
            .min_w(px(0.0))
            .px_2()
            .py_0p5()
            .rounded(px(4.0))
            .bg(rgb(CANVAS))
            .border_1()
            .border_color(if editing.is_some() {
                rgb(ACCENT)
            } else {
                rgb(BORDER)
            })
            .font_family("monospace")
            .text_size(px(10.5))
            .text_color(rgb(color))
            .whitespace_nowrap()
            .overflow_hidden()
            .text_ellipsis()
            .cursor(CursorStyle::IBeam)
            .hover(|style| style.border_color(rgb(ACCENT)))
            .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                app.begin_property_edit(
                    node_id_owned.clone(),
                    target.clone(),
                    value_owned.clone(),
                    cx,
                );
            }))
            .child(display)
            .into_any_element()
    }

    fn render_comment_inspector(
        &self,
        graph: &GraphState,
        comment: &CanvasComment,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kind_label = if comment.kind == "area" {
            "Area comment"
        } else {
            "Note"
        };
        let current_stroke = comment_stroke_color(comment).to_ascii_lowercase();
        let current_background = comment_background_color(comment).to_ascii_lowercase();
        let comment_id = comment.id.clone();
        let mut rows: Vec<AnyElement> = Vec::new();
        rows.push(
            div()
                .text_size(px(15.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(TEXT))
                .child(kind_label)
                .into_any_element(),
        );
        rows.push(
            div()
                .text_size(px(10.5))
                .text_color(rgb(MUTED))
                .child(comment.id.clone())
                .into_any_element(),
        );
        rows.push(
            div()
                .mt_2()
                .p_2()
                .rounded(px(4.0))
                .bg(rgb(CANVAS))
                .border_1()
                .border_color(rgb(BORDER))
                .text_size(px(11.0))
                .text_color(rgb(TEXT))
                .child(comment.text.clone())
                .into_any_element(),
        );
        rows.push(
            div()
                .mt_2()
                .flex()
                .gap_2()
                .child(
                    self.small_button(
                        format!("comment-edit-{}", comment.id),
                        "Edit text".into(),
                        graph
                            .editing_comment
                            .as_ref()
                            .is_some_and(|edit| edit.id == comment.id),
                        cx,
                        move |app, _window, cx| {
                            app.begin_comment_edit(&comment_id, cx);
                        },
                    ),
                )
                .child(self.small_button(
                    format!("comment-delete-btn-{}", comment.id),
                    "Delete".into(),
                    false,
                    cx,
                    {
                        let delete_id = comment.id.clone();
                        move |app, _window, cx| {
                            app.delete_comment(&delete_id, cx);
                        }
                    },
                ))
                .into_any_element(),
        );

        rows.push(
            div()
                .mt_3()
                .text_size(px(10.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(MUTED))
                .child("STROKE COLOR")
                .into_any_element(),
        );
        let mut stroke_swatches: Vec<AnyElement> = Vec::new();
        for (name, value) in COMMENT_STROKE_COLORS {
            let active = current_stroke == value.to_ascii_lowercase();
            let value_owned = value.to_string();
            stroke_swatches.push(
                div()
                    .id(format!("stroke-swatch-{name}"))
                    .w(px(18.0))
                    .h(px(18.0))
                    .rounded(px(4.0))
                    .bg(rgb(parse_hex_rgb(value).unwrap_or(0x808080)))
                    .border_1()
                    .when(active, |swatch| swatch.border_2())
                    .border_color(if active { rgb(ACCENT) } else { rgb(BORDER) })
                    .cursor_pointer()
                    .hover(|style| style.border_color(rgb(ACCENT)))
                    .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                        let value = value_owned.clone();
                        app.update_selected_comment(
                            move |comment| comment.stroke_color = Some(value),
                            cx,
                        );
                    }))
                    .into_any_element(),
            );
        }
        rows.push(
            div()
                .mt_1()
                .flex()
                .flex_wrap()
                .gap_1()
                .children(stroke_swatches)
                .into_any_element(),
        );
        rows.push(
            div()
                .mt_1()
                .text_size(px(9.5))
                .text_color(rgb(MUTED))
                .child(comment_stroke_color(comment))
                .into_any_element(),
        );

        rows.push(
            div()
                .mt_3()
                .text_size(px(10.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(MUTED))
                .child("BACKGROUND COLOR")
                .into_any_element(),
        );
        let mut bg_swatches: Vec<AnyElement> = Vec::new();
        for (name, value) in COMMENT_BACKGROUND_COLORS {
            let active = current_background == value.to_ascii_lowercase();
            let value_owned = value.to_string();
            let transparent = *value == "transparent";
            bg_swatches.push(
                div()
                    .id(format!("bg-swatch-{name}"))
                    .w(px(18.0))
                    .h(px(18.0))
                    .rounded(px(4.0))
                    .bg(if transparent {
                        rgb(PANEL_ALT)
                    } else {
                        rgb(parse_hex_rgb(value).unwrap_or(0x808080))
                    })
                    .border_1()
                    .when(transparent, |swatch| swatch.border_color(rgb(MUTED)))
                    .when(active, |swatch| swatch.border_2())
                    .border_color(if active { rgb(ACCENT) } else { rgb(BORDER) })
                    .cursor_pointer()
                    .hover(|style| style.border_color(rgb(ACCENT)))
                    .on_click(cx.listener(move |app, _: &gpui::ClickEvent, _window, cx| {
                        let value = value_owned.clone();
                        app.update_selected_comment(
                            move |comment| comment.background_color = Some(value),
                            cx,
                        );
                    }))
                    .into_any_element(),
            );
        }
        rows.push(
            div()
                .mt_1()
                .flex()
                .flex_wrap()
                .gap_1()
                .children(bg_swatches)
                .into_any_element(),
        );
        rows.push(
            div()
                .mt_1()
                .text_size(px(9.5))
                .text_color(rgb(MUTED))
                .child(comment_background_color(comment))
                .into_any_element(),
        );

        if comment.kind == "area" {
            let sticky = comment.stick_to_nodes;
            rows.push(
                div()
                    .mt_3()
                    .child(self.small_button(
                        format!("comment-sticky-{}", comment.id),
                        format!("Stick nodes: {}", if sticky { "on" } else { "off" }),
                        sticky,
                        cx,
                        move |app, _window, cx| {
                            app.update_selected_comment(
                                move |comment| comment.stick_to_nodes = !comment.stick_to_nodes,
                                cx,
                            );
                        },
                    ))
                    .child(
                        div()
                            .mt_1()
                            .text_size(px(9.5))
                            .text_color(rgb(MUTED))
                            .child("Dragging this area moves nodes whose centers are inside it."),
                    )
                    .into_any_element(),
            );
        }
        rows.push(
            div()
                .mt_2()
                .text_size(px(9.5))
                .text_color(rgb(MUTED))
                .child("Drag to move · double-click to edit text · Del removes")
                .into_any_element(),
        );
        rows.push(
            div()
                .mt_1()
                .text_size(px(9.5))
                .text_color(rgb(MUTED))
                .child(format!(
                    "{} × {} at ({:.0}, {:.0})",
                    comment.width, comment.height, comment.x, comment.y
                ))
                .into_any_element(),
        );
        let _ = graph;
        div()
            .flex()
            .flex_col()
            .gap_1()
            .children(rows)
            .into_any_element()
    }

    fn render_inspector(&self, cx: &mut Context<Self>) -> AnyElement {
        let graph = self.active_graph();
        let content = match graph.and_then(|graph| {
            graph.selected_comment.as_deref().and_then(|id| {
                graph
                    .graph
                    .comments
                    .iter()
                    .find(|comment| comment.id == id)
                    .map(|comment| (graph, comment))
            })
        }) {
            Some((graph, comment)) => self.render_comment_inspector(graph, comment, cx),
            None => match graph.and_then(|graph| {
                graph
                    .selected_node
                    .as_deref()
                    .and_then(|id| graph.graph.node(id).map(|node| (graph, node)))
            }) {
                Some((graph, node)) => {
                    let kind = match node.kind {
                        CanvasNodeKind::Script => "script",
                        CanvasNodeKind::Graph => "graph",
                        CanvasNodeKind::Builtin => "builtin",
                        CanvasNodeKind::Unresolved => "unresolved",
                    };
                    let node_id = node.id.clone();
                    let mut rows: Vec<AnyElement> = Vec::new();
                    rows.push(
                        div()
                            .text_size(px(15.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT))
                            .child(node.title.clone())
                            .into_any_element(),
                    );
                    rows.push(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(MUTED))
                            .child(format!("{} · {}", node.id, kind))
                            .into_any_element(),
                    );

                    if node.title == "literal" {
                        rows.push(
                            div()
                                .mt_2()
                                .text_size(px(10.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(MUTED))
                                .child("VALUE")
                                .into_any_element(),
                        );
                        let value = node.literal_value.clone().unwrap_or_default();
                        rows.push(
                            div()
                                .mt_1()
                                .flex()
                                .child(self.inspector_field(
                                    graph,
                                    &node_id,
                                    PropertyTarget::LiteralValue,
                                    &value,
                                    "value…",
                                    cx,
                                ))
                                .into_any_element(),
                        );
                    }

                    if node.title == "emit" || node.title == "listen" {
                        rows.push(
                            div()
                                .mt_2()
                                .text_size(px(10.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(MUTED))
                                .child("EVENT")
                                .into_any_element(),
                        );
                        if !graph.signals.is_empty() {
                            rows.push(
                                div()
                                    .mt_1()
                                    .text_size(px(9.5))
                                    .text_color(rgb(MUTED))
                                    .child("Signal")
                                    .into_any_element(),
                            );
                            let mut signal_rows: Vec<AnyElement> = Vec::new();
                            signal_rows.push(self.small_button(
                                format!("signal-legacy-{node_id}"),
                                "— legacy event name —".into(),
                                node.signal_id.is_none(),
                                cx,
                                {
                                    let node_id = node_id.clone();
                                    move |app, _window, cx| {
                                        app.set_node_event_signal(&node_id, None, cx);
                                    }
                                },
                            ));
                            for signal in &graph.signals {
                                let active = node.signal_id.as_deref() == Some(signal.id.as_str());
                                let label = format!(
                                    "{} ({} output{})",
                                    signal.name,
                                    signal.outputs.len(),
                                    if signal.outputs.len() == 1 { "" } else { "s" }
                                );
                                let signal_id = signal.id.clone();
                                let node_id = node_id.clone();
                                signal_rows.push(self.small_button(
                                    format!("signal-{}-{node_id}", signal.id),
                                    label,
                                    active,
                                    cx,
                                    move |app, _window, cx| {
                                        app.set_node_event_signal(
                                            &node_id,
                                            Some(signal_id.clone()),
                                            cx,
                                        );
                                    },
                                ));
                            }
                            rows.push(
                                div()
                                    .mt_1()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .children(signal_rows)
                                    .into_any_element(),
                            );
                        }
                        if node.signal_id.is_none() {
                            rows.push(
                                div()
                                    .mt_1()
                                    .text_size(px(9.5))
                                    .text_color(rgb(MUTED))
                                    .child("Legacy event name")
                                    .into_any_element(),
                            );
                            let event_name = node.event_name.clone().unwrap_or_default();
                            rows.push(
                                div()
                                    .mt_1()
                                    .flex()
                                    .child(self.inspector_field(
                                        graph,
                                        &node_id,
                                        PropertyTarget::EventName,
                                        &event_name,
                                        "event_name",
                                        cx,
                                    ))
                                    .into_any_element(),
                            );
                        }
                        if node.title == "emit" {
                            rows.push(
                                div()
                                    .mt_1()
                                    .text_size(px(9.5))
                                    .text_color(rgb(MUTED))
                                    .child("Listener dispatch")
                                    .into_any_element(),
                            );
                            let current_mode = node.event_mode.unwrap_or(EventMode::Sequence);
                            let node_a = node_id.clone();
                            let node_b = node_id.clone();
                            rows.push(
                                div()
                                    .mt_1()
                                    .flex()
                                    .gap_1()
                                    .child(self.small_button(
                                        format!("event-mode-seq-{node_id}"),
                                        "Sequential".into(),
                                        current_mode == EventMode::Sequence,
                                        cx,
                                        move |app, _window, cx| {
                                            app.set_node_event_mode(
                                                &node_a,
                                                EventMode::Sequence,
                                                cx,
                                            );
                                        },
                                    ))
                                    .child(self.small_button(
                                        format!("event-mode-par-{node_id}"),
                                        "Parallel".into(),
                                        current_mode == EventMode::Parallel,
                                        cx,
                                        move |app, _window, cx| {
                                            app.set_node_event_mode(
                                                &node_b,
                                                EventMode::Parallel,
                                                cx,
                                            );
                                        },
                                    ))
                                    .into_any_element(),
                            );
                        }
                        rows.push(
                            div()
                                .mt_1()
                                .child(self.small_button(
                                    format!("open-signals-inspector-{node_id}"),
                                    format!("Edit .signals ({})", graph.signals.len()),
                                    false,
                                    cx,
                                    |app, _window, cx| app.open_sidecar(".signals", cx),
                                ))
                                .into_any_element(),
                        );
                    }

                    if node.title == "var" || node.title == "var_set" {
                        rows.push(
                            div()
                                .mt_2()
                                .text_size(px(10.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(MUTED))
                                .child("GRAPH VARIABLE")
                                .into_any_element(),
                        );
                        if graph.variables.is_empty() {
                            rows.push(
                                div()
                                    .mt_1()
                                    .text_size(px(10.0))
                                    .text_color(rgb(MUTED))
                                    .child("No variables declared in the .vars sidecar yet.")
                                    .into_any_element(),
                            );
                        } else {
                            let mut variable_rows: Vec<AnyElement> = Vec::new();
                            variable_rows.push(
                                self.small_button(
                                    format!("variable-none-{node_id}"),
                                    "— select variable —".into(),
                                    node.variable_name
                                        .as_deref()
                                        .is_none_or(|name| name.trim().is_empty()),
                                    cx,
                                    {
                                        let node_id = node_id.clone();
                                        move |app, _window, cx| {
                                            app.set_node_variable_name(&node_id, String::new(), cx);
                                        }
                                    },
                                ),
                            );
                            for variable in &graph.variables {
                                let label = if variable.kind.as_deref() == Some("queue") {
                                    format!(
                                        "{} (queue, cap {})",
                                        variable.name,
                                        variable.capacity.unwrap_or(64)
                                    )
                                } else if variable.language.as_deref() == Some("python") {
                                    format!("{} (python, {})", variable.name, variable.data_type)
                                } else if variable.language.as_deref() == Some("rust") {
                                    format!(
                                        "{} (rust, {} → {})",
                                        variable.name,
                                        variable.declared_type.as_deref().unwrap_or("-"),
                                        variable.data_type
                                    )
                                } else {
                                    format!("{} ({})", variable.name, variable.data_type)
                                };
                                let active =
                                    node.variable_name.as_deref() == Some(variable.name.as_str());
                                let variable_name = variable.name.clone();
                                let node_id_owned = node_id.clone();
                                variable_rows.push(self.small_button(
                                    format!("variable-{}-{node_id}", variable.name),
                                    label,
                                    active,
                                    cx,
                                    move |app, _window, cx| {
                                        app.set_node_variable_name(
                                            &node_id_owned,
                                            variable_name.clone(),
                                            cx,
                                        );
                                    },
                                ));
                            }
                            rows.push(
                                div()
                                    .mt_1()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .children(variable_rows)
                                    .into_any_element(),
                            );
                        }
                        rows.push(
                            div()
                                .mt_1()
                                .child(self.small_button(
                                    format!("open-vars-inspector-{node_id}"),
                                    format!("Edit .vars ({})", graph.variables.len()),
                                    false,
                                    cx,
                                    |app, _window, cx| app.open_sidecar(".vars", cx),
                                ))
                                .into_any_element(),
                        );
                        if node.title == "var_set" {
                            rows.push(
                                div()
                                    .mt_1()
                                    .text_size(px(9.5))
                                    .text_color(rgb(MUTED))
                                    .child("Sets the selected value variable when this exec node runs.")
                                    .into_any_element(),
                            );
                        }
                    }

                    let is_start = node.title == "start";
                    let is_return = node.title == "return";
                    let is_break_tuple = node.title == "break_tuple";
                    if is_start || is_return {
                        let heading = if is_start {
                            "GRAPH INPUTS"
                        } else {
                            "GRAPH OUTPUTS"
                        };
                        let pins: Vec<&CanvasPin> = node
                            .pins
                            .iter()
                            .filter(|pin| {
                                pin.kind == PinKind::Data
                                    && ((is_start && pin.side == PinSide::Output)
                                        || (is_return && pin.side == PinSide::Input))
                            })
                            .collect();
                        rows.push(
                            div()
                                .mt_2()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(rgb(MUTED))
                                        .child(heading),
                                )
                                .child(self.small_button(
                                    format!("add-graph-pin-{node_id}"),
                                    if is_start { "+ Input" } else { "+ Output" }.into(),
                                    false,
                                    cx,
                                    {
                                        let node_id = node_id.clone();
                                        let title = node.title.clone();
                                        move |app, _window, cx| {
                                            app.add_graph_io_pin(&node_id, &title, cx);
                                        }
                                    },
                                ))
                                .into_any_element(),
                        );
                        if pins.is_empty() {
                            rows.push(
                                div()
                                    .mt_1()
                                    .text_size(px(10.0))
                                    .text_color(rgb(MUTED))
                                    .child(if is_start {
                                        "No graph inputs declared. Add a pin to create an input."
                                    } else {
                                        "No graph outputs declared. Add a pin to return a value."
                                    })
                                    .into_any_element(),
                            );
                        }
                        for pin in pins {
                            let name_target = if is_start {
                                PropertyTarget::StartPinName(pin.id.clone())
                            } else {
                                PropertyTarget::ReturnPinName(pin.id.clone())
                            };
                            let type_target = if is_start {
                                PropertyTarget::StartPinType(pin.id.clone())
                            } else {
                                PropertyTarget::ReturnPinType(pin.id.clone())
                            };
                            let pin_name = pin.label.clone().unwrap_or_default();
                            let pin_type = pin.data_type.clone().unwrap_or_default();
                            rows.push(
                                div()
                                    .mt_1()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(self.inspector_field(
                                        graph,
                                        &node_id,
                                        name_target,
                                        &pin_name,
                                        "name",
                                        cx,
                                    ))
                                    .child(div().w(px(66.0)).flex().child(self.inspector_field(
                                        graph,
                                        &node_id,
                                        type_target,
                                        &pin_type,
                                        "type",
                                        cx,
                                    )))
                                    .child(self.small_button(
                                        format!("remove-graph-pin-{}", pin.id),
                                        "×".into(),
                                        false,
                                        cx,
                                        {
                                            let node_id = node_id.clone();
                                            let pin_id = pin.id.clone();
                                            move |app, _window, cx| {
                                                app.remove_graph_io_pin(&node_id, &pin_id, cx);
                                            }
                                        },
                                    ))
                                    .into_any_element(),
                            );
                        }
                    }

                    if is_break_tuple {
                        let pins: Vec<&CanvasPin> = node
                            .pins
                            .iter()
                            .filter(|pin| pin.kind == PinKind::Data && pin.side == PinSide::Output)
                            .collect();
                        rows.push(
                            div()
                                .mt_2()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(rgb(MUTED))
                                        .child("TUPLE OUTPUTS"),
                                )
                                .child(self.small_button(
                                    format!("add-break-output-{node_id}"),
                                    "+ Output".into(),
                                    false,
                                    cx,
                                    {
                                        let node_id = node_id.clone();
                                        move |app, _window, cx| {
                                            app.add_node_break_output(&node_id, cx);
                                        }
                                    },
                                ))
                                .into_any_element(),
                        );
                        for pin in &pins {
                            let label = pin.label.clone().unwrap_or_default();
                            let can_remove = pins.len() > 1;
                            rows.push(
                                div()
                                    .mt_1()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(self.inspector_field(
                                        graph,
                                        &node_id,
                                        PropertyTarget::BreakPinLabel(pin.id.clone()),
                                        &label,
                                        "label",
                                        cx,
                                    ))
                                    .when(can_remove, |row| {
                                        let node_id = node_id.clone();
                                        let pin_id = pin.id.clone();
                                        row.child(self.small_button(
                                            format!("remove-break-output-{}", pin.id),
                                            "×".into(),
                                            false,
                                            cx,
                                            move |app, _window, cx| {
                                                app.remove_node_break_output(&node_id, &pin_id, cx);
                                            },
                                        ))
                                    })
                                    .into_any_element(),
                            );
                        }
                    }

                    if let Some(side) = dynamic_exec_side_for_builtin(&node.title) {
                        let pins: Vec<&CanvasPin> = node
                            .pins
                            .iter()
                            .filter(|pin| pin.kind == PinKind::Exec && pin.side == side)
                            .collect();
                        let side_label = match side {
                            PinSide::Input => "EXEC INPUTS",
                            PinSide::Output => "EXEC OUTPUTS",
                        };
                        rows.push(
                            div()
                                .mt_2()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(rgb(MUTED))
                                        .child(side_label),
                                )
                                .child(self.small_button(
                                    format!("add-exec-pin-{node_id}"),
                                    format!("+ {:?}", side),
                                    false,
                                    cx,
                                    {
                                        let node_id = node_id.clone();
                                        move |app, _window, cx| {
                                            app.add_node_exec_pin(&node_id, side, cx);
                                        }
                                    },
                                ))
                                .into_any_element(),
                        );
                        for pin in &pins {
                            let can_remove = pins.len() > MIN_VARIABLE_EXEC_PINS;
                            rows.push(
                                div()
                                    .mt_1()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(rgb(0xc4ccda))
                                            .child(format!("Pin {}", pin.ordinal + 1)),
                                    )
                                    .when(can_remove, |row| {
                                        let node_id = node_id.clone();
                                        let pin_id = pin.id.clone();
                                        row.child(self.small_button(
                                            format!("remove-exec-pin-{}", pin.id),
                                            "×".into(),
                                            false,
                                            cx,
                                            move |app, _window, cx| {
                                                app.remove_node_exec_pin(&node_id, &pin_id, cx);
                                            },
                                        ))
                                    })
                                    .into_any_element(),
                            );
                        }
                        if pins.len() >= MAX_VARIABLE_EXEC_PINS {
                            rows.push(
                                div()
                                    .mt_1()
                                    .text_size(px(9.5))
                                    .text_color(rgb(WARNING))
                                    .child(format!(
                                        "Maximum {MAX_VARIABLE_EXEC_PINS} exec pins reached"
                                    ))
                                    .into_any_element(),
                            );
                        }
                    }

                    let is_callable = node.definition.as_ref().is_some_and(|definition| {
                        definition.kind != saber_core::model::NodeKind::Builtin
                    }) && node.kind != CanvasNodeKind::Builtin;
                    if is_callable {
                        let expose = node.expose_reference.unwrap_or(false);
                        let frozen = node.callable_frozen.unwrap_or(true);
                        rows.push(
                            div()
                                .mt_2()
                                .text_size(px(10.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(MUTED))
                                .child("CALLABLE")
                                .into_any_element(),
                        );
                        rows.push(
                            div()
                                .mt_1()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(self.small_button(
                                    format!("callable-ref-{node_id}"),
                                    format!(
                                        "Expose callable reference: {}",
                                        if expose { "on" } else { "off" }
                                    ),
                                    expose,
                                    cx,
                                    {
                                        let node_id = node_id.clone();
                                        move |app, _window, cx| {
                                            app.toggle_node_callable_reference(
                                                &node_id, !expose, cx,
                                            );
                                        }
                                    },
                                ))
                                .when(expose, |column| {
                                    column.child(self.small_button(
                                        format!("callable-frozen-{node_id}"),
                                        format!(
                                            "Frozen inputs: {}",
                                            if frozen { "on" } else { "off" }
                                        ),
                                        frozen,
                                        cx,
                                        {
                                            let node_id = node_id.clone();
                                            move |app, _window, cx| {
                                                app.toggle_node_callable_frozen(
                                                    &node_id, !frozen, cx,
                                                );
                                            }
                                        },
                                    ))
                                })
                                .into_any_element(),
                        );
                    }

                    rows.push(
                        div()
                            .mt_2()
                            .text_size(px(10.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(MUTED))
                            .child("PINS")
                            .into_any_element(),
                    );
                    for pin in &node.pins {
                        let side = match pin.side {
                            PinSide::Input => "in",
                            PinSide::Output => "out",
                        };
                        let kind = match pin.kind {
                            PinKind::Exec => "exec",
                            PinKind::Data => "data",
                        };
                        let label = pin.label.clone().unwrap_or_else(|| kind.into());
                        let data_type = pin
                            .data_type
                            .as_ref()
                            .map(|ty| format!(" : {ty}"))
                            .unwrap_or_default();
                        rows.push(
                            div()
                                .flex()
                                .justify_between()
                                .py_0p5()
                                .text_size(px(11.0))
                                .text_color(rgb(0xc4ccda))
                                .child(format!("{side}  {label}{data_type}"))
                                .child(div().text_size(px(9.0)).text_color(rgb(MUTED)).child(kind))
                                .into_any_element(),
                        );
                    }
                    let node_diagnostics: Vec<&CanvasDiagnostic> = graph
                        .diagnostics
                        .iter()
                        .filter(|diagnostic| {
                            diagnostic.element_id.as_deref() == Some(node.id.as_str())
                                || node.pins.iter().any(|pin| {
                                    diagnostic.element_id.as_deref() == Some(pin.id.as_str())
                                })
                        })
                        .collect();
                    if !node_diagnostics.is_empty() {
                        rows.push(
                            div()
                                .mt_2()
                                .text_size(px(10.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(MUTED))
                                .child("DIAGNOSTICS")
                                .into_any_element(),
                        );
                        for diagnostic in node_diagnostics {
                            let color = match diagnostic.severity {
                                Severity::Error => ERROR,
                                Severity::Warning => WARNING,
                            };
                            rows.push(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(rgb(color))
                                    .child(diagnostic.message.clone())
                                    .into_any_element(),
                            );
                        }
                    }
                    rows.push(
                        div()
                            .mt_3()
                            .child(self.secondary_button(
                                "Agent session…",
                                cx,
                                |app, window, cx| {
                                    app.open_agent_modal(window, cx);
                                },
                            ))
                            .into_any_element(),
                    );
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .children(rows)
                        .into_any_element()
                }
                None => {
                    if let Some(graph) = graph {
                        let file_name = basename(&graph.path);
                        let counts = (
                            graph.graph.nodes.len(),
                            graph.graph.wires.len(),
                            graph.diagnostics.len(),
                        );
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(rgb(TEXT))
                                    .child(file_name),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(rgb(MUTED))
                                    .child(format!(
                                        "{} nodes · {} wires · {} diagnostics",
                                        counts.0, counts.1, counts.2
                                    )),
                            )
                            .child(div().text_size(px(11.0)).text_color(rgb(MUTED)).child(
                                "Select a node or comment on the canvas to inspect and edit it.",
                            ))
                            .into_any_element()
                    } else {
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(MUTED))
                            .child("No graph active.")
                            .into_any_element()
                    }
                }
            },
        };

        div()
            .w(px(250.0))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .bg(rgb(PANEL))
            .border_l_1()
            .border_color(rgb(BORDER))
            .child(
                div()
                    .h(px(34.0))
                    .flex()
                    .items_center()
                    .px_3()
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .text_size(px(11.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(MUTED))
                    .child("INSPECTOR"),
            )
            .child(
                div()
                    .id("inspector-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_hidden()
                    .p_3()
                    .child(content),
            )
            .into_any_element()
    }

    fn render_diagnostics_panel(&self, graph: &GraphState) -> AnyElement {
        let rows: Vec<AnyElement> = graph
            .diagnostics
            .iter()
            .take(14)
            .map(|diagnostic| {
                let color = match diagnostic.severity {
                    Severity::Error => ERROR,
                    Severity::Warning => WARNING,
                };
                let label = match diagnostic.severity {
                    Severity::Error => "ERROR",
                    Severity::Warning => "WARN",
                };
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .h(px(20.0))
                    .child(
                        div()
                            .w(px(46.0))
                            .text_size(px(9.5))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(color))
                            .child(label),
                    )
                    .child(
                        div()
                            .w(px(150.0))
                            .text_size(px(10.0))
                            .text_color(rgb(MUTED))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(diagnostic.code.clone()),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .text_size(px(11.0))
                            .text_color(rgb(0xc4ccda))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(diagnostic.message.clone()),
                    )
                    .into_any_element()
            })
            .collect();
        div()
            .h(px(154.0))
            .flex_none()
            .flex()
            .flex_col()
            .bg(rgb(PANEL))
            .border_t_1()
            .border_color(rgb(BORDER))
            .child(
                div()
                    .h(px(24.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .text_size(px(10.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(MUTED))
                    .child(format!("DIAGNOSTICS · {}", graph.diagnostics.len()))
                    .child("click status bar to hide"),
            )
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_hidden()
                    .px_3()
                    .py_1()
                    .flex()
                    .flex_col()
                    .children(rows),
            )
            .into_any_element()
    }

    fn render_modal(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(modal) = self.modal.as_ref() else {
            return div().into_any_element();
        };
        let palette_defs = match modal {
            Modal::NodeSearch {
                mode: SearchMode::Insert,
                query,
                ..
            } => self.palette_definitions(&query.value),
            _ => Vec::new(),
        };
        let select_nodes = match modal {
            Modal::NodeSearch {
                mode: SearchMode::Select,
                query,
                ..
            } => self.palette_select_nodes(&query.value),
            _ => Vec::new(),
        };
        let card = match modal {
            Modal::Confirm { message, action } => {
                let action_save = action.clone();
                let action_discard = action.clone();
                let can_save_close = match action {
                    PendingAction::CloseTab(path) => self
                        .tabs
                        .iter()
                        .any(|tab| tab.path == *path && tab.is_dirty()),
                    PendingAction::OpenProject(_) => false,
                };
                let discard_label = match action {
                    PendingAction::CloseTab(_) => "Discard",
                    PendingAction::OpenProject(_) => "Discard & Open",
                };
                let mut buttons = div().flex().justify_end().gap_2();
                if can_save_close {
                    buttons = buttons.child(self.primary_button(
                        "Save & Close",
                        cx,
                        move |app, window, cx| {
                            app.confirm_action(action_save.clone(), window, cx);
                        },
                    ));
                }
                buttons = buttons
                    .child(self.secondary_button("Cancel", cx, |app, window, cx| {
                        app.modal = None;
                        window.focus(&app.focus_handle, cx);
                        cx.notify();
                    }))
                    .child(
                        self.primary_button(discard_label, cx, move |app, window, cx| {
                            app.discard_action(action_discard.clone(), window, cx);
                        }),
                    );
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT))
                            .child("Unsaved changes"),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgb(0xc4ccda))
                            .child(message.clone()),
                    )
                    .child(buttons)
                    .into_any_element()
            }
            Modal::OpenProject { path, error } => {
                let (before, after) = render_field_parts(&path.value, path.cursor);
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT))
                            .child("Open Project"),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(MUTED))
                            .child("Project directory path (press Enter to open)"),
                    )
                    .child(
                        div()
                            .w_full()
                            .px_2()
                            .py_1()
                            .rounded(px(4.0))
                            .bg(rgb(CANVAS))
                            .border_1()
                            .border_color(rgb(ACCENT))
                            .font_family("monospace")
                            .text_size(px(12.0))
                            .text_color(rgb(TEXT))
                            .child(format!("{before}▌{after}")),
                    )
                    .when_some(error.clone(), |column, error| {
                        column.child(
                            div()
                                .text_size(px(11.0))
                                .text_color(rgb(ERROR))
                                .child(error),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap_2()
                            .child(self.secondary_button("Cancel", cx, |app, window, cx| {
                                app.modal = None;
                                window.focus(&app.focus_handle, cx);
                                cx.notify();
                            }))
                            .child(self.primary_button("Open", cx, |app, window, cx| {
                                app.submit_modal(window, cx);
                            })),
                    )
                    .into_any_element()
            }
            Modal::NewProject {
                parent,
                name,
                focus_name,
                error,
            } => {
                let parent_active = !*focus_name;
                let name_active = *focus_name;
                let (parent_before, parent_after) =
                    render_field_parts(&parent.value, parent.cursor);
                let (name_before, name_after) = render_field_parts(&name.value, name.cursor);
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT))
                            .child("New Project"),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(MUTED))
                            .child("Parent location"),
                    )
                    .child(
                        div()
                            .w_full()
                            .px_2()
                            .py_1()
                            .rounded(px(4.0))
                            .bg(rgb(CANVAS))
                            .border_1()
                            .border_color(if parent_active {
                                rgb(ACCENT)
                            } else {
                                rgb(BORDER)
                            })
                            .font_family("monospace")
                            .text_size(px(12.0))
                            .text_color(rgb(TEXT))
                            .child(format!("{parent_before}▌{parent_after}")),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(MUTED))
                            .child("Project folder name"),
                    )
                    .child(
                        div()
                            .w_full()
                            .px_2()
                            .py_1()
                            .rounded(px(4.0))
                            .bg(rgb(CANVAS))
                            .border_1()
                            .border_color(if name_active {
                                rgb(ACCENT)
                            } else {
                                rgb(BORDER)
                            })
                            .font_family("monospace")
                            .text_size(px(12.0))
                            .text_color(rgb(TEXT))
                            .child(format!("{name_before}▌{name_after}")),
                    )
                    .when_some(error.clone(), |column, error| {
                        column.child(
                            div()
                                .text_size(px(11.0))
                                .text_color(rgb(ERROR))
                                .child(error),
                        )
                    })
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(rgb(MUTED))
                            .child("Tab switches field · Enter creates · Esc cancels"),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap_2()
                            .child(self.secondary_button("Cancel", cx, |app, window, cx| {
                                app.modal = None;
                                window.focus(&app.focus_handle, cx);
                                cx.notify();
                            }))
                            .child(self.primary_button("Create", cx, |app, window, cx| {
                                app.submit_modal(window, cx);
                            })),
                    )
                    .into_any_element()
            }
            Modal::NodeSearch {
                mode,
                query,
                selected,
                ..
            } => {
                let (before, after) = render_field_parts(&query.value, query.cursor);
                let item_count = match mode {
                    SearchMode::Insert => palette_defs.len(),
                    SearchMode::Select => select_nodes.len(),
                };
                let window_size = 12usize;
                let start = if item_count <= window_size {
                    0
                } else {
                    (*selected)
                        .saturating_sub(window_size / 2)
                        .min(item_count - window_size)
                };
                let end = (start + window_size).min(item_count);
                let mut rows: Vec<AnyElement> = Vec::new();
                for index in start..end {
                    let active = index == *selected;
                    match mode {
                        SearchMode::Insert => {
                            let definition = &palette_defs[index];
                            let kind = format!("{:?}", definition.kind).to_lowercase();
                            let meta = definition
                                .language
                                .clone()
                                .or_else(|| definition.catalog_path.clone())
                                .unwrap_or_else(|| "built-in".into());
                            let has_issues = !definition.issues.is_empty();
                            rows.push(
                                div()
                                    .id(format!("palette-item-{index}"))
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .h(px(26.0))
                                    .px_2()
                                    .rounded(px(4.0))
                                    .when(active, |row| row.bg(rgb(0x263452)))
                                    .cursor_pointer()
                                    .on_click(cx.listener(
                                        move |app, _: &gpui::ClickEvent, _window, cx| {
                                            app.choose_node_search_result(index, cx);
                                        },
                                    ))
                                    .child(
                                        div()
                                            .w(px(54.0))
                                            .text_size(px(9.5))
                                            .text_color(rgb(MUTED))
                                            .child(kind),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_size(px(12.0))
                                            .text_color(rgb(TEXT))
                                            .whitespace_nowrap()
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .child(definition.name.clone()),
                                    )
                                    .when(has_issues, |row| {
                                        row.child(
                                            div()
                                                .text_size(px(10.0))
                                                .text_color(rgb(WARNING))
                                                .child("!"),
                                        )
                                    })
                                    .child(
                                        div()
                                            .max_w(px(150.0))
                                            .text_size(px(9.5))
                                            .text_color(rgb(MUTED))
                                            .whitespace_nowrap()
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .child(meta),
                                    )
                                    .into_any_element(),
                            );
                        }
                        SearchMode::Select => {
                            let (id, title) = &select_nodes[index];
                            let selected_node_id = self
                                .active_graph()
                                .is_some_and(|graph| graph.selected_nodes.contains(id));
                            let meta_label = if selected_node_id {
                                "selected".to_string()
                            } else {
                                id.clone()
                            };
                            rows.push(
                                div()
                                    .id(format!("palette-select-{index}"))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .h(px(26.0))
                                    .px_2()
                                    .rounded(px(4.0))
                                    .when(active, |row| row.bg(rgb(0x263452)))
                                    .cursor_pointer()
                                    .on_click(cx.listener(
                                        move |app, _: &gpui::ClickEvent, _window, cx| {
                                            app.choose_node_search_result(index, cx);
                                        },
                                    ))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(rgb(TEXT))
                                            .child(title.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(9.5))
                                            .text_color(rgb(MUTED))
                                            .child(meta_label),
                                    )
                                    .into_any_element(),
                            );
                        }
                    }
                }
                if rows.is_empty() {
                    rows.push(
                        div()
                            .px_2()
                            .py_3()
                            .text_size(px(11.0))
                            .text_color(rgb(MUTED))
                            .child(match mode {
                                SearchMode::Insert => "No matching nodes, built-ins, or catalogs",
                                SearchMode::Select => "No matching graph nodes",
                            })
                            .into_any_element(),
                    );
                }
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT))
                            .child(match mode {
                                SearchMode::Insert => "Add node",
                                SearchMode::Select => "Select graph node",
                            }),
                    )
                    .child(
                        div()
                            .w_full()
                            .px_2()
                            .py_1()
                            .rounded(px(4.0))
                            .bg(rgb(CANVAS))
                            .border_1()
                            .border_color(rgb(ACCENT))
                            .font_family("monospace")
                            .text_size(px(12.0))
                            .text_color(rgb(TEXT))
                            .child(format!("{before}▌{after}")),
                    )
                    .child(
                        div()
                            .w_full()
                            .max_h(px(324.0))
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .children(rows),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(rgb(MUTED))
                            .child(match mode {
                                SearchMode::Insert => {
                                    "↑↓ navigate · Enter insert at cursor position · Esc cancel"
                                }
                                SearchMode::Select => {
                                    "↑↓ navigate · Enter select node · Esc cancel"
                                }
                            }),
                    )
                    .into_any_element()
            }
            Modal::Output { title, ok, lines } => {
                let color = if *ok { OK } else { ERROR };
                let status_label = if *ok { "succeeded" } else { "failed" };
                let rows: Vec<AnyElement> = lines
                    .iter()
                    .take(24)
                    .map(|line| {
                        div()
                            .font_family("monospace")
                            .text_size(px(11.0))
                            .text_color(rgb(0xc4ccda))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(line.clone())
                            .into_any_element()
                    })
                    .collect();
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(rgb(TEXT))
                                    .child(title.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(rgb(color))
                                    .child(status_label),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .max_h(px(360.0))
                            .overflow_hidden()
                            .p_2()
                            .rounded(px(4.0))
                            .bg(rgb(CANVAS))
                            .border_1()
                            .border_color(rgb(BORDER))
                            .flex()
                            .flex_col()
                            .children(rows),
                    )
                    .child(div().flex().justify_end().child(self.primary_button(
                        "Close",
                        cx,
                        |app, window, cx| {
                            app.modal = None;
                            window.focus(&app.focus_handle, cx);
                            cx.notify();
                        },
                    )))
                    .into_any_element()
            }
            Modal::Settings => {
                let config_path_text = config_path()
                    .map(|path| path.to_string_lossy().to_string())
                    .unwrap_or_else(|error| error);
                let edge_label = match self.config.edge_style {
                    EdgeStyle::Curved => "Curved",
                    EdgeStyle::Orthogonal => "Orthogonal",
                };
                let backend_text = if self.backend.ok {
                    format!(
                        "Python {} · {}",
                        self.backend.python_version.as_deref().unwrap_or("ready"),
                        self.backend.backend_path.as_deref().unwrap_or("")
                    )
                } else {
                    self.backend
                        .message
                        .clone()
                        .unwrap_or_else(|| "unavailable".into())
                };
                let (settings_status_text, settings_status_color) = if self.settings_testing {
                    ("Testing OpenCode connection…".to_string(), MUTED)
                } else {
                    match &self.settings_status {
                        Some((true, message)) => (message.clone(), OK),
                        Some((false, message)) => (message.clone(), ERROR),
                        None => ("Not tested".to_string(), MUTED),
                    }
                };
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT))
                            .child("Settings"),
                    )
                    .child(setting_row("Config file", config_path_text))
                    .child(setting_row("Theme", self.config.theme.clone()))
                    .child(setting_row(
                        "Keybindings",
                        format!("{} configured", self.config.keybindings.len()),
                    ))
                    .child(setting_row(
                        "Recent projects",
                        format!("{} saved", self.config.recent_projects.len()),
                    ))
                    .child(setting_row(
                        "Diagnostics layout",
                        match self.config.edge_style {
                            EdgeStyle::Curved => "Curved connections".into(),
                            EdgeStyle::Orthogonal => "Orthogonal connections".into(),
                        },
                    ))
                    .child(setting_row("Compiler backend", backend_text))
                    .child(
                        div()
                            .mt_1()
                            .text_size(px(10.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(MUTED))
                            .child("OPENCODE CONNECTION"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(88.0))
                                    .text_size(px(10.5))
                                    .text_color(rgb(MUTED))
                                    .child("Executable"),
                            )
                            .child(
                                input_box(
                                    "settings-opencode-executable".into(),
                                    &self.settings_executable.value,
                                    self.settings_executable.cursor,
                                    self.settings_focus == SettingsField::Executable,
                                    "opencode",
                                )
                                .on_click(cx.listener(
                                    |app, _: &gpui::ClickEvent, _window, cx| {
                                        app.settings_focus = SettingsField::Executable;
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(88.0))
                                    .text_size(px(10.5))
                                    .text_color(rgb(MUTED))
                                    .child("Server URL"),
                            )
                            .child(
                                input_box(
                                    "settings-opencode-server-url".into(),
                                    &self.settings_server_url.value,
                                    self.settings_server_url.cursor,
                                    self.settings_focus == SettingsField::ServerUrl,
                                    "blank for local OpenCode",
                                )
                                .on_click(cx.listener(
                                    |app, _: &gpui::ClickEvent, _window, cx| {
                                        app.settings_focus = SettingsField::ServerUrl;
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(88.0))
                                    .text_size(px(10.5))
                                    .text_color(rgb(MUTED))
                                    .child("Password"),
                            )
                            .child(
                                input_box(
                                    "settings-opencode-password".into(),
                                    &self.settings_password.value,
                                    self.settings_password.cursor,
                                    self.settings_focus == SettingsField::Password,
                                    "optional server password",
                                )
                                .on_click(cx.listener(
                                    |app, _: &gpui::ClickEvent, _window, cx| {
                                        app.settings_focus = SettingsField::Password;
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(rgb(settings_status_color))
                            .child(settings_status_text),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(self.secondary_button(
                                "Test connection",
                                cx,
                                |app, _window, cx| {
                                    app.test_opencode_connection_from_settings(cx);
                                },
                            ))
                            .child(self.primary_button(
                                "Save connection",
                                cx,
                                |app, _window, cx| {
                                    app.save_opencode_settings(cx);
                                },
                            ))
                            .child(self.secondary_button("Clear", cx, |app, _window, cx| {
                                app.clear_opencode_settings(cx);
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .id("settings-edge-style")
                                    .px_3()
                                    .py_1()
                                    .rounded(px(5.0))
                                    .bg(rgb(PANEL_ALT))
                                    .border_1()
                                    .border_color(rgb(BORDER))
                                    .cursor_pointer()
                                    .text_size(px(12.0))
                                    .text_color(rgb(TEXT))
                                    .child(format!("Edge style: {edge_label}"))
                                    .on_click(cx.listener(
                                        |app, _: &gpui::ClickEvent, _window, cx| {
                                            app.config.edge_style = match app.config.edge_style {
                                                EdgeStyle::Curved => EdgeStyle::Orthogonal,
                                                EdgeStyle::Orthogonal => EdgeStyle::Curved,
                                            };
                                            app.save_config_best_effort();
                                            cx.notify();
                                        },
                                    )),
                            )
                            .child(self.primary_button("Close", cx, |app, window, cx| {
                                app.modal = None;
                                window.focus(&app.focus_handle, cx);
                                cx.notify();
                            })),
                    )
                    .into_any_element()
            }
            Modal::AgentSession {
                title,
                prompt,
                editable_paths,
                protected_paths,
                focus,
                autonomous,
                target_title,
                error,
            } => {
                let agent_input = |id: &'static str,
                                   field: &TextField,
                                   focused: bool,
                                   placeholder: &'static str,
                                   focus_target: AgentField| {
                    input_box(
                        id.to_string(),
                        &field.value,
                        field.cursor,
                        focused,
                        placeholder,
                    )
                    .on_click(cx.listener(
                        move |app, _: &gpui::ClickEvent, _window, cx| {
                            if let Some(Modal::AgentSession { focus, .. }) = app.modal.as_mut() {
                                *focus = focus_target;
                                cx.notify();
                            }
                        },
                    ))
                };
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT))
                            .child("Start agent session"),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(rgb(MUTED))
                            .child(format!("Context: {target_title}")),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(88.0))
                                    .text_size(px(10.5))
                                    .text_color(rgb(MUTED))
                                    .child("Title"),
                            )
                            .child(agent_input(
                                "agent-title",
                                title,
                                *focus == AgentField::Title,
                                "session title",
                                AgentField::Title,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(88.0))
                                    .text_size(px(10.5))
                                    .text_color(rgb(MUTED))
                                    .child("Prompt"),
                            )
                            .child(agent_input(
                                "agent-prompt",
                                prompt,
                                *focus == AgentField::Prompt,
                                "describe the node or graph changes…",
                                AgentField::Prompt,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(88.0))
                                    .text_size(px(10.5))
                                    .text_color(rgb(MUTED))
                                    .child("Editable"),
                            )
                            .child(agent_input(
                                "agent-editable-paths",
                                editable_paths,
                                *focus == AgentField::Editable,
                                "comma-separated relative paths",
                                AgentField::Editable,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(88.0))
                                    .text_size(px(10.5))
                                    .text_color(rgb(MUTED))
                                    .child("Protected"),
                            )
                            .child(agent_input(
                                "agent-protected-paths",
                                protected_paths,
                                *focus == AgentField::Protected,
                                "comma-separated relative paths",
                                AgentField::Protected,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(self.small_button(
                                "agent-autonomous".into(),
                                format!("Autonomous: {}", if *autonomous { "on" } else { "off" }),
                                *autonomous,
                                cx,
                                |app, _window, cx| {
                                    if let Some(Modal::AgentSession { autonomous, .. }) =
                                        app.modal.as_mut()
                                    {
                                        *autonomous = !*autonomous;
                                        cx.notify();
                                    }
                                },
                            ))
                            .child(div().text_size(px(10.0)).text_color(rgb(MUTED)).child(
                                if *autonomous {
                                    "Fully autonomous: no questions; .env reads denied."
                                } else {
                                    "Interactive: agent may ask questions; .env reads ask."
                                },
                            )),
                    )
                    .when_some(error.clone(), |column, message| {
                        column.child(
                            div()
                                .text_size(px(11.0))
                                .text_color(rgb(ERROR))
                                .child(message),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap_2()
                            .child(self.secondary_button("Cancel", cx, |app, window, cx| {
                                app.modal = None;
                                window.focus(&app.focus_handle, cx);
                                cx.notify();
                            }))
                            .child(self.primary_button("Start session", cx, |app, window, cx| {
                                app.submit_modal(window, cx);
                            })),
                    )
                    .into_any_element()
            }
            Modal::Sessions => {
                let mut cards: Vec<AnyElement> = Vec::new();
                if self.agent_sessions.is_empty() {
                    cards.push(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(MUTED))
                            .child("No agent sessions yet.")
                            .into_any_element(),
                    );
                }
                for session in &self.agent_sessions {
                    let (state_label, state_color) = match session.state {
                        AgentSessionState::PromptSubmitted => ("prompt submitted", ACCENT),
                        AgentSessionState::Waiting => ("waiting…", WARNING),
                        AgentSessionState::Succeeded => ("succeeded", OK),
                        AgentSessionState::Failed => ("failed", ERROR),
                    };
                    let mut actions = div().flex().gap_2();
                    if let Some(url) = session.frontend_url.clone() {
                        actions = actions.child(self.small_button(
                            format!("session-open-{}", session.session_id),
                            "Open".into(),
                            false,
                            cx,
                            move |app, _window, cx| {
                                match saber_host::workspace::open_external_url(&url) {
                                    Ok(()) => app.status = format!("Opened {url}"),
                                    Err(error) => {
                                        app.status = format!("Could not open session URL: {error}")
                                    }
                                }
                                cx.notify();
                            },
                        ));
                    }
                    let wait_id = session.session_id.clone();
                    actions = actions.child(self.small_button(
                        format!("session-wait-{}", session.session_id),
                        "Wait".into(),
                        false,
                        cx,
                        move |app, _window, cx| {
                            app.wait_agent_session(wait_id.clone(), cx);
                        },
                    ));
                    let remove_id = session.session_id.clone();
                    actions = actions.child(self.small_button(
                        format!("session-remove-{}", session.session_id),
                        "Remove".into(),
                        false,
                        cx,
                        move |app, _window, cx| {
                            app.agent_sessions
                                .retain(|candidate| candidate.session_id != remove_id);
                            cx.notify();
                        },
                    ));
                    let mut card = div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .p_2()
                        .rounded(px(5.0))
                        .bg(rgb(CANVAS))
                        .border_1()
                        .border_color(rgb(BORDER))
                        .child(
                            div()
                                .flex()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(rgb(TEXT))
                                        .child(session.title.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(rgb(state_color))
                                        .child(state_label),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(10.0))
                                .font_family("monospace")
                                .text_color(rgb(MUTED))
                                .child(format!("session: {}", session.session_id)),
                        );
                    if let Some(server_url) = session.server_url.clone() {
                        card = card.child(
                            div()
                                .text_size(px(9.5))
                                .text_color(rgb(MUTED))
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(format!("server: {server_url}")),
                        );
                    }
                    if let Some(message) = session.message.clone() {
                        card = card.child(
                            div()
                                .text_size(px(10.0))
                                .text_color(rgb(ERROR))
                                .child(message),
                        );
                    }
                    if let Some(outcome) = session.outcome.clone() {
                        card = card.child(
                            div()
                                .text_size(px(10.0))
                                .text_color(rgb(MUTED))
                                .child(format!("outcome: {outcome}")),
                        );
                    }
                    if let Some(url) = session.frontend_url.clone() {
                        card = card.child(
                            div()
                                .text_size(px(9.5))
                                .text_color(rgb(MUTED))
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(url),
                        );
                    }
                    cards.push(card.child(actions).into_any_element());
                }
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT))
                            .child(format!("Agent Sessions ({})", self.agent_sessions.len())),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .max_h(px(380.0))
                            .overflow_hidden()
                            .children(cards),
                    )
                    .child(div().flex().justify_end().child(self.primary_button(
                        "Close",
                        cx,
                        |app, window, cx| {
                            app.modal = None;
                            window.focus(&app.focus_handle, cx);
                            cx.notify();
                        },
                    )))
                    .into_any_element()
            }
        };

        div()
            .occlude()
            .absolute()
            .left_0()
            .top_0()
            .right_0()
            .bottom_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x05070a99))
            .child(
                div()
                    .w(px(520.0))
                    .p_4()
                    .rounded(px(8.0))
                    .bg(rgb(PANEL))
                    .border_1()
                    .border_color(rgb(BORDER))
                    .shadow_lg()
                    .child(card),
            )
            .into_any_element()
    }
}

fn render_field_parts(value: &str, cursor: usize) -> (String, String) {
    let cursor = clamp_cursor(value, cursor);
    (value[..cursor].to_string(), value[cursor..].to_string())
}

fn input_box(
    id: String,
    value: &str,
    cursor: usize,
    focused: bool,
    placeholder: &str,
) -> gpui::Stateful<gpui::Div> {
    let display = if focused {
        let (before, after) = render_field_parts(value, cursor);
        format!("{before}▌{after}")
    } else if value.is_empty() {
        placeholder.to_string()
    } else {
        value.to_string()
    };
    div()
        .id(id)
        .flex_1()
        .min_w(px(0.0))
        .px_2()
        .py_1()
        .rounded(px(4.0))
        .bg(rgb(CANVAS))
        .border_1()
        .border_color(rgb(if focused { ACCENT } else { BORDER }))
        .font_family("monospace")
        .text_size(px(11.0))
        .text_color(rgb(if value.is_empty() && !focused {
            MUTED
        } else {
            TEXT
        }))
        .whitespace_nowrap()
        .overflow_hidden()
        .text_ellipsis()
        .cursor(CursorStyle::IBeam)
        .child(display)
}

fn setting_row(label: &'static str, value: String) -> AnyElement {
    div()
        .flex()
        .justify_between()
        .gap_3()
        .text_size(px(11.0))
        .child(div().text_color(rgb(MUTED)).child(label))
        .child(div().min_w_0().text_color(rgb(TEXT)).child(value))
        .into_any_element()
}

fn format_check_result(
    result: Result<saber_host::workspace::CheckGraphResult, String>,
) -> (bool, Vec<String>) {
    match result {
        Err(error) => (false, vec![format!("Check error: {error}")]),
        Ok(result) => {
            let mut lines = Vec::new();
            if let Some(message) = &result.message {
                lines.push(message.clone());
            }
            if let Some(report) = &result.report {
                if let Some(diagnostics) =
                    report.get("diagnostics").and_then(|value| value.as_array())
                {
                    for diagnostic in diagnostics {
                        let severity = diagnostic
                            .get("severity")
                            .and_then(|value| value.as_str())
                            .unwrap_or("error");
                        let message = diagnostic
                            .get("message")
                            .and_then(|value| value.as_str())
                            .unwrap_or("");
                        lines.push(format!("[{severity}] {message}"));
                    }
                }
                if let Some(nodes) = report.get("nodes").and_then(|value| value.as_array()) {
                    for node in nodes {
                        let name = node
                            .get("nodeName")
                            .and_then(|value| value.as_str())
                            .unwrap_or("?");
                        let status = node
                            .get("status")
                            .and_then(|value| value.as_str())
                            .unwrap_or("?");
                        let message = node
                            .get("message")
                            .and_then(|value| value.as_str())
                            .unwrap_or("");
                        if message.is_empty() {
                            lines.push(format!("{name}: {status}"));
                        } else {
                            lines.push(format!("{name}: {status} — {message}"));
                        }
                    }
                }
                if lines.is_empty() {
                    if let Ok(pretty) = serde_json::to_string_pretty(report) {
                        lines.extend(pretty.lines().map(str::to_string));
                    }
                }
            }
            if !result.stderr.trim().is_empty() {
                lines.push("--- stderr ---".into());
                lines.extend(result.stderr.lines().map(str::to_string));
            }
            if lines.is_empty() && !result.stdout.trim().is_empty() {
                lines.extend(result.stdout.lines().map(str::to_string));
            }
            if lines.is_empty() {
                lines.push(if result.ok {
                    "Check completed with no diagnostics.".into()
                } else {
                    format!("Check failed (exit code {:?})", result.exit_code)
                });
            }
            (result.ok, lines)
        }
    }
}

fn format_run_result(
    result: Result<saber_host::workspace::RunGraphResult, String>,
) -> (bool, Vec<String>) {
    match result {
        Err(error) => (false, vec![format!("Run error: {error}")]),
        Ok(result) => {
            let mut lines = Vec::new();
            if let Some(message) = &result.message {
                lines.push(message.clone());
            }
            if !result.stdout.is_empty() {
                lines.push("--- stdout ---".into());
                lines.extend(result.stdout.lines().map(str::to_string));
            }
            if !result.stderr.is_empty() {
                lines.push("--- stderr ---".into());
                lines.extend(result.stderr.lines().map(str::to_string));
            }
            if let Some(report) = &result.report {
                if let Some(error) = report.get("error").and_then(|value| value.as_object()) {
                    let message = error
                        .get("message")
                        .and_then(|value| value.as_str())
                        .unwrap_or("run error");
                    lines.push(format!("error: {message}"));
                    if let Some(traceback) = error
                        .get("traceback")
                        .and_then(|value| value.as_str())
                        .filter(|text| !text.is_empty())
                    {
                        lines.extend(traceback.lines().map(str::to_string));
                    }
                }
                if let Some(records) = report.get("records").and_then(|value| value.as_array()) {
                    for record in records {
                        let node = record
                            .get("nodeName")
                            .and_then(|value| value.as_str())
                            .unwrap_or("?");
                        let duration = record
                            .get("durationMs")
                            .and_then(|value| value.as_f64())
                            .unwrap_or(0.0);
                        lines.push(format!("step: {node} ({duration:.1} ms)"));
                    }
                }
            }
            lines.push(format!(
                "exit: {:?} · {:.1}s{}",
                result.exit_code,
                result.duration_ms as f64 / 1000.0,
                if result.timed_out {
                    " · timed out"
                } else {
                    ""
                }
            ));
            (result.ok, lines)
        }
    }
}

fn wire_points(graph: &CanvasGraph, wire: &saber_core::canvas::CanvasWire) -> Vec<Vec2> {
    let Some(source) =
        saber_core::canvas::pin_absolute_in_graph(graph, &wire.source_node_id, &wire.source_pin_id)
    else {
        return Vec::new();
    };
    let Some(target) =
        saber_core::canvas::pin_absolute_in_graph(graph, &wire.target_node_id, &wire.target_pin_id)
    else {
        return Vec::new();
    };
    let mut points = Vec::with_capacity(wire.waypoints.len() + 2);
    points.push(source);
    points.extend(wire.waypoints.iter().map(|p| Vec2::new(p.x, p.y)));
    points.push(target);
    points
}

impl Render for SaberApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
                        TabBody::Graph(graph) => self.render_canvas(graph, cx),
                        TabBody::Text(text) => self.render_text_editor(tab, text, cx),
                    }
                } else {
                    div().flex_1().bg(rgb(CANVAS)).into_any_element()
                }
            } else {
                self.render_welcome(cx)
            }
        } else {
            self.render_welcome(cx)
        };

        let diagnostics_panel = self
            .diagnostics_open
            .then(|| {
                self.active_graph()
                    .map(|graph| self.render_diagnostics_panel(graph))
            })
            .flatten();

        let workspace = div()
            .flex_1()
            .min_h(px(0.0))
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
                    .child(main_content)
                    .when_some(diagnostics_panel, |column, panel| column.child(panel))
                    .child(
                        div()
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
                            .child(self.status.clone())
                            .child(
                                div()
                                    .id("diagnostics-toggle")
                                    .cursor_pointer()
                                    .hover(|style| style.text_color(rgb(TEXT)))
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

        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(BG))
            .text_color(rgb(TEXT))
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|app, _: &MouseDownEvent, window, cx| {
                    window.focus(&app.focus_handle, cx);
                }),
            )
            .child(self.render_top_bar(cx))
            .child(body)
            .when(self.menu_open, |root| root.child(self.render_file_menu(cx)))
            .child(self.render_modal(cx))
            .into_any_element()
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

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Modifiers, MouseButton, TestAppContext};

    fn focus_app(app: &gpui::Entity<SaberApp>, cx: &mut gpui::VisualTestContext) {
        cx.update(|window, cx| {
            let focus = app.read(cx).focus_handle.clone();
            window.focus(&focus, cx);
        });
    }

    #[gpui::test]
    async fn canvas_palette_inserts_nodes_and_supports_undo_redo_delete(cx: &mut TestAppContext) {
        let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
        focus_app(&app, cx);
        let initial = app.read_with(cx, |app, _| app.active_graph().unwrap().graph.nodes.len());
        cx.simulate_keystrokes("a");
        cx.simulate_input("literal");
        cx.simulate_keystrokes("enter");
        app.read_with(cx, |app, _| {
            let graph = app.active_graph().unwrap();
            assert_eq!(graph.graph.nodes.len(), initial + 1);
            let selected = graph.selected_node.clone().expect("inserted node selected");
            assert_eq!(graph.graph.node(&selected).unwrap().title, "literal");
            assert!(graph.dirty);
            assert!(graph.history.can_undo());
        });
        cx.simulate_keystrokes("ctrl-z");
        app.read_with(cx, |app, _| {
            let graph = app.active_graph().unwrap();
            assert_eq!(graph.graph.nodes.len(), initial);
            assert!(graph.history.can_redo());
        });
        cx.simulate_keystrokes("ctrl-shift-z");
        app.read_with(cx, |app, _| {
            assert_eq!(app.active_graph().unwrap().graph.nodes.len(), initial + 1);
        });
        cx.simulate_keystrokes("s");
        cx.simulate_input("literal");
        cx.simulate_keystrokes("enter");
        app.read_with(cx, |app, _| {
            let graph = app.active_graph().unwrap();
            let selected = graph
                .selected_node
                .clone()
                .expect("node selected via search");
            assert_eq!(graph.graph.node(&selected).unwrap().title, "literal");
        });
        cx.simulate_keystrokes("delete");
        app.read_with(cx, |app, _| {
            assert_eq!(app.active_graph().unwrap().graph.nodes.len(), initial);
        });
    }

    #[gpui::test]
    async fn canvas_drag_connects_pins_and_undo_removes_wire(cx: &mut TestAppContext) {
        let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
        focus_app(&app, cx);
        let initial_wires =
            app.read_with(cx, |app, _| app.active_graph().unwrap().graph.wires.len());

        cx.simulate_keystrokes("a");
        cx.simulate_input("source");
        cx.simulate_keystrokes("enter");
        let source_id = app.read_with(cx, |app, _| {
            app.active_graph().unwrap().selected_node.clone().unwrap()
        });
        cx.simulate_keystrokes("a");
        cx.simulate_input("print");
        cx.simulate_keystrokes("enter");
        let print_id = app.read_with(cx, |app, _| {
            app.active_graph().unwrap().selected_node.clone().unwrap()
        });

        let (start, end) = app.update(cx, |app, cx| {
            let graph = app.active_graph_mut().unwrap();
            if let Some(node) = graph.graph.node_mut(&source_id) {
                node.x = 760.0;
                node.y = 120.0;
            }
            if let Some(node) = graph.graph.node_mut(&print_id) {
                node.x = 760.0;
                node.y = 340.0;
            }
            cx.notify();
            let source_pin = graph
                .graph
                .node(&source_id)
                .unwrap()
                .pins
                .iter()
                .find(|pin| pin.side == PinSide::Output && pin.kind == PinKind::Data)
                .unwrap()
                .id
                .clone();
            let target_pin = graph
                .graph
                .node(&print_id)
                .unwrap()
                .pins
                .iter()
                .find(|pin| pin.side == PinSide::Input && pin.kind == PinKind::Data)
                .unwrap()
                .id
                .clone();
            let source_world =
                pin_absolute_position(graph.graph.node(&source_id).unwrap(), &source_pin).unwrap();
            let target_world =
                pin_absolute_position(graph.graph.node(&print_id).unwrap(), &target_pin).unwrap();
            let start_screen = graph.viewport.world_to_screen(source_world);
            let end_screen = graph.viewport.world_to_screen(target_world);
            let origin = app.canvas_origin.get();
            (
                point(px(origin.x + start_screen.x), px(origin.y + start_screen.y)),
                point(px(origin.x + end_screen.x), px(origin.y + end_screen.y)),
            )
        });
        cx.run_until_parked();
        cx.simulate_mouse_move(start, None, Modifiers::default());
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();

        app.read_with(cx, |app, _| {
            let graph = app.active_graph().unwrap();
            assert_eq!(graph.graph.wires.len(), initial_wires + 1);
            let wire = graph.graph.wires.last().unwrap();
            assert_eq!(wire.source_node_id, source_id);
            assert_eq!(wire.target_node_id, print_id);
            assert!(graph.dirty);
        });

        cx.simulate_keystrokes("ctrl-z");
        app.read_with(cx, |app, _| {
            assert_eq!(app.active_graph().unwrap().graph.wires.len(), initial_wires);
        });
    }
    #[gpui::test]
    async fn canvas_comments_add_edit_drag_style_and_delete(cx: &mut TestAppContext) {
        let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
        focus_app(&app, cx);
        let initial_comments = app.read_with(cx, |app, _| {
            app.active_graph().unwrap().graph.comments.len()
        });
        cx.simulate_keystrokes("c");
        app.read_with(cx, |app, _| {
            let graph = app.active_graph().unwrap();
            assert_eq!(graph.graph.comments.len(), initial_comments + 1);
            let comment_id = graph
                .selected_comment
                .clone()
                .expect("new comment selected");
            assert!(graph.editing_comment.is_some());
            let comment = graph
                .graph
                .comments
                .iter()
                .find(|comment| comment.id == comment_id)
                .unwrap();
            assert_eq!(comment.kind, "label");
            assert_eq!(comment.text, "# Comment");
        });
        cx.simulate_input(" notes");
        cx.simulate_keystrokes("escape");
        let comment_id = app.read_with(cx, |app, _| {
            let graph = app.active_graph().unwrap();
            assert!(graph.editing_comment.is_none());
            let comment_id = graph.selected_comment.clone().unwrap();
            let comment = graph
                .graph
                .comments
                .iter()
                .find(|comment| comment.id == comment_id)
                .unwrap();
            assert_eq!(comment.text, "# Comment notes");
            comment_id
        });

        // Drag the selected comment via simulated mouse events.
        let (start, end) = app.update(cx, |app, cx| {
            let origin = app.canvas_origin.get();
            let graph = app.active_graph_mut().unwrap();
            let comment = graph
                .graph
                .comments
                .iter()
                .find(|comment| comment.id == comment_id)
                .unwrap()
                .clone();
            cx.notify();
            let start_world = Vec2::new(comment.x + 30.0, comment.y + 12.0);
            let end_world = Vec2::new(start_world.x + 40.0, start_world.y + 25.0);
            let start_screen = graph.viewport.world_to_screen(start_world);
            let end_screen = graph.viewport.world_to_screen(end_world);
            (
                point(px(origin.x + start_screen.x), px(origin.y + start_screen.y)),
                point(px(origin.x + end_screen.x), px(origin.y + end_screen.y)),
            )
        });
        let origin_pos = app.read_with(cx, |app, _| {
            let graph = app.active_graph().unwrap();
            let comment = graph
                .graph
                .comments
                .iter()
                .find(|comment| comment.id == comment_id)
                .unwrap();
            (comment.x, comment.y)
        });
        cx.simulate_mouse_move(start, None, Modifiers::default());
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        app.read_with(cx, |app, _| {
            let graph = app.active_graph().unwrap();
            let comment = graph
                .graph
                .comments
                .iter()
                .find(|comment| comment.id == comment_id)
                .unwrap();
            assert!(comment.x > origin_pos.0);
            assert!(comment.y > origin_pos.1);
            assert!(graph.dirty);
        });

        // Style update via state method.
        app.update(cx, |app, cx| {
            app.update_selected_comment(
                |comment| {
                    comment.stroke_color = Some("#74c0fc".into());
                    comment.background_color = Some("transparent".into());
                },
                cx,
            );
        });
        app.read_with(cx, |app, _| {
            let graph = app.active_graph().unwrap();
            let comment = graph
                .graph
                .comments
                .iter()
                .find(|comment| comment.id == comment_id)
                .unwrap();
            assert_eq!(comment.stroke_color.as_deref(), Some("#74c0fc"));
            assert_eq!(comment.background_color.as_deref(), Some("transparent"));
        });

        // Shift+C creates an area comment around the selected node.
        cx.simulate_keystrokes("s");
        cx.simulate_input("start");
        cx.simulate_keystrokes("enter");
        let (node_bounds, before_area) = app.read_with(cx, |app, _| {
            let graph = app.active_graph().unwrap();
            let node = graph
                .graph
                .nodes
                .iter()
                .find(|n| n.title == "start")
                .unwrap();
            (
                (node.x, node.y, node.width, node.height),
                graph.graph.comments.len(),
            )
        });
        cx.simulate_keystrokes("shift-c");
        app.read_with(cx, |app, _| {
            let graph = app.active_graph().unwrap();
            assert_eq!(graph.graph.comments.len(), before_area + 1);
            let comment_id = graph.selected_comment.clone().unwrap();
            let comment = graph
                .graph
                .comments
                .iter()
                .find(|comment| comment.id == comment_id)
                .unwrap();
            assert_eq!(comment.kind, "area");
            assert_eq!(comment.text, "# Area");
            assert!(comment.x < node_bounds.0);
            assert!(comment.y < node_bounds.1);
            assert!(comment.x + comment.width > node_bounds.0 + node_bounds.2);
            assert!(comment.y + comment.height > node_bounds.1 + node_bounds.3);
        });
        cx.simulate_keystrokes("escape");
        cx.simulate_keystrokes("delete");
        app.read_with(cx, |app, _| {
            let graph = app.active_graph().unwrap();
            assert_eq!(graph.graph.comments.len(), before_area);
            assert!(graph.selected_comment.is_none());
        });
    }

    #[gpui::test]
    async fn canvas_node_property_editing_and_undo(cx: &mut TestAppContext) {
        let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
        focus_app(&app, cx);
        cx.simulate_keystrokes("a");
        cx.simulate_input("literal");
        cx.simulate_keystrokes("enter");
        let literal_id = app.read_with(cx, |app, _| {
            app.active_graph().unwrap().selected_node.clone().unwrap()
        });
        app.update(cx, |app, cx| {
            app.begin_property_edit(
                literal_id.clone(),
                PropertyTarget::LiteralValue,
                String::new(),
                cx,
            );
        });
        cx.run_until_parked();
        cx.simulate_input("42");
        cx.simulate_keystrokes("enter");
        app.read_with(cx, |app, _| {
            let graph = app.active_graph().unwrap();
            assert!(graph.property_edit.is_none());
            let node = graph.graph.node(&literal_id).unwrap();
            assert_eq!(node.literal_value.as_deref(), Some("42"));
            let output = node
                .pins
                .iter()
                .find(|pin| pin.kind == PinKind::Data && pin.side == PinSide::Output)
                .unwrap();
            assert_eq!(output.data_type.as_deref(), Some("int"));
        });
        // Undo coalesces the typed literal edit back to empty.
        cx.simulate_keystrokes("ctrl-z");
        app.read_with(cx, |app, _| {
            let graph = app.active_graph().unwrap();
            let node = graph.graph.node(&literal_id).unwrap();
            assert_eq!(node.literal_value.as_deref(), Some(""));
        });
        cx.simulate_keystrokes("ctrl-shift-z");
        app.read_with(cx, |app, _| {
            let graph = app.active_graph().unwrap();
            let node = graph.graph.node(&literal_id).unwrap();
            assert_eq!(node.literal_value.as_deref(), Some("42"));
        });

        // Emit event name + mode + signal binding.
        cx.simulate_keystrokes("a");
        cx.simulate_input("emit");
        cx.simulate_keystrokes("enter");
        let emit_id = app.read_with(cx, |app, _| {
            app.active_graph().unwrap().selected_node.clone().unwrap()
        });
        app.update(cx, |app, cx| {
            app.begin_property_edit(
                emit_id.clone(),
                PropertyTarget::EventName,
                String::new(),
                cx,
            );
        });
        cx.simulate_input("tick");
        cx.simulate_keystrokes("enter");
        app.update(cx, |app, cx| {
            app.set_node_event_mode(&emit_id, EventMode::Parallel, cx);
        });
        app.read_with(cx, |app, _| {
            let graph = app.active_graph().unwrap();
            let node = graph.graph.node(&emit_id).unwrap();
            assert_eq!(node.event_name.as_deref(), Some("tick"));
            assert_eq!(node.event_mode, Some(EventMode::Parallel));
        });
        app.update(cx, |app, cx| {
            let graph = app.active_graph_mut().unwrap();
            graph.signals.push(saber_core::model::GraphSignalDef {
                id: "sig-tick".into(),
                name: "ticker".into(),
                outputs: vec![saber_core::model::SignalOutputDef {
                    name: "count".into(),
                    data_type: "int".into(),
                }],
                passthrough: false,
            });
            app.set_node_event_signal(&emit_id, Some("sig-tick".into()), cx);
        });
        app.read_with(cx, |app, _| {
            let graph = app.active_graph().unwrap();
            let node = graph.graph.node(&emit_id).unwrap();
            assert_eq!(node.signal_id.as_deref(), Some("sig-tick"));
            assert_eq!(node.event_name.as_deref(), Some("ticker"));
        });

        // Start node graph inputs: add pin, rename/type via property edits, remove.
        cx.simulate_keystrokes("a");
        cx.simulate_input("start");
        cx.simulate_keystrokes("enter");
        let start_id = app.read_with(cx, |app, _| {
            app.active_graph().unwrap().selected_node.clone().unwrap()
        });
        app.update(cx, |app, cx| {
            app.add_graph_io_pin(&start_id, "start", cx);
        });
        let pin_id = app.read_with(cx, |app, _| {
            let graph = app.active_graph().unwrap();
            let node = graph.graph.node(&start_id).unwrap();
            let pin = node
                .pins
                .iter()
                .find(|pin| pin.label.as_deref() == Some("input1"))
                .unwrap();
            pin.id.clone()
        });
        app.update(cx, |app, cx| {
            app.begin_property_edit(
                start_id.clone(),
                PropertyTarget::StartPinName(pin_id.clone()),
                "input1".into(),
                cx,
            );
        });
        for _ in 0..6 {
            cx.simulate_keystrokes("backspace");
        }
        cx.simulate_input("seed");
        cx.simulate_keystrokes("enter");
        app.update(cx, |app, cx| {
            app.begin_property_edit(
                start_id.clone(),
                PropertyTarget::StartPinType(pin_id.clone()),
                "string".into(),
                cx,
            );
        });
        for _ in 0..6 {
            cx.simulate_keystrokes("backspace");
        }
        cx.simulate_input("int");
        cx.simulate_keystrokes("enter");
        app.read_with(cx, |app, _| {
            let graph = app.active_graph().unwrap();
            let node = graph.graph.node(&start_id).unwrap();
            let pin = node.pins.iter().find(|pin| pin.id == pin_id).unwrap();
            assert_eq!(pin.label.as_deref(), Some("seed"));
            assert_eq!(pin.data_type.as_deref(), Some("int"));
        });
        app.update(cx, |app, cx| {
            app.remove_graph_io_pin(&start_id, &pin_id, cx);
        });
        app.read_with(cx, |app, _| {
            let graph = app.active_graph().unwrap();
            let node = graph.graph.node(&start_id).unwrap();
            assert!(!node.pins.iter().any(|pin| pin.id == pin_id));
        });
    }

    #[gpui::test]
    async fn canvas_variable_binding_and_dynamic_exec_pins(cx: &mut TestAppContext) {
        let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
        focus_app(&app, cx);
        // Add a variable to the active graph state and insert var_set.
        app.update(cx, |app, _cx| {
            let graph = app.active_graph_mut().unwrap();
            graph.variables.push(saber_core::model::GraphVariableDef {
                id: Some("var-count".into()),
                name: "count".into(),
                data_type: "int".into(),
                scope: None,
                language: None,
                declared_type: None,
                kind: None,
                capacity: None,
                on_full: None,
                initial_value: Some(serde_json::json!(0)),
            });
            graph.variables_loaded = true;
        });
        cx.simulate_keystrokes("a");
        cx.simulate_input("var_set");
        cx.simulate_keystrokes("enter");
        let var_id = app.read_with(cx, |app, _| {
            app.active_graph().unwrap().selected_node.clone().unwrap()
        });
        app.update(cx, |app, cx| {
            app.set_node_variable_name(&var_id, "count".into(), cx);
        });
        app.read_with(cx, |app, _| {
            let graph = app.active_graph().unwrap();
            let node = graph.graph.node(&var_id).unwrap();
            assert_eq!(node.variable_name.as_deref(), Some("count"));
            let input = node
                .pins
                .iter()
                .find(|pin| pin.kind == PinKind::Data && pin.side == PinSide::Input)
                .unwrap();
            assert_eq!(input.label.as_deref(), Some("count"));
            assert_eq!(input.data_type.as_deref(), Some("int"));
            let output = node
                .pins
                .iter()
                .find(|pin| pin.kind == PinKind::Data && pin.side == PinSide::Output)
                .unwrap();
            assert_eq!(output.label.as_deref(), Some("count"));
            assert_eq!(output.data_type.as_deref(), Some("int"));
        });

        // Fork dynamic exec outputs can be added and removed through actions.
        cx.simulate_keystrokes("a");
        cx.simulate_input("fork");
        cx.simulate_keystrokes("enter");
        let fork_id = app.read_with(cx, |app, _| {
            app.active_graph().unwrap().selected_node.clone().unwrap()
        });
        let before_count = app.read_with(cx, |app, _| {
            let graph = app.active_graph().unwrap();
            graph
                .graph
                .node(&fork_id)
                .unwrap()
                .pins
                .iter()
                .filter(|pin| pin.kind == PinKind::Exec && pin.side == PinSide::Output)
                .count()
        });
        app.update(cx, |app, cx| {
            app.add_node_exec_pin(&fork_id, PinSide::Output, cx);
        });
        let added_pin_id = app.read_with(cx, |app, _| {
            let graph = app.active_graph().unwrap();
            let node = graph.graph.node(&fork_id).unwrap();
            let pins: Vec<_> = node
                .pins
                .iter()
                .filter(|pin| pin.kind == PinKind::Exec && pin.side == PinSide::Output)
                .collect();
            assert_eq!(pins.len(), before_count + 1);
            pins.last().unwrap().id.clone()
        });
        app.update(cx, |app, cx| {
            app.remove_node_exec_pin(&fork_id, &added_pin_id, cx);
        });
        app.read_with(cx, |app, _| {
            let graph = app.active_graph().unwrap();
            let node = graph.graph.node(&fork_id).unwrap();
            assert_eq!(
                node.pins
                    .iter()
                    .filter(|pin| pin.kind == PinKind::Exec && pin.side == PinSide::Output)
                    .count(),
                before_count
            );
        });
    }
    fn copy_dir_all(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dst)?;
        for entry in std::fs::read_dir(src)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                copy_dir_all(&path, &dst.join(entry.file_name()))?;
            } else {
                std::fs::copy(&path, dst.join(entry.file_name()))?;
            }
        }
        Ok(())
    }

    #[gpui::test]
    async fn sidecar_vars_and_signals_open_save_and_reload_graph(cx: &mut TestAppContext) {
        let unique = format!(
            "saber-sidecar-test-{}-{}",
            std::process::id(),
            ENTITY_COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let temp_root = std::path::Path::new("/tmp/opencode").join(unique);
        let _ = std::fs::remove_dir_all(&temp_root);
        copy_dir_all(std::path::Path::new(&fixture_root()), &temp_root).unwrap();
        let temp_root_string = temp_root.to_string_lossy().to_string();
        let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
        focus_app(&app, cx);
        app.update(cx, |app, cx| {
            app.load_project_root(&temp_root_string).unwrap();
            app.tabs.clear();
            app.active_tab = None;
            app.open_file("reference.excalidraw", cx);
            app.open_sidecar(".vars", cx);
            app.open_sidecar(".signals", cx);
        });
        cx.run_until_parked();
        let (graph_index, vars_index, signals_index) = app.read_with(cx, |app, _| {
            (
                app.tabs
                    .iter()
                    .position(|tab| tab.path == "reference.excalidraw")
                    .unwrap(),
                app.tabs
                    .iter()
                    .position(|tab| tab.path == "reference.vars")
                    .unwrap(),
                app.tabs
                    .iter()
                    .position(|tab| tab.path == "reference.signals")
                    .unwrap(),
            )
        });
        assert!(temp_root.join("reference.vars").exists());
        assert!(temp_root.join("reference.signals").exists());

        let vars_content = r#"{
  "version": 1,
  "variables": [
    { "id": "v-count", "name": "count", "type": "int", "initializer": { "kind": "value", "value": 0 } }
  ]
}"#;
        let signals_content = r#"{
  "version": 1,
  "signals": [
    { "id": "sig-tick", "name": "tick", "outputs": [{ "name": "count", "type": "int" }] }
  ]
}"#;
        app.update(cx, |app, cx| {
            app.tabs[vars_index].body = TabBody::Text(TextState {
                content: vars_content.into(),
                saved_content: vars_content.into(),
                cursor: 0,
                scroll_line: 0,
            });
            app.save_tab("reference.vars").unwrap();
            app.tabs[signals_index].body = TabBody::Text(TextState {
                content: signals_content.into(),
                saved_content: signals_content.into(),
                cursor: 0,
                scroll_line: 0,
            });
            app.save_tab("reference.signals").unwrap();
            app.active_tab = Some(graph_index);
            cx.notify();
        });
        cx.run_until_parked();
        app.read_with(cx, |app, _| {
            let graph = app.active_graph().unwrap();
            assert!(graph.variables_loaded);
            assert_eq!(graph.variables.len(), 1);
            assert_eq!(graph.variables[0].name, "count");
            assert_eq!(graph.variables[0].data_type, "int");
            assert!(graph.signals_loaded);
            assert_eq!(graph.signals.len(), 1);
            assert_eq!(graph.signals[0].name, "tick");
            assert_eq!(graph.signals[0].id, "sig-tick");
            assert!(
                graph
                    .diagnostics
                    .iter()
                    .all(|diagnostic| !diagnostic.message.starts_with("flow.vars:")
                        && !diagnostic.message.starts_with("flow.signals:"))
            );
        });

        // Invalid sidecar edits surface diagnostics on save.
        let bad_vars = "{ not json";
        app.update(cx, |app, cx| {
            app.tabs[vars_index].body = TabBody::Text(TextState {
                content: bad_vars.into(),
                saved_content: bad_vars.into(),
                cursor: 0,
                scroll_line: 0,
            });
            app.save_tab("reference.vars").unwrap();
            app.active_tab = Some(graph_index);
            cx.notify();
        });
        app.read_with(cx, |app, _| {
            let graph = app.active_graph().unwrap();
            assert!(graph.variables_loaded);
            assert!(graph.variables.is_empty());
            assert!(
                graph
                    .diagnostics
                    .iter()
                    .any(|diagnostic| diagnostic.message.starts_with("flow.vars:"))
            );
        });

        let _ = std::fs::remove_dir_all(&temp_root);
    }
    fn canvas_node_for_definition(
        definition: saber_core::model::NodeDefinition,
        kind: CanvasNodeKind,
    ) -> CanvasNode {
        CanvasNode {
            id: format!("node-{}", definition.name),
            title: definition.name.clone(),
            kind,
            definition: Some(definition),
            pins: Vec::new(),
            x: 0.0,
            y: 0.0,
            width: 260.0,
            height: 96.0,
            literal_value: None,
            event_name: None,
            signal_id: None,
            event_mode: None,
            expose_reference: None,
            callable_frozen: None,
            variable_name: None,
        }
    }

    #[test]
    fn agent_defaults_cover_script_graph_and_prompt_paths() {
        let project = scan_project_model(&fixture_root()).unwrap();
        let increment = project
            .nodes
            .iter()
            .find(|node| node.name == "increment")
            .cloned()
            .expect("fixture increment node");
        let script_node = canvas_node_for_definition(increment, CanvasNodeKind::Script);
        let (title, editable, protected) =
            agent_defaults_for_graph("reference.excalidraw", Some(&script_node));
        assert_eq!(title, "Saber · edit node increment");
        assert_eq!(editable, vec!["scripts/math.py", ".tests"]);
        assert_eq!(protected, vec![".saber"]);

        let mut graph_def = project
            .nodes
            .iter()
            .find(|node| node.name == "increment")
            .cloned()
            .unwrap();
        graph_def.name = "subgraph".into();
        graph_def.kind = saber_core::model::NodeKind::Graph;
        graph_def.script = None;
        graph_def.graph = Some("branch.excalidraw".into());
        let graph_node = canvas_node_for_definition(graph_def, CanvasNodeKind::Graph);
        let (title, editable, protected) =
            agent_defaults_for_graph("reference.excalidraw", Some(&graph_node));
        assert_eq!(title, "Saber · edit graph subgraph");
        assert_eq!(editable, vec!["branch.excalidraw"]);
        assert_eq!(protected, vec![".saber"]);

        let (title, editable, protected) = agent_defaults_for_graph("reference.excalidraw", None);
        assert_eq!(title, "Saber · edit graph reference.excalidraw");
        assert_eq!(editable, vec!["reference.excalidraw"]);
        assert!(protected.is_empty());

        assert_eq!(
            split_agent_paths(" scripts/a.py, .tests ,, scripts/a.py "),
            vec!["scripts/a.py", ".tests"]
        );
        let prompt = compose_agent_session_prompt(
            "/tmp/project",
            "Saber · edit node increment",
            &["scripts/a.py".into(), ".tests".into()],
            &[".saber".into()],
            "add a new output",
            true,
        );
        assert!(prompt.contains("Project root: /tmp/project"));
        assert!(prompt.contains("- scripts/a.py"));
        assert!(prompt.contains("- .saber"));
        assert!(prompt.contains("add a new output"));
        assert!(prompt.contains("completely autonomously"));
    }

    #[gpui::test]
    async fn settings_modal_edits_saves_and_clears_opencode_connection(cx: &mut TestAppContext) {
        let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
        focus_app(&app, cx);
        app.update(cx, |app, _cx| {
            app.reset_settings_fields_from_config();
            app.modal = Some(Modal::Settings);
            app.settings_focus = SettingsField::ServerUrl;
        });
        cx.simulate_input("http://localhost:4096");
        cx.simulate_keystrokes("enter");
        app.read_with(cx, |app, _| {
            let connection = app.config.opencode_connection();
            assert_eq!(connection.executable.as_deref(), Some("opencode"));
            assert_eq!(
                connection.server_url.as_deref(),
                Some("http://localhost:4096")
            );
            assert!(matches!(app.modal, Some(Modal::Settings)));
            assert_eq!(app.settings_status.as_ref().map(|(ok, _)| *ok), Some(true));
        });

        app.update(cx, |app, cx| {
            app.settings_executable = TextField::new("  /tmp/fake-opencode  ");
            app.settings_server_url = TextField::new(" https://example.test/api ");
            app.settings_password = TextField::new("secret");
            app.save_opencode_settings(cx);
            let connection = app.config.opencode_connection();
            assert_eq!(connection.executable.as_deref(), Some("/tmp/fake-opencode"));
            assert_eq!(
                connection.server_url.as_deref(),
                Some("https://example.test/api")
            );
            assert_eq!(connection.password.as_deref(), Some("secret"));
            assert_eq!(app.settings_executable.value, "/tmp/fake-opencode");
        });

        app.update(cx, |app, cx| {
            app.clear_opencode_settings(cx);
            assert!(app.config.opencode.is_none());
            assert_eq!(app.settings_executable.value, "opencode");
            assert_eq!(app.settings_server_url.value, "");
            assert_eq!(app.settings_password.value, "");
        });
    }

    #[gpui::test]
    async fn agent_modal_uses_selected_node_defaults_and_validates_prompt(cx: &mut TestAppContext) {
        let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
        focus_app(&app, cx);
        cx.update(|window, cx| {
            app.update(cx, |app, cx| {
                if let Some(graph) = app.active_graph_mut() {
                    graph.selected_node = Some("node-increment".into());
                    graph.selected_nodes = vec!["node-increment".into()];
                }
                app.open_agent_modal(window, cx);
            });
        });
        app.read_with(cx, |app, _| match &app.modal {
            Some(Modal::AgentSession {
                title,
                prompt,
                editable_paths,
                protected_paths,
                focus,
                autonomous,
                error,
                ..
            }) => {
                assert_eq!(title.value, "Saber · edit node increment");
                assert_eq!(prompt.value, "");
                assert_eq!(editable_paths.value, "scripts/math.py, .tests");
                assert_eq!(protected_paths.value, ".saber");
                assert_eq!(*focus, AgentField::Prompt);
                assert!(!*autonomous);
                assert!(error.is_none());
            }
            _ => panic!("agent modal should be open"),
        });

        // Submitting without a prompt keeps the modal open with an error.
        cx.simulate_keystrokes("enter");
        app.read_with(cx, |app, _| match &app.modal {
            Some(Modal::AgentSession { error, prompt, .. }) => {
                assert_eq!(error.as_deref(), Some("Agent prompt is required"));
                assert_eq!(prompt.value, "");
            }
            _ => panic!("agent modal should remain open after validation error"),
        });
    }
}
