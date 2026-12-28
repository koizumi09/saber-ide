//! Pure Saber IDE domain logic: canvas model, layout, routing, Excalidraw
//! persistence, catalog/type handling, and validation. No UI or IO lives here.

pub mod abstract_node;
pub mod agent_node;
pub mod canvas;
pub mod catalog;
pub mod clipboard;
pub mod comments;
pub mod contract_sync;
pub mod diagnostics;
pub mod edge_path;
pub mod excalidraw;
pub mod format;
pub mod graph_file;
pub mod graph_node;
pub mod graph_signals;
pub mod graph_vars;
pub mod history;
pub mod intrinsics;
mod json;
pub mod keybindings;
pub mod literals;
pub mod model;
pub mod navigation;
pub mod node_authoring;
pub mod node_contract;
pub mod node_edit;
pub mod node_rename;
pub mod order;
pub mod report;
pub mod scaffold;
pub mod schema;
pub mod script_contract;
pub mod tests_file;
pub mod validation;
pub mod wiring;
