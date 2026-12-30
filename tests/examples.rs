//! Bundled demo checks: committed examples/ outputs must reproduce byte-for-byte with
//! the Rust binary, parse as valid JSON, and the generated Python modules must compile
//! and execute (checked by `examples/run_demo.sh` via python3).

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use json_schema_gen::json::{self, JsonValue};
use json_schema_gen::VERSION;

const BIN: &str = env!("CARGO_BIN_EXE_json-schema-gen");
const OUTPUTS: [&str; 6] = [
    "events.schema.json",
    "events_typeddict.py",
    "events_dataclass.py",
    "users.schema.json",
    "users_typeddict.py",
    "users_dataclass.py",
];
const INPUTS: [&str; 3] = ["run_demo.sh", "events.jsonl", "users.json"];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn examples() -> PathBuf {
    root().join("examples")
}

#[test]
fn run_demo_reproduces_committed_examples() {
    let work = std::env::temp_dir().join(format!("jsg_demo_{}", std::process::id()));
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(work.join("examples")).unwrap();
    fs::create_dir_all(work.join("out")).unwrap();
    for name in INPUTS {
        fs::copy(examples().join(name), work.join("examples").join(name)).unwrap();
    }
    let output = Command::new("bash")
        .arg(work.join("examples").join("run_demo.sh"))
        .env("JSON_SCHEMA_GEN_BIN", BIN)
        .env("JSON_SCHEMA_GEN_DEMO_OUT", work.join("out"))
        .env("PYTHON", "python3")
        .output()
        .expect("bash available");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "demo failed: {stdout}\n{stderr}");
    assert!(stdout.contains("ok "));
    assert!(stdout.contains("examples regenerated"));
    for name in OUTPUTS {
        let fresh = fs::read_to_string(work.join("out").join(name)).unwrap();
        let committed = fs::read_to_string(examples().join(name)).unwrap();
        assert_eq!(
            fresh, committed,
            "{name} is stale — rerun examples/run_demo.sh"
        );
    }
    let _ = fs::remove_dir_all(&work);
}

#[test]
fn committed_events_schema() {
    let text = fs::read_to_string(examples().join("events.schema.json")).unwrap();
    let doc = json::parse(&text).unwrap();
    assert_eq!(
        doc.get("$schema").unwrap().as_str(),
        Some("https://json-schema.org/draft/2020-12/schema")
    );
    assert_eq!(doc.get("title").unwrap().as_str(), Some("Event"));
    assert_eq!(doc.get("type").unwrap().as_str(), Some("object"));
    let props = doc.get("properties").unwrap();
    let keys: Vec<&str> = match props {
        JsonValue::Object(entries) => entries.iter().map(|(k, _)| k.as_str()).collect(),
        _ => panic!(),
    };
    assert_eq!(
        keys,
        vec![
            "id",
            "request_id",
            "type",
            "level",
            "created_at",
            "due_date",
            "actor",
            "repo",
            "url",
            "target_id",
            "duration_ms",
            "retry",
            "merged_at",
            "tags",
            "changes",
        ]
    );
    assert_eq!(
        props.get("request_id").unwrap(),
        &JsonValue::obj(vec![
            ("type", JsonValue::str("string")),
            ("format", JsonValue::str("uuid"))
        ])
    );
    assert_eq!(
        props.get("type").unwrap().get("enum").unwrap(),
        &JsonValue::Array(vec![
            JsonValue::str("issue_comment.created"),
            JsonValue::str("pull_request.closed"),
            JsonValue::str("pull_request.opened"),
            JsonValue::str("push"),
        ])
    );
    assert_eq!(
        props.get("level").unwrap(),
        &JsonValue::obj(vec![
            ("type", JsonValue::str("string")),
            (
                "enum",
                JsonValue::Array(vec![
                    JsonValue::str("debug"),
                    JsonValue::str("error"),
                    JsonValue::str("info"),
                    JsonValue::str("warn")
                ])
            )
        ])
    );
    let actor = props.get("actor").unwrap();
    assert_eq!(
        actor.get("required").unwrap(),
        &JsonValue::Array(vec![
            JsonValue::str("id"),
            JsonValue::str("login"),
            JsonValue::str("is_bot")
        ])
    );
    assert_eq!(
        props.get("target_id").unwrap().get("anyOf").unwrap(),
        &JsonValue::Array(vec![
            JsonValue::obj(vec![("type", JsonValue::str("string"))]),
            JsonValue::obj(vec![("type", JsonValue::str("integer"))]),
        ])
    );
    assert_eq!(
        props.get("duration_ms").unwrap(),
        &JsonValue::obj(vec![("type", JsonValue::str("number"))])
    );
    assert_eq!(
        props.get("retry").unwrap(),
        &JsonValue::obj(vec![(
            "type",
            JsonValue::Array(vec![JsonValue::str("integer"), JsonValue::str("null")])
        )])
    );
    assert_eq!(
        props
            .get("merged_at")
            .unwrap()
            .get("format")
            .unwrap()
            .as_str(),
        Some("date-time")
    );
    let changes = props.get("changes").unwrap();
    assert_eq!(changes.get("type").unwrap().as_str(), Some("array"));
    assert_eq!(
        changes.get("items").unwrap().get("required").unwrap(),
        &JsonValue::Array(vec![
            JsonValue::str("field"),
            JsonValue::str("from"),
            JsonValue::str("to")
        ])
    );
    let required = doc.get("required").unwrap();
    match required {
        JsonValue::Array(items) => {
            let names: Vec<&str> = items.iter().map(|v| v.as_str().unwrap()).collect();
            assert_eq!(names.len(), 12);
            assert!(names.contains(&"id"));
            assert!(!names.contains(&"actor"));
            assert!(!names.contains(&"retry"));
            assert!(!names.contains(&"changes"));
        }
        _ => panic!(),
    }
}

