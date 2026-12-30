//! Infer a JSON Schema (Draft 2020-12) from sample JSON values.

use crate::json::{obj_set, JsonValue};
use crate::pytext::is_py_space;

pub const JSON_SCHEMA_DIALECT: &str = "https://json-schema.org/draft/2020-12/schema";

/// Enum candidates: at least this many string samples ...
pub const ENUM_MIN_SAMPLES: usize = 4;
/// ... at most this many distinct values ...
pub const ENUM_MAX_DISTINCT: usize = 5;
/// ... and the distinct values make up at most half of the samples.
pub const ENUM_MAX_RATIO: usize = 2;

/// Merged type evidence collected from every sample that reached this position.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TypeInfo {
    pub null: bool,
    pub seen_bool: bool,
    pub seen_integer: bool,
    pub seen_number: bool,
    pub seen_string: bool,
    pub seen_array: bool,
    pub seen_object: bool,
    pub strings: Vec<String>,
    pub items: Option<Box<TypeInfo>>,
    pub array_samples: usize,
    /// Properties in first-seen order (Python `properties` dict order).
    pub properties: Vec<(String, TypeInfo)>,
    /// Per-property sample counts, parallel to `properties` (Python `prop_counts`).
    pub counts: Vec<usize>,
    pub object_samples: usize,
    /// Property name -> index in `properties` (lookup accelerator only).
    index: std::collections::HashMap<String, usize>,
}

impl TypeInfo {
    /// Number of object samples at this node that carried `key`.
    pub fn prop_count(&self, key: &str) -> usize {
        self.index.get(key).map(|&i| self.counts[i]).unwrap_or(0)
    }

    fn observe_property(&mut self, key: &str) -> &mut TypeInfo {
        let i = match self.index.get(key) {
            Some(&i) => i,
            None => {
                let i = self.properties.len();
                self.properties.push((key.to_string(), TypeInfo::default()));
                self.counts.push(0);
                self.index.insert(key.to_string(), i);
                i
            }
        };
        self.counts[i] += 1;
        &mut self.properties[i].1
    }
}

/// Fold one observed `value` into `node` (recursively for arrays and objects).
pub fn add_value(node: &mut TypeInfo, value: &JsonValue) {
    match value {
        JsonValue::Null => node.null = true,
        JsonValue::Bool(_) => node.seen_bool = true,
        JsonValue::Int(_) | JsonValue::BigInt(_) => node.seen_integer = true,
        JsonValue::Float(_) => node.seen_number = true,
        JsonValue::Str(s) => {
            node.seen_string = true;
            node.strings.push(s.clone());
        }
        JsonValue::Array(items) => {
            node.seen_array = true;
            node.array_samples += 1;
            if node.items.is_none() {
                node.items = Some(Box::new(TypeInfo::default()));
            }
            let child = node.items.as_mut().unwrap();
            for item in items {
                add_value(child, item);
            }
        }
        JsonValue::Object(entries) => {
            node.seen_object = true;
            node.object_samples += 1;
            for (key, item) in entries {
                let child = node.observe_property(key);
                add_value(child, item);
            }
        }
    }
}

/// Build the merged `TypeInfo` for a non-empty list of samples.
pub fn infer_types(samples: &[JsonValue]) -> Result<TypeInfo, String> {
    if samples.is_empty() {
        return Err("infer_types() requires at least one sample".to_string());
    }
    let mut root = TypeInfo::default();
    for sample in samples {
        add_value(&mut root, sample);
    }
    Ok(root)
}

/// Non-null JSON types seen at `node`, in canonical order (`integer` folds into `number`).
pub fn json_types(node: &TypeInfo) -> Vec<&'static str> {
    let mut types: Vec<&'static str> = Vec::new();
    if node.seen_object {
        types.push("object");
    }
    if node.seen_array {
        types.push("array");
    }
    if node.seen_string {
        types.push("string");
    }
    if node.seen_number || node.seen_integer {
        types.push(if node.seen_number {
            "number"
        } else {
            "integer"
        });
    }
    if node.seen_bool {
        types.push("boolean");
    }
    types
}

// --------------------------------------------------------------------------- formats

/// Strip the single trailing `\n` that Python regex `$` allows before end of string.
fn dollar_candidate(value: &str) -> &str {
    value.strip_suffix('\n').unwrap_or(value)
}

