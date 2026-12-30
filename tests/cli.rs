//! End-to-end CLI tests against the compiled binary (stdout, stderr, exit codes, files).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use json_schema_gen::json::{self, JsonValue};
use json_schema_gen::VERSION;

const BIN: &str = env!("CARGO_BIN_EXE_json-schema-gen");

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> TempDir {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let path =
            std::env::temp_dir().join(format!("jsg_cli_{}_{}_{}", std::process::id(), tag, n));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        TempDir { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn write(&self, rel: &str, content: &str) -> PathBuf {
        let target = self.path.join(rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&target, content).unwrap();
        target
    }

    fn write_bytes(&self, rel: &str, bytes: &[u8]) -> PathBuf {
        let target = self.path.join(rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&target, bytes).unwrap();
        target
    }

    fn p(&self, rel: &str) -> String {
        self.path.join(rel).to_string_lossy().into_owned()
    }

    /// events.jsonl + users.json mirroring the v0.1.0 CLI tests.
    fn samples(tag: &str) -> TempDir {
        let dir = TempDir::new(tag);
        let events_text = [
            "{\"id\": 1, \"kind\": \"click\", \"at\": \"2026-12-01T09:15:00Z\", \"who\": {\"name\": \"a\"}}",
            "{\"id\": 2, \"kind\": \"view\", \"at\": \"2026-12-01T09:16:00Z\", \"who\": {\"name\": \"b\", \"email\": \"b@example.com\"}}",
            "{\"id\": 3, \"kind\": \"click\", \"at\": \"2026-12-01T09:17:00Z\", \"who\": {\"name\": \"c\"}}",
            "{\"id\": 4, \"kind\": \"click\", \"at\": \"2026-12-01T09:18:00Z\", \"who\": {\"name\": \"d\"}}",
        ]
        .join("\n")
            + "\n";
        dir.write("events.jsonl", &events_text);
        dir.write(
            "users.json",
            "[{\"id\": 1, \"tags\": [\"a\"]}, {\"id\": 2, \"tags\": []}]",
        );
        dir
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn run(args: &[&str]) -> Output {
    Command::new(BIN).args(args).output().expect("binary runs")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn code(out: &Output) -> i32 {
    out.status.code().unwrap_or(-1)
}

fn parse(text: &str) -> JsonValue {
    json::parse(text).expect("valid JSON output")
}

#[test]
fn version_command() {
    let out = run(&["version"]);
    assert_eq!(code(&out), 0);
    assert_eq!(stdout(&out), format!("json-schema-gen {}\n", VERSION));
}

#[test]
fn dash_dash_version_flag() {
    let out = run(&["--version"]);
    assert_eq!(code(&out), 0);
    assert!(stdout(&out).contains(VERSION));
}

#[test]
fn schema_stdout_is_draft_2020_12_json() {
    let dir = TempDir::samples("schema");
    let events = dir.p("events.jsonl");
    let out = run(&["schema", &events, "--title", "Event", "--detect-formats"]);
    assert_eq!(code(&out), 0);
    let doc = parse(&stdout(&out));
    assert_eq!(
        doc.get("$schema").unwrap().as_str(),
        Some("https://json-schema.org/draft/2020-12/schema")
    );
    assert_eq!(doc.get("title").unwrap().as_str(), Some("Event"));
    assert_eq!(doc.get("type").unwrap().as_str(), Some("object"));
    assert_eq!(
        doc.get("required").unwrap(),
        &JsonValue::Array(vec![
            JsonValue::str("id"),
            JsonValue::str("kind"),
            JsonValue::str("at"),
            JsonValue::str("who"),
        ])
    );
    let props = doc.get("properties").unwrap();
    assert_eq!(
        props.get("at").unwrap().get("format").unwrap().as_str(),
        Some("date-time")
    );
    assert_eq!(
        props.get("kind").unwrap().get("enum").unwrap(),
        &JsonValue::Array(vec![JsonValue::str("click"), JsonValue::str("view")])
    );
    assert_eq!(
        props
            .get("who")
            .unwrap()
            .get("properties")
            .unwrap()
            .get("email")
            .unwrap()
            .get("format")
            .unwrap()
            .as_str(),
        Some("email")
    );
}

#[test]
fn schema_without_detect_formats_has_no_format() {
    let dir = TempDir::samples("nofmt");
    let events = dir.p("events.jsonl");
    let out = run(&["schema", &events]);
    assert_eq!(code(&out), 0);
    let doc = parse(&stdout(&out));
    assert!(doc
        .get("properties")
        .unwrap()
        .get("at")
        .unwrap()
        .get("format")
        .is_none());
    assert!(doc.get("title").is_none());
}

#[test]
fn schema_strict_required() {
    let dir = TempDir::samples("strict");
    let events = dir.p("events.jsonl");
    let out = run(&["schema", &events, "--strict-required"]);
    assert_eq!(code(&out), 0);
    let doc = parse(&stdout(&out));
    assert_eq!(
        doc.get("properties")
            .unwrap()
            .get("who")
            .unwrap()
            .get("required")
            .unwrap(),
        &JsonValue::Array(vec![JsonValue::str("name"), JsonValue::str("email")])
    );
}

#[test]
fn schema_output_file_and_stderr_note() {
    let dir = TempDir::samples("out");
    let events = dir.p("events.jsonl");
    let target = dir.path().join("out.schema.json");
    let out = run(&["schema", &events, "--output", target.to_str().unwrap()]);
    assert_eq!(code(&out), 0);
    assert_eq!(stdout(&out), "");
    assert_eq!(stderr(&out).trim(), format!("wrote {}", target.display()));
    let doc = parse(&fs::read_to_string(&target).unwrap());
    assert_eq!(doc.get("type").unwrap().as_str(), Some("object"));
}

#[test]
fn schema_merges_multiple_files() {
    let dir = TempDir::samples("merge");
    let events = dir.p("events.jsonl");
    let users = dir.p("users.json");
    let out = run(&["schema", &events, &users]);
    assert_eq!(code(&out), 0);
    let doc = parse(&stdout(&out));
    assert_eq!(
        doc.get("required").unwrap(),
        &JsonValue::Array(vec![JsonValue::str("id")])
    );
    match doc.get("properties").unwrap() {
        JsonValue::Object(entries) => {
            let keys: Vec<&str> = entries.iter().map(|(k, _)| k.as_str()).collect();
            assert_eq!(keys, vec!["id", "kind", "at", "who", "tags"]);
        }
        _ => panic!("properties must be an object"),
    }
}

#[test]
fn typeddict_output() {
    let dir = TempDir::samples("td");
    let events = dir.p("events.jsonl");
    let out = run(&["typeddict", &events]);
    assert_eq!(code(&out), 0);
    let code_text = stdout(&out);
    assert!(code_text.contains("class Events(TypedDict):"));
    assert!(code_text.contains("class EventsWho(TypedDict):"));
    assert!(code_text.contains("    kind: Literal['click', 'view']"));
    assert!(code_text.contains("    email: NotRequired[str]"));
    assert!(code_text.contains("from typing import Literal, TypedDict"));
}

#[test]
fn typeddict_name_and_output() {
    let dir = TempDir::samples("tdname");
    let events = dir.p("events.jsonl");
    let target = dir.path().join("events_typeddict.py");
    let out = run(&[
        "typeddict",
        &events,
        "--name",
        "event-model",
        "--output",
        target.to_str().unwrap(),
    ]);
    assert_eq!(code(&out), 0);
    assert!(stderr(&out).contains(&format!("wrote {}", target.display())));
    let text = fs::read_to_string(&target).unwrap();
    assert!(text.contains("class EventModel(TypedDict):"));
}

#[test]
fn dataclass_output_and_frozen() {
    let dir = TempDir::samples("dc");
    let events = dir.p("events.jsonl");
    let target = dir.path().join("events_dataclass.py");
    let out = run(&[
        "dataclass",
        &events,
        "--name",
        "Event",
        "--frozen",
        "--output",
        target.to_str().unwrap(),
    ]);
    assert_eq!(code(&out), 0);
    let text = fs::read_to_string(&target).unwrap();
    assert!(text.contains("@dataclass(frozen=True)"));
    assert!(text.contains("class Event:"));
    assert!(text.contains("    email: str | None = None"));
}

#[test]
fn dataclass_default_name() {
    let dir = TempDir::samples("dcdef");
    let events = dir.p("events.jsonl");
    let out = run(&["dataclass", &events]);
    assert_eq!(code(&out), 0);
    assert!(stdout(&out).contains("class Events:"));
}

#[test]
fn json_array_file_uses_elements_as_samples() {
    let dir = TempDir::samples("arr");
    let users = dir.p("users.json");
    let out = run(&["schema", &users, "--title", "User"]);
    assert_eq!(code(&out), 0);
    let doc = parse(&stdout(&out));
    let tags = doc.get("properties").unwrap().get("tags").unwrap();
    assert_eq!(tags.get("type").unwrap().as_str(), Some("array"));
    assert_eq!(
        tags.get("items").unwrap().get("type").unwrap().as_str(),
        Some("string")
    );
    assert_eq!(
        doc.get("required").unwrap(),
        &JsonValue::Array(vec![JsonValue::str("id"), JsonValue::str("tags")])
    );
}

#[test]
fn missing_file_is_exit_1() {
    let dir = TempDir::new("missing");
    let out = run(&["schema", &dir.p("nope.json")]);
    assert_eq!(code(&out), 1);
    assert!(stderr(&out).contains("cannot read"));
    assert!(stderr(&out).contains("No such file or directory"));
}

#[test]
fn directory_is_exit_1() {
    let dir = TempDir::new("dir");
    let out = run(&["schema", dir.path().to_str().unwrap()]);
    assert_eq!(code(&out), 1);
    assert!(stderr(&out).contains("cannot read"));
}

#[test]
fn invalid_json_is_exit_1_with_position() {
    let dir = TempDir::new("badjson");
    let bad = dir.write("bad.json", "{broken");
    let out = run(&["schema", bad.to_str().unwrap()]);
    assert_eq!(code(&out), 1);
    let err = stderr(&out);
    assert!(err.contains("invalid JSON"));
    assert!(err.contains("Expecting property name enclosed in double quotes"));
    assert!(err.contains("(line 1, column 2)"));
}

#[test]
fn invalid_jsonl_line_is_exit_1() {
    let dir = TempDir::new("badjsonl");
    let bad = dir.write("bad.jsonl", "{\"a\": 1}\nnot json\n");
    let out = run(&["typeddict", bad.to_str().unwrap()]);
    assert_eq!(code(&out), 1);
    let err = stderr(&out);
    assert!(err.contains("invalid JSON on line 2"));
    assert!(err.contains("Expecting value"));
}

#[test]
fn empty_input_is_exit_1() {
    let dir = TempDir::new("empty");
    let empty = dir.write("empty.json", "[]");
    let out = run(&["schema", empty.to_str().unwrap()]);
    assert_eq!(code(&out), 1);
    assert!(stderr(&out).contains("no JSON samples found"));
    let blank = dir.write("blank.jsonl", "\n\n");
    let out = run(&["dataclass", blank.to_str().unwrap()]);
    assert_eq!(code(&out), 1);
    assert!(stderr(&out).contains("no JSON samples found"));
}

#[test]
fn invalid_utf8_is_exit_1() {
    let dir = TempDir::new("utf8");
    let bad = dir.write_bytes("bad.json", b"\xff\xfe\x00");
    let out = run(&["schema", bad.to_str().unwrap()]);
    assert_eq!(code(&out), 1);
    assert!(stderr(&out).contains("UTF-8"));
}

#[test]
fn unwritable_output_is_exit_1() {
    let dir = TempDir::samples("unwritable");
    let events = dir.p("events.jsonl");
    let out = run(&[
        "typeddict",
        &events,
        "--output",
        &dir.p("missing-dir/out.py"),
    ]);
    assert_eq!(code(&out), 1);
    assert!(stderr(&out).contains("cannot write"));
}

#[test]
fn bad_option_and_missing_args_exit_2() {
    let dir = TempDir::samples("badopt");
    let events = dir.p("events.jsonl");
    let out = run(&["schema", &events, "--format", "yaml"]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("unrecognized arguments: --format yaml"));
    let out = run(&["schema"]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("the following arguments are required: FILE"));
    let out = run(&["typeddict"]);
    assert_eq!(code(&out), 2);
    assert_eq!(code(&run(&[])), 2);
    assert_eq!(code(&run(&["nope"])), 2);
    let out = run(&["dataclass", &events, "--bogus"]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("unrecognized arguments: --bogus"));
}

#[test]
fn flag_with_explicit_value_and_missing_option_value() {
    let dir = TempDir::samples("flagval");
    let events = dir.p("events.jsonl");
    let out = run(&["dataclass", &events, "--frozen=1"]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("argument --frozen: ignored explicit argument '1'"));
    let out = run(&["schema", &events, "--title"]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("argument --title: expected one argument"));
    let out = run(&["schema", "--title"]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("argument --title: expected one argument"));
}

#[test]
fn unrecognized_arguments_use_top_level_usage() {
    let dir = TempDir::samples("unrec");
    let events = dir.p("events.jsonl");
    let out = run(&["schema", &events, "--bogus"]);
    assert_eq!(code(&out), 2);
    let err = stderr(&out);
    assert!(err.starts_with("usage: json-schema-gen [-h] [--version]"));
    assert!(err.contains("json-schema-gen: error: unrecognized arguments: --bogus"));
}

#[test]
fn help_screens_exit_0() {
    let top = run(&["--help"]);
    assert_eq!(code(&top), 0);
    assert!(stdout(&top).starts_with("usage: json-schema-gen"));
    let schema = run(&["schema", "-h"]);
    assert_eq!(code(&schema), 0);
    assert!(stdout(&schema).contains("--detect-formats"));
    let dc = run(&["dataclass", "--help"]);
    assert_eq!(code(&dc), 0);
    assert!(stdout(&dc).contains("--frozen"));
}

#[test]
fn option_equals_form_and_dashdash() {
    let dir = TempDir::samples("eq");
    let events = dir.p("events.jsonl");
    let out = run(&["schema", "--title=MyEvent", &events]);
    assert_eq!(code(&out), 0);
    let doc = parse(&stdout(&out));
    assert_eq!(doc.get("title").unwrap().as_str(), Some("MyEvent"));
    let out = run(&["schema", "--", &events]);
    assert_eq!(code(&out), 0);
}

#[test]
fn unicode_and_special_keys_become_valid_identifiers() {
    let dir = TempDir::new("keys");
    let f = dir.write(
        "keys.jsonl",
        "{\"from\": \"a\", \"2fa\": true, \"user-id\": 1, \"이름\": \"값\", \"\": 0}\n",
    );
    let out = run(&["typeddict", f.to_str().unwrap(), "--name", "Msg"]);
    assert_eq!(code(&out), 0);
    let text = stdout(&out);
    assert!(text.contains("    from_: str  # JSON key: 'from'"));
    assert!(text.contains("    _2fa: bool  # JSON key: '2fa'"));
    assert!(text.contains("    user_id: int  # JSON key: 'user-id'"));
    assert!(text.contains("    이름: str"));
    assert!(text.contains("    field: int  # JSON key: ''"));
}
