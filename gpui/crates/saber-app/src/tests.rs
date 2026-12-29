use super::*;
use crate::hint_mode::HintMode;
use crate::icons::icon_svg;
use crate::shell_ui::{custom_nodes_for_panel, file_icon_name, graph_languages_in_graph};
use gpui::{
    Modifiers, MouseButton, PinchEvent, ScrollDelta, ScrollEvent, ScrollSource, TestAppContext,
    TouchPhase,
};
use saber_core::model::{EmitsOn, ExecSpec, NominalTypeDecl, PinSpec, TypeDeclKind, TypeField};

fn manual_new_node_state(name: &str) -> NewNodeState {
    let mut state = NewNodeState::new(String::new(), None);
    state.agent_enabled = false;
    state.name = TextField::new(name);
    state.sync_script_from_name();
    state
}

fn focus_app(app: &gpui::Entity<SaberApp>, cx: &mut gpui::VisualTestContext) {
    cx.update(|window, cx| {
        let focus = app.read(cx).focus_handle.clone();
        window.focus(&focus, cx);
    });
}
fn screen_point(
    app: &gpui::Entity<SaberApp>,
    cx: &mut gpui::VisualTestContext,
    world: Vec2,
) -> Point<Pixels> {
    app.update(cx, |app, _cx| {
        let origin = app.canvas_origin.get();
        let graph = app.active_graph().expect("active graph");
        let screen = graph.viewport.world_to_screen(world);
        point(px(origin.x + screen.x), px(origin.y + screen.y))
    })
}

#[gpui::test]
async fn node_order_numbers_drive_tab_cycling_and_orphan_selection(cx: &mut TestAppContext) {
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    cx.run_until_parked();
    let order = app.read_with(cx, |app, _| {
        default_node_order(&app.active_graph().unwrap().graph)
    });
    assert!(order.len() >= 3);

    // Tab cycles nodes in default addition order, Shift+Tab backwards.
    cx.simulate_keystrokes("tab");
    app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        assert_eq!(graph.selected_nodes, vec![order[0].clone()]);
        assert_eq!(graph.selected_node.as_deref(), Some(order[0].as_str()));
    });
    cx.simulate_keystrokes("tab");
    app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        assert_eq!(graph.selected_nodes, vec![order[1].clone()]);
    });
    cx.simulate_keystrokes("shift-tab");
    app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        assert_eq!(graph.selected_nodes, vec![order[0].clone()]);
    });

    // With multiple nodes selected, Tab moves the active node within the
    // preserved selection order (matching the displayed order badges).
    app.update(cx, |app, _| {
        let graph = app.active_graph_mut().unwrap();
        graph.selected_nodes = vec![order[2].clone(), order[0].clone()];
        graph.selected_node = Some(order[2].clone());
    });
    let numbers = app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        effective_order_numbers(&graph.graph, &graph.selected_nodes)
    });
    assert_eq!(numbers.get(&order[2]), Some(&1));
    assert_eq!(numbers.get(&order[0]), Some(&2));
    cx.simulate_keystrokes("tab");
    app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        assert_eq!(
            graph.selected_nodes,
            vec![order[2].clone(), order[0].clone()]
        );
        assert_eq!(graph.selected_node.as_deref(), Some(order[0].as_str()));
    });
    cx.simulate_keystrokes("shift-tab");
    app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        assert_eq!(graph.selected_node.as_deref(), Some(order[2].as_str()));
    });

    // Holding Tab selects orphaned nodes (the newly inserted literal is
    // disconnected from the graph).
    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes("a");
    cx.simulate_input("literal");
    cx.simulate_keystrokes("enter");
    let orphan_id = app.read_with(cx, |app, _| {
        app.active_graph().unwrap().selected_node.clone().unwrap()
    });
    cx.simulate_keystrokes("escape");
    cx.simulate_event(KeyDownEvent {
        keystroke: gpui::Keystroke::parse("tab").unwrap(),
        is_held: true,
        prefer_character_input: false,
    });
    app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        assert_eq!(graph.selected_nodes, vec![orphan_id.clone()]);
        assert_eq!(graph.selected_node.as_deref(), Some(orphan_id.as_str()));
    });

    // Holding Tab with an unrelated selection collapses to no selection when
    // no selected node is orphaned.
    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes("tab");
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.active_graph().unwrap().selected_nodes,
            vec![order[0].clone()]
        );
    });
    cx.simulate_event(KeyDownEvent {
        keystroke: gpui::Keystroke::parse("tab").unwrap(),
        is_held: true,
        prefer_character_input: false,
    });
    app.read_with(cx, |app, _| {
        assert!(app.active_graph().unwrap().selected_nodes.is_empty());
    });
}

#[gpui::test]
async fn touchpad_scroll_pans_canvas_and_ctrl_scroll_or_pinch_zooms(cx: &mut TestAppContext) {
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    cx.run_until_parked();
    let position = app.read_with(cx, |app, _| {
        let origin = app.canvas_origin.get();
        point(px(origin.x + 200.0), px(origin.y + 150.0))
    });
    let (pan, zoom) = app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        (graph.viewport.pan, graph.viewport.zoom)
    });

    // A precise two-finger drag pans the canvas without zooming.
    cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(12.0), px(-24.0))),
        modifiers: Modifiers::default(),
        touch_phase: TouchPhase::Moved,
        source: ScrollSource::Pointer,
    });
    app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        assert!((graph.viewport.pan.x - (pan.x + 12.0)).abs() < 0.01);
        assert!((graph.viewport.pan.y - (pan.y + 24.0)).abs() < 0.01);
        assert!((graph.viewport.zoom - zoom).abs() < f32::EPSILON);
    });

    // Line-based wheel deltas (mouse wheels, X11, WSLg touchpads) pan as well,
    // with a coarser step so a two-finger drag still makes progress under WSLg.
    cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Lines(point(1.0, -2.0)),
        modifiers: Modifiers::default(),
        touch_phase: TouchPhase::Moved,
        source: ScrollSource::Pointer,
    });
    app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        assert!((graph.viewport.pan.x - (pan.x + 12.0 + 36.0)).abs() < 0.01);
        assert!((graph.viewport.pan.y - (pan.y + 24.0 + 72.0)).abs() < 0.01);
        assert!((graph.viewport.zoom - zoom).abs() < f32::EPSILON);
    });

    // Ctrl + wheel notches zoom around the cursor.
    cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Lines(point(0.0, 1.0)),
        modifiers: Modifiers {
            control: true,
            ..Modifiers::default()
        },
        touch_phase: TouchPhase::Moved,
        source: ScrollSource::Pointer,
    });
    let wheel_zoom = app.read_with(cx, |app, _| app.active_graph().unwrap().viewport.zoom);
    assert!(wheel_zoom > zoom);

    // Ctrl + precise two-finger drag also zooms instead of panning.
    cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.0), px(10.0))),
        modifiers: Modifiers {
            control: true,
            ..Modifiers::default()
        },
        touch_phase: TouchPhase::Moved,
        source: ScrollSource::Pointer,
    });
    let ctrl_zoom = app.read_with(cx, |app, _| app.active_graph().unwrap().viewport.zoom);
    assert!(ctrl_zoom > wheel_zoom);

    // Trackpad pinch zooms around the gesture position.
    cx.simulate_event(PinchEvent {
        position,
        delta: 0.2,
        modifiers: Modifiers::default(),
        phase: TouchPhase::Moved,
    });
    let pinch_zoom = app.read_with(cx, |app, _| app.active_graph().unwrap().viewport.zoom);
    assert!((pinch_zoom - ctrl_zoom * 1.2).abs() < 0.001);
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
async fn palette_create_new_node_quick_adds_abstract_graph_at_cursor(cx: &mut TestAppContext) {
    let temp_root = temp_fixture("palette-create-node");
    let root = temp_root.to_string_lossy().to_string();
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    app.update(cx, |app, cx| {
        app.open_file("reference.excalidraw", cx);
    });
    cx.run_until_parked();

    let initial_nodes = app.read_with(cx, |app, _| app.active_graph().unwrap().graph.nodes.len());

    // A query with no matching definitions leaves only the create option, and
    // selecting it immediately scaffolds and inserts an abstract graph node.
    cx.simulate_keystrokes("a");
    let world = app.read_with(cx, |app, _| match &app.modal {
        Some(Modal::NodeSearch {
            mode: SearchMode::Insert,
            world,
            ..
        }) => *world,
        _ => panic!("expected node search"),
    });
    cx.simulate_input("zzzz");
    cx.simulate_keystrokes("enter");
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        assert_eq!(
            app.active_tab().map(|tab| tab.path.as_str()),
            Some("reference.excalidraw")
        );
        let graph = app.active_graph().unwrap();
        assert_eq!(graph.graph.nodes.len(), initial_nodes + 1);
        let selected = graph.selected_node.clone().expect("inserted node selected");
        let node = graph.graph.node(&selected).unwrap();
        assert_eq!(node.title, "node_1");
        assert_eq!(node.x, snap_to_grid(world.x - node.width / 2.0, GRID_SIZE));
        assert_eq!(node.y, snap_to_grid(world.y - node.height / 2.0, GRID_SIZE));
        let definition = node.definition.as_ref().expect("definition");
        assert!(definition.abstract_node);
        assert_eq!(definition.kind, NodeKind::Graph);
        assert_eq!(definition.graph.as_deref(), Some("node_1.excalidraw"));
        let edit = graph
            .node_title_edit
            .as_ref()
            .expect("inline node rename active");
        assert_eq!(edit.node_id, selected);
        assert_eq!(edit.field.value, "node_1");
        assert!(edit.replace_on_type);

        let root_path = std::path::Path::new(&root);
        assert!(root_path.join("node_1.excalidraw").is_file());
        assert!(root_path.join("node_1.vars").is_file());
        let catalog = std::fs::read_to_string(root_path.join(".saber")).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&catalog).unwrap();
        assert_eq!(parsed["nodes"]["node_1"]["abstract"], true);
        assert_eq!(parsed["nodes"]["node_1"]["kind"], "graph");
        assert_eq!(parsed["nodes"]["node_1"]["graph"], "node_1.excalidraw");
    });

    // Typing replaces the generated placeholder name; Enter propagates the
    // rename through the catalog, graph files, sidecars, and open tabs.
    cx.simulate_input("fetch_data");
    cx.simulate_keystrokes("enter");
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        let graph = app.active_graph().unwrap();
        assert!(graph.node_title_edit.is_none());
        let selected = graph.selected_node.clone().expect("renamed node selected");
        let node = graph.graph.node(&selected).unwrap();
        assert_eq!(node.title, "fetch_data");
        let definition = node.definition.as_ref().expect("definition");
        assert_eq!(definition.name, "fetch_data");
        assert_eq!(definition.graph.as_deref(), Some("fetch_data.excalidraw"));
        let catalog = std::fs::read_to_string(std::path::Path::new(&root).join(".saber")).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&catalog).unwrap();
        assert!(parsed["nodes"].get("node_1").is_none());
        assert_eq!(parsed["nodes"]["fetch_data"]["abstract"], true);
        assert_eq!(
            parsed["nodes"]["fetch_data"]["graph"],
            "fetch_data.excalidraw"
        );
        let root_path = std::path::Path::new(&root);
        assert!(root_path.join("fetch_data.excalidraw").is_file());
        assert!(root_path.join("fetch_data.vars").is_file());
        assert!(!root_path.join("node_1.excalidraw").exists());
        assert!(!root_path.join("node_1.vars").exists());
    });

    // Escape cancels an inline rename without touching the catalog.
    cx.simulate_keystrokes("a");
    cx.simulate_input("zzzz");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("cancelled");
    cx.simulate_keystrokes("escape");
    app.read_with(cx, |app, _| {
        assert!(app.active_graph().unwrap().node_title_edit.is_none());
        let graph = app.active_graph().unwrap();
        let selected = graph.selected_node.clone().expect("selected");
        assert_eq!(graph.graph.node(&selected).unwrap().title, "node_1");
        let catalog = std::fs::read_to_string(std::path::Path::new(&root).join(".saber")).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&catalog).unwrap();
        assert!(parsed["nodes"].get("cancelled").is_none());
        assert_eq!(parsed["nodes"]["node_1"]["abstract"], true);
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn insert_search_popover_anchors_at_pointer_and_inserts_there(cx: &mut TestAppContext) {
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    cx.run_until_parked();
    let (pointer, expected_local) = app.read_with(cx, |app, _| {
        let origin = app.canvas_origin.get();
        let local = Vec2::new(260.0, 160.0);
        (point(px(origin.x + local.x), px(origin.y + local.y)), local)
    });
    cx.simulate_mouse_move(pointer, None, Modifiers::default());
    cx.simulate_keystrokes("a");
    app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        let expected_world = graph.viewport.screen_to_world(expected_local);
        match &app.modal {
            Some(Modal::NodeSearch {
                mode: SearchMode::Insert,
                screen,
                world,
                ..
            }) => {
                assert!((screen.x - pointer.x.as_f32()).abs() < 0.5);
                assert!((screen.y - pointer.y.as_f32()).abs() < 0.5);
                assert!((world.x - expected_world.x).abs() < 0.5);
                assert!((world.y - expected_world.y).abs() < 0.5);
            }
            _ => panic!("expected insert search popover"),
        }
    });
    // Clicking outside cancels the search popover.
    cx.simulate_mouse_down(
        point(px(20.0), px(20.0)),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.run_until_parked();
    app.read_with(cx, |app, _| assert!(app.modal.is_none()));
}