fn all_ascii_digits(s: &str, count: usize) -> bool {
    s.len() == count && s.bytes().all(|b| b.is_ascii_digit())
}

fn parse_fixed_digits(s: &str, count: usize) -> Option<u32> {
    if all_ascii_digits(s, count) {
        s.parse::<u32>().ok()
    } else {
        None
    }
}

fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

fn valid_date_parts(year: u32, month: u32, day: u32) -> bool {
    (1..=9999).contains(&year)
        && (1..=12).contains(&month)
        && day >= 1
        && day <= days_in_month(year, month)
}

fn is_datetime(value: &str) -> bool {
    // `$` tolerance: a trailing newline may satisfy `$`, but fromisoformat then rejects it.
    if value.ends_with('\n') {
        return false;
    }
    let s = value;
    if s.len() < 19 || !s.is_ascii() {
        return false;
    }
    let b = s.as_bytes();
    let Some(year) = parse_fixed_digits(&s[0..4], 4) else {
        return false;
    };
    if b[4] != b'-' {
        return false;
    }
    let Some(month) = parse_fixed_digits(&s[5..7], 2) else {
        return false;
    };
    if b[7] != b'-' {
        return false;
    }
    let Some(day) = parse_fixed_digits(&s[8..10], 2) else {
        return false;
    };
    if !matches!(b[10], b'T' | b't' | b' ') {
        return false;
    }
    let Some(hour) = parse_fixed_digits(&s[11..13], 2) else {
        return false;
    };
    if b[13] != b':' {
        return false;
    }
    let Some(minute) = parse_fixed_digits(&s[14..16], 2) else {
        return false;
    };
    if b[16] != b':' {
        return false;
    }
    let Some(second) = parse_fixed_digits(&s[17..19], 2) else {
        return false;
    };
    let mut rest = &s[19..];
    if let Some(after_dot) = rest.strip_prefix('.') {
        let digits = after_dot.bytes().take_while(|c| c.is_ascii_digit()).count();
        if digits == 0 {
            return false;
        }
        rest = &after_dot[digits..];
    }
    // offset: Z | z | ±HH:MM (must consume the whole string)
    let offset_ok = if rest == "Z" || rest == "z" {
        true
    } else if rest.len() == 6
        && matches!(rest.as_bytes()[0], b'+' | b'-')
        && rest.as_bytes()[3] == b':'
    {
        match (
            parse_fixed_digits(&rest[1..3], 2),
            parse_fixed_digits(&rest[4..6], 2),
        ) {
            (Some(hh), Some(mm)) => hh <= 23 && mm <= 59,
            _ => false,
        }
    } else {
        false
    };
    if !offset_ok {
        return false;
    }
    valid_date_parts(year, month, day) && hour <= 23 && minute <= 59 && second <= 59
}

fn is_date(value: &str) -> bool {
    if value.ends_with('\n') {
        return false;
    }
    if value.len() != 10 || !value.is_ascii() {
        return false;
    }
    let b = value.as_bytes();
    if b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let (Some(year), Some(month), Some(day)) = (
        parse_fixed_digits(&value[0..4], 4),
        parse_fixed_digits(&value[5..7], 2),
        parse_fixed_digits(&value[8..10], 2),
    ) else {
        return false;
    };
    valid_date_parts(year, month, day)
}

fn is_uuid(value: &str) -> bool {
    let s = dollar_candidate(value);
    if s.len() != 36 {
        return false;
    }
    for (i, ch) in s.chars().enumerate() {
        let ok = if matches!(i, 8 | 13 | 18 | 23) {
            ch == '-'
        } else {
            ch.is_ascii_hexdigit()
        };
        if !ok {
            return false;
        }
    }
    true
}

fn is_email(value: &str) -> bool {
    let s = dollar_candidate(value);
    let n_at = s.chars().filter(|&c| c == '@').count();
    if n_at != 1 {
        return false;
    }
    let Some((local, domain)) = s.split_once('@') else {
        return false;
    };
    if local.is_empty() || local.chars().any(is_py_space) {
        return false;
    }
    if domain.is_empty() || domain.chars().any(|c| is_py_space(c) || c == '@') {
        return false;
    }
    // `[^@\s]+\.[^@\s]+` — a dot that is not the first or last character.
    match domain.rfind('.') {
        Some(pos) => pos > 0 && pos + 1 < domain.len(),
        None => false,
    }
}

