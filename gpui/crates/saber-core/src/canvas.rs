//! Canvas graph model and pure geometry helpers.
//!
//! These types mirror the Svelte IDE's `src/lib/canvas/types.ts` and layout
//! constants so graphs remain compatible with the Tauri app.

use crate::catalog::normalize_error_pin_type;
use crate::model::{NodeDefinition, NodeKind, Severity};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const NODE_WIDTH: f32 = 260.0;
pub const HEADER_HEIGHT: f32 = 38.0;
pub const ROW_HEIGHT: f32 = 28.0;
pub const BOTTOM_PADDING: f32 = 10.0;
pub const MIN_NODE_HEIGHT: f32 = 96.0;
pub const PIN_SIZE: f32 = 20.0;
pub const PIN_INSET: f32 = 16.0;
pub const MIN_VARIABLE_EXEC_PINS: usize = 2;
pub const MAX_VARIABLE_EXEC_PINS: usize = 16;
/// World-space spacing of the canvas dot/line grid. Nodes snap to this grid.
pub const GRID_SIZE: f32 = 36.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PinKind {
    Exec,
    Data,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PinSide {
    Input,
    Output,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CanvasNodeKind {
    Script,
    Graph,
    Builtin,
    Unresolved,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasPin {
    pub id: String,
    pub kind: PinKind,
    pub side: PinSide,
    pub label: Option<String>,
    #[serde(rename = "type")]
    pub data_type: Option<String>,
    pub is_error: bool,
    pub ordinal: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EventMode {
    Sequence,
    Parallel,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasNode {
    pub id: String,
    pub title: String,
    pub kind: CanvasNodeKind,
    /// Project definition this canvas node was resolved against. Not persisted
    /// in Excalidraw; rebuilt by the importer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition: Option<NodeDefinition>,
    pub pins: Vec<CanvasPin>,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub literal_value: Option<String>,
    #[serde(default)]
    pub event_name: Option<String>,
    #[serde(default)]
    pub signal_id: Option<String>,
    #[serde(default)]
    pub event_mode: Option<EventMode>,
    #[serde(default)]
    pub expose_reference: Option<bool>,
    #[serde(default)]
    pub callable_frozen: Option<bool>,
    #[serde(default)]
    pub variable_name: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WirePoint {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WireStyle {
    Straight,
    #[default]
    Curved,
    Orthogonal,
}

impl WireStyle {
    pub fn label(self) -> &'static str {
        match self {
            WireStyle::Straight => "straight",
            WireStyle::Curved => "curved",
            WireStyle::Orthogonal => "orthogonal",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasWire {
    pub id: String,
    pub source_node_id: String,
    pub source_pin_id: String,
    pub target_node_id: String,
    pub target_pin_id: String,
    pub kind: PinKind,
    pub is_error: bool,
    pub data_type: Option<String>,
    #[serde(default)]
    pub waypoints: Vec<WirePoint>,
    #[serde(default)]
    pub style: WireStyle,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasComment {
    pub id: String,
    pub kind: String,
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    #[serde(default)]
    pub stroke_color: Option<String>,
    #[serde(default)]
    pub background_color: Option<String>,
    #[serde(default)]
    pub stick_to_nodes: bool,
}

/// Optional structured attribution `{ side, node, pin? }` from compiler or
/// runtime error records. Mirrors the frozen runtime/wire blame shape, but
/// tolerant of partial/legacy objects.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasBlame {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin: Option<String>,
}

impl CanvasBlame {
    /// Parse a blame object tolerantly (`side`, `node`/`nodeId`/`nodeName`,
    /// `pin`/`pinId`/`pinName`). Returns `None` when no field is present.
    pub fn from_value(value: &Value) -> Option<Self> {
        let obj = value.as_object()?;
        let string = |keys: &[&str]| {
            keys.iter().find_map(|key| {
                obj.get(*key)
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|text| !text.is_empty())
                    .map(str::to_string)
            })
        };
        let side = string(&["side", "blameSide"]);
        let node = string(&["node", "nodeId", "node_id", "nodeName", "node_name"]);
        let pin = string(&["pin", "pinId", "pin_id", "pinName", "pin_name"]);
        if side.is_none() && node.is_none() && pin.is_none() {
            return None;
        }
        Some(Self { side, node, pin })
    }
}

/// Additive structured error data carried by diagnostics when the compiler or
/// runtime report provides it (category/code taxonomy, blame, details, trace).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StructuredDiagnostic {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blame: Option<CanvasBlame>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trace: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stack: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasDiagnostic {
    pub code: String,
    pub message: String,
    pub severity: Severity,
    pub element_id: Option<String>,
    /// Structured error metadata when present in the source report.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structured: Option<StructuredDiagnostic>,
}

impl CanvasDiagnostic {
    pub fn category(&self) -> Option<&str> {
        self.structured
            .as_ref()
            .and_then(|structured| structured.category.as_deref())
    }

    pub fn blame(&self) -> Option<&CanvasBlame> {
        self.structured
            .as_ref()
            .and_then(|structured| structured.blame.as_ref())
    }

    pub fn details(&self) -> Option<&Value> {
        self.structured
            .as_ref()
            .and_then(|structured| structured.details.as_ref())
    }

    pub fn trace(&self) -> Option<&str> {
        self.structured
            .as_ref()
            .and_then(|structured| structured.trace.as_deref().or(structured.stack.as_deref()))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasGraph {
    pub nodes: Vec<CanvasNode>,
    pub wires: Vec<CanvasWire>,
    #[serde(default)]
    pub comments: Vec<CanvasComment>,
}

impl CanvasGraph {
    pub fn node(&self, id: &str) -> Option<&CanvasNode> {
        self.nodes.iter().find(|node| node.id == id)
    }

    pub fn node_mut(&mut self, id: &str) -> Option<&mut CanvasNode> {
        self.nodes.iter_mut().find(|node| node.id == id)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NodeLayout {
    pub left: Vec<CanvasPin>,
    pub right: Vec<CanvasPin>,
    pub width: f32,
    pub height: f32,
}

pub fn sort_side_pins(pins: &[CanvasPin], side: PinSide) -> Vec<CanvasPin> {
    let mut side_pins: Vec<CanvasPin> = pins
        .iter()
        .filter(|pin| pin.side == side)
        .cloned()
        .collect();
    side_pins.sort_by_key(|pin| {
        let kind_rank = match pin.kind {
            PinKind::Exec => 0,
            PinKind::Data => 1,
        };
        (kind_rank, pin.ordinal)
    });
    side_pins
}

/// Match `layoutPins` in `src/lib/canvas/layout.ts`.
pub fn layout_pins(pins: &[CanvasPin]) -> NodeLayout {
    let left = sort_side_pins(pins, PinSide::Input);
    let right = sort_side_pins(pins, PinSide::Output);
    let rows = left.len().max(right.len());
    let height = MIN_NODE_HEIGHT.max(HEADER_HEIGHT + rows as f32 * ROW_HEIGHT + BOTTOM_PADDING);
    NodeLayout {
        left,
        right,
        width: NODE_WIDTH,
        height,
    }
}

pub fn dynamic_exec_side_for_builtin(title: &str) -> Option<PinSide> {
    match title {
        "fork" | "sequence" => Some(PinSide::Output),
        "join" => Some(PinSide::Input),
        _ => None,
    }
}

pub fn measure_node(pins: &[CanvasPin]) -> (f32, f32) {
    let layout = layout_pins(pins);
    (layout.width, layout.height)
}

/// Expected pin slots for a catalog/builtin definition, mirroring
/// `expectedPinsForDefinition` in `src/lib/canvas/layout.ts`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExpectedPin {
    pub kind: PinKind,
    pub side: PinSide,
    pub ordinal: usize,
    pub label: Option<String>,
    pub data_type: Option<String>,
    pub is_error: bool,
}

pub fn expected_pins_for_definition(definition: &NodeDefinition) -> Vec<ExpectedPin> {
    let mut expected = Vec::new();
    for ordinal in 0..definition.exec.exec_in {
        expected.push(ExpectedPin {
            kind: PinKind::Exec,
            side: PinSide::Input,
            ordinal,
            label: None,
            data_type: None,
            is_error: false,
        });
    }
    for ordinal in 0..definition.exec.exec_out {
        expected.push(ExpectedPin {
            kind: PinKind::Exec,
            side: PinSide::Output,
            ordinal,
            label: None,
            data_type: None,
            is_error: false,
        });
    }
    if let Some(error) = &definition.error {
        expected.push(ExpectedPin {
            kind: PinKind::Exec,
            side: PinSide::Output,
            ordinal: definition.exec.exec_out,
            label: None,
            data_type: None,
            is_error: true,
        });
        for (ordinal, spec) in definition.inputs.iter().enumerate() {
            expected.push(ExpectedPin {
                kind: PinKind::Data,
                side: PinSide::Input,
                ordinal,
                label: Some(spec.name.clone()),
                data_type: Some(spec.data_type.clone()),
                is_error: false,
            });
        }
        for (ordinal, spec) in definition.outputs.iter().enumerate() {
            expected.push(ExpectedPin {
                kind: PinKind::Data,
                side: PinSide::Output,
                ordinal,
                label: Some(spec.name.clone()),
                data_type: Some(spec.data_type.clone()),
                is_error: false,
            });
        }
        expected.push(ExpectedPin {
            kind: PinKind::Data,
            side: PinSide::Output,
            ordinal: definition.outputs.len(),
            label: Some(error.name.clone()),
            data_type: Some(
                normalize_error_pin_type(&error.data_type).unwrap_or_else(|_| "Error".to_string()),
            ),
            is_error: true,
        });
        return expected;
    }
    for (ordinal, spec) in definition.inputs.iter().enumerate() {
        expected.push(ExpectedPin {
            kind: PinKind::Data,
            side: PinSide::Input,
            ordinal,
            label: Some(spec.name.clone()),
            data_type: Some(spec.data_type.clone()),
            is_error: false,
        });
    }
    for (ordinal, spec) in definition.outputs.iter().enumerate() {
        expected.push(ExpectedPin {
            kind: PinKind::Data,
            side: PinSide::Output,
            ordinal,
            label: Some(spec.name.clone()),
            data_type: Some(spec.data_type.clone()),
            is_error: false,
        });
    }
    expected
}

pub fn create_pins_for_definition(
    definition: &NodeDefinition,
    mut make_id: impl FnMut(&str) -> String,
) -> Vec<CanvasPin> {
    expected_pins_for_definition(definition)
        .into_iter()
        .map(|pin| CanvasPin {
            id: make_id("pin"),
            kind: pin.kind,
            side: pin.side,
            label: pin.label,
            data_type: pin.data_type,
            is_error: pin.is_error,
            ordinal: pin.ordinal,
        })
        .collect()
}

pub fn create_node_from_definition(
    definition: &NodeDefinition,
    x: f32,
    y: f32,
    mut make_id: impl FnMut(&str) -> String,
) -> CanvasNode {
    let pins = create_pins_for_definition(definition, &mut make_id);
    let (width, height) = measure_node(&pins);
    let kind = match definition.kind {
        NodeKind::Script => CanvasNodeKind::Script,
        NodeKind::Graph => CanvasNodeKind::Graph,
        NodeKind::Primitive | NodeKind::Builtin => CanvasNodeKind::Builtin,
    };
    let is_event = definition.name == "emit" || definition.name == "listen";
    CanvasNode {
        id: make_id("node"),
        title: definition.name.clone(),
        kind,
        definition: Some(definition.clone()),
        pins,
        x,
        y,
        width,
        height,
        literal_value: (definition.name == "literal").then(String::new),
        event_name: is_event.then(String::new),
        signal_id: None,
        event_mode: (definition.name == "emit").then_some(EventMode::Sequence),
        expose_reference: None,
        callable_frozen: None,
        variable_name: None,
    }
}

pub fn create_node_at(
    definition: &NodeDefinition,
    center_x: f32,
    center_y: f32,
    make_id: impl FnMut(&str) -> String,
) -> CanvasNode {
    let expected = expected_pins_for_definition(definition);
    let layout_height = layout_pins(
        &expected
            .iter()
            .enumerate()
            .map(|(index, pin)| CanvasPin {
                id: format!("layout-{index}"),
                kind: pin.kind,
                side: pin.side,
                label: pin.label.clone(),
                data_type: pin.data_type.clone(),
                is_error: pin.is_error,
                ordinal: pin.ordinal,
            })
            .collect::<Vec<_>>(),
    )
    .height;
    create_node_from_definition(
        definition,
        center_x - NODE_WIDTH / 2.0,
        center_y - layout_height / 2.0,
        make_id,
    )
}

pub fn row_y(index: usize) -> f32 {
    HEADER_HEIGHT + index as f32 * ROW_HEIGHT + ROW_HEIGHT / 2.0
}

/// Pin position relative to the node's top-left corner.
pub fn pin_relative_position(node: &CanvasNode, pin_id: &str) -> Option<Vec2> {
    let layout = layout_pins(&node.pins);
    if let Some(index) = layout.left.iter().position(|pin| pin.id == pin_id) {
        return Some(Vec2::new(PIN_INSET, row_y(index)));
    }
    if let Some(index) = layout.right.iter().position(|pin| pin.id == pin_id) {
        return Some(Vec2::new(node.width - PIN_INSET, row_y(index)));
    }
    None
}

/// Pin position in graph/world coordinates.
pub fn pin_absolute_position(node: &CanvasNode, pin_id: &str) -> Option<Vec2> {
    let relative = pin_relative_position(node, pin_id)?;
    Some(Vec2::new(node.x + relative.x, node.y + relative.y))
}

pub fn node_center(node: &CanvasNode) -> Vec2 {
    Vec2::new(node.x + node.width / 2.0, node.y + node.height / 2.0)
}

pub fn pin_absolute_in_graph(graph: &CanvasGraph, node_id: &str, pin_id: &str) -> Option<Vec2> {
    let node = graph.node(node_id)?;
    pin_absolute_position(node, pin_id)
}

/// Viewport transform between world/graph coordinates and canvas-local screen
/// coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub pan: Vec2,
    pub zoom: f32,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            pan: Vec2::default(),
            zoom: 1.0,
        }
    }
}

impl Viewport {
    pub const MIN_ZOOM: f32 = 0.25;
    pub const MAX_ZOOM: f32 = 2.5;

    pub fn world_to_screen(&self, point: Vec2) -> Vec2 {
        Vec2::new(
            point.x * self.zoom + self.pan.x,
            point.y * self.zoom + self.pan.y,
        )
    }

    pub fn screen_to_world(&self, point: Vec2) -> Vec2 {
        Vec2::new(
            (point.x - self.pan.x) / self.zoom,
            (point.y - self.pan.y) / self.zoom,
        )
    }

    pub fn pan_by(&mut self, delta: Vec2) {
        self.pan.x += delta.x;
        self.pan.y += delta.y;
    }

    /// Zoom while keeping the world point under `screen_anchor` fixed.
    pub fn zoom_at(&mut self, screen_anchor: Vec2, factor: f32) {
        let world_anchor = self.screen_to_world(screen_anchor);
        self.zoom = (self.zoom * factor).clamp(Self::MIN_ZOOM, Self::MAX_ZOOM);
        self.pan = Vec2::new(
            screen_anchor.x - world_anchor.x * self.zoom,
            screen_anchor.y - world_anchor.y * self.zoom,
        );
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CubicSegment {
    pub start: Vec2,
    pub c1: Vec2,
    pub c2: Vec2,
    pub end: Vec2,
}

/// Smooth cubic segments through a wire's waypoints, matching the Catmull-Rom
/// style tangents used by `smoothPathThrough` in `edgePath.ts`.
/// Snap a single world coordinate to the nearest multiple of `grid`.
pub fn snap_to_grid(value: f32, grid: f32) -> f32 {
    if grid <= 0.0 {
        return value;
    }
    (value / grid).round() * grid
}

/// Snap a world point to the canvas grid (`GRID_SIZE`).
pub fn snap_point_to_grid(point: Vec2) -> Vec2 {
    Vec2::new(
        snap_to_grid(point.x, GRID_SIZE),
        snap_to_grid(point.y, GRID_SIZE),
    )
}

pub fn cubic_segments_through(points: &[Vec2]) -> Vec<CubicSegment> {
    if points.len() < 2 {
        return Vec::new();
    }
    let mut segments = Vec::with_capacity(points.len() - 1);
    for index in 0..points.len() - 1 {
        let p0 = points[index.saturating_sub(1)];
        let p1 = points[index];
        let p2 = points[index + 1];
        let p3 = points.get(index + 2).copied().unwrap_or(p2);
        let c1 = Vec2::new(p1.x + (p2.x - p0.x) / 6.0, p1.y + (p2.y - p0.y) / 6.0);
        let c2 = Vec2::new(p2.x - (p3.x - p1.x) / 6.0, p2.y - (p3.y - p1.y) / 6.0);
        segments.push(CubicSegment {
            start: p1,
            c1,
            c2,
            end: p2,
        });
    }
    segments
}

/// Anchor points for a wire: source pin, user waypoints, target pin.
/// Returns an empty vector when either endpoint pin is missing.
pub fn wire_anchor_points(graph: &CanvasGraph, wire: &CanvasWire) -> Vec<Vec2> {
    let source = pin_absolute_in_graph(graph, &wire.source_node_id, &wire.source_pin_id);
    let target = pin_absolute_in_graph(graph, &wire.target_node_id, &wire.target_pin_id);
    let (Some(source), Some(target)) = (source, target) else {
        return Vec::new();
    };
    let mut points = Vec::with_capacity(wire.waypoints.len() + 2);
    points.push(source);
    points.extend(
        wire.waypoints
            .iter()
            .map(|point| Vec2::new(point.x, point.y)),
    );
    points.push(target);
    points
}

/// Cubic segments for a curved wire in graph/world coordinates.
pub fn wire_segments(graph: &CanvasGraph, wire: &CanvasWire) -> Vec<CubicSegment> {
    let points = wire_anchor_points(graph, wire);
    if points.is_empty() {
        return Vec::new();
    }
    cubic_segments_through(&points)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pin(id: &str, kind: PinKind, side: PinSide, ordinal: usize) -> CanvasPin {
        CanvasPin {
            id: id.into(),
            kind,
            side,
            label: Some(id.into()),
            data_type: Some("int".into()),
            is_error: false,
            ordinal,
        }
    }

    #[test]
    fn layout_sorts_exec_before_data_and_sizes_rows() {
        let pins = vec![
            pin("x", PinKind::Data, PinSide::Input, 0),
            pin("exec-in", PinKind::Exec, PinSide::Input, 0),
            pin("exec-out", PinKind::Exec, PinSide::Output, 0),
        ];
        let layout = layout_pins(&pins);
        assert_eq!(layout.left[0].id, "exec-in");
        assert_eq!(layout.left[1].id, "x");
        assert_eq!(
            layout.height,
            HEADER_HEIGHT + 2.0 * ROW_HEIGHT + BOTTOM_PADDING
        );
    }

    #[test]
    fn pin_position_uses_header_and_row_height() {
        let node = CanvasNode {
            id: "n".into(),
            title: "node".into(),
            kind: CanvasNodeKind::Builtin,
            definition: None,
            pins: vec![
                pin("exec-in", PinKind::Exec, PinSide::Input, 0),
                pin("exec-out", PinKind::Exec, PinSide::Output, 0),
            ],
            x: 100.0,
            y: 50.0,
            width: NODE_WIDTH,
            height: MIN_NODE_HEIGHT,
            literal_value: None,
            event_name: None,
            signal_id: None,
            event_mode: None,
            expose_reference: None,
            callable_frozen: None,
            variable_name: None,
        };
        assert_eq!(
            pin_absolute_position(&node, "exec-in"),
            Some(Vec2::new(116.0, 50.0 + 38.0 + 14.0))
        );
        assert_eq!(
            pin_absolute_position(&node, "exec-out"),
            Some(Vec2::new(100.0 + NODE_WIDTH - 16.0, 102.0))
        );
    }

    #[test]
    fn creates_nodes_and_pins_from_definition() {
        let mut definition = crate::model::NodeDefinition::builtin("custom", 1, 1)
            .with_inputs(&[("x", "int")])
            .with_outputs(&[("result", "int")]);
        definition.error = Some(crate::model::PinSpec::new("error", "string"));
        let expected = expected_pins_for_definition(&definition);
        assert_eq!(expected.len(), 6);
        assert_eq!(expected[0].kind, PinKind::Exec);
        assert_eq!(expected[0].side, PinSide::Input);
        assert!(expected[2].is_error);
        assert_eq!(expected[3].label.as_deref(), Some("x"));
        // Legacy "string" error pins normalize to the structured Error type.
        assert_eq!(expected[5].data_type.as_deref(), Some("Error"));
        assert!(expected[5].is_error);

        let mut counter = 0usize;
        let node = create_node_at(&definition, 100.0, 80.0, |prefix| {
            counter += 1;
            format!("{prefix}-{counter}")
        });
        assert_eq!(node.id, "node-7");
        assert_eq!(node.pins.len(), 6);
        assert!(node.pins.iter().all(|pin| pin.id.starts_with("pin-")));
        let (width, height) = measure_node(&node.pins);
        assert_eq!(node.width, width);
        assert_eq!(node.height, height);
        assert_eq!(node.x, 100.0 - width / 2.0);
        assert_eq!(node.y, 80.0 - height / 2.0);

        let literal = crate::catalog::builtin_nodes()
            .into_iter()
            .find(|node| node.name == "literal")
            .unwrap();
        let literal_node =
            create_node_from_definition(&literal, 10.0, 20.0, |prefix| format!("{prefix}-x"));
        assert_eq!(literal_node.literal_value.as_deref(), Some(""));
    }

    #[test]
    fn zoom_keeps_anchor_world_point_fixed() {
        let mut viewport = Viewport {
            pan: Vec2::new(40.0, -20.0),
            zoom: 1.0,
        };
        let anchor = Vec2::new(300.0, 200.0);
        let before = viewport.screen_to_world(anchor);
        viewport.zoom_at(anchor, 1.5);
        let after = viewport.world_to_screen(before);
        assert!((after.x - anchor.x).abs() < 0.001);
        assert!((after.y - anchor.y).abs() < 0.001);
        assert!((viewport.zoom - 1.5).abs() < f32::EPSILON);
    }

    #[test]
    fn snaps_coordinates_and_points_to_grid() {
        assert_eq!(snap_to_grid(0.0, GRID_SIZE), 0.0);
        assert_eq!(snap_to_grid(17.9, GRID_SIZE), 0.0);
        assert_eq!(snap_to_grid(18.1, GRID_SIZE), 36.0);
        assert_eq!(snap_to_grid(-19.0, GRID_SIZE), -36.0);
        let snapped = snap_point_to_grid(Vec2::new(70.0, 100.0));
        assert_eq!(snapped, Vec2::new(72.0, 108.0));
    }

    #[test]
    fn cubic_path_passes_through_endpoints() {
        let segments = cubic_segments_through(&[
            Vec2::new(0.0, 0.0),
            Vec2::new(100.0, 50.0),
            Vec2::new(200.0, 0.0),
        ]);
        assert_eq!(segments.len(), 2);
        assert_eq!(segments[0].start, Vec2::new(0.0, 0.0));
        assert_eq!(segments[1].end, Vec2::new(200.0, 0.0));
    }
}
