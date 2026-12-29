//! Unit tests for `.saber` catalog/fragment parsing and schema-v1 features.

use super::*;
use crate::model::{FileEntry, FileKind, NodeKind, TypeDeclKind};
use serde_json::json;
use std::path::PathBuf;

fn fixture_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../tests/fixtures/project")
}

#[test]
fn loads_fixture_catalog_nodes() {
    let project = load_project_from_dir(&fixture_root());
    assert!(
        project.catalog_issues.is_empty(),
        "{:?}",
        project.catalog_issues
    );
    let names: Vec<&str> = project.nodes.iter().map(|n| n.name.as_str()).collect();
    assert_eq!(
        names,
        vec!["increment", "is_negative", "is_positive", "print", "source"]
    );
    let increment = project
        .nodes
        .iter()
        .find(|node| node.name == "increment")
        .unwrap();
    assert!(increment.issues.is_empty(), "{:?}", increment.issues);
    assert_eq!(increment.exec.exec_in, 1);
    assert_eq!(increment.exec.exec_out, 1);
    assert_eq!(increment.inputs[0].name, "x");
    assert_eq!(increment.inputs[0].data_type, "int");
    assert_eq!(increment.script.as_deref(), Some("scripts/math.py"));
    assert_eq!(project.builtins.len(), 14);
    let builtin_names: Vec<&str> = project
        .builtins
        .iter()
        .map(|node| node.name.as_str())
        .collect();
    assert!(builtin_names.contains(&"add_to_queue"));
    assert!(builtin_names.contains(&"close_queue"));
    for removed in [
        "queue_add",
        "queue_pop",
        "queue_close",
        "queue_wait",
        "activation",
        "callable_runner",
        "await",
    ] {
        assert!(!builtin_names.contains(&removed), "{removed}");
    }
}

#[test]
fn parses_display_name_and_script_function_alias() {
    let parsed = parse(
        r#"{
  "nodes": {
    "increment_v2": {
      "language": "python",
      "languageVersion": "3.14",
      "script": "lib.py",
      "function": "increment",
      "displayName": "Increment by 1",
      "exec": {"in": 1, "out": 1},
      "inputs": [{"name": "x", "type": "int"}],
      "outputs": [{"name": "result", "type": "int"}]
    }
  }
}"#,
    );
    assert!(
        parsed
            .issues
            .iter()
            .all(|issue| issue.severity != Severity::Error)
    );
    let node = parsed
        .nodes
        .iter()
        .find(|node| node.name == "increment_v2")
        .expect("aliased node");
    assert!(node.issues.is_empty(), "{:?}", node.issues);
    assert_eq!(node.display_label(), "Increment by 1");
    assert_eq!(node.script_function_name(), "increment");
    assert_eq!(node.display_name.as_deref(), Some("Increment by 1"));
    assert_eq!(node.function.as_deref(), Some("increment"));

    let parsed = parse(
        r#"{
  "nodes": {
    "bad": {
      "language": "python",
      "languageVersion": "3.14",
      "script": "lib.py",
      "function": "not a function",
      "displayName": 42,
      "exec": {"in": 0, "out": 0},
      "inputs": [],
      "outputs": []
    }
  }
}"#,
    );
    let node = parsed.nodes.iter().find(|node| node.name == "bad").unwrap();
    let codes: Vec<&str> = node
        .issues
        .iter()
        .map(|issue| issue.code.as_str())
        .collect();
    assert!(codes.contains(&"invalid-function"), "{codes:?}");
    assert!(codes.contains(&"invalid-display-name"), "{codes:?}");
}

