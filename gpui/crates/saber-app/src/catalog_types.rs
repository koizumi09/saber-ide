//! Structured editing helpers for top-level catalog `types` declarations.
//!
//! The visual Types editor is UI sugar over the existing JSON document in
//! `CatalogState::doc`: every action mutates `doc` directly so raw JSON
//! switching, dirty tracking, and serialization preservation keep working.
//! Declarations live in the schema-v1 `types` object keyed by type name.

use super::*;
use saber_core::model::TypeDeclKind;
use serde_json::{Map, Value, json};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CatalogTypeField {
    Name,
    Kind,
    TypeParams,
    AliasType,
    FieldName(usize),
    FieldType(usize),
    VariantName(usize),
    VariantFieldName(usize, usize),
    VariantFieldType(usize, usize),
}

pub(crate) fn split_list(text: &str) -> Vec<String> {
    text.split(|ch: char| ch == ',' || ch.is_whitespace())
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_string)
        .collect()
}

fn next_unique_name(existing: &[String], base: &str) -> String {
    let mut number = 1usize;
    loop {
        let candidate = if number == 1 {
            base.to_string()
        } else {
            format!("{base}{number}")
        };
        if !existing.iter().any(|name| name == &candidate) {
            return candidate;
        }
        number += 1;
    }
}

impl CatalogState {
    pub(crate) fn type_names(&self) -> Vec<String> {
        self.doc
            .get("types")
            .and_then(Value::as_object)
            .map(|types| types.keys().cloned().collect())
            .unwrap_or_default()
    }

    pub(crate) fn type_value(&self, name: &str) -> Option<&Value> {
        self.doc.get("types")?.get(name)
    }

    pub(crate) fn type_value_at(&self, index: usize) -> Option<&Value> {
        let name = self.type_names().get(index)?.clone();
        self.type_value(&name)
    }

    fn type_entry_mut(&mut self, index: usize) -> Option<&mut Map<String, Value>> {
        let name = self.type_names().get(index)?.clone();
        self.doc.get_mut("types")?.get_mut(&name)?.as_object_mut()
    }

    fn rebuild_types(&mut self, f: impl FnOnce(Map<String, Value>) -> Map<String, Value>) {
        let Some(root) = self.doc.as_object_mut() else {
            return;
        };
        let types = root
            .get("types")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        root.insert("types".into(), Value::Object(f(types)));
    }

    pub(crate) fn toggle_types_collapsed(&mut self) {
        self.types_collapsed = !self.types_collapsed;
    }

    pub(crate) fn add_type(&mut self, kind: TypeDeclKind) -> Option<String> {
        if self.is_fragment {
            return None;
        }
        if let Some(types) = self.doc.get("types")
            && !types.is_object()
        {
            return None;
        }
        let existing = self.type_names();
        let mut name = next_unique_name(&existing, "NewType");
        while saber_core::schema::is_reserved_type_name(&name) {
            name = format!("{name}_");
        }
        let entry = match kind {
            TypeDeclKind::Record => json!({ "kind": "record", "fields": [] }),
            TypeDeclKind::Enum => json!({ "kind": "enum", "variants": [] }),
            TypeDeclKind::Alias => json!({ "kind": "alias", "type": "int" }),
        };
        let inserted = name.clone();
        let root = self.doc.as_object_mut()?;
        if !root.get("types").is_some_and(Value::is_object) {
            if root.contains_key("types") {
                return None;
            }
            root.insert("types".into(), Value::Object(Map::new()));
        }
        if let Some(types) = root.get_mut("types").and_then(Value::as_object_mut) {
            types.insert(inserted.clone(), entry);
        }
        Some(inserted)
    }

    pub(crate) fn remove_type(&mut self, index: usize) {
        let names = self.type_names();
        let Some(name) = names.get(index) else {
            return;
        };
        let name = name.clone();
        let Some(root) = self.doc.as_object_mut() else {
            return;
        };
        let mut remove_key = false;
        if let Some(types) = root.get_mut("types").and_then(Value::as_object_mut) {
            types.remove(&name);
            remove_key = types.is_empty();
        }
        if remove_key {
            root.remove("types");
        }
        self.clamp_type_focus();
    }

    fn clamp_type_focus(&mut self) {
        if let Some(CatalogFocus::Type { index, .. }) = self.focus
            && index >= self.type_names().len()
        {
            self.focus = None;
        }
    }