fn is_uri(value: &str) -> bool {
    let s = dollar_candidate(value);
    let Some(pos) = s.find("://") else {
        return false;
    };
    let scheme = &s[..pos];
    let rest = &s[pos + 3..];
    if scheme.is_empty() {
        return false;
    }
    let mut chars = scheme.chars();
    let first = chars.next().unwrap();
    if !first.is_ascii_alphabetic() {
        return false;
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '.' || c == '-') {
        return false;
    }
    !rest.is_empty() && !rest.chars().any(is_py_space)
}

/// Checked in this order; a format is attached when every observed string matches it.
pub fn detect_format(values: &[String]) -> Option<&'static str> {
    if values.is_empty() {
        return None;
    }
    type FormatCheck = (&'static str, fn(&str) -> bool);
    let checks: [FormatCheck; 5] = [
        ("date-time", is_datetime),
        ("date", is_date),
        ("uuid", is_uuid),
        ("email", is_email),
        ("uri", is_uri),
    ];
    for (name, check) in checks {
        if values.iter().all(|v| check(v)) {
            return Some(name);
        }
    }
    None
}

/// Sorted distinct values when they look like a closed enum, else `None`.
pub fn enum_candidates(values: &[String]) -> Option<Vec<String>> {
    if values.len() < ENUM_MIN_SAMPLES {
        return None;
    }
    let mut distinct: Vec<String> = values.to_vec();
    distinct.sort();
    distinct.dedup();
    if !(2..=ENUM_MAX_DISTINCT).contains(&distinct.len()) {
        return None;
    }
    if distinct.len() * ENUM_MAX_RATIO > values.len() {
        return None;
    }
    Some(distinct)
}

fn string_extras(node: &TypeInfo, detect_formats: bool) -> Vec<(String, JsonValue)> {
    if detect_formats {
        if let Some(fmt) = detect_format(&node.strings) {
            return vec![("format".to_string(), JsonValue::str(fmt))];
        }
    }
    if let Some(values) = enum_candidates(&node.strings) {
        return vec![(
            "enum".to_string(),
            JsonValue::Array(values.into_iter().map(JsonValue::Str).collect()),
        )];
    }
    Vec::new()
}

fn type_schema(
    type_name: &str,
    node: &TypeInfo,
    detect_formats: bool,
    strict_required: bool,
) -> Vec<(String, JsonValue)> {
    let mut schema: Vec<(String, JsonValue)> =
        vec![("type".to_string(), JsonValue::str(type_name))];
    if type_name == "object" {
        let mut properties: Vec<(String, JsonValue)> = Vec::new();
        let mut required: Vec<String> = Vec::new();
        for (key, child) in &node.properties {
            let child_schema =
                JsonValue::Object(to_schema_entries(child, detect_formats, strict_required));
            properties.push((key.clone(), child_schema));
            if strict_required || node.prop_count(key) >= node.object_samples {
                required.push(key.clone());
            }
        }
        if !properties.is_empty() {
            schema.push(("properties".to_string(), JsonValue::Object(properties)));
        }
        if !required.is_empty() {
            schema.push((
                "required".to_string(),
                JsonValue::Array(required.into_iter().map(JsonValue::Str).collect()),
            ));
        }
    } else if type_name == "array" {
        let empty = TypeInfo::default();
        let item_node = match &node.items {
            Some(items) => items.as_ref(),
            None => &empty,
        };
        schema.push((
            "items".to_string(),
            JsonValue::Object(to_schema_entries(
                item_node,
                detect_formats,
                strict_required,
            )),
        ));
    } else if type_name == "string" {
        for (k, v) in string_extras(node, detect_formats) {
            obj_set(&mut schema, &k, v);
        }
    }
    schema
}