#[test]
fn loads_sibling_tests_and_reports_unknown_nodes() {
    let files = WorkspaceFiles {
        root: "/project".into(),
        entries: vec![
            FileEntry {
                relative_path: ".saber".into(),
                name: ".saber".into(),
                kind: FileKind::File,
            },
            FileEntry {
                relative_path: "scripts/math.py".into(),
                name: "math.py".into(),
                kind: FileKind::File,
            },
            FileEntry {
                relative_path: ".tests".into(),
                name: ".tests".into(),
                kind: FileKind::File,
            },
            FileEntry {
                relative_path: "scripts/extra.py".into(),
                name: "extra.py".into(),
                kind: FileKind::File,
            },
        ],
    };
    let project = load_project_model(&files, |path| {
        match path {
            ".saber" => Ok(r#"{"nodes":{"increment":{"language":"python","languageVersion":"3.14","script":"scripts/math.py","exec":{"in":1,"out":1},"inputs":[{"name":"x","type":"int"}],"outputs":[{"name":"result","type":"int"}]}}}"#.into()),
            ".tests" => Ok(r#"{"nodes":{"increment":[{"name":"adds","inputs":{"x":1},"outputs":{"result":2}}],"ghost":[]}}"#.into()),
            _ => Ok(String::new()),
        }
    });
    assert_eq!(project.test_suites.len(), 2);
    let increment = project
        .test_suites
        .iter()
        .find(|suite| suite.node_name == "increment")
        .unwrap();
    assert!(increment.issues.is_empty());
    assert_eq!(increment.cases.len(), 1);
    assert_eq!(increment.catalog_path, ".saber");
    assert!(
        project
            .catalog_issues
            .iter()
            .any(|issue| issue.message.contains("unknown node 'ghost'"))
    );
}

#[test]
fn parses_single_catalog_preserving_document_order() {
    let entries = vec![
        FileEntry {
            relative_path: "scripts/math.py".into(),
            name: "math.py".into(),
            kind: FileKind::File,
        },
        FileEntry {
            relative_path: ".saber".into(),
            name: ".saber".into(),
            kind: FileKind::File,
        },
    ];
    let raw = r#"{
  "nodes": {
    "zeta": {
      "language": "python",
      "languageVersion": "3.14",
      "script": "scripts/math.py",
      "exec": { "in": 0, "out": 0 },
      "inputs": [],
      "outputs": []
    },
    "alpha": {
      "language": "python",
      "languageVersion": "3.14",
      "script": "scripts/math.py",
      "exec": { "in": 0, "out": 0 },
      "inputs": [],
      "outputs": []
    }
  }
}"#;
    let parsed = parse_catalog_document(".saber", raw, &entries);
    assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
    let names: Vec<&str> = parsed.nodes.iter().map(|node| node.name.as_str()).collect();
    assert_eq!(names, vec!["zeta", "alpha"]);
}

fn file_entries(paths: &[&str]) -> Vec<FileEntry> {
    paths
        .iter()
        .map(|path| FileEntry {
            relative_path: (*path).to_string(),
            name: basename(path),
            kind: FileKind::File,
        })
        .collect()
}

fn script_entries() -> Vec<FileEntry> {
    let mut entries = file_entries(&[".saber", "lib.py"]);
    entries.push(FileEntry {
        relative_path: "scripts".into(),
        name: "scripts".into(),
        kind: FileKind::Dir,
    });
    entries
}

fn parse(text: &str) -> CatalogDocumentParse {
    parse_catalog_document(".saber", text, &script_entries())
}

fn issue_messages(parsed: &CatalogDocumentParse) -> String {
    let mut messages: Vec<String> = parsed.issues.iter().map(|i| i.message.clone()).collect();
    for node in &parsed.nodes {
        messages.extend(node.issues.iter().map(|i| i.message.clone()));
    }
    messages.join("\n")
}

#[test]
fn top_level_version_extensions_interfaces_and_strict_fields() {
    let absent = parse(r#"{"nodes":{}}"#);
    assert!(absent.issues.is_empty(), "{:?}", absent.issues);
    assert_eq!(absent.version, 1);

    let v1 = parse(r#"{"version":1,"nodes":{}}"#);
    assert!(v1.issues.is_empty(), "{:?}", v1.issues);
    assert_eq!(v1.version, 1);

    let v2 = parse(r#"{"version":2,"nodes":{}}"#);
    assert!(
        issue_messages(&v2).contains("catalog-version"),
        "{:?}",
        v2.issues
    );
    assert!(issue_messages(&v2).contains('2'));
    assert_eq!(v2.version, 2);

    let string_version = parse(r#"{"version":"1","nodes":{}}"#);
    assert!(issue_messages(&string_version).contains("catalog-version"));

    let typo = parse(r#"{"nodes":{},"typo":true}"#);
    assert!(issue_messages(&typo).contains("unknown field"));
    assert!(issue_messages(&typo).contains("typo"));

    let extensions = parse(r#"{"nodes":{},"extensions":{"x-experimental":{"anything":[1,2,3]}}}"#);
    assert!(extensions.issues.is_empty(), "{:?}", extensions.issues);
    assert_eq!(extensions.nodes.len(), 0);

    let bad_extensions = parse(r#"{"nodes":{},"extensions":[1,2]}"#);
    assert!(issue_messages(&bad_extensions).contains("extensions"));

    let interfaces = parse(r#"{"nodes":{},"interfaces":{}}"#);
    let interfaces_text = issue_messages(&interfaces);
    assert!(interfaces_text.contains("reserved"), "{interfaces_text}");
    assert!(interfaces_text.contains("interfaces"), "{interfaces_text}");

    let duplicate = parse(
        r#"{"nodes":{},"types":{"Point":{"kind":"record","fields":[]},"Point":{"kind":"record","fields":[]}}}"#,
    );
    let duplicate_text = issue_messages(&duplicate);
    assert!(duplicate_text.contains("duplicate"), "{duplicate_text}");
    assert!(duplicate_text.contains("Point"), "{duplicate_text}");
}

#[test]
fn parses_and_validates_nominal_types_recursively() {
    let text = r#"{
  "version": 1,
  "types": {
    "Point": {
      "kind": "record",
      "fields": [
        {"name": "x", "type": "int"},
        {"name": "y", "type": "float"}
      ]
    },
    "Pair": {
      "kind": "record",
      "typeParams": ["A", "B"],
      "fields": [
        {"name": "left", "type": "A"},
        {"name": "right", "type": "B"}
      ]
    },
    "Shape": {
      "kind": "enum",
      "variants": [
        {"name": "Empty"},
        {"name": "Circle", "fields": [{"name": "radius", "type": "float"}]}
      ]
    },
    "Score": {"kind": "alias", "type": "int"},
    "Tree": {
      "kind": "record",
      "fields": [
        {"name": "value", "type": "int"},
        {"name": "children", "type": "list<Tree>"}
      ]
    }
  },
  "nodes": {
    "use": {
      "language": "python",
      "languageVersion": "3.14",
      "script": "lib.py",
      "exec": {"in": 0, "out": 0},
      "inputs": [
        {"name": "x", "type": "Point"},
        {"name": "r", "type": "Result<Point>"},
        {"name": "tree", "type": "Tree"}
      ],
      "outputs": [
        {"name": "pair", "type": "Pair<int, string>"},
        {"name": "shape", "type": "Shape"},
        {"name": "score", "type": "Score"}
      ]
    }
  }
}"#;
    let parsed = parse(text);
    assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
    let names: Vec<&str> = parsed.types.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, vec!["Point", "Pair", "Shape", "Score", "Tree"]);
    assert_eq!(parsed.types[0].kind, TypeDeclKind::Record);
    assert_eq!(parsed.types[1].type_params, vec!["A", "B"]);
    assert_eq!(parsed.types[2].kind, TypeDeclKind::Enum);
    assert_eq!(parsed.types[2].variants[1].fields[0].name, "radius");
    assert_eq!(parsed.types[3].kind, TypeDeclKind::Alias);
    assert_eq!(parsed.types[3].alias_type.as_deref(), Some("int"));
    assert_eq!(parsed.nodes.len(), 1);
    let node = &parsed.nodes[0];
    assert!(node.issues.is_empty(), "{:?}", node.issues);
    assert_eq!(node.types.len(), 5);
    assert_eq!(node.inputs[0].data_type, "Point");
    assert_eq!(node.outputs[0].data_type, "Pair<int, string>");

    let cases: Vec<(&str, &[&str])> = vec![
        (
            r#"{"types":{"Bad":{"kind":"record","fields":[{"name":"x","type":"Missing"}]}},"nodes":{}}"#,
            &["types.Bad", "Missing"],
        ),
        (
            r#"{"types":{"Box":{"kind":"record","typeParams":["T"],"fields":[{"name":"v","type":"T"}]},"Bad":{"kind":"record","fields":[{"name":"b","type":"Box<int, string>"}]}},"nodes":{}}"#,
            &["types.Bad", "type argument"],
        ),
        (
            r#"{"types":{"Point":{"kind":"record","fields":[]},"Bad":{"kind":"record","fields":[{"name":"p","type":"Point<int>"}]}},"nodes":{}}"#,
            &["Bad", "takes no type arguments"],
        ),
        (
            r#"{"types":{"Bad":{"kind":"record","fields":[{"name":"q","type":"queue"}]}},"nodes":{}}"#,
            &["types.Bad", "resource"],
        ),
        (
            r#"{"types":{"Bad":{"kind":"alias","type":"queue"}},"nodes":{}}"#,
            &["types.Bad", "resource"],
        ),
        (
            r#"{"types":{"Bad":{"kind":"record","fields":[{"name":"x","type":"int"},{"name":"x","type":"int"}]}},"nodes":{}}"#,
            &["types.Bad", "x"],
        ),
        (
            r#"{"types":{"Bad":{"kind":"enum","variants":[{"name":"A"},{"name":"A"}]}},"nodes":{}}"#,
            &["types.Bad", "A"],
        ),
        (
            r#"{"types":{"Value":{"kind":"alias","type":"int"}},"nodes":{}}"#,
            &["Value", "cannot be redefined"],
        ),
        (
            r#"{"types":{"int":{"kind":"alias","type":"int"}},"nodes":{}}"#,
            &["int", "PascalCase"],
        ),
        (
            r#"{"types":{"bad-name":{"kind":"record","fields":[]}},"nodes":{}}"#,
            &["bad-name", "PascalCase"],
        ),
        (
            r#"{"types":{"Point":{"kind":"record","fields":[],"typo":true}},"nodes":{}}"#,
            &["Point", "unknown field"],
        ),
        (
            r#"{"types":{"Point":{"kind":"record","fields":[{"name":"x","type":"int","typo":true}]}},"nodes":{}}"#,
            &["Point", "unknown field"],
        ),
        (
            r#"{"types":{"Point":{"kind":"enum","variants":[{"name":"A","typo":1}]}},"nodes":{}}"#,
            &["Point", "unknown field"],
        ),
        (
            r#"{"types":{"Point":{"kind":"record","typeParams":["T","T"],"fields":[]}},"nodes":{}}"#,
            &["Point", "repeats"],
        ),
    ];
    for (document, needles) in cases {
        let parsed = parse(document);
        let text = issue_messages(&parsed);
        for needle in needles {
            assert!(text.contains(needle), "expected {needle:?} in {text:?}");
        }
    }
}

#[test]
fn primitive_nodes_validate_against_embedded_intrinsic_catalog() {
    let text = r#"{
  "version": 1,
  "nodes": {
    "add_local_alias": {
      "kind": "primitive",
      "intrinsic": "int.add",
      "exec": {"in": 0, "out": 0},
      "inputs": [{"name": "x", "type": "int"}, {"name": "y", "type": "int"}],
      "outputs": [{"name": "sum", "type": "int"}]
    },
    "length": {
      "kind": "primitive",
      "intrinsic": "list.length",
      "exec": {"in": 0, "out": 0},
      "typeParams": ["T"],
      "inputs": [{"name": "list", "type": "list<T>"}],
      "outputs": [{"name": "length", "type": "int"}]
    },
    "less": {
      "kind": "primitive",
      "intrinsic": "less",
      "exec": {"in": 0, "out": 0},
      "typeParams": ["T"],
      "typeConstraints": {"T": ["int", "float", "string", "bytes"]},
      "inputs": [{"name": "left", "type": "T"}, {"name": "right", "type": "T"}],
      "outputs": [{"name": "less", "type": "bool"}]
    }
  }
}"#;
    let parsed = parse(text);
    assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
    let add = parsed
        .nodes
        .iter()
        .find(|node| node.name == "add_local_alias")
        .unwrap();
    assert_eq!(add.kind, NodeKind::Primitive);
    assert!(add.issues.is_empty(), "{:?}", add.issues);
    assert_eq!(add.intrinsic.as_deref(), Some("int.add"));
    assert_eq!(add.script, None);
    assert_eq!(add.language, None);
    assert!(!add.abstract_node);
    let less = parsed
        .nodes
        .iter()
        .find(|node| node.name == "less")
        .unwrap();
    assert_eq!(less.type_params, vec!["T"]);
    assert_eq!(
        less.type_constraints
            .get("T")
            .map(|values| values.iter().map(String::as_str).collect::<Vec<_>>()),
        Some(vec!["int", "float", "string", "bytes"])
    );

    let valid_add = json!({
        "kind": "primitive",
        "intrinsic": "int.add",
        "exec": {"in": 0, "out": 0},
        "inputs": [{"name": "x", "type": "int"}, {"name": "y", "type": "int"}],
        "outputs": [{"name": "sum", "type": "int"}]
    });
    let mut wrong_exec = valid_add.clone();
    wrong_exec["exec"] = json!({"in": 1, "out": 1});
    let mut wrong_name = valid_add.clone();
    wrong_name["inputs"][0]["name"] = json!("left");
    let mut wrong_type = valid_add.clone();
    wrong_type["inputs"][0]["type"] = json!("float");
    let mut wrong_order = valid_add.clone();
    wrong_order["inputs"] = json!([
        {"name": "y", "type": "int"},
        {"name": "x", "type": "int"}
    ]);
    let mut extra_output = valid_add.clone();
    extra_output["outputs"] = json!([
        {"name": "sum", "type": "int"},
        {"name": "extra", "type": "int"}
    ]);
    let mut with_error = valid_add.clone();
    with_error["error"] = json!({"name": "error", "type": "Error"});
    let mut missing_intrinsic = valid_add.clone();
    missing_intrinsic
        .as_object_mut()
        .unwrap()
        .remove("intrinsic");
    let mut bad_format = valid_add.clone();
    bad_format["intrinsic"] = json!("Int.Add");
    let mut unknown_intrinsic = valid_add.clone();
    unknown_intrinsic["intrinsic"] = json!("int.fly");
    let mut generic_without_params = json!({
        "kind": "primitive",
        "intrinsic": "list.length",
        "exec": {"in": 0, "out": 0},
        "typeParams": [],
        "inputs": [{"name": "list", "type": "list<int>"}],
        "outputs": [{"name": "length", "type": "int"}]
    });
    let _ = &mut generic_without_params;
    let mut constraints_mismatch = json!({
        "kind": "primitive",
        "intrinsic": "less",
        "exec": {"in": 0, "out": 0},
        "typeParams": ["T"],
        "typeConstraints": {"T": ["int", "float"]},
        "inputs": [
            {"name": "left", "type": "T"},
            {"name": "right", "type": "T"}
        ],
        "outputs": [{"name": "less", "type": "bool"}]
    });
    let _ = &mut constraints_mismatch;
    let mut with_language = valid_add.clone();
    with_language["language"] = json!("python");
    let mut with_script = valid_add.clone();
    with_script["script"] = json!("lib.py");
    let mut with_abstract = valid_add.clone();
    with_abstract["abstract"] = json!(true);
    let mut with_default = valid_add.clone();
    with_default["inputs"][0]["default"] = json!(1);
    let mut with_mock = valid_add.clone();
    with_mock["outputs"][0]["mock"] = json!(1);
    let mut with_partial = valid_add.clone();
    with_partial["partial"] = json!(true);
    let mut with_effects = valid_add.clone();
    with_effects["effects"] = json!(["fs.read"]);

    let failure_cases: Vec<(Value, &[&str])> = vec![
        (wrong_exec, &["contract mismatch", "exec expected"]),
        (wrong_name, &["contract mismatch", "inputs[0].name"]),
        (wrong_type, &["contract mismatch", "inputs[0].type"]),
        (wrong_order, &["contract mismatch", "inputs[0].name"]),
        (extra_output, &["contract mismatch", "outputs"]),
        (with_error, &["error pin"]),
        (missing_intrinsic, &["missing required field", "intrinsic"]),
        (bad_format, &["intrinsic", "dot-namespaced"]),
        (unknown_intrinsic, &["unknown intrinsic", "int.fly"]),
        (generic_without_params, &["contract mismatch", "typeParams"]),
        (
            constraints_mismatch,
            &["contract mismatch", "typeConstraints"],
        ),
        (with_language, &["not allowed on primitive", "language"]),
        (with_script, &["not allowed on primitive", "script"]),
        (with_abstract, &["not allowed on primitive", "abstract"]),
        (with_default, &["defaults or mocks"]),
        (with_mock, &["mocks are only allowed on abstract nodes"]),
        (with_partial, &["unknown field", "partial"]),
        (with_effects, &["effects", "pure nodes"]),
    ];
    for (entry, needles) in failure_cases {
        let document = json!({"nodes": {"bad_primitive": entry}}).to_string();
        let parsed = parse(&document);
        let text = issue_messages(&parsed);
        for needle in needles {
            assert!(text.contains(needle), "expected {needle:?} in {text:?}");
        }
    }
}

#[test]
fn node_metadata_effects_invocation_type_params_and_value_classes() {
    let text = r#"{
  "version": 1,
  "types": {
    "Point": {"kind": "record", "fields": [{"name": "x", "type": "int"}]},
    "Score": {"kind": "alias", "type": "int"}
  },
  "nodes": {
    "work": {
      "language": "python",
      "languageVersion": "3.14",
      "script": "lib.py",
      "exec": {"in": 1, "out": 1},
      "typeParams": ["T"],
      "effects": ["fs.read", "time"],
      "inputs": [
        {"name": "x", "type": "T", "valueClass": "immutable"},
        {"name": "point", "type": "Point", "valueClass": "immutable"},
        {"name": "score", "type": "Score", "valueClass": "copy"},
        {"name": "flag", "type": "bool", "valueClass": "copy"},
        {"name": "text", "type": "string", "valueClass": "immutable"}
      ],
      "outputs": [
        {"name": "result", "type": "list<T>", "valueClass": "immutable"}
      ],
      "error": {"name": "error", "type": "Error"}
    },
    "legacy_error": {
      "language": "python",
      "languageVersion": "3.14",
      "script": "lib.py",
      "exec": {"in": 1, "out": 1},
      "inputs": [],
      "outputs": [],
      "error": {"name": "error", "type": "string"}
    }
  }
}"#;
    let parsed = parse(text);
    assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
    let work = parsed.nodes.iter().find(|n| n.name == "work").unwrap();
    assert!(work.issues.is_empty(), "{:?}", work.issues);
    assert_eq!(work.type_params, vec!["T"]);
    assert_eq!(work.effects, vec!["fs.read", "time"]);
    assert_eq!(work.inputs[0].value_class.as_deref(), Some("immutable"));
    assert_eq!(work.inputs[2].value_class.as_deref(), Some("copy"));
    assert_eq!(work.outputs[0].value_class.as_deref(), Some("immutable"));
    assert_eq!(work.error.as_ref().unwrap().data_type, "Error");
    let legacy = parsed
        .nodes
        .iter()
        .find(|n| n.name == "legacy_error")
        .unwrap();
    assert_eq!(legacy.error.as_ref().unwrap().data_type, "Error");
    let serialized = serde_json::to_value(legacy).unwrap();
    assert_eq!(serialized["error"]["type"], "Error");

    let failures: Vec<(Value, &[&str])> = vec![
        (
            json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"effects":["time"],"inputs":[],"outputs":[]}}}),
            &["pure nodes", "effects"],
        ),
        (
            json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"effects":["fs..read"],"inputs":[],"outputs":[]}}}),
            &["effects", "fs..read"],
        ),
        (
            json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"effects":["FS.Read"],"inputs":[],"outputs":[]}}}),
            &["effects", "FS.Read"],
        ),
        (
            json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"effects":["time","time"],"inputs":[],"outputs":[]}}}),
            &["effects", "repeats"],
        ),
        (
            json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":1,"out":1},"invocation":"persistent","inputs":[],"outputs":[]}}}),
            &["unknown field", "invocation"],
        ),
        (
            json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"inputs":[{"name":"x","type":"bool","valueClass":"linear"}],"outputs":[]}}}),
            &["valueClass", "bool", "copy"],
        ),
        (
            json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"inputs":[{"name":"x","type":"string","valueClass":"copy"}],"outputs":[]}}}),
            &["valueClass", "string", "immutable"],
        ),
        (
            json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"inputs":[{"name":"x","type":"bool","valueClass":"cheap"}],"outputs":[]}}}),
            &["valueClass", "cheap"],
        ),
        (
            json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"typeParams":["T"],"inputs":[{"name":"x","type":"T","valueClass":"linear"}],"outputs":[]}}}),
            &["valueClass", "linear"],
        ),
        (
            json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"inputs":[{"name":"x","type":"int","valueClass":"copy"},{"name":"x","type":"int"}],"outputs":[]}}}),
            &["duplicate pin name"],
        ),
        (
            json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":1,"out":1},"inputs":[],"outputs":[],"error":{"name":"error","type":"int"}}}}),
            &["error", "Error"],
        ),
        (
            json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"typeParams":["T","T"],"inputs":[],"outputs":[]}}}),
            &["typeParams", "T"],
        ),
        (
            json!({"types":{"Point":{"kind":"record","fields":[]}},"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"typeParams":["Point"],"inputs":[],"outputs":[]}}}),
            &["typeParams", "Point", "conflicts"],
        ),
    ];
    for (document, needles) in failures {
        let parsed = parse(&document.to_string());
        let text = issue_messages(&parsed);
        for needle in needles {
            assert!(text.contains(needle), "expected {needle:?} in {text:?}");
        }
    }

    let bad_nominal = json!({
        "types": {"Point": {"kind": "record", "fields": [{"name": "x", "type": "int"}]}},
        "nodes": {"use": {"language": "python", "languageVersion": "3.14", "script": "lib.py",
            "exec": {"in": 0, "out": 0},
            "inputs": [{"name": "p", "type": "Point", "valueClass": "copy"}], "outputs": []}}
    });
    let parsed = parse(&bad_nominal.to_string());
    let text = issue_messages(&parsed);
    assert!(text.contains("Point"), "{text}");
    assert!(text.contains("immutable"), "{text}");

    let good_queue = parse(
        r#"{"nodes":{"wrapper":{"kind":"graph","graph":"inner.excalidraw","exec":{"in":1,"out":1},"inputs":[{"name":"q","type":"queue<Value>","valueClass":"shared"}],"outputs":[]}}}"#,
    );
    assert!(good_queue.issues.is_empty(), "{:?}", good_queue.issues);
    let bare_queue = parse(
        r#"{"nodes":{"wrapper":{"kind":"graph","graph":"inner.excalidraw","exec":{"in":1,"out":1},"inputs":[{"name":"q","type":"queue"}],"outputs":[]}}}"#,
    );
    let text = issue_messages(&bare_queue);
    assert!(text.contains("queue<T>"), "{text}");
    let bad_resource = parse(
        r#"{"nodes":{"wrapper":{"kind":"graph","graph":"inner.excalidraw","exec":{"in":1,"out":1},"inputs":[{"name":"q","type":"queue<Value>","valueClass":"linear"}],"outputs":[]}}}"#,
    );
    let text = issue_messages(&bad_resource);
    assert!(text.contains("queue<T>"), "{text}");
    assert!(text.contains("shared"), "{text}");
}

