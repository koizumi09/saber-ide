//! Keyboard binding model mirrored from `src/lib/keybindings.ts`.

use serde_json::Value;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeybindingScope {
    Global,
    Graph,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeybindingActionDefinition {
    pub id: &'static str,
    pub label: &'static str,
    pub group: &'static str,
    pub scope: KeybindingScope,
    pub default_binding: &'static str,
}

pub const KEYBINDING_ACTIONS: &[KeybindingActionDefinition] = &[
    KeybindingActionDefinition {
        id: "newCatalogNode",
        label: "New catalog node",
        group: "Project",
        scope: KeybindingScope::Global,
        default_binding: "n",
    },
    KeybindingActionDefinition {
        id: "newGraph",
        label: "New graph",
        group: "Project",
        scope: KeybindingScope::Global,
        default_binding: "g",
    },
    KeybindingActionDefinition {
        id: "hintSections",
        label: "Jump to section hints",
        group: "Navigation",
        scope: KeybindingScope::Global,
        default_binding: "Alt+s",
    },
    KeybindingActionDefinition {
        id: "insertNode",
        label: "Insert node at cursor",
        group: "Canvas",
        scope: KeybindingScope::Graph,
        default_binding: "a",
    },
    KeybindingActionDefinition {
        id: "wireSelected",
        label: "Wire selected nodes in order",
        group: "Canvas",
        scope: KeybindingScope::Graph,
        default_binding: "w",
    },
    KeybindingActionDefinition {
        id: "selectNodes",
        label: "Search and select nodes",
        group: "Selection",
        scope: KeybindingScope::Graph,
        default_binding: "s",
    },
    KeybindingActionDefinition {
        id: "navigateLeft",
        label: "Focus node to the left",
        group: "Navigation",
        scope: KeybindingScope::Graph,
        default_binding: "h",
    },
    KeybindingActionDefinition {
        id: "navigateDown",
        label: "Focus node below",
        group: "Navigation",
        scope: KeybindingScope::Graph,
        default_binding: "j",
    },
    KeybindingActionDefinition {
        id: "navigateUp",
        label: "Focus node above",
        group: "Navigation",
        scope: KeybindingScope::Graph,
        default_binding: "k",
    },
    KeybindingActionDefinition {
        id: "navigateRight",
        label: "Focus node to the right",
        group: "Navigation",
        scope: KeybindingScope::Graph,
        default_binding: "l",
    },
    KeybindingActionDefinition {
        id: "moveLeft",
        label: "Move selection left",
        group: "Movement",
        scope: KeybindingScope::Graph,
        default_binding: "Ctrl+h",
    },
    KeybindingActionDefinition {
        id: "moveDown",
        label: "Move selection down",
        group: "Movement",
        scope: KeybindingScope::Graph,
        default_binding: "Ctrl+j",
    },
    KeybindingActionDefinition {
        id: "moveUp",
        label: "Move selection up",
        group: "Movement",
        scope: KeybindingScope::Graph,
        default_binding: "Ctrl+k",
    },
    KeybindingActionDefinition {
        id: "moveRight",
        label: "Move selection right",
        group: "Movement",
        scope: KeybindingScope::Graph,
        default_binding: "Ctrl+l",
    },
    KeybindingActionDefinition {
        id: "firstSelected",
        label: "Select first selected node",
        group: "Selection",
        scope: KeybindingScope::Graph,
        default_binding: "[",
    },
    KeybindingActionDefinition {
        id: "lastSelected",
        label: "Select last selected node",
        group: "Selection",
        scope: KeybindingScope::Graph,
        default_binding: "]",
    },
    KeybindingActionDefinition {
        id: "addLabelComment",
        label: "Add free comment at cursor",
        group: "Comments",
        scope: KeybindingScope::Graph,
        default_binding: "c",
    },
    KeybindingActionDefinition {
        id: "addAreaComment",
        label: "Add area comment around selection",
        group: "Comments",
        scope: KeybindingScope::Graph,
        default_binding: "Shift+C",
    },
];

pub const RESERVED_BINDINGS: &[&str] = &[
    "Escape",
    "Tab",
    "Delete",
    "Backspace",
    "Ctrl+s",
    "Ctrl+Shift+z",
    "Ctrl+y",
    "Ctrl+Enter",
    "F5",
    "Ctrl+a",
];

const MODIFIER_ORDER: [&str; 4] = ["Ctrl", "Alt", "Shift", "Meta"];

fn normalize_modifier(token: &str) -> Option<&'static str> {
    match token.trim().to_ascii_lowercase().as_str() {
        "ctrl" | "control" => Some("Ctrl"),
        "alt" | "option" => Some("Alt"),
        "shift" => Some("Shift"),
        "meta" | "cmd" | "command" => Some("Meta"),
        _ => None,
    }
}