#[gpui::test]
async fn canvas_drag_connects_pins_and_undo_removes_wire(cx: &mut TestAppContext) {
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    let initial_wires = app.read_with(cx, |app, _| app.active_graph().unwrap().graph.wires.len());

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
        app.tabs[vars_index].body =
            TabBody::Text(TextState::new(vars_content.into(), vars_content.into()));
        app.save_tab("reference.vars").unwrap();
        app.tabs[signals_index].body = TabBody::Text(TextState::new(
            signals_content.into(),
            signals_content.into(),
        ));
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
        app.tabs[vars_index].body = TabBody::Text(TextState::new(bad_vars.into(), bad_vars.into()));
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

fn temp_fixture(label: &str) -> std::path::PathBuf {
    let unique = format!(
        "saber-app-test-{}-{}-{}",
        label,
        std::process::id(),
        ENTITY_COUNTER.fetch_add(1, Ordering::Relaxed)
    );
    let root = std::path::Path::new("/tmp/opencode").join(unique);
    let _ = std::fs::remove_dir_all(&root);
    copy_dir_all(std::path::Path::new(&fixture_root()), &root).unwrap();
    root
}

fn open_temp_project(
    app: &gpui::Entity<SaberApp>,
    cx: &mut gpui::VisualTestContext,
    temp_root: &std::path::Path,
) {
    let root = temp_root.to_string_lossy().to_string();
    app.update(cx, |app, cx| {
        app.load_project_root(&root).unwrap();
        app.tabs.clear();
        app.active_tab = None;
        cx.notify();
    });
}

#[test]
fn trace_summary_formats_jsonl_events() {
    let trace = "{\"kind\":\"node_start\",\"nodeName\":\"source\"}\nnot-json\n{\"kind\":\"node_end\",\"node\":\"print\",\"event\":\"done\"}\n";
    let lines = format_trace_summary(trace);
    assert_eq!(lines.len(), 3);
    assert!(lines[0].contains("node_start") && lines[0].contains("source"));
    assert_eq!(lines[1], "not-json");
    assert!(lines[2].contains("node_end") && lines[2].contains("print"));
}

#[gpui::test]
async fn new_graph_dialog_validates_creates_and_opens(cx: &mut TestAppContext) {
    let temp_root = temp_fixture("new-graph");
    let root = temp_root.to_string_lossy().to_string();
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);

    app.update(cx, |app, _cx| {
        app.modal = Some(Modal::NewGraph {
            name: TextField::new("flow"),
            file_name: TextField::new("flow.json"),
            directory: TextField::new(""),
            focus: 0,
            file_name_touched: true,
            error: None,
        });
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.submit_modal(window, cx));
    });
    app.read_with(cx, |app, _| match &app.modal {
        Some(Modal::NewGraph {
            error: Some(error), ..
        }) => assert!(error.contains("excalidraw"), "{error}"),
        _ => panic!("expected NewGraph validation error"),
    });
    app.update(cx, |app, _cx| {
        if let Some(Modal::NewGraph {
            file_name, error, ..
        }) = &mut app.modal
        {
            *file_name = TextField::new("flow.excalidraw");
            *error = None;
        }
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.submit_modal(window, cx));
    });
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        assert!(
            std::path::Path::new(&root)
                .join("flow.excalidraw")
                .is_file()
        );
        assert_eq!(
            app.active_tab().map(|tab| tab.path.as_str()),
            Some("flow.excalidraw")
        );
        assert!(
            app.project
                .as_ref()
                .unwrap()
                .model
                .entries
                .iter()
                .any(|entry| entry.relative_path == "flow.excalidraw")
        );
        let graph = app.active_graph().expect("new graph opened");
        assert!(graph.graph.nodes.is_empty());
        assert!(graph.graph.wires.is_empty());
    });
    // Duplicate creation is rejected by validation.
    app.update(cx, |app, _cx| {
        app.modal = Some(Modal::NewGraph {
            name: TextField::new("again"),
            file_name: TextField::new("flow.excalidraw"),
            directory: TextField::new(""),
            focus: 0,
            file_name_touched: true,
            error: None,
        });
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.submit_modal(window, cx));
    });
    app.read_with(cx, |app, _| match &app.modal {
        Some(Modal::NewGraph {
            error: Some(error), ..
        }) => assert!(error.contains("already exists"), "{error}"),
        _ => panic!("expected duplicate graph error"),
    });

    // Typing a graph name auto-fills the file name until manually edited.
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.open_new_graph_modal(window, cx));
    });
    cx.simulate_input("draft");
    app.read_with(cx, |app, _| match &app.modal {
        Some(Modal::NewGraph {
            name, file_name, ..
        }) => {
            assert_eq!(name.value, "draft");
            assert_eq!(file_name.value, "draft.excalidraw");
        }
        _ => panic!("expected NewGraph modal"),
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn new_text_file_and_script_scaffold_work(cx: &mut TestAppContext) {
    let temp_root = temp_fixture("scaffold");
    let root = temp_root.to_string_lossy().to_string();
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);

    app.update(cx, |app, _cx| {
        app.modal = Some(Modal::NewTextFile {
            file_name: TextField::new("notes.md"),
            directory: TextField::new(""),
            focus: 0,
            error: None,
        });
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.submit_modal(window, cx));
    });
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        assert!(std::path::Path::new(&root).join("notes.md").is_file());
        assert_eq!(
            app.active_tab().map(|tab| tab.path.as_str()),
            Some("notes.md")
        );
    });

    app.update(cx, |app, _cx| {
        app.modal = Some(Modal::NewNode(manual_new_node_state("fresh_node")));
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.submit_modal(window, cx));
    });
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        assert!(std::path::Path::new(&root).join("fresh_node.py").is_file());
        assert!(
            !std::path::Path::new(&root)
                .join("fresh_node.saber")
                .exists()
        );
        let catalog = std::fs::read_to_string(std::path::Path::new(&root).join(".saber")).unwrap();
        assert!(catalog.contains("fresh_node"));
        assert!(catalog.contains("\"exec\""));
        let tests = std::fs::read_to_string(std::path::Path::new(&root).join(".tests")).unwrap();
        assert!(tests.contains("fresh_node"));
        let project = app.project.as_ref().unwrap();
        assert!(
            project
                .model
                .nodes
                .iter()
                .any(|node| node.name == "fresh_node")
        );
        let tab = app.active_tab().unwrap();
        assert_eq!(tab.path, "fresh_node.py");
        match &tab.body {
            TabBody::Text(text) => {
                assert!(text.content.contains("def fresh_node(x):"));
                assert!(text.content.contains("NotImplementedError"));
            }
            _ => panic!("expected script text tab"),
        }
    });

    // Invalid node names reset the modal with an error.
    app.update(cx, |app, _cx| {
        app.modal = Some(Modal::NewNode(manual_new_node_state("start")));
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.submit_modal(window, cx));
    });
    app.read_with(cx, |app, _| match &app.modal {
        Some(Modal::NewNode(state)) => {
            assert!(
                state
                    .error
                    .as_deref()
                    .is_some_and(|error| error.contains("reserved")),
                "{:?}",
                state.error
            )
        }
        _ => panic!("expected scaffold validation error"),
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[test]
fn new_node_modal_state_tracks_contract_defaults_and_validation() {
    let mut state = NewNodeState::new(String::new(), None);
    assert!(state.agent_enabled);
    assert!(!state.contract_expanded);
    assert_eq!(state.inputs[0].data_type.value, "dynamic");
    assert_eq!(state.outputs[0].data_type.value, "dynamic");
    for ch in "add_one".chars() {
        let text = ch.to_string();
        state.apply_text_key("a", Some(&text), false, false);
    }
    assert_eq!(state.name.value, "add_one");
    assert_eq!(state.script_file.value, "add_one.py");
    assert_eq!(state.language_version.value, "3.14");

    state.set_language(NewNodeLanguage::Rust);
    assert_eq!(state.script_file.value, "add_one.rs");
    assert_eq!(state.language_version.value, "1.85");
    assert_eq!(state.inputs[0].data_type.value, "int");
    assert_eq!(state.outputs[0].data_type.value, "int");
    state.add_pin(false);
    assert_eq!(state.inputs.last().unwrap().data_type.value, "int");
    state.remove_pin(false, 1);

    state.focus = NewNodeFocus::ScriptFile;
    state.script_file = TextField::new("custom.rs");
    state.apply_text_key("a", Some("x"), false, false);
    assert!(state.script_touched);
    state.set_language(NewNodeLanguage::Python);
    assert_eq!(state.script_file.value, "custom.rsx.py");

    let project = ProjectModel::default();
    let errors = state.validation_errors(&project);
    assert!(
        errors.join("\n").contains("Prompt is required"),
        "{errors:?}"
    );

    state.agent_enabled = false;
    state.script_file = TextField::new("add_one.py");
    state.script_touched = true;
    assert!(state.validation_errors(&project).is_empty());

    state.set_exec_in(false);
    state.set_exec_out(false);
    state.error_enabled = true;
    state.set_exec_in(false);
    assert!(!state.error_enabled);

    state.add_pin(false);
    assert_eq!(state.inputs.len(), 2);
    assert_eq!(state.focus, NewNodeFocus::InputName(1));
    state.remove_pin(false, 1);
    assert_eq!(state.inputs.len(), 1);
    assert_ne!(state.focus, NewNodeFocus::InputName(1));

    state.cycle_focus(false);
    assert_ne!(state.focus, NewNodeFocus::Name);
}

#[test]
fn new_node_exec_names_emits_on_and_event_component_scaffold() {
    let mut state = NewNodeState::new(String::new(), None);
    state.agent_enabled = false;
    state.name = TextField::new("add_one");
    state.sync_script_from_name();
    state.inputs[0].data_type = TextField::new("int");
    state.outputs[0].data_type = TextField::new("int");
    let contract = state.contract();
    assert_eq!(contract.error_type, "Error");
    assert!(contract.exec_in_names.is_empty());
    assert!(contract.exec_out_names.is_empty());

    state.error_enabled = true;
    state.error_name = TextField::new("failure");
    assert_eq!(state.contract().error_type, "Error");
    assert_eq!(state.graph_node_input().error_type, "Error");

    // Multi exec pins, optional names, and emitsOn ownership.
    state.set_exec_in_count(2);
    state.set_exec_out_count(2);
    state.exec_in_names = vec![TextField::new("start"), TextField::new("wake")];
    state.exec_out_names = vec![TextField::new("end"), TextField::new("button_clicked")];
    state.outputs[0].emits_on = TextField::new("button_clicked");
    let contract = state.contract();
    assert_eq!((contract.exec_in, contract.exec_out), (2, 2));
    assert_eq!(contract.exec_in_names, vec!["start", "wake"]);
    assert_eq!(contract.exec_out_names, vec!["end", "button_clicked"]);
    assert_eq!(
        contract.outputs[0].emits_on,
        Some(EmitsOn::Name("button_clicked".into()))
    );

    let project = ProjectModel::default();
    assert!(
        state.validation_errors(&project).is_empty(),
        "{:?}",
        state.validation_errors(&project)
    );
    let prepared = prepare_base_node(&project, "", &contract, None, None).unwrap();
    assert!(prepared.metadata.get("invocation").is_none());
    assert_eq!(
        prepared.metadata["execIn"],
        serde_json::json!(["start", "wake"])
    );
    assert_eq!(
        prepared.metadata["execOut"],
        serde_json::json!(["end", "button_clicked"])
    );
    assert_eq!(prepared.metadata["outputs"][0]["emitsOn"], "button_clicked");
    assert_eq!(prepared.metadata["error"]["type"], "Error");
    assert_eq!(prepared.metadata["error"]["name"], "failure");
    // Event components scaffold the ctx component ABI.
    assert!(
        prepared
            .script_content
            .contains("def add_one(ctx) -> None:"),
        "{}",
        prepared.script_content
    );
    assert!(prepared.script_content.contains("Event component ABI"));
    assert!(
        prepared
            .script_content
            .contains("ctx.emit(\"button_clicked\"")
    );
    assert!(!prepared.script_content.contains("ctx.drain"));
    assert!(!prepared.script_content.contains("inbox"));

    // Mismatched exec name counts surface validation errors.
    state.exec_in_names = vec![TextField::new("start")];
    let errors = state.validation_errors(&project).join("\n");
    assert!(
        errors.contains("execIn") && errors.contains("2"),
        "{errors}"
    );
    state.exec_in_names = vec![TextField::new("start"), TextField::new("wake")];

    // Removing an exec output clears orphaned index/name emitsOn ownership.
    state.outputs[0].emits_on = TextField::new("1");
    state.set_exec_out_count(1);
    assert_eq!(state.outputs[0].emits_on.value, "");
    state.set_exec_out_count(2);
    state.exec_out_names = vec![TextField::new("end"), TextField::new("button_clicked")];
    state.outputs[0].emits_on = TextField::new("button_clicked");
    state.set_exec_out_count(1);
    assert_eq!(state.outputs[0].emits_on.value, "");

    // Rust event component scaffold uses structured Error pin and the ctx ABI.
    let mut rust = NewNodeState::new(String::new(), None);
    rust.agent_enabled = false;
    rust.name = TextField::new("server");
    rust.set_language(NewNodeLanguage::Rust);
    rust.sync_script_from_name();
    rust.inputs[0].data_type = TextField::new("Value");
    rust.outputs[0].data_type = TextField::new("Result<Value>");
    rust.set_exec_in_count(2);
    rust.set_exec_out_count(1);
    rust.exec_in_names = vec![TextField::new("start"), TextField::new("wake")];
    let rust_contract = rust.contract();
    assert!(rust.validation_errors(&project).is_empty());
    let prepared = prepare_base_node(&project, "", &rust_contract, None, None).unwrap();
    assert!(prepared.metadata.get("invocation").is_none());
    assert_eq!(
        prepared.metadata["execIn"],
        serde_json::json!(["start", "wake"])
    );
    assert!(
        prepared
            .script_content
            .contains("pub fn server(ctx: &mut ComponentContext) -> SaberValue"),
        "{}",
        prepared.script_content
    );
    assert!(!prepared.script_content.contains("EventEmitter"));
}

#[test]
fn edit_contract_state_builds_metadata_inputs_and_validates() {
    let definition = NodeDefinition {
        name: "work".into(),
        display_name: None,
        function: None,
        kind: NodeKind::Script,
        abstract_node: false,
        comment: Some("old".into()),
        language: Some("rust".into()),
        language_version: Some("1.85".into()),
        script: Some("work.rs".into()),
        files: Vec::new(),
        graph: None,
        exec: ExecSpec {
            exec_in: 1,
            exec_out: 1,
        },
        exec_in_names: Vec::new(),
        exec_out_names: Vec::new(),
        inputs: vec![PinSpec {
            name: "point".into(),
            data_type: "Point".into(),
            has_default: None,
            default: None,
            mock: None,
            value_class: Some("immutable".into()),
            emits_on: None,
        }],
        outputs: vec![PinSpec::new("result", "T")],
        error: Some(PinSpec::new("failure", "string")),
        intrinsic: None,
        type_params: vec!["T".into()],
        effects: vec!["fs.read".into()],
        type_constraints: std::collections::BTreeMap::new(),
        types: vec![NominalTypeDecl {
            name: "Point".into(),
            kind: TypeDeclKind::Record,
            type_params: Vec::new(),
            fields: vec![TypeField {
                name: "x".into(),
                data_type: "int".into(),
            }],
            variants: Vec::new(),
            alias_type: None,
        }],
        catalog_path: Some("lib.saber".into()),
        fragment_path: None,
        directory: String::new(),
        issues: Vec::new(),
    };
    let mut state = EditNodeContractState::from_definition(&definition);
    let input = state.contract();
    assert_eq!(input.error_type, "Error");
    assert_eq!(input.effects, vec!["fs.read"]);
    assert_eq!(input.type_params, vec!["T"]);
    assert_eq!(input.inputs[0].value_class.as_deref(), Some("immutable"));
    assert_eq!(input.outputs[0].value_class, None);
    assert!(input.exec_in_names.is_empty());
    assert!(input.exec_out_names.is_empty());

    // Edit text fields as comma/space separated lists and cycle value classes.
    state.effects = TextField::new("fs.read, net time");
    state.type_params = TextField::new("T U");
    state.cycle_value_class(false, 0, false);
    state.cycle_value_class(true, 0, false);
    let input = state.contract();
    assert_eq!(input.effects, vec!["fs.read", "net", "time"]);
    assert_eq!(input.type_params, vec!["T", "U"]);
    assert_eq!(input.inputs[0].value_class.as_deref(), Some("shared"));
    assert_eq!(input.outputs[0].value_class.as_deref(), Some("copy"));
    let deferred_project = ProjectModel::default();
    let errors = validate_node_contract_edit(&deferred_project, &definition, &input);
    assert!(
        errors.iter().any(|error| error.contains("valueClass")),
        "{errors:?}"
    );
    state.inputs[0].value_class = Some("immutable".into());

    // Exec counts can go pure and multi, with names and emitsOn ownership.
    state.toggle_exec_in();
    state.toggle_exec_out();
    assert!(state.is_pure());
    assert_eq!(state.contract().effects, Vec::<String>::new());
    state.set_exec_in_count(2);
    state.set_exec_out_count(2);
    state.exec_in_names = vec![TextField::new("start"), TextField::new("wake")];
    state.exec_out_names = vec![TextField::new("end"), TextField::new("button_clicked")];
    state.outputs[0].emits_on = TextField::new("button_clicked");
    let input = state.contract();
    assert_eq!((input.exec_in, input.exec_out), (2, 2));
    assert_eq!(input.exec_in_names, vec!["start", "wake"]);
    assert_eq!(input.exec_out_names, vec!["end", "button_clicked"]);
    assert_eq!(
        input.outputs[0].emits_on,
        Some(EmitsOn::Name("button_clicked".into()))
    );
    state.set_exec_out_count(1);
    assert_eq!(state.outputs[0].emits_on.value, "");
    state.set_exec_out_count(2);
    state.exec_out_names = vec![TextField::new("end"), TextField::new("button_clicked")];
    state.outputs[0].emits_on = TextField::new("button_clicked");

    let project = ProjectModel {
        root: "/project".into(),
        entries: vec![
            saber_core::model::FileEntry {
                relative_path: "lib.saber".into(),
                name: "lib.saber".into(),
                kind: FileKind::File,
            },
            saber_core::model::FileEntry {
                relative_path: "work.rs".into(),
                name: "work.rs".into(),
                kind: FileKind::File,
            },
        ],
        ..ProjectModel::default()
    };
    let errors = validate_node_contract_edit(&project, &definition, &state.contract());
    assert!(errors.is_empty(), "{errors:?}");

    // Unknown emitsOn names are rejected against execOut names.
    state.outputs[0].emits_on = TextField::new("missing");
    let errors = validate_node_contract_edit(&project, &definition, &state.contract());
    assert!(
        errors
            .iter()
            .any(|error| error.contains("emitsOn") && error.contains("missing")),
        "{errors:?}"
    );
    state.outputs[0].emits_on = TextField::new("button_clicked");

    // Changing a pin type revalidates its value class through the current context.
    state.inputs[0].data_type = TextField::new("int");
    let errors = validate_node_contract_edit(&project, &definition, &state.contract());
    assert!(
        errors.iter().any(|error| error.contains("valueClass")),
        "{errors:?}"
    );
    state.inputs[0].value_class = Some("copy".into());
    state.cycle_value_class(true, 0, true);
    assert_eq!(state.outputs[0].value_class, None);
}

#[test]
fn material_icon_glyphs_cover_sidebar_icons() {
    for name in [
        "folder",
        "folder_open",
        "search",
        "account_tree",
        "code",
        "menu_book",
        "data_object",
        "sensors",
        "checklist",
        "article",
        "description",
        "schema",
        "extension",
        "play_arrow",
    ] {
        let svg = icon_svg(name).unwrap_or_else(|| panic!("missing icon svg for {name}"));
        assert!(svg.starts_with(b"<svg"), "invalid icon svg for {name}");
    }
    assert_eq!(file_icon_name("foo.excalidraw"), "account_tree");
    assert_eq!(file_icon_name(".saber"), "menu_book");
    assert_eq!(file_icon_name(".vars"), "data_object");
    assert_eq!(file_icon_name(".signals"), "sensors");
    assert_eq!(file_icon_name(".tests"), "checklist");
    assert_eq!(file_icon_name("script.py"), "code");
    assert_eq!(file_icon_name("notes.md"), "article");
    assert_eq!(file_icon_name("blob.bin"), "description");
}

#[test]
fn custom_nodes_panel_excludes_builtins_and_filters() {
    let mut script = NodeDefinition::builtin("helper", 1, 1);
    script.kind = saber_core::model::NodeKind::Script;
    script.language = Some("python".into());
    script.catalog_path = Some("nodes/.saber".into());
    let mut graph = NodeDefinition::builtin("subflow", 0, 0);
    graph.kind = saber_core::model::NodeKind::Graph;
    graph.graph = Some("subflow.excalidraw".into());
    let builtin = NodeDefinition::builtin("literal", 0, 0);
    let nodes = vec![script, graph, builtin];

    let all = custom_nodes_for_panel(&nodes, "");
    assert_eq!(
        all.iter()
            .map(|node| node.name.as_str())
            .collect::<Vec<_>>(),
        vec!["helper", "subflow"]
    );
    assert!(
        all.iter()
            .all(|node| node.kind != saber_core::model::NodeKind::Builtin)
    );
    assert_eq!(
        custom_nodes_for_panel(&nodes, "py")
            .iter()
            .map(|node| node.name.as_str())
            .collect::<Vec<_>>(),
        vec!["helper"]
    );
    assert_eq!(
        custom_nodes_for_panel(&nodes, "SUB")
            .iter()
            .map(|node| node.name.as_str())
            .collect::<Vec<_>>(),
        vec!["subflow"]
    );
    assert!(custom_nodes_for_panel(&nodes, "literal").is_empty());
}

#[gpui::test]
async fn nodes_panel_search_filters_custom_nodes_and_inserts(cx: &mut TestAppContext) {
    let temp_root = temp_fixture("nodes-panel");
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    app.update(cx, |app, cx| {
        app.open_file("reference.excalidraw", cx);
    });
    cx.run_until_parked();

    app.update(cx, |app, _cx| {
        app.node_filter.focused = true;
    });
    cx.simulate_input("increment");
    app.read_with(cx, |app, _| {
        assert_eq!(app.node_filter.query.value, "increment");
        let project = app.project.as_ref().unwrap();
        let filtered = custom_nodes_for_panel(&project.model.nodes, &app.node_filter.query.value);
        assert_eq!(
            filtered
                .iter()
                .map(|node| node.name.as_str())
                .collect::<Vec<_>>(),
            vec!["increment"]
        );
    });
    cx.simulate_keystrokes("escape");
    app.read_with(cx, |app, _| {
        assert!(!app.node_filter.focused);
    });

    let before = app.read_with(cx, |app, _| app.active_graph().unwrap().graph.nodes.len());
    let definition = app.read_with(cx, |app, _| {
        custom_nodes_for_panel(&app.project.as_ref().unwrap().model.nodes, "increment")
            .into_iter()
            .next()
            .unwrap()
    });
    app.update(cx, |app, cx| {
        let _ = app.insert_definition_at(definition, Vec2::new(300.0, 200.0), cx);
    });
    app.read_with(cx, |app, _| {
        assert_eq!(app.active_graph().unwrap().graph.nodes.len(), before + 1);
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn graph_variable_sidebar_sections_follow_graph_node_languages(cx: &mut TestAppContext) {
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    let mut graph = app.read_with(cx, |app, _| app.active_graph().unwrap().graph.clone());
    assert_eq!(graph_languages_in_graph(&graph), vec!["python"]);
    let mut changed = false;
    for node in &mut graph.nodes {
        if let Some(definition) = node.definition.as_mut()
            && definition.language.as_deref() == Some("python")
        {
            definition.language = Some("rust".into());
            changed = true;
            break;
        }
    }
    assert!(changed);
    assert_eq!(graph_languages_in_graph(&graph), vec!["python", "rust"]);
    assert!(graph_languages_in_graph(&CanvasGraph::default()).is_empty());
}

#[gpui::test]
async fn new_variable_modals_validate_and_create_general_python_and_rust_variables(
    cx: &mut TestAppContext,
) {
    let temp_root = temp_fixture("graph-variables");
    let root = temp_root.to_string_lossy().to_string();
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    app.update(cx, |app, cx| {
        app.open_file("reference.excalidraw", cx);
    });
    cx.run_until_parked();

    // General modal starts with int -> 0 and validates the typed value live.
    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.open_new_variable_modal(VariableCategory::General, window, cx);
        });
    });
    app.update(cx, |app, _cx| {
        let Some(Modal::NewVariable(state)) = app.modal.as_mut() else {
            panic!("expected new variable modal");
        };
        assert_eq!(state.category, VariableCategory::General);
        assert_eq!(state.general_type(), "int");
        assert_eq!(state.value.value, "0");
        assert!(state.value_status().is_ok());
        state.name = TextField::new("answer");
        state.value = TextField::new("42");
        state.focus = VariableField::Type;
        state.type_picker_open = true;
    });
    cx.run_until_parked();
    app.update(cx, |app, _cx| {
        if let Some(Modal::NewVariable(state)) = app.modal.as_mut() {
            state.type_picker_open = false;
            state.focus = VariableField::Name;
        }
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.submit_modal(window, cx));
    });
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        let graph = app.active_graph().unwrap();
        let variable = graph.variables.iter().find(|v| v.name == "answer").unwrap();
        assert_eq!(variable.data_type, "int");
        assert_eq!(variable.language, None);
        assert_eq!(variable.initial_value, Some(serde_json::json!(42)));
    });
    let vars = std::fs::read_to_string(std::path::Path::new(&root).join("reference.vars")).unwrap();
    assert!(vars.contains("\"answer\""));
    assert!(vars.contains("\"type\": \"int\""));

    // Invalid value is rejected live and does not create a variable.
    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.open_new_variable_modal(VariableCategory::General, window, cx);
        });
    });
    let existing = app.read_with(cx, |app, _| app.active_graph().unwrap().variables.clone());
    app.update(cx, |app, _cx| {
        let Some(Modal::NewVariable(state)) = app.modal.as_mut() else {
            panic!("expected new variable modal");
        };
        state.name = TextField::new("nope");
        state.value = TextField::new("\"not an int\"");
        assert!(state.value_status().is_err());
        assert!(!state.can_submit(&existing));
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.submit_modal(window, cx));
    });
    app.read_with(cx, |app, _| match &app.modal {
        Some(Modal::NewVariable(state)) => assert!(state.error.is_some()),
        _ => panic!("expected invalid variable modal to stay open"),
    });
    app.update(cx, |app, _cx| {
        let Some(Modal::NewVariable(state)) = app.modal.as_mut() else {
            return;
        };
        state.value = TextField::new("5");
        state.select_general_type(
            GENERAL_VARIABLE_TYPES
                .iter()
                .position(|ty| *ty == "list<int>")
                .unwrap(),
        );
        state.name = TextField::new("numbers");
        state.value = TextField::new("[1, 2, 3]");
        assert!(state.value_status().unwrap().contains("list<int>"));
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.submit_modal(window, cx));
    });
    app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        let variable = graph
            .variables
            .iter()
            .find(|v| v.name == "numbers")
            .unwrap();
        assert_eq!(variable.data_type, "list<int>");
        assert_eq!(variable.initial_value, Some(serde_json::json!([1, 2, 3])));
    });

    // Python modal parses a Python literal and infers its type.
    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.open_new_variable_modal(VariableCategory::Python, window, cx);
        });
    });
    app.update(cx, |app, _cx| {
        let Some(Modal::NewVariable(state)) = app.modal.as_mut() else {
            panic!("expected new variable modal");
        };
        assert_eq!(state.category, VariableCategory::Python);
        state.name = TextField::new("label");
        state.value = TextField::new("\"hello\"");
        assert!(state.value_status().unwrap().contains("string"));
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.submit_modal(window, cx));
    });
    app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        let variable = graph.variables.iter().find(|v| v.name == "label").unwrap();
        assert_eq!(variable.language.as_deref(), Some("python"));
        assert_eq!(variable.data_type, "string");
        assert_eq!(variable.initial_value, Some(serde_json::json!("hello")));
        assert!(variable.declared_type.is_none());
    });

    // Rust modal parses the Rust type and validates the JSON value.
    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.open_new_variable_modal(VariableCategory::Rust, window, cx);
        });
    });
    app.update(cx, |app, _cx| {
        let Some(Modal::NewVariable(state)) = app.modal.as_mut() else {
            panic!("expected new variable modal");
        };
        assert_eq!(state.category, VariableCategory::Rust);
        state.name = TextField::new("total");
        state.rust_type = TextField::new("i64");
        state.value = TextField::new("7");
        assert!(state.value_status().unwrap().contains("int"));
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.submit_modal(window, cx));
    });
    app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        let variable = graph.variables.iter().find(|v| v.name == "total").unwrap();
        assert_eq!(variable.language.as_deref(), Some("rust"));
        assert_eq!(variable.declared_type.as_deref(), Some("i64"));
        assert_eq!(variable.data_type, "int");
        assert_eq!(variable.initial_value, Some(serde_json::json!(7)));
    });

    // Duplicate names are blocked.
    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.open_new_variable_modal(VariableCategory::General, window, cx);
        });
    });
    let existing = app.read_with(cx, |app, _| app.active_graph().unwrap().variables.clone());
    app.update(cx, |app, _cx| {
        let Some(Modal::NewVariable(state)) = app.modal.as_mut() else {
            panic!("expected new variable modal");
        };
        state.name = TextField::new("answer");
        state.value = TextField::new("1");
        assert!(state.name_error(&existing).is_some());
        assert!(!state.can_submit(&existing));
    });
    app.update(cx, |app, _cx| app.modal = None);
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn new_node_graph_language_creates_graph_file_and_catalog_node(cx: &mut TestAppContext) {
    let temp_root = temp_fixture("new-graph-node");
    let root = temp_root.to_string_lossy().to_string();
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);

    app.update(cx, |app, _cx| {
        let mut state = NewNodeState::new(String::new(), None);
        state.set_language(NewNodeLanguage::Graph);
        state.name = TextField::new("flow_node");
        state.sync_script_from_name();
        assert_eq!(state.script_file.value, "flow_node.excalidraw");
        assert_eq!(state.graph_mode, GraphNodeMode::Control);
        assert!(!state.agent_enabled);
        assert!(
            state
                .validation_errors(&app.project.as_ref().unwrap().model)
                .is_empty()
        );

        state.set_graph_mode(GraphNodeMode::Pure);
        state.outputs.clear();
        assert!(
            state
                .validation_errors(&app.project.as_ref().unwrap().model)
                .join(" ")
                .contains("at least one output")
        );
        state.set_graph_mode(GraphNodeMode::Control);
        app.modal = Some(Modal::NewNode(state));
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.submit_modal(window, cx));
    });
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        assert_eq!(
            app.active_tab().map(|tab| tab.path.as_str()),
            Some("flow_node.excalidraw")
        );
        assert!(
            std::path::Path::new(&root)
                .join("flow_node.excalidraw")
                .is_file()
        );
        let catalog = std::fs::read_to_string(std::path::Path::new(&root).join(".saber")).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&catalog).unwrap();
        assert_eq!(parsed["nodes"]["flow_node"]["kind"], "graph");
        assert_eq!(
            parsed["nodes"]["flow_node"]["graph"],
            "flow_node.excalidraw"
        );
        assert_eq!(parsed["nodes"]["flow_node"]["exec"]["in"], 1);
        let definition = app
            .project
            .as_ref()
            .unwrap()
            .model
            .nodes
            .iter()
            .find(|node| node.name == "flow_node")
            .unwrap();
        assert_eq!(definition.kind, saber_core::model::NodeKind::Graph);
        assert_eq!(definition.graph.as_deref(), Some("flow_node.excalidraw"));
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn abstract_node_creation_contract_editing_toggle_and_stub_regeneration(
    cx: &mut TestAppContext,
) {
    let temp_root = temp_fixture("abstract-node");
    let root = temp_root.to_string_lossy().to_string();
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);

    // Create an abstract Python node with a mocked return value.
    app.update(cx, |app, _cx| {
        let mut state = NewNodeState::new(String::new(), None);
        state.is_abstract = true;
        state.agent_enabled = false;
        state.name = TextField::new("placeholder");
        state.sync_script_from_name();
        state.inputs[0].data_type = TextField::new("int");
        state.outputs[0].data_type = TextField::new("int");
        state.comment = TextField::new("TODO implement");
        state.outputs[0].mock = TextField::new("\"not an int\"");
        assert!(
            state
                .validation_errors(&app.project.as_ref().unwrap().model)
                .join(" ")
                .contains("mock")
        );
        state.outputs[0].mock = TextField::new("42");
        assert!(
            state
                .validation_errors(&app.project.as_ref().unwrap().model)
                .is_empty()
        );
        app.modal = Some(Modal::NewNode(state));
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.submit_modal(window, cx));
    });
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        assert_eq!(
            app.active_tab().map(|tab| tab.path.as_str()),
            Some("placeholder.py")
        );
        let root_path = std::path::Path::new(&root);
        let script = std::fs::read_to_string(root_path.join("placeholder.py")).unwrap();
        assert!(script.contains("def placeholder(x: int) -> int:"));
        assert!(script.contains("return 42"));
        let catalog = std::fs::read_to_string(root_path.join(".saber")).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&catalog).unwrap();
        assert_eq!(parsed["nodes"]["placeholder"]["abstract"], true);
        assert_eq!(parsed["nodes"]["placeholder"]["comment"], "TODO implement");
        assert_eq!(parsed["nodes"]["placeholder"]["outputs"][0]["mock"], 42);
        let definition = app
            .project
            .as_ref()
            .unwrap()
            .model
            .nodes
            .iter()
            .find(|node| node.name == "placeholder")
            .unwrap();
        assert!(definition.abstract_node);
        assert!(app.abstract_file_paths().contains("placeholder.py"));
    });

    // Create an abstract graph node with a mocked output stored in .vars.
    app.update(cx, |app, _cx| {
        let mut state = NewNodeState::new(String::new(), None);
        state.set_language(NewNodeLanguage::Graph);
        state.is_abstract = true;
        state.name = TextField::new("flow_placeholder");
        state.sync_script_from_name();
        state.outputs[0].name = TextField::new("result");
        state.outputs[0].data_type = TextField::new("int");
        state.outputs[0].mock = TextField::new("7");
        assert!(
            state
                .validation_errors(&app.project.as_ref().unwrap().model)
                .is_empty()
        );
        app.modal = Some(Modal::NewNode(state));
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.submit_modal(window, cx));
    });
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        let root_path = std::path::Path::new(&root);
        assert!(root_path.join("flow_placeholder.excalidraw").is_file());
        let vars = std::fs::read_to_string(root_path.join("flow_placeholder.vars")).unwrap();
        assert!(vars.contains("\"name\": \"result\""));
        assert!(vars.contains("\"value\": 7"));
        let definition = app
            .project
            .as_ref()
            .unwrap()
            .model
            .nodes
            .iter()
            .find(|node| node.name == "flow_placeholder")
            .unwrap();
        assert!(definition.abstract_node);
        assert!(
            app.abstract_file_paths()
                .contains("flow_placeholder.excalidraw")
        );
        assert!(app.abstract_file_paths().contains("flow_placeholder.vars"));
    });

    // Edit the contract through the modal; confirmation is required before
    // regeneration unless "Don't ask again" is checked.
    app.update(cx, |app, cx| {
        let definition = app
            .project
            .as_ref()
            .unwrap()
            .model
            .nodes
            .iter()
            .find(|node| node.name == "placeholder")
            .unwrap()
            .clone();
        let mut edit = AbstractEditState::from_definition(&definition);
        edit.comment = TextField::new("Updated comment");
        edit.outputs[0].mock = TextField::new("99");
        app.modal = Some(Modal::EditAbstract(Box::new(edit)));
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.submit_modal(window, cx));
    });
    app.read_with(cx, |app, _| {
        assert!(matches!(
            app.modal,
            Some(Modal::ConfirmAbstractRegenerate(_))
        ));
        // Stub not rewritten before confirmation.
        let script =
            std::fs::read_to_string(std::path::Path::new(&root).join("placeholder.py")).unwrap();
        assert!(script.contains("return 42"));
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.submit_modal(window, cx));
    });
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        let root_path = std::path::Path::new(&root);
        let script = std::fs::read_to_string(root_path.join("placeholder.py")).unwrap();
        assert!(script.contains("return 99"));
        let catalog = std::fs::read_to_string(root_path.join(".saber")).unwrap();
        assert!(catalog.contains("Updated comment"));
        assert!(catalog.contains("\"mock\": 99"));
        let definition = app
            .project
            .as_ref()
            .unwrap()
            .model
            .nodes
            .iter()
            .find(|node| node.name == "placeholder")
            .unwrap();
        assert!(definition.abstract_node);
        assert_eq!(definition.comment.as_deref(), Some("Updated comment"));
        assert_eq!(definition.outputs[0].mock, Some(serde_json::json!(99)));
    });

    // Toggle the abstract tag off and back on from a graph canvas.
    app.update(cx, |app, cx| {
        app.open_file("reference.excalidraw", cx);
    });
    app.update(cx, |app, cx| {
        let definition = app
            .project
            .as_ref()
            .unwrap()
            .model
            .nodes
            .iter()
            .find(|node| node.name == "placeholder")
            .unwrap()
            .clone();
        let _ = app.insert_definition_at(definition, Vec2::new(420.0, 260.0), cx);
    });
    app.read_with(cx, |app, _| {
        assert!(app.active_graph().unwrap().selected_node.is_some());
    });
    let selected_id = app.read_with(cx, |app, _| {
        app.active_graph().unwrap().selected_node.clone().unwrap()
    });
    cx.update(|_window, cx| {
        app.update(cx, |app, cx| app.toggle_node_abstract(&selected_id, cx));
    });
    app.read_with(cx, |app, _| {
        let catalog = std::fs::read_to_string(std::path::Path::new(&root).join(".saber")).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&catalog).unwrap();
        assert!(parsed["nodes"]["placeholder"].get("abstract").is_none());
        let node_def = app
            .project
            .as_ref()
            .unwrap()
            .model
            .nodes
            .iter()
            .find(|node| node.name == "placeholder")
            .unwrap();
        assert!(!node_def.abstract_node);
        let canvas_node = app
            .active_graph()
            .unwrap()
            .graph
            .node(&selected_id)
            .unwrap();
        assert!(!canvas_node.definition.as_ref().unwrap().abstract_node);
        assert!(!app.abstract_file_paths().contains("placeholder.py"));
    });
    cx.update(|_window, cx| {
        app.update(cx, |app, cx| app.toggle_node_abstract(&selected_id, cx));
    });
    app.read_with(cx, |app, _| {
        let catalog = std::fs::read_to_string(std::path::Path::new(&root).join(".saber")).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&catalog).unwrap();
        assert_eq!(parsed["nodes"]["placeholder"]["abstract"], true);
        assert!(app.abstract_file_paths().contains("placeholder.py"));
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn inline_rename_script_node_updates_catalog_tests_graphs_and_script_file(
    cx: &mut TestAppContext,
) {
    let temp_root = temp_fixture("inline-script-rename");
    let root = temp_root.to_string_lossy().to_string();
    let root_path = std::path::PathBuf::from(&root);
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    app.update(cx, |app, cx| {
        app.open_file("reference.excalidraw", cx);
        let mut state = NewNodeState::new(String::new(), Some(Vec2::new(1000.0, 600.0)));
        state.agent_enabled = false;
        state.is_abstract = true;
        state.name = TextField::new("trim_text");
        state.sync_script_from_name();
        state.inputs[0].data_type = TextField::new("int");
        state.outputs[0].name = TextField::new("value");
        state.outputs[0].data_type = TextField::new("string");
        state.outputs[0].mock = TextField::new("\"ok\"");
        assert!(
            state
                .validation_errors(&app.project.as_ref().unwrap().model)
                .is_empty()
        );
        app.modal = Some(Modal::NewNode(state));
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.submit_modal(window, cx));
    });
    cx.run_until_parked();
    app.update(cx, |app, _cx| {
        let ref_index = app
            .tabs
            .iter()
            .position(|tab| tab.path == "reference.excalidraw")
            .expect("reference tab");
        app.active_tab = Some(ref_index);
    });
    app.update(cx, |app, _| {
        assert!(root_path.join("trim_text.py").is_file());
        assert!(root_path.join(".tests").is_file());
        assert!(app.active_graph().unwrap().selected_node.is_some());
    });
    app.update(cx, |app, _| app.save_tab("reference.excalidraw").unwrap());
    let selected = app.read_with(cx, |app, _| {
        app.active_graph().unwrap().selected_node.clone().unwrap()
    });
    app.update(cx, |app, cx| {
        app.begin_node_title_edit(&selected, true, cx);
        if let Some(graph) = app.active_graph_mut()
            && let Some(edit) = graph.node_title_edit.as_mut()
        {
            edit.field = TextField::new("clean_text");
        }
        app.finish_node_title_edit(true, cx);
    });
    app.read_with(cx, |app, _| {
        assert!(
            app.status
                .contains("Renamed node 'trim_text' to 'clean_text'")
                || app.status.contains("Renamed 'trim_text' to 'clean_text'"),
            "status: {}",
            app.status
        );
        let node = app.active_graph().unwrap().graph.node(&selected).unwrap();
        assert_eq!(node.title, "clean_text");
        let definition = node.definition.as_ref().unwrap();
        assert_eq!(definition.name, "clean_text");
        assert_eq!(definition.script.as_deref(), Some("clean_text.py"));
    });
    let catalog = std::fs::read_to_string(root_path.join(".saber")).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&catalog).unwrap();
    assert!(parsed["nodes"].get("trim_text").is_none());
    assert_eq!(parsed["nodes"]["clean_text"]["script"], "clean_text.py");
    assert_eq!(parsed["nodes"]["clean_text"]["abstract"], true);
    let tests = std::fs::read_to_string(root_path.join(".tests")).unwrap();
    assert!(tests.contains("\"clean_text\""));
    assert!(!tests.contains("\"trim_text\""));
    assert!(root_path.join("clean_text.py").is_file());
    assert!(!root_path.join("trim_text.py").exists());
    let script = std::fs::read_to_string(root_path.join("clean_text.py")).unwrap();
    assert!(script.contains("def clean_text("));
    assert!(!script.contains("def trim_text("));
    let reference_raw = std::fs::read_to_string(root_path.join("reference.excalidraw")).unwrap();
    let titles = saber_core::node_rename::excalidraw_node_titles(&reference_raw).unwrap();
    assert!(titles.iter().any(|title| title == "clean_text"));
    assert!(!titles.iter().any(|title| title == "trim_text"));
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn abstract_contract_regeneration_refreshes_instance_pins_and_open_stub(
    cx: &mut TestAppContext,
) {
    let temp_root = temp_fixture("abstract-regen-pins");
    let root = temp_root.to_string_lossy().to_string();
    let root_path = std::path::PathBuf::from(&root);
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    app.update(cx, |app, cx| {
        app.persist_config = false;
        app.open_file("reference.excalidraw", cx);
        app.quick_add_abstract_graph_node(Vec2::new(420.0, 260.0), cx);
        app.finish_node_title_edit(true, cx);
        app.sync_inspector_abstract_edit();
    });
    cx.run_until_parked();
    let (node_id, reference_index) = app.read_with(cx, |app, _| {
        let node_id = app
            .active_graph()
            .unwrap()
            .selected_node
            .clone()
            .expect("quick-added node selected");
        let reference_index = app
            .tabs
            .iter()
            .position(|tab| tab.path == "reference.excalidraw")
            .unwrap();
        (node_id, reference_index)
    });
    app.update(cx, |app, cx| {
        app.open_file("node_1.excalidraw", cx);
        app.active_tab = Some(reference_index);
        app.sync_inspector_abstract_edit();
        app.config.abstract_regenerate_dont_ask = true;
        let binding = app
            .inspector_contract_edit
            .as_mut()
            .expect("abstract inspector binding");
        assert_eq!(binding.node_id, node_id);
        if binding.state.inputs.is_empty() {
            binding.state.add_pin(false);
        }
        binding.state.inputs[0].name = TextField::new("x");
        binding.state.inputs[0].data_type = TextField::new("int");
        if binding.state.outputs.is_empty() {
            binding.state.add_pin(true);
        }
        binding.state.outputs[0].name = TextField::new("value");
        binding.state.outputs[0].data_type = TextField::new("string");
        binding.state.outputs[0].mock = TextField::new("\"ok\"");
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.submit_abstract_contract(AbstractEditorContext::Inspector, window, cx);
        });
    });
    cx.run_until_parked();
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        let reference = app
            .tabs
            .iter()
            .find(|tab| tab.path == "reference.excalidraw")
            .unwrap();
        let TabBody::Graph(reference) = &reference.body else {
            panic!("reference graph tab");
        };
        let node = reference
            .graph
            .node(&node_id)
            .expect("instance still exists");
        let input = node
            .pins
            .iter()
            .find(|pin| {
                pin.side == saber_core::canvas::PinSide::Input
                    && pin.kind == saber_core::canvas::PinKind::Data
            })
            .expect("new input pin");
        assert_eq!(input.label.as_deref(), Some("x"));
        assert_eq!(input.data_type.as_deref(), Some("int"));
        let output = node
            .pins
            .iter()
            .find(|pin| {
                pin.side == saber_core::canvas::PinSide::Output
                    && pin.kind == saber_core::canvas::PinKind::Data
            })
            .expect("updated output pin");
        assert_eq!(output.label.as_deref(), Some("value"));
        assert_eq!(output.data_type.as_deref(), Some("string"));
        let definition = node.definition.as_ref().unwrap();
        assert_eq!(definition.name, "node_1");
        assert_eq!(definition.inputs.len(), 1);
        assert_eq!(definition.outputs[0].name, "value");
        assert_eq!(definition.outputs[0].data_type, "string");

        let stub_tab = app
            .tabs
            .iter()
            .find(|tab| tab.path == "node_1.excalidraw")
            .expect("stub graph tab");
        let TabBody::Graph(stub) = &stub_tab.body else {
            panic!("stub graph tab");
        };
        let start = stub
            .graph
            .nodes
            .iter()
            .find(|node| node.title == "start")
            .expect("stub start");
        assert!(start.pins.iter().any(|pin| {
            pin.kind == saber_core::canvas::PinKind::Data
                && pin.side == saber_core::canvas::PinSide::Output
                && pin.label.as_deref() == Some("x")
                && pin.data_type.as_deref() == Some("int")
        }));
        let ret = stub
            .graph
            .nodes
            .iter()
            .find(|node| node.title == "return")
            .expect("stub return");
        assert!(ret.pins.iter().any(|pin| {
            pin.kind == saber_core::canvas::PinKind::Data
                && pin.side == saber_core::canvas::PinSide::Input
                && pin.label.as_deref() == Some("value")
                && pin.data_type.as_deref() == Some("string")
        }));
        assert!(
            stub.variables
                .iter()
                .any(|variable| variable.name == "value" && variable.data_type == "string")
        );
    });
    let vars = std::fs::read_to_string(root_path.join("node_1.vars")).unwrap();
    assert!(vars.contains("\"name\": \"value\""));
    assert!(vars.contains("\"type\": \"string\""));
    let graph_raw = std::fs::read_to_string(root_path.join("node_1.excalidraw")).unwrap();
    assert!(graph_raw.contains("\"x\""));
    assert!(graph_raw.contains("\"value\""));
    let catalog = std::fs::read_to_string(root_path.join(".saber")).unwrap();
    assert!(catalog.contains("\"name\": \"x\""));
    assert!(catalog.contains("\"name\": \"value\""));
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn deleting_last_abstract_instance_removes_unmodified_stub_and_keeps_modified(
    cx: &mut TestAppContext,
) {
    let temp_root = temp_fixture("abstract-cleanup");
    let root = temp_root.to_string_lossy().to_string();
    let root_path = std::path::PathBuf::from(&root);
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    app.update(cx, |app, cx| {
        app.persist_config = false;
        app.open_file("reference.excalidraw", cx);
    });
    cx.run_until_parked();

    // Deleting the only instance of an untouched abstract graph node removes
    // its catalog entry and generated implementation files.
    app.update(cx, |app, cx| {
        app.quick_add_abstract_graph_node(Vec2::new(420.0, 260.0), cx);
        app.finish_node_title_edit(true, cx);
    });
    app.read_with(cx, |_app, _| {
        assert!(root_path.join("node_1.excalidraw").is_file());
        assert!(root_path.join("node_1.vars").is_file());
        let catalog = std::fs::read_to_string(root_path.join(".saber")).unwrap();
        assert!(catalog.contains("\"node_1\""));
    });
    app.update(cx, |app, cx| app.delete_selection(cx));
    app.read_with(cx, |app, _| {
        assert!(
            app.status.contains("Removed unused abstract node: node_1"),
            "{}",
            app.status
        );
        let catalog = std::fs::read_to_string(root_path.join(".saber")).unwrap();
        assert!(!catalog.contains("\"node_1\""));
        assert!(!root_path.join("node_1.excalidraw").exists());
        assert!(!root_path.join("node_1.vars").exists());
        assert!(
            !app.project
                .as_ref()
                .unwrap()
                .model
                .nodes
                .iter()
                .any(|node| node.name == "node_1")
        );
    });

    // A modified stub is preserved when its last instance is deleted.
    app.update(cx, |app, cx| {
        app.quick_add_abstract_graph_node(Vec2::new(420.0, 260.0), cx);
        app.finish_node_title_edit(true, cx);
    });
    let stub_path = root_path.join("node_1.excalidraw");
    let vars_path = root_path.join("node_1.vars");
    let vars_original = std::fs::read_to_string(&vars_path).unwrap();
    let vars_modified = vars_original.replace("\"value\": 0", "\"value\": 1");
    assert_ne!(vars_modified, vars_original);
    std::fs::write(&vars_path, vars_modified).unwrap();
    app.update(cx, |app, cx| app.delete_selection(cx));
    app.read_with(cx, |app, _| {
        assert!(
            !app.status.contains("Removed unused abstract node"),
            "{}",
            app.status
        );
        assert!(stub_path.is_file());
        assert!(root_path.join("node_1.vars").is_file());
        let catalog = std::fs::read_to_string(root_path.join(".saber")).unwrap();
        assert!(catalog.contains("\"node_1\""));
    });

    // Script abstract nodes also clean up their script file and empty .tests.
    app.update(cx, |app, _cx| {
        let mut state = NewNodeState::new(String::new(), Some(Vec2::new(1000.0, 600.0)));
        state.agent_enabled = false;
        state.is_abstract = true;
        state.name = TextField::new("temp_script");
        state.sync_script_from_name();
        state.inputs[0].data_type = TextField::new("int");
        state.outputs[0].name = TextField::new("value");
        state.outputs[0].data_type = TextField::new("string");
        state.outputs[0].mock = TextField::new("\"ok\"");
        app.modal = Some(Modal::NewNode(state));
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.submit_modal(window, cx));
    });
    cx.run_until_parked();
    app.update(cx, |app, _cx| {
        let ref_index = app
            .tabs
            .iter()
            .position(|tab| tab.path == "reference.excalidraw")
            .unwrap();
        app.active_tab = Some(ref_index);
    });
    app.read_with(cx, |app, _| {
        assert!(root_path.join("temp_script.py").is_file());
        assert!(root_path.join(".tests").is_file());
        assert!(app.active_graph().unwrap().selected_node.is_some());
    });
    app.update(cx, |app, cx| app.delete_selection(cx));
    app.read_with(cx, |app, _| {
        assert!(
            app.status
                .contains("Removed unused abstract node: temp_script"),
            "{}",
            app.status
        );
        assert!(!root_path.join("temp_script.py").exists());
        assert!(!root_path.join(".tests").exists());
        let catalog = std::fs::read_to_string(root_path.join(".saber")).unwrap();
        assert!(!catalog.contains("\"temp_script\""));
        assert!(catalog.contains("\"node_1\""));
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn use_as_node_and_remove_as_node_context_actions(cx: &mut TestAppContext) {
    let temp_root = temp_fixture("use-graph-node");
    let root = temp_root.to_string_lossy().to_string();
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);

    app.update(cx, |app, _cx| {
        app.sidebar_context_menu = Some(SidebarContextMenu {
            path: "branch.excalidraw".into(),
            x: 10.0,
            y: 10.0,
        });
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.sidebar_context_menu_use_as_graph_node(window, cx);
        });
    });
    app.read_with(cx, |app, _| {
        assert!(app.sidebar_context_menu.is_none());
        match &app.modal {
            Some(Modal::UseGraphNode(state)) => {
                assert_eq!(state.graph_path, "branch.excalidraw");
                assert_eq!(state.name.value, "branch");
                assert!(state.load_error.is_none());
            }
            _ => panic!("expected use graph node modal"),
        }
    });
    cx.run_until_parked();
    app.update(cx, |app, _cx| {
        if let Some(Modal::UseGraphNode(state)) = app.modal.as_mut() {
            state.name = TextField::new("branch_node");
        }
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.submit_modal(window, cx));
    });
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        let model = &app.project.as_ref().unwrap().model;
        let definition =
            graph_node_for_path(model, "branch.excalidraw").expect("registered graph node");
        assert_eq!(definition.name, "branch_node");
        assert_eq!(definition.kind, saber_core::model::NodeKind::Graph);
    });
    let catalog = std::fs::read_to_string(std::path::Path::new(&root).join(".saber")).unwrap();
    assert!(catalog.contains("branch_node"));
    assert!(catalog.contains("\"kind\": \"graph\""));

    // Right-clicking the registered graph file now offers removal instead.
    app.update(cx, |app, _cx| {
        app.sidebar_context_menu = Some(SidebarContextMenu {
            path: "branch.excalidraw".into(),
            x: 10.0,
            y: 10.0,
        });
    });
    app.update(cx, |app, cx| {
        app.sidebar_context_menu_remove_graph_node(cx);
    });
    app.read_with(cx, |app, _| {
        assert!(app.sidebar_context_menu.is_none());
        let model = &app.project.as_ref().unwrap().model;
        assert!(graph_node_for_path(model, "branch.excalidraw").is_none());
        assert!(!model.nodes.iter().any(|node| node.name == "branch_node"));
    });
    assert!(
        std::path::Path::new(&root)
            .join("branch.excalidraw")
            .is_file()
    );
    let catalog = std::fs::read_to_string(std::path::Path::new(&root).join(".saber")).unwrap();
    assert!(!catalog.contains("branch_node"));
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn sidebar_node_click_inspects_instead_of_inserting_and_edits_contract(
    cx: &mut TestAppContext,
) {
    let temp_root = temp_fixture("inspect-node-contract");
    let root = temp_root.to_string_lossy().to_string();
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    app.update(cx, |app, cx| {
        app.open_file("reference.excalidraw", cx);
    });
    cx.run_until_parked();

    let definition = app.read_with(cx, |app, _| {
        app.project
            .as_ref()
            .unwrap()
            .model
            .nodes
            .iter()
            .find(|node| node.name == "increment")
            .cloned()
            .unwrap()
    });
    let before = app.read_with(cx, |app, _| app.active_graph().unwrap().graph.nodes.len());
    app.update(cx, |app, cx| {
        app.inspect_sidebar_node(definition.clone(), cx);
    });
    app.read_with(cx, |app, _| {
        assert_eq!(app.active_graph().unwrap().graph.nodes.len(), before);
        assert_eq!(
            app.inspected_node.as_ref().map(|node| node.name.as_str()),
            Some("increment")
        );
        assert!(app.active_graph().unwrap().selected_node.is_none());
    });

    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.open_edit_contract_for_definition(&definition, window, cx);
        });
    });
    app.read_with(cx, |app, _| {
        assert!(matches!(app.modal, Some(Modal::EditContract(_))));
    });
    app.update(cx, |app, _cx| {
        if let Some(Modal::EditContract(state)) = app.modal.as_mut() {
            state.comment = TextField::new("adds one");
        }
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.submit_modal(window, cx));
    });
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        assert_eq!(
            app.inspected_node
                .as_ref()
                .and_then(|node| node.comment.as_deref()),
            Some("adds one")
        );
    });
    let catalog = std::fs::read_to_string(std::path::Path::new(&root).join(".saber")).unwrap();
    assert!(catalog.contains("\"comment\": \"adds one\""));
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn rename_and_delete_files_guard_dirty_tabs_and_rescan(cx: &mut TestAppContext) {
    let temp_root = temp_fixture("file-ops");
    let root = temp_root.to_string_lossy().to_string();
    std::fs::write(temp_root.join("notes.txt"), "hello").unwrap();
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    app.update(cx, |app, cx| {
        app.open_file("notes.txt", cx);
    });

    app.update(cx, |app, cx| {
        let new_path = app.rename_file_to("notes.txt", "renamed.txt").unwrap();
        assert_eq!(new_path, "renamed.txt");
        cx.notify();
    });
    app.read_with(cx, |app, _| {
        assert!(!std::path::Path::new(&root).join("notes.txt").exists());
        assert!(std::path::Path::new(&root).join("renamed.txt").is_file());
        assert_eq!(
            app.active_tab().map(|tab| tab.path.as_str()),
            Some("renamed.txt")
        );
        assert!(
            app.project
                .as_ref()
                .unwrap()
                .model
                .entries
                .iter()
                .any(|entry| entry.relative_path == "renamed.txt")
        );
    });

    // Dirty open tab blocks deletion until saved/discarded.
    app.update(cx, |app, cx| {
        if let Some(tab) = app.tabs.iter_mut().find(|tab| tab.path == "renamed.txt")
            && let TabBody::Text(text) = &mut tab.body
        {
            text.content.push_str(" dirty");
        }
        app.request_delete_file("renamed.txt", cx);
    });
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        assert!(app.status.contains("unsaved changes"), "{}", app.status);
        assert!(std::path::Path::new(&root).join("renamed.txt").is_file());
    });

    // Clean tab shows confirmation, then deletes file, closes tab, rescans.
    app.update(cx, |app, cx| {
        if let Some(tab) = app.tabs.iter_mut().find(|tab| tab.path == "renamed.txt")
            && let TabBody::Text(text) = &mut tab.body
        {
            text.content = "hello".into();
            text.saved_content = "hello".into();
        }
        app.request_delete_file("renamed.txt", cx);
    });
    app.read_with(cx, |app, _| match &app.modal {
        Some(Modal::Confirm {
            action: PendingAction::DeleteFile(path),
            ..
        }) => assert_eq!(path, "renamed.txt"),
        _ => panic!("expected delete confirmation"),
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.submit_modal(window, cx));
    });
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        assert!(!std::path::Path::new(&root).join("renamed.txt").exists());
        assert!(app.tabs.iter().all(|tab| tab.path != "renamed.txt"));
        assert!(
            app.project
                .as_ref()
                .unwrap()
                .model
                .entries
                .iter()
                .all(|entry| entry.relative_path != "renamed.txt")
        );
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn check_report_diagnostics_merge_into_graph_and_clear_on_edit(cx: &mut TestAppContext) {
    let temp_root = temp_fixture("check-merge");
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    app.update(cx, |app, cx| {
        app.open_file("reference.excalidraw", cx);
    });
    cx.run_until_parked();
    let before = app.read_with(cx, |app, _| app.active_graph().unwrap().diagnostics.len());
    let report = serde_json::json!({
        "ok": false,
        "compiled": 0,
        "failed": 1,
        "nodes": [
            {
                "nodeId": "node-source",
                "nodeName": "source",
                "status": "failed",
                "errorType": "syntax-error",
                "message": "bad source"
            }
        ],
        "diagnostics": [
            {
                "severity": "warning",
                "code": "unused-pin",
                "message": "unused output",
                "elementId": "node-source"
            },
            {
                "severity": "error",
                "code": "graph-wide",
                "message": "graph problem",
                "elementId": "not-in-graph"
            }
        ],
        "error": {
            "phase": "compile",
            "message": "bad source",
            "nodeId": "node-source",
            "nodeName": "source",
            "type": "syntax-error"
        }
    });
    let result = Ok(saber_host::workspace::CheckGraphResult {
        ok: false,
        exit_code: Some(1),
        stdout: "{}".into(),
        stderr: String::new(),
        report: Some(report),
        timed_out: false,
        duration_ms: 5,
        interpreter: Some("python".into()),
        message: None,
    });
    app.update(cx, |app, cx| {
        app.apply_check_result("reference.excalidraw", &result);
        cx.notify();
    });
    app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        assert!(graph.diagnostics.len() > before);
        assert!(graph.diagnostics.iter().any(|d| {
            d.code == "unused-pin"
                && d.severity == Severity::Warning
                && d.element_id.as_deref() == Some("node-source")
        }));
        assert!(graph.diagnostics.iter().any(|d| {
            d.code == "syntax-error" && d.element_id.as_deref() == Some("node-source")
        }));
        assert!(
            graph
                .diagnostics
                .iter()
                .any(|d| d.code == "graph-wide" && d.element_id.is_none())
        );
        assert_eq!(graph.check_diagnostics.len(), 3);
    });

    // Structural edit clears stale compiler results.
    app.update(cx, |app, cx| {
        if let Some(graph) = app.active_graph_mut() {
            graph.graph.nodes.pop();
        }
        app.commit_active_graph(None);
        cx.notify();
    });
    app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        assert!(graph.check_diagnostics.is_empty());
        assert!(
            graph
                .diagnostics
                .iter()
                .all(|d| d.code != "unused-pin" && d.code != "graph-wide")
        );
    });

    // Errors from the host fall back to a graph-level diagnostic.
    let failed = Err("compiler unavailable".to_string());
    app.update(cx, |app, cx| {
        app.apply_check_result("reference.excalidraw", &failed);
        cx.notify();
    });
    app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        assert!(graph.diagnostics.iter().any(|d| {
            d.code == "check-error"
                && d.message.contains("compiler unavailable")
                && d.element_id.is_none()
        }));
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn inspector_node_tests_add_delete_and_reload(cx: &mut TestAppContext) {
    let temp_root = temp_fixture("node-tests");
    let root = temp_root.to_string_lossy().to_string();
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    app.update(cx, |app, cx| {
        app.open_file("reference.excalidraw", cx);
    });
    cx.run_until_parked();
    app.update(cx, |app, cx| {
        app.add_test_case_for_node("node-source", cx);
    });
    app.read_with(cx, |app, _| {
        let project = app.project.as_ref().unwrap();
        let suite = project
            .model
            .test_suites
            .iter()
            .find(|suite| suite.node_name == "source")
            .expect("source suite indexed");
        assert_eq!(suite.cases.len(), 1);
        assert_eq!(suite.tests_path, ".tests");
        assert_eq!(suite.cases[0].name, "case 1");
        let raw = std::fs::read_to_string(std::path::Path::new(&root).join(".tests")).unwrap();
        assert!(raw.contains("\"source\""));
    });
    app.update(cx, |app, cx| {
        app.add_test_case_for_node("node-source", cx);
    });
    app.update(cx, |app, cx| {
        app.delete_test_case_for_node("node-source", 0, cx);
    });
    app.read_with(cx, |app, _| {
        let suite = app
            .project
            .as_ref()
            .unwrap()
            .model
            .test_suites
            .iter()
            .find(|suite| suite.node_name == "source")
            .unwrap();
        assert_eq!(suite.cases.len(), 1);
        assert_eq!(suite.cases[0].name, "case 2");
    });
    app.update(cx, |app, cx| {
        app.delete_test_case_for_node("node-source", 0, cx);
    });
    app.read_with(cx, |app, _| {
        assert!(
            app.project
                .as_ref()
                .unwrap()
                .model
                .test_suites
                .iter()
                .all(|suite| suite.node_name != "source")
        );
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn inspector_docstring_loads_and_caches(cx: &mut TestAppContext) {
    let temp_root = temp_fixture("docstring");
    let script_path = temp_root.join("scripts/math.py");
    let original = std::fs::read_to_string(&script_path).unwrap();
    let updated = original.replace(
        "def source() -> int:\n    return 41",
        "def source() -> int:\n    \"\"\"Returns the source value.\"\"\"\n    return 41",
    );
    std::fs::write(&script_path, updated).unwrap();
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    app.update(cx, |app, cx| {
        app.open_file("reference.excalidraw", cx);
        let graph = app.active_graph_mut().unwrap();
        graph.selected_node = Some("node-source".into());
        graph.selected_nodes = vec!["node-source".into()];
        cx.notify();
    });
    cx.run_until_parked();
    app.update(cx, |app, cx| {
        app.ensure_selected_docstring(cx);
    });
    cx.run_until_parked();
    let mut tries = 0;
    loop {
        let state = app.read_with(cx, |app, _| {
            app.active_graph().and_then(|graph| {
                graph
                    .docstrings
                    .get("python:scripts/math.py:source")
                    .cloned()
            })
        });
        if matches!(state, Some(DocstringState::Loaded(_))) || tries > 40 {
            break;
        }
        tries += 1;
        cx.run_until_parked();
    }
    app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        assert_eq!(
            graph.docstrings.get("python:scripts/math.py:source"),
            Some(&DocstringState::Loaded(Some(
                "Returns the source value.".into()
            )))
        );
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn canvas_marquee_selection_adds_shift_and_click_deselects(cx: &mut TestAppContext) {
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    let (first_id, second_id) = app.update(cx, |app, cx| {
        let graph = app.active_graph_mut().unwrap();
        graph.graph.comments.clear();
        graph.graph.wires.clear();
        let ids: Vec<String> = graph
            .graph
            .nodes
            .iter()
            .map(|node| node.id.clone())
            .collect();
        for (index, node) in graph.graph.nodes.iter_mut().enumerate() {
            if index == 0 {
                node.x = 100.0;
                node.y = 100.0;
                node.width = 180.0;
                node.height = 100.0;
            } else if index == 1 {
                node.x = 420.0;
                node.y = 100.0;
                node.width = 180.0;
                node.height = 100.0;
            } else {
                node.x = 5000.0;
                node.y = 5000.0;
            }
        }
        graph.clear_selection();
        cx.notify();
        (ids[0].clone(), ids[1].clone())
    });
    cx.run_until_parked();

    let start = screen_point(&app, cx, Vec2::new(40.0, 40.0));
    let end = screen_point(&app, cx, Vec2::new(350.0, 260.0));
    cx.simulate_mouse_move(start, None, Modifiers::default());
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        assert!(graph.selected_nodes.contains(&first_id));
        assert!(!graph.selected_nodes.contains(&second_id));
    });

    // Tiny background drag behaves like click-to-deselect.
    let empty = screen_point(&app, cx, Vec2::new(60.0, 320.0));
    cx.simulate_mouse_down(empty, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(empty, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    app.read_with(cx, |app, _| {
        assert!(app.active_graph().unwrap().selected_nodes.is_empty());
    });

    // Shift marquee adds to existing selection.
    app.update(cx, |app, cx| {
        let graph = app.active_graph_mut().unwrap();
        graph.select_only_node(&second_id);
        cx.notify();
    });
    let start = screen_point(&app, cx, Vec2::new(40.0, 40.0));
    let end = screen_point(&app, cx, Vec2::new(350.0, 260.0));
    let shift = Modifiers {
        shift: true,
        ..Default::default()
    };
    cx.simulate_mouse_move(start, None, shift);
    cx.simulate_mouse_down(start, MouseButton::Left, shift);
    cx.simulate_mouse_move(end, Some(MouseButton::Left), shift);
    cx.simulate_mouse_up(end, MouseButton::Left, shift);
    cx.run_until_parked();
    app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        assert!(graph.selected_nodes.contains(&first_id));
        assert!(graph.selected_nodes.contains(&second_id));
    });
}

#[gpui::test]
async fn canvas_node_drag_snaps_to_grid(cx: &mut TestAppContext) {
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    app.update(cx, |app, _cx| {
        app.config.snap_to_grid = true;
    });
    let node_id = app.update(cx, |app, cx| {
        let graph = app.active_graph_mut().unwrap();
        graph.graph.comments.clear();
        graph.graph.wires.clear();
        let node = graph.graph.nodes.first_mut().unwrap();
        node.x = 100.0;
        node.y = 100.0;
        node.width = 180.0;
        node.height = 100.0;
        cx.notify();
        node.id.clone()
    });
    cx.run_until_parked();
    let start = screen_point(&app, cx, Vec2::new(120.0, 112.0));
    let end = screen_point(&app, cx, Vec2::new(160.0, 125.0));
    cx.simulate_mouse_move(start, None, Modifiers::default());
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    app.read_with(cx, |app, _| {
        let node = app
            .active_graph()
            .unwrap()
            .graph
            .node(&node_id)
            .unwrap()
            .clone();
        assert_eq!(node.x, 144.0);
        assert_eq!(node.y, 108.0);
        assert_eq!(node.x % GRID_SIZE, 0.0);
        assert_eq!(node.y % GRID_SIZE, 0.0);
    });

    app.update(cx, |app, cx| {
        app.config.snap_to_grid = false;
        cx.notify();
    });
    let before = app.read_with(cx, |app, _| {
        let node = app.active_graph().unwrap().graph.node(&node_id).unwrap();
        (node.x, node.y)
    });
    let start = screen_point(&app, cx, Vec2::new(before.0 + 20.0, before.1 + 12.0));
    let end = screen_point(&app, cx, Vec2::new(before.0 + 31.0, before.1 + 19.0));
    cx.simulate_mouse_move(start, None, Modifiers::default());
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    app.read_with(cx, |app, _| {
        let node = app.active_graph().unwrap().graph.node(&node_id).unwrap();
        assert!((node.x - (before.0 + 11.0)).abs() < 0.5, "x was {}", node.x);
        assert!((node.y - (before.1 + 7.0)).abs() < 0.5, "y was {}", node.y);
    });
}

#[gpui::test]
async fn canvas_clipboard_copy_paste_cut_and_duplicate_undo(cx: &mut TestAppContext) {
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    let base_count = app.read_with(cx, |app, _| app.active_graph().unwrap().graph.nodes.len());
    cx.simulate_keystrokes("s");
    cx.simulate_input("source");
    cx.simulate_keystrokes("enter");
    let original_id = app.read_with(cx, |app, _| {
        app.active_graph().unwrap().selected_node.clone().unwrap()
    });
    let original_pos = app.read_with(cx, |app, _| {
        let node = app
            .active_graph()
            .unwrap()
            .graph
            .node(&original_id)
            .unwrap();
        (node.x, node.y)
    });

    cx.simulate_keystrokes("ctrl-c");
    cx.simulate_keystrokes("ctrl-v");
    app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        assert_eq!(graph.graph.nodes.len(), base_count + 1);
        let pasted_id = graph.selected_node.clone().unwrap();
        assert_ne!(pasted_id, original_id);
        let pasted = graph.graph.node(&pasted_id).unwrap();
        assert_eq!(pasted.x, original_pos.0 + 32.0);
        assert_eq!(pasted.y, original_pos.1 + 32.0);
    });
    cx.simulate_keystrokes("ctrl-z");
    app.read_with(cx, |app, _| {
        assert_eq!(app.active_graph().unwrap().graph.nodes.len(), base_count);
    });

    // Duplicate works on the current selection and is undoable.
    app.update(cx, |app, cx| {
        app.active_graph_mut()
            .unwrap()
            .select_only_node(&original_id);
        cx.notify();
    });
    cx.simulate_keystrokes("ctrl-d");
    app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        assert_eq!(graph.graph.nodes.len(), base_count + 1);
        let duplicate_id = graph.selected_node.clone().unwrap();
        let duplicate = graph.graph.node(&duplicate_id).unwrap();
        assert_eq!(duplicate.x, original_pos.0 + 32.0);
        assert_eq!(duplicate.y, original_pos.1 + 32.0);
    });
    cx.simulate_keystrokes("ctrl-z");
    app.read_with(cx, |app, _| {
        assert_eq!(app.active_graph().unwrap().graph.nodes.len(), base_count);
    });

    // Cut removes the node but leaves it on the clipboard for paste.
    app.update(cx, |app, cx| {
        app.active_graph_mut()
            .unwrap()
            .select_only_node(&original_id);
        cx.notify();
    });
    cx.simulate_keystrokes("ctrl-x");
    app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        assert_eq!(graph.graph.nodes.len(), base_count - 1);
        assert!(graph.graph.node(&original_id).is_none());
    });
    cx.simulate_keystrokes("ctrl-v");
    app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        assert_eq!(graph.graph.nodes.len(), base_count);
        let pasted_id = graph.selected_node.clone().unwrap();
        assert_ne!(pasted_id, original_id);
    });
}