fn to_schema_entries(
    node: &TypeInfo,
    detect_formats: bool,
    strict_required: bool,
) -> Vec<(String, JsonValue)> {
    let types = json_types(node);
    if types.is_empty() {
        if node.null {
            return vec![("type".to_string(), JsonValue::str("null"))];
        }
        return Vec::new();
    }
    if types.len() == 1 {
        let mut schema = type_schema(types[0], node, detect_formats, strict_required);
        if node.null {
            obj_set(
                &mut schema,
                "type",
                JsonValue::Array(vec![JsonValue::str(types[0]), JsonValue::str("null")]),
            );
        }
        return schema;
    }
    let mut variants: Vec<JsonValue> = types
        .iter()
        .map(|t| JsonValue::Object(type_schema(t, node, detect_formats, strict_required)))
        .collect();
    if node.null {
        variants.push(JsonValue::Object(vec![(
            "type".to_string(),
            JsonValue::str("null"),
        )]));
    }
    vec![("anyOf".to_string(), JsonValue::Array(variants))]
}

/// Render `node` as a JSON Schema fragment.
pub fn to_schema(node: &TypeInfo, detect_formats: bool, strict_required: bool) -> JsonValue {
    JsonValue::Object(to_schema_entries(node, detect_formats, strict_required))
}