fn normalize_key_token(token: &str) -> String {
    if token.chars().count() == 1 {
        return token.to_ascii_lowercase();
    }
    match token.to_ascii_lowercase().as_str() {
        "esc" => "Escape".into(),
        "space" | "spacebar" => "Space".into(),
        "del" => "Delete".into(),
        "return" => "Enter".into(),
        "up" => "ArrowUp".into(),
        "down" => "ArrowDown".into(),
        "left" => "ArrowLeft".into(),
        "right" => "ArrowRight".into(),
        _ => token.to_string(),
    }
}

pub fn normalize_binding(raw: &str) -> String {
    let tokens: Vec<&str> = raw
        .split('+')
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .collect();
    if tokens.is_empty() {
        return String::new();
    }
    let mut modifiers: HashSet<&'static str> = HashSet::new();
    let mut key = String::new();
    for token in tokens {
        if let Some(modifier) = normalize_modifier(token) {
            modifiers.insert(modifier);
        } else {
            key = normalize_key_token(token);
        }
    }
    if key.is_empty() {
        return String::new();
    }
    let mut parts: Vec<String> = Vec::new();
    for modifier in MODIFIER_ORDER {
        if modifiers.contains(modifier) {
            parts.push(modifier.to_string());
        }
    }
    parts.push(key);
    parts.join("+")
}

pub fn default_keybindings() -> HashMap<String, String> {
    KEYBINDING_ACTIONS
        .iter()
        .map(|action| {
            (
                action.id.to_string(),
                normalize_binding(action.default_binding),
            )
        })
        .collect()
}

pub fn is_reserved_binding(binding: &str) -> bool {
    let normalized = normalize_binding(binding);
    RESERVED_BINDINGS
        .iter()
        .any(|reserved| normalize_binding(reserved) == normalized)
}

pub fn validate_binding(
    bindings: &HashMap<String, String>,
    action_id: &str,
    binding: &str,
) -> Option<String> {
    let normalized = normalize_binding(binding);
    if normalized.is_empty() {
        return Some("Binding needs a key.".into());
    }
    if is_reserved_binding(&normalized) {
        return Some(format!("{normalized} is reserved by the IDE."));
    }
    if let Some(conflict) = KEYBINDING_ACTIONS.iter().find(|action| {
        action.id != action_id
            && normalize_binding(bindings.get(action.id).map(String::as_str).unwrap_or(""))
                == normalized
    }) {
        return Some(format!(
            "{normalized} is already used by “{}”.",
            conflict.label
        ));
    }
    None
}