#[gpui::test]
async fn canvas_wire_waypoints_style_and_delete(cx: &mut TestAppContext) {
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    let (wire_id, wire_point, initial_wires) = app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        let wire = graph.graph.wires.first().unwrap().clone();
        let points = sample_wire_polyline(&graph.graph, &wire);
        let point = points[points.len() / 2];
        (wire.id.clone(), point, graph.graph.wires.len())
    });
    app.update(cx, |app, cx| {
        app.add_wire_waypoint_at(&wire_id, wire_point, cx);
    });
    app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        assert_eq!(graph.selected_wire.as_deref(), Some(wire_id.as_str()));
        let wire = graph
            .graph
            .wires
            .iter()
            .find(|wire| wire.id == wire_id)
            .unwrap();
        assert_eq!(wire.waypoints.len(), 1);
        let waypoint = wire.waypoints[0];
        let distance =
            ((waypoint.x - wire_point.x).powi(2) + (waypoint.y - wire_point.y).powi(2)).sqrt();
        assert!(
            distance < 40.0,
            "waypoint should project near wire, got {distance}"
        );
    });
    app.update(cx, |app, cx| {
        app.set_selected_wire_style(WireStyle::Orthogonal, cx);
    });
    app.read_with(cx, |app, _| {
        let wire = app
            .active_graph()
            .unwrap()
            .graph
            .wires
            .iter()
            .find(|wire| wire.id == wire_id)
            .unwrap();
        assert_eq!(wire.style, WireStyle::Orthogonal);
    });
    app.update(cx, |app, cx| {
        app.set_selected_wire_style(WireStyle::Straight, cx);
    });
    app.read_with(cx, |app, _| {
        let wire = app
            .active_graph()
            .unwrap()
            .graph
            .wires
            .iter()
            .find(|wire| wire.id == wire_id)
            .unwrap();
        assert_eq!(wire.style, WireStyle::Straight);
    });
    app.update(cx, |app, cx| {
        app.set_selected_wire_style(WireStyle::Curved, cx);
        app.remove_wire_waypoint(&wire_id, 0, cx);
    });
    app.read_with(cx, |app, _| {
        let wire = app
            .active_graph()
            .unwrap()
            .graph
            .wires
            .iter()
            .find(|wire| wire.id == wire_id)
            .unwrap();
        assert_eq!(wire.style, WireStyle::Curved);
        assert!(wire.waypoints.is_empty());
    });
    app.update(cx, |app, cx| {
        app.add_wire_waypoint_at(&wire_id, wire_point, cx);
        app.clear_selected_wire_waypoints(cx);
    });
    app.read_with(cx, |app, _| {
        let wire = app
            .active_graph()
            .unwrap()
            .graph
            .wires
            .iter()
            .find(|wire| wire.id == wire_id)
            .unwrap();
        assert!(wire.waypoints.is_empty());
    });
    app.update(cx, |app, cx| {
        app.delete_selected_wire(cx);
    });
    app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        assert_eq!(graph.graph.wires.len(), initial_wires - 1);
        assert!(graph.selected_wire.is_none());
        assert!(!graph.graph.wires.iter().any(|wire| wire.id == wire_id));
    });
    cx.simulate_keystrokes("ctrl-z");
    app.read_with(cx, |app, _| {
        assert_eq!(app.active_graph().unwrap().graph.wires.len(), initial_wires);
    });
}