#[test]
fn fragments_reject_top_level_types() {
    let entries = file_entries(&["frag.saber", "lib.py"]);
    let text = r#"{
  "version": 1,
  "types": {"Point": {"kind": "record", "fields": []}},
  "nodes": {
    "frag": {
      "language": "python",
      "languageVersion": "3.14",
      "script": "lib.py",
      "exec": {"in": 0, "out": 0},
      "inputs": [],
      "outputs": []
    }
  }
}"#;
    let parsed = parse_catalog_document("frag.saber", text, &entries);
    let messages = parsed
        .issues
        .iter()
        .map(|issue| issue.message.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        messages.contains("fragment cannot declare top-level types"),
        "{messages}"
    );
    assert_eq!(parsed.nodes.len(), 1);
}

#[test]
fn catalog_writers_preserve_schema_v1_fields() {
    use crate::scaffold::update_catalog_json;
    let existing = r#"{
  "version": 1,
  "extensions": {"x-keep": {"nested": [1, 2, 3]}},
  "types": {
    "Point": {"kind": "record", "fields": [{"name": "x", "type": "int"}]}
  },
  "nodes": {
    "primitive_alias": {
      "kind": "primitive",
      "intrinsic": "int.add",
      "exec": {"in": 0, "out": 0},
      "inputs": [{"name": "x", "type": "int"}, {"name": "y", "type": "int"}],
      "outputs": [{"name": "sum", "type": "int"}]
    },
    "work": {
      "kind": "script",
      "language": "python",
      "languageVersion": "3.14",
      "script": "lib.py",
      "exec": {"in": 1, "out": 1},
      "execIn": ["run"],
      "execOut": ["done"],
      "typeParams": ["T"],
      "effects": ["fs.read"],
      "inputs": [{"name": "x", "type": "Point", "valueClass": "immutable"}],
      "outputs": [{"name": "result", "type": "T", "valueClass": "immutable", "emitsOn": "done"}],
      "error": {"name": "error", "type": "Error", "valueClass": "immutable"}
    }
  }
}"#;
    let new_metadata = json!({
        "kind": "script",
        "language": "python",
        "languageVersion": "3.14",
        "script": "lib.py",
        "exec": {"in": 0, "out": 0},
        "inputs": [],
        "outputs": []
    });
    let updated = update_catalog_json(Some(existing), "added", &new_metadata).unwrap();
    let parsed: Value = serde_json::from_str(&updated).unwrap();
    assert_eq!(parsed["version"], 1);
    assert_eq!(parsed["extensions"]["x-keep"]["nested"][2], 3);
    assert_eq!(parsed["types"]["Point"]["kind"], "record");
    assert_eq!(parsed["nodes"]["primitive_alias"]["intrinsic"], "int.add");
    assert_eq!(parsed["nodes"]["work"]["typeParams"][0], "T");
    assert_eq!(parsed["nodes"]["work"]["effects"][0], "fs.read");
    assert!(parsed["nodes"]["work"].get("invocation").is_none());
    assert_eq!(parsed["nodes"]["work"]["execIn"][0], "run");
    assert_eq!(parsed["nodes"]["work"]["execOut"][0], "done");
    assert_eq!(parsed["nodes"]["work"]["outputs"][0]["emitsOn"], "done");
    assert_eq!(
        parsed["nodes"]["work"]["inputs"][0]["valueClass"],
        "immutable"
    );
    assert_eq!(parsed["nodes"]["work"]["error"]["type"], "Error");
    assert!(parsed["nodes"]["added"].is_object());

    let fresh = update_catalog_json(None, "fresh", &new_metadata).unwrap();
    let fresh: Value = serde_json::from_str(&fresh).unwrap();
    assert_eq!(fresh["version"], 1);

    let renamed =
        crate::abstract_node::rename_catalog_node_entry(existing, "work", "work2").unwrap();
    let renamed: Value = serde_json::from_str(&renamed).unwrap();
    assert_eq!(renamed["version"], 1);
    assert!(renamed["types"]["Point"].is_object());
    assert_eq!(renamed["extensions"]["x-keep"]["nested"][0], 1);
    assert_eq!(
        renamed["nodes"]["work2"]["inputs"][0]["valueClass"],
        "immutable"
    );
    assert_eq!(renamed["nodes"]["work2"]["effects"][0], "fs.read");

    let removed =
        crate::abstract_node::remove_catalog_node_entry(existing, "primitive_alias").unwrap();
    let removed: Value = serde_json::from_str(&removed).unwrap();
    assert_eq!(removed["version"], 1);
    assert!(removed["types"]["Point"].is_object());
    assert_eq!(removed["extensions"]["x-keep"]["nested"][0], 1);
    assert!(removed["nodes"].get("primitive_alias").is_none());
}