pub fn normalize_keybindings(raw: Option<&Value>) -> HashMap<String, String> {
    let defaults = default_keybindings();
    let mut result = defaults.clone();
    let Some(stored) = raw.and_then(Value::as_object) else {
        return result;
    };
    let mut used: HashSet<String> = HashSet::new();
    for action in KEYBINDING_ACTIONS {
        let candidate = stored
            .get(action.id)
            .and_then(Value::as_str)
            .map(normalize_binding)
            .unwrap_or_default();
        let default_binding = defaults.get(action.id).cloned().unwrap_or_default();
        if !candidate.is_empty() && !used.contains(&candidate) && !is_reserved_binding(&candidate) {
            result.insert(action.id.into(), candidate.clone());
            used.insert(candidate);
        } else if !default_binding.is_empty()
            && !used.contains(&default_binding)
            && !is_reserved_binding(&default_binding)
        {
            result.insert(action.id.into(), default_binding.clone());
            used.insert(default_binding);
        } else {
            result.insert(action.id.into(), String::new());
        }
    }
    result
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyEvent {
    pub key: String,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub meta: bool,
}

pub fn binding_from_event(event: &KeyEvent) -> Option<String> {
    if matches!(event.key.as_str(), "Control" | "Shift" | "Alt" | "Meta") {
        return None;
    }
    let mut modifiers = Vec::new();
    if event.ctrl {
        modifiers.push("Ctrl");
    }
    if event.alt {
        modifiers.push("Alt");
    }
    if event.shift {
        modifiers.push("Shift");
    }
    if event.meta {
        modifiers.push("Meta");
    }
    let key = if event.key == " " {
        "Space".into()
    } else if event.key.chars().count() == 1 {
        event.key.to_ascii_lowercase()
    } else {
        event.key.clone()
    };
    modifiers.push(&key);
    Some(modifiers.join("+"))
}

pub fn event_matches_binding(event: &KeyEvent, binding: &str, allow_extra_shift: bool) -> bool {
    let normalized = normalize_binding(binding);
    if normalized.is_empty() {
        return false;
    }
    let tokens: Vec<&str> = normalized.split('+').collect();
    let key_token = tokens[tokens.len() - 1];
    let expected: HashSet<&str> = tokens[..tokens.len() - 1].iter().copied().collect();
    if event.ctrl != expected.contains("Ctrl") {
        return false;
    }
    if event.alt != expected.contains("Alt") {
        return false;
    }
    if event.meta != expected.contains("Meta") {
        return false;
    }
    if expected.contains("Shift") {
        if !event.shift {
            return false;
        }
    } else if event.shift && !allow_extra_shift {
        return false;
    }
    let event_key = normalize_key_token(if event.key == " " {
        "Space"
    } else {
        &event.key
    });
    event_key == key_token
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn normalizes_and_validates_bindings() {
        assert_eq!(normalize_binding("shift + ctrl + z"), "Ctrl+Shift+z");
        assert_eq!(normalize_binding("esc"), "Escape");
        assert!(validate_binding(&default_keybindings(), "moveLeft", "Ctrl+s").is_some());
        assert!(validate_binding(&default_keybindings(), "moveLeft", "w").is_some());
        assert!(validate_binding(&default_keybindings(), "moveLeft", "Ctrl+m").is_none());
    }

    #[test]
    fn normalization_rejects_reserved_and_duplicate_bindings() {
        let defaults = default_keybindings();
        let mut stored = serde_json::Map::new();
        stored.insert("moveLeft".into(), json!("w"));
        stored.insert("moveRight".into(), json!("Ctrl+s"));
        let normalized = normalize_keybindings(Some(&Value::Object(stored)));
        assert_eq!(
            normalized.get("moveLeft").map(String::as_str),
            Some("Ctrl+h")
        );
        assert_eq!(
            normalized.get("moveRight").map(String::as_str),
            Some("Ctrl+l")
        );
        assert_eq!(normalized, defaults);
    }

    #[test]
    fn event_matching_supports_extra_shift() {
        let event = KeyEvent {
            key: "h".into(),
            ctrl: true,
            shift: true,
            ..Default::default()
        };
        assert!(!event_matches_binding(&event, "Ctrl+h", false));
        assert!(event_matches_binding(&event, "Ctrl+h", true));
        assert_eq!(
            binding_from_event(&KeyEvent {
                key: "H".into(),
                ctrl: true,
                shift: true,
                ..Default::default()
            }),
            Some("Ctrl+Shift+h".into())
        );
    }
}