#[gpui::test]
async fn canvas_node_context_menu_duplicate_and_delete(cx: &mut TestAppContext) {
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    let (node_id, center, base_count) = app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        let node = graph.graph.nodes.first().unwrap().clone();
        (
            node.id.clone(),
            Vec2::new(node.x + node.width / 2.0, node.y + node.height / 2.0),
            graph.graph.nodes.len(),
        )
    });
    cx.run_until_parked();
    let point = screen_point(&app, cx, center);
    cx.simulate_mouse_move(point, None, Modifiers::default());
    cx.simulate_mouse_down(point, MouseButton::Right, Modifiers::default());
    cx.run_until_parked();
    app.read_with(cx, |app, _| {
        let menu = app.context_menu.as_ref().expect("context menu open");
        assert_eq!(menu.node_id, node_id);
        assert!(
            app.active_graph()
                .unwrap()
                .selected_nodes
                .contains(&node_id)
        );
    });
    app.update(cx, |app, cx| {
        app.context_menu_duplicate(cx);
    });
    app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        assert_eq!(graph.graph.nodes.len(), base_count + 1);
        assert!(graph.selected_node.is_some());
        assert!(app.context_menu.is_none());
    });
    let duplicate_id = app.read_with(cx, |app, _| {
        app.active_graph().unwrap().selected_node.clone().unwrap()
    });
    app.update(cx, |app, cx| {
        app.open_node_context_menu(duplicate_id.clone(), Vec2::new(40.0, 40.0), cx);
        app.context_menu_delete(cx);
    });
    app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        assert_eq!(graph.graph.nodes.len(), base_count);
        assert!(graph.graph.node(&duplicate_id).is_none());
        assert!(app.context_menu.is_none());
    });
}

#[gpui::test]
async fn canvas_background_context_menu_adds_and_creates_nodes(cx: &mut TestAppContext) {
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    cx.run_until_parked();
    let (point, expected_world) = app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        let origin = app.canvas_origin.get();
        let size = app.canvas_size.get();
        let mut found = None;
        for step_x in [0.85f32, 0.7, 0.55, 0.4, 0.25] {
            for step_y in [0.85f32, 0.7, 0.55, 0.4, 0.25] {
                let local = Vec2::new(size.x * step_x, size.y * step_y);
                let world = graph.viewport.screen_to_world(local);
                let hits_node = graph.graph.nodes.iter().any(|node| {
                    world.x >= node.x
                        && world.x <= node.x + node.width
                        && world.y >= node.y
                        && world.y <= node.y + node.height
                });
                if !hits_node {
                    found = Some((local, world));
                    break;
                }
            }
            if found.is_some() {
                break;
            }
        }
        let (local, world) = found.expect("empty canvas point");
        (point(px(origin.x + local.x), px(origin.y + local.y)), world)
    });

    cx.simulate_mouse_move(point, None, Modifiers::default());
    cx.simulate_mouse_down(point, MouseButton::Right, Modifiers::default());
    cx.run_until_parked();
    app.read_with(cx, |app, _| {
        let menu = app
            .canvas_context_menu
            .as_ref()
            .expect("canvas context menu open");
        assert!(app.context_menu.is_none());
        assert!((menu.world.x - expected_world.x).abs() < 0.5);
        assert!((menu.world.y - expected_world.y).abs() < 0.5);
    });

    cx.simulate_keystrokes("escape");
    app.read_with(cx, |app, _| {
        assert!(app.canvas_context_menu.is_none());
    });

    cx.simulate_mouse_down(point, MouseButton::Right, Modifiers::default());
    cx.run_until_parked();
    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.context_menu_add_node(window, cx);
        });
    });
    app.read_with(cx, |app, _| match &app.modal {
        Some(Modal::NodeSearch {
            mode: SearchMode::Insert,
            world,
            ..
        }) => {
            assert_eq!(*world, app.active_graph().unwrap().pointer_world);
            assert!(app.canvas_context_menu.is_none());
        }
        _ => panic!("expected add node search modal"),
    });
    app.update(cx, |app, _| app.modal = None);

    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.open_canvas_context_menu(Vec2::new(40.0, 40.0), Vec2::new(320.0, 240.0), cx);
            app.context_menu_create_node(window, cx);
        });
    });
    app.read_with(cx, |app, _| match &app.modal {
        Some(Modal::NewNode(state)) => {
            assert_eq!(state.directory, "");
            assert_eq!(state.insert_world, Some(Vec2::new(320.0, 240.0)));
            assert!(app.canvas_context_menu.is_none());
        }
        _ => panic!("expected create node modal"),
    });
}

#[gpui::test]
async fn sidebar_file_context_menu_renames_and_deletes(cx: &mut TestAppContext) {
    let temp_root = temp_fixture("sidebar-context");
    std::fs::write(temp_root.join("notes.txt"), "hello").unwrap();
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);

    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.open_sidebar_context_menu_at("notes.txt".into(), 40.0, 90.0, window, cx);
        });
    });
    app.read_with(cx, |app, _| {
        let menu = app
            .sidebar_context_menu
            .as_ref()
            .expect("sidebar context menu open");
        assert_eq!(menu.path, "notes.txt");
        assert_eq!(menu.x, 40.0);
        assert_eq!(menu.y, 90.0);
        assert!(app.context_menu.is_none());
        assert!(app.canvas_context_menu.is_none());
    });

    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.sidebar_context_menu_rename(window, cx));
    });
    app.read_with(cx, |app, _| {
        assert!(app.sidebar_context_menu.is_none());
        match &app.modal {
            Some(Modal::RenameFile { path, name, .. }) => {
                assert_eq!(path, "notes.txt");
                assert_eq!(name.value, "notes.txt");
            }
            _ => panic!("expected rename modal"),
        }
    });
    app.update(cx, |app, _| app.modal = None);

    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.open_sidebar_context_menu_at("notes.txt".into(), 40.0, 90.0, window, cx);
        });
    });
    app.update(cx, |app, cx| app.sidebar_context_menu_delete(cx));
    app.read_with(cx, |app, _| {
        assert!(app.sidebar_context_menu.is_none());
        match &app.modal {
            Some(Modal::Confirm {
                message,
                action: PendingAction::DeleteFile(path),
            }) => {
                assert_eq!(path, "notes.txt");
                assert!(message.contains("notes.txt"));
            }
            _ => panic!("expected delete confirmation"),
        }
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn nested_graph_overlay_opens_edits_undoes_saves_back_and_closes(cx: &mut TestAppContext) {
    let unique = format!(
        "saber-overlay-test-{}-{}",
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
        app.open_graph_in_place(
            "branch.excalidraw".into(),
            Some("node-inner".into()),
            Some("inner".into()),
            cx,
        );
    });
    cx.run_until_parked();
    let (root_node_count, overlay_node_count) = app.read_with(cx, |app, _| {
        let root = app.active_root_graph().unwrap();
        assert_eq!(root.path, "reference.excalidraw");
        assert_eq!(root.overlays.len(), 1);
        assert_eq!(root.overlays[0].path, "branch.excalidraw");
        assert_eq!(root.overlays[0].overlay_node_name.as_deref(), Some("inner"));
        assert_eq!(app.active_graph().unwrap().path, "branch.excalidraw");
        (root.graph.nodes.len(), root.overlays[0].graph.nodes.len())
    });

    // Authoring shortcuts target the active overlay, with its own history.
    cx.simulate_keystrokes("a");
    cx.simulate_input("literal");
    cx.simulate_keystrokes("enter");
    app.read_with(cx, |app, _| {
        let root = app.active_root_graph().unwrap();
        assert_eq!(root.graph.nodes.len(), root_node_count);
        let overlay = app.active_graph().unwrap();
        assert_eq!(overlay.graph.nodes.len(), overlay_node_count + 1);
        assert!(overlay.any_dirty());
        assert!(root.overlays[0].history.can_undo());
    });
    cx.simulate_keystrokes("ctrl-z");
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.active_graph().unwrap().graph.nodes.len(),
            overlay_node_count
        );
    });
    cx.simulate_keystrokes("ctrl-shift-z");
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.active_graph().unwrap().graph.nodes.len(),
            overlay_node_count + 1
        );
    });
    cx.simulate_keystrokes("ctrl-s");
    cx.run_until_parked();
    app.read_with(cx, |app, _| {
        let root = app.active_root_graph().unwrap();
        assert!(!root.overlays[0].any_dirty());
        assert!(!app.active_tab().unwrap().is_dirty());
    });
    let saved = std::fs::read_to_string(temp_root.join("branch.excalidraw")).unwrap();
    assert!(saved.contains("literal"));

    // Nested overlay stack: branch -> reference, then back/close navigation.
    app.update(cx, |app, cx| {
        app.open_graph_in_place(
            "reference.excalidraw".into(),
            Some("node-deep".into()),
            Some("deep".into()),
            cx,
        );
    });
    app.read_with(cx, |app, _| {
        let root = app.active_root_graph().unwrap();
        assert_eq!(root.overlays.len(), 2);
        assert_eq!(app.active_graph().unwrap().path, "reference.excalidraw");
        assert_eq!(
            app.active_graph().unwrap().overlay_node_name.as_deref(),
            Some("deep")
        );
    });
    app.update(cx, |app, cx| {
        app.overlay_back(cx);
    });
    app.read_with(cx, |app, _| {
        assert_eq!(app.active_root_graph().unwrap().overlays.len(), 1);
        assert_eq!(app.active_graph().unwrap().path, "branch.excalidraw");
    });
    app.update(cx, |app, cx| {
        app.overlay_crumb_to(0, cx);
    });
    app.read_with(cx, |app, _| {
        assert_eq!(app.active_root_graph().unwrap().overlays.len(), 1);
    });
    app.update(cx, |app, cx| {
        app.overlay_close_all(cx);
    });
    app.read_with(cx, |app, _| {
        let root = app.active_root_graph().unwrap();
        assert!(root.overlays.is_empty());
        assert_eq!(app.active_graph().unwrap().path, "reference.excalidraw");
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
        app.settings_section = SettingsSection::OpenCode;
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
async fn settings_fonts_picker_applies_and_resets_ui_and_code_families(cx: &mut TestAppContext) {
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    app.update(cx, |app, cx| {
        app.open_settings_modal_test();
        app.settings_section = SettingsSection::Fonts;
        app.available_fonts = vec![
            "DejaVu Sans".into(),
            "Inter".into(),
            "JetBrains Mono".into(),
        ];
        app.open_font_picker(FontTarget::Ui, cx);
    });
    cx.simulate_input("jet");
    cx.simulate_keystrokes("enter");
    app.read_with(cx, |app, _| {
        assert_eq!(app.config.ui_font, "JetBrains Mono");
        assert_eq!(ui_font_family().as_ref(), "JetBrains Mono");
        assert!(app.font_picker.is_none());
        assert!(matches!(app.modal, Some(Modal::Settings)));
    });

    app.update(cx, |app, cx| {
        app.open_font_picker(FontTarget::Code, cx);
    });
    // Escape closes the picker without dismissing Settings.
    cx.simulate_keystrokes("escape");
    app.read_with(cx, |app, _| {
        assert!(app.font_picker.is_none());
        assert!(matches!(app.modal, Some(Modal::Settings)));
    });

    app.update(cx, |app, cx| {
        app.set_font_family(FontTarget::Code, "  Inter  ", cx);
    });
    app.read_with(cx, |app, _| {
        assert_eq!(app.config.code_font, "Inter");
        assert_eq!(code_font_family().as_ref(), "Inter");
    });

    app.update(cx, |app, cx| {
        app.set_font_scale(1.3, cx);
        app.reset_font_families(cx);
    });
    app.read_with(cx, |app, _| {
        assert_eq!(app.config.ui_font, "");
        assert_eq!(app.config.code_font, "");
        assert_eq!(app.config.font_scale, 1.0);
        assert_eq!(ui_font_family().as_ref(), ".SystemUIFont");
        assert_eq!(code_font_family().as_ref(), "monospace");
        assert_eq!(crate::fonts::font_scale(), 1.0);
        assert!(app.font_picker.is_none());
    });
}

#[gpui::test]
async fn settings_font_scale_slider_drag_keyboard_and_metrics(cx: &mut TestAppContext) {
    use gpui::point;

    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    app.update(cx, |app, cx| {
        app.open_settings_modal_test();
        app.settings_section = SettingsSection::Fonts;
        cx.notify();
    });
    cx.run_until_parked();

    let (track_x, track_width) = app.read_with(cx, |app, _| app.font_scale_track.get());
    assert!(track_width > 0.0);

    app.update(cx, |app, cx| {
        app.begin_font_scale_drag(track_x + track_width * 0.5, cx);
    });
    app.read_with(cx, |app, _| {
        assert!((app.config.font_scale - 1.15).abs() < 1e-6);
        assert!((crate::fonts::font_scale() - 1.15).abs() < 1e-6);
        assert_eq!(font_px(10.0), px(11.5));
        assert!((crate::text_editor::text_editor_line_height() - 23.0).abs() < 1e-6);
    });
    app.update(cx, |app, cx| app.finish_font_scale_drag(cx));

    cx.simulate_keystrokes("right");
    app.read_with(cx, |app, _| {
        assert!((app.config.font_scale - 1.20).abs() < 1e-6);
        assert!((crate::fonts::font_scale() - 1.20).abs() < 1e-6);
        assert!(matches!(app.modal, Some(Modal::Settings)));
    });

    cx.simulate_keystrokes("home");
    app.read_with(cx, |app, _| {
        assert!((app.config.font_scale - MIN_FONT_SCALE).abs() < 1e-6);
        assert!((crate::fonts::font_scale() - MIN_FONT_SCALE).abs() < 1e-6);
    });
    cx.simulate_keystrokes("end");
    app.read_with(cx, |app, _| {
        assert!((app.config.font_scale - MAX_FONT_SCALE).abs() < 1e-6);
        assert!((crate::fonts::font_scale() - MAX_FONT_SCALE).abs() < 1e-6);
    });

    app.update(cx, |app, cx| {
        app.set_font_scale(1.0, cx);
    });
    app.read_with(cx, |app, _| {
        assert_eq!(app.config.font_scale, 1.0);
        assert_eq!(crate::fonts::font_scale(), 1.0);
    });

    // Slider interaction via pointer coordinates is also accepted.
    let target = point(px(track_x + track_width), px(0.0));
    app.update(cx, |app, cx| {
        app.begin_font_scale_drag(target.x.as_f32(), cx);
        app.finish_font_scale_drag(cx);
    });
    app.read_with(cx, |app, _| {
        assert!((app.config.font_scale - MAX_FONT_SCALE).abs() < 1e-6);
    });
    app.update(cx, |app, cx| app.reset_font_families(cx));
}

#[gpui::test]
async fn settings_theme_and_keybinding_editing(cx: &mut TestAppContext) {
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    app.update(cx, |app, cx| {
        app.open_settings_modal_test();
        app.settings_section = SettingsSection::Shortcuts;
        app.start_binding_recording("insertNode".into(), cx);
    });
    cx.simulate_keystrokes("i");
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.config.keybindings.get("insertNode").map(String::as_str),
            Some("i")
        );
        assert!(app.recording_binding.is_none());
        assert!(app.binding_error.is_none());
    });

    // Conflicts are rejected and keep the editor recording.
    app.update(cx, |app, cx| {
        app.start_binding_recording("wireSelected".into(), cx);
    });
    cx.simulate_keystrokes("i");
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.config
                .keybindings
                .get("wireSelected")
                .map(String::as_str),
            Some("w")
        );
        assert!(app.recording_binding.is_some());
        assert!(
            app.binding_error
                .as_deref()
                .is_some_and(|error| error.contains("already used"))
        );
    });
    // Esc cancels recording without closing the settings modal.
    cx.simulate_keystrokes("escape");
    app.read_with(cx, |app, _| {
        assert!(app.recording_binding.is_none());
        assert!(app.binding_error.is_none());
        assert!(matches!(app.modal, Some(Modal::Settings)));
    });

    app.update(cx, |app, cx| {
        app.set_theme("tokyo-night", cx);
        app.set_theme_mode(ThemeMode::Light, cx);
    });
    app.read_with(cx, |app, _| {
        assert_eq!(app.config.theme, "tokyo-night");
        assert_eq!(app.config.theme_mode, "light");
        assert_eq!(
            normalize_theme_mode(&app.config.theme_mode),
            ThemeMode::Light
        );
    });

    // The edited shortcut is active immediately and the old one no longer fires.
    app.update(cx, |app, _| {
        app.modal = None;
    });
    cx.simulate_keystrokes("i");
    app.read_with(cx, |app, _| {
        assert!(matches!(
            app.modal,
            Some(Modal::NodeSearch {
                mode: SearchMode::Insert,
                ..
            })
        ));
    });
    app.update(cx, |app, _| {
        app.modal = None;
    });
    cx.simulate_keystrokes("a");
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
    });

    app.update(cx, |app, cx| {
        app.restore_default_keybindings(cx);
    });
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.config.keybindings.get("insertNode").map(String::as_str),
            Some("a")
        );
    });
    cx.simulate_keystrokes("a");
    app.read_with(cx, |app, _| {
        assert!(matches!(
            app.modal,
            Some(Modal::NodeSearch {
                mode: SearchMode::Insert,
                ..
            })
        ));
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

#[gpui::test]
async fn text_editor_selection_find_replace_mouse_and_clipboard(cx: &mut TestAppContext) {
    let temp_root = temp_fixture("text-editor");
    let root = temp_root.to_string_lossy().to_string();
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    app.update(cx, |app, cx| {
        app.open_file("scripts/math.py", cx);
    });
    cx.run_until_parked();
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.active_tab().map(|tab| tab.path.as_str()),
            Some("scripts/math.py")
        );
        let text = app.active_text().unwrap();
        assert_eq!(text.cursor, 0);
        assert_eq!(text.anchor, 0);
        let (origin, size) = (app.text_editor_origin.get(), app.text_editor_size.get());
        assert!(size.x > 0.0 && size.y > 0.0, "{origin:?} {size:?}");
    });

    // Keyboard selection is replaced by typing.
    for _ in 0..3 {
        cx.simulate_keystrokes("shift-right");
    }
    app.read_with(cx, |app, _| {
        let text = app.active_text().unwrap();
        assert_eq!(selection_range(text.anchor, text.cursor), Some((0, 3)));
    });
    cx.simulate_input("pub");
    app.read_with(cx, |app, _| {
        let text = app.active_text().unwrap();
        assert!(text.content.starts_with("pub source() -> int:"));
        assert_eq!(text.anchor, 3);
        assert_eq!(text.cursor, 3);
    });

    // Ctrl+A + Ctrl+C writes the whole buffer to the clipboard.
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_keystrokes("ctrl-c");
    app.read_with(cx, |app, _| {
        let text = app.active_text().unwrap();
        assert_eq!(
            selection_range(text.anchor, text.cursor),
            Some((0, text.content.len()))
        );
        assert_eq!(
            app.status,
            format!("Copied {} chars", text.content.chars().count())
        );
    });

    // Reset to a controlled buffer for find/replace.
    let content = "alpha beta alpha\nsecond alpha line\n";
    app.update(cx, |app, cx| {
        let text = app.active_text_mut().unwrap();
        text.content = content.into();
        text.saved_content = content.into();
        text.cursor = 0;
        text.anchor = 0;
        text.scroll_line = 0;
        text.find = None;
        cx.notify();
    });
    cx.run_until_parked();

    cx.simulate_keystrokes("ctrl-f");
    cx.simulate_input("alpha");
    app.read_with(cx, |app, _| {
        let text = app.active_text().unwrap();
        let find = text.find.as_ref().expect("find bar open");
        assert_eq!(find.query.value, "alpha");
        assert_eq!(selection_range(text.anchor, text.cursor), Some((0, 5)));
    });
    cx.simulate_keystrokes("enter");
    app.read_with(cx, |app, _| {
        let text = app.active_text().unwrap();
        assert_eq!(selection_range(text.anchor, text.cursor), Some((11, 16)));
    });
    cx.simulate_keystrokes("enter");
    app.read_with(cx, |app, _| {
        let text = app.active_text().unwrap();
        assert_eq!(selection_range(text.anchor, text.cursor), Some((24, 29)));
    });
    cx.simulate_keystrokes("enter");
    app.read_with(cx, |app, _| {
        let text = app.active_text().unwrap();
        assert_eq!(selection_range(text.anchor, text.cursor), Some((0, 5)));
    });

    cx.simulate_keystrokes("tab");
    cx.simulate_input("ALPHA");
    cx.simulate_keystrokes("enter");
    app.read_with(cx, |app, _| {
        let text = app.active_text().unwrap();
        assert_eq!(text.content, "ALPHA beta alpha\nsecond alpha line\n");
        let find = text.find.as_ref().unwrap();
        assert_eq!(find.focus, TextFindFocus::Replace);
        assert_eq!(find.replacement.value, "ALPHA");
        assert_eq!(selection_range(text.anchor, text.cursor), Some((11, 16)));
    });
    app.update(cx, |app, cx| {
        app.text_find_replace_all(cx);
    });
    app.read_with(cx, |app, _| {
        let text = app.active_text().unwrap();
        assert_eq!(text.content, "ALPHA beta ALPHA\nsecond ALPHA line\n");
        assert!(text.find.is_some());
    });
    cx.simulate_keystrokes("escape");
    app.read_with(cx, |app, _| {
        assert!(app.active_text().unwrap().find.is_none());
    });

    // Mouse drag selection maps coordinates to line/column offsets.
    let content = "first line\nsecond line\nthird line\n";
    app.update(cx, |app, cx| {
        let text = app.active_text_mut().unwrap();
        text.content = content.into();
        text.saved_content = content.into();
        text.cursor = 0;
        text.anchor = 0;
        text.scroll_line = 0;
        cx.notify();
    });
    cx.run_until_parked();
    let start = app.read_with(cx, |app, _| {
        let origin = app.text_editor_origin.get();
        let padding = crate::text_editor::TEXT_EDITOR_PADDING;
        point(
            px(origin.x
                + padding
                + crate::text_editor::text_editor_number_width()
                + 2.0 * crate::text_editor::text_editor_char_width()),
            px(origin.y + padding + crate::text_editor::text_editor_line_height() * 0.5),
        )
    });
    let end = app.read_with(cx, |app, _| {
        let origin = app.text_editor_origin.get();
        let padding = crate::text_editor::TEXT_EDITOR_PADDING;
        point(
            px(origin.x
                + padding
                + crate::text_editor::text_editor_number_width()
                + 4.0 * crate::text_editor::text_editor_char_width()),
            px(origin.y + padding + crate::text_editor::text_editor_line_height() * 1.5),
        )
    });
    cx.simulate_mouse_move(start, None, Modifiers::default());
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    app.read_with(cx, |app, _| {
        let text = app.active_text().unwrap();
        assert_eq!(selection_range(text.anchor, text.cursor), Some((2, 15)));
        assert!(!text.mouse_selecting);
    });

    // Double-click selects the word under the pointer.
    let word_point = app.read_with(cx, |app, _| {
        let origin = app.text_editor_origin.get();
        let padding = crate::text_editor::TEXT_EDITOR_PADDING;
        point(
            px(origin.x
                + padding
                + crate::text_editor::text_editor_number_width()
                + 1.0 * crate::text_editor::text_editor_char_width()),
            px(origin.y + padding + crate::text_editor::text_editor_line_height() * 0.5),
        )
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.on_text_editor_mouse_down(
                &MouseDownEvent {
                    button: MouseButton::Left,
                    position: word_point,
                    modifiers: Modifiers::default(),
                    click_count: 2,
                    first_mouse: false,
                },
                window,
                cx,
            );
        });
    });
    app.read_with(cx, |app, _| {
        let text = app.active_text().unwrap();
        assert_eq!(selection_range(text.anchor, text.cursor), Some((0, 5)));
    });
    let _ = std::fs::remove_dir_all(&temp_root);
    let _ = root;
}

