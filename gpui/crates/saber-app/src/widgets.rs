use super::*;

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
                .text_size(px(11.0))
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
                .text_size(px(12.0))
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

pub(crate) fn folder_icon(color: Rgba) -> AnyElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let x = bounds.origin.x.as_f32();
            let y = bounds.origin.y.as_f32();
            let mut builder = PathBuilder::fill();
            builder.move_to(point(px(x + 1.0), px(y + 3.0)));
            builder.line_to(point(px(x + 6.0), px(y + 3.0)));
            builder.line_to(point(px(x + 7.5), px(y + 4.5)));
            builder.line_to(point(px(x + 13.0), px(y + 4.5)));
            builder.line_to(point(px(x + 13.0), px(y + 12.0)));
            builder.line_to(point(px(x + 1.0), px(y + 12.0)));
            builder.close();
            if let Ok(path) = builder.build() {
                window.paint_path(path, color);
            }
        },
    )
    .w(px(14.0))
    .h(px(13.0))
    .flex_none()
    .into_any_element()
}

pub(crate) fn file_icon(kind: &str, color: Rgba) -> AnyElement {
    let kind = kind.to_string();
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let x = bounds.origin.x.as_f32();
            let y = bounds.origin.y.as_f32();
            let mut builder = PathBuilder::stroke(px(1.2));
            builder.move_to(point(px(x + 3.5), px(y + 1.0)));
            builder.line_to(point(px(x + 8.5), px(y + 1.0)));
            builder.line_to(point(px(x + 11.5), px(y + 4.0)));
            builder.line_to(point(px(x + 11.5), px(y + 12.0)));
            builder.line_to(point(px(x + 3.5), px(y + 12.0)));
            builder.close();
            builder.move_to(point(px(x + 8.5), px(y + 1.0)));
            builder.line_to(point(px(x + 8.5), px(y + 4.0)));
            builder.line_to(point(px(x + 11.5), px(y + 4.0)));
            if let Ok(path) = builder.build() {
                window.paint_path(path, color);
            }
            if kind == "graph" {
                let mut fill = PathBuilder::fill();
                fill.move_to(point(px(x + 6.0), px(y + 6.5)));
                fill.line_to(point(px(x + 9.0), px(y + 6.5)));
                fill.line_to(point(px(x + 9.0), px(y + 9.5)));
                fill.line_to(point(px(x + 6.0), px(y + 9.5)));
                fill.close();
                if let Ok(path) = fill.build() {
                    window.paint_path(path, color);
                }
            } else if kind == "script" {
                let mut stroke = PathBuilder::stroke(px(1.1));
                stroke.move_to(point(px(x + 5.0), px(y + 7.0)));
                stroke.line_to(point(px(x + 7.0), px(y + 8.5)));
                stroke.line_to(point(px(x + 5.0), px(y + 10.0)));
                stroke.move_to(point(px(x + 8.0), px(y + 10.0)));
                stroke.line_to(point(px(x + 10.0), px(y + 10.0)));
                if let Ok(path) = stroke.build() {
                    window.paint_path(path, color);
                }
            }
        },
    )
    .w(px(14.0))
    .h(px(13.0))
    .flex_none()
    .into_any_element()
}

pub(crate) fn node_icon(is_graph: bool, color: Rgba) -> AnyElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let x = bounds.origin.x.as_f32();
            let y = bounds.origin.y.as_f32();
            let mut builder = PathBuilder::fill();
            if is_graph {
                builder.move_to(point(px(x + 2.0), px(y + 2.5)));
                builder.line_to(point(px(x + 6.5), px(y + 2.5)));
                builder.line_to(point(px(x + 10.5), px(y + 6.5)));
                builder.line_to(point(px(x + 10.5), px(y + 10.5)));
                builder.line_to(point(px(x + 6.0), px(y + 10.5)));
                builder.line_to(point(px(x + 2.0), px(y + 6.5)));
            } else {
                builder.move_to(point(px(x + 6.5), px(y + 1.5)));
                builder.line_to(point(px(x + 11.5), px(y + 6.5)));
                builder.line_to(point(px(x + 6.5), px(y + 11.5)));
                builder.line_to(point(px(x + 1.5), px(y + 6.5)));
            }
            builder.close();
            if let Ok(path) = builder.build() {
                window.paint_path(path, color);
            }
            let mut inner = PathBuilder::fill();
            inner.move_to(point(px(x + 6.5), px(y + 4.8)));
            inner.line_to(point(px(x + 8.2), px(y + 6.5)));
            inner.line_to(point(px(x + 6.5), px(y + 8.2)));
            inner.line_to(point(px(x + 4.8), px(y + 6.5)));
            inner.close();
            if let Ok(path) = inner.build() {
                window.paint_path(path, rgb(PANEL));
            }
        },
    )
    .w(px(13.0))
    .h(px(13.0))
    .flex_none()
    .into_any_element()
}

pub(crate) fn setting_row(label: &'static str, value: String) -> AnyElement {
    div()
        .flex()
        .justify_between()
        .gap_3()
        .text_size(px(11.0))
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

pub(crate) fn wire_style_for_config(style: EdgeStyle) -> WireStyle {
    match style {
        EdgeStyle::Straight => WireStyle::Straight,
        EdgeStyle::Curved => WireStyle::Curved,
        EdgeStyle::Orthogonal => WireStyle::Orthogonal,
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