#[test]
fn node_contract_and_abstract_edits_preserve_value_class_and_v1_metadata() {
    use crate::model::ProjectModel;
    use crate::node_contract::{
        NodeContractEditInput, update_existing_node_contract, validate_node_contract_edit,
    };
    use crate::scaffold::PinInput;

    let project = ProjectModel {
        root: "/project".into(),
        entries: vec![
            FileEntry {
                relative_path: "scripts".into(),
                name: "scripts".into(),
                kind: FileKind::Dir,
            },
            FileEntry {
                relative_path: "lib.py".into(),
                name: "lib.py".into(),
                kind: FileKind::File,
            },
        ],
        ..ProjectModel::default()
    };
    let catalog = r#"{
  "version": 1,
  "extensions": {"x-keep": true},
  "types": {"Point": {"kind": "record", "fields": [{"name": "x", "type": "int"}]}},
  "nodes": {
    "work": {
      "kind": "script",
      "language": "python",
      "languageVersion": "3.14",
      "script": "lib.py",
      "exec": {"in": 1, "out": 1},
      "typeParams": ["T"],
      "effects": ["fs.read"],
      "inputs": [{"name": "point", "type": "Point", "default": {"x": 1}, "valueClass": "immutable"}],
      "outputs": [{"name": "result", "type": "T", "valueClass": "immutable"}],
      "error": {"name": "error", "type": "Error", "valueClass": "immutable"}
    }
  }
}"#;
    let parsed = parse(catalog);
    assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
    let definition = parsed.nodes[0].clone();
    let input = NodeContractEditInput {
        name: "work".into(),
        display_name: String::new(),
        function: "work".into(),
        language: "python".into(),
        language_version: "3.14".into(),
        script_file: "lib.py".into(),
        comment: "edited".into(),
        exec_in: 1,
        exec_out: 1,
        inputs: vec![PinInput {
            name: "point".into(),
            data_type: "Point".into(),
            mock: None,
            value_class: Some("immutable".into()),
            emits_on: None,
        }],
        outputs: vec![PinInput {
            name: "result".into(),
            data_type: "T".into(),
            mock: None,
            value_class: Some("immutable".into()),
            emits_on: None,
        }],
        error_enabled: true,
        error_name: "error".into(),
        error_type: "Error".into(),
        exec_in_names: Vec::new(),
        exec_out_names: Vec::new(),
        effects: vec!["fs.read".into()],
        type_params: vec!["T".into()],
    };
    assert!(validate_node_contract_edit(&project, &definition, &input).is_empty());
    let updated = update_existing_node_contract(catalog, &definition, &input).unwrap();
    let value: Value = serde_json::from_str(&updated).unwrap();
    assert_eq!(value["version"], 1);
    assert!(value["types"]["Point"].is_object());
    assert_eq!(value["extensions"]["x-keep"], true);
    let work = &value["nodes"]["work"];
    assert_eq!(work["typeParams"][0], "T");
    assert_eq!(work["effects"][0], "fs.read");
    assert!(work.get("invocation").is_none());
    assert_eq!(work["inputs"][0]["valueClass"], "immutable");
    assert_eq!(work["inputs"][0]["default"]["x"], 1);
    assert_eq!(work["outputs"][0]["valueClass"], "immutable");
    assert_eq!(work["error"]["type"], "Error");
    assert_eq!(work["error"]["valueClass"], "immutable");

    let existing_entry = &value["nodes"]["work"];
    let contract = crate::abstract_node::contract_from_definition(&definition);
    let metadata =
        crate::abstract_node::apply_contract_to_metadata(existing_entry, &definition, &contract)
            .unwrap();
    let metadata_value = serde_json::to_value(&metadata).unwrap();
    assert_eq!(metadata_value["inputs"][0]["valueClass"], "immutable");
    assert_eq!(metadata_value["outputs"][0]["valueClass"], "immutable");
    assert_eq!(metadata_value["error"]["valueClass"], "immutable");
    assert_eq!(metadata_value["effects"][0], "fs.read");
    assert!(metadata_value.get("invocation").is_none());
}