#[test]
fn committed_users_schema() {
    let text = fs::read_to_string(examples().join("users.schema.json")).unwrap();
    let doc = json::parse(&text).unwrap();
    assert_eq!(doc.get("title").unwrap().as_str(), Some("User"));
    let props = doc.get("properties").unwrap();
    assert_eq!(
        props.get("email").unwrap().get("format").unwrap().as_str(),
        Some("email")
    );
    assert_eq!(
        props.get("manager_id").unwrap().get("type").unwrap(),
        &JsonValue::Array(vec![JsonValue::str("integer"), JsonValue::str("null")])
    );
    let required = doc.get("required").unwrap();
    match required {
        JsonValue::Array(items) => {
            assert!(!items.iter().any(|v| v.as_str() == Some("manager_id")));
        }
        _ => panic!(),
    }
    assert!(props.get("role").unwrap().get("enum").is_none());
    assert_eq!(
        props.get("address").unwrap().get("required").unwrap(),
        &JsonValue::Array(vec![
            JsonValue::str("city"),
            JsonValue::str("zip"),
            JsonValue::str("country")
        ])
    );
}

#[test]
fn committed_typeddict_outputs() {
    let td = fs::read_to_string(examples().join("events_typeddict.py")).unwrap();
    assert!(td.starts_with(&format!(
        "\"\"\"Auto-generated by json-schema-gen {} from 8 JSON sample(s) — review before use.\"\"\"",
        VERSION
    )));
    assert!(td.contains("class EventActor(TypedDict):"));
    assert!(td.contains("    email: NotRequired[str]"));
    assert!(td.contains("class EventChangesItem(TypedDict):"));
    assert!(td.contains("    from_: str  # JSON key: 'from'"));
    assert!(td.contains(
        "    type: Literal['issue_comment.created', 'pull_request.closed', 'pull_request.opened', 'push']"
    ));
    assert!(td.contains("    target_id: str | int"));
    assert!(td.contains("    retry: NotRequired[int | None]"));
    assert!(td.contains("    changes: NotRequired[list[EventChangesItem]]"));
    let top_imports: Vec<&str> = td
        .lines()
        .filter(|l| l.starts_with("from typing import"))
        .collect();
    assert_eq!(top_imports, vec!["from typing import Literal, TypedDict"]);
    assert!(td.contains("    from typing import NotRequired"));
    let users = fs::read_to_string(examples().join("users_typeddict.py")).unwrap();
    assert!(users.contains("class User(TypedDict):"));
    assert!(users.contains("class UserAddress(TypedDict):"));
    assert!(users.contains("    manager_id: NotRequired[int | None]"));
}

#[test]
fn committed_dataclass_outputs() {
    let dc = fs::read_to_string(examples().join("events_dataclass.py")).unwrap();
    assert!(dc.contains("@dataclass\nclass EventActor:"));
    assert!(dc.contains("    email: str | None = None"));
    assert!(dc.contains("    actor: EventActor | None = None"));
    assert!(dc.contains("    changes: list[EventChangesItem] | None = None"));
    assert!(dc.contains("    merged_at: str | None\n"));
    let users = fs::read_to_string(examples().join("users_dataclass.py")).unwrap();
    assert!(users.contains("@dataclass(frozen=True)"));
    assert!(users.contains("class User:"));
    assert!(users.contains("    manager_id: int | None = None"));
    assert!(users.contains("    address: UserAddress"));
}

#[test]
fn version_command_matches_cargo_version() {
    let out = Command::new(BIN).arg("version").output().unwrap();
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!("json-schema-gen {}\n", VERSION)
    );
}