#[gpui::test]
async fn signal_definition_modal_adds_edits_deletes_and_syncs_event_pins(cx: &mut TestAppContext) {
    let temp_root = temp_fixture("signal-modal");
    let root = temp_root.to_string_lossy().to_string();
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    app.update(cx, |app, cx| {
        app.open_file("reference.excalidraw", cx);
    });
    cx.run_until_parked();

    let (emit_id, listen_id, listen_height_before) = app.update(cx, |app, cx| {
        let model = app.project.as_ref().unwrap().model.clone();
        let emit = model
            .builtins
            .iter()
            .find(|node| node.name == "emit")
            .unwrap()
            .clone();
        let listen = model
            .builtins
            .iter()
            .find(|node| node.name == "listen")
            .unwrap()
            .clone();
        let emit_id = app
            .insert_definition_at(emit, Vec2::new(320.0, 220.0), cx)
            .unwrap();
        let listen_id = app
            .insert_definition_at(listen, Vec2::new(640.0, 220.0), cx)
            .unwrap();
        let height = app
            .active_graph()
            .unwrap()
            .graph
            .node(&listen_id)
            .unwrap()
            .height;
        (emit_id, listen_id, height)
    });

    // New signal modal creates a definition in the .signals sidecar.
    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.open_new_signal_modal(window, cx);
        });
    });
    app.update(cx, |app, cx| {
        let Some(Modal::Signal(state)) = app.modal.as_mut() else {
            panic!("expected signal modal");
        };
        assert_eq!(state.outputs.len(), 1);
        state.name = TextField::new("order_placed");
        state.passthrough = true;
        state.outputs[0].name = TextField::new("x");
        state.outputs[0].data_type = TextField::new("int");
        state.add_output();
        state.outputs[1].name = TextField::new("count");
        state.outputs[1].data_type = TextField::new("string");
        assert!(state.validation_errors(&[]).is_empty());
        cx.notify();
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.submit_signal_modal(window, cx);
        });
    });
    let signal_id = app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        let graph = app.active_graph().unwrap();
        assert_eq!(graph.signals.len(), 1);
        assert_eq!(graph.signals[0].name, "order_placed");
        assert_eq!(graph.signals[0].outputs.len(), 2);
        assert!(graph.signals[0].passthrough);
        let id = graph.signals[0].id.clone();
        assert!(id.starts_with("sig-"));
        id
    });
    let sidecar =
        std::fs::read_to_string(std::path::Path::new(&root).join("reference.signals")).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&sidecar).unwrap();
    assert_eq!(parsed["signals"][0]["name"], "order_placed");
    assert_eq!(parsed["signals"][0]["passthrough"], true);
    assert_eq!(parsed["signals"][0]["outputs"][0]["name"], "x");
    assert_eq!(parsed["signals"][0]["outputs"][1]["type"], "string");

    // Binding emit/listen to the signal automatically rebuilds their pins.
    app.update(cx, |app, cx| {
        app.set_node_event_signal(&emit_id, Some(signal_id.clone()), cx);
        app.set_node_event_signal(&listen_id, Some(signal_id.clone()), cx);
    });
    let (emit_count_pin, listen_count_pin, listen_x_pin, count_wire_id) =
        app.read_with(cx, |app, _| {
            let graph = app.active_graph().unwrap();
            let emit = graph.graph.node(&emit_id).unwrap();
            assert_eq!(emit.event_name.as_deref(), Some("order_placed"));
            assert_eq!(emit.signal_id.as_deref(), Some(signal_id.as_str()));
            let emit_data: Vec<_> = emit
                .pins
                .iter()
                .filter(|pin| pin.kind == PinKind::Data)
                .collect();
            assert_eq!(emit_data.len(), 2);
            assert!(emit_data.iter().all(|pin| pin.side == PinSide::Input));
            assert_eq!(emit_data[0].label.as_deref(), Some("x"));
            assert_eq!(emit_data[0].data_type.as_deref(), Some("int"));
            assert_eq!(emit_data[1].label.as_deref(), Some("count"));
            assert_eq!(emit_data[1].data_type.as_deref(), Some("string"));
            assert_eq!(
                emit.pins
                    .iter()
                    .filter(|pin| pin.kind == PinKind::Exec)
                    .count(),
                2
            );
            let listen = graph.graph.node(&listen_id).unwrap();
            assert!(listen.height > listen_height_before);
            let listen_data: Vec<_> = listen
                .pins
                .iter()
                .filter(|pin| pin.kind == PinKind::Data)
                .collect();
            assert_eq!(listen_data.len(), 2);
            assert!(listen_data.iter().all(|pin| pin.side == PinSide::Output));
            assert_eq!(listen_data[0].label.as_deref(), Some("x"));
            assert_eq!(listen_data[1].label.as_deref(), Some("count"));
            let emit_count_pin = emit_data[1].id.clone();
            let listen_count_pin = listen_data[1].id.clone();
            let listen_x_pin = listen_data[0].id.clone();
            let wire_id = "wire-signal-count".to_string();
            let emit_id = emit_id.clone();
            let listen_id = listen_id.clone();
            let count_type = "string".to_string();
            let source_pin = listen_count_pin.clone();
            let target_pin = emit_count_pin.clone();
            // Push via separate update below.
            (
                emit_count_pin,
                listen_count_pin,
                listen_x_pin,
                (
                    wire_id, emit_id, listen_id, count_type, source_pin, target_pin,
                ),
            )
        });
    let (wire_id, emit_id_for_wire, listen_id_for_wire, count_type, source_pin, target_pin) =
        count_wire_id;
    let _ = (&emit_count_pin, &listen_count_pin);
    app.update(cx, |app, cx| {
        let graph = app.active_graph_mut().unwrap();
        graph.graph.wires.push(saber_core::canvas::CanvasWire {
            id: wire_id,
            source_node_id: listen_id_for_wire,
            source_pin_id: source_pin,
            target_node_id: emit_id_for_wire,
            target_pin_id: target_pin,
            kind: PinKind::Data,
            is_error: false,
            data_type: Some(count_type),
            waypoints: Vec::new(),
            style: WireStyle::Curved,
        });
        graph.sync_selection();
        cx.notify();
    });
    let wire_id = "wire-signal-count";

    // Editing the definition renames the signal, updates bound nodes and prunes
    // pins/wires for removed outputs while preserving matching pins.
    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.open_edit_signal_modal(&signal_id, window, cx);
        });
    });
    app.update(cx, |app, cx| {
        let Some(Modal::Signal(state)) = app.modal.as_mut() else {
            panic!("expected edit signal modal");
        };
        state.name = TextField::new("order_paid");
        state.remove_output(1);
        cx.notify();
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.submit_signal_modal(window, cx);
        });
    });
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        let graph = app.active_graph().unwrap();
        assert_eq!(graph.signals.len(), 1);
        assert_eq!(graph.signals[0].name, "order_paid");
        assert_eq!(graph.signals[0].outputs.len(), 1);
        let emit = graph.graph.node(&emit_id).unwrap();
        let listen = graph.graph.node(&listen_id).unwrap();
        assert_eq!(emit.event_name.as_deref(), Some("order_paid"));
        assert_eq!(listen.event_name.as_deref(), Some("order_paid"));
        let emit_data: Vec<_> = emit
            .pins
            .iter()
            .filter(|pin| pin.kind == PinKind::Data)
            .collect();
        let listen_data: Vec<_> = listen
            .pins
            .iter()
            .filter(|pin| pin.kind == PinKind::Data)
            .collect();
        assert_eq!(emit_data.len(), 1);
        assert_eq!(emit_data[0].label.as_deref(), Some("x"));
        assert_eq!(listen_data.len(), 1);
        assert_eq!(listen_data[0].label.as_deref(), Some("x"));
        assert_eq!(listen_data[0].id, listen_x_pin);
        assert!(
            graph
                .graph
                .wires
                .iter()
                .all(|wire| wire.id != wire_id && wire.source_pin_id != listen_count_pin)
        );
    });
    let sidecar =
        std::fs::read_to_string(std::path::Path::new(&root).join("reference.signals")).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&sidecar).unwrap();
    assert_eq!(parsed["signals"][0]["name"], "order_paid");
    assert_eq!(parsed["signals"][0]["outputs"].as_array().unwrap().len(), 1);

    // Delete removes the definition from the sidecar and graph.
    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.open_edit_signal_modal(&signal_id, window, cx);
        });
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.delete_signal_modal(window, cx);
        });
    });
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        assert!(app.active_graph().unwrap().signals.is_empty());
    });
    let sidecar =
        std::fs::read_to_string(std::path::Path::new(&root).join("reference.signals")).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&sidecar).unwrap();
    assert!(parsed["signals"].as_array().unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn abstract_node_inspector_language_switch_warns_converts_and_deletes(
    cx: &mut TestAppContext,
) {
    let temp_root = temp_fixture("abstract-language-switch");
    let root = temp_root.to_string_lossy().to_string();
    let root_path = std::path::PathBuf::from(&root);
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    app.update(cx, |app, cx| {
        app.persist_config = false;
        app.open_file("reference.excalidraw", cx);
    });
    cx.run_until_parked();

    let add_abstract = |app: &gpui::Entity<SaberApp>, cx: &mut gpui::VisualTestContext| -> String {
        app.update(cx, |app, cx| {
            app.quick_add_abstract_graph_node(Vec2::new(420.0, 260.0), cx);
            app.finish_node_title_edit(true, cx);
            app.sync_inspector_abstract_edit();
            app.inspector_contract_edit
                .as_ref()
                .unwrap()
                .node_id
                .clone()
        })
    };

    let node_one = add_abstract(&app, cx);
    app.read_with(cx, |app, _| {
        let binding = app.inspector_contract_edit.as_ref().unwrap();
        assert_eq!(binding.node_id, node_one);
        assert_eq!(binding.state.language, NewNodeLanguage::Graph);
        assert_eq!(binding.state.script_file.value, "node_1.excalidraw");
    });

    // Requesting Python shows the warning first and does not touch files.
    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.request_abstract_language_change(
                NewNodeLanguage::Python,
                AbstractEditorContext::Inspector,
                window,
                cx,
            );
        });
    });
    app.read_with(cx, |app, _| {
        let Some(Modal::ConfirmLanguageSwitch(state)) = app.modal.as_ref() else {
            panic!("expected language switch warning");
        };
        assert_eq!(state.target_language, NewNodeLanguage::Python);
        assert_eq!(state.edit.language, NewNodeLanguage::Graph);
        assert!(!state.dont_ask);
    });
    assert!(root_path.join("node_1.excalidraw").is_file());
    assert!(root_path.join("node_1.vars").is_file());
    assert!(!root_path.join("node_1.py").exists());

    // Cancel keeps the editor and files unchanged.
    cx.update(|_window, cx| {
        app.update(cx, |app, cx| app.cancel_language_switch(cx));
    });
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        assert_eq!(
            app.inspector_contract_edit.as_ref().unwrap().state.language,
            NewNodeLanguage::Graph
        );
    });

    // Switch creates the new script and updates .saber, but keeps the graph.
    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.request_abstract_language_change(
                NewNodeLanguage::Python,
                AbstractEditorContext::Inspector,
                window,
                cx,
            );
            let Some(Modal::ConfirmLanguageSwitch(state)) = app.modal.take() else {
                panic!("expected language switch warning");
            };
            app.confirm_language_switch(*state, false, window, cx);
        });
    });
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        let binding = app.inspector_contract_edit.as_ref().unwrap();
        assert_eq!(binding.state.language, NewNodeLanguage::Python);
        assert_eq!(binding.state.script_file.value, "node_1.py");
        let definition = app
            .project
            .as_ref()
            .unwrap()
            .model
            .nodes
            .iter()
            .find(|node| node.name == "node_1")
            .unwrap();
        assert_eq!(definition.kind, saber_core::model::NodeKind::Script);
        assert_eq!(definition.language.as_deref(), Some("python"));
        assert_eq!(definition.script.as_deref(), Some("node_1.py"));
        assert!(definition.graph.is_none());
        assert!(definition.abstract_node);
        let script = std::fs::read_to_string(root_path.join("node_1.py")).unwrap();
        assert!(script.contains("def node_1(x: int) -> int:"));
        assert!(script.contains("return 0"));
        let catalog = std::fs::read_to_string(root_path.join(".saber")).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&catalog).unwrap();
        let entry = &parsed["nodes"]["node_1"];
        assert_eq!(entry["kind"], "script");
        assert_eq!(entry["language"], "python");
        assert_eq!(entry["languageVersion"], "3.14");
        assert_eq!(entry["script"], "node_1.py");
        assert_eq!(entry["abstract"], true);
        assert!(entry.get("graph").is_none());
        assert!(root_path.join("node_1.excalidraw").is_file());
        assert!(root_path.join("node_1.vars").is_file());
        let canvas_node = app
            .active_graph()
            .unwrap()
            .graph
            .node(&binding.node_id)
            .unwrap();
        assert_eq!(canvas_node.kind, CanvasNodeKind::Script);
    });

    // Switch and delete removes the old script when switching language again.
    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.request_abstract_language_change(
                NewNodeLanguage::Rust,
                AbstractEditorContext::Inspector,
                window,
                cx,
            );
            let Some(Modal::ConfirmLanguageSwitch(state)) = app.modal.take() else {
                panic!("expected language switch warning");
            };
            app.confirm_language_switch(*state, true, window, cx);
        });
    });
    assert!(!root_path.join("node_1.py").exists());
    assert!(root_path.join("node_1.rs").is_file());
    let rust = std::fs::read_to_string(root_path.join("node_1.rs")).unwrap();
    assert!(rust.contains("pub fn node_1(x: i64) -> i64"));
    assert!(rust.contains("0i64"));
    app.read_with(cx, |app, _| {
        let definition = app
            .project
            .as_ref()
            .unwrap()
            .model
            .nodes
            .iter()
            .find(|node| node.name == "node_1")
            .unwrap();
        assert_eq!(definition.language.as_deref(), Some("rust"));
        assert_eq!(definition.language_version.as_deref(), Some("1.85"));
        assert_eq!(definition.script.as_deref(), Some("node_1.rs"));
        let binding = app.inspector_contract_edit.as_ref().unwrap();
        assert_eq!(binding.state.language, NewNodeLanguage::Rust);
        assert_eq!(binding.state.script_file.value, "node_1.rs");
    });

    // Switching an abstract graph with Switch and Delete removes the graph and
    // its graph sidecars. Checking "Don't display again" persists the choice.
    let _node_two = add_abstract(&app, cx);
    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.request_abstract_language_change(
                NewNodeLanguage::Rust,
                AbstractEditorContext::Inspector,
                window,
                cx,
            );
            let Some(Modal::ConfirmLanguageSwitch(mut state)) = app.modal.take() else {
                panic!("expected language switch warning");
            };
            state.dont_ask = true;
            app.modal = Some(Modal::ConfirmLanguageSwitch(state));
            let Some(Modal::ConfirmLanguageSwitch(state)) = app.modal.take() else {
                unreachable!();
            };
            app.confirm_language_switch(*state, true, window, cx);
        });
    });
    app.read_with(cx, |app, _| {
        assert!(app.config.language_switch_dont_ask);
    });
    assert!(!root_path.join("node_2.excalidraw").exists());
    assert!(!root_path.join("node_2.vars").exists());
    assert!(root_path.join("node_2.rs").is_file());

    // With the suppression saved, future switches happen without a warning.
    let _node_three = add_abstract(&app, cx);
    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.request_abstract_language_change(
                NewNodeLanguage::Python,
                AbstractEditorContext::Inspector,
                window,
                cx,
            );
        });
    });
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        let binding = app.inspector_contract_edit.as_ref().unwrap();
        assert_eq!(binding.state.language, NewNodeLanguage::Python);
        assert_eq!(binding.state.script_file.value, "node_3.py");
    });
    assert!(root_path.join("node_3.py").is_file());
    assert!(root_path.join("node_3.excalidraw").is_file());

    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn file_menu_closes_on_escape_and_outside_click(cx: &mut TestAppContext) {
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    cx.run_until_parked();

    app.update(cx, |app, cx| {
        app.menu_open = true;
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    app.read_with(cx, |app, _| {
        assert!(!app.menu_open);
    });

    app.update(cx, |app, cx| {
        app.menu_open = true;
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_mouse_down(
        point(px(500.0), px(300.0)),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.run_until_parked();
    app.read_with(cx, |app, _| {
        assert!(!app.menu_open);
    });
}

#[gpui::test]
async fn insert_search_popover_stays_inside_canvas_bounds(cx: &mut TestAppContext) {
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    cx.run_until_parked();
    let (origin, size) = app.read_with(cx, |app, _| {
        (app.canvas_origin.get(), app.canvas_size.get())
    });
    let pointer = point(px(origin.x + size.x - 6.0), px(origin.y + size.y - 6.0));
    cx.simulate_mouse_move(pointer, None, Modifiers::default());
    cx.simulate_keystrokes("a");
    app.read_with(cx, |app, _| {
        let Some(Modal::NodeSearch { screen, .. }) = app.modal.as_ref() else {
            panic!("expected insert search popover");
        };
        assert!(screen.x + 380.0 <= origin.x + size.x + 0.5);
        assert!(screen.y + 360.0 <= origin.y + size.y + 0.5);
    });
}

#[gpui::test]
async fn open_in_excalidraw_snapshots_in_memory_graph_and_opens_browser(cx: &mut TestAppContext) {
    let temp_root = temp_fixture("excalidraw-memory");
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    app.update(cx, |app, cx| {
        app.open_file("reference.excalidraw", cx);
    });
    cx.run_until_parked();
    let initial_nodes = app.read_with(cx, |app, _| app.active_graph().unwrap().graph.nodes.len());
    cx.simulate_keystrokes("a");
    cx.simulate_input("literal");
    cx.simulate_keystrokes("enter");
    app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        assert_eq!(graph.graph.nodes.len(), initial_nodes + 1);
        assert!(graph.dirty);
    });

    let opened_url = std::rc::Rc::new(std::cell::RefCell::new(None::<String>));
    let opened_url_check = opened_url.clone();
    app.update(cx, |app, cx| {
        app.open_in_excalidraw_with(
            "reference.excalidraw",
            |url| {
                *opened_url_check.borrow_mut() = Some(url.to_string());
                Ok(())
            },
            cx,
        );
    });
    assert_eq!(
        opened_url.borrow().as_deref(),
        Some("https://excalidraw.com/")
    );
    let snapshot_path = app.read_with(cx, |app, _| match app.modal.as_ref() {
        Some(Modal::OpenInExcalidraw {
            source_path,
            snapshot_path,
            browser_error,
        }) => {
            assert_eq!(source_path, "reference.excalidraw");
            assert!(browser_error.is_none());
            assert_eq!(
                app.status,
                "Opened Excalidraw snapshot for reference.excalidraw"
            );
            snapshot_path.clone()
        }
        _ => panic!("expected OpenInExcalidraw modal"),
    });
    let snapshot: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&snapshot_path).unwrap()).unwrap();
    assert_eq!(snapshot["type"], "excalidraw");
    assert_eq!(snapshot["version"], 2);
    assert!(
        snapshot["elements"]
            .as_array()
            .unwrap()
            .iter()
            .any(|element| element["text"] == "literal"),
        "snapshot should include the unsaved in-memory node"
    );
    app.read_with(cx, |app, _| {
        assert!(app.active_graph().unwrap().dirty);
    });

    cx.simulate_keystrokes("escape");
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
    });
    let _ = std::fs::remove_file(&snapshot_path);
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn open_in_excalidraw_uses_disk_graph_and_reports_browser_and_parse_errors(
    cx: &mut TestAppContext,
) {
    let temp_root = temp_fixture("excalidraw-disk");
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);

    app.update(cx, |app, cx| {
        app.open_in_excalidraw_with(
            "branch.excalidraw",
            |_| Err("browser unavailable".into()),
            cx,
        );
    });
    let snapshot_path = app.read_with(cx, |app, _| match app.modal.as_ref() {
        Some(Modal::OpenInExcalidraw {
            snapshot_path,
            browser_error,
            ..
        }) => {
            assert_eq!(browser_error.as_deref(), Some("browser unavailable"));
            assert!(app.status.contains("could not open browser"));
            snapshot_path.clone()
        }
        _ => panic!("expected OpenInExcalidraw modal"),
    });
    let snapshot: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&snapshot_path).unwrap()).unwrap();
    let disk: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(temp_root.join("branch.excalidraw")).unwrap(),
    )
    .unwrap();
    assert_eq!(snapshot, disk);
    app.read_with(cx, |app, _| {
        assert!(app.tabs.is_empty());
    });
    let _ = std::fs::remove_file(&snapshot_path);

    std::fs::write(temp_root.join("broken.excalidraw"), "{not json").unwrap();
    let opened = std::rc::Rc::new(std::cell::Cell::new(false));
    let opened_check = opened.clone();
    app.update(cx, |app, cx| {
        app.open_in_excalidraw_with(
            "broken.excalidraw",
            |_| {
                opened_check.set(true);
                Ok(())
            },
            cx,
        );
    });
    assert!(!opened.get());
    app.read_with(cx, |app, _| match app.modal.as_ref() {
        Some(Modal::Output { title, ok, lines }) => {
            assert_eq!(title, "Open in Excalidraw");
            assert!(!ok);
            assert!(lines[0].contains("Invalid Excalidraw JSON"));
        }
        _ => panic!("expected failure output modal"),
    });

    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn catalog_editor_edits_reorders_saves_and_toggles_raw(cx: &mut TestAppContext) {
    let temp_root = temp_fixture("catalog-editor");
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    app.update(cx, |app, cx| {
        app.open_file(".saber", cx);
    });
    cx.run_until_parked();
    app.read_with(cx, |app, _| match &app.active_tab().unwrap().body {
        TabBody::Catalog(state) => {
            assert_eq!(state.mode, CatalogViewMode::Visual);
            assert_eq!(
                state.node_names(),
                vec!["source", "increment", "print", "is_positive", "is_negative"]
            );
            assert!(!state.collapsed.contains("source"));
        }
        _ => panic!("expected catalog tab"),
    });

    // Edit a field through the focused single-field state and persist it.
    app.update(cx, |app, cx| {
        app.focus_catalog_field(
            CatalogFocus::Node {
                index: 0,
                field: CatalogNodeField::Comment,
            },
            cx,
        );
    });
    cx.simulate_input("hello catalog");
    app.read_with(cx, |app, _| match &app.active_tab().unwrap().body {
        TabBody::Catalog(state) => {
            assert_eq!(
                state
                    .node_value("source")
                    .unwrap()
                    .get("comment")
                    .and_then(|v| v.as_str()),
                Some("hello catalog")
            );
            assert!(state.is_dirty());
        }
        _ => panic!("expected catalog tab"),
    });

    // Collapse all toggles every card and expands them again.
    app.update(cx, |app, cx| {
        app.with_active_catalog(|state| state.toggle_collapse_all());
        cx.notify();
    });
    app.read_with(cx, |app, _| match &app.active_tab().unwrap().body {
        TabBody::Catalog(state) => {
            assert!(state.all_collapsed());
            assert_eq!(state.collapsed.len(), 5);
        }
        _ => panic!("expected catalog tab"),
    });
    app.update(cx, |app, cx| {
        app.with_active_catalog(|state| state.toggle_collapse_all());
        app.with_active_catalog(|state| state.move_node("source", "print"));
        app.save_tab(".saber").unwrap();
        cx.notify();
    });
    app.read_with(cx, |app, _| {
        assert!(matches!(
            &app.active_tab().unwrap().body,
            TabBody::Catalog(state) if !state.is_dirty()
        ));
    });
    let saved = std::fs::read_to_string(temp_root.join(".saber")).unwrap();
    let source_pos = saved.find("\"source\"").unwrap();
    let increment_pos = saved.find("\"increment\"").unwrap();
    let print_pos = saved.find("\"print\"").unwrap();
    assert!(increment_pos < print_pos && print_pos < source_pos);
    assert!(saved.contains("\"comment\": \"hello catalog\""));

    // Raw mode shows the JSON; invalid raw stays in raw mode when switching back.
    app.update(cx, |app, cx| {
        app.set_catalog_view_mode(CatalogViewMode::Raw, cx);
    });
    app.update(cx, |app, cx| {
        if let TabBody::Catalog(state) = &mut app.active_tab_mut().unwrap().body {
            state.raw.content = "{ broken".into();
        }
        app.set_catalog_view_mode(CatalogViewMode::Visual, cx);
    });
    app.read_with(cx, |app, _| match &app.active_tab().unwrap().body {
        TabBody::Catalog(state) => {
            assert_eq!(state.mode, CatalogViewMode::Raw);
            assert!(app.status.contains("Invalid .saber JSON"));
        }
        _ => panic!("expected catalog tab"),
    });
    // Leave the file valid for later saves.
    app.update(cx, |app, cx| {
        app.open_file("reference.excalidraw", cx);
        cx.notify();
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn catalog_node_rename_updates_catalog_tests_graphs_and_script(cx: &mut TestAppContext) {
    let temp_root = temp_fixture("catalog-rename");
    std::fs::write(
        temp_root.join(".tests"),
        "{\n  \"nodes\": {\n    \"source\": [],\n    \"increment\": []\n  }\n}\n",
    )
    .unwrap();
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    app.update(cx, |app, cx| {
        app.open_file("reference.excalidraw", cx);
        app.open_file("branch.excalidraw", cx);
        app.open_file(".saber", cx);
    });
    cx.run_until_parked();
    app.update(cx, |app, cx| {
        app.open_rename_catalog_node_modal("increment", cx);
    });
    app.read_with(cx, |app, _| {
        let Some(Modal::RenameCatalogNode(state)) = app.modal.as_ref() else {
            panic!("expected rename modal");
        };
        assert_eq!(state.references.graph_refs.len(), 2);
        assert!(state.references.tests_path.is_some());
        let script = state
            .references
            .script_function
            .as_ref()
            .expect("script function ref");
        assert_eq!(script.line, 5);
        assert!(script.line_text.contains("def increment"));
    });
    app.update(cx, |app, _cx| {
        if let Some(Modal::RenameCatalogNode(state)) = app.modal.as_mut() {
            state.new_name = TextField::new("bump");
        }
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.submit_modal(window, cx));
    });
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        assert!(app.status.contains("Renamed 'increment' to 'bump'"));
        let catalog = match &app.active_tab().unwrap().body {
            TabBody::Catalog(state) => state,
            _ => panic!("catalog active"),
        };
        assert_eq!(
            catalog.node_names(),
            vec!["source", "bump", "print", "is_positive", "is_negative"]
        );
        let reference = app
            .tabs
            .iter()
            .find(|tab| tab.path == "reference.excalidraw")
            .unwrap();
        let TabBody::Graph(graph) = &reference.body else {
            panic!("graph tab");
        };
        assert!(graph.graph.nodes.iter().any(|node| node.title == "bump"));
        assert!(
            !graph
                .graph
                .nodes
                .iter()
                .any(|node| node.title == "increment")
        );
    });
    let catalog = std::fs::read_to_string(temp_root.join(".saber")).unwrap();
    assert!(catalog.contains("\"bump\""));
    assert!(!catalog.contains("\"increment\""));
    let tests = std::fs::read_to_string(temp_root.join(".tests")).unwrap();
    assert!(tests.contains("\"bump\""));
    let script = std::fs::read_to_string(temp_root.join("scripts/math.py")).unwrap();
    assert!(script.contains("def bump(x: int) -> int:"));
    for graph_name in ["reference.excalidraw", "branch.excalidraw"] {
        let raw = std::fs::read_to_string(temp_root.join(graph_name)).unwrap();
        let titles = saber_core::node_rename::excalidraw_node_titles(&raw).unwrap();
        assert!(titles.iter().any(|title| title == "bump"));
        assert!(!titles.iter().any(|title| title == "increment"));
    }
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn signals_visual_editor_edits_and_reloads_open_graph(cx: &mut TestAppContext) {
    let temp_root = temp_fixture("signals-editor");
    std::fs::write(
        temp_root.join("reference.signals"),
        "{\n  \"version\": 1,\n  \"signals\": [\n    {\n      \"id\": \"sig-ping\",\n      \"name\": \"ping\",\n      \"outputs\": [{ \"name\": \"x\", \"type\": \"int\" }]\n    }\n  ]\n}\n",
    )
    .unwrap();
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    app.update(cx, |app, cx| {
        app.open_file("reference.excalidraw", cx);
        app.open_file("reference.signals", cx);
    });
    cx.run_until_parked();
    app.read_with(cx, |app, _| match &app.active_tab().unwrap().body {
        TabBody::Signals(state) => {
            assert_eq!(state.document.mode, CatalogViewMode::Visual);
            assert_eq!(state.signals().len(), 1);
            assert_eq!(state.signals()[0]["name"], "ping");
        }
        _ => panic!("expected signals tab"),
    });
    app.update(cx, |app, cx| {
        app.focus_signals_field(SignalsFocus::Name(0), cx);
    });
    cx.simulate_input("2");
    app.read_with(cx, |app, _| match &app.active_tab().unwrap().body {
        TabBody::Signals(state) => {
            assert_eq!(state.signals()[0]["name"], "ping2");
            assert!(state.is_dirty());
        }
        _ => panic!("expected signals tab"),
    });
    app.update(cx, |app, cx| {
        app.with_active_signals(|state| {
            state.add_output(0);
            state.toggle_passthrough(0);
        });
        app.save_tab("reference.signals").unwrap();
        cx.notify();
    });
    let saved = std::fs::read_to_string(temp_root.join("reference.signals")).unwrap();
    assert!(saved.contains("\"name\": \"ping2\""));
    assert!(saved.contains("\"passthrough\": true"));
    app.read_with(cx, |app, _| {
        assert!(matches!(
            &app.active_tab().unwrap().body,
            TabBody::Signals(state) if !state.is_dirty()
        ));
        let graph = app
            .tabs
            .iter()
            .find(|tab| tab.path == "reference.excalidraw")
            .and_then(|tab| match &tab.body {
                TabBody::Graph(graph) => Some(graph),
                _ => None,
            })
            .expect("graph tab");
        assert_eq!(graph.signals.len(), 1);
        assert_eq!(graph.signals[0].name, "ping2");
        assert_eq!(graph.signals[0].outputs.len(), 2);
    });
    // Invalid raw input stays raw and surfaces the error.
    app.update(cx, |app, cx| {
        app.set_signals_view_mode(CatalogViewMode::Raw, cx);
        if let TabBody::Signals(state) = &mut app.active_tab_mut().unwrap().body {
            state.document.raw.content = "{ broken".into();
        }
        app.set_signals_view_mode(CatalogViewMode::Visual, cx);
    });
    app.read_with(cx, |app, _| match &app.active_tab().unwrap().body {
        TabBody::Signals(state) => assert_eq!(state.document.mode, CatalogViewMode::Raw),
        _ => panic!("expected signals tab"),
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn tests_visual_editor_edits_cases_and_saves(cx: &mut TestAppContext) {
    let temp_root = temp_fixture("tests-editor");
    std::fs::write(
        temp_root.join(".tests"),
        "{\n  \"nodes\": {\n    \"source\": [\n      {\n        \"name\": \"source_case\",\n        \"inputs\": {},\n        \"outputs\": { \"value\": 1 }\n      }\n    ]\n  }\n}\n",
    )
    .unwrap();
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    app.update(cx, |app, cx| {
        app.open_file(".tests", cx);
    });
    cx.run_until_parked();
    app.read_with(cx, |app, _| match &app.active_tab().unwrap().body {
        TabBody::Tests(state) => {
            assert_eq!(state.document.mode, CatalogViewMode::Visual);
            assert_eq!(state.suite_names(), vec!["source"]);
            assert_eq!(state.suite_cases("source").len(), 1);
            assert_eq!(state.expectation(0, 0), TestExpectation::Outputs);
        }
        _ => panic!("expected tests tab"),
    });
    // Typing appends to the focused case name field.
    app.update(cx, |app, cx| {
        app.focus_tests_field(TestsFocus::CaseName { suite: 0, case: 0 }, cx);
    });
    cx.simulate_input("_edited");
    app.read_with(cx, |app, _| match &app.active_tab().unwrap().body {
        TabBody::Tests(state) => {
            assert_eq!(state.suite_cases("source")[0]["name"], "source_case_edited");
            assert!(state.is_dirty());
        }
        _ => panic!("expected tests tab"),
    });
    app.update(cx, |app, cx| {
        app.with_active_tests(|state| {
            state.add_case(0);
            state.add_row(0, 1, false);
            state.add_row(0, 1, true);
            state.set_expectation(0, 1, TestExpectation::Raises);
            state.apply_focus_field();
        });
        app.save_tab(".tests").unwrap();
        cx.notify();
    });
    let saved = std::fs::read_to_string(temp_root.join(".tests")).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&saved).unwrap();
    let cases = parsed["nodes"]["source"].as_array().unwrap();
    assert_eq!(cases.len(), 2);
    assert_eq!(cases[0]["name"], "source_case_edited");
    assert!(cases[1]["raises"].is_object());
    // Adding a suite picks a sibling catalog node that has no tests yet.
    app.update(cx, |app, cx| {
        app.tests_add_suite(cx);
    });
    app.read_with(cx, |app, _| match &app.active_tab().unwrap().body {
        TabBody::Tests(state) => {
            let names = state.suite_names();
            assert_eq!(names.len(), 2);
            assert_ne!(names[1], "source");
        }
        _ => panic!("expected tests tab"),
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn catalog_fragment_rename_moves_fragment_file_and_updates_tab(cx: &mut TestAppContext) {
    let temp_root = temp_fixture("fragment-rename");
    std::fs::write(
        temp_root.join("draft.saber"),
        "{\n  \"nodes\": {\n    \"draft\": {\n      \"language\": \"python\",\n      \"languageVersion\": \"3.14\",\n      \"script\": \"scripts/math.py\",\n      \"exec\": { \"in\": 0, \"out\": 0 },\n      \"inputs\": [],\n      \"outputs\": []\n    }\n  }\n}\n",
    )
    .unwrap();
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    app.update(cx, |app, cx| {
        app.open_file("draft.saber", cx);
    });
    cx.run_until_parked();
    app.read_with(cx, |app, _| match &app.active_tab().unwrap().body {
        TabBody::Catalog(state) => {
            assert!(state.is_fragment);
            assert_eq!(state.node_names(), vec!["draft"]);
        }
        _ => panic!("expected catalog tab"),
    });
    app.update(cx, |app, cx| {
        app.open_rename_catalog_node_modal("draft", cx);
        if let Some(Modal::RenameCatalogNode(state)) = app.modal.as_mut() {
            state.new_name = TextField::new("shipped");
        }
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.submit_modal(window, cx));
    });
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        assert_eq!(
            app.active_tab().map(|tab| tab.path.as_str()),
            Some("shipped.saber")
        );
        assert!(
            !std::path::Path::new(&temp_root)
                .join("draft.saber")
                .exists()
        );
        assert!(
            std::path::Path::new(&temp_root)
                .join("shipped.saber")
                .is_file()
        );
        assert!(matches!(
            &app.active_tab().unwrap().body,
            TabBody::Catalog(state) if state.node_names() == vec!["shipped"]
        ));
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn open_project_modal_native_browse_opens_selection_and_cancel_is_noop(
    cx: &mut TestAppContext,
) {
    let temp_root = temp_fixture("open-picker");
    let selected = std::fs::canonicalize(&temp_root).unwrap();
    let selected_string = selected.to_string_lossy().to_string();
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.open_open_project_modal(window, cx));
    });

    app.update(cx, |app, cx| app.browse_open_project(cx));
    cx.run_until_parked();
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|options| {
        assert!(options.directories);
        assert!(!options.files);
        assert!(!options.multiple);
        None
    });
    cx.run_until_parked();
    app.read_with(cx, |app, _| {
        assert!(matches!(app.modal, Some(Modal::OpenProject { .. })));
    });

    app.update(cx, |app, cx| app.browse_open_project(cx));
    cx.run_until_parked();
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response({
        let selected = selected.clone();
        move |_| Some(vec![selected.clone()])
    });
    cx.run_until_parked();
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        assert_eq!(
            app.project_root().as_deref(),
            Some(selected_string.as_str())
        );
    });

    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn new_project_modal_browse_and_quick_location_update_parent(cx: &mut TestAppContext) {
    let parent = temp_fixture("new-project-parent");
    let selected = std::fs::canonicalize(&parent).unwrap();
    let selected_string = selected.to_string_lossy().to_string();
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.open_new_project_modal(window, cx));
    });

    app.update(cx, |app, cx| {
        app.set_new_project_parent_location("/tmp/quick-parent".into(), cx);
    });
    app.read_with(cx, |app, _| match app.modal.as_ref() {
        Some(Modal::NewProject {
            parent,
            focus_name,
            error,
            ..
        }) => {
            assert_eq!(parent.value, "/tmp/quick-parent");
            assert!(parent.cursor == parent.value.len());
            assert!(*focus_name);
            assert!(error.is_none());
        }
        _ => panic!("expected NewProject modal"),
    });

    app.update(cx, |app, cx| app.browse_new_project_parent(cx));
    cx.run_until_parked();
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response({
        let selected = selected.clone();
        move |options| {
            assert!(options.directories);
            assert!(!options.files);
            assert!(!options.multiple);
            Some(vec![selected.clone()])
        }
    });
    cx.run_until_parked();
    app.read_with(cx, |app, _| match app.modal.as_ref() {
        Some(Modal::NewProject {
            parent,
            focus_name,
            error,
            ..
        }) => {
            assert_eq!(parent.value, selected_string);
            assert!(*focus_name);
            assert!(error.is_none());
        }
        _ => panic!("expected NewProject modal"),
    });

    cx.simulate_input("demo");
    cx.simulate_keystrokes("enter");
    let created = selected.join("demo");
    let created_string = std::fs::canonicalize(&created)
        .unwrap()
        .to_string_lossy()
        .to_string();
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        assert_eq!(app.project_root().as_deref(), Some(created_string.as_str()));
    });
    assert!(created.is_dir());

    let _ = std::fs::remove_dir_all(&parent);
}