    pub(crate) fn move_type_step(&mut self, index: usize, delta: isize) {
        let names = self.type_names();
        let Some(name) = names.get(index).cloned() else {
            return;
        };
        let target = index as isize + delta;
        if target < 0 || target as usize >= names.len() {
            return;
        }
        let target_name = names[target as usize].clone();
        self.rebuild_types(move |types| {
            let entries: Vec<(String, Value)> = types.into_iter().collect();
            let Some(from_index) = entries.iter().position(|(key, _)| key == &name) else {
                return entries.into_iter().collect();
            };
            let Some(to_index) = entries.iter().position(|(key, _)| key == &target_name) else {
                return entries.into_iter().collect();
            };
            let mut reordered = entries;
            let moved = reordered.remove(from_index);
            reordered.insert(to_index, moved);
            reordered.into_iter().collect()
        });
        self.focus = None;
    }

    pub(crate) fn set_type_kind(&mut self, index: usize, kind: TypeDeclKind) {
        let Some(entry) = self.type_entry_mut(index) else {
            return;
        };
        entry.insert("kind".into(), Value::String(kind.as_str().into()));
        match kind {
            TypeDeclKind::Record => {
                entry.remove("variants");
                entry.remove("type");
                if !entry.contains_key("fields") {
                    entry.insert("fields".into(), Value::Array(Vec::new()));
                }
            }
            TypeDeclKind::Enum => {
                entry.remove("fields");
                entry.remove("type");
                if !entry.contains_key("variants") {
                    entry.insert("variants".into(), Value::Array(Vec::new()));
                }
            }
            TypeDeclKind::Alias => {
                entry.remove("fields");
                entry.remove("variants");
                if !entry.contains_key("type") {
                    entry.insert("type".into(), Value::String("int".into()));
                }
            }
        }
        self.focus = None;
    }

    pub(crate) fn cycle_type_kind(&mut self, index: usize, backwards: bool) {
        let preserve_kind_focus = matches!(
            self.focus,
            Some(CatalogFocus::Type {
                index: focused,
                field: CatalogTypeField::Kind,
            }) if focused == index
        );
        let current = self
            .type_value_at(index)
            .and_then(|entry| entry.get("kind"))
            .and_then(Value::as_str)
            .unwrap_or("record");
        let order = ["record", "enum", "alias"];
        let position = order.iter().position(|kind| *kind == current).unwrap_or(0);
        let next = if backwards {
            (position + order.len() - 1) % order.len()
        } else {
            (position + 1) % order.len()
        };
        let kind = match order[next] {
            "enum" => TypeDeclKind::Enum,
            "alias" => TypeDeclKind::Alias,
            _ => TypeDeclKind::Record,
        };
        self.set_type_kind(index, kind);
        if preserve_kind_focus {
            self.focus = Some(CatalogFocus::Type {
                index,
                field: CatalogTypeField::Kind,
            });
        }
    }

