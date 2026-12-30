//! Load JSON / JSONL sample files into a flat list of sample values.

use std::fmt;

use crate::json::{self, JsonValue};
use crate::pytext::{py_lower, py_splitlines, py_strip};

pub const JSONL_SUFFIXES: [&str; 2] = [".jsonl", ".ndjson"];

/// A user-facing input/parse error (CLI exit code 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputError(pub String);

impl fmt::Display for InputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for InputError {}

fn os_error_text(err: &std::io::Error) -> String {
    match err.raw_os_error() {
        Some(2) => "No such file or directory".to_string(),
        Some(13) => "Permission denied".to_string(),
        Some(21) => "Is a directory".to_string(),
        Some(20) => "Not a directory".to_string(),
        Some(36) => "File name too long".to_string(),
        _ => err.to_string(),
    }
}

fn format_utf8_error(bytes: &[u8], start: usize, end: usize, reason: &str) -> String {
    if end - start <= 1 {
        format!(
            "'utf-8' codec can't decode byte 0x{:02x} in position {}: {}",
            bytes[start], start, reason
        )
    } else {
        format!(
            "'utf-8' codec can't decode bytes in position {}-{}: {}",
            start,
            end - 1,
            reason
        )
    }
}

/// Validate UTF-8 like CPython's decoder and format its UnicodeDecodeError text.
fn decode_utf8(bytes: &[u8]) -> Result<&str, String> {
    let mut i = 0usize;
    let n = bytes.len();
    while i < n {
        let b = bytes[i];
        if b < 0x80 {
            i += 1;
            continue;
        }
        let (need, second_lo, second_hi) = match b {
            0xC2..=0xDF => (2usize, 0x80u8, 0xBFu8),
            0xE0 => (3, 0xA0, 0xBF),
            0xE1..=0xEC => (3, 0x80, 0xBF),
            0xED => (3, 0x80, 0x9F),
            0xEE..=0xEF => (3, 0x80, 0xBF),
            0xF0 => (4, 0x90, 0xBF),
            0xF1..=0xF3 => (4, 0x80, 0xBF),
            0xF4 => (4, 0x80, 0x8F),
            _ => {
                return Err(format!(
                    "'utf-8' codec can't decode byte 0x{:02x} in position {}: invalid start byte",
                    b, i
                ));
            }
        };
        let mut consumed = 1usize;
        let mut bad = false;
        while consumed < need {
            let idx = i + consumed;
            if idx >= n {
                return Err(format_utf8_error(bytes, i, n, "unexpected end of data"));
            }
            let c = bytes[idx];
            let ok = if consumed == 1 {
                c >= second_lo && c <= second_hi
            } else {
                (0x80..=0xBF).contains(&c)
            };
            if !ok {
                bad = true;
                break;
            }
            consumed += 1;
        }
        if bad {
            return Err(format_utf8_error(
                bytes,
                i,
                i + consumed,
                "invalid continuation byte",
            ));
        }
        i += need;
    }
    Ok(std::str::from_utf8(bytes).unwrap_or(""))
}

/// Final path component (`PurePath.name` for a POSIX path).
fn path_name(path: &str) -> &str {
    match path.rfind('/') {
        Some(idx) => &path[idx + 1..],
        None => path,
    }
}

/// Python `PurePath.suffix` for POSIX paths.
pub fn path_suffix(path: &str) -> String {
    let name = path_name(path);
    match name.rfind('.') {
        Some(i) if i > 0 && i < name.len() - 1 => name[i..].to_string(),
        _ => String::new(),
    }
}

/// Python `PurePath.stem` for POSIX paths.
pub fn path_stem(path: &str) -> String {
    let name = path_name(path);
    let suffix = path_suffix(path);
    if suffix.is_empty() {
        name.to_string()
    } else {
        name[..name.len() - suffix.len()].to_string()
    }
}

fn load_json_text(text: &str, path: &str) -> Result<Vec<JsonValue>, InputError> {
    let data = json::parse(text).map_err(|err| {
        InputError(format!(
            "invalid JSON in {}: {} (line {}, column {})",
            path, err.msg, err.line, err.col
        ))
    })?;
    Ok(match data {
        JsonValue::Array(items) => items,
        other => vec![other],
    })
}

