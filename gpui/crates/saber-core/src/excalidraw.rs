//! Excalidraw scene parsing and canvas graph import, mirrored from
//! `src/lib/canvas/excalidraw.ts`.
//!
//! Serialization and the remaining orthogonal-routing helper are ported in the
//! next pass; import produces the same `CanvasGraph` shape and diagnostics for
//! the project fixtures.

use crate::canvas::{
    CanvasComment, CanvasDiagnostic, CanvasGraph, CanvasNode, CanvasNodeKind, CanvasPin,
    CanvasWire, EventMode, MIN_VARIABLE_EXEC_PINS, PIN_SIZE, PinKind, PinSide, Vec2, WirePoint,
    WireStyle, layout_pins, measure_node, pin_relative_position, sort_side_pins,
};
use crate::comments::{
    STICKY_AREA_GROUP_ID, comment_background_color, comment_has_default_background,
    comment_has_default_stroke, comment_stroke_color,
};
use crate::edge_path::orthogonal_route;
use crate::literals::infer_literal_type;
use crate::model::{
    GraphSignalDef, GraphVariableDef, NodeDefinition, NodeKind, PinSpec, ProjectModel, Severity,
};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicI64, Ordering};

const AXIS_TOLERANCE: f32 = 1.0;
const EPSILON: f32 = 1e-9;
const CONFIG_TEXT_PREFIX: &str = "@saber-config:";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeType {
    Rectangle,
    Diamond,
    Ellipse,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    fn center(&self) -> Point {
        Point {
            x: self.x + self.width / 2.0,
            y: self.y + self.height / 2.0,
        }
    }

    fn contains(&self, point: Point) -> bool {
        point.x >= self.x
            && point.x <= self.x + self.width
            && point.y >= self.y
            && point.y <= self.y + self.height
    }

    fn contains_rect(&self, inner: &Rect) -> bool {
        inner.x >= self.x
            && inner.y >= self.y
            && inner.x + inner.width <= self.x + self.width
            && inner.y + inner.height <= self.y + self.height
    }

    fn distance_to(&self, point: Point) -> f32 {
        let dx = (self.x - point.x)
            .max(0.0)
            .max(point.x - (self.x + self.width));
        let dy = (self.y - point.y)
            .max(0.0)
            .max(point.y - (self.y + self.height));
        (dx * dx + dy * dy).sqrt()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BoundElement {
    pub r#type: String,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SceneShape {
    pub id: String,
    pub shape_type: ShapeType,
    pub rect: Rect,
    pub angle: f32,
    pub bound_elements: Vec<BoundElement>,
    pub stroke_color: Option<String>,
    pub background_color: Option<String>,
    pub group_ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SceneArrow {
    pub id: String,
    pub start: Point,
    pub end: Point,
    pub waypoints: Vec<Point>,
    pub wire_style: WireStyle,
    pub has_fixed_segments: bool,
    pub start_binding_id: Option<String>,
    pub end_binding_id: Option<String>,
    pub angle: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SceneText {
    pub id: String,
    pub rect: Rect,
    pub text: String,
    pub container_id: Option<String>,
    pub angle: f32,
    pub stroke_color: Option<String>,
    pub background_color: Option<String>,
    pub group_ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SceneElement {
    Shape(SceneShape),
    Arrow(SceneArrow),
    Text(SceneText),
}

fn add_diag(
    diagnostics: &mut Vec<CanvasDiagnostic>,
    severity: Severity,
    code: &str,
    message: String,
    element_id: Option<String>,
) {
    diagnostics.push(CanvasDiagnostic {
        code: code.into(),
        message,
        severity,
        element_id,
        structured: None,
    });
}

fn as_number(value: Option<&Value>) -> Option<f32> {
    value
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
        .map(|v| v as f32)
}

fn as_string(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

fn parse_binding(value: Option<&Value>) -> Result<Option<String>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    if value.is_null() {
        return Ok(None);
    }
    let Some(obj) = value.as_object() else {
        return Err("binding must be an object or null".into());
    };
    let id = as_string(obj.get("elementId"))
        .ok_or_else(|| "binding.elementId must be a non-empty string".to_string())?;
    Ok(Some(id))
}

fn parse_bound_elements(value: Option<&Value>) -> Result<Vec<BoundElement>, String> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    if value.is_null() {
        return Ok(Vec::new());
    }
    let Some(items) = value.as_array() else {
        return Err("boundElements must be an array or null".into());
    };
    let mut result = Vec::with_capacity(items.len());
    for item in items {
        let Some(obj) = item.as_object() else {
            return Err("boundElements entry must be an object".into());
        };
        let r#type = as_string(obj.get("type"))
            .ok_or_else(|| "boundElements entries need type and id strings".to_string())?;
        let id = as_string(obj.get("id"))
            .ok_or_else(|| "boundElements entries need type and id strings".to_string())?;
        result.push(BoundElement { r#type, id });
    }
    Ok(result)
}

fn parse_string_array(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str())
                .filter(|text| !text.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn parse_wire_style(obj: &Map<String, Value>, elbowed: bool) -> WireStyle {
    if let Some(raw) = obj
        .get("customData")
        .and_then(|data| data.get("saberWireStyle"))
        .and_then(Value::as_str)
    {
        match raw {
            "straight" => return WireStyle::Straight,
            "curved" => return WireStyle::Curved,
            "orthogonal" => return WireStyle::Orthogonal,
            _ => {}
        }
    }
    if elbowed {
        WireStyle::Orthogonal
    } else {
        WireStyle::Curved
    }
}

pub fn parse_excalidraw_scene(data: &Value) -> Result<Vec<SceneElement>, String> {
    let Some(doc) = data.as_object() else {
        return Err("scene must be a JSON object".into());
    };
    if doc.get("type").and_then(Value::as_str) != Some("excalidraw") {
        return Err("scene.type must be 'excalidraw'".into());
    }
    let Some(raw_elements) = doc.get("elements").and_then(Value::as_array) else {
        return Err("scene.elements must be an array".into());
    };
    let mut elements = Vec::new();
    let mut seen = HashSet::new();
    for (index, raw) in raw_elements.iter().enumerate() {
        let Some(obj) = raw.as_object() else {
            return Err(format!("elements[{index}] must be an object"));
        };
        let id = as_string(obj.get("id"))
            .ok_or_else(|| format!("elements[{index}].id must be a non-empty string"))?;
        let element_type = as_string(obj.get("type"))
            .ok_or_else(|| format!("elements[{index}].type must be a non-empty string"))?;
        if obj.get("isDeleted").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        if !seen.insert(id.clone()) {
            return Err(format!("duplicate element id '{id}'"));
        }
        match element_type.as_str() {
            "rectangle" | "diamond" | "ellipse" => {
                let x = as_number(obj.get("x"));
                let y = as_number(obj.get("y"));
                let width = as_number(obj.get("width"));
                let height = as_number(obj.get("height"));
                let (Some(x), Some(y), Some(width), Some(height)) = (x, y, width, height) else {
                    return Err(format!("element '{id}' has invalid dimensions"));
                };
                if width <= 0.0 || height <= 0.0 {
                    return Err(format!("element '{id}' has invalid dimensions"));
                }
                let shape_type = match element_type.as_str() {
                    "rectangle" => ShapeType::Rectangle,
                    "diamond" => ShapeType::Diamond,
                    _ => ShapeType::Ellipse,
                };
                elements.push(SceneElement::Shape(SceneShape {
                    id,
                    shape_type,
                    rect: Rect {
                        x,
                        y,
                        width,
                        height,
                    },
                    angle: as_number(obj.get("angle")).unwrap_or(0.0),
                    bound_elements: parse_bound_elements(obj.get("boundElements"))?,
                    stroke_color: as_string(obj.get("strokeColor")),
                    background_color: as_string(obj.get("backgroundColor")),
                    group_ids: parse_string_array(obj.get("groupIds")),
                }));
            }
            "arrow" => {
                let x = as_number(obj.get("x"))
                    .ok_or_else(|| format!("arrow '{id}' has invalid position"))?;
                let y = as_number(obj.get("y"))
                    .ok_or_else(|| format!("arrow '{id}' has invalid position"))?;
                let Some(points) = obj.get("points").and_then(Value::as_array) else {
                    return Err(format!("arrow '{id}' needs at least two points"));
                };
                if points.len() < 2 {
                    return Err(format!("arrow '{id}' needs at least two points"));
                }
                let mut parsed_points = Vec::with_capacity(points.len());
                for (point_index, point) in points.iter().enumerate() {
                    let Some(pair) = point.as_array() else {
                        return Err(format!("arrow '{id}' point {point_index} must be a pair"));
                    };
                    if pair.len() != 2 {
                        return Err(format!("arrow '{id}' point {point_index} must be a pair"));
                    }
                    let px = as_number(pair.first())
                        .ok_or_else(|| format!("arrow '{id}' has non-numeric point"))?;
                    let py = as_number(pair.get(1))
                        .ok_or_else(|| format!("arrow '{id}' has non-numeric point"))?;
                    parsed_points.push(Point { x: px, y: py });
                }
                let first = parsed_points[0];
                let last = *parsed_points.last().expect("at least two points");
                let waypoints = parsed_points[1..parsed_points.len() - 1]
                    .iter()
                    .map(|point| Point {
                        x: x + point.x,
                        y: y + point.y,
                    })
                    .collect();
                let elbowed = obj.get("elbowed").and_then(Value::as_bool).unwrap_or(false);
                elements.push(SceneElement::Arrow(SceneArrow {
                    id: id.clone(),
                    start: Point {
                        x: x + first.x,
                        y: y + first.y,
                    },
                    end: Point {
                        x: x + last.x,
                        y: y + last.y,
                    },
                    waypoints,
                    wire_style: parse_wire_style(obj, elbowed),
                    has_fixed_segments: obj
                        .get("fixedSegments")
                        .and_then(Value::as_array)
                        .is_some_and(|segments| !segments.is_empty()),
                    start_binding_id: parse_binding(obj.get("startBinding"))
                        .map_err(|error| format!("arrow '{id}': {error}"))?,
                    end_binding_id: parse_binding(obj.get("endBinding"))
                        .map_err(|error| format!("arrow '{id}': {error}"))?,
                    angle: as_number(obj.get("angle")).unwrap_or(0.0),
                }));
            }
            "text" => {
                let x = as_number(obj.get("x"))
                    .ok_or_else(|| format!("text '{id}' has invalid fields"))?;
                let y = as_number(obj.get("y"))
                    .ok_or_else(|| format!("text '{id}' has invalid fields"))?;
                let width = as_number(obj.get("width")).unwrap_or(0.0);
                let height = as_number(obj.get("height")).unwrap_or(0.0);
                let text = obj
                    .get("text")
                    .and_then(Value::as_str)
                    .ok_or_else(|| format!("text '{id}' has invalid fields"))?
                    .to_string();
                let container_raw = obj.get("containerId");
                let container_id = match container_raw {
                    None | Some(Value::Null) => None,
                    Some(Value::String(value)) if !value.is_empty() => Some(value.clone()),
                    Some(_) => return Err(format!("text '{id}' has invalid containerId")),
                };
                elements.push(SceneElement::Text(SceneText {
                    id,
                    rect: Rect {
                        x,
                        y,
                        width,
                        height,
                    },
                    text,
                    container_id,
                    angle: as_number(obj.get("angle")).unwrap_or(0.0),
                    stroke_color: as_string(obj.get("strokeColor")),
                    background_color: as_string(obj.get("backgroundColor")),
                    group_ids: parse_string_array(obj.get("groupIds")),
                }));
            }
            _ => {}
        }
    }
    Ok(elements)
}

#[derive(Clone, Debug, PartialEq)]
struct SpatialPin {
    id: String,
    node_id: String,
    kind: PinKind,
    side: PinSide,
    center: Point,
    label: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
struct SpatialNode {
    id: String,
    title: String,
    rect: Rect,
    direction: (f32, f32),
    pins: Vec<SpatialPin>,
    config: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
struct SpatialWire {
    id: String,
    source_pin_id: String,
    target_pin_id: String,
    waypoints: Vec<Point>,
    style: WireStyle,
}

#[derive(Clone, Debug, PartialEq)]
struct SpatialGraph {
    nodes: Vec<SpatialNode>,
    wires: Vec<SpatialWire>,
}

fn classify_direction(start: Point, end: Point) -> Option<(f32, f32)> {
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    if dy.abs() <= AXIS_TOLERANCE && dx.abs() > AXIS_TOLERANCE {
        return Some((if dx > 0.0 { 1.0 } else { -1.0 }, 0.0));
    }
    if dx.abs() <= AXIS_TOLERANCE && dy.abs() > AXIS_TOLERANCE {
        return Some((0.0, if dy > 0.0 { 1.0 } else { -1.0 }));
    }
    None
}

fn add_comment_colors(
    comment: &mut CanvasComment,
    stroke_color: Option<&String>,
    background_color: Option<&String>,
) {
    if let Some(color) = stroke_color.filter(|color| *color != "transparent") {
        let mut candidate = comment.clone();
        candidate.stroke_color = Some(color.clone());
        if !comment_has_default_stroke(&candidate) {
            comment.stroke_color = Some(color.clone());
        }
    }
    if let Some(color) = background_color.filter(|color| *color != "transparent") {
        let mut candidate = comment.clone();
        candidate.background_color = Some(color.clone());
        if !comment_has_default_background(&candidate) {
            comment.background_color = Some(color.clone());
        }
    }
}

struct ExtractedSpatial {
    spatial: Option<SpatialGraph>,
    diagnostics: Vec<CanvasDiagnostic>,
    comments: Vec<CanvasComment>,
}

fn extract_spatial(elements: &[SceneElement]) -> ExtractedSpatial {
    let mut diagnostics: Vec<CanvasDiagnostic> = Vec::new();
    let mut comments: Vec<CanvasComment> = Vec::new();
    let by_id: HashMap<&str, &SceneElement> = elements
        .iter()
        .map(|element| {
            let id = match element {
                SceneElement::Shape(shape) => shape.id.as_str(),
                SceneElement::Arrow(arrow) => arrow.id.as_str(),
                SceneElement::Text(text) => text.id.as_str(),
            };
            (id, element)
        })
        .collect();
    let shapes: Vec<&SceneShape> = elements
        .iter()
        .filter_map(|element| match element {
            SceneElement::Shape(shape) => Some(shape),
            _ => None,
        })
        .collect();
    let arrows: Vec<&SceneArrow> = elements
        .iter()
        .filter_map(|element| match element {
            SceneElement::Arrow(arrow) => Some(arrow),
            _ => None,
        })
        .collect();
    let texts: Vec<&SceneText> = elements
        .iter()
        .filter_map(|element| match element {
            SceneElement::Text(text) => Some(text),
            _ => None,
        })
        .collect();

    struct NodeDraft {
        id: String,
        title: String,
        rect: Rect,
        direction: Option<(f32, f32)>,
        pins: Vec<SpatialPin>,
        config: Option<String>,
    }

    let mut comment_area_ids: HashSet<String> = HashSet::new();
    for shape in &shapes {
        if shape.shape_type != ShapeType::Rectangle {
            continue;
        }
        let title_text = shape
            .bound_elements
            .iter()
            .filter(|bound| bound.r#type == "text")
            .filter_map(|bound| by_id.get(bound.id.as_str()))
            .find_map(|candidate| match candidate {
                SceneElement::Text(text)
                    if text.container_id.as_deref() == Some(shape.id.as_str())
                        && text.text.trim().starts_with('#') =>
                {
                    Some(text)
                }
                _ => None,
            });
        let Some(title_text) = title_text else {
            continue;
        };
        comment_area_ids.insert(shape.id.clone());
        let mut area_comment = CanvasComment {
            id: shape.id.clone(),
            kind: "area".into(),
            text: title_text.text.trim().to_string(),
            x: shape.rect.x,
            y: shape.rect.y,
            width: shape.rect.width,
            height: shape.rect.height,
            stroke_color: None,
            background_color: None,
            stick_to_nodes: false,
        };
        add_comment_colors(
            &mut area_comment,
            shape.stroke_color.as_ref(),
            shape.background_color.as_ref(),
        );
        if shape.group_ids.iter().any(|id| id == STICKY_AREA_GROUP_ID) {
            area_comment.stick_to_nodes = true;
        }
        comments.push(area_comment);
    }

    let mut nodes: Vec<NodeDraft> = Vec::new();
    for shape in &shapes {
        if shape.shape_type != ShapeType::Rectangle || comment_area_ids.contains(&shape.id) {
            continue;
        }
        if shape.angle.abs() > EPSILON {
            add_diag(
                &mut diagnostics,
                Severity::Error,
                "rotated-element",
                format!("rectangle '{}' is rotated", shape.id),
                Some(shape.id.clone()),
            );
            continue;
        }
        let mut title_ids: Vec<String> = Vec::new();
        let mut config: Option<String> = None;
        for bound in &shape.bound_elements {
            if bound.r#type != "text" {
                continue;
            }
            let Some(bound_element) = by_id.get(bound.id.as_str()) else {
                continue;
            };
            if let SceneElement::Text(text) = bound_element
                && let Some(rest) = text.text.trim().strip_prefix(CONFIG_TEXT_PREFIX)
            {
                if config.is_none() {
                    config = Some(rest.trim().to_string());
                }
                continue;
            }
            if !title_ids.contains(&bound.id) {
                title_ids.push(bound.id.clone());
            }
        }
        let mut title = String::new();
        if title_ids.is_empty() {
            add_diag(
                &mut diagnostics,
                Severity::Error,
                "node-title-missing",
                format!("node rectangle '{}' has no bound title text", shape.id),
                Some(shape.id.clone()),
            );
        } else if title_ids.len() > 1 {
            add_diag(
                &mut diagnostics,
                Severity::Error,
                "node-title-multiple",
                format!("node rectangle '{}' has multiple bound titles", shape.id),
                Some(shape.id.clone()),
            );
        } else {
            let title_id = &title_ids[0];
            match by_id.get(title_id.as_str()) {
                Some(SceneElement::Text(title_element)) => {
                    if title_element.container_id.as_deref() != Some(shape.id.as_str()) {
                        add_diag(
                            &mut diagnostics,
                            Severity::Error,
                            "node-title-binding-mismatch",
                            format!(
                                "title '{}' containerId does not point to node '{}'",
                                title_element.id, shape.id
                            ),
                            Some(title_element.id.clone()),
                        );
                    } else if title_element.angle.abs() > EPSILON {
                        add_diag(
                            &mut diagnostics,
                            Severity::Error,
                            "rotated-element",
                            format!("title text '{}' is rotated", title_element.id),
                            Some(title_element.id.clone()),
                        );
                    } else {
                        title = title_element.text.trim().to_string();
                        if title.is_empty() {
                            add_diag(
                                &mut diagnostics,
                                Severity::Error,
                                "node-title-empty",
                                format!("title text '{}' is empty", title_element.id),
                                Some(title_element.id.clone()),
                            );
                        }
                    }
                }
                _ => {
                    add_diag(
                        &mut diagnostics,
                        Severity::Error,
                        "node-title-unresolved",
                        format!("node title '{title_id}' is missing"),
                        Some(shape.id.clone()),
                    );
                }
            }
        }
        nodes.push(NodeDraft {
            id: shape.id.clone(),
            title,
            rect: shape.rect,
            direction: None,
            pins: Vec::new(),
            config,
        });
    }

    let mut direction_candidates: HashMap<String, Vec<&SceneArrow>> = HashMap::new();
    let mut wire_candidates: Vec<&SceneArrow> = Vec::new();
    for arrow in &arrows {
        if arrow.angle.abs() > EPSILON {
            continue;
        }
        if arrow.start_binding_id.is_some() || arrow.end_binding_id.is_some() {
            wire_candidates.push(arrow);
            continue;
        }
        let owners: Vec<&NodeDraft> = nodes
            .iter()
            .filter(|node| node.rect.contains(arrow.start) && node.rect.contains(arrow.end))
            .collect();
        if owners.is_empty() {
            add_diag(
                &mut diagnostics,
                Severity::Warning,
                "dangling-wire",
                format!(
                    "unbound arrow '{}' is not inside any node and was ignored",
                    arrow.id
                ),
                Some(arrow.id.clone()),
            );
        } else if owners.len() > 1 {
            add_diag(
                &mut diagnostics,
                Severity::Error,
                "arrow-ambiguous-owner",
                format!("unbound arrow '{}' is inside multiple nodes", arrow.id),
                Some(arrow.id.clone()),
            );
        } else {
            direction_candidates
                .entry(owners[0].id.clone())
                .or_default()
                .push(arrow);
        }
    }

    for node in &mut nodes {
        let candidates = direction_candidates
            .get(&node.id)
            .cloned()
            .unwrap_or_default();
        if candidates.is_empty() {
            add_diag(
                &mut diagnostics,
                Severity::Error,
                "node-missing-direction",
                format!("node '{}' has no direction arrow", node.id),
                Some(node.id.clone()),
            );
            continue;
        }
        if candidates.len() > 1 {
            add_diag(
                &mut diagnostics,
                Severity::Error,
                "node-multiple-direction-arrows",
                format!("node '{}' has multiple direction arrows", node.id),
                Some(node.id.clone()),
            );
        }
        for arrow in candidates {
            let Some(direction) = classify_direction(arrow.start, arrow.end) else {
                add_diag(
                    &mut diagnostics,
                    Severity::Error,
                    "direction-not-cardinal",
                    format!(
                        "direction arrow '{}' must be horizontal or vertical",
                        arrow.id
                    ),
                    Some(arrow.id.clone()),
                );
                continue;
            };
            if node.direction.is_none() {
                node.direction = Some(direction);
            }
        }
    }

    let mut pins: HashMap<String, SpatialPin> = HashMap::new();
    for shape in &shapes {
        if shape.shape_type != ShapeType::Diamond && shape.shape_type != ShapeType::Ellipse {
            continue;
        }
        if shape.angle.abs() > EPSILON {
            add_diag(
                &mut diagnostics,
                Severity::Error,
                "rotated-element",
                format!("pin shape '{}' is rotated", shape.id),
                Some(shape.id.clone()),
            );
            continue;
        }
        let center = shape.rect.center();
        let owner_indices: Vec<usize> = nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| node.rect.contains(center))
            .map(|(index, _)| index)
            .collect();
        if owner_indices.is_empty() {
            add_diag(
                &mut diagnostics,
                Severity::Error,
                "pin-outside-node",
                format!("pin '{}' center is not inside any node", shape.id),
                Some(shape.id.clone()),
            );
            continue;
        }
        if owner_indices.len() > 1 {
            add_diag(
                &mut diagnostics,
                Severity::Error,
                "pin-ambiguous-owner",
                format!("pin '{}' is inside multiple nodes", shape.id),
                Some(shape.id.clone()),
            );
            continue;
        }
        let node = &mut nodes[owner_indices[0]];
        if !node.rect.contains_rect(&shape.rect) {
            add_diag(
                &mut diagnostics,
                Severity::Error,
                "pin-not-contained",
                format!(
                    "pin shape '{}' extends outside node rectangle '{}'",
                    shape.id, node.id
                ),
                Some(shape.id.clone()),
            );
        }
        let kind = match shape.shape_type {
            ShapeType::Diamond => PinKind::Exec,
            _ => PinKind::Data,
        };
        let Some(direction) = node.direction else {
            continue;
        };
        let node_center = node.rect.center();
        let projection =
            (center.x - node_center.x) * direction.0 + (center.y - node_center.y) * direction.1;
        if projection.abs() <= EPSILON {
            add_diag(
                &mut diagnostics,
                Severity::Error,
                "pin-on-centerline",
                format!("pin '{}' lies on the node centerline", shape.id),
                Some(shape.id.clone()),
            );
            continue;
        }
        let side = if projection < 0.0 {
            PinSide::Input
        } else {
            PinSide::Output
        };
        let pin = SpatialPin {
            id: shape.id.clone(),
            node_id: node.id.clone(),
            kind,
            side,
            center,
            label: None,
        };
        pins.insert(pin.id.clone(), pin.clone());
        node.pins.push(pin);
    }

    for text in &texts {
        if text.container_id.is_some() {
            continue;
        }
        let stripped = text.text.trim();
        if !stripped.starts_with('#') {
            continue;
        }
        let mut label_comment = CanvasComment {
            id: text.id.clone(),
            kind: "label".into(),
            text: stripped.to_string(),
            x: text.rect.x,
            y: text.rect.y,
            width: text.rect.width,
            height: text.rect.height,
            stroke_color: None,
            background_color: None,
            stick_to_nodes: false,
        };
        add_comment_colors(
            &mut label_comment,
            text.stroke_color.as_ref(),
            text.background_color.as_ref(),
        );
        comments.push(label_comment);
    }

    let mut labels_by_node: HashMap<String, Vec<&SceneText>> = HashMap::new();
    for text in &texts {
        if text.container_id.is_some() || text.angle.abs() > EPSILON {
            continue;
        }
        let stripped = text.text.trim();
        if stripped.is_empty() || stripped.starts_with('#') {
            continue;
        }
        let center = text.rect.center();
        let owners: Vec<&NodeDraft> = nodes
            .iter()
            .filter(|node| node.rect.contains(center))
            .collect();
        if owners.is_empty() {
            continue;
        }
        if owners.len() > 1 {
            add_diag(
                &mut diagnostics,
                Severity::Error,
                "label-ambiguous-owner",
                format!("label '{}' is inside multiple nodes", text.id),
                Some(text.id.clone()),
            );
            continue;
        }
        labels_by_node
            .entry(owners[0].id.clone())
            .or_default()
            .push(text);
    }

    for node in &mut nodes {
        let exec_in_count = node
            .pins
            .iter()
            .filter(|pin| pin.kind == PinKind::Exec && pin.side == PinSide::Input)
            .count();
        let exec_out_count = node
            .pins
            .iter()
            .filter(|pin| pin.kind == PinKind::Exec && pin.side == PinSide::Output)
            .count();
        let candidate_labels = labels_by_node.get(&node.id).cloned().unwrap_or_default();
        for pin in &mut node.pins {
            let labelable = pin.kind == PinKind::Data
                || (pin.kind == PinKind::Exec && pin.side == PinSide::Input && exec_in_count > 1)
                || (pin.kind == PinKind::Exec && pin.side == PinSide::Output && exec_out_count > 1);
            if !labelable || candidate_labels.is_empty() {
                continue;
            }
            let mut ranked: Vec<(f32, &SceneText)> = candidate_labels
                .iter()
                .map(|label| (label.rect.distance_to(pin.center), *label))
                .collect();
            ranked.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            let best = ranked[0];
            if ranked.len() > 1 && (ranked[1].0 - best.0).abs() <= EPSILON {
                add_diag(
                    &mut diagnostics,
                    Severity::Error,
                    "label-ambiguous-nearest",
                    format!("pin '{}' has multiple nearest labels", pin.id),
                    Some(pin.id.clone()),
                );
                continue;
            }
            pin.label = Some(best.1.text.trim().to_string());
        }
    }

    let mut wires: Vec<SpatialWire> = Vec::new();
    let mut wire_counts: HashMap<String, usize> = HashMap::new();
    for arrow in wire_candidates {
        let (Some(start_binding), Some(end_binding)) = (
            arrow.start_binding_id.as_deref(),
            arrow.end_binding_id.as_deref(),
        ) else {
            add_diag(
                &mut diagnostics,
                Severity::Warning,
                "dangling-wire",
                format!("wire arrow '{}' is dangling and was ignored", arrow.id),
                Some(arrow.id.clone()),
            );
            continue;
        };
        let (Some(source), Some(target)) = (pins.get(start_binding), pins.get(end_binding)) else {
            add_diag(
                &mut diagnostics,
                Severity::Warning,
                "dangling-wire",
                format!("wire arrow '{}' is dangling and was ignored", arrow.id),
                Some(arrow.id.clone()),
            );
            continue;
        };
        if source.side != PinSide::Output {
            add_diag(
                &mut diagnostics,
                Severity::Error,
                "wire-source-not-output",
                format!(
                    "wire arrow '{}' starts at input pin '{}'",
                    arrow.id, source.id
                ),
                Some(arrow.id.clone()),
            );
            continue;
        }
        if target.side != PinSide::Input {
            add_diag(
                &mut diagnostics,
                Severity::Error,
                "wire-target-not-input",
                format!(
                    "wire arrow '{}' ends at output pin '{}'",
                    arrow.id, target.id
                ),
                Some(arrow.id.clone()),
            );
            continue;
        }
        if source.kind != target.kind {
            add_diag(
                &mut diagnostics,
                Severity::Error,
                "wire-kind-mismatch",
                format!("wire arrow '{}' connects mismatched pin kinds", arrow.id),
                Some(arrow.id.clone()),
            );
            continue;
        }
        let key = if source.kind == PinKind::Exec {
            if wire_counts.get(&source.id).copied().unwrap_or(0) >= 1 {
                add_diag(
                    &mut diagnostics,
                    Severity::Error,
                    "exec-pin-wire-limit",
                    format!(
                        "exec pin '{}' is already connected to another wire",
                        source.id
                    ),
                    Some(source.id.clone()),
                );
            }
            &source.id
        } else {
            if wire_counts.get(&target.id).copied().unwrap_or(0) >= 1 {
                add_diag(
                    &mut diagnostics,
                    Severity::Error,
                    "data-input-multiple-wires",
                    format!(
                        "data input pin '{}' already has an incoming wire",
                        target.id
                    ),
                    Some(target.id.clone()),
                );
            }
            &target.id
        };
        *wire_counts.entry(key.clone()).or_insert(0) += 1;
        let waypoints = if arrow.wire_style == WireStyle::Orthogonal && !arrow.has_fixed_segments {
            Vec::new()
        } else {
            arrow.waypoints.clone()
        };
        wires.push(SpatialWire {
            id: arrow.id.clone(),
            source_pin_id: source.id.clone(),
            target_pin_id: target.id.clone(),
            waypoints,
            style: arrow.wire_style,
        });
    }

    if diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == Severity::Error)
    {
        return ExtractedSpatial {
            spatial: None,
            diagnostics,
            comments,
        };
    }
    ExtractedSpatial {
        spatial: Some(SpatialGraph {
            nodes: nodes
                .into_iter()
                .map(|node| SpatialNode {
                    id: node.id,
                    title: node.title,
                    rect: node.rect,
                    direction: node.direction.unwrap_or((1.0, 0.0)),
                    pins: node.pins,
                    config: node.config,
                })
                .collect(),
            wires,
        }),
        diagnostics,
        comments,
    }
}

fn order_exec_pins(
    pins: &[&SpatialPin],
    side: PinSide,
    diagnostics: &mut Vec<CanvasDiagnostic>,
    node_id: &str,
) -> Vec<SpatialPin> {
    if pins.len() <= 1 {
        return pins.iter().map(|pin| (*pin).clone()).collect();
    }
    let mut parsed: Vec<(usize, SpatialPin)> = Vec::new();
    let mut seen: HashSet<usize> = HashSet::new();
    let mut valid = true;
    for pin in pins {
        let Some(label) = pin.label.as_deref() else {
            add_diag(
                diagnostics,
                Severity::Error,
                "exec-pin-missing-label",
                format!(
                    "exec {} pin '{}' on node '{}' needs a numeric ordering label",
                    if side == PinSide::Input {
                        "input"
                    } else {
                        "output"
                    },
                    pin.id,
                    node_id
                ),
                Some(pin.id.clone()),
            );
            valid = false;
            continue;
        };
        let text = label.trim();
        if text.is_empty() || !text.chars().all(|c| c.is_ascii_digit()) {
            add_diag(
                diagnostics,
                Severity::Error,
                "exec-pin-non-numeric-label",
                format!(
                    "exec {} pin '{}' on node '{}' has non-numeric label '{label}'",
                    if side == PinSide::Input {
                        "input"
                    } else {
                        "output"
                    },
                    pin.id,
                    node_id
                ),
                Some(pin.id.clone()),
            );
            valid = false;
            continue;
        }
        let Ok(value) = text.parse::<usize>() else {
            valid = false;
            continue;
        };
        if !seen.insert(value) {
            add_diag(
                diagnostics,
                Severity::Error,
                "exec-pin-duplicate-label",
                format!(
                    "exec {} pin '{}' on node '{}' reuses ordering value {value}",
                    if side == PinSide::Input {
                        "input"
                    } else {
                        "output"
                    },
                    pin.id,
                    node_id
                ),
                Some(pin.id.clone()),
            );
            valid = false;
            continue;
        }
        parsed.push((value, (*pin).clone()));
    }
    if !valid {
        return pins.iter().map(|pin| (*pin).clone()).collect();
    }
    parsed.sort_by_key(|(value, _)| *value);
    parsed.into_iter().map(|(_, pin)| pin).collect()
}

fn map_exec_pins(
    spatial_pins: &[&SpatialPin],
    node_id: &str,
    side: PinSide,
    normal_count: usize,
    error_count: usize,
    diagnostics: &mut Vec<CanvasDiagnostic>,
) -> Vec<CanvasPin> {
    let expected = normal_count + error_count;
    if spatial_pins.len() != expected {
        let side_name = if side == PinSide::Input {
            "input"
        } else {
            "output"
        };
        add_diag(
            diagnostics,
            Severity::Error,
            &format!("exec-{side_name}-count-mismatch"),
            format!(
                "node '{node_id}' has {} exec {side_name} pin(s) but definition expects {expected}",
                spatial_pins.len()
            ),
            Some(node_id.to_string()),
        );
    }
    let ordered = order_exec_pins(spatial_pins, side, diagnostics, node_id);
    ordered
        .into_iter()
        .enumerate()
        .map(|(ordinal, pin)| CanvasPin {
            id: pin.id,
            kind: PinKind::Exec,
            side,
            label: None,
            data_type: None,
            is_error: error_count > 0 && ordinal == normal_count,
            ordinal,
        })
        .collect()
}

#[derive(Clone, Debug)]
struct Spec {
    name: String,
    data_type: String,
    is_error: bool,
}

impl Spec {
    fn new(name: &str, data_type: &str) -> Self {
        Self {
            name: name.into(),
            data_type: data_type.into(),
            is_error: false,
        }
    }
}

fn map_data_pins(
    spatial_pins: &[&SpatialPin],
    node_id: &str,
    side: PinSide,
    specs: &[Spec],
    diagnostics: &mut Vec<CanvasDiagnostic>,
    accepted_aliases: &[(&str, &str)],
) -> Vec<CanvasPin> {
    let side_name = if side == PinSide::Input {
        "input"
    } else {
        "output"
    };
    if spatial_pins.len() != specs.len() {
        add_diag(
            diagnostics,
            Severity::Error,
            &format!("data-{side_name}-count-mismatch"),
            format!(
                "node '{node_id}' has {} data {side_name} pin(s) but definition expects {}",
                spatial_pins.len(),
                specs.len()
            ),
            Some(node_id.to_string()),
        );
    }
    if specs.is_empty() {
        return spatial_pins
            .iter()
            .enumerate()
            .map(|(index, pin)| CanvasPin {
                id: pin.id.clone(),
                kind: PinKind::Data,
                side,
                label: pin.label.clone(),
                data_type: None,
                is_error: false,
                ordinal: index,
            })
            .collect();
    }
    if specs.len() == 1 && spatial_pins.len() == 1 {
        let pin = spatial_pins[0];
        let spec = &specs[0];
        let canonical_label = pin.label.as_deref().map(|label| {
            accepted_aliases
                .iter()
                .find(|(alias, _)| *alias == label)
                .map(|(_, canonical)| *canonical)
                .unwrap_or(label)
        });
        if let Some(label) = canonical_label
            && label != spec.name
        {
            add_diag(
                diagnostics,
                Severity::Error,
                "data-label-mismatch",
                format!(
                    "data {side_name} pin '{}' on node '{node_id}' is labeled '{}' but definition expects '{}'",
                    pin.id,
                    pin.label.as_deref().unwrap_or(""),
                    spec.name
                ),
                Some(pin.id.clone()),
            );
        }
        return vec![CanvasPin {
            id: pin.id.clone(),
            kind: PinKind::Data,
            side,
            label: Some(spec.name.clone()),
            data_type: Some(spec.data_type.clone()),
            is_error: spec.is_error,
            ordinal: 0,
        }];
    }
    let by_name: HashMap<&str, (usize, &Spec)> = specs
        .iter()
        .enumerate()
        .map(|(index, spec)| (spec.name.as_str(), (index, spec)))
        .collect();
    let mut seen: HashSet<String> = HashSet::new();
    let mut result = Vec::new();
    let mut fallback_ordinal = specs.len();
    for pin in spatial_pins {
        let Some(label_raw) = pin.label.as_deref() else {
            add_diag(
                diagnostics,
                Severity::Error,
                "data-pin-missing-label",
                format!(
                    "data {side_name} pin '{}' on node '{node_id}' needs a label",
                    pin.id
                ),
                Some(pin.id.clone()),
            );
            result.push(CanvasPin {
                id: pin.id.clone(),
                kind: PinKind::Data,
                side,
                label: pin.label.clone(),
                data_type: None,
                is_error: false,
                ordinal: fallback_ordinal,
            });
            fallback_ordinal += 1;
            continue;
        };
        let label = label_raw.trim().to_string();
        if !seen.insert(label.clone()) {
            add_diag(
                diagnostics,
                Severity::Error,
                "data-pin-duplicate-label",
                format!(
                    "data {side_name} pin '{}' on node '{node_id}' duplicates label '{label}'",
                    pin.id
                ),
                Some(pin.id.clone()),
            );
            result.push(CanvasPin {
                id: pin.id.clone(),
                kind: PinKind::Data,
                side,
                label: Some(label),
                data_type: None,
                is_error: false,
                ordinal: fallback_ordinal,
            });
            fallback_ordinal += 1;
            continue;
        }
        let entry = by_name.get(label.as_str());
        let Some((index, spec)) = entry else {
            add_diag(
                diagnostics,
                Severity::Error,
                "data-pin-unknown-label",
                format!(
                    "data {side_name} pin '{}' on node '{node_id}' has unknown label '{label}'",
                    pin.id
                ),
                Some(pin.id.clone()),
            );
            result.push(CanvasPin {
                id: pin.id.clone(),
                kind: PinKind::Data,
                side,
                label: Some(label),
                data_type: None,
                is_error: false,
                ordinal: fallback_ordinal,
            });
            fallback_ordinal += 1;
            continue;
        };
        result.push(CanvasPin {
            id: pin.id.clone(),
            kind: PinKind::Data,
            side,
            label: Some(spec.name.clone()),
            data_type: Some(spec.data_type.clone()),
            is_error: spec.is_error,
            ordinal: *index,
        });
    }
    result
}

fn sorted_by_position(pins: &[&SpatialPin]) -> Vec<SpatialPin> {
    let mut ordered: Vec<SpatialPin> = pins.iter().map(|pin| (*pin).clone()).collect();
    ordered.sort_by(|a, b| {
        a.center
            .y
            .partial_cmp(&b.center.y)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                a.center
                    .x
                    .partial_cmp(&b.center.x)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });
    ordered
}

fn parse_pin_label(label: &str) -> (String, String) {
    let trimmed = label.trim();
    if let Some(colon) = trimmed.find(':') {
        let name = trimmed[..colon].trim();
        let data_type = trimmed[colon + 1..].trim();
        if !name.is_empty() && !data_type.is_empty() {
            return (name.to_string(), data_type.to_string());
        }
    }
    (trimmed.to_string(), "Value".to_string())
}

fn map_labeled_data_pins(
    spatial_pins: &[&SpatialPin],
    diagnostics: &mut Vec<CanvasDiagnostic>,
    kind_label: &str,
) -> Vec<CanvasPin> {
    sorted_by_position(spatial_pins)
        .into_iter()
        .enumerate()
        .map(|(ordinal, pin)| {
            let Some(label) = pin
                .label
                .as_deref()
                .map(str::trim)
                .filter(|l| !l.is_empty())
            else {
                add_diag(
                    diagnostics,
                    Severity::Error,
                    "data-pin-missing-label",
                    format!("{kind_label} data input pin '{}' needs a label", pin.id),
                    Some(pin.id.clone()),
                );
                return CanvasPin {
                    id: pin.id.clone(),
                    kind: PinKind::Data,
                    side: PinSide::Input,
                    label: None,
                    data_type: None,
                    is_error: false,
                    ordinal,
                };
            };
            let (name, data_type) = parse_pin_label(label);
            CanvasPin {
                id: pin.id.clone(),
                kind: PinKind::Data,
                side: PinSide::Input,
                label: Some(name),
                data_type: Some(data_type),
                is_error: false,
                ordinal,
            }
        })
        .collect()
}

fn filter_pins(spatial_node: &SpatialNode, kind: PinKind, side: PinSide) -> Vec<&SpatialPin> {
    spatial_node
        .pins
        .iter()
        .filter(|pin| pin.kind == kind && pin.side == side)
        .collect()
}

fn map_pins_to_definition(
    spatial_node: &SpatialNode,
    definition: &NodeDefinition,
    diagnostics: &mut Vec<CanvasDiagnostic>,
    extra_outputs: &[Spec],
) -> Vec<CanvasPin> {
    let exec_ins = filter_pins(spatial_node, PinKind::Exec, PinSide::Input);
    let exec_outs = filter_pins(spatial_node, PinKind::Exec, PinSide::Output);
    let data_ins = filter_pins(spatial_node, PinKind::Data, PinSide::Input);
    let data_outs = filter_pins(spatial_node, PinKind::Data, PinSide::Output);
    let error_count = usize::from(definition.error.is_some());
    let input_specs: Vec<Spec> = definition
        .inputs
        .iter()
        .map(|spec| Spec::new(&spec.name, &spec.data_type))
        .collect();
    let mut output_specs: Vec<Spec> = definition
        .outputs
        .iter()
        .map(|spec| Spec::new(&spec.name, &spec.data_type))
        .collect();
    output_specs.extend(extra_outputs.iter().cloned());
    if let Some(error) = &definition.error {
        output_specs.push(Spec {
            name: error.name.clone(),
            data_type: error.data_type.clone(),
            is_error: true,
        });
    }
    let mut pins = Vec::new();
    pins.extend(map_exec_pins(
        &exec_ins,
        &spatial_node.id,
        PinSide::Input,
        definition.exec.exec_in,
        0,
        diagnostics,
    ));
    pins.extend(map_exec_pins(
        &exec_outs,
        &spatial_node.id,
        PinSide::Output,
        definition.exec.exec_out,
        error_count,
        diagnostics,
    ));
    pins.extend(map_data_pins(
        &data_ins,
        &spatial_node.id,
        PinSide::Input,
        &input_specs,
        diagnostics,
        &[],
    ));
    pins.extend(map_data_pins(
        &data_outs,
        &spatial_node.id,
        PinSide::Output,
        &output_specs,
        diagnostics,
        &[],
    ));
    pins
}

fn map_dynamic_builtin_pins(
    spatial_node: &SpatialNode,
    definition: &NodeDefinition,
    diagnostics: &mut Vec<CanvasDiagnostic>,
    variables: &[GraphVariableDef],
    variable_name: Option<&str>,
) -> Vec<CanvasPin> {
    let exec_ins = filter_pins(spatial_node, PinKind::Exec, PinSide::Input);
    let exec_outs = filter_pins(spatial_node, PinKind::Exec, PinSide::Output);
    let data_ins = filter_pins(spatial_node, PinKind::Data, PinSide::Input);
    let data_outs = filter_pins(spatial_node, PinKind::Data, PinSide::Output);
    match spatial_node.title.as_str() {
        "fork" | "sequence" => {
            let expected_outs = MIN_VARIABLE_EXEC_PINS.max(exec_outs.len());
            if exec_outs.len() < MIN_VARIABLE_EXEC_PINS {
                add_diag(
                    diagnostics,
                    Severity::Error,
                    "exec-output-count-mismatch",
                    format!(
                        "node '{}' ({}) must have at least {MIN_VARIABLE_EXEC_PINS} exec output pins, found {}",
                        spatial_node.id,
                        spatial_node.title,
                        exec_outs.len()
                    ),
                    Some(spatial_node.id.clone()),
                );
            }
            let mut pins = Vec::new();
            pins.extend(map_exec_pins(
                &exec_ins,
                &spatial_node.id,
                PinSide::Input,
                1,
                0,
                diagnostics,
            ));
            pins.extend(map_exec_pins(
                &exec_outs,
                &spatial_node.id,
                PinSide::Output,
                expected_outs,
                0,
                diagnostics,
            ));
            pins.extend(map_data_pins(
                &data_ins,
                &spatial_node.id,
                PinSide::Input,
                &[],
                diagnostics,
                &[],
            ));
            pins.extend(map_data_pins(
                &data_outs,
                &spatial_node.id,
                PinSide::Output,
                &[],
                diagnostics,
                &[],
            ));
            pins
        }
        "join" => {
            let expected_ins = MIN_VARIABLE_EXEC_PINS.max(exec_ins.len());
            if exec_ins.len() < MIN_VARIABLE_EXEC_PINS {
                add_diag(
                    diagnostics,
                    Severity::Error,
                    "exec-input-count-mismatch",
                    format!(
                        "node '{}' (join) must have at least {MIN_VARIABLE_EXEC_PINS} exec input pins, found {}",
                        spatial_node.id,
                        exec_ins.len()
                    ),
                    Some(spatial_node.id.clone()),
                );
            }
            let mut pins = Vec::new();
            pins.extend(map_exec_pins(
                &exec_ins,
                &spatial_node.id,
                PinSide::Input,
                expected_ins,
                0,
                diagnostics,
            ));
            pins.extend(map_exec_pins(
                &exec_outs,
                &spatial_node.id,
                PinSide::Output,
                1,
                0,
                diagnostics,
            ));
            pins.extend(map_data_pins(
                &data_ins,
                &spatial_node.id,
                PinSide::Input,
                &[],
                diagnostics,
                &[],
            ));
            pins.extend(map_data_pins(
                &data_outs,
                &spatial_node.id,
                PinSide::Output,
                &[],
                diagnostics,
                &[],
            ));
            pins
        }
        "var" | "var_set" => {
            let trimmed_name = variable_name.unwrap_or("").trim();
            let variable = variables
                .iter()
                .find(|variable| variable.name == trimmed_name);
            let var_type = variable
                .map(|variable| variable.data_type.clone())
                .unwrap_or_else(|| {
                    if spatial_node.title == "var" {
                        "queue".into()
                    } else {
                        "Value".into()
                    }
                });
            let pin_name = if trimmed_name.is_empty() {
                "value".to_string()
            } else {
                trimmed_name.to_string()
            };
            let aliases = [("value", pin_name.as_str())];
            if spatial_node.title == "var" {
                let mut pins = Vec::new();
                pins.extend(map_exec_pins(
                    &exec_ins,
                    &spatial_node.id,
                    PinSide::Input,
                    0,
                    0,
                    diagnostics,
                ));
                pins.extend(map_exec_pins(
                    &exec_outs,
                    &spatial_node.id,
                    PinSide::Output,
                    0,
                    0,
                    diagnostics,
                ));
                pins.extend(map_data_pins(
                    &data_ins,
                    &spatial_node.id,
                    PinSide::Input,
                    &[],
                    diagnostics,
                    &[],
                ));
                pins.extend(map_data_pins(
                    &data_outs,
                    &spatial_node.id,
                    PinSide::Output,
                    &[Spec::new(&pin_name, &var_type)],
                    diagnostics,
                    &aliases,
                ));
                pins
            } else {
                let mut pins = Vec::new();
                pins.extend(map_exec_pins(
                    &exec_ins,
                    &spatial_node.id,
                    PinSide::Input,
                    1,
                    0,
                    diagnostics,
                ));
                pins.extend(map_exec_pins(
                    &exec_outs,
                    &spatial_node.id,
                    PinSide::Output,
                    1,
                    0,
                    diagnostics,
                ));
                pins.extend(map_data_pins(
                    &data_ins,
                    &spatial_node.id,
                    PinSide::Input,
                    &[Spec::new(&pin_name, &var_type)],
                    diagnostics,
                    &aliases,
                ));
                if data_outs.is_empty() {
                    pins.push(CanvasPin {
                        id: format!("pin-{}-value", spatial_node.id),
                        kind: PinKind::Data,
                        side: PinSide::Output,
                        label: Some(pin_name),
                        data_type: Some(var_type),
                        is_error: false,
                        ordinal: 0,
                    });
                } else {
                    pins.extend(map_data_pins(
                        &data_outs,
                        &spatial_node.id,
                        PinSide::Output,
                        &[Spec::new(&pin_name, &var_type)],
                        diagnostics,
                        &aliases,
                    ));
                }
                pins
            }
        }
        "break_tuple" => {
            let mut pins = Vec::new();
            pins.extend(map_exec_pins(
                &exec_ins,
                &spatial_node.id,
                PinSide::Input,
                0,
                0,
                diagnostics,
            ));
            pins.extend(map_exec_pins(
                &exec_outs,
                &spatial_node.id,
                PinSide::Output,
                0,
                0,
                diagnostics,
            ));
            pins.extend(map_data_pins(
                &data_ins,
                &spatial_node.id,
                PinSide::Input,
                &[Spec::new("tuple", "Value")],
                diagnostics,
                &[],
            ));
            let out_pins = sorted_by_position(&data_outs);
            if out_pins.is_empty() {
                add_diag(
                    diagnostics,
                    Severity::Error,
                    "data-output-count-mismatch",
                    format!(
                        "node '{}' (break_tuple) needs at least 1 data output pin",
                        spatial_node.id
                    ),
                    Some(spatial_node.id.clone()),
                );
            }
            for (ordinal, pin) in out_pins.into_iter().enumerate() {
                let label = pin
                    .label
                    .as_deref()
                    .map(str::trim)
                    .filter(|label| !label.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("item{ordinal}"));
                pins.push(CanvasPin {
                    id: pin.id,
                    kind: PinKind::Data,
                    side: PinSide::Output,
                    label: Some(label),
                    data_type: Some("Value".into()),
                    is_error: false,
                    ordinal,
                });
            }
            pins
        }
        _ => map_pins_to_definition(spatial_node, definition, diagnostics, &[]),
    }
}

fn fallback_pins(spatial_node: &SpatialNode) -> Vec<CanvasPin> {
    let mut result = Vec::new();
    for side in [PinSide::Input, PinSide::Output] {
        for kind in [PinKind::Exec, PinKind::Data] {
            let pins: Vec<&SpatialPin> = spatial_node
                .pins
                .iter()
                .filter(|pin| pin.side == side && pin.kind == kind)
                .collect();
            for (ordinal, pin) in pins.into_iter().enumerate() {
                result.push(CanvasPin {
                    id: pin.id.clone(),
                    kind,
                    side,
                    label: pin.label.clone(),
                    data_type: None,
                    is_error: false,
                    ordinal,
                });
            }
        }
    }
    result
}

#[derive(Clone, Debug)]
struct NodeConfigData {
    event_name: Option<String>,
    signal_id: Option<String>,
    event_mode: Option<EventMode>,
    expose_reference: bool,
    callable_frozen: bool,
    variable_name: Option<String>,
}

fn parse_node_config(config: Option<&str>) -> NodeConfigData {
    let empty = NodeConfigData {
        event_name: None,
        signal_id: None,
        event_mode: None,
        expose_reference: false,
        callable_frozen: true,
        variable_name: None,
    };
    let Some(config) = config else {
        return empty;
    };
    let Ok(parsed) = serde_json::from_str::<Value>(config) else {
        return empty;
    };
    let Some(obj) = parsed.as_object() else {
        return empty;
    };
    NodeConfigData {
        event_name: obj.get("event").and_then(Value::as_str).map(str::to_string),
        signal_id: obj
            .get("signal")
            .and_then(Value::as_str)
            .map(str::to_string),
        event_mode: match obj.get("mode").and_then(Value::as_str) {
            Some("parallel") => Some(EventMode::Parallel),
            Some("sequence") => Some(EventMode::Sequence),
            _ => None,
        },
        expose_reference: obj
            .get("expose_reference")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        callable_frozen: obj.get("frozen").and_then(Value::as_bool).unwrap_or(true),
        variable_name: obj
            .get("variable")
            .and_then(Value::as_str)
            .map(str::to_string),
    }
}

#[derive(Clone, Debug)]
pub struct CanvasImportResult {
    pub graph: CanvasGraph,
    pub diagnostics: Vec<CanvasDiagnostic>,
}

fn signal_specs(outputs: &[crate::model::SignalOutputDef]) -> Vec<Spec> {
    outputs
        .iter()
        .map(|output| Spec::new(&output.name, &output.data_type))
        .collect()
}

fn unresolved_signal_specs(spatial_node: &SpatialNode, side: PinSide) -> Vec<Spec> {
    let pins = sorted_by_position(&filter_pins(spatial_node, PinKind::Data, side));
    if pins.is_empty() {
        return Vec::new();
    }
    if pins.len() == 1 {
        let name = pins[0]
            .label
            .as_deref()
            .map(str::trim)
            .filter(|label| !label.is_empty())
            .unwrap_or("payload");
        return vec![Spec::new(name, "Value")];
    }
    pins.iter()
        .enumerate()
        .map(|(index, pin)| {
            let name = pin
                .label
                .as_deref()
                .map(str::trim)
                .filter(|label| !label.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("value{index}"));
            Spec::new(&name, "Value")
        })
        .collect()
}

/// Import an Excalidraw document into a canvas graph.
///
/// Mirrors `importExcalidrawGraph` in the Svelte IDE for project-level graphs
/// (signals and variables are supported by the same parameters).
pub fn import_excalidraw_graph(
    raw: &Value,
    project: Option<&ProjectModel>,
    signals: &[GraphSignalDef],
    variables: &[GraphVariableDef],
) -> CanvasImportResult {
    let elements = match parse_excalidraw_scene(raw) {
        Ok(elements) => elements,
        Err(error) => {
            return CanvasImportResult {
                graph: CanvasGraph::default(),
                diagnostics: vec![CanvasDiagnostic {
                    severity: Severity::Error,
                    code: "scene-invalid".into(),
                    message: error,
                    element_id: None,
                    structured: None,
                }],
            };
        }
    };
    let extraction = extract_spatial(&elements);
    let mut diagnostics = extraction.diagnostics.clone();
    let Some(spatial) = extraction.spatial else {
        return CanvasImportResult {
            graph: CanvasGraph {
                nodes: Vec::new(),
                wires: Vec::new(),
                comments: extraction.comments,
            },
            diagnostics,
        };
    };
    let definitions = project.map(|project| project.definition_lookup());
    let definition_for = |title: &str| -> Option<&NodeDefinition> {
        definitions
            .as_ref()
            .and_then(|lookup| lookup.get(title).copied())
    };

    let mut node_by_id: Vec<CanvasNode> = Vec::new();
    let mut pin_info: HashMap<String, (String, CanvasPin)> = HashMap::new();
    for spatial_node in &spatial.nodes {
        let definition = definition_for(&spatial_node.title);
        let is_start = spatial_node.title == "start" && definition.is_some();
        let is_return = spatial_node.title == "return" && definition.is_some();
        let is_literal = spatial_node.title == "literal" && definition.is_some();
        let is_dynamic_builtin = matches!(
            spatial_node.title.as_str(),
            "fork" | "join" | "sequence" | "break_tuple" | "var" | "var_set"
        );
        let parsed_config = parse_node_config(spatial_node.config.as_deref());
        let mut literal_value: Option<String> = None;
        let mut event_name: Option<String> = None;
        let mut signal_id: Option<String> = None;
        let mut event_mode: Option<EventMode> = None;
        let pins: Vec<CanvasPin> = if is_start {
            let mut pins = Vec::new();
            pins.extend(map_exec_pins(
                &filter_pins(spatial_node, PinKind::Exec, PinSide::Input),
                &spatial_node.id,
                PinSide::Input,
                0,
                0,
                &mut diagnostics,
            ));
            pins.extend(map_exec_pins(
                &filter_pins(spatial_node, PinKind::Exec, PinSide::Output),
                &spatial_node.id,
                PinSide::Output,
                1,
                0,
                &mut diagnostics,
            ));
            pins.extend(map_data_pins(
                &filter_pins(spatial_node, PinKind::Data, PinSide::Input),
                &spatial_node.id,
                PinSide::Input,
                &[],
                &mut diagnostics,
                &[],
            ));
            let mut start_outputs = map_labeled_data_pins(
                &filter_pins(spatial_node, PinKind::Data, PinSide::Output),
                &mut diagnostics,
                "start",
            );
            for pin in &mut start_outputs {
                pin.side = PinSide::Output;
            }
            pins.extend(start_outputs);
            pins
        } else if is_return {
            let mut pins = Vec::new();
            pins.extend(map_exec_pins(
                &filter_pins(spatial_node, PinKind::Exec, PinSide::Input),
                &spatial_node.id,
                PinSide::Input,
                1,
                0,
                &mut diagnostics,
            ));
            pins.extend(map_exec_pins(
                &filter_pins(spatial_node, PinKind::Exec, PinSide::Output),
                &spatial_node.id,
                PinSide::Output,
                0,
                0,
                &mut diagnostics,
            ));
            pins.extend(map_labeled_data_pins(
                &filter_pins(spatial_node, PinKind::Data, PinSide::Input),
                &mut diagnostics,
                "return",
            ));
            pins.extend(map_data_pins(
                &filter_pins(spatial_node, PinKind::Data, PinSide::Output),
                &spatial_node.id,
                PinSide::Output,
                &[],
                &mut diagnostics,
                &[],
            ));
            pins
        } else if matches!(spatial_node.title.as_str(), "emit" | "listen")
            && let Some(definition) = definition
        {
            let declared = parsed_config
                .signal_id
                .as_deref()
                .and_then(|id| signals.iter().find(|signal| signal.id == id))
                .or_else(|| {
                    parsed_config
                        .event_name
                        .as_deref()
                        .and_then(|name| signals.iter().find(|signal| signal.name == name))
                });
            signal_id = parsed_config.signal_id.clone();
            event_name = Some(
                declared
                    .map(|signal| signal.name.clone())
                    .or_else(|| parsed_config.event_name.clone())
                    .or_else(|| parsed_config.signal_id.clone())
                    .unwrap_or_default(),
            );
            if spatial_node.title == "emit" {
                event_mode = Some(parsed_config.event_mode.unwrap_or(EventMode::Sequence));
            }
            let outputs = if let Some(declared) = declared {
                declared.outputs.clone()
            } else if parsed_config.signal_id.is_some() {
                // Convert unresolved specs into SignalOutputDef-compatible data.
                let side = if spatial_node.title == "emit" {
                    PinSide::Input
                } else {
                    PinSide::Output
                };
                unresolved_signal_specs(spatial_node, side)
                    .into_iter()
                    .map(|spec| crate::model::SignalOutputDef {
                        name: spec.name,
                        data_type: spec.data_type,
                    })
                    .collect()
            } else {
                GraphSignalDef::legacy(event_name.as_deref().unwrap_or("")).outputs
            };
            let mut signal_definition = definition.clone();
            let specs = signal_specs(&outputs);
            if spatial_node.title == "emit" {
                signal_definition.inputs = specs
                    .iter()
                    .map(|spec| PinSpec::new(&spec.name, &spec.data_type))
                    .collect();
            } else {
                signal_definition.outputs = specs
                    .iter()
                    .map(|spec| PinSpec::new(&spec.name, &spec.data_type))
                    .collect();
            }
            map_pins_to_definition(spatial_node, &signal_definition, &mut diagnostics, &[])
        } else if is_literal {
            let definition = definition.expect("checked");
            let data_outputs = filter_pins(spatial_node, PinKind::Data, PinSide::Output);
            literal_value = if data_outputs.len() == 1 {
                data_outputs[0].label.clone()
            } else {
                None
            };
            let literal_type = infer_literal_type(literal_value.as_deref().unwrap_or(""));
            let mut pins = Vec::new();
            pins.extend(map_exec_pins(
                &filter_pins(spatial_node, PinKind::Exec, PinSide::Input),
                &spatial_node.id,
                PinSide::Input,
                definition.exec.exec_in,
                0,
                &mut diagnostics,
            ));
            pins.extend(map_exec_pins(
                &filter_pins(spatial_node, PinKind::Exec, PinSide::Output),
                &spatial_node.id,
                PinSide::Output,
                definition.exec.exec_out,
                0,
                &mut diagnostics,
            ));
            let input_specs: Vec<Spec> = definition
                .inputs
                .iter()
                .map(|spec| Spec::new(&spec.name, &spec.data_type))
                .collect();
            pins.extend(map_data_pins(
                &filter_pins(spatial_node, PinKind::Data, PinSide::Input),
                &spatial_node.id,
                PinSide::Input,
                &input_specs,
                &mut diagnostics,
                &[],
            ));
            if data_outputs.len() != 1 {
                add_diag(
                    &mut diagnostics,
                    Severity::Error,
                    "data-output-count-mismatch",
                    format!(
                        "node '{}' has {} data output pin(s) but definition expects 1",
                        spatial_node.id,
                        data_outputs.len()
                    ),
                    Some(spatial_node.id.clone()),
                );
            }
            for (ordinal, pin) in data_outputs.iter().enumerate() {
                pins.push(CanvasPin {
                    id: pin.id.clone(),
                    kind: PinKind::Data,
                    side: PinSide::Output,
                    label: Some("value".into()),
                    data_type: Some(literal_type.clone()),
                    is_error: false,
                    ordinal,
                });
            }
            pins
        } else if is_dynamic_builtin && let Some(definition) = definition {
            map_dynamic_builtin_pins(
                spatial_node,
                definition,
                &mut diagnostics,
                variables,
                parsed_config.variable_name.as_deref(),
            )
        } else if let Some(definition) = definition {
            let mut extra_outputs = Vec::new();
            if parsed_config.expose_reference {
                extra_outputs.push(Spec::new("callable_ref", "callable"));
            }
            map_pins_to_definition(spatial_node, definition, &mut diagnostics, &extra_outputs)
        } else {
            fallback_pins(spatial_node)
        };

        let layout = layout_pins(&pins);
        let definition_kind = definition.map(|definition| definition.kind);
        let node_kind = match definition_kind {
            Some(NodeKind::Builtin) | Some(NodeKind::Primitive) => CanvasNodeKind::Builtin,
            Some(NodeKind::Script) => CanvasNodeKind::Script,
            Some(NodeKind::Graph) => CanvasNodeKind::Graph,
            None => CanvasNodeKind::Unresolved,
        };
        let is_event = spatial_node.title == "emit" || spatial_node.title == "listen";
        let is_variable = spatial_node.title == "var" || spatial_node.title == "var_set";
        let node = CanvasNode {
            id: spatial_node.id.clone(),
            title: spatial_node.title.clone(),
            kind: node_kind,
            definition: definition.cloned(),
            pins: pins.clone(),
            x: spatial_node.rect.x,
            y: spatial_node.rect.y,
            width: layout.width,
            height: layout.height,
            literal_value,
            event_name: if is_event { event_name } else { None },
            signal_id: if is_event { signal_id } else { None },
            event_mode: if spatial_node.title == "emit" {
                event_mode
            } else {
                None
            },
            expose_reference: definition
                .filter(|definition| definition.kind != NodeKind::Builtin)
                .map(|_| parsed_config.expose_reference),
            callable_frozen: definition
                .filter(|definition| definition.kind != NodeKind::Builtin)
                .map(|_| parsed_config.callable_frozen),
            variable_name: if is_variable {
                parsed_config.variable_name
            } else {
                None
            },
        };
        for pin in &node.pins {
            pin_info.insert(pin.id.clone(), (node.id.clone(), pin.clone()));
        }
        node_by_id.push(node);
    }

    let mut wires = Vec::new();
    for spatial_wire in &spatial.wires {
        let Some((source_node_id, source_pin)) = pin_info.get(&spatial_wire.source_pin_id) else {
            continue;
        };
        let Some((target_node_id, target_pin)) = pin_info.get(&spatial_wire.target_pin_id) else {
            continue;
        };
        wires.push(CanvasWire {
            id: spatial_wire.id.clone(),
            source_node_id: source_node_id.clone(),
            source_pin_id: source_pin.id.clone(),
            target_node_id: target_node_id.clone(),
            target_pin_id: target_pin.id.clone(),
            kind: source_pin.kind,
            is_error: source_pin.is_error || target_pin.is_error,
            data_type: if source_pin.kind == PinKind::Data {
                source_pin.data_type.clone()
            } else {
                None
            },
            waypoints: spatial_wire
                .waypoints
                .iter()
                .map(|point| WirePoint {
                    x: point.x,
                    y: point.y,
                })
                .collect(),
            style: spatial_wire.style,
        });
    }

    CanvasImportResult {
        graph: CanvasGraph {
            nodes: node_by_id,
            wires,
            comments: extraction.comments,
        },
        diagnostics,
    }
}

/// Load and import an Excalidraw file from disk. Convenience for the Phase 1
/// fixture app/tests; the host will own file IO later.
pub fn import_excalidraw_file(
    path: &std::path::Path,
    project: Option<&ProjectModel>,
    signals: &[GraphSignalDef],
    variables: &[GraphVariableDef],
) -> Result<CanvasImportResult, String> {
    let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    let raw: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    Ok(import_excalidraw_graph(&raw, project, signals, variables))
}

static SEED_COUNTER: AtomicI64 = AtomicI64::new(1000);

fn next_seed() -> i64 {
    SEED_COUNTER.fetch_add(1, Ordering::Relaxed) + 1
}

fn unique_id(base: &str, used: &mut HashSet<String>) -> String {
    if used.insert(base.to_string()) {
        return base.to_string();
    }
    let mut index = 1usize;
    loop {
        let candidate = format!("{base}-{index}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
        index += 1;
    }
}

fn common_element(
    id: &str,
    element_type: &str,
    stroke_color: &str,
    background_color: &str,
    index: usize,
    bound_elements: Option<Vec<Value>>,
) -> Map<String, Value> {
    let mut obj = Map::new();
    obj.insert("id".into(), json!(id));
    obj.insert("type".into(), json!(element_type));
    obj.insert("angle".into(), json!(0));
    obj.insert("strokeColor".into(), json!(stroke_color));
    obj.insert("backgroundColor".into(), json!(background_color));
    obj.insert("fillStyle".into(), json!("solid"));
    obj.insert("strokeWidth".into(), json!(2));
    obj.insert("strokeStyle".into(), json!("solid"));
    obj.insert("roughness".into(), json!(1));
    obj.insert("opacity".into(), json!(100));
    obj.insert("groupIds".into(), json!([]));
    obj.insert("frameId".into(), Value::Null);
    obj.insert("index".into(), json!(format!("a{index}")));
    obj.insert("roundness".into(), Value::Null);
    obj.insert("seed".into(), json!(next_seed()));
    obj.insert("version".into(), json!(1));
    obj.insert("versionNonce".into(), json!(next_seed() * 100));
    obj.insert("isDeleted".into(), json!(false));
    obj.insert(
        "boundElements".into(),
        bound_elements.map(Value::Array).unwrap_or(Value::Null),
    );
    obj.insert("updated".into(), json!(1));
    obj.insert("link".into(), Value::Null);
    obj.insert("locked".into(), json!(false));
    obj
}

#[allow(clippy::too_many_arguments)] // Serialization helper: all label geometry is call-site data.
fn push_label(
    elements: &mut Vec<Value>,
    used: &mut HashSet<String>,
    id_base: &str,
    text: &str,
    x: f32,
    y: f32,
    width: f32,
    index: usize,
) {
    let id = unique_id(id_base, used);
    let mut element = common_element(&id, "text", "#1e1e1e", "transparent", index, None);
    element.insert("x".into(), json!(x));
    element.insert("y".into(), json!(y));
    element.insert("width".into(), json!(width));
    element.insert("height".into(), json!(20));
    element.insert("text".into(), json!(text));
    element.insert("fontSize".into(), json!(13));
    element.insert("fontFamily".into(), json!(1));
    element.insert("textAlign".into(), json!("left"));
    element.insert("verticalAlign".into(), json!("top"));
    element.insert("containerId".into(), Value::Null);
    element.insert("originalText".into(), json!(text));
    element.insert("lineHeight".into(), json!(1.25));
    element.insert("autoResize".into(), json!(true));
    elements.push(Value::Object(element));
}

pub fn empty_excalidraw_document() -> Value {
    json!({
        "type": "excalidraw",
        "version": 2,
        "source": "https://excalidraw.com",
        "elements": [],
        "appState": { "gridSize": null, "viewBackgroundColor": "#ffffff" },
        "files": {}
    })
}

fn format_start_input_label(name: Option<&str>, data_type: Option<&str>) -> String {
    let name = name.unwrap_or("").trim();
    let data_type = data_type.unwrap_or("").trim();
    if !name.is_empty() && !data_type.is_empty() {
        format!("{name}: {data_type}")
    } else if !name.is_empty() {
        name.to_string()
    } else {
        data_type.to_string()
    }
}

/// Serialize a canvas graph back into a standard Excalidraw document,
/// mirroring `serializeCanvasGraph` in `src/lib/canvas/excalidraw.ts`.
pub fn serialize_canvas_graph(graph: &CanvasGraph) -> Value {
    let mut elements: Vec<Value> = Vec::new();
    let mut used: HashSet<String> = HashSet::new();
    for node in &graph.nodes {
        used.insert(node.id.clone());
        for pin in &node.pins {
            used.insert(pin.id.clone());
        }
    }
    for wire in &graph.wires {
        used.insert(wire.id.clone());
    }
    for comment in &graph.comments {
        used.insert(comment.id.clone());
    }
    let mut element_counter = 0usize;
    let mut next_index = || {
        let value = element_counter;
        element_counter += 1;
        value
    };

    let mut pin_elements: HashMap<String, usize> = HashMap::new();
    let mut pin_centers: HashMap<String, Vec2> = HashMap::new();

    for comment in &graph.comments {
        if comment.kind != "area" {
            continue;
        }
        let title_id = unique_id(&format!("{}__title", comment.id), &mut used);
        let bound = vec![json!({ "type": "text", "id": title_id })];
        let mut rect = common_element(
            &comment.id,
            "rectangle",
            &comment_stroke_color(comment),
            &comment_background_color(comment),
            next_index(),
            Some(bound),
        );
        rect.insert("x".into(), json!(comment.x));
        rect.insert("y".into(), json!(comment.y));
        rect.insert("width".into(), json!(comment.width));
        rect.insert("height".into(), json!(comment.height));
        rect.insert("roundness".into(), json!({ "type": 3 }));
        rect.insert("strokeStyle".into(), json!("dashed"));
        if comment.stick_to_nodes {
            rect.insert("groupIds".into(), json!([STICKY_AREA_GROUP_ID]));
        }
        elements.push(Value::Object(rect));
        let mut title = common_element(
            &title_id,
            "text",
            "#8a6a1f",
            "transparent",
            next_index(),
            None,
        );
        title.insert("x".into(), json!(comment.x + 10.0));
        title.insert("y".into(), json!(comment.y + 8.0));
        title.insert("width".into(), json!(40.0f32.max(comment.width - 20.0)));
        title.insert("height".into(), json!(24));
        title.insert("text".into(), json!(comment.text));
        title.insert("fontSize".into(), json!(15));
        title.insert("fontFamily".into(), json!(1));
        title.insert("textAlign".into(), json!("left"));
        title.insert("verticalAlign".into(), json!("top"));
        title.insert("containerId".into(), json!(comment.id));
        title.insert("originalText".into(), json!(comment.text));
        title.insert("lineHeight".into(), json!(1.25));
        title.insert("autoResize".into(), json!(true));
        elements.push(Value::Object(title));
    }

    for node in &graph.nodes {
        let measured = measure_node(&node.pins);
        let node_width = if node.width != 0.0 {
            node.width
        } else {
            measured.0
        };
        let node_height = if node.height != 0.0 {
            node.height
        } else {
            measured.1
        };
        let heading_id = unique_id(&format!("{}__title", node.id), &mut used);
        let mut config_obj = Map::new();
        if node.title == "emit" {
            if let Some(signal_id) = node.signal_id.as_deref().filter(|s| !s.is_empty()) {
                config_obj.insert("signal".into(), json!(signal_id));
            } else {
                config_obj.insert(
                    "event".into(),
                    json!(node.event_name.clone().unwrap_or_default()),
                );
            }
            let mode = match node.event_mode {
                Some(EventMode::Parallel) => "parallel",
                _ => "sequence",
            };
            config_obj.insert("mode".into(), json!(mode));
        } else if node.title == "listen" {
            if let Some(signal_id) = node.signal_id.as_deref().filter(|s| !s.is_empty()) {
                config_obj.insert("signal".into(), json!(signal_id));
            } else {
                config_obj.insert(
                    "event".into(),
                    json!(node.event_name.clone().unwrap_or_default()),
                );
            }
        } else if node
            .definition
            .as_ref()
            .is_some_and(|definition| definition.kind != NodeKind::Builtin)
        {
            if node.expose_reference == Some(true) {
                config_obj.insert("expose_reference".into(), json!(true));
                if node.callable_frozen == Some(false) {
                    config_obj.insert("frozen".into(), json!(false));
                }
            }
        } else if node.title == "var" || node.title == "var_set" {
            config_obj.insert(
                "variable".into(),
                json!(node.variable_name.clone().unwrap_or_default()),
            );
        }
        let has_config = !config_obj.is_empty();
        let config_id = if has_config {
            Some(unique_id(&format!("{}__config", node.id), &mut used))
        } else {
            None
        };
        let mut bound = vec![json!({ "type": "text", "id": heading_id })];
        if let Some(config_id) = &config_id {
            bound.push(json!({ "type": "text", "id": config_id }));
        }
        let mut rect = common_element(
            &node.id,
            "rectangle",
            "#1e1e1e",
            "#d0ebff",
            next_index(),
            Some(bound),
        );
        rect.insert("x".into(), json!(node.x));
        rect.insert("y".into(), json!(node.y));
        rect.insert("width".into(), json!(node_width));
        rect.insert("height".into(), json!(node_height));
        rect.insert("roundness".into(), json!({ "type": 3 }));
        elements.push(Value::Object(rect));
        let mut heading = common_element(
            &heading_id,
            "text",
            "#1e1e1e",
            "transparent",
            next_index(),
            None,
        );
        heading.insert("x".into(), json!(node.x));
        heading.insert("y".into(), json!(node.y + 7.0));
        heading.insert("width".into(), json!(node_width));
        heading.insert("height".into(), json!(24));
        heading.insert("text".into(), json!(node.title));
        heading.insert("fontSize".into(), json!(18));
        heading.insert("fontFamily".into(), json!(1));
        heading.insert("textAlign".into(), json!("center"));
        heading.insert("verticalAlign".into(), json!("top"));
        heading.insert("containerId".into(), json!(node.id));
        heading.insert("originalText".into(), json!(node.title));
        heading.insert("lineHeight".into(), json!(1.25));
        heading.insert("autoResize".into(), json!(true));
        elements.push(Value::Object(heading));
        if let Some(config_id) = &config_id {
            let event_config =
                serde_json::to_string(&Value::Object(config_obj)).unwrap_or_else(|_| "{}".into());
            let text = format!("{CONFIG_TEXT_PREFIX}{event_config}");
            let mut config = common_element(
                config_id,
                "text",
                "#7f8b96",
                "transparent",
                next_index(),
                None,
            );
            config.insert("x".into(), json!(node.x + 8.0));
            config.insert("y".into(), json!(node.y + node_height - 26.0));
            config.insert("width".into(), json!(40.0f32.max(node_width - 16.0)));
            config.insert("height".into(), json!(18));
            config.insert("text".into(), json!(text));
            config.insert("fontSize".into(), json!(9));
            config.insert("fontFamily".into(), json!(1));
            config.insert("textAlign".into(), json!("left"));
            config.insert("verticalAlign".into(), json!("top"));
            config.insert("containerId".into(), json!(node.id));
            config.insert("originalText".into(), json!(text));
            config.insert("lineHeight".into(), json!(1.2));
            config.insert("autoResize".into(), json!(true));
            elements.push(Value::Object(config));
        }

        let dir_id = unique_id(&format!("{}__dir", node.id), &mut used);
        let mut dir = common_element(
            &dir_id,
            "arrow",
            "#495057",
            "transparent",
            next_index(),
            None,
        );
        dir.insert("x".into(), json!(node.x + node_width / 2.0 - 20.0));
        dir.insert("y".into(), json!(node.y + node_height - 13.0));
        dir.insert("width".into(), json!(40));
        dir.insert("height".into(), json!(0));
        dir.insert("roundness".into(), json!({ "type": 2 }));
        dir.insert("points".into(), json!([[0, 0], [40, 0]]));
        dir.insert("lastCommittedPoint".into(), Value::Null);
        dir.insert("startBinding".into(), Value::Null);
        dir.insert("endBinding".into(), Value::Null);
        dir.insert("startArrowhead".into(), Value::Null);
        dir.insert("endArrowhead".into(), json!("arrow"));
        elements.push(Value::Object(dir));

        for pin in &node.pins {
            let Some(relative) = pin_relative_position(node, &pin.id) else {
                continue;
            };
            let center = Vec2::new(node.x + relative.x, node.y + relative.y);
            pin_centers.insert(pin.id.clone(), center);
            let element_type = if pin.kind == PinKind::Exec {
                "diamond"
            } else {
                "ellipse"
            };
            let mut pin_el = common_element(
                &pin.id,
                element_type,
                "#1e1e1e",
                "#ffffff",
                next_index(),
                None,
            );
            pin_el.insert("x".into(), json!(center.x - PIN_SIZE / 2.0));
            pin_el.insert("y".into(), json!(center.y - PIN_SIZE / 2.0));
            pin_el.insert("width".into(), json!(PIN_SIZE));
            pin_el.insert("height".into(), json!(PIN_SIZE));
            pin_elements.insert(pin.id.clone(), elements.len());
            elements.push(Value::Object(pin_el));
        }

        let place_pin_label = |elements: &mut Vec<Value>,
                               used: &mut HashSet<String>,
                               next_index: &mut dyn FnMut() -> usize,
                               pin: &CanvasPin,
                               text: &str,
                               width: f32| {
            let Some(center) = pin_centers.get(&pin.id).copied() else {
                return;
            };
            let mut label_x = if pin.side == PinSide::Input {
                center.x + PIN_SIZE / 2.0 + 6.0
            } else {
                center.x - PIN_SIZE / 2.0 - 6.0 - width
            };
            let min_x = node.x + 6.0;
            let max_x = node.x + node_width - width - 6.0;
            label_x = label_x.max(min_x).min(max_x);
            push_label(
                elements,
                used,
                &format!("{}__label", pin.id),
                text,
                label_x,
                center.y - 10.0,
                width,
                next_index(),
            );
        };

        for pin in &node.pins {
            if pin.kind != PinKind::Data {
                continue;
            }
            let text = if (node.title == "start" && pin.side == PinSide::Output)
                || (node.title == "return" && pin.side == PinSide::Input)
            {
                format_start_input_label(pin.label.as_deref(), pin.data_type.as_deref())
            } else if node.title == "literal" && pin.side == PinSide::Output {
                node.literal_value.clone().unwrap_or_default()
            } else {
                pin.label
                    .clone()
                    .unwrap_or_else(|| format!("pin_{}", pin.ordinal))
            };
            if text.is_empty() {
                continue;
            }
            let label_width = 12.0f32.max(text.chars().count() as f32 * 8.0);
            place_pin_label(
                &mut elements,
                &mut used,
                &mut next_index,
                pin,
                &text,
                label_width,
            );
        }
        let exec_inputs: Vec<CanvasPin> = sort_side_pins(&node.pins, PinSide::Input)
            .into_iter()
            .filter(|pin| pin.kind == PinKind::Exec)
            .collect();
        let exec_outputs: Vec<CanvasPin> = sort_side_pins(&node.pins, PinSide::Output)
            .into_iter()
            .filter(|pin| pin.kind == PinKind::Exec)
            .collect();
        if exec_inputs.len() > 1 {
            for (index, pin) in exec_inputs.iter().enumerate() {
                place_pin_label(
                    &mut elements,
                    &mut used,
                    &mut next_index,
                    pin,
                    &index.to_string(),
                    12.0,
                );
            }
        }
        if exec_outputs.len() > 1 {
            for (index, pin) in exec_outputs.iter().enumerate() {
                place_pin_label(
                    &mut elements,
                    &mut used,
                    &mut next_index,
                    pin,
                    &index.to_string(),
                    12.0,
                );
            }
        }
    }

    for wire in &graph.wires {
        let source_pin = graph
            .nodes
            .iter()
            .flat_map(|node| node.pins.iter())
            .find(|pin| pin.id == wire.source_pin_id);
        let target_pin = graph
            .nodes
            .iter()
            .flat_map(|node| node.pins.iter())
            .find(|pin| pin.id == wire.target_pin_id);
        let (Some(source_pin), Some(target_pin)) = (source_pin, target_pin) else {
            continue;
        };
        let (Some(source_center), Some(target_center)) = (
            pin_centers.get(&source_pin.id).copied(),
            pin_centers.get(&target_pin.id).copied(),
        ) else {
            continue;
        };
        let (Some(&source_el), Some(&target_el)) = (
            pin_elements.get(&source_pin.id),
            pin_elements.get(&target_pin.id),
        ) else {
            continue;
        };
        let waypoints: Vec<Vec2> = wire
            .waypoints
            .iter()
            .map(|point| Vec2::new(point.x, point.y))
            .collect();
        let route_points: Vec<Vec2> = if wire.style == WireStyle::Orthogonal {
            orthogonal_route(source_center, &waypoints, target_center)
        } else {
            let mut points = Vec::with_capacity(waypoints.len() + 2);
            points.push(source_center);
            points.extend_from_slice(&waypoints);
            points.push(target_center);
            points
        };
        let min_x = route_points
            .iter()
            .map(|point| point.x)
            .fold(f32::INFINITY, f32::min);
        let min_y = route_points
            .iter()
            .map(|point| point.y)
            .fold(f32::INFINITY, f32::min);
        let max_x = route_points
            .iter()
            .map(|point| point.x)
            .fold(f32::NEG_INFINITY, f32::max);
        let max_y = route_points
            .iter()
            .map(|point| point.y)
            .fold(f32::NEG_INFINITY, f32::max);
        let width = max_x - min_x;
        let height = max_y - min_y;
        let stroke_color = if wire.is_error {
            "#e03131"
        } else if wire.kind == PinKind::Exec {
            "#495057"
        } else {
            "#1971c2"
        };
        let local_points: Vec<[f32; 2]> = route_points
            .iter()
            .map(|point| [point.x - min_x, point.y - min_y])
            .collect();
        let mut fixed_segments: Vec<Value> = Vec::new();
        if wire.style == WireStyle::Orthogonal && !waypoints.is_empty() && local_points.len() >= 4 {
            for point_index in 2..=local_points.len() - 2 {
                fixed_segments.push(json!({
                    "index": point_index,
                    "start": local_points[point_index - 1],
                    "end": local_points[point_index],
                }));
            }
        }
        let mut wire_el = common_element(
            &wire.id,
            "arrow",
            stroke_color,
            "transparent",
            next_index(),
            None,
        );
        wire_el.insert("x".into(), json!(min_x));
        wire_el.insert("y".into(), json!(min_y));
        wire_el.insert("width".into(), json!(width));
        wire_el.insert("height".into(), json!(height));
        wire_el.insert(
            "roundness".into(),
            if wire.style == WireStyle::Curved {
                json!({ "type": 2 })
            } else {
                Value::Null
            },
        );
        wire_el.insert("points".into(), json!(local_points));
        wire_el.insert(
            "customData".into(),
            json!({ "saberWireStyle": wire.style.label() }),
        );
        let elbowed = wire.style == WireStyle::Orthogonal;
        wire_el.insert("elbowed".into(), json!(elbowed));
        if elbowed {
            wire_el.insert(
                "fixedSegments".into(),
                if fixed_segments.is_empty() {
                    Value::Null
                } else {
                    Value::Array(fixed_segments)
                },
            );
            wire_el.insert("startIsSpecial".into(), Value::Null);
            wire_el.insert("endIsSpecial".into(), Value::Null);
        }
        wire_el.insert("lastCommittedPoint".into(), Value::Null);
        wire_el.insert(
            "startBinding".into(),
            json!({ "elementId": source_pin.id, "focus": 0, "gap": 0 }),
        );
        wire_el.insert(
            "endBinding".into(),
            json!({ "elementId": target_pin.id, "focus": 0, "gap": 0 }),
        );
        wire_el.insert("startArrowhead".into(), Value::Null);
        wire_el.insert("endArrowhead".into(), json!("arrow"));
        elements.push(Value::Object(wire_el));

        for pin_el_index in [source_el, target_el] {
            if let Some(Value::Object(obj)) = elements.get_mut(pin_el_index) {
                let entry = obj
                    .entry("boundElements")
                    .or_insert_with(|| Value::Array(Vec::new()));
                if !entry.is_array() {
                    *entry = Value::Array(Vec::new());
                }
                if let Value::Array(bound) = entry {
                    bound.push(json!({ "type": "arrow", "id": wire.id }));
                }
            }
        }
    }

    for comment in &graph.comments {
        if comment.kind != "label" {
            continue;
        }
        let mut el = common_element(
            &comment.id,
            "text",
            &comment_stroke_color(comment),
            &comment_background_color(comment),
            next_index(),
            None,
        );
        el.insert("x".into(), json!(comment.x));
        el.insert("y".into(), json!(comment.y));
        el.insert("width".into(), json!(comment.width));
        el.insert("height".into(), json!(comment.height));
        el.insert("text".into(), json!(comment.text));
        el.insert("fontSize".into(), json!(14));
        el.insert("fontFamily".into(), json!(1));
        el.insert("textAlign".into(), json!("left"));
        el.insert("verticalAlign".into(), json!("top"));
        el.insert("containerId".into(), Value::Null);
        el.insert("originalText".into(), json!(comment.text));
        el.insert("lineHeight".into(), json!(1.3));
        el.insert("autoResize".into(), json!(true));
        if comment.background_color.is_some() && !comment_has_default_background(comment) {
            el.insert("background".into(), json!(true));
        }
        elements.push(Value::Object(el));
    }

    json!({
        "type": "excalidraw",
        "version": 2,
        "source": "https://excalidraw.com",
        "elements": elements,
        "appState": { "gridSize": null, "viewBackgroundColor": "#ffffff" },
        "files": {}
    })
}

/// Collect the titles of graph nodes in an Excalidraw document in document order.
pub fn excalidraw_node_titles(raw: &str) -> Result<Vec<String>, String> {
    let value: Value =
        serde_json::from_str(raw).map_err(|error| format!("Invalid Excalidraw JSON: {error}"))?;
    let elements = parse_excalidraw_scene(&value)?;
    let extracted = extract_spatial(&elements);
    let Some(spatial) = extracted.spatial else {
        let messages: Vec<String> = extracted
            .diagnostics
            .into_iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .map(|diagnostic| diagnostic.message)
            .collect();
        return Err(if messages.is_empty() {
            "Could not extract graph nodes from Excalidraw document".into()
        } else {
            messages.join("; ")
        });
    };
    Ok(spatial.nodes.into_iter().map(|node| node.title).collect())
}

/// Rename every graph node whose title matches `old_title`, updating its bound
/// title text element(s). Non-node text (comments, labels) is left untouched.
pub fn rename_excalidraw_node_title(
    raw: &str,
    old_title: &str,
    new_title: &str,
) -> Result<Option<(String, usize)>, String> {
    if old_title == new_title {
        return Ok(None);
    }
    let mut value: Value =
        serde_json::from_str(raw).map_err(|error| format!("Invalid Excalidraw JSON: {error}"))?;
    let elements = parse_excalidraw_scene(&value)?;
    let extracted = extract_spatial(&elements);
    let Some(spatial) = extracted.spatial else {
        let messages: Vec<String> = extracted
            .diagnostics
            .into_iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .map(|diagnostic| diagnostic.message)
            .collect();
        return Err(if messages.is_empty() {
            "Could not extract graph nodes from Excalidraw document".into()
        } else {
            messages.join("; ")
        });
    };
    let matching_ids: HashSet<String> = spatial
        .nodes
        .iter()
        .filter(|node| node.title.trim() == old_title)
        .map(|node| node.id.clone())
        .collect();
    if matching_ids.is_empty() {
        return Ok(None);
    }
    let mut title_text_ids: HashSet<String> = HashSet::new();
    for shape in elements.iter().filter_map(|element| match element {
        SceneElement::Shape(shape)
            if shape.shape_type == ShapeType::Rectangle && matching_ids.contains(&shape.id) =>
        {
            Some(shape)
        }
        _ => None,
    }) {
        for bound in &shape.bound_elements {
            if bound.r#type != "text" {
                continue;
            }
            if let Some(SceneElement::Text(text)) = elements.iter().find(|element| match element {
                SceneElement::Text(text) => text.id == bound.id,
                _ => false,
            }) && text.container_id.as_deref() == Some(shape.id.as_str())
                && !text.text.trim().starts_with(CONFIG_TEXT_PREFIX)
            {
                title_text_ids.insert(text.id.clone());
            }
        }
    }
    let Some(raw_elements) = value.get_mut("elements").and_then(Value::as_array_mut) else {
        return Err("Excalidraw document has no elements array".into());
    };
    for element in raw_elements {
        let Some(obj) = element.as_object_mut() else {
            continue;
        };
        let Some(id) = obj.get("id").and_then(Value::as_str) else {
            continue;
        };
        if !title_text_ids.contains(id) || obj.get("type").and_then(Value::as_str) != Some("text") {
            continue;
        }
        obj.insert("text".into(), Value::String(new_title.to_string()));
        obj.insert("originalText".into(), Value::String(new_title.to_string()));
    }
    let renamed_nodes = matching_ids.len();
    let serialized = serde_json::to_string_pretty(&value)
        .map_err(|error| format!("Could not serialize Excalidraw JSON: {error}"))?;
    Ok(Some((format!("{serialized}\n"), renamed_nodes)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::NODE_WIDTH;
    use crate::catalog::load_project_from_dir;

    fn fixture_root() -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../tests/fixtures/project")
    }

    #[test]
    fn imports_reference_fixture_with_project_catalog() {
        let root = fixture_root();
        let project = load_project_from_dir(&root);
        let result =
            import_excalidraw_file(&root.join("reference.excalidraw"), Some(&project), &[], &[])
                .unwrap();
        assert!(
            result.diagnostics.is_empty(),
            "diagnostics: {:?}",
            result.diagnostics
        );
        assert_eq!(result.graph.nodes.len(), 4);
        assert_eq!(result.graph.wires.len(), 4);
        let titles: Vec<&str> = result
            .graph
            .nodes
            .iter()
            .map(|node| node.title.as_str())
            .collect();
        assert_eq!(titles, vec!["start", "source", "increment", "print"]);
        let increment = result
            .graph
            .nodes
            .iter()
            .find(|node| node.title == "increment")
            .unwrap();
        assert_eq!(increment.kind, CanvasNodeKind::Script);
        assert_eq!(increment.pins.len(), 4);
        let increment_x = increment
            .pins
            .iter()
            .find(|pin| pin.id == "pin-increment-x")
            .unwrap();
        assert_eq!(increment_x.label.as_deref(), Some("x"));
        assert_eq!(increment_x.data_type.as_deref(), Some("int"));
        assert_eq!(increment_x.side, PinSide::Input);
        assert_eq!(increment.width, NODE_WIDTH);
        let source_wire = result
            .graph
            .wires
            .iter()
            .find(|wire| wire.id == "wire-source-x")
            .unwrap();
        assert_eq!(source_wire.style, WireStyle::Curved);
        assert!(source_wire.waypoints.is_empty());
        assert_eq!(source_wire.kind, PinKind::Data);
        assert_eq!(source_wire.data_type.as_deref(), Some("int"));
    }

    #[test]
    fn imports_branch_fixture() {
        let root = fixture_root();
        let project = load_project_from_dir(&root);
        let result =
            import_excalidraw_file(&root.join("branch.excalidraw"), Some(&project), &[], &[])
                .unwrap();
        assert!(
            result.diagnostics.is_empty(),
            "diagnostics: {:?}",
            result.diagnostics
        );
        assert_eq!(result.graph.nodes.len(), 8);
        assert_eq!(result.graph.wires.len(), 9);
        let branch = result
            .graph
            .nodes
            .iter()
            .find(|node| node.title == "branch")
            .unwrap();
        assert_eq!(branch.pins.len(), 4);
        assert_eq!(branch.height, 38.0 + 2.0 * 28.0 + 10.0);
    }

    #[test]
    fn reference_fixture_roundtrips_through_serializer() {
        let root = fixture_root();
        let project = load_project_from_dir(&root);
        let first =
            import_excalidraw_file(&root.join("reference.excalidraw"), Some(&project), &[], &[])
                .unwrap();
        let doc = serialize_canvas_graph(&first.graph);
        let second = import_excalidraw_graph(&doc, Some(&project), &[], &[]);
        assert!(
            second.diagnostics.is_empty(),
            "round-trip diagnostics: {:?}",
            second.diagnostics
        );
        assert_eq!(first.graph.nodes, second.graph.nodes);
        assert_eq!(first.graph.wires, second.graph.wires);
        assert_eq!(first.graph.comments, second.graph.comments);
    }

    #[test]
    fn wire_style_roundtrips_and_legacy_arrows_default_to_curved() {
        let root = fixture_root();
        let project = load_project_from_dir(&root);
        let mut first =
            import_excalidraw_file(&root.join("reference.excalidraw"), Some(&project), &[], &[])
                .unwrap();
        first.graph.wires[0].style = WireStyle::Straight;
        first.graph.wires[0].waypoints = vec![WirePoint { x: 12.0, y: 34.0 }];
        first.graph.wires[1].style = WireStyle::Orthogonal;
        first.graph.wires[2].style = WireStyle::Curved;
        let doc = serialize_canvas_graph(&first.graph);
        let second = import_excalidraw_graph(&doc, Some(&project), &[], &[]);
        assert!(
            second.diagnostics.is_empty(),
            "diagnostics: {:?}",
            second.diagnostics
        );
        assert_eq!(second.graph.wires[0].style, WireStyle::Straight);
        assert_eq!(
            second.graph.wires[0].waypoints,
            first.graph.wires[0].waypoints
        );
        assert_eq!(second.graph.wires[1].style, WireStyle::Orthogonal);
        assert_eq!(second.graph.wires[2].style, WireStyle::Curved);

        // Files written by the Svelte/Tauri app have no customData marker.
        let mut legacy =
            import_excalidraw_file(&root.join("reference.excalidraw"), Some(&project), &[], &[])
                .unwrap();
        assert_eq!(legacy.graph.wires[0].style, WireStyle::Curved);
        legacy.graph.wires[0].style = WireStyle::Straight;
        let doc = serialize_canvas_graph(&legacy.graph);
        let mut wire_count = 0usize;
        for element in doc["elements"].as_array().unwrap() {
            if element["type"] == "arrow"
                && element["id"]
                    .as_str()
                    .is_some_and(|id| id.starts_with("wire"))
            {
                wire_count += 1;
                assert!(element.get("elbowed").is_some());
                let expected = if element["id"] == legacy.graph.wires[0].id.as_str() {
                    "straight"
                } else {
                    "curved"
                };
                assert_eq!(element["customData"]["saberWireStyle"], expected);
            }
        }
        assert_eq!(wire_count, legacy.graph.wires.len());
    }

    #[test]
    fn branch_fixture_roundtrips_through_serializer() {
        let root = fixture_root();
        let project = load_project_from_dir(&root);
        let first =
            import_excalidraw_file(&root.join("branch.excalidraw"), Some(&project), &[], &[])
                .unwrap();
        let doc = serialize_canvas_graph(&first.graph);
        let second = import_excalidraw_graph(&doc, Some(&project), &[], &[]);
        assert!(
            second.diagnostics.is_empty(),
            "round-trip diagnostics: {:?}",
            second.diagnostics
        );
        assert_eq!(first.graph.nodes, second.graph.nodes);
        assert_eq!(first.graph.wires, second.graph.wires);
    }
}
