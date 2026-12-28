//! JSON helpers shared by catalog and built-in catalog parsing.

use std::collections::BTreeSet;

/// Parse a JSON document, rejecting duplicate object keys at any depth so the
/// last value does not silently win.
pub(crate) fn reject_duplicate_keys(text: &str) -> Result<(), serde_json::Error> {
    serde_json::from_str::<DuplicateKeyCheck>(text).map(|_| ())
}

struct DuplicateKeyCheck;

impl<'de> serde::Deserialize<'de> for DuplicateKeyCheck {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct CheckVisitor;

        impl<'de> serde::de::Visitor<'de> for CheckVisitor {
            type Value = DuplicateKeyCheck;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("any JSON value")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: serde::de::MapAccess<'de>,
            {
                let mut seen: BTreeSet<String> = BTreeSet::new();
                while let Some(key) = map.next_key::<String>()? {
                    if !seen.insert(key.clone()) {
                        return Err(serde::de::Error::custom(format!("duplicate key '{key}'")));
                    }
                    let _ = map.next_value::<DuplicateKeyCheck>()?;
                }
                Ok(DuplicateKeyCheck)
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: serde::de::SeqAccess<'de>,
            {
                while seq.next_element::<DuplicateKeyCheck>()?.is_some() {}
                Ok(DuplicateKeyCheck)
            }

            fn visit_bool<E>(self, _: bool) -> Result<Self::Value, E> {
                Ok(DuplicateKeyCheck)
            }
            fn visit_i64<E>(self, _: i64) -> Result<Self::Value, E> {
                Ok(DuplicateKeyCheck)
            }
            fn visit_u64<E>(self, _: u64) -> Result<Self::Value, E> {
                Ok(DuplicateKeyCheck)
            }
            fn visit_f64<E>(self, _: f64) -> Result<Self::Value, E> {
                Ok(DuplicateKeyCheck)
            }
            fn visit_str<E>(self, _: &str) -> Result<Self::Value, E> {
                Ok(DuplicateKeyCheck)
            }
            fn visit_string<E>(self, _: String) -> Result<Self::Value, E> {
                Ok(DuplicateKeyCheck)
            }
            fn visit_unit<E>(self) -> Result<Self::Value, E> {
                Ok(DuplicateKeyCheck)
            }
            fn visit_none<E>(self) -> Result<Self::Value, E> {
                Ok(DuplicateKeyCheck)
            }
            fn visit_some<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
            where
                D: serde::Deserializer<'de>,
            {
                <DuplicateKeyCheck as serde::Deserialize>::deserialize(deserializer)
            }
        }

        deserializer.deserialize_any(CheckVisitor)
    }
}
