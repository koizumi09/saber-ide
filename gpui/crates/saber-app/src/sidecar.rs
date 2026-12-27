use super::*;
use serde_json::Value;

/// Shared visual/raw document state for JSON sidecar editors.
#[derive(Clone, Debug)]
pub(crate) struct SidecarDocument {
    pub mode: CatalogViewMode,
    pub doc: Value,
    pub saved_doc: Option<Value>,
    pub raw: TextState,
    pub load_error: Option<String>,
}

impl SidecarDocument {
    pub(crate) fn new(raw_text: &str, parse: impl Fn(&str) -> Result<Value, String>) -> Self {
        let raw = TextState::new(raw_text.to_string(), raw_text.to_string());
        match parse(raw_text) {
            Ok(doc) => Self {
                mode: CatalogViewMode::Visual,
                doc: doc.clone(),
                saved_doc: Some(doc),
                raw,
                load_error: None,
            },
            Err(error) => Self {
                mode: CatalogViewMode::Raw,
                doc: Value::Object(Default::default()),
                saved_doc: None,
                raw,
                load_error: Some(format!(
                    "{error} — edit the JSON and switch back to Visual when valid."
                )),
            },
        }
    }

    pub(crate) fn is_dirty(&self) -> bool {
        match self.mode {
            CatalogViewMode::Visual => self.saved_doc.as_ref() != Some(&self.doc),
            CatalogViewMode::Raw => self.raw.content != self.raw.saved_content,
        }
    }

    pub(crate) fn serialized_doc(&self) -> String {
        match serde_json::to_string_pretty(&self.doc) {
            Ok(text) => format!("{text}\n"),
            Err(_) => "{}\n".into(),
        }
    }

    pub(crate) fn current_content(&self) -> String {
        match self.mode {
            CatalogViewMode::Visual => self.serialized_doc(),
            CatalogViewMode::Raw => self.raw.content.clone(),
        }
    }

    pub(crate) fn set_mode(
        &mut self,
        mode: CatalogViewMode,
        parse: impl Fn(&str) -> Result<Value, String>,
    ) -> Result<(), String> {
        if self.mode == mode {
            return Ok(());
        }
        match mode {
            CatalogViewMode::Raw => {
                if self.doc != self.saved_doc.clone().unwrap_or(Value::Null) {
                    self.raw.content = self.serialized_doc();
                    self.raw.saved_content = self
                        .saved_doc
                        .as_ref()
                        .map(|doc| {
                            serde_json::to_string_pretty(doc)
                                .map(|text| format!("{text}\n"))
                                .unwrap_or_default()
                        })
                        .unwrap_or_default();
                    self.raw.cursor = self.raw.content.len();
                    self.raw.anchor = self.raw.cursor;
                }
                self.mode = CatalogViewMode::Raw;
                Ok(())
            }
            CatalogViewMode::Visual => {
                let doc = parse(&self.raw.content)?;
                self.doc = doc;
                self.saved_doc = if self.raw.content == self.raw.saved_content {
                    Some(self.doc.clone())
                } else {
                    parse(&self.raw.saved_content).ok()
                };
                self.load_error = None;
                self.mode = CatalogViewMode::Visual;
                Ok(())
            }
        }
    }

    pub(crate) fn mark_saved(
        &mut self,
        content: String,
        parse: impl Fn(&str) -> Result<Value, String>,
    ) {
        match self.mode {
            CatalogViewMode::Visual => {
                self.saved_doc = Some(self.doc.clone());
                self.raw.content = content.clone();
                self.raw.saved_content = content;
                self.raw.cursor = self.raw.content.len();
                self.raw.anchor = self.raw.cursor;
            }
            CatalogViewMode::Raw => {
                self.raw.saved_content = content.clone();
                if let Ok(doc) = parse(&content) {
                    self.doc = doc.clone();
                    self.saved_doc = Some(doc);
                } else {
                    self.saved_doc = None;
                }
            }
        }
    }
}

pub(crate) fn parse_signals_visual_document(text: &str) -> Result<Value, String> {
    let mut parsed: Value =
        serde_json::from_str(text).map_err(|error| format!("Invalid .signals JSON: {error}"))?;
    let Some(root) = parsed.as_object_mut() else {
        return Err("A .signals sidecar must be a JSON object.".into());
    };
    match root.get("signals") {
        Some(Value::Array(_)) => Ok(parsed),
        None | Some(Value::Null) => {
            root.insert("signals".into(), Value::Array(Vec::new()));
            Ok(parsed)
        }
        Some(_) => Err("A .signals sidecar's 'signals' field must be an array.".into()),
    }
}

pub(crate) fn parse_tests_visual_document(text: &str) -> Result<Value, String> {
    let mut parsed: Value =
        serde_json::from_str(text).map_err(|error| format!("Invalid .tests JSON: {error}"))?;
    let Some(root) = parsed.as_object_mut() else {
        return Err("A .tests sidecar must be a JSON object.".into());
    };
    match root.get("nodes") {
        Some(Value::Object(_)) => Ok(parsed),
        None | Some(Value::Null) => {
            root.insert(
                "nodes".into(),
                serde_json::Value::Object(Default::default()),
            );
            Ok(parsed)
        }
        Some(_) => Err("A .tests sidecar's 'nodes' field must be an object.".into()),
    }
}