#[gpui::test]
async fn new_graph_and_text_modals_select_project_directories_and_validate_browse_scope(
    cx: &mut TestAppContext,
) {
    let temp_root = temp_fixture("graph-dir-picker");
    let outside = temp_fixture("graph-dir-outside");
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);

    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.open_new_graph_modal(window, cx));
    });
    app.update(cx, |app, cx| {
        app.select_modal_directory(DirectoryPickerTarget::NewGraph, "scripts".into(), cx);
    });
    app.read_with(cx, |app, _| match app.modal.as_ref() {
        Some(Modal::NewGraph {
            directory, error, ..
        }) => {
            assert_eq!(directory.value, "scripts");
            assert!(error.is_none());
        }
        _ => panic!("expected NewGraph modal"),
    });

    let scripts = std::fs::canonicalize(temp_root.join("scripts")).unwrap();
    app.update(cx, |app, cx| app.browse_new_graph_directory(cx));
    cx.run_until_parked();
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(move |options| {
        assert!(options.directories);
        Some(vec![scripts.clone()])
    });
    cx.run_until_parked();
    app.read_with(cx, |app, _| match app.modal.as_ref() {
        Some(Modal::NewGraph {
            directory, error, ..
        }) => {
            assert_eq!(directory.value, "scripts");
            assert!(error.is_none());
        }
        _ => panic!("expected NewGraph modal"),
    });

    let outside_selected = std::fs::canonicalize(&outside).unwrap();
    app.update(cx, |app, cx| app.browse_new_graph_directory(cx));
    cx.run_until_parked();
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(move |_| Some(vec![outside_selected.clone()]));
    cx.run_until_parked();
    app.read_with(cx, |app, _| match app.modal.as_ref() {
        Some(Modal::NewGraph {
            directory, error, ..
        }) => {
            assert_eq!(directory.value, "scripts");
            assert!(
                error
                    .as_deref()
                    .is_some_and(|error| error.contains("inside the current project")),
                "unexpected error: {error:?}"
            );
        }
        _ => panic!("expected NewGraph modal"),
    });

    app.update(cx, |app, cx| {
        app.select_modal_directory(DirectoryPickerTarget::NewGraph, String::new(), cx);
    });
    app.read_with(cx, |app, _| match app.modal.as_ref() {
        Some(Modal::NewGraph {
            directory, error, ..
        }) => {
            assert!(directory.value.is_empty());
            assert!(error.is_none());
        }
        _ => panic!("expected NewGraph modal"),
    });

    app.update(cx, |app, _cx| app.modal = None);
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.open_new_text_file_modal(window, cx));
    });
    app.update(cx, |app, cx| {
        app.select_modal_directory(DirectoryPickerTarget::NewTextFile, "scripts".into(), cx);
    });
    app.read_with(cx, |app, _| match app.modal.as_ref() {
        Some(Modal::NewTextFile {
            directory, error, ..
        }) => {
            assert_eq!(directory.value, "scripts");
            assert!(error.is_none());
        }
        _ => panic!("expected NewTextFile modal"),
    });

    let _ = std::fs::remove_dir_all(&temp_root);
    let _ = std::fs::remove_dir_all(&outside);
}

#[gpui::test]
async fn section_hint_palette_filters_explorer_and_actions_are_sticky(cx: &mut TestAppContext) {
    let temp_root = temp_fixture("hint-explorer");
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    cx.run_until_parked();

    cx.simulate_keystrokes("alt-s");
    app.read_with(cx, |app, _| {
        assert!(
            app.section_palette.is_some(),
            "Alt+S opens the section palette"
        );
    });
    cx.simulate_input("explor");
    app.read_with(cx, |app, _| {
        let palette = app.section_palette.as_ref().expect("palette open");
        assert_eq!(palette.query.value, "explor");
        let sections = app.palette_sections(&palette.query.value);
        assert_eq!(sections, vec![HintSurface::Explorer]);
    });
    cx.simulate_keystrokes("enter");
    app.read_with(cx, |app, _| {
        assert!(app.section_palette.is_none());
        let session = app.hint_session.as_ref().expect("hint session armed");
        assert_eq!(session.surface, HintSurface::Explorer);
        assert_eq!(session.mode, HintMode::Armed);
        assert!(app.hint_surface_active(HintSurface::Explorer));
        assert_eq!(app.active_hint_number("sidebar-new-graph"), Some(1));
        assert_eq!(app.active_hint_number("sidebar-new-script"), Some(2));
        assert_eq!(app.active_hint_number("file-branch.excalidraw"), None);
        assert_eq!(
            app.hint_entries_for(HintSurface::Explorer)
                .into_iter()
                .map(|entry| entry.key)
                .collect::<Vec<_>>(),
            vec!["sidebar-new-graph", "sidebar-new-script"]
        );
        assert!(app.hint_entries_for(HintSurface::Nodes).is_empty());
        let variable_entries = app.hint_entries_for(HintSurface::Variables);
        assert!(
            variable_entries
                .iter()
                .all(|entry| entry.key.starts_with("add-")),
            "Variables surface should only hint add actions"
        );
        assert!(
            app.section_filter_gutter_badge(HintSurface::Explorer, "file-branch.excalidraw")
                .is_none()
        );
    });

    // "s" focuses the section filter; Esc returns to armed hints while
    // keeping the filtered result list.
    cx.simulate_keystrokes("s");
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.hint_session.as_ref().unwrap().mode,
            HintMode::EditingFilter
        );
    });
    cx.simulate_input("branch");
    app.read_with(cx, |app, _| {
        let session = app.hint_session.as_ref().unwrap();
        let display = app.hint_display_entries(session);
        assert!(!display.is_empty());
        assert!(
            display
                .iter()
                .any(|entry| entry.number == 1 && entry.label.to_lowercase().contains("branch"))
        );
    });
    cx.simulate_keystrokes("escape");
    app.read_with(cx, |app, _| {
        let session = app.hint_session.as_ref().unwrap();
        assert_eq!(session.mode, HintMode::Armed);
        assert_eq!(session.filter_text(), "branch");
        assert!(app.hint_surface_active(HintSurface::Explorer));
    });
    cx.simulate_keystrokes("1");
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.active_tab().map(|tab| tab.path.as_str()),
            Some("branch.excalidraw")
        );
        // Hint mode stays sticky on the section after an action.
        assert_eq!(
            app.hint_session.as_ref().unwrap().surface,
            HintSurface::Explorer
        );
        assert_eq!(app.hint_session.as_ref().unwrap().mode, HintMode::Armed);
    });
    // Esc leaves section hint mode entirely.
    cx.simulate_keystrokes("escape");
    app.read_with(cx, |app, _| {
        assert!(app.hint_session.is_none());
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn modal_hints_are_armed_by_default_with_filter_editing_and_tab_groups(
    cx: &mut TestAppContext,
) {
    let temp_root = temp_fixture("hint-modal");
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    cx.run_until_parked();

    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.open_new_graph_modal(window, cx));
    });
    app.read_with(cx, |app, _| {
        let session = app.hint_session.as_ref().expect("modal hints armed");
        assert_eq!(session.surface, HintSurface::Modal);
        assert_eq!(session.mode, HintMode::Armed);
    });

    // Slot 1 is the Graph name field: selecting it switches to field editing so
    // digits type normally, and Esc steps back to armed hints without closing.
    cx.simulate_keystrokes("1");
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.hint_session.as_ref().unwrap().mode,
            HintMode::EditingField
        );
        matches!(app.modal, Some(Modal::NewGraph { focus: 0, .. }));
    });
    cx.simulate_input("job2");
    app.read_with(cx, |app, _| match app.modal.as_ref() {
        Some(Modal::NewGraph { name, .. }) => assert_eq!(name.value, "job2"),
        _ => panic!("expected NewGraph modal"),
    });
    cx.simulate_keystrokes("escape");
    app.read_with(cx, |app, _| {
        assert!(matches!(app.modal, Some(Modal::NewGraph { .. })));
        assert_eq!(app.hint_session.as_ref().unwrap().mode, HintMode::Armed);
    });
    cx.simulate_keystrokes("escape");
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        assert!(app.hint_session.is_none());
    });

    // Reopen and exercise filter ("s") + filtered actions.
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.open_new_graph_modal(window, cx));
    });
    cx.simulate_keystrokes("s");
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.hint_session.as_ref().unwrap().mode,
            HintMode::EditingFilter
        );
    });
    cx.simulate_input("graph name");
    app.read_with(cx, |app, _| {
        let session = app.hint_session.as_ref().unwrap();
        let display = app.hint_display_entries(session);
        assert_eq!(display.len(), 1);
        assert_eq!(display[0].number, 1);
        assert_eq!(display[0].label, "Graph name");
    });
    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes("escape");
    // Clear filter state and close modal.
    cx.simulate_keystrokes("escape");

    // Group + Tab cycling: "Project folders" is slot 7 on NewGraph.
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.open_new_graph_modal(window, cx));
    });
    cx.simulate_keystrokes("7");
    app.read_with(cx, |app, _| {
        let session = app.hint_session.as_ref().unwrap();
        assert_eq!(session.active_group.as_deref(), Some("group:dirs"));
        assert_eq!(session.group_cursor, 0);
    });
    cx.simulate_keystrokes("tab");
    app.read_with(cx, |app, _| {
        assert_eq!(app.hint_session.as_ref().unwrap().group_cursor, 1);
    });
    cx.simulate_keystrokes("enter");
    app.read_with(cx, |app, _| match app.modal.as_ref() {
        Some(Modal::NewGraph { directory, .. }) => assert_eq!(directory.value, "scripts"),
        _ => panic!("expected NewGraph modal"),
    });
    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes("escape");
    app.read_with(cx, |app, _| assert!(app.modal.is_none()));
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn persistent_top_bar_finder_opens_section_palette(cx: &mut TestAppContext) {
    let temp_root = temp_fixture("top-finder");
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    cx.run_until_parked();

    app.read_with(cx, |app, _| assert!(app.section_palette.is_none()));
    let target = point(px(960.0), px(57.0));
    cx.simulate_mouse_move(target, None, Modifiers::default());
    cx.simulate_mouse_down(target, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(target, MouseButton::Left, Modifiers::default());
    app.read_with(cx, |app, _| {
        assert!(
            app.section_palette.is_some(),
            "clicking the top bar finder opens the section palette"
        );
    });
    cx.simulate_input("explor");
    app.read_with(cx, |app, _| {
        let palette = app.section_palette.as_ref().unwrap();
        assert_eq!(palette.query.value, "explor");
        assert_eq!(
            app.palette_sections(&palette.query.value),
            vec![HintSurface::Explorer]
        );
    });
    cx.simulate_keystrokes("escape");
    app.read_with(cx, |app, _| assert!(app.section_palette.is_none()));
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn clicking_a_section_auto_arms_hints(cx: &mut TestAppContext) {
    let temp_root = temp_fixture("hint-mouse");
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    cx.run_until_parked();
    let target = point(px(720.0), px(94.0));
    cx.simulate_mouse_move(target, None, Modifiers::default());
    cx.simulate_mouse_down(target, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(target, MouseButton::Left, Modifiers::default());
    app.read_with(cx, |app, _| {
        let session = app.hint_session.as_ref().expect("mouse focus arms hints");
        assert_eq!(session.surface, HintSurface::Tabs);
        assert_eq!(session.mode, HintMode::Armed);
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[test]
fn loaded_keybindings_receive_new_default_actions() {
    let mut existing = BTreeMap::new();
    existing.insert("newGraph".into(), "g".into());
    existing.insert("insertNode".into(), "x".into());
    let merged = merge_default_keybindings(existing);
    assert_eq!(merged.get("newGraph").map(String::as_str), Some("g"));
    assert_eq!(merged.get("insertNode").map(String::as_str), Some("x"));
    assert_eq!(
        merged.get("hintSections").map(String::as_str),
        Some("Alt+s")
    );
    assert_eq!(merged.len(), KEYBINDING_ACTIONS.len());
}

#[gpui::test]
async fn switching_hint_sections_resets_the_previous_filter(cx: &mut TestAppContext) {
    let temp_root = temp_fixture("hint-switch-reset");
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    cx.run_until_parked();

    cx.simulate_keystrokes("alt-s");
    cx.simulate_input("explorer");
    cx.simulate_keystrokes("enter");
    cx.simulate_keystrokes("s");
    cx.simulate_input("branch");
    app.read_with(cx, |app, _| {
        assert_eq!(app.explorer_filter.query.value, "branch");
        assert!(app.explorer_filter.focused);
    });

    // Switching to another section resets Explorer and restores its normal list.
    cx.simulate_keystrokes("alt-s");
    cx.simulate_input("nodes");
    cx.simulate_keystrokes("enter");
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.hint_session.as_ref().unwrap().surface,
            HintSurface::Nodes
        );
        assert!(app.explorer_filter.query.value.is_empty());
        assert!(!app.explorer_filter.focused);
        assert_eq!(app.explorer_filter.selected, 0);
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn section_builtin_filters_navigate_with_arrows_and_activate_results(
    cx: &mut TestAppContext,
) {
    let temp_root = temp_fixture("section-filter-nav");
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    cx.run_until_parked();

    // Explorer filter lives inside the Explorer section and opens with "s".
    cx.simulate_keystrokes("alt-s");
    cx.simulate_input("explor");
    cx.simulate_keystrokes("enter");
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.hint_session.as_ref().unwrap().surface,
            HintSurface::Explorer
        );
    });
    cx.simulate_keystrokes("s");
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.hint_session.as_ref().unwrap().mode,
            HintMode::EditingFilter
        );
        assert!(app.explorer_filter.focused);
    });
    cx.simulate_input("branch");
    app.read_with(cx, |app, _| {
        assert_eq!(app.explorer_filter.query.value, "branch");
        assert_eq!(
            app.section_filter_selected_key(HintSurface::Explorer)
                .as_deref(),
            Some("file-branch.excalidraw")
        );
        assert!(
            app.section_filter_gutter_badge(HintSurface::Explorer, "file-branch.excalidraw")
                .is_some()
        );
        assert!(
            app.section_filter_gutter_badge(HintSurface::Explorer, "sidebar-new-graph")
                .is_none()
        );
        for key in ["file-reference.excalidraw", "file-scripts/math.py"] {
            assert!(
                app.filtered_section_entries(
                    HintSurface::Explorer,
                    &app.explorer_filter.query.value
                )
                .iter()
                .all(|entry| entry.key != key)
            );
        }
    });
    cx.simulate_keystrokes("down");
    cx.simulate_keystrokes("up");
    cx.simulate_keystrokes("enter");
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.active_tab().map(|tab| tab.path.as_str()),
            Some("branch.excalidraw")
        );
        assert_eq!(
            app.hint_session.as_ref().unwrap().mode,
            HintMode::EditingFilter
        );
        assert!(app.explorer_filter.focused);
    });
    cx.simulate_keystrokes("escape");
    app.read_with(cx, |app, _| {
        assert_eq!(app.hint_session.as_ref().unwrap().mode, HintMode::Armed);
        assert!(!app.explorer_filter.focused);
    });
    cx.simulate_keystrokes("escape");
    app.read_with(cx, |app, _| {
        assert!(app.hint_session.is_none());
        // Leaving the section resets its filter and restores the normal view.
        assert!(app.explorer_filter.query.value.is_empty());
        assert!(!app.explorer_filter.focused);
        assert_eq!(app.explorer_filter.selected, 0);
    });

    // Nodes filter also works outside hint mode, with arrow selection + Enter.
    let before = app.read_with(cx, |app, _| app.active_tab().map(|tab| tab.path.clone()));
    app.update(cx, |app, _| {
        app.node_filter.focused = true;
    });
    cx.simulate_input("is_");
    app.read_with(cx, |app, _| {
        assert_eq!(app.node_filter.query.value, "is_");
        assert_eq!(
            app.section_filter_selected_key(HintSurface::Nodes)
                .as_deref(),
            Some("sidebar-node-is_negative")
        );
    });
    cx.simulate_keystrokes("down");
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.section_filter_selected_key(HintSurface::Nodes)
                .as_deref(),
            Some("sidebar-node-is_positive")
        );
    });
    cx.simulate_keystrokes("enter");
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.inspected_node.as_ref().map(|node| node.name.as_str()),
            Some("is_positive")
        );
        assert!(app.node_filter.focused);
    });
    cx.simulate_keystrokes("escape");
    app.read_with(cx, |app, _| {
        assert!(!app.node_filter.focused);
        assert_eq!(app.active_tab().map(|tab| tab.path.clone()), before);
    });

    // Variables & Signals filter: arrow down/up navigates filtered rows, Enter opens selected.
    app.update(cx, |app, cx| {
        if let Some(graph) = app.active_graph_mut() {
            graph.variables.push(saber_core::model::GraphVariableDef {
                id: None,
                name: "timer".into(),
                data_type: "int".into(),
                scope: None,
                language: None,
                declared_type: None,
                kind: None,
                capacity: None,
                on_full: None,
                initial_value: Some(serde_json::json!(0)),
            });
            graph
                .signals
                .push(saber_core::model::GraphSignalDef::legacy("tick"));
        }
        app.variables_filter.focused = true;
        cx.notify();
    });
    cx.simulate_input("t");
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.section_filter_selected_key(HintSurface::Variables)
                .as_deref(),
            Some("graph-signal-tick")
        );
    });
    cx.simulate_keystrokes("down");
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.section_filter_selected_key(HintSurface::Variables)
                .as_deref(),
            Some("graph-variable-timer")
        );
    });
    cx.simulate_keystrokes("up");
    cx.simulate_keystrokes("enter");
    app.read_with(cx, |app, _| {
        assert!(matches!(app.modal, Some(Modal::Signal(_))));
    });
    cx.simulate_keystrokes("escape");
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        // Opening a modal blurred the section filter.
        assert!(!app.variables_filter.focused);
    });

    // Inspector filter replaces inspector content with the filtered actions and navigates them.
    let definition = app.read_with(cx, |app, _| {
        app.project
            .as_ref()
            .unwrap()
            .model
            .nodes
            .iter()
            .find(|definition| definition.kind == NodeKind::Script && definition.script.is_some())
            .cloned()
            .expect("script definition")
    });
    app.update(cx, |app, cx| {
        app.inspected_node = Some(definition);
        app.inspector_filter = crate::hint_mode::SectionFilter::new();
        app.inspector_filter.focused = true;
        cx.notify();
    });
    cx.simulate_input("open");
    let entries = app.read_with(cx, |app, _| {
        app.filtered_section_entries(HintSurface::Inspector, &app.inspector_filter.query.value)
    });
    assert!(
        entries.len() >= 2,
        "expected multiple inspector 'open' actions"
    );
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.section_filter_selected_key(HintSurface::Inspector),
            Some(entries[0].key.clone())
        );
    });
    cx.simulate_keystrokes("down");
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.section_filter_selected_key(HintSurface::Inspector),
            Some(entries[1].key.clone())
        );
    });
    cx.simulate_keystrokes("enter");
    app.read_with(cx, |app, _| {
        assert!(app.active_tab().is_some());
        assert!(app.inspector_filter.focused);
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}

fn apply_catalog_text(state: &mut CatalogState, focus: CatalogFocus, text: &str) {
    state.focus = Some(focus);
    state.field = TextField::new(text);
    state.apply_focus_field();
}

fn catalog_test_entries() -> Vec<FileEntry> {
    vec![
        FileEntry {
            relative_path: "scripts".into(),
            name: "scripts".into(),
            kind: FileKind::Dir,
        },
        FileEntry {
            relative_path: "scripts/lib.rs".into(),
            name: "lib.rs".into(),
            kind: FileKind::File,
        },
        FileEntry {
            relative_path: "scripts/math.py".into(),
            name: "math.py".into(),
            kind: FileKind::File,
        },
    ]
}

#[test]
fn catalog_editor_metadata_fields_normalize_and_preserve_document() {
    let doc = r#"{
      "version": 1,
      "extensions": { "keep": true },
      "types": {
        "Point": { "kind": "record", "fields": [{ "name": "x", "type": "int" }] }
      },
      "nodes": {
        "work": {
          "language": "python",
          "languageVersion": "3.14",
          "script": "scripts/math.py",
          "exec": { "in": 1, "out": 1 },
          "effects": ["time"],
          "typeParams": ["T"],
          "typeConstraints": { "T": ["int"], "Old": ["string"] },
          "error": { "name": "error", "type": "string" },
          "custom": { "keep": 1 },
          "inputs": [
            { "name": "x", "type": "T", "default": 2 }
          ],
          "outputs": [
            { "name": "result", "type": "Point" }
          ]
        }
      }
    }"#;
    let mut state = CatalogState::new(".saber", doc);
    assert_eq!(state.node_names(), vec!["work"]);

    // Any field write normalizes a legacy error pin type to Error.
    apply_catalog_text(
        &mut state,
        CatalogFocus::Node {
            index: 0,
            field: CatalogNodeField::Comment,
        },
        "notes",
    );
    let node = state.node_value("work").unwrap();
    assert_eq!(node["error"]["type"], "Error");
    assert_eq!(node["comment"], "notes");
    assert_eq!(node["custom"]["keep"], 1);

    // Effects are comma/space split, normalized, and omitted when empty.
    apply_catalog_text(
        &mut state,
        CatalogFocus::Node {
            index: 0,
            field: CatalogNodeField::Effects,
        },
        "fs.read, time",
    );
    assert_eq!(
        state.node_value("work").unwrap()["effects"],
        serde_json::json!(["fs.read", "time"])
    );
    assert_eq!(
        state.field_value(&CatalogFocus::Node {
            index: 0,
            field: CatalogNodeField::Effects,
        }),
        "fs.read, time"
    );
    apply_catalog_text(
        &mut state,
        CatalogFocus::Node {
            index: 0,
            field: CatalogNodeField::Effects,
        },
        "  ",
    );
    assert!(state.node_value("work").unwrap().get("effects").is_none());

    // Type params write arrays and drop stale typeConstraints entries.
    state
        .node_entry_mut(0)
        .unwrap()
        .as_object_mut()
        .unwrap()
        .insert(
            "typeConstraints".into(),
            serde_json::json!({ "T": ["int"], "U": ["string"], "Old": ["string"] }),
        );
    apply_catalog_text(
        &mut state,
        CatalogFocus::Node {
            index: 0,
            field: CatalogNodeField::TypeParams,
        },
        "T, U",
    );
    assert_eq!(
        state.node_value("work").unwrap()["typeParams"],
        serde_json::json!(["T", "U"])
    );
    assert_eq!(
        state.node_value("work").unwrap()["typeConstraints"],
        serde_json::json!({ "T": ["int"], "U": ["string"] })
    );
    apply_catalog_text(
        &mut state,
        CatalogFocus::Node {
            index: 0,
            field: CatalogNodeField::TypeParams,
        },
        "U",
    );
    assert_eq!(
        state.node_value("work").unwrap()["typeParams"],
        serde_json::json!(["U"])
    );
    assert_eq!(
        state.node_value("work").unwrap()["typeConstraints"],
        serde_json::json!({ "U": ["string"] })
    );
    apply_catalog_text(
        &mut state,
        CatalogFocus::Node {
            index: 0,
            field: CatalogNodeField::TypeParams,
        },
        "",
    );
    assert!(
        state
            .node_value("work")
            .unwrap()
            .get("typeParams")
            .is_none()
    );
    assert!(
        state
            .node_value("work")
            .unwrap()
            .get("typeConstraints")
            .is_none()
    );

    // Pin valueClass cycles Auto -> copy -> immutable -> ... -> Auto.
    let class_focus = CatalogFocus::Node {
        index: 0,
        field: CatalogNodeField::InputValueClass(0),
    };
    assert_eq!(state.field_value(&class_focus), "Auto");
    state.cycle_pin_value_class(0, false, 0, false);
    assert_eq!(
        state.node_value("work").unwrap()["inputs"][0]["valueClass"],
        "copy"
    );
    assert_eq!(state.field_value(&class_focus), "copy");
    for _ in 0..5 {
        state.cycle_pin_value_class(0, false, 0, false);
    }
    assert!(
        state.node_value("work").unwrap()["inputs"][0]
            .get("valueClass")
            .is_none()
    );
    assert_eq!(state.field_value(&class_focus), "Auto");
    state.cycle_pin_value_class(0, false, 0, true);
    assert_eq!(
        state.node_value("work").unwrap()["inputs"][0]["valueClass"],
        "linear"
    );
    // Invalid explicit classes are reported by the parser via core validation.
    {
        let pin = state
            .node_entry_mut(0)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .get_mut("inputs")
            .unwrap()
            .as_array_mut()
            .unwrap()[0]
            .as_object_mut()
            .unwrap();
        pin.insert("type".into(), serde_json::json!("int"));
        pin.insert("valueClass".into(), serde_json::json!("linear"));
    }
    state.revalidate(&[]);
    assert!(
        state
            .validation
            .node_issues
            .get("work")
            .is_some_and(|issues| issues.iter().any(|issue| issue.contains("valueClass"))),
        "{:?}",
        state.validation
    );

    // Exec pin names, count edits, and emitsOn ownership round-trip without invocation metadata.
    apply_catalog_text(
        &mut state,
        CatalogFocus::Node {
            index: 0,
            field: CatalogNodeField::ExecIn,
        },
        "2",
    );
    apply_catalog_text(
        &mut state,
        CatalogFocus::Node {
            index: 0,
            field: CatalogNodeField::ExecOut,
        },
        "2",
    );
    apply_catalog_text(
        &mut state,
        CatalogFocus::Node {
            index: 0,
            field: CatalogNodeField::ExecInNames,
        },
        "start, wake",
    );
    apply_catalog_text(
        &mut state,
        CatalogFocus::Node {
            index: 0,
            field: CatalogNodeField::ExecOutNames,
        },
        "end, button_clicked",
    );
    apply_catalog_text(
        &mut state,
        CatalogFocus::Node {
            index: 0,
            field: CatalogNodeField::OutputEmitsOn(0),
        },
        "button_clicked",
    );
    let work = state.node_value("work").unwrap();
    assert!(work.get("invocation").is_none());
    assert_eq!(work["exec"], serde_json::json!({ "in": 2, "out": 2 }));
    assert_eq!(work["execIn"], serde_json::json!(["start", "wake"]));
    assert_eq!(
        work["execOut"],
        serde_json::json!(["end", "button_clicked"])
    );
    assert_eq!(work["outputs"][0]["emitsOn"], "button_clicked");
    assert_eq!(
        state.field_value(&CatalogFocus::Node {
            index: 0,
            field: CatalogNodeField::ExecOutNames,
        }),
        "end, button_clicked"
    );
    assert_eq!(
        state.field_value(&CatalogFocus::Node {
            index: 0,
            field: CatalogNodeField::OutputEmitsOn(0),
        }),
        "button_clicked"
    );
    // Reordering names preserves name-based ownership; removing the referenced name clears it.
    apply_catalog_text(
        &mut state,
        CatalogFocus::Node {
            index: 0,
            field: CatalogNodeField::ExecOutNames,
        },
        "button_clicked, end",
    );
    assert_eq!(
        state.node_value("work").unwrap()["outputs"][0]["emitsOn"],
        "button_clicked"
    );
    apply_catalog_text(
        &mut state,
        CatalogFocus::Node {
            index: 0,
            field: CatalogNodeField::ExecOutNames,
        },
        "end",
    );
    assert!(
        state.node_value("work").unwrap()["outputs"][0]
            .get("emitsOn")
            .is_none()
    );
    // Numeric emitsOn indices survive save but clear when exec output count shrinks.
    state
        .node_entry_mut(0)
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove("execOut");
    apply_catalog_text(
        &mut state,
        CatalogFocus::Node {
            index: 0,
            field: CatalogNodeField::OutputEmitsOn(0),
        },
        "1",
    );
    assert_eq!(
        state.node_value("work").unwrap()["outputs"][0]["emitsOn"],
        serde_json::json!(1)
    );
    apply_catalog_text(
        &mut state,
        CatalogFocus::Node {
            index: 0,
            field: CatalogNodeField::ExecOut,
        },
        "1",
    );
    assert!(
        state.node_value("work").unwrap()["outputs"][0]
            .get("emitsOn")
            .is_none()
    );
    // A mismatched exec name count is validated by core.
    state
        .node_entry_mut(0)
        .unwrap()
        .as_object_mut()
        .unwrap()
        .insert("execIn".into(), serde_json::json!(["only_one"]));
    state.revalidate(&catalog_test_entries());
    assert!(
        state
            .validation
            .node_issues
            .get("work")
            .is_some_and(|issues| issues.iter().any(|issue| issue.contains("execIn"))),
        "{:?}",
        state.validation.node_issues
    );
    state
        .node_entry_mut(0)
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove("execIn");

    // Effects disabled/cleared for pure nodes.
    state
        .node_entry_mut(0)
        .unwrap()
        .as_object_mut()
        .unwrap()
        .insert("effects".into(), serde_json::json!(["time"]));
    apply_catalog_text(
        &mut state,
        CatalogFocus::Node {
            index: 0,
            field: CatalogNodeField::ExecIn,
        },
        "0",
    );
    apply_catalog_text(
        &mut state,
        CatalogFocus::Node {
            index: 0,
            field: CatalogNodeField::ExecOut,
        },
        "0",
    );
    assert!(state.node_value("work").unwrap().get("effects").is_none());
    apply_catalog_text(
        &mut state,
        CatalogFocus::Node {
            index: 0,
            field: CatalogNodeField::Effects,
        },
        "time",
    );
    assert!(state.node_value("work").unwrap().get("effects").is_none());
    // Error pin toggle writes structured Error.
    state
        .node_entry_mut(0)
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove("error");
    state.set_error_enabled(0, true);
    assert_eq!(state.node_value("work").unwrap()["error"]["type"], "Error");
    state.set_error_enabled(0, false);
    assert!(state.node_value("work").unwrap().get("error").is_none());

    // Version/extension preservation and raw JSON round-trip.
    let serialized = state.serialized_doc();
    let parsed: serde_json::Value = serde_json::from_str(&serialized).unwrap();
    assert_eq!(parsed["version"], 1);
    assert_eq!(parsed["extensions"], serde_json::json!({ "keep": true }));
    assert!(parsed["nodes"]["work"]["custom"].is_object());
    state.set_mode(CatalogViewMode::Raw).unwrap();
    assert!(state.raw.content.contains("\"types\""));
    state.set_mode(CatalogViewMode::Visual).unwrap();
    assert_eq!(state.type_names(), vec!["Point"]);

    // Graph nodes support exec names and emitsOn ownership but keep pure/control exec counts.
    let graph_doc = r#"{
      "nodes": {
        "flow": {
          "kind": "graph",
          "graph": "flow.excalidraw",
          "exec": { "in": 1, "out": 1 },
          "inputs": [],
          "outputs": [{ "name": "out", "type": "int" }]
        }
      }
    }"#;
    let mut graph = CatalogState::new(".saber", graph_doc);
    apply_catalog_text(
        &mut graph,
        CatalogFocus::Node {
            index: 0,
            field: CatalogNodeField::ExecOutNames,
        },
        "done",
    );
    apply_catalog_text(
        &mut graph,
        CatalogFocus::Node {
            index: 0,
            field: CatalogNodeField::OutputEmitsOn(0),
        },
        "done",
    );
    let flow = graph.node_value("flow").unwrap();
    assert!(flow.get("invocation").is_none());
    assert_eq!(flow["execOut"], serde_json::json!(["done"]));
    assert_eq!(flow["outputs"][0]["emitsOn"], "done");
}

