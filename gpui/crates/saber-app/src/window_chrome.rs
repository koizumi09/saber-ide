//! Client-side window chrome (titlebar, window controls, resize frame).
//!
//! Linux compositors do not always provide server-side decorations. Requesting
//! `WindowDecorations::Client` tells the compositor not to draw its own chrome,
//! and this module draws the titlebar and resize hit areas when GPUI reports
//! `Decorations::Client`.

use super::*;
use gpui::{CursorStyle, HitboxBehavior, ResizeEdge, Size, Tiling};

pub(crate) const CLIENT_FRAME_BORDER: f32 = 4.0;
const TITLEBAR_HEIGHT: f32 = 32.0;

#[derive(Clone, Copy)]
enum WindowControl {
    Minimize,
    Maximize,
    Close,
}

fn cursor_for_edge(edge: ResizeEdge) -> CursorStyle {
    match edge {
        ResizeEdge::Top | ResizeEdge::Bottom => CursorStyle::ResizeUpDown,
        ResizeEdge::Left | ResizeEdge::Right => CursorStyle::ResizeLeftRight,
        ResizeEdge::TopLeft | ResizeEdge::BottomRight => CursorStyle::ResizeUpLeftDownRight,
        ResizeEdge::TopRight | ResizeEdge::BottomLeft => CursorStyle::ResizeUpRightDownLeft,
    }
}

fn resize_edge(
    position: Point<Pixels>,
    size: Size<Pixels>,
    border: Pixels,
    tiling: Tiling,
) -> Option<ResizeEdge> {
    let left = !tiling.left && position.x < border;
    let right = !tiling.right && position.x > size.width - border;
    let top = !tiling.top && position.y < border;
    let bottom = !tiling.bottom && position.y > size.height - border;
    match (top, bottom, left, right) {
        (true, _, true, _) => Some(ResizeEdge::TopLeft),
        (true, _, _, true) => Some(ResizeEdge::TopRight),
        (_, true, true, _) => Some(ResizeEdge::BottomLeft),
        (_, true, _, true) => Some(ResizeEdge::BottomRight),
        (true, _, _, _) => Some(ResizeEdge::Top),
        (_, true, _, _) => Some(ResizeEdge::Bottom),
        (_, _, true, _) => Some(ResizeEdge::Left),
        (_, _, _, true) => Some(ResizeEdge::Right),
        _ => None,
    }
}

impl SaberApp {
    pub(crate) fn render_client_frame(
        &self,
        content: AnyElement,
        tiling: Tiling,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        let border = px(CLIENT_FRAME_BORDER);
        let top = if tiling.top { px(0.0) } else { border };
        let right = if tiling.right { px(0.0) } else { border };
        let bottom = if tiling.bottom { px(0.0) } else { border };
        let left = if tiling.left { px(0.0) } else { border };

        div()
            .relative()
            .size_full()
            .bg(rgb(BORDER))
            .pt(top)
            .pr(right)
            .pb(bottom)
            .pl(left)
            .on_mouse_move(|_event, window, _cx| window.refresh())
            .on_mouse_down(
                MouseButton::Left,
                move |event: &MouseDownEvent, window, _cx| {
                    let size = window.window_bounds().get_bounds().size;
                    if let Some(edge) = resize_edge(event.position, size, border, tiling) {
                        window.start_window_resize(edge);
                    }
                },
            )
            .child(
                canvas(
                    |_bounds, window, _cx| {
                        let size = window.window_bounds().get_bounds().size;
                        window.insert_hitbox(
                            Bounds::new(point(px(0.0), px(0.0)), size),
                            HitboxBehavior::Normal,
                        )
                    },
                    move |_bounds, hitbox, window, _cx| {
                        let size = window.window_bounds().get_bounds().size;
                        let mouse = window.mouse_position();
                        let Some(edge) = resize_edge(mouse, size, border, tiling) else {
                            return;
                        };
                        window.set_cursor_style(cursor_for_edge(edge), &hitbox);
                    },
                )
                .size_full()
                .absolute(),
            )
            .child(div().relative().size_full().child(content))
            .into_any_element()
    }

    pub(crate) fn render_window_titlebar(
        &self,
        window: &Window,
        _tiling: Tiling,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let project_label = self
            .project
            .as_ref()
            .map(|project| project_display_name(&project.model.root));
        let controls = window.window_controls();

        let mut buttons = div().flex().items_center().h_full().flex_none();
        if controls.minimize && window.is_minimizable() {
            buttons = buttons.child(self.window_control_button(
                "window-minimize",
                WindowControl::Minimize,
                cx,
            ));
        }
        if controls.maximize && window.is_resizable() {
            buttons = buttons.child(self.window_control_button(
                "window-maximize",
                WindowControl::Maximize,
                cx,
            ));
        }
        buttons =
            buttons.child(self.window_control_button("window-close", WindowControl::Close, cx));

        let mut title = div()
            .flex()
            .items_center()
            .gap_2()
            .pl_3()
            .h_full()
            .flex_1()
            .min_w(px(0.0))
            .overflow_hidden()
            .child(material_icon("account_tree", 13.0, rgb(ACCENT)))
            .child(
                div()
                    .text_size(font_px(11.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(TEXT))
                    .child("Saber IDE"),
            );
        if let Some(project_label) = project_label {
            title = title.child(
                div()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .text_size(font_px(11.0))
                    .text_color(rgb(MUTED))
                    .child(format!("— {project_label}")),
            );
        }

        div()
            .id("window-titlebar")
            .relative()
            .flex_none()
            .w_full()
            .h(px(TITLEBAR_HEIGHT))
            .flex()
            .items_center()
            .bg(rgb(PANEL))
            .border_b_1()
            .border_color(rgb(BORDER))
            .on_mouse_down(MouseButton::Left, |event: &MouseDownEvent, window, _cx| {
                if event.click_count == 2 && window.is_resizable() {
                    window.zoom_window();
                } else {
                    window.start_window_move();
                }
            })
            .on_mouse_down(MouseButton::Right, |event: &MouseDownEvent, window, _cx| {
                window.show_window_menu(event.position);
            })
            .child(title)
            .child(buttons)
            .into_any_element()
    }

    fn window_control_button(
        &self,
        id: &'static str,
        control: WindowControl,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let glyph = match control {
            WindowControl::Minimize => div()
                .w(px(10.0))
                .h(px(1.0))
                .bg(rgb(TEXT))
                .into_any_element(),
            WindowControl::Maximize => div()
                .w(px(10.0))
                .h(px(10.0))
                .border_1()
                .border_color(rgb(TEXT))
                .rounded(px(1.0))
                .into_any_element(),
            WindowControl::Close => material_icon("close", 14.0, rgb(TEXT)),
        };
        let hover_bg = match control {
            WindowControl::Close => rgba(0xe06c7566),
            _ => rgb(0x263046),
        };
        div()
            .id(id)
            .flex()
            .items_center()
            .justify_center()
            .w(px(40.0))
            .h_full()
            .flex_none()
            .cursor_pointer()
            .hover(move |style| style.bg(hover_bg))
            .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                cx.stop_propagation();
            })
            .on_click(cx.listener(
                move |_app, _: &gpui::ClickEvent, window, _cx| match control {
                    WindowControl::Minimize => window.minimize_window(),
                    WindowControl::Maximize => window.zoom_window(),
                    WindowControl::Close => window.remove_window(),
                },
            ))
            .child(glyph)
            .into_any_element()
    }
}
