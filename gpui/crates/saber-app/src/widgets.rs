use super::*;

struct TooltipView {
    label: gpui::SharedString,
}

impl Render for TooltipView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .max_w(px(260.0))
            .px_2()
            .py_1()
            .child(chamfer_surface(
                Some(rgb(PANEL_ALT)),
                Some((1.0, rgb(BORDER))),
                4.0,
            ))
            .font_family(ui_font_family())
            .text_size(font_px(10.0))
            .text_color(rgb(TEXT))
            .child(self.label.clone())
    }
}

pub(crate) fn tooltip_builder(
    text: impl Into<gpui::SharedString>,
) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView + 'static {
    let label = text.into();
    move |_window, cx| {
        cx.new(|_| TooltipView {
            label: label.clone(),
        })
        .into()
    }
}

pub(crate) fn render_field_parts(value: &str, cursor: usize) -> (String, String) {
    let cursor = clamp_cursor(value, cursor);
    (value[..cursor].to_string(), value[cursor..].to_string())
}
pub(crate) fn render_modal_field(label: &str, field: &TextField, active: bool) -> AnyElement {
    let (before, after) = render_field_parts(&field.value, field.cursor);
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .text_size(font_px(11.0))
                .text_color(rgb(MUTED))
                .child(label.to_string()),
        )
        .child(
            div()
                .w_full()
                .px_2()
                .py_1()
                .relative()
                .child(chamfer_surface(
                    Some(rgb(CANVAS)),
                    Some((1.0, if active { rgb(ACCENT) } else { rgb(BORDER) })),
                    4.0,
                ))
                .font_family(code_font_family())
                .text_size(font_px(12.0))
                .text_color(rgb(TEXT))
                .child(format!("{before}▌{after}")),
        )
        .into_any_element()
}