    pub(crate) fn type_field_value(&self, index: usize, field: &CatalogTypeField) -> String {
        match field {
            CatalogTypeField::Name => self.type_names().get(index).cloned().unwrap_or_default(),
            CatalogTypeField::Kind => self
                .type_value_at(index)
                .and_then(|entry| entry.get("kind"))
                .and_then(Value::as_str)
                .unwrap_or("record")
                .to_string(),
            CatalogTypeField::TypeParams => type_params_text(self.type_value_at(index)),
            CatalogTypeField::AliasType => self
                .type_value_at(index)
                .and_then(|entry| entry.get("type"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            CatalogTypeField::FieldName(field_index) => self
                .type_value_at(index)
                .and_then(|entry| entry.get("fields"))
                .and_then(Value::as_array)
                .and_then(|fields| fields.get(*field_index))
                .and_then(|field| field.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            CatalogTypeField::FieldType(field_index) => self
                .type_value_at(index)
                .and_then(|entry| entry.get("fields"))
                .and_then(Value::as_array)
                .and_then(|fields| fields.get(*field_index))
                .and_then(|field| field.get("type"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            CatalogTypeField::VariantName(variant_index) => self
                .type_value_at(index)
                .and_then(|entry| entry.get("variants"))
                .and_then(Value::as_array)
                .and_then(|variants| variants.get(*variant_index))
                .and_then(|variant| variant.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            CatalogTypeField::VariantFieldName(variant_index, field_index) => self
                .type_value_at(index)
                .and_then(|entry| entry.get("variants"))
                .and_then(Value::as_array)
                .and_then(|variants| variants.get(*variant_index))
                .and_then(|variant| variant.get("fields"))
                .and_then(Value::as_array)
                .and_then(|fields| fields.get(*field_index))
                .and_then(|field| field.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            CatalogTypeField::VariantFieldType(variant_index, field_index) => self
                .type_value_at(index)
                .and_then(|entry| entry.get("variants"))
                .and_then(Value::as_array)
                .and_then(|variants| variants.get(*variant_index))
                .and_then(|variant| variant.get("fields"))
                .and_then(Value::as_array)
                .and_then(|fields| fields.get(*field_index))
                .and_then(|field| field.get("type"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
        }
    }

    pub(crate) fn apply_type_focus_field(
        &mut self,
        index: usize,
        field: &CatalogTypeField,
        value: &str,
    ) {
        match field {
            CatalogTypeField::Name => self.rename_type(index, value),
            CatalogTypeField::Kind => {}
            CatalogTypeField::TypeParams => {
                let Some(entry) = self.type_entry_mut(index) else {
                    return;
                };
                let params = split_list(value);
                if params.is_empty() {
                    entry.remove("typeParams");
                } else {
                    entry.insert("typeParams".into(), json!(params));
                }
            }
            CatalogTypeField::AliasType => {
                if let Some(entry) = self.type_entry_mut(index) {
                    entry.insert("type".into(), Value::String(value.to_string()));
                }
            }
            CatalogTypeField::FieldName(field_index) => {
                self.update_type_field(index, None, *field_index, |field| {
                    field.insert("name".into(), Value::String(value.to_string()));
                });
            }
            CatalogTypeField::FieldType(field_index) => {
                self.update_type_field(index, None, *field_index, |field| {
                    field.insert("type".into(), Value::String(value.to_string()));
                });
            }
            CatalogTypeField::VariantName(variant_index) => {
                if let Some(entry) = self.type_entry_mut(index)
                    && let Some(variant) = entry
                        .get_mut("variants")
                        .and_then(Value::as_array_mut)
                        .and_then(|variants| variants.get_mut(*variant_index))
                        .and_then(Value::as_object_mut)
                {
                    variant.insert("name".into(), Value::String(value.to_string()));
                }
            }
            CatalogTypeField::VariantFieldName(variant_index, field_index) => {
                self.update_type_field(index, Some(*variant_index), *field_index, |field| {
                    field.insert("name".into(), Value::String(value.to_string()));
                });
            }
            CatalogTypeField::VariantFieldType(variant_index, field_index) => {
                self.update_type_field(index, Some(*variant_index), *field_index, |field| {
                    field.insert("type".into(), Value::String(value.to_string()));
                });
            }
        }
    }

    fn update_type_field(
        &mut self,
        type_index: usize,
        variant_index: Option<usize>,
        field_index: usize,
        f: impl FnOnce(&mut Map<String, Value>),
    ) {
        let Some(entry) = self.type_entry_mut(type_index) else {
            return;
        };
        let fields = match variant_index {
            None => entry.get_mut("fields").and_then(Value::as_array_mut),
            Some(variant_index) => entry
                .get_mut("variants")
                .and_then(Value::as_array_mut)
                .and_then(|variants| variants.get_mut(variant_index))
                .and_then(|variant| variant.get_mut("fields"))
                .and_then(Value::as_array_mut),
        };
        if let Some(field) = fields
            .and_then(|fields| fields.get_mut(field_index))
            .and_then(Value::as_object_mut)
        {
            f(field);
        }
    }

    fn rename_type(&mut self, index: usize, new_name: &str) {
        let names = self.type_names();
        let Some(old_name) = names.get(index).cloned() else {
            return;
        };
        if old_name == new_name {
            return;
        }
        if names
            .iter()
            .enumerate()
            .any(|(other_index, name)| other_index != index && name == new_name)
        {
            // Never overwrite another declaration while the user is typing;
            // the field keeps the typed text until it becomes unique.
            return;
        }
        let new_name = new_name.to_string();
        self.rebuild_types(move |types| {
            let mut next = Map::new();
            for (position, (key, value)) in types.into_iter().enumerate() {
                let key = if position == index {
                    new_name.clone()
                } else {
                    key
                };
                next.insert(key, value);
            }
            next
        });
    }

    fn type_fields_mut(
        &mut self,
        type_index: usize,
        variant_index: Option<usize>,
        create: bool,
    ) -> Option<&mut Vec<Value>> {
        let entry = self.type_entry_mut(type_index)?;
        let holder = match variant_index {
            None => entry,
            Some(variant_index) => entry
                .get_mut("variants")
                .and_then(Value::as_array_mut)
                .and_then(|variants| variants.get_mut(variant_index))
                .and_then(Value::as_object_mut)?,
        };
        if create && !holder.contains_key("fields") {
            holder.insert("fields".into(), Value::Array(Vec::new()));
        }
        holder.get_mut("fields").and_then(Value::as_array_mut)
    }

    fn fields_immutable(
        &self,
        type_index: usize,
        variant_index: Option<usize>,
    ) -> Option<&Vec<Value>> {
        let entry = self.type_value_at(type_index)?;
        let holder = match variant_index {
            None => entry,
            Some(variant_index) => entry
                .get("variants")
                .and_then(Value::as_array)
                .and_then(|variants| variants.get(variant_index))?,
        };
        holder.get("fields").and_then(Value::as_array)
    }

    pub(crate) fn add_type_field(&mut self, type_index: usize, variant_index: Option<usize>) {
        let existing: Vec<String> = self
            .fields_immutable(type_index, variant_index)
            .map(|fields| {
                fields
                    .iter()
                    .filter_map(|field| field.get("name").and_then(Value::as_str))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let name = next_unique_name(&existing, "field");
        let Some(fields) = self.type_fields_mut(type_index, variant_index, true) else {
            return;
        };
        fields.push(json!({ "name": name, "type": "int" }));
    }

    pub(crate) fn remove_type_field(
        &mut self,
        type_index: usize,
        variant_index: Option<usize>,
        field_index: usize,
    ) {
        let Some(fields) = self.type_fields_mut(type_index, variant_index, false) else {
            return;
        };
        if field_index >= fields.len() {
            return;
        }
        fields.remove(field_index);
        let variant_now_unit = variant_index.is_some() && fields.is_empty();
        if variant_now_unit {
            // Unit variants omit `fields` entirely.
            if let Some(entry) = self.type_entry_mut(type_index)
                && let Some(variants) = entry.get_mut("variants").and_then(Value::as_array_mut)
                && let Some(variant) = variant_index.and_then(|index| variants.get_mut(index))
                && let Some(variant) = variant.as_object_mut()
            {
                variant.remove("fields");
            }
        }
    }

    pub(crate) fn move_type_field(
        &mut self,
        type_index: usize,
        variant_index: Option<usize>,
        field_index: usize,
        delta: isize,
    ) {
        let Some(fields) = self.type_fields_mut(type_index, variant_index, false) else {
            return;
        };
        let target = field_index as isize + delta;
        if target < 0 || target as usize >= fields.len() {
            return;
        }
        fields.swap(field_index, target as usize);
    }

    pub(crate) fn add_type_variant(&mut self, type_index: usize) {
        let existing: Vec<String> = self
            .type_value_at(type_index)
            .and_then(|entry| entry.get("variants"))
            .and_then(Value::as_array)
            .map(|variants| {
                variants
                    .iter()
                    .filter_map(|variant| variant.get("name").and_then(Value::as_str))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let name = next_unique_name(&existing, "Variant");
        let Some(entry) = self.type_entry_mut(type_index) else {
            return;
        };
        if !entry.contains_key("variants") {
            entry.insert("variants".into(), Value::Array(Vec::new()));
        }
        if let Some(variants) = entry.get_mut("variants").and_then(Value::as_array_mut) {
            // Unit variants omit `fields`.
            variants.push(json!({ "name": name }));
        }
    }

    pub(crate) fn remove_type_variant(&mut self, type_index: usize, variant_index: usize) {
        let Some(entry) = self.type_entry_mut(type_index) else {
            return;
        };
        if let Some(variants) = entry.get_mut("variants").and_then(Value::as_array_mut)
            && variant_index < variants.len()
        {
            variants.remove(variant_index);
        }
    }

    pub(crate) fn move_type_variant(
        &mut self,
        type_index: usize,
        variant_index: usize,
        delta: isize,
    ) {
        let Some(entry) = self.type_entry_mut(type_index) else {
            return;
        };
        let Some(variants) = entry.get_mut("variants").and_then(Value::as_array_mut) else {
            return;
        };
        let target = variant_index as isize + delta;
        if target < 0 || target as usize >= variants.len() {
            return;
        }
        variants.swap(variant_index, target as usize);
    }
}

fn type_params_text(entry: Option<&Value>) -> String {
    entry
        .and_then(|entry| entry.get("typeParams"))
        .and_then(Value::as_array)
        .map(|params| {
            params
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default()
}
