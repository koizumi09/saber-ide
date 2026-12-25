//! Copy/paste snapshots for canvas nodes, internal wires, and comments.

use crate::canvas::{CanvasComment, CanvasGraph};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraphClipboard {
    pub nodes: Vec<crate::canvas::CanvasNode>,
    pub wires: Vec<crate::canvas::CanvasWire>,
    pub comments: Vec<CanvasComment>,
}

/// Copy selected nodes, their internal wires, and an optional selected comment.
pub fn copy_selection(
    graph: &CanvasGraph,
    node_ids: &[String],
    selected_wire: Option<&str>,
    selected_comment: Option<&str>,
) -> GraphClipboard {
    let selected: std::collections::HashSet<&str> = node_ids.iter().map(String::as_str).collect();
    let nodes: Vec<_> = graph
        .nodes
        .iter()
        .filter(|node| selected.contains(node.id.as_str()))
        .cloned()
        .collect();
    let wires: Vec<_> = graph
        .wires
        .iter()
        .filter(|wire| {
            selected_wire == Some(wire.id.as_str())
                || (selected.contains(wire.source_node_id.as_str())
                    && selected.contains(wire.target_node_id.as_str()))
        })
        .cloned()
        .collect();
    let comments: Vec<_> = graph
        .comments
        .iter()
        .filter(|comment| selected_comment == Some(comment.id.as_str()))
        .cloned()
        .collect();
    GraphClipboard {
        nodes,
        wires,
        comments,
    }
}

/// Paste a clipboard snapshot at an offset, remapping every entity and pin id.
/// Returns the new node ids selected after paste.
pub fn paste_clipboard(
    graph: &mut CanvasGraph,
    clipboard: &GraphClipboard,
    offset_x: f32,
    offset_y: f32,
    mut make_id: impl FnMut(&str) -> String,
) -> Vec<String> {
    let mut node_map = std::collections::HashMap::new();
    let mut pin_map = std::collections::HashMap::new();
    let mut selected = Vec::new();
    for node in &clipboard.nodes {
        let new_node_id = make_id("node");
        node_map.insert(node.id.clone(), new_node_id.clone());
        let mut clone = node.clone();
        clone.id = new_node_id.clone();
        clone.x += offset_x;
        clone.y += offset_y;
        for pin in &mut clone.pins {
            let new_pin_id = make_id("pin");
            pin_map.insert((node.id.clone(), pin.id.clone()), new_pin_id.clone());
            pin.id = new_pin_id;
        }
        selected.push(new_node_id);
        graph.nodes.push(clone);
    }
    for wire in &clipboard.wires {
        let (Some(source_node_id), Some(target_node_id)) = (
            node_map.get(&wire.source_node_id),
            node_map.get(&wire.target_node_id),
        ) else {
            continue;
        };
        let (Some(source_pin_id), Some(target_pin_id)) = (
            pin_map.get(&(wire.source_node_id.clone(), wire.source_pin_id.clone())),
            pin_map.get(&(wire.target_node_id.clone(), wire.target_pin_id.clone())),
        ) else {
            continue;
        };
        let mut clone = wire.clone();
        clone.id = make_id("wire");
        clone.source_node_id = source_node_id.clone();
        clone.target_node_id = target_node_id.clone();
        clone.source_pin_id = source_pin_id.clone();
        clone.target_pin_id = target_pin_id.clone();
        graph.wires.push(clone);
    }
    for comment in &clipboard.comments {
        let mut clone = comment.clone();
        clone.id = make_id("comment");
        clone.x += offset_x;
        clone.y += offset_y;
        graph.comments.push(clone);
    }
    selected
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::{CanvasNode, CanvasNodeKind, CanvasPin, PinKind, PinSide};

    fn node(id: &str, pin_id: &str) -> CanvasNode {
        CanvasNode {
            id: id.into(),
            title: "node".into(),
            kind: CanvasNodeKind::Builtin,
            definition: None,
            pins: vec![CanvasPin {
                id: pin_id.into(),
                kind: PinKind::Data,
                side: PinSide::Output,
                label: Some("out".into()),
                data_type: Some("int".into()),
                is_error: false,
                ordinal: 0,
            }],
            x: 10.0,
            y: 20.0,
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
    fn copy_paste_remaps_nodes_wires_and_comments() {
        let mut graph = CanvasGraph::default();
        graph.nodes.push(node("a", "pa"));
        graph.nodes.push(node("b", "pb"));
        graph.wires.push(crate::canvas::CanvasWire {
            id: "w".into(),
            source_node_id: "a".into(),
            source_pin_id: "pa".into(),
            target_node_id: "b".into(),
            target_pin_id: "pb".into(),
            kind: PinKind::Data,
            is_error: false,
            data_type: Some("int".into()),
            waypoints: Vec::new(),
            style: crate::canvas::WireStyle::Straight,
        });
        graph.comments.push(CanvasComment {
            id: "c".into(),
            kind: "label".into(),
            text: "# note".into(),
            x: 1.0,
            y: 2.0,
            width: 100.0,
            height: 40.0,
            stroke_color: None,
            background_color: None,
            stick_to_nodes: false,
        });
        let clip = copy_selection(&graph, &["a".into(), "b".into()], None, Some("c"));
        assert_eq!(clip.nodes.len(), 2);
        assert_eq!(clip.wires.len(), 1);
        assert_eq!(clip.comments.len(), 1);
        let mut counter = 0usize;
        let pasted = paste_clipboard(&mut graph, &clip, 30.0, 40.0, |prefix| {
            counter += 1;
            format!("{prefix}-{counter}")
        });
        assert_eq!(pasted.len(), 2);
        assert_eq!(graph.nodes.len(), 4);
        let a2 = graph.nodes.iter().find(|n| n.id == pasted[0]).unwrap();
        assert_eq!(a2.x, 40.0);
        assert_eq!(a2.y, 60.0);
        assert_ne!(a2.pins[0].id, "pa");
        assert_eq!(graph.wires.len(), 2);
        let w2 = &graph.wires[1];
        assert_eq!(w2.source_node_id, pasted[0]);
        assert_eq!(w2.target_node_id, pasted[1]);
        assert_eq!(w2.source_pin_id, a2.pins[0].id);
        assert_eq!(graph.comments.len(), 2);
        assert_eq!(graph.comments[1].x, 31.0);
        assert_eq!(graph.comments[1].y, 42.0);
    }
}