pub(crate) fn input_box(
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
        .relative()
        .child(chamfer_surface(
            Some(rgb(CANVAS)),
            Some((1.0, rgb(if focused { ACCENT } else { BORDER }))),
            4.0,
        ))
        .font_family(code_font_family())
        .text_size(font_px(11.0))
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

pub(crate) fn setting_row(label: &'static str, value: String) -> AnyElement {
    div()
        .flex()
        .justify_between()
        .gap_3()
        .text_size(font_px(11.0))
        .child(div().text_color(rgb(MUTED)).child(label))
        .child(div().min_w_0().text_color(rgb(TEXT)).child(value))
        .into_any_element()
}

pub(crate) fn format_check_result(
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

/// Build a chamfered polygon path (all four corners cut at 45 degrees).
fn build_chamfer_path(
    bounds: Bounds<Pixels>,
    cut: f32,
    inset: f32,
    stroke_width: Option<f32>,
) -> Option<gpui::Path> {
    let left = bounds.origin.x.as_f32() + inset;
    let top = bounds.origin.y.as_f32() + inset;
    let right = bounds.origin.x.as_f32() + bounds.size.width.as_f32() - inset;
    let bottom = bounds.origin.y.as_f32() + bounds.size.height.as_f32() - inset;
    if right <= left || bottom <= top {
        return None;
    }
    let cut = cut
        .max(0.0)
        .min((right - left) * 0.5)
        .min((bottom - top) * 0.5);
    let mut builder = match stroke_width {
        Some(width) => PathBuilder::stroke(px(width)),
        None => PathBuilder::fill(),
    };
    builder.move_to(point(px(left + cut), px(top)));
    builder.line_to(point(px(right - cut), px(top)));
    builder.line_to(point(px(right), px(top + cut)));
    builder.line_to(point(px(right), px(bottom - cut)));
    builder.line_to(point(px(right - cut), px(bottom)));
    builder.line_to(point(px(left + cut), px(bottom)));
    builder.line_to(point(px(left), px(bottom - cut)));
    builder.line_to(point(px(left), px(top + cut)));
    builder.close();
    builder.build().ok()
}

/// Build a rectangle whose top corners are chamfered and bottom corners are square.
fn build_top_chamfer_path(
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    cut: f32,
) -> Option<gpui::Path> {
    if right <= left || bottom <= top {
        return None;
    }
    let cut = cut.max(0.0).min((right - left) * 0.5).min(bottom - top);
    let mut builder = PathBuilder::fill();
    builder.move_to(point(px(left + cut), px(top)));
    builder.line_to(point(px(right - cut), px(top)));
    builder.line_to(point(px(right), px(top + cut)));
    builder.line_to(point(px(right), px(bottom)));
    builder.line_to(point(px(left), px(bottom)));
    builder.line_to(point(px(left), px(top + cut)));
    builder.close();
    builder.build().ok()
}

fn paint_chamfer(
    bounds: Bounds<Pixels>,
    cut: f32,
    fill: Option<Rgba>,
    border: Option<(f32, Rgba)>,
    window: &mut Window,
) {
    if let Some(fill) = fill
        && let Some(path) = build_chamfer_path(bounds, cut, 0.0, None)
    {
        window.paint_path(path, fill);
    }
    if let Some((width, color)) = border
        && let Some(path) = build_chamfer_path(bounds, cut, width / 2.0, Some(width))
    {
        window.paint_path(path, color);
    }
}

/// Absolute chamfered background/border layer for any container.
pub(crate) fn chamfer_surface(
    fill: Option<Rgba>,
    border: Option<(f32, Rgba)>,
    cut: f32,
) -> AnyElement {
    panel_surface(fill, None, border, cut)
}

/// Absolute surface for a tab whose top two corners are chamfered at 45
/// degrees while the bottom edge stays square.
pub(crate) fn top_chamfer_tab_surface(
    fill: Option<Rgba>,
    top_border: Option<(f32, Rgba)>,
    right_border: Option<(f32, Rgba)>,
    cut: f32,
) -> AnyElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let left = bounds.origin.x.as_f32();
            let top = bounds.origin.y.as_f32();
            let right = left + bounds.size.width.as_f32();
            let bottom = top + bounds.size.height.as_f32();
            if right <= left || bottom <= top {
                return;
            }
            let cut = cut.max(0.0).min((right - left) * 0.5).min(bottom - top);
            if let Some(fill) = fill
                && let Some(path) = build_top_chamfer_path(left, top, right, bottom, cut)
            {
                window.paint_path(path, fill);
            }
            if let Some((width, color)) = top_border {
                let inset = width * 0.5;
                let l = left + inset;
                let t = top + inset;
                let r = right - inset;
                let b = bottom - inset;
                let c = (cut - inset).max(0.0).min((r - l) * 0.5).min(b - t);
                let mut builder = PathBuilder::stroke(px(width));
                builder.move_to(point(px(l), px(t + c)));
                builder.line_to(point(px(l + c), px(t)));
                builder.line_to(point(px(r - c), px(t)));
                builder.line_to(point(px(r), px(t + c)));
                if let Ok(path) = builder.build() {
                    window.paint_path(path, color);
                }
            }
            if let Some((width, color)) = right_border {
                let inset = width * 0.5;
                let x = right - inset;
                let y_top = top + cut;
                let y_bottom = bottom - inset;
                if y_bottom > y_top {
                    let mut builder = PathBuilder::stroke(px(width));
                    builder.move_to(point(px(x), px(y_top)));
                    builder.line_to(point(px(x), px(y_bottom)));
                    if let Ok(path) = builder.build() {
                        window.paint_path(path, color);
                    }
                }
            }
        },
    )
    .absolute()
    .left_0()
    .top_0()
    .size_full()
    .into_any_element()
}

/// Absolute chamfered panel layer with an optional chamfered top header band.
pub(crate) fn panel_surface(
    fill: Option<Rgba>,
    header: Option<(Rgba, f32)>,
    border: Option<(f32, Rgba)>,
    cut: f32,
) -> AnyElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            paint_chamfer(bounds, cut, fill, None, window);
            if let Some((header_fill, header_height)) = header {
                let inset = border.map(|(width, _)| width).unwrap_or(0.0);
                let left = bounds.origin.x.as_f32() + inset;
                let top = bounds.origin.y.as_f32() + inset;
                let right = bounds.origin.x.as_f32() + bounds.size.width.as_f32() - inset;
                let bottom = (top + header_height)
                    .min(bounds.origin.y.as_f32() + bounds.size.height.as_f32() - inset);
                if let Some(path) =
                    build_top_chamfer_path(left, top, right, bottom, (cut - inset).max(0.0))
                {
                    window.paint_path(path, header_fill);
                }
            }
            if let Some((width, color)) = border
                && let Some(path) = build_chamfer_path(bounds, cut, width / 2.0, Some(width))
            {
                window.paint_path(path, color);
            }
        },
    )
    .absolute()
    .left_0()
    .top_0()
    .size_full()
    .into_any_element()
}

/// Track the comment whose bounds are currently hovered so edit/delete affordances
/// can be revealed without disturbing the shared button hover state.
pub(crate) fn comment_hover_listener(
    cx: &mut Context<SaberApp>,
    id: impl Into<String>,
) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
    let id = id.into();
    cx.listener(move |app, hovered: &bool, _window, cx| {
        if *hovered {
            if app.hovered_comment.as_deref() != Some(id.as_str()) {
                app.hovered_comment = Some(id.clone());
                cx.notify();
            }
        } else if app.hovered_comment.as_deref() == Some(id.as_str()) {
            app.hovered_comment = None;
            cx.notify();
        }
    })
}

