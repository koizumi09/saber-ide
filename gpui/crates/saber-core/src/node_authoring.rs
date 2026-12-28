//! Reusable validation/normalization helpers for node authoring UIs.
//!
//! These collect the schema-v1 semantic checks shared by the node creation,
//! contract-edit, abstract-node, and catalog-editor paths so UI code does not
//! need to reach into `catalog` internals. The compiler remains authoritative
//! for full project checking and execution.

pub use crate::catalog::{
    VALUE_CLASS_OPTIONS, cycle_value_class, normalize_effects, normalize_effects_for_exec,
    normalize_error_pin_type, normalize_invocation, parse_invocation, validate_abstract_for_kind,
    validate_effect_label, validate_invocation_for_node, validate_node_kind_conversion,
    validate_pin_value_class_for_type, validate_value_class_name,
};
pub use crate::scaffold::{
    rust_type_for_pin_type, rust_type_for_pin_type_in_context, validate_pin_type,
    validate_pin_type_for_language, validate_pin_type_for_language_in_context,
    validate_pin_type_for_node_context,
};