#[test]
fn catalog_editor_primitive_nodes_reject_contract_and_kind_edits() {
    let doc = r#"{
      "version": 1,
      "nodes": {
        "add": {
          "kind": "primitive",
          "intrinsic": "int.add",
          "exec": { "in": 0, "out": 0 },
          "inputs": [{ "name": "x", "type": "int" }],
          "outputs": [{ "name": "sum", "type": "int" }]
        }
      }
    }"#;
    let mut state = CatalogState::new(".saber", doc);
    assert!(catalog_editor::node_is_primitive(
        state.node_value("add").unwrap()
    ));
    assert_eq!(
        catalog_editor::node_intrinsic(state.node_value("add").unwrap()),
        "int.add"
    );

    assert!(state.set_node_kind(0, true).is_err());
    assert!(state.set_node_kind(0, false).is_err());
    state.set_node_language(0, "rust");
    state.set_abstract(0, true);
    state.set_error_enabled(0, true);
    state.add_pin(0, false);
    state.remove_pin(0, false, 0);
    state.add_file(0);
    state.remove_file(0, 0);
    state.cycle_pin_value_class(0, false, 0, false);

    for (field, value) in [
        (CatalogNodeField::ScriptPath, "scripts/evil.py"),
        (CatalogNodeField::GraphPath, "evil.excalidraw"),
        (CatalogNodeField::LanguageVersion, "9.9"),
        (CatalogNodeField::ExecIn, "1"),
        (CatalogNodeField::ExecOut, "1"),
        (CatalogNodeField::ExecInNames, "start"),
        (CatalogNodeField::ExecOutNames, "done"),
        (CatalogNodeField::Effects, "time"),
        (CatalogNodeField::TypeParams, "T"),
        (CatalogNodeField::InputName(0), "renamed"),
        (CatalogNodeField::InputType(0), "string"),
        (CatalogNodeField::InputDefault(0), "1"),
        (CatalogNodeField::OutputName(0), "renamed"),
        (CatalogNodeField::OutputType(0), "string"),
        (CatalogNodeField::OutputMock(0), "1"),
        (CatalogNodeField::OutputEmitsOn(0), "done"),
        (CatalogNodeField::ErrorName, "err"),
    ] {
        apply_catalog_text(&mut state, CatalogFocus::Node { index: 0, field }, value);
    }
    let unchanged = state.node_value("add").unwrap().clone();
    assert_eq!(unchanged["kind"], "primitive");
    assert_eq!(unchanged["intrinsic"], "int.add");
    assert_eq!(unchanged["exec"], serde_json::json!({ "in": 0, "out": 0 }));
    assert_eq!(unchanged["inputs"][0]["name"], "x");
    assert_eq!(unchanged["inputs"][0]["type"], "int");
    assert_eq!(unchanged["outputs"][0]["name"], "sum");
    assert_eq!(unchanged["outputs"][0]["type"], "int");
    for key in [
        "language",
        "languageVersion",
        "script",
        "graph",
        "files",
        "abstract",
        "error",
        "effects",
        "typeParams",
        "execIn",
        "execOut",
        "kind",
    ] {
        if key == "kind" {
            continue;
        }
        assert!(unchanged.get(key).is_none(), "unexpected {key}");
    }
    // Comment remains editable on primitives.
    apply_catalog_text(
        &mut state,
        CatalogFocus::Node {
            index: 0,
            field: CatalogNodeField::Comment,
        },
        "floor add",
    );
    assert_eq!(state.node_value("add").unwrap()["comment"], "floor add");
    assert_eq!(state.node_value("add").unwrap()["inputs"][0]["name"], "x");
}

#[test]
fn catalog_editor_types_editor_mutates_structure_and_preserves_json() {
    let doc = r#"{
      "version": 1,
      "extensions": { "keep": [1, 2] },
      "types": {
        "Point": {
          "kind": "record",
          "fields": [
            { "name": "x", "type": "int" },
            { "name": "y", "type": "int" }
          ]
        },
        "Status": {
          "kind": "enum",
          "variants": [
            { "name": "Idle" },
            { "name": "Active", "fields": [{ "name": "id", "type": "int" }] }
          ]
        },
        "UserId": { "kind": "alias", "type": "int" }
      },
      "nodes": {
        "work": {
          "language": "python",
          "languageVersion": "3.14",
          "script": "scripts/math.py",
          "exec": { "in": 0, "out": 0 },
          "inputs": [],
          "outputs": []
        }
      }
    }"#;
    let mut state = CatalogState::new(".saber", doc);
    assert_eq!(state.type_names(), vec!["Point", "Status", "UserId"]);

    // Add unique PascalCase names and minimal per-kind shapes.
    assert_eq!(
        state.add_type(TypeDeclKind::Record).as_deref(),
        Some("NewType")
    );
    let new_record = state.type_value("NewType").unwrap().clone();
    assert_eq!(
        new_record,
        serde_json::json!({ "kind": "record", "fields": [] })
    );
    assert_eq!(
        state.add_type(TypeDeclKind::Enum).as_deref(),
        Some("NewType2")
    );
    assert_eq!(
        state.type_value("NewType2").unwrap(),
        &serde_json::json!({ "kind": "enum", "variants": [] })
    );
    assert_eq!(
        state.add_type(TypeDeclKind::Alias).as_deref(),
        Some("NewType3")
    );
    assert_eq!(
        state.type_value("NewType3").unwrap(),
        &serde_json::json!({ "kind": "alias", "type": "int" })
    );

    // Rename keeps declaration order and preserves other top-level data.
    apply_catalog_text(
        &mut state,
        CatalogFocus::Type {
            index: 0,
            field: CatalogTypeField::Name,
        },
        "Point2",
    );
    assert_eq!(
        state.type_names(),
        vec![
            "Point2", "Status", "UserId", "NewType", "NewType2", "NewType3"
        ]
    );
    assert_eq!(state.doc["version"], 1);
    assert_eq!(
        state.doc["extensions"],
        serde_json::json!({ "keep": [1, 2] })
    );
    assert!(state.node_value("work").is_some());

    // Record fields: add/edit/move/remove, empty array stays for records.
    state.add_type_field(0, None);
    assert_eq!(
        state.type_value("Point2").unwrap()["fields"][2],
        serde_json::json!({ "name": "field", "type": "int" })
    );
    apply_catalog_text(
        &mut state,
        CatalogFocus::Type {
            index: 0,
            field: CatalogTypeField::FieldName(2),
        },
        "z",
    );
    apply_catalog_text(
        &mut state,
        CatalogFocus::Type {
            index: 0,
            field: CatalogTypeField::FieldType(2),
        },
        "float",
    );
    assert_eq!(
        state.type_value("Point2").unwrap()["fields"][2],
        serde_json::json!({ "name": "z", "type": "float" })
    );
    state.move_type_field(0, None, 2, -1);
    assert_eq!(
        state.type_value("Point2").unwrap()["fields"][1]["name"],
        "z"
    );
    for _ in 0..3 {
        state.remove_type_field(0, None, 0);
    }
    assert_eq!(
        state.type_value("Point2").unwrap()["fields"],
        serde_json::json!([])
    );

    // Type params field writes arrays, omits when empty; alias target edits.
    apply_catalog_text(
        &mut state,
        CatalogFocus::Type {
            index: 0,
            field: CatalogTypeField::TypeParams,
        },
        "T, U",
    );
    assert_eq!(
        state.type_value("Point2").unwrap()["typeParams"],
        serde_json::json!(["T", "U"])
    );
    apply_catalog_text(
        &mut state,
        CatalogFocus::Type {
            index: 0,
            field: CatalogTypeField::TypeParams,
        },
        "T",
    );
    assert_eq!(
        state.type_value("Point2").unwrap()["typeParams"],
        serde_json::json!(["T"])
    );
    apply_catalog_text(
        &mut state,
        CatalogFocus::Type {
            index: 0,
            field: CatalogTypeField::TypeParams,
        },
        "",
    );
    assert!(
        state
            .type_value("Point2")
            .unwrap()
            .get("typeParams")
            .is_none()
    );
    apply_catalog_text(
        &mut state,
        CatalogFocus::Type {
            index: 2,
            field: CatalogTypeField::AliasType,
        },
        "list<string>",
    );
    assert_eq!(state.type_value("UserId").unwrap()["type"], "list<string>");

    // Enum variants: unit variants omit fields; adding a field creates it and
    // removing the last field removes the key again.
    let status_index = 1;
    state.add_type_variant(status_index);
    assert_eq!(
        state.type_value("Status").unwrap()["variants"][2],
        serde_json::json!({ "name": "Variant" })
    );
    apply_catalog_text(
        &mut state,
        CatalogFocus::Type {
            index: status_index,
            field: CatalogTypeField::VariantName(2),
        },
        "Paused",
    );
    assert_eq!(
        state.type_value("Status").unwrap()["variants"][2]["name"],
        "Paused"
    );
    state.add_type_field(status_index, Some(2));
    assert_eq!(
        state.type_value("Status").unwrap()["variants"][2]["fields"][0],
        serde_json::json!({ "name": "field", "type": "int" })
    );
    apply_catalog_text(
        &mut state,
        CatalogFocus::Type {
            index: status_index,
            field: CatalogTypeField::VariantFieldName(2, 0),
        },
        "reason",
    );
    apply_catalog_text(
        &mut state,
        CatalogFocus::Type {
            index: status_index,
            field: CatalogTypeField::VariantFieldType(2, 0),
        },
        "string",
    );
    assert_eq!(
        state.type_value("Status").unwrap()["variants"][2]["fields"][0],
        serde_json::json!({ "name": "reason", "type": "string" })
    );
    state.move_type_field(status_index, Some(2), 0, 0);
    state.remove_type_field(status_index, Some(2), 0);
    assert!(
        state.type_value("Status").unwrap()["variants"][2]
            .get("fields")
            .is_none()
    );
    state.move_type_variant(status_index, 2, -1);
    assert_eq!(
        state.type_value("Status").unwrap()["variants"][1]["name"],
        "Paused"
    );
    state.remove_type_variant(status_index, 1);
    assert_eq!(
        state.type_value("Status").unwrap()["variants"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    // Kind conversion keeps only relevant keys and preserves typeParams.
    state.set_type_kind(3, TypeDeclKind::Alias);
    assert_eq!(
        state.type_value("NewType").unwrap(),
        &serde_json::json!({ "kind": "alias", "type": "int" })
    );
    state.set_type_kind(3, TypeDeclKind::Enum);
    assert_eq!(
        state.type_value("NewType").unwrap(),
        &serde_json::json!({ "kind": "enum", "variants": [] })
    );
    state.set_type_kind(3, TypeDeclKind::Record);
    assert_eq!(
        state.type_value("NewType").unwrap(),
        &serde_json::json!({ "kind": "record", "fields": [] })
    );
    apply_catalog_text(
        &mut state,
        CatalogFocus::Type {
            index: 3,
            field: CatalogTypeField::TypeParams,
        },
        "T",
    );
    state.set_type_kind(3, TypeDeclKind::Alias);
    assert_eq!(
        state.type_value("NewType").unwrap()["typeParams"],
        serde_json::json!(["T"])
    );
    assert_eq!(state.type_value("NewType").unwrap()["kind"], "alias");
    state.cycle_type_kind(3, false);
    assert_eq!(state.type_value("NewType").unwrap()["kind"], "record");

    // Invalid type names surface as file issues after revalidate.
    apply_catalog_text(
        &mut state,
        CatalogFocus::Type {
            index: 0,
            field: CatalogTypeField::Name,
        },
        "bad-name",
    );
    state.revalidate(&catalog_test_entries());
    assert!(
        state
            .validation
            .file_issues
            .iter()
            .any(|issue| issue.contains("PascalCase")),
        "{:?}",
        state.validation.file_issues
    );
    apply_catalog_text(
        &mut state,
        CatalogFocus::Type {
            index: 0,
            field: CatalogTypeField::Name,
        },
        "Point2",
    );
    state.revalidate(&catalog_test_entries());

    // Focus targets include type fields and Tab cycles through them.
    state.focus = None;
    state.types_collapsed = false;
    state.cycle_focus(false);
    assert_eq!(state.focus, Some(CatalogFocus::Search));
    state.cycle_focus(false);
    assert_eq!(
        state.focus,
        Some(CatalogFocus::Type {
            index: 0,
            field: CatalogTypeField::Name
        })
    );
    state.cycle_focus(true);
    assert_eq!(state.focus, Some(CatalogFocus::Search));

    // Removing every type drops the top-level key; JSON round-trips through raw.
    let serialized = state.serialized_doc();
    let parsed: serde_json::Value = serde_json::from_str(&serialized).unwrap();
    assert_eq!(parsed["version"], 1);
    assert!(parsed["types"]["Point2"].is_object());
    state.set_mode(CatalogViewMode::Raw).unwrap();
    assert!(state.raw.content.contains("\"types\""));
    state.set_mode(CatalogViewMode::Visual).unwrap();
    assert!(state.type_names().contains(&"Point2".to_string()));
    while !state.type_names().is_empty() {
        state.remove_type(0);
    }
    assert!(state.doc.get("types").is_none());

    // Fragments cannot declare top-level types.
    let mut fragment = CatalogState::new(
        "draft.saber",
        r#"{ "nodes": { "draft": { "language": "python", "languageVersion": "3.14", "script": "scripts/math.py", "exec": { "in": 0, "out": 0 }, "inputs": [], "outputs": [] } } }"#,
    );
    assert!(fragment.is_fragment);
    assert_eq!(fragment.add_type(TypeDeclKind::Record), None);
    assert!(
        fragment
            .focus_targets()
            .iter()
            .all(|focus| !matches!(focus, CatalogFocus::Type { .. }))
    );
}

#[test]
fn catalog_editor_revalidate_accepts_nominal_generic_and_prelude_pins() {
    let doc = r#"{
      "version": 1,
      "types": {
        "Point": { "kind": "record", "fields": [{ "name": "x", "type": "int" }] },
        "Score": { "kind": "alias", "type": "int" },
        "Box": {
          "kind": "record",
          "typeParams": ["T"],
          "fields": [{ "name": "value", "type": "T" }]
        }
      },
      "nodes": {
        "consume": {
          "language": "rust",
          "languageVersion": "1.85",
          "script": "scripts/lib.rs",
          "exec": { "in": 1, "out": 1 },
          "typeParams": ["T"],
          "error": { "name": "error", "type": "Error" },
          "inputs": [
            { "name": "p", "type": "Point", "valueClass": "immutable" },
            { "name": "s", "type": "Score", "valueClass": "copy" },
            { "name": "b", "type": "Box<T>", "valueClass": "immutable" },
            { "name": "r", "type": "Result<Point>", "valueClass": "immutable" },
            { "name": "e", "type": "Error", "valueClass": "immutable" }
          ],
          "outputs": [
            { "name": "t", "type": "T", "valueClass": "copy" }
          ]
        }
      }
    }"#;
    let mut state = CatalogState::new(".saber", doc);
    state.revalidate(&catalog_test_entries());
    assert!(
        state.validation.file_issues.is_empty(),
        "{:?}",
        state.validation
    );
    assert!(
        state
            .validation
            .node_issues
            .get("consume")
            .is_none_or(|issues| issues.is_empty()),
        "{:?}",
        state.validation.node_issues
    );
    assert_eq!(
        state.field_value(&CatalogFocus::Node {
            index: 0,
            field: CatalogNodeField::ErrorName,
        }),
        "error"
    );

    // Core value-class helper uses the node typeParams and catalog types.
    assert!(state.validate_pin_value_class(0, false, 0).is_ok());
    assert!(state.validate_pin_value_class(0, false, 1).is_ok());
    assert!(state.validate_pin_value_class(0, false, 2).is_ok());
    assert!(state.validate_pin_value_class(0, false, 3).is_ok());
    assert!(state.validate_pin_value_class(0, false, 4).is_ok());
    assert!(state.validate_pin_value_class(0, true, 0).is_ok());
    state
        .node_entry_mut(0)
        .unwrap()
        .as_object_mut()
        .unwrap()
        .get_mut("inputs")
        .unwrap()
        .as_array_mut()
        .unwrap()[0]
        .as_object_mut()
        .unwrap()
        .insert("valueClass".into(), serde_json::json!("copy"));
    assert!(state.validate_pin_value_class(0, false, 0).is_err());
    state
        .node_entry_mut(0)
        .unwrap()
        .as_object_mut()
        .unwrap()
        .get_mut("inputs")
        .unwrap()
        .as_array_mut()
        .unwrap()[2]
        .as_object_mut()
        .unwrap()
        .insert("valueClass".into(), serde_json::json!("linear"));
    assert!(state.validate_pin_value_class(0, false, 2).is_err());
}

#[gpui::test]
async fn catalog_editor_types_keyboard_cycle_and_metadata_shortcuts(cx: &mut TestAppContext) {
    let temp_root = temp_fixture("catalog-types-keyboard");
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    app.update(cx, |app, cx| {
        app.open_file(".saber", cx);
    });
    cx.run_until_parked();
    app.update(cx, |app, cx| {
        app.catalog_add_type(TypeDeclKind::Record, cx);
    });
    cx.run_until_parked();
    app.read_with(cx, |app, _| {
        let state = app.active_catalog().unwrap();
        assert_eq!(state.type_names(), vec!["NewType"]);
        assert_eq!(
            state.focus,
            Some(CatalogFocus::Type {
                index: 0,
                field: CatalogTypeField::Name,
            })
        );
    });
    cx.simulate_input("Point");
    app.read_with(cx, |app, _| {
        let state = app.active_catalog().unwrap();
        assert_eq!(state.type_names(), vec!["Point"]);
        assert!(state.is_dirty());
    });
    // Tab moves to the kind selector and arrow keys cycle record -> enum -> alias.
    cx.simulate_keystrokes("tab");
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.active_catalog().unwrap().focus,
            Some(CatalogFocus::Type {
                index: 0,
                field: CatalogTypeField::Kind,
            })
        );
    });
    cx.simulate_keystrokes("right");
    app.read_with(cx, |app, _| {
        let state = app.active_catalog().unwrap();
        assert_eq!(state.type_value("Point").unwrap()["kind"], "enum");
        assert_eq!(
            state.focus,
            Some(CatalogFocus::Type {
                index: 0,
                field: CatalogTypeField::Kind,
            })
        );
    });
    cx.simulate_keystrokes("left");
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.active_catalog().unwrap().type_value("Point").unwrap()["kind"],
            "record"
        );
    });
    cx.simulate_keystrokes("escape");
    app.read_with(cx, |app, _| {
        assert_eq!(app.active_catalog().unwrap().focus, None);
    });

    // Node metadata edits through the shared focus state.
    let increment_index = app.read_with(cx, |app, _| {
        app.active_catalog()
            .unwrap()
            .node_names()
            .iter()
            .position(|name| name == "increment")
            .unwrap()
    });
    app.update(cx, |app, cx| {
        app.focus_catalog_field(
            CatalogFocus::Node {
                index: increment_index,
                field: CatalogNodeField::Effects,
            },
            cx,
        );
    });
    cx.simulate_input("fs.read, time");
    app.read_with(cx, |app, _| {
        let state = app.active_catalog().unwrap();
        assert_eq!(
            state.node_value("increment").unwrap()["effects"],
            serde_json::json!(["fs.read", "time"])
        );
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}

trait CatalogStateTestExt {
    fn validate_pin_value_class(
        &self,
        index: usize,
        outputs: bool,
        pin_index: usize,
    ) -> Result<(), String>;
}

impl CatalogStateTestExt for CatalogState {
    fn validate_pin_value_class(
        &self,
        index: usize,
        outputs: bool,
        pin_index: usize,
    ) -> Result<(), String> {
        let Some(name) = self.node_names().get(index).cloned() else {
            return Ok(());
        };
        let Some(entry) = self.node_value(&name) else {
            return Ok(());
        };
        let Some(pin) = entry
            .get(if outputs { "outputs" } else { "inputs" })
            .and_then(serde_json::Value::as_array)
            .and_then(|pins| pins.get(pin_index))
        else {
            return Ok(());
        };
        let Some(class) = pin.get("valueClass").and_then(serde_json::Value::as_str) else {
            return Ok(());
        };
        let Some(data_type) = pin.get("type").and_then(serde_json::Value::as_str) else {
            return Ok(());
        };
        let type_params = crate::catalog_editor::node_type_params(entry);
        let parsed =
            saber_core::catalog::parse_catalog_document(&self.path, &self.serialized_doc(), &[]);
        saber_core::node_authoring::validate_pin_value_class_for_type(
            data_type,
            class,
            &type_params,
            &parsed.types,
        )
    }
}

fn sample_intrinsic_catalog() -> saber_core::intrinsics::IntrinsicCatalog {
    saber_core::intrinsics::IntrinsicCatalog::from_json_str(
        r#"{
          "version": 1,
          "semanticsVersion": 1,
          "nodes": {
            "bool.not": {
              "kind": "primitive",
              "intrinsic": "bool.not",
              "exec": { "in": 0, "out": 0 },
              "inputs": [{ "name": "value", "type": "bool" }],
              "outputs": [{ "name": "result", "type": "bool" }]
            },
            "int.add": {
              "kind": "primitive",
              "intrinsic": "int.add",
              "exec": { "in": 0, "out": 0 },
              "inputs": [{ "name": "x", "type": "int" }, { "name": "y", "type": "int" }],
              "outputs": [{ "name": "sum", "type": "int" }],
              "partial": true
            },
            "list.get": {
              "kind": "primitive",
              "intrinsic": "list.get",
              "exec": { "in": 0, "out": 0 },
              "inputs": [{ "name": "list", "type": "list<T>" }, { "name": "index", "type": "int" }],
              "outputs": [{ "name": "value", "type": "T" }],
              "typeParams": ["T"],
              "partial": true
            },
            "equal": {
              "kind": "primitive",
              "intrinsic": "equal",
              "exec": { "in": 0, "out": 0 },
              "inputs": [{ "name": "left", "type": "T" }, { "name": "right", "type": "T" }],
              "outputs": [{ "name": "equal", "type": "bool" }],
              "typeParams": ["T"]
            },
            "less": {
              "kind": "primitive",
              "intrinsic": "less",
              "exec": { "in": 0, "out": 0 },
              "inputs": [{ "name": "left", "type": "T" }, { "name": "right", "type": "T" }],
              "outputs": [{ "name": "less", "type": "bool" }],
              "typeParams": ["T"],
              "typeConstraints": { "T": ["int", "float", "string", "bytes"] }
            }
          }
        }"#,
    )
    .expect("sample intrinsic catalog parses")
}

#[test]
fn intrinsic_picker_state_filters_navigates_and_formats_entries() {
    let catalog = sample_intrinsic_catalog();
    let mut state = IntrinsicPickerState::new();
    assert_eq!(state.filtered(&catalog).len(), 5);

    state.query = TextField::new("polymorphic");
    let ids: Vec<&str> = state
        .filtered(&catalog)
        .iter()
        .map(|entry| entry.id.as_str())
        .collect();
    assert_eq!(ids, vec!["equal", "less"]);
    state.move_selection(2, -1);
    assert_eq!(state.selected, 1);
    assert_eq!(state.selected_entry(&catalog).unwrap().id, "less");
    state.move_selection(2, 1);
    assert_eq!(state.selected, 0);
    state.page_selection(2, true);
    assert_eq!(state.selected, 1);
    state.page_selection(2, false);
    assert_eq!(state.selected, 0);
    state.end_selection(2);
    assert_eq!(state.selected, 1);
    state.move_selection(0, 1);
    assert_eq!(state.selected, 0);

    state.query = TextField::new("INT.ADD");
    let entry = state.selected_entry(&catalog).unwrap();
    assert_eq!(entry.id, "int.add");
    let hint = entry.hint();
    assert!(hint.contains("(x: int, y: int) → (sum: int)"));
    assert!(hint.contains("partial"));

    state.query = TextField::new("less");
    let hint = state.selected_entry(&catalog).unwrap().hint();
    assert!(hint.contains("typeParams: T"));
    assert!(hint.contains("constraints: T: int | float | string | bytes"));

    state.query = TextField::new("no-such-pin");
    assert!(state.filtered(&catalog).is_empty());
    assert!(state.selected_entry(&catalog).is_none());

    assert_eq!(CatalogState::primitive_key_base("int.add"), "int_add");
    assert_eq!(CatalogState::primitive_key_base("1.x"), "primitive_1_x");
    assert_eq!(CatalogState::primitive_key_base("  "), "primitive");
}

#[test]
fn catalog_editor_insert_primitive_appends_unique_valid_entries() {
    let doc = r#"{
      "version": 1,
      "types": {
        "Point": { "kind": "record", "fields": [{ "name": "x", "type": "int" }] }
      },
      "extensions": { "keep": true },
      "nodes": {
        "existing": {
          "language": "python",
          "languageVersion": "3.14",
          "script": "scripts/math.py",
          "exec": { "in": 1, "out": 1 },
          "comment": "keep me",
          "inputs": [{ "name": "a", "type": "int", "valueClass": "copy" }],
          "outputs": [{ "name": "b", "type": "int" }]
        }
      }
    }"#;
    let catalog = sample_intrinsic_catalog();
    let add = catalog.get("int.add").unwrap();
    let list_get = catalog.get("list.get").unwrap();
    let mut state = CatalogState::new(".saber", doc);
    assert_eq!(state.insert_primitive(add).unwrap(), "int_add");
    assert_eq!(state.insert_primitive(add).unwrap(), "int_add_2");
    assert_eq!(state.insert_primitive(list_get).unwrap(), "list_get");
    assert_eq!(
        state.node_names(),
        vec!["existing", "int_add", "int_add_2", "list_get"]
    );

    let inserted = state.node_value("int_add").unwrap();
    assert_eq!(inserted["kind"], "primitive");
    assert_eq!(inserted["intrinsic"], "int.add");
    assert_eq!(inserted["inputs"][0]["name"], "x");
    assert!(inserted.get("partial").is_none());
    assert_eq!(state.node_value("existing").unwrap()["comment"], "keep me");
    assert_eq!(
        state.node_value("existing").unwrap()["inputs"][0]["valueClass"],
        "copy"
    );
    assert_eq!(state.doc["version"], 1);
    assert_eq!(state.doc["types"]["Point"]["kind"], "record");
    assert_eq!(state.doc["extensions"]["keep"], true);

    state.revalidate(&catalog_test_entries());
    assert!(
        state.validation.file_issues.is_empty(),
        "{:?}",
        state.validation
    );
    assert!(
        state
            .validation
            .node_issues
            .values()
            .all(|issues| issues.is_empty()),
        "{:?}",
        state.validation.node_issues
    );
    let parsed = saber_core::catalog::parse_catalog_document(
        ".saber",
        &state.serialized_doc(),
        &catalog_test_entries(),
    );
    assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
    assert!(parsed.nodes.iter().all(|node| node.issues.is_empty()));

    let mut fragment = CatalogState::new(
        "draft.saber",
        r#"{ "nodes": { "draft": { "language": "python", "languageVersion": "3.14", "script": "scripts/math.py", "exec": { "in": 0, "out": 0 }, "inputs": [], "outputs": [] } } }"#,
    );
    assert!(
        fragment
            .insert_primitive(add)
            .unwrap_err()
            .contains("fragment")
    );
    let mut invalid = CatalogState::new(".saber", doc);
    invalid.doc = serde_json::json!({ "nodes": [] });
    assert!(invalid.insert_primitive(add).unwrap_err().contains("nodes"));
}