/// Paint a resize bracket that follows a chamfered bottom-right corner.
pub(crate) fn chamfer_resize_handle(
    cut: f32,
    inset: f32,
    stroke_width: f32,
    color: Rgba,
) -> AnyElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let width = bounds.size.width.as_f32();
            let height = bounds.size.height.as_f32();
            let right = bounds.origin.x.as_f32() + width - inset;
            let bottom = bounds.origin.y.as_f32() + height - inset;
            let cut = cut.max(0.0).min(width * 0.5).min(height * 0.5);
            let arm = (width - cut - inset).clamp(0.0, 8.0);
            if cut <= 0.0 || arm <= 0.0 {
                return;
            }
            let mut builder = PathBuilder::stroke(px(stroke_width));
            builder.move_to(point(px(right), px(bottom - cut - arm)));
            builder.line_to(point(px(right), px(bottom - cut)));
            builder.line_to(point(px(right - cut), px(bottom)));
            builder.line_to(point(px(right - cut - arm), px(bottom)));
            if let Ok(path) = builder.build() {
                window.paint_path(path, color);
            }
        },
    )
    .absolute()
    .left_0()
    .top_0()
    .size_full()
    .into_any_element()
}

/// Update the shared hovered-control id so canvas-painted chamfer surfaces can
/// reflect hover styling with a normal GPUI repaint.
pub(crate) fn hover_listener(
    cx: &mut Context<SaberApp>,
    id: impl Into<String>,
) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
    let id = id.into();
    cx.listener(move |app, hovered: &bool, _window, cx| {
        let changed = if *hovered {
            app.hovered_control.as_deref() != Some(id.as_str())
        } else {
            app.hovered_control.as_deref() == Some(id.as_str())
        };
        if *hovered {
            app.hovered_control = Some(id.clone());
        } else if app.hovered_control.as_deref() == Some(id.as_str()) {
            app.hovered_control = None;
        }
        if changed {
            cx.notify();
        }
    })
}

pub(crate) fn wire_points(graph: &CanvasGraph, wire: &saber_core::canvas::CanvasWire) -> Vec<Vec2> {
    wire_anchor_points(graph, wire)
}

fn trace_pin_shape(
    builder: &mut PathBuilder,
    kind: PinKind,
    center_x: f32,
    center_y: f32,
    radius: f32,
) {
    match kind {
        PinKind::Exec => {
            // Diamond with clipped/chamfered tips, matching the Excalidraw port shape.
            let cut = 0.14f32;
            let diamond = radius / (1.0 - cut);
            let inner = diamond * cut;
            let outer = diamond * (1.0 - cut);
            let points = [
                (center_x - outer, center_y - inner),
                (center_x - inner, center_y - outer),
                (center_x + inner, center_y - outer),
                (center_x + outer, center_y - inner),
                (center_x + outer, center_y + inner),
                (center_x + inner, center_y + outer),
                (center_x - inner, center_y + outer),
                (center_x - outer, center_y + inner),
            ];
            builder.move_to(point(px(points[0].0), px(points[0].1)));
            for &(x, y) in &points[1..] {
                builder.line_to(point(px(x), px(y)));
            }
            builder.close();
        }
        PinKind::Data => {
            let kappa = radius * 0.552_284_8;
            builder.move_to(point(px(center_x + radius), px(center_y)));
            builder.cubic_bezier_to(
                point(px(center_x), px(center_y + radius)),
                point(px(center_x + radius), px(center_y + kappa)),
                point(px(center_x + kappa), px(center_y + radius)),
            );
            builder.cubic_bezier_to(
                point(px(center_x - radius), px(center_y)),
                point(px(center_x - kappa), px(center_y + radius)),
                point(px(center_x - radius), px(center_y + kappa)),
            );
            builder.cubic_bezier_to(
                point(px(center_x), px(center_y - radius)),
                point(px(center_x - radius), px(center_y - kappa)),
                point(px(center_x - kappa), px(center_y - radius)),
            );
            builder.cubic_bezier_to(
                point(px(center_x + radius), px(center_y)),
                point(px(center_x + kappa), px(center_y - radius)),
                point(px(center_x + radius), px(center_y - kappa)),
            );
            builder.close();
        }
    }
}