#[test]
fn builtin_error_pins_use_structured_error_type() {
    for node in builtin_nodes() {
        if let Some(error) = node.error {
            assert_eq!(error.data_type, "Error", "builtin {}", node.name);
        }
    }
}

#[test]
fn validates_primitive_protection_and_kind_conversion_helpers() {
    let primitive_text = r#"{
  "nodes": {
    "add": {
      "kind": "primitive",
      "intrinsic": "int.add",
      "exec": {"in": 0, "out": 0},
      "inputs": [{"name": "x", "type": "int"}, {"name": "y", "type": "int"}],
      "outputs": [{"name": "sum", "type": "int"}]
    }
  }
}"#;
    let parsed = parse(primitive_text);
    assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
    let primitive = &parsed.nodes[0];
    assert_eq!(primitive.kind, NodeKind::Primitive);
    assert_eq!(primitive.intrinsic.as_deref(), Some("int.add"));
    assert!(
        crate::catalog::validate_node_kind_conversion(primitive, NodeKind::Script)
            .unwrap_err()
            .contains("primitive")
    );
    assert!(
        crate::catalog::validate_node_kind_conversion(primitive, NodeKind::Graph)
            .unwrap_err()
            .contains("primitive")
    );
    assert!(
        crate::catalog::validate_abstract_for_kind(NodeKind::Primitive, true)
            .unwrap_err()
            .contains("cannot be marked abstract")
    );
    assert!(crate::catalog::validate_abstract_for_kind(NodeKind::Script, true).is_ok());

    let mut script = primitive.clone();
    script.kind = NodeKind::Script;
    script.intrinsic = None;
    assert!(
        crate::catalog::validate_node_kind_conversion(&script, NodeKind::Primitive)
            .unwrap_err()
            .contains("cannot be converted")
    );
    assert!(crate::catalog::validate_node_kind_conversion(&script, NodeKind::Graph).is_ok());
    let builtin = crate::model::NodeDefinition::builtin("start", 0, 1);
    assert!(
        crate::catalog::validate_node_kind_conversion(&builtin, NodeKind::Script)
            .unwrap_err()
            .contains("built-in")
    );

    let bad_primitive = json!({"nodes":{"add":{
        "kind":"primitive","intrinsic":"int.add","exec":{"in":0,"out":0},
        "abstract":true,
        "inputs":[{"name":"x","type":"int"},{"name":"y","type":"int"}],
        "outputs":[{"name":"sum","type":"int"}]
    }}});
    let parsed = parse(&bad_primitive.to_string());
    assert!(
        issue_messages(&parsed).contains("field 'abstract' is not allowed on primitive nodes"),
        "{:?}",
        parsed.issues
    );
}