#[gpui::test]
async fn intrinsic_picker_inserts_selected_primitive_into_catalog(cx: &mut TestAppContext) {
    let temp_root = temp_fixture("intrinsic-picker");
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    app.update(cx, |app, cx| {
        app.builtins = BuiltinsState::Loaded(sample_intrinsic_catalog());
        app.open_file(".saber", cx);
    });
    cx.run_until_parked();
    // An unavailable cached result opens the picker without re-querying and
    // reports the backend message.
    app.update(cx, |app, cx| {
        app.builtins = BuiltinsState::Unavailable("old backend without builtins".into());
        app.open_file(".saber", cx);
        app.open_intrinsic_picker(cx);
    });
    app.read_with(cx, |app, _| {
        assert!(matches!(app.modal, Some(Modal::IntrinsicPicker(_))));
        assert!(matches!(app.builtins, BuiltinsState::Unavailable(_)));
    });
    app.update(cx, |app, _| {
        app.modal = None;
        app.builtins = BuiltinsState::Loaded(sample_intrinsic_catalog());
    });
    app.update(cx, |app, cx| app.open_intrinsic_picker(cx));
    app.read_with(cx, |app, _| {
        assert!(matches!(app.modal, Some(Modal::IntrinsicPicker(_))));
    });
    cx.simulate_input("add");
    cx.simulate_keystrokes("enter");
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        let state = app.active_catalog().unwrap();
        assert!(state.node_names().contains(&"int_add".to_string()));
        assert!(state.is_dirty());
        assert!(state.validation.file_issues.is_empty());
        assert!(app.status.contains("int_add"));
    });
    // Re-open with the cached catalog and insert a duplicate under a suffix.
    app.update(cx, |app, cx| app.open_intrinsic_picker(cx));
    cx.simulate_input("add");
    cx.simulate_keystrokes("enter");
    app.read_with(cx, |app, _| {
        let state = app.active_catalog().unwrap();
        assert!(state.node_names().contains(&"int_add_2".to_string()));
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[test]
fn node_tests_eligibility_and_structured_report_output() {
    let mut script = NodeDefinition::builtin("node", 0, 0);
    script.kind = NodeKind::Script;
    assert!(can_run_node_tests(&script));
    script.abstract_node = true;
    assert!(!can_run_node_tests(&script));

    let mut primitive = NodeDefinition::builtin("add", 0, 0);
    primitive.kind = NodeKind::Primitive;
    assert!(can_run_node_tests(&primitive));

    let mut graph = NodeDefinition::builtin("flow", 0, 0);
    graph.kind = NodeKind::Graph;
    assert!(!can_run_node_tests(&graph));
    assert!(!can_run_node_tests(&NodeDefinition::builtin("start", 0, 1)));

    let report = serde_json::json!({
        "ok": false,
        "errors": ["no tests found for node 'missing'"],
        "nodes": [{
            "node": "add",
            "status": "failed",
            "durationMs": 12.5,
            "message": "suite failed",
            "cases": [
                { "name": "passes", "status": "passed", "durationMs": 0.4 },
                {
                    "name": "rejects",
                    "status": "failed",
                    "durationMs": 1.25,
                    "expected": { "sum": 3 },
                    "actual": { "sum": 4 },
                    "message": "output mismatch",
                    "category": "boundary",
                    "code": "output.type_mismatch",
                    "blame": { "side": "target", "node": "add", "pin": "sum" },
                    "details": { "expected": "int", "actual": "string" },
                    "trace": "at line 1\nat line 2"
                }
            ]
        }]
    });
    let result = Ok(saber_host::workspace::TestRunResult {
        ok: false,
        exit_code: Some(1),
        stdout: String::new(),
        stderr: String::new(),
        report: Some(report),
        timed_out: false,
        duration_ms: 5,
        interpreter: None,
        message: None,
    });
    let (ok, lines) = format_node_tests_result(result);
    assert!(!ok);
    for expected in [
        "error: no tests found for node 'missing'",
        "add: failed (12.5 ms)",
        "  suite failed",
        "  passed passes",
        "  failed rejects: output mismatch",
        "    expected: {\"sum\":3} · actual: {\"sum\":4}",
        "    error: boundary · output.type_mismatch",
        "    blame: target add/sum",
        "    details: {\"expected\":\"int\",\"actual\":\"string\"}",
        "    trace: at line 1 ⏎ at line 2",
    ] {
        assert!(
            lines.iter().any(|line| line == expected),
            "missing `{expected}` in {lines:#?}"
        );
    }
}

#[gpui::test]
async fn edit_contract_modal_rewrites_script_signature_and_catalog(cx: &mut TestAppContext) {
    let temp_root = temp_fixture("edit-contract-sync");
    let root = temp_root.to_string_lossy().to_string();
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);

    let definition = app.read_with(cx, |app, _| {
        app.project
            .as_ref()
            .unwrap()
            .model
            .nodes
            .iter()
            .find(|node| node.name == "increment")
            .cloned()
            .unwrap()
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.open_edit_contract_for_definition(&definition, window, cx);
        });
    });
    app.update(cx, |app, _cx| {
        let Some(Modal::EditContract(state)) = app.modal.as_mut() else {
            panic!("expected edit contract modal");
        };
        state.outputs[0].data_type = TextField::new("string");
        state.comment = TextField::new("returns text");
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.submit_edit_contract_modal(window, cx));
    });
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        assert!(
            app.status.contains("Updated contract for 'increment'"),
            "{}",
            app.status
        );
        let definition = app
            .project
            .as_ref()
            .unwrap()
            .model
            .nodes
            .iter()
            .find(|node| node.name == "increment")
            .unwrap();
        assert_eq!(definition.outputs[0].data_type, "string");
        assert_eq!(definition.comment.as_deref(), Some("returns text"));
    });
    let script =
        std::fs::read_to_string(std::path::Path::new(&root).join("scripts/math.py")).unwrap();
    assert!(script.contains("def increment(x: int) -> str:"), "{script}");
    let catalog = std::fs::read_to_string(std::path::Path::new(&root).join(".saber")).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&catalog).unwrap();
    assert_eq!(parsed["nodes"]["increment"]["outputs"][0]["type"], "string");
    assert_eq!(parsed["nodes"]["increment"]["comment"], "returns text");
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn edit_contract_modal_renames_with_alias_updates_references_and_canvas(
    cx: &mut TestAppContext,
) {
    let temp_root = temp_fixture("edit-contract-rename-alias");
    let root = temp_root.to_string_lossy().to_string();
    std::fs::write(
        temp_root.join(".tests"),
        "{\n  \"nodes\": {\n    \"source\": [],\n    \"increment\": []\n  }\n}\n",
    )
    .unwrap();
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    app.update(cx, |app, cx| {
        app.open_file("reference.excalidraw", cx);
        app.open_file("branch.excalidraw", cx);
        app.open_file(".saber", cx);
        app.open_file("reference.excalidraw", cx);
    });
    cx.run_until_parked();

    let definition = app.read_with(cx, |app, _| {
        app.project
            .as_ref()
            .unwrap()
            .model
            .nodes
            .iter()
            .find(|node| node.name == "increment")
            .cloned()
            .unwrap()
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.open_edit_contract_for_definition(&definition, window, cx);
        });
    });
    app.update(cx, |app, _cx| {
        let Some(Modal::EditContract(state)) = app.modal.as_mut() else {
            panic!("expected edit contract modal");
        };
        state.name = TextField::new("increment_v2");
        state.display_name = TextField::new("Increment by 1");
        state.inputs[0].data_type = TextField::new("float");
        state.outputs[0].data_type = TextField::new("string");
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.submit_edit_contract_modal(window, cx));
    });
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        assert!(
            app.status
                .contains("Renamed node 'increment' to 'increment_v2'"),
            "{}",
            app.status
        );
        let definition = app
            .project
            .as_ref()
            .unwrap()
            .model
            .nodes
            .iter()
            .find(|node| node.name == "increment_v2")
            .expect("renamed node");
        assert_eq!(definition.display_label(), "Increment by 1");
        assert_eq!(definition.script_function_name(), "increment");
        assert_eq!(definition.outputs[0].data_type, "string");
        let reference = app
            .tabs
            .iter()
            .find(|tab| tab.path == "reference.excalidraw")
            .unwrap();
        let TabBody::Graph(graph) = &reference.body else {
            panic!("graph tab");
        };
        let node = graph
            .graph
            .nodes
            .iter()
            .find(|node| node.title == "increment_v2")
            .expect("canvas instance updated");
        let input_pin = node
            .pins
            .iter()
            .find(|pin| pin.label.as_deref() == Some("x"))
            .expect("input pin");
        assert_eq!(input_pin.data_type.as_deref(), Some("float"));
        let output_pin = node
            .pins
            .iter()
            .find(|pin| pin.label.as_deref() == Some("result"))
            .expect("output pin");
        assert_eq!(output_pin.data_type.as_deref(), Some("string"));
    });
    let catalog = std::fs::read_to_string(std::path::Path::new(&root).join(".saber")).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&catalog).unwrap();
    assert!(parsed["nodes"].get("increment").is_none());
    assert_eq!(parsed["nodes"]["increment_v2"]["function"], "increment");
    assert_eq!(
        parsed["nodes"]["increment_v2"]["displayName"],
        "Increment by 1"
    );
    assert_eq!(
        parsed["nodes"]["increment_v2"]["outputs"][0]["type"],
        "string"
    );
    let script = std::fs::read_to_string(temp_root.join("scripts/math.py")).unwrap();
    assert!(
        script.contains("def increment(x: float) -> str:"),
        "{script}"
    );
    assert!(script.contains("def is_positive"), "{script}");
    let tests = std::fs::read_to_string(temp_root.join(".tests")).unwrap();
    assert!(tests.contains("\"increment_v2\""));
    assert!(!tests.contains("\"increment\""));
    for graph_name in ["reference.excalidraw", "branch.excalidraw"] {
        let raw = std::fs::read_to_string(temp_root.join(graph_name)).unwrap();
        let titles = saber_core::node_rename::excalidraw_node_titles(&raw).unwrap();
        assert!(titles.iter().any(|title| title == "increment_v2"));
        assert!(!titles.iter().any(|title| title == "increment"));
    }

    // The inspector action re-renders a selected instance from its latest contract.
    app.update(cx, |app, cx| {
        let graph = app.active_graph_mut().unwrap();
        let node = graph
            .graph
            .nodes
            .iter_mut()
            .find(|node| node.title == "increment_v2")
            .expect("instance");
        let input_pin = node
            .pins
            .iter_mut()
            .find(|pin| pin.label.as_deref() == Some("x"))
            .unwrap();
        input_pin.data_type = Some("int".into());
        let node_id = node.id.clone();
        graph.selected_node = Some(node_id);
        app.regenerate_selected_node(cx);
        let graph = app.active_graph().unwrap();
        let node = graph
            .graph
            .nodes
            .iter()
            .find(|node| node.title == "increment_v2")
            .unwrap();
        let input_pin = node
            .pins
            .iter()
            .find(|pin| pin.label.as_deref() == Some("x"))
            .unwrap();
        assert_eq!(input_pin.data_type.as_deref(), Some("float"));
        assert!(
            app.status.contains("Regenerated node 'increment_v2'"),
            "{}",
            app.status
        );
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn edit_contract_modal_reports_agent_validation_errors_without_launching(
    cx: &mut TestAppContext,
) {
    let temp_root = temp_fixture("edit-contract-agent-validation");
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);

    let definition = app.read_with(cx, |app, _| {
        app.project
            .as_ref()
            .unwrap()
            .model
            .nodes
            .iter()
            .find(|node| node.name == "increment")
            .cloned()
            .unwrap()
    });
    app.update(cx, |app, _cx| {
        app.persist_config = false;
        app.config.opencode = None;
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.open_edit_contract_for_definition(&definition, window, cx);
            if let Some(Modal::EditContract(state)) = app.modal.as_mut() {
                state.agent_enabled = true;
                state.prompt = TextField::new("");
            }
        });
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.submit_edit_contract_modal(window, cx));
    });
    app.read_with(cx, |app, _| {
        let Some(Modal::EditContract(state)) = app.modal.as_ref() else {
            panic!("expected edit contract modal to stay open");
        };
        assert!(
            state
                .error
                .as_deref()
                .is_some_and(|error| error.contains("Prompt is required")),
            "{:?}",
            state.error
        );
        assert!(app.agent_sessions.is_empty());
        assert!(!app.edit_contract_submitting);
    });
    app.update(cx, |app, _cx| {
        if let Some(Modal::EditContract(state)) = app.modal.as_mut() {
            state.prompt = TextField::new("handle empty input");
        }
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.submit_edit_contract_modal(window, cx));
    });
    app.read_with(cx, |app, _| {
        let Some(Modal::EditContract(state)) = app.modal.as_ref() else {
            panic!("expected edit contract modal to stay open");
        };
        assert!(
            state
                .error
                .as_deref()
                .is_some_and(|error| error.contains("No OpenCode connection")),
            "{:?}",
            state.error
        );
        assert!(app.agent_sessions.is_empty());
        assert!(!app.edit_contract_submitting);
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn saving_script_tab_syncs_catalog_contract_from_signature(cx: &mut TestAppContext) {
    let temp_root = temp_fixture("script-save-sync");
    let root = temp_root.to_string_lossy().to_string();
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);

    app.update(cx, |app, cx| {
        app.open_file("scripts/math.py", cx);
    });
    app.update(cx, |app, _cx| {
        let Some(tab) = app
            .tabs
            .iter_mut()
            .find(|tab| tab.path == "scripts/math.py")
        else {
            panic!("expected script tab");
        };
        let TabBody::Text(text) = &mut tab.body else {
            panic!("expected text script tab");
        };
        text.content = text.content.replace(
            "def increment(x: int) -> int:",
            "def increment(x: str) -> int:",
        );
    });
    app.update(cx, |app, _cx| {
        app.save_tab("scripts/math.py").unwrap();
    });
    app.read_with(cx, |app, _| {
        assert!(
            app.status.contains("Synced contract for 'increment'"),
            "{}",
            app.status
        );
        let definition = app
            .project
            .as_ref()
            .unwrap()
            .model
            .nodes
            .iter()
            .find(|node| node.name == "increment")
            .unwrap();
        assert_eq!(definition.inputs[0].data_type, "string");
    });
    let script =
        std::fs::read_to_string(std::path::Path::new(&root).join("scripts/math.py")).unwrap();
    assert!(script.contains("def increment(x: str) -> int:"), "{script}");
    let catalog = std::fs::read_to_string(std::path::Path::new(&root).join(".saber")).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&catalog).unwrap();
    assert_eq!(parsed["nodes"]["increment"]["inputs"][0]["type"], "string");
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn sidebar_node_context_menu_opens_edit_contract_modal(cx: &mut TestAppContext) {
    let temp_root = temp_fixture("nodes-context-edit");
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);

    app.update(cx, |app, _cx| {
        app.nodes_context_menu = Some(NodesContextMenu {
            name: "increment".into(),
            x: 20.0,
            y: 30.0,
        });
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.nodes_context_menu_edit_contract(window, cx);
        });
    });
    app.read_with(cx, |app, _| {
        assert!(app.nodes_context_menu.is_none());
        match app.modal.as_ref() {
            Some(Modal::EditContract(state)) => {
                assert_eq!(state.definition.name, "increment");
                assert!(!state.agent_enabled);
            }
            _ => panic!("expected edit contract modal from nodes context menu"),
        }
    });

    // Canvas node right-click handler routes through the same definition edit.
    app.update(cx, |app, _cx| {
        app.modal = None;
        app.nodes_context_menu = None;
    });
    let node_id = app.update(cx, |app, cx| {
        app.open_file("reference.excalidraw", cx);
        let definition = app
            .project
            .as_ref()
            .unwrap()
            .model
            .nodes
            .iter()
            .find(|node| node.name == "increment")
            .cloned()
            .unwrap();
        app.insert_definition_at(definition, Vec2::new(300.0, 220.0), cx)
            .unwrap()
    });
    app.update(cx, |app, _cx| {
        app.context_menu = Some(NodeContextMenu {
            node_id,
            x: 20.0,
            y: 30.0,
        });
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.context_menu_edit_contract(window, cx);
        });
    });
    app.read_with(cx, |app, _| {
        assert!(app.context_menu.is_none());
        assert!(matches!(app.modal, Some(Modal::EditContract(_))));
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn inspector_contract_starts_folded_expands_and_saves(cx: &mut TestAppContext) {
    let temp_root = temp_fixture("inspector-contract-fold");
    let root = temp_root.to_string_lossy().to_string();
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);

    let definition = app.read_with(cx, |app, _| {
        app.project
            .as_ref()
            .unwrap()
            .model
            .nodes
            .iter()
            .find(|node| node.name == "increment")
            .cloned()
            .unwrap()
    });
    app.update(cx, |app, cx| {
        app.open_file("reference.excalidraw", cx);
        app.inspect_sidebar_node(definition.clone(), cx);
    });
    app.read_with(cx, |app, _| {
        assert!(app.inspector_concrete_contract.is_none());
        assert!(!app.inspector_contract_focused);
    });

    let key = format!("def:{}:{}", definition.name, definition.directory);
    app.update(cx, |app, cx| {
        app.toggle_inspector_concrete_contract(key.clone(), &definition, cx);
    });
    app.read_with(cx, |app, _| {
        let binding = app
            .inspector_concrete_contract
            .as_ref()
            .expect("expanded inspector contract binding");
        assert_eq!(binding.key, key);
        assert!(binding.expanded);
        assert!(app.inspector_contract_focused);
    });
    app.update(cx, |app, cx| {
        if let Some(binding) = app.inspector_concrete_contract.as_mut() {
            binding.state.comment = TextField::new("edited inline");
        }
        app.submit_inspector_concrete_contract(cx);
    });
    app.read_with(cx, |app, _| {
        assert!(app.inspector_concrete_contract.is_none());
        assert!(!app.inspector_contract_focused);
        assert!(app.status.contains("Updated contract for 'increment'"));
        assert_eq!(
            app.inspected_node
                .as_ref()
                .and_then(|node| node.comment.as_deref()),
            Some("edited inline")
        );
    });
    let catalog = std::fs::read_to_string(std::path::Path::new(&root).join(".saber")).unwrap();
    assert!(catalog.contains("\"comment\": \"edited inline\""));

    // Collapsing keeps the binding; expanding a different node replaces it.
    app.update(cx, |app, cx| {
        let definition = app
            .project
            .as_ref()
            .unwrap()
            .model
            .nodes
            .iter()
            .find(|node| node.name == "increment")
            .cloned()
            .unwrap();
        app.toggle_inspector_concrete_contract(key.clone(), &definition, cx);
    });
    app.update(cx, |app, cx| {
        let definition = app
            .project
            .as_ref()
            .unwrap()
            .model
            .nodes
            .iter()
            .find(|node| node.name == "increment")
            .cloned()
            .unwrap();
        app.toggle_inspector_concrete_contract(key.clone(), &definition, cx);
    });
    app.read_with(cx, |app, _| {
        assert!(
            app.inspector_concrete_contract
                .as_ref()
                .is_some_and(|binding| !binding.expanded)
        );
        assert!(!app.inspector_contract_focused);
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[test]
fn queue_variable_state_round_trips_neutral_python_and_rust() {
    use saber_core::graph_vars::{parse_graph_vars_detailed, serialize_graph_vars};

    // Neutral queue accepts canonical and nominal element types.
    let mut neutral = NewVariableState::new(VariableCategory::General);
    neutral.name = TextField::new("jobs");
    neutral.set_kind_queue(true);
    neutral.queue_element = TextField::new("JobRequest");
    neutral.capacity = TextField::new("12");
    assert!(
        neutral
            .value_status()
            .unwrap()
            .contains("queue<JobRequest>")
    );
    let variable = neutral.build_variable(&[], "v-jobs".into()).unwrap();
    assert_eq!(variable.data_type, "queue<JobRequest>");
    assert_eq!(variable.kind.as_deref(), Some("queue"));
    assert_eq!(variable.language, None);
    assert_eq!(variable.scope.as_deref(), Some("agnostic"));
    assert_eq!(variable.declared_type, None);
    assert_eq!(variable.capacity, Some(12));
    assert_eq!(variable.on_full.as_deref(), Some("error"));
    assert_eq!(variable.initial_value, Some(serde_json::Value::Null));

    // Python queues always use queue<Value>.
    let mut python = NewVariableState::new(VariableCategory::Python);
    python.name = TextField::new("events");
    python.set_kind_queue(true);
    python.capacity = TextField::new("16");
    let py = python
        .build_variable(std::slice::from_ref(&variable), "v-py".into())
        .unwrap();
    assert_eq!(py.data_type, "queue<Value>");
    assert_eq!(py.language.as_deref(), Some("python"));
    assert_eq!(py.scope.as_deref(), Some("language"));
    assert_eq!(py.declared_type, None);

    // Rust queue keeps the declared Rust element type and canonical mapping.
    let mut rust = NewVariableState::new(VariableCategory::Rust);
    rust.name = TextField::new("items");
    rust.set_kind_queue(true);
    rust.queue_element = TextField::new("Vec<String>");
    rust.capacity = TextField::new("4");
    assert!(rust.value_status().unwrap().contains("queue<list<string>>"));
    let rs = rust
        .build_variable(&[variable.clone(), py.clone()], "v-rs".into())
        .unwrap();
    assert_eq!(rs.data_type, "queue<list<string>>");
    assert_eq!(rs.language.as_deref(), Some("rust"));
    assert_eq!(rs.declared_type.as_deref(), Some("Vec<String>"));
    assert_eq!(rs.capacity, Some(4));

    let all = vec![variable.clone(), py.clone(), rs.clone()];
    let serialized = serialize_graph_vars(&all);
    let document: serde_json::Value = serde_json::from_str(&serialized).unwrap();
    assert_eq!(document["variables"][0]["type"], "queue<JobRequest>");
    assert!(document["variables"][0].get("language").is_none());
    assert_eq!(document["variables"][1]["type"], "queue<Value>");
    assert_eq!(document["variables"][1]["language"], "python");
    assert_eq!(document["variables"][2]["type"], "queue<Vec<String>>");
    assert_eq!(document["variables"][2]["language"], "rust");
    assert_eq!(document["variables"][0]["initializer"]["onFull"], "error");
    let parsed = parse_graph_vars_detailed(Some(&serialized));
    assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
    assert_eq!(parsed.variables, all);

    // Editing loads the existing variable fields back into the modal state.
    let edit = NewVariableState::from_existing(&rs);
    assert_eq!(edit.category, VariableCategory::Rust);
    assert!(edit.kind_queue);
    assert_eq!(edit.editing_id.as_deref(), Some("v-rs"));
    assert_eq!(edit.editing_name.as_deref(), Some("items"));
    assert_eq!(edit.queue_element.value, "Vec<String>");
    assert_eq!(edit.capacity.value, "4");
    let renamed = {
        let mut state = edit.clone();
        state.name = TextField::new("payloads");
        state.capacity = TextField::new("8");
        state.build_variable(&all, "v-rs".into()).unwrap()
    };
    assert_eq!(renamed.name, "payloads");
    assert_eq!(renamed.data_type, "queue<list<string>>");
    assert_eq!(renamed.capacity, Some(8));
    let edit_roundtrip = serialize_graph_vars(std::slice::from_ref(&renamed));
    let reparsed = parse_graph_vars_detailed(Some(&edit_roundtrip));
    assert!(reparsed.issues.is_empty(), "{:?}", reparsed.issues);
    assert_eq!(reparsed.variables, vec![renamed]);

    // Invalid queue fields reject with live validation errors.
    let mut bad_capacity = neutral.clone();
    bad_capacity.capacity = TextField::new("0");
    assert!(bad_capacity.value_status().is_err());
    let mut bad_element = neutral.clone();
    bad_element.queue_element = TextField::new("callable");
    assert!(bad_element.value_status().is_err());
    let mut bad_rust = rust.clone();
    bad_rust.queue_element = TextField::new("Nope");
    assert!(bad_rust.value_status().is_err());
}

#[gpui::test]
async fn queue_variable_modal_creates_edits_renames_and_has_no_invocation_toggle(
    cx: &mut TestAppContext,
) {
    let temp_root = temp_fixture("queue-variable-modal");
    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    open_temp_project(&app, cx, &temp_root);
    app.update(cx, |app, cx| {
        app.open_file("reference.excalidraw", cx);
    });
    cx.run_until_parked();

    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.open_new_variable_modal(VariableCategory::General, window, cx);
        });
    });
    app.update(cx, |app, _cx| {
        let Some(Modal::NewVariable(state)) = app.modal.as_mut() else {
            panic!("expected new variable modal");
        };
        state.set_kind_queue(true);
        state.name = TextField::new("jobs");
        state.queue_element = TextField::new("JobRequest");
        state.capacity = TextField::new("8");
        assert!(state.value_status().unwrap().contains("onFull error"));
        assert!(state.can_submit(&[]));
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.submit_modal(window, cx));
    });
    app.read_with(cx, |app, _| {
        assert!(app.modal.is_none());
        let graph = app.active_graph().unwrap();
        let variable = graph.variables.iter().find(|v| v.name == "jobs").unwrap();
        assert_eq!(variable.data_type, "queue<JobRequest>");
        assert_eq!(variable.kind.as_deref(), Some("queue"));
        assert_eq!(variable.capacity, Some(8));
        assert_eq!(variable.on_full.as_deref(), Some("error"));
        assert_eq!(
            crate::variable_modal::variable_type_display(variable),
            "queue<JobRequest>"
        );
    });
    let vars_path = temp_root.join("reference.vars");
    let vars = std::fs::read_to_string(&vars_path).unwrap();
    assert!(vars.contains("\"type\": \"queue<JobRequest>\""));
    assert!(vars.contains("\"onFull\": \"error\""));
    assert!(!vars.contains("wait"));

    // Edit/rename the queue variable through the shared modal.
    let original_id = app.read_with(cx, |app, _| {
        app.active_graph()
            .unwrap()
            .variables
            .iter()
            .find(|v| v.name == "jobs")
            .unwrap()
            .id
            .clone()
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| {
            app.open_edit_variable_modal("jobs", window, cx);
        });
    });
    app.update(cx, |app, _cx| {
        let Some(Modal::NewVariable(state)) = app.modal.as_mut() else {
            panic!("expected edit variable modal");
        };
        assert!(state.kind_queue);
        assert_eq!(state.queue_element.value, "JobRequest");
        assert_eq!(state.capacity.value, "8");
        state.name = TextField::new("requests");
        state.capacity = TextField::new("32");
    });
    cx.update(|window, cx| {
        app.update(cx, |app, cx| app.submit_modal(window, cx));
    });
    app.read_with(cx, |app, _| {
        let graph = app.active_graph().unwrap();
        assert!(!graph.variables.iter().any(|v| v.name == "jobs"));
        let variable = graph
            .variables
            .iter()
            .find(|v| v.name == "requests")
            .unwrap();
        assert_eq!(variable.id, original_id);
        assert_eq!(variable.data_type, "queue<JobRequest>");
        assert_eq!(variable.capacity, Some(32));
    });
    let vars = std::fs::read_to_string(&vars_path).unwrap();
    assert!(vars.contains("\"requests\""));
    assert!(!vars.contains("\"jobs\""));

    // Invocation/persistent toggle hints are gone from both node modals.
    app.update(cx, |app, _cx| {
        app.modal = Some(Modal::NewNode(manual_new_node_state("fresh_node")));
    });
    app.read_with(cx, |app, _| {
        let debug = format!("{:?}", crate::hint_modal::modal_hint_entries(app)).to_lowercase();
        assert!(!debug.contains("invocation"));
        assert!(!debug.contains("persistent"));
    });
    app.update(cx, |app, _cx| {
        app.modal = Some(Modal::EditContract(Box::new(
            EditNodeContractState::from_definition(
                &app.project
                    .as_ref()
                    .unwrap()
                    .model
                    .nodes
                    .iter()
                    .find(|node| node.name == "increment")
                    .cloned()
                    .unwrap(),
            ),
        )));
    });
    app.read_with(cx, |app, _| {
        let debug = format!("{:?}", crate::hint_modal::modal_hint_entries(app)).to_lowercase();
        assert!(!debug.contains("invocation"));
        assert!(!debug.contains("stateless"));
        assert!(!debug.contains("persistent"));
    });
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui::test]
async fn palette_and_catalog_expose_new_queue_builtins_only(cx: &mut TestAppContext) {
    let builtins = saber_core::catalog::builtin_nodes();
    let names: Vec<&str> = builtins.iter().map(|node| node.name.as_str()).collect();
    assert!(names.contains(&"add_to_queue"));
    assert!(names.contains(&"close_queue"));
    for removed in [
        "queue_add",
        "queue_pop",
        "queue_wait",
        "queue_close",
        "activation",
        "callable_runner",
        "await",
    ] {
        assert!(!names.contains(&removed), "{removed} should be removed");
    }
    let add = builtins
        .iter()
        .find(|node| node.name == "add_to_queue")
        .unwrap();
    assert_eq!(add.type_params, vec!["T"]);
    assert!(
        add.inputs
            .iter()
            .any(|pin| pin.name == "queue" && pin.data_type == "queue<T>")
    );
    assert!(
        add.inputs
            .iter()
            .any(|pin| pin.name == "item" && pin.data_type == "T")
    );
    assert!(add.error.is_some());
    let close = builtins
        .iter()
        .find(|node| node.name == "close_queue")
        .unwrap();
    assert_eq!(close.type_params, vec!["T"]);
    assert!(
        close
            .inputs
            .iter()
            .any(|pin| pin.name == "queue" && pin.data_type == "queue<T>")
    );

    let (app, cx) = cx.add_window_view(|_window, cx| SaberApp::new(cx));
    focus_app(&app, cx);
    cx.run_until_parked();
    app.read_with(cx, |app, _| {
        let palette: Vec<String> = app
            .palette_definitions("queue")
            .into_iter()
            .map(|definition| definition.name)
            .collect();
        assert!(
            palette.iter().any(|name| name == "add_to_queue"),
            "{palette:?}"
        );
        assert!(
            palette.iter().any(|name| name == "close_queue"),
            "{palette:?}"
        );
        assert!(!palette.iter().any(|name| name == "queue_add"
            || name == "queue_pop"
            || name == "queue_wait"
            || name == "queue_close"));
    });
}