fn load_jsonl_text(text: &str, path: &str) -> Result<Vec<JsonValue>, InputError> {
    let mut samples: Vec<JsonValue> = Vec::new();
    for (idx, line) in py_splitlines(text).iter().enumerate() {
        let lineno = idx + 1;
        let stripped = py_strip(line);
        if stripped.is_empty() {
            continue;
        }
        let value = json::parse(stripped).map_err(|err| {
            InputError(format!(
                "invalid JSON on line {} of {}: {}",
                lineno, path, err.msg
            ))
        })?;
        samples.push(value);
    }
    Ok(samples)
}

pub fn load_file(path: &str) -> Result<Vec<JsonValue>, InputError> {
    let bytes = std::fs::read(path)
        .map_err(|err| InputError(format!("cannot read {}: {}", path, os_error_text(&err))))?;
    let text = decode_utf8(&bytes)
        .map_err(|msg| InputError(format!("cannot decode {} as UTF-8: {}", path, msg)))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let suffix = py_lower(&path_suffix(path));
    if JSONL_SUFFIXES.contains(&suffix.as_str()) {
        load_jsonl_text(text, path)
    } else {
        load_json_text(text, path)
    }
}

/// Load and concatenate samples from every path; an empty result is an error.
pub fn load_samples(paths: &[String]) -> Result<Vec<JsonValue>, InputError> {
    let mut samples: Vec<JsonValue> = Vec::new();
    for path in paths {
        samples.extend(load_file(path)?);
    }
    if samples.is_empty() {
        return Err(InputError(format!(
            "no JSON samples found in: {}",
            paths.join(", ")
        )));
    }
    Ok(samples)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn tmp(name: &str, content: &[u8]) -> String {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("jsg_loader_{}_{}", std::process::id(), n));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, content).unwrap();
        path.to_string_lossy().into_owned()
    }

    #[test]
    fn suffix_and_stem_rules() {
        assert_eq!(path_suffix("events.jsonl"), ".jsonl");
        assert_eq!(path_suffix("a.b.JSONL"), ".JSONL");
        assert_eq!(path_suffix(".jsonl"), "");
        assert_eq!(path_suffix("a."), "");
        assert_eq!(path_suffix("dir.x/name"), "");
        assert_eq!(path_stem("dir.x/events.jsonl"), "events");
        assert_eq!(path_stem(".jsonl"), ".jsonl");
        assert_eq!(path_stem("a.b.jsonl"), "a.b");
    }

    #[test]
    fn json_object_is_one_sample_and_array_splits() {
        let p = tmp("one.json", b"{\"a\": 1}");
        assert_eq!(
            load_file(&p).unwrap(),
            vec![JsonValue::Object(vec![(
                "a".to_string(),
                JsonValue::Int(1)
            )])]
        );
        let p = tmp("many.json", b"[{\"a\": 1}, {\"a\": 2}, null]");
        assert_eq!(load_file(&p).unwrap().len(), 3);
    }

    #[test]
    fn jsonl_skips_blank_lines_and_ndjson_is_jsonl() {
        let p = tmp("events.jsonl", "{\"a\": 1}\n\n   \n{\"a\": 2}\n".as_bytes());
        assert_eq!(load_file(&p).unwrap().len(), 2);
        let p = tmp("x.ndjson", b"[1]\n[2]\n");
        assert_eq!(load_file(&p).unwrap().len(), 2);
    }

    #[test]
    fn bom_is_stripped() {
        let p = tmp("bom.json", b"\xef\xbb\xbf{\"a\": 1}");
        assert_eq!(load_file(&p).unwrap().len(), 1);
    }

    #[test]
    fn error_messages_carry_line_and_column() {
        let p = tmp("bad.json", b"{\n  \"a\": \n}");
        let err = load_file(&p).unwrap_err();
        assert!(err.0.contains("invalid JSON in"));
        assert!(err.0.contains("line 3, column 1"));
        let p = tmp("bad.jsonl", b"{\"a\": 1}\n{\"broken\": \n");
        let err = load_file(&p).unwrap_err();
        assert!(err.0.contains("invalid JSON on line 2"));
    }

    #[test]
    fn missing_and_invalid_utf8() {
        let err = load_file("/nonexistent/x.json").unwrap_err();
        assert!(err.0.contains("cannot read"));
        assert!(err.0.contains("No such file or directory"));
        let p = tmp("bad.json", b"\xff\xfe\x00");
        let err = load_file(&p).unwrap_err();
        assert!(err.0.contains("UTF-8"));
    }

    #[test]
    fn empty_samples_is_an_error() {
        let p = tmp("empty.json", b"[]");
        let err = load_samples(&[p]).unwrap_err();
        assert!(err.0.contains("no JSON samples found"));
    }
}