#[test]
fn shared_authoring_validation_helpers() {
    use crate::model::{ExecSpec, NodeKind};
    use crate::node_authoring::{
        normalize_effects, normalize_effects_for_exec, normalize_error_pin_type,
        validate_effect_label, validate_pin_type, validate_pin_value_class_for_type,
        validate_value_class_name,
    };

    // Error pin type normalization.
    assert_eq!(normalize_error_pin_type("Error").unwrap(), "Error");
    assert_eq!(normalize_error_pin_type(" string ").unwrap(), "Error");
    assert!(normalize_error_pin_type("").is_err());
    assert!(normalize_error_pin_type("int").is_err());

    // Effects.
    assert!(validate_effect_label("fs.read").is_ok());
    assert!(validate_effect_label("time").is_ok());
    assert!(validate_effect_label("fs..read").is_err());
    assert!(validate_effect_label("FS.Read").is_err());
    assert_eq!(
        normalize_effects(&["fs.read".into(), "time".into()]).unwrap(),
        vec!["fs.read".to_string(), "time".to_string()]
    );
    assert!(
        normalize_effects(&["time".into(), "time".into()])
            .unwrap_err()
            .contains("repeats")
    );
    let pure = ExecSpec {
        exec_in: 0,
        exec_out: 0,
    };
    let effectful = ExecSpec {
        exec_in: 1,
        exec_out: 1,
    };
    assert!(
        normalize_effects_for_exec(pure, &["time".into()])
            .unwrap_err()
            .contains("pure")
    );
    assert!(normalize_effects_for_exec(pure, &[]).unwrap().is_empty());
    assert_eq!(
        normalize_effects_for_exec(effectful, &["time".into()]).unwrap(),
        vec!["time".to_string()]
    );

    // Value classes and type validation against catalog declarations.
    let catalog = r#"{
      "types": {
        "Point": {"kind": "record", "fields": [{"name": "x", "type": "int"}]},
        "Score": {"kind": "alias", "type": "int"},
        "Names": {"kind": "alias", "type": "list<string>"}
      },
      "nodes": {
        "use": {
          "language": "rust", "languageVersion": "1.85", "script": "lib.rs",
          "exec": {"in": 0, "out": 0}, "typeParams": ["T"],
          "inputs": [{"name": "x", "type": "T"}], "outputs": []
        }
      }
    }"#;
    let parsed = parse(catalog);
    assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
    let types = parsed.types;
    assert!(validate_value_class_name("copy").is_ok());
    assert!(validate_value_class_name("cheap").is_err());
    assert!(validate_pin_value_class_for_type("bool", "copy", &[], &types).is_ok());
    assert!(validate_pin_value_class_for_type("bool", "linear", &[], &types).is_err());
    assert!(validate_pin_value_class_for_type("Error", "immutable", &[], &types).is_ok());
    assert!(validate_pin_value_class_for_type("Result<int>", "immutable", &[], &types).is_ok());
    assert!(validate_pin_value_class_for_type("Point", "immutable", &[], &types).is_ok());
    assert!(validate_pin_value_class_for_type("Point", "copy", &[], &types).is_err());
    assert!(validate_pin_value_class_for_type("Score", "copy", &[], &types).is_ok());
    assert!(validate_pin_value_class_for_type("Names", "immutable", &[], &types).is_ok());
    assert!(
        validate_pin_value_class_for_type("T", "immutable", &["T".to_string()], &types).is_ok()
    );
    assert!(validate_pin_value_class_for_type("T", "linear", &["T".to_string()], &types).is_err());
    assert!(validate_pin_value_class_for_type("Nope", "copy", &[], &types).is_err());

    assert_eq!(
        validate_pin_type("Score", &[], &types).unwrap(),
        "int".to_string()
    );
    assert_eq!(
        validate_pin_type("list<Point>", &[], &types).unwrap(),
        "list<Point>".to_string()
    );
    assert!(validate_pin_type("Nope", &[], &types).is_err());
    assert_eq!(
        validate_pin_type("T", &["T".to_string()], &types).unwrap(),
        "T".to_string()
    );
    let _ = (&parsed.nodes[0], NodeKind::Script);

    // Stub type validation accepts prelude/nominal names under a context.
    use crate::scaffold::{
        rust_type_for_pin_type_in_context, validate_pin_type_for_language_in_context,
    };
    let params = ["T".to_string()];
    assert!(validate_pin_type_for_language_in_context("rust", "Point", &params, &types).is_none());
    assert!(
        validate_pin_type_for_language_in_context("rust", "Result<Point>", &params, &types)
            .is_none()
    );
    assert!(validate_pin_type_for_language_in_context("rust", "Error", &[], &types).is_none());
    assert!(validate_pin_type_for_language_in_context("rust", "T", &params, &types).is_none());
    assert!(
        validate_pin_type_for_language_in_context("rust", "Unknown", &[], &types)
            .unwrap()
            .contains("unsupported type")
    );
    assert!(
        validate_pin_type_for_language_in_context("rust", "T", &[], &types)
            .unwrap()
            .contains("unsupported type")
    );
    assert_eq!(
        rust_type_for_pin_type_in_context("Score", &params, &types).as_deref(),
        Some("i64")
    );
    assert_eq!(
        rust_type_for_pin_type_in_context("Point", &params, &types).as_deref(),
        Some("SaberValue")
    );
    assert_eq!(
        rust_type_for_pin_type_in_context("list<Point>", &params, &types).as_deref(),
        Some("Vec<SaberValue>")
    );
    assert_eq!(
        rust_type_for_pin_type_in_context("Names", &params, &types).as_deref(),
        Some("Vec<String>")
    );
    assert_eq!(
        rust_type_for_pin_type_in_context("Result<Error>", &params, &types).as_deref(),
        Some("SaberValue")
    );
    // Context-free validation also accepts nominal/type-parameter shapes.
    assert!(crate::scaffold::validate_pin_type_for_language("rust", "Point").is_none());
    assert!(crate::scaffold::validate_pin_type_for_language("rust", "Error").is_none());
    assert!(crate::scaffold::validate_pin_type_for_language("rust", "Result<int>").is_none());
    assert!(crate::scaffold::validate_pin_type_for_language("python", "Point").is_none());
}