/// Infer the root JSON Schema document for `samples`.
pub fn infer_schema(
    samples: &[JsonValue],
    title: Option<&str>,
    strict_required: bool,
    detect_formats: bool,
) -> Result<JsonValue, String> {
    let root = infer_types(samples)?;
    let mut document: Vec<(String, JsonValue)> =
        vec![("$schema".to_string(), JsonValue::str(JSON_SCHEMA_DIALECT))];
    if let Some(t) = title {
        if !t.is_empty() {
            document.push(("title".to_string(), JsonValue::str(t)));
        }
    }
    for (k, v) in to_schema_entries(&root, detect_formats, strict_required) {
        obj_set(&mut document, &k, v);
    }
    Ok(JsonValue::Object(document))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::parse;

    fn schema_of(samples: &[&str]) -> JsonValue {
        let values: Vec<JsonValue> = samples.iter().map(|s| parse(s).unwrap()).collect();
        infer_schema(&values, None, false, false).unwrap()
    }

    #[test]
    fn scalar_types() {
        assert_eq!(
            schema_of(&["1"]).get("type").unwrap().as_str(),
            Some("integer")
        );
        assert_eq!(
            schema_of(&["1.5"]).get("type").unwrap().as_str(),
            Some("number")
        );
        assert_eq!(
            schema_of(&["true"]).get("type").unwrap().as_str(),
            Some("boolean")
        );
        assert_eq!(
            schema_of(&["\"x\""]).get("type").unwrap().as_str(),
            Some("string")
        );
        assert_eq!(
            schema_of(&["null"]).get("type").unwrap().as_str(),
            Some("null")
        );
    }

    #[test]
    fn bool_is_not_an_integer_and_int_float_merge() {
        let doc = schema_of(&["true", "1"]);
        assert_eq!(
            doc.get("anyOf").unwrap(),
            &JsonValue::Array(vec![
                JsonValue::obj(vec![("type", JsonValue::str("integer"))]),
                JsonValue::obj(vec![("type", JsonValue::str("boolean"))]),
            ])
        );
        assert_eq!(
            schema_of(&["1", "2.5"]).get("type").unwrap().as_str(),
            Some("number")
        );
    }

    #[test]
    fn nullable_and_any_of_order() {
        let doc = schema_of(&["\"a\"", "null"]);
        assert_eq!(
            doc.get("type").unwrap(),
            &JsonValue::Array(vec![JsonValue::str("string"), JsonValue::str("null")])
        );
        let doc = schema_of(&["null", "1.5", "\"a\"", "true", "[1]", "{\"k\": 1}"]);
        let variants = doc.get("anyOf").unwrap();
        match variants {
            JsonValue::Array(items) => {
                let firsts: Vec<&JsonValue> =
                    items.iter().map(|v| v.get("type").unwrap()).collect();
                assert_eq!(firsts.len(), 6);
                assert_eq!(firsts[0].as_str(), Some("object"));
                assert_eq!(firsts[1].as_str(), Some("array"));
                assert_eq!(firsts[2].as_str(), Some("string"));
                assert_eq!(firsts[3].as_str(), Some("number"));
                assert_eq!(firsts[4].as_str(), Some("boolean"));
                assert_eq!(firsts[5].as_str(), Some("null"));
            }
            _ => panic!("expected anyOf array"),
        }
    }

    #[test]
    fn object_required_is_intersection() {
        let doc = schema_of(&[
            "{\"id\": 1, \"name\": \"a\"}",
            "{\"id\": 2, \"extra\": true}",
        ]);
        let keys: Vec<&str> = match doc.get("properties").unwrap() {
            JsonValue::Object(entries) => entries.iter().map(|(k, _)| k.as_str()).collect(),
            _ => panic!(),
        };
        assert_eq!(keys, vec!["id", "name", "extra"]);
        assert_eq!(
            doc.get("required").unwrap(),
            &JsonValue::Array(vec![JsonValue::str("id")])
        );
    }

    #[test]
    fn enum_rule_boundaries() {
        let e = |v: &[&str]| enum_candidates(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(
            e(&["a", "b", "a", "b"]),
            Some(vec!["a".to_string(), "b".to_string()])
        );
        assert_eq!(e(&["a", "b", "c", "a"]), None);
        assert_eq!(e(&["a", "b", "c"]), None);
        assert_eq!(e(&["a"]), None);
        assert_eq!(e(&["a", "b", "c", "d", "e", "f", "a", "b", "c", "d"]), None);
        assert_eq!(e(&[]), None);
    }

    #[test]
    fn formats() {
        let f = |v: &str| detect_format(&[v.to_string()]);
        assert_eq!(f("2026-12-01T09:15:00Z"), Some("date-time"));
        assert_eq!(f("2026-12-01T09:15:00+09:00"), Some("date-time"));
        assert_eq!(f("2026-12-01 09:15:00.123Z"), Some("date-time"));
        assert_eq!(f("2026-12-01"), Some("date"));
        assert_eq!(f("3f2b8c1e-9a4d-4f6b-8e2a-1c5d7f9b0a3e"), Some("uuid"));
        assert_eq!(f("partrita@example.com"), Some("email"));
        assert_eq!(
            f("https://github.com/partrita/json-schema-gen"),
            Some("uri")
        );
        assert_eq!(f("2026-13-40T09:15:00Z"), None);
        assert_eq!(f("2026-13-40"), None);
        assert_eq!(f("2026-12-01T09:15"), None);
        assert_eq!(f("not-a-uuid"), None);
        assert_eq!(f("not-an-email"), None);
        assert_eq!(f("github.com/partrita"), None);
        assert_eq!(f("plain text"), None);
    }

    #[test]
    fn format_takes_precedence_over_enum() {
        let values: Vec<String> = ["a@b.co", "c@d.co", "a@b.co", "c@d.co"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let contacts: Vec<JsonValue> = values
            .iter()
            .map(|v| JsonValue::obj(vec![("contact", JsonValue::str(v))]))
            .collect();
        let doc = infer_schema(&contacts, None, false, true).unwrap();
        let contact = match doc.get("properties").unwrap().get("contact").unwrap() {
            JsonValue::Object(entries) => entries.clone(),
            _ => panic!(),
        };
        assert!(contact
            .iter()
            .any(|(k, v)| k == "format" && *v == JsonValue::str("email")));
        assert!(!contact.iter().any(|(k, _)| k == "enum"));
        let doc = infer_schema(&contacts, None, false, false).unwrap();
        let contact = doc.get("properties").unwrap().get("contact").unwrap();
        assert_eq!(
            contact.get("enum"),
            Some(&JsonValue::Array(vec![
                JsonValue::str("a@b.co"),
                JsonValue::str("c@d.co")
            ]))
        );
        assert_eq!(detect_format(&values), Some("email"));
    }

    #[test]
    fn title_and_dialect_order() {
        let doc =
            infer_schema(&[parse("{\"a\": 1}").unwrap()], Some("Thing"), false, false).unwrap();
        match &doc {
            JsonValue::Object(entries) => {
                let keys: Vec<&str> = entries.iter().map(|(k, _)| k.as_str()).collect();
                assert_eq!(&keys[..3], &["$schema", "title", "type"]);
            }
            _ => panic!(),
        }
        assert_eq!(
            doc.get("$schema").unwrap().as_str(),
            Some(JSON_SCHEMA_DIALECT)
        );
    }
}