/// Paint a raised connected pin or recessed disconnected pin.
pub(crate) fn pin_surface(kind: PinKind, connected: bool, color: Rgba) -> AnyElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let width = bounds.size.width.as_f32();
            let height = bounds.size.height.as_f32();
            let size = width.min(height).max(1.0);
            let center_x = bounds.origin.x.as_f32() + width * 0.5;
            let center_y = bounds.origin.y.as_f32() + height * 0.5;
            let radius = size * if connected { 0.33 } else { 0.30 };

            if connected {
                let halo = Rgba {
                    r: color.r,
                    g: color.g,
                    b: color.b,
                    a: 0.24,
                };
                let mut halo_builder = PathBuilder::fill();
                trace_pin_shape(&mut halo_builder, kind, center_x, center_y, radius * 1.38);
                if let Ok(path) = halo_builder.build() {
                    window.paint_path(path, halo);
                }
            }

            let fill = if connected { color } else { rgb(CANVAS) };
            let mut fill_builder = PathBuilder::fill();
            trace_pin_shape(&mut fill_builder, kind, center_x, center_y, radius);
            if let Ok(path) = fill_builder.build() {
                window.paint_path(path, fill);
            }

            let (stroke_width, stroke_color) = if connected {
                ((size * 0.09).clamp(0.8, 1.6), rgb(NODE_BG))
            } else {
                ((size * 0.14).clamp(1.2, 2.2), color)
            };
            let mut stroke_builder = PathBuilder::stroke(px(stroke_width));
            trace_pin_shape(&mut stroke_builder, kind, center_x, center_y, radius);
            if let Ok(path) = stroke_builder.build() {
                window.paint_path(path, stroke_color);
            }
        },
    )
    .absolute()
    .left_0()
    .top_0()
    .size_full()
    .into_any_element()
}

pub(crate) fn wire_style_for_config(style: EdgeStyle) -> WireStyle {
    match style {
        EdgeStyle::Straight => WireStyle::Straight,
        EdgeStyle::Curved => WireStyle::Curved,
        EdgeStyle::Orthogonal => WireStyle::Orthogonal,
    }
}

/// Paint one graph wire in window coordinates using the shared viewport and
/// wire-style path geometry.
pub(crate) fn paint_graph_wire(
    window: &mut Window,
    origin: Point<Pixels>,
    viewport: &Viewport,
    graph: &CanvasGraph,
    wire: &saber_core::canvas::CanvasWire,
    selected: bool,
    edge_severity: &HashMap<String, Severity>,
) {
    let color = if selected {
        rgb(0xc4d4ff)
    } else {
        match edge_severity.get(&wire.id) {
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
    match wire.style {
        WireStyle::Straight => {
            let points = wire_points(graph, wire);
            if let Some(first) = points.first() {
                let first = viewport.world_to_screen(*first);
                builder.move_to(point(origin.x + px(first.x), origin.y + px(first.y)));
                for point_world in points.iter().skip(1) {
                    let screen = viewport.world_to_screen(*point_world);
                    builder.line_to(point(origin.x + px(screen.x), origin.y + px(screen.y)));
                }
            }
        }
        WireStyle::Curved => {
            let segments = wire_segments(graph, wire);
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
        WireStyle::Orthogonal => {
            let points = wire_points(graph, wire);
            if points.len() >= 2 {
                let source = points[0];
                let target = *points.last().expect("at least two points");
                add_elbow_path_to_builder(
                    &mut builder,
                    origin,
                    viewport,
                    source,
                    &points[1..points.len() - 1],
                    target,
                );
            }
        }
    }
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

pub(crate) fn add_elbow_path_to_builder(
    builder: &mut PathBuilder,
    origin: Point<Pixels>,
    viewport: &Viewport,
    source: Vec2,
    waypoints: &[Vec2],
    target: Vec2,
) {
    let Some(path) = elbow_path_from_anchors(source, waypoints, target, ELBOW_CORNER_RADIUS) else {
        return;
    };
    let start = viewport.world_to_screen(path.start);
    builder.move_to(point(origin.x + px(start.x), origin.y + px(start.y)));
    for segment in path.segments {
        match segment {
            ElbowSegment::Line(to) => {
                let screen = viewport.world_to_screen(to);
                builder.line_to(point(origin.x + px(screen.x), origin.y + px(screen.y)));
            }
            ElbowSegment::Quad { control, to } => {
                let control_screen = viewport.world_to_screen(control);
                let end_screen = viewport.world_to_screen(to);
                builder.curve_to(
                    point(origin.x + px(end_screen.x), origin.y + px(end_screen.y)),
                    point(
                        origin.x + px(control_screen.x),
                        origin.y + px(control_screen.y),
                    ),
                );
            }
        }
    }
}