#[test]
fn embedded_intrinsics_match_compiler_catalog() {
    let schema = crate::schema::intrinsics();
    let ids: Vec<&str> = schema
        .entries
        .iter()
        .map(|s| s.intrinsic.as_str())
        .collect();
    assert_eq!(ids.len(), 40);
    assert_eq!(ids.first(), Some(&"bool.not"));
    assert_eq!(ids.last(), Some(&"less"));
    let add = schema.get("int.add").unwrap();
    assert!(add.partial);
    assert_eq!(add.exec.inputs, 0);
    assert_eq!(add.inputs.len(), 2);
    assert_eq!(add.outputs[0].name, "sum");
    let less = schema.get("less").unwrap();
    assert_eq!(less.type_params, vec!["T"]);
    assert_eq!(
        less.type_constraints["T"],
        ["int", "float", "string", "bytes"]
    );
    assert!(schema.get("list.concat").is_none());
}

#[test]
fn dynamic_pin_type_parser_accepts_top_level_only() {
    use super::nominal::{CType, CatalogTypeRegistry, parse_ctype};
    let registry = CatalogTypeRegistry::default();
    assert_eq!(
        parse_ctype("dynamic", &[], &registry).unwrap(),
        CType::Dynamic
    );
    assert_eq!(CType::Dynamic.format(), "dynamic");
    assert!(!CType::Dynamic.contains_resource());
    assert!(!CType::Dynamic.contains_type_param(&["dynamic".into()]));
    assert_eq!(registry.value_class(&CType::Dynamic), "immutable");

    for nested in ["list<dynamic>", "map<string, dynamic>", "Result<dynamic>"] {
        let error = parse_ctype(nested, &[], &registry).unwrap_err();
        assert!(
            error.contains("dynamic") && error.contains("top level"),
            "{nested}: {error}"
        );
    }
    // Value remains the canonical value type at top level and inside containers.
    assert_eq!(parse_ctype("Value", &[], &registry).unwrap(), CType::Value);
    assert_eq!(
        parse_ctype("list<Value>", &[], &registry).unwrap().format(),
        "list<Value>"
    );
    // Parameterized queue<T> capability is top-level only and shared.
    let queue = parse_ctype("queue<Value>", &[], &registry).unwrap();
    assert_eq!(queue.format(), "queue<Value>");
    assert!(queue.contains_resource());
    assert_eq!(registry.value_class(&queue), "shared");
    for rejected in [
        "queue",
        "callable",
        "job",
        "queue<callable>",
        "list<queue<Value>>",
    ] {
        assert!(parse_ctype(rejected, &[], &registry).is_err(), "{rejected}");
    }
}

#[test]
fn dynamic_pins_are_allowed_only_on_non_abstract_python_script_nodes() {
    let ok = parse(
        r#"{"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":1,"out":1},"inputs":[{"name":"x","type":"dynamic"}],"outputs":[{"name":"out","type":"dynamic"}]}}}"#,
    );
    assert!(ok.issues.is_empty(), "{:?}", ok.issues);
    let node = &ok.nodes[0];
    assert!(node.issues.is_empty(), "{:?}", node.issues);
    assert_eq!(node.inputs[0].data_type, "dynamic");
    assert_eq!(node.outputs[0].data_type, "dynamic");

    let failures: Vec<(Value, &[&str])> = vec![
        (
            json!({"nodes":{"use":{"language":"rust","languageVersion":"1.85","script":"lib.rs","exec":{"in":0,"out":0},"inputs":[{"name":"x","type":"dynamic"}],"outputs":[]}}}),
            &["dynamic", "Rust"],
        ),
        (
            json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","abstract":true,"exec":{"in":0,"out":0},"inputs":[{"name":"x","type":"int"}],"outputs":[{"name":"out","type":"dynamic","mock":1}]}}}),
            &["dynamic", "abstract"],
        ),
        (
            json!({"nodes":{"use":{"kind":"graph","graph":"inner.excalidraw","exec":{"in":0,"out":0},"inputs":[{"name":"x","type":"dynamic"}],"outputs":[]}}}),
            &["dynamic", "graph"],
        ),
        (
            json!({"nodes":{"use":{"kind":"primitive","intrinsic":"int.add","exec":{"in":0,"out":0},"inputs":[{"name":"x","type":"dynamic"},{"name":"y","type":"int"}],"outputs":[{"name":"sum","type":"int"}]}}}),
            &["dynamic", "primitive"],
        ),
        (
            json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":1,"out":1},"inputs":[],"outputs":[],"error":{"name":"error","type":"dynamic"}}}}),
            &["error", "dynamic"],
        ),
        (
            json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"inputs":[{"name":"x","type":"list<dynamic>"}],"outputs":[]}}}),
            &["dynamic", "top level"],
        ),
        (
            json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"inputs":[{"name":"x","type":"map<string, dynamic>"}],"outputs":[]}}}),
            &["dynamic", "top level"],
        ),
    ];
    for (document, needles) in failures {
        let parsed = parse(&document.to_string());
        let text = issue_messages(&parsed);
        for needle in needles {
            assert!(text.contains(needle), "expected {needle:?} in {text:?}");
        }
    }
}

#[test]
fn dynamic_pins_reject_defaults_mocks_and_value_class() {
    let failures: Vec<(Value, &[&str])> = vec![
        (
            json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"inputs":[{"name":"x","type":"dynamic","default":1}],"outputs":[]}}}),
            &["dynamic", "default"],
        ),
        (
            json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","abstract":true,"exec":{"in":0,"out":0},"inputs":[],"outputs":[{"name":"out","type":"dynamic","mock":1}]}}}),
            &["dynamic", "mock"],
        ),
        (
            json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"inputs":[{"name":"x","type":"dynamic","valueClass":"immutable"}],"outputs":[]}}}),
            &["dynamic", "valueClass", "immutable"],
        ),
        (
            json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"inputs":[{"name":"x","type":"dynamic","valueClass":"copy"}],"outputs":[]}}}),
            &["dynamic", "valueClass"],
        ),
    ];
    for (document, needles) in failures {
        let parsed = parse(&document.to_string());
        let text = issue_messages(&parsed);
        for needle in needles {
            assert!(text.contains(needle), "expected {needle:?} in {text:?}");
        }
    }
}

#[test]
fn dynamic_is_rejected_in_nominals_constraints_and_value_types() {
    let failures: Vec<(Value, &[&str])> = vec![
        (
            json!({"types":{"Bad":{"kind":"record","fields":[{"name":"x","type":"dynamic"}]}},"nodes":{}}),
            &["types.Bad", "dynamic"],
        ),
        (
            json!({"types":{"Bad":{"kind":"alias","type":"dynamic"}},"nodes":{}}),
            &["types.Bad", "dynamic"],
        ),
        (
            json!({"types":{"Bad":{"kind":"alias","type":"list<dynamic>"}},"nodes":{}}),
            &["types.Bad", "dynamic"],
        ),
        (
            json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"typeParams":["dynamic"],"inputs":[],"outputs":[]}}}),
            &["typeParams", "dynamic"],
        ),
        (
            json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"typeParams":["T"],"typeConstraints":{"T":["dynamic"]},"inputs":[],"outputs":[]}}}),
            &["typeConstraints", "dynamic"],
        ),
    ];
    for (document, needles) in failures {
        let parsed = parse(&document.to_string());
        let text = issue_messages(&parsed);
        for needle in needles {
            assert!(text.contains(needle), "expected {needle:?} in {text:?}");
        }
    }

    assert!(crate::graph_vars::parse_canonical_value_type("dynamic").is_err());
    assert!(crate::graph_vars::parse_canonical_value_type("list<dynamic>").is_err());
    assert!(!crate::graph_signals::is_valid_signal_output_type(
        "dynamic"
    ));
    assert!(!crate::graph_signals::is_valid_signal_output_type(
        "list<dynamic>"
    ));
    assert_eq!(
        crate::scaffold::validate_pin_type("dynamic", &[], &[]).unwrap(),
        "dynamic"
    );
    assert!(
        crate::catalog::validate_pin_value_class_for_type("dynamic", "immutable", &[], &[])
            .is_err()
    );
}

#[test]
fn parses_exec_names_and_emits_on_and_preserves_serialization() {
    let text = r#"{
  "version": 1,
  "nodes": {
    "ui": {
      "language": "python",
      "languageVersion": "3.14",
      "script": "lib.py",
      "exec": {"in": 2, "out": 2},
      "execIn": ["start", "wake"],
      "execOut": ["end", "button_clicked"],
      "inputs": [{"name": "commands", "type": "queue<Value>"}],
      "outputs": [
        {"name": "closed", "type": "bool", "emitsOn": "end"},
        {"name": "button", "type": "string", "emitsOn": 1}
      ]
    }
  }
}"#;
    let parsed = parse(text);
    assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
    let node = &parsed.nodes[0];
    assert!(node.issues.is_empty(), "{:?}", node.issues);
    assert_eq!(node.exec_in_names, vec!["start", "wake"]);
    assert_eq!(node.exec_out_names, vec!["end", "button_clicked"]);
    assert_eq!(
        node.outputs[0].emits_on,
        Some(crate::model::EmitsOn::Name("end".into()))
    );
    assert_eq!(
        node.outputs[1].emits_on,
        Some(crate::model::EmitsOn::Index(1))
    );
    assert_eq!(node.inputs[0].data_type, "queue<Value>");

    let serialized = serde_json::to_value(node).unwrap();
    assert_eq!(serialized["execIn"], json!(["start", "wake"]));
    assert_eq!(serialized["execOut"], json!(["end", "button_clicked"]));
    assert_eq!(serialized["outputs"][0]["emitsOn"], "end");
    assert_eq!(serialized["outputs"][1]["emitsOn"], 1);

    let failures: Vec<(Value, &[&str])> = vec![
        (
            json!({"nodes":{"ui":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":2,"out":1},"execIn":["start"],"inputs":[],"outputs":[]}}}),
            &["execIn", "exec"],
        ),
        (
            json!({"nodes":{"ui":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":1,"out":2},"execOut":["a","a"],"inputs":[],"outputs":[]}}}),
            &["execOut", "repeats"],
        ),
        (
            json!({"nodes":{"ui":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":1,"out":1},"execOut":["1bad"],"inputs":[],"outputs":[]}}}),
            &["execOut", "identifier"],
        ),
        (
            json!({"nodes":{"ui":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":1,"out":1},"execOut":["done"],"inputs":[],"outputs":[{"name":"x","type":"int","emitsOn":"missing"}]}}}),
            &["emitsOn", "missing"],
        ),
        (
            json!({"nodes":{"ui":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":1,"out":1},"inputs":[],"outputs":[{"name":"x","type":"int","emitsOn":2}]}}}),
            &["emitsOn", "out of range"],
        ),
        (
            json!({"nodes":{"ui":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":1,"out":1},"inputs":[{"name":"x","type":"int","emitsOn":0}],"outputs":[]}}}),
            &["emitsOn", "input"],
        ),
        (
            json!({"nodes":{"ui":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":1,"out":1},"inputs":[{"name":"q","type":"queue<int>"}],"outputs":[]}}}),
            &["queue<Value>", "queue<int>"],
        ),
        (
            json!({"nodes":{"ui":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":1,"out":1},"inputs":[],"outputs":[{"name":"q","type":"queue<Value>"}]}}}),
            &["resource", "inputs"],
        ),
        (
            json!({"nodes":{"ui":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":1,"out":1},"inputs":[{"name":"q","type":"queue<queue<Value>>"}],"outputs":[]}}}),
            &["resource", "nested"],
        ),
    ];
    for (document, needles) in failures {
        let parsed = parse(&document.to_string());
        let text = issue_messages(&parsed);
        for needle in needles {
            assert!(text.contains(needle), "expected {needle:?} in {text:?}");
        }
    }
}

#[test]
fn new_queue_builtins_have_expected_contracts() {
    let builtins = builtin_nodes();
    let add = builtins
        .iter()
        .find(|node| node.name == "add_to_queue")
        .unwrap();
    assert_eq!(add.exec.exec_in, 1);
    assert_eq!(add.exec.exec_out, 1);
    assert_eq!(add.inputs[0].name, "queue");
    assert_eq!(add.inputs[0].data_type, "queue<T>");
    assert_eq!(add.inputs[1].name, "item");
    assert_eq!(add.inputs[1].data_type, "T");
    assert_eq!(add.type_params, vec!["T"]);
    assert!(add.outputs.is_empty());
    assert_eq!(
        add.error.as_ref().map(|pin| pin.data_type.as_str()),
        Some("Error")
    );

    let close = builtins
        .iter()
        .find(|node| node.name == "close_queue")
        .unwrap();
    assert_eq!(close.exec.exec_in, 1);
    assert_eq!(close.exec.exec_out, 1);
    assert_eq!(close.inputs.len(), 1);
    assert_eq!(close.inputs[0].name, "queue");
    assert_eq!(close.inputs[0].data_type, "queue<T>");
    assert!(close.error.is_none());

    let var = builtins.iter().find(|node| node.name == "var").unwrap();
    assert_eq!(var.outputs[0].data_type, "queue<T>");
}
