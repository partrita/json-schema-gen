//! Generate Python `TypedDict` / `dataclass` stubs from inferred type evidence.

use std::collections::HashSet;

use crate::infer::{enum_candidates, infer_types, json_types, TypeInfo};
use crate::json::JsonValue;
use crate::pyfmt::py_repr_str;
use crate::pytext::{is_keyword, is_py_digit, is_py_identifier, is_word_char};
use crate::{TOOL_NAME, VERSION};

/// Names a generated class must never shadow (imports and builtins used by the generated module).
const RESERVED_CLASS_NAMES: [&str; 8] = [
    "Any",
    "Literal",
    "NotRequired",
    "TypedDict",
    "dataclass",
    "dataclasses",
    "field",
    "typing",
];

/// Turn a file stem, field name or `--name` into a valid PascalCase identifier.
pub fn pascal_case(text: &str) -> String {
    let is_part_char = |c: char| is_word_char(c) && c != '_';
    let mut parts: Vec<&str> = Vec::new();
    let mut start: Option<usize> = None;
    for (idx, ch) in text.char_indices() {
        if is_part_char(ch) {
            if start.is_none() {
                start = Some(idx);
            }
        } else if let Some(s) = start.take() {
            parts.push(&text[s..idx]);
        }
    }
    if let Some(s) = start {
        parts.push(&text[s..]);
    }
    if parts.is_empty() {
        return "Root".to_string();
    }
    let mut name = String::new();
    for part in parts {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            name.extend(first.to_uppercase());
            name.push_str(chars.as_str());
        }
    }
    if let Some(first) = name.chars().next() {
        if is_py_digit(first) {
            name = format!("T{}", name);
        }
    }
    if is_keyword(&name) {
        name.push('_');
    }
    name
}

/// Replace runs of regex `\W` (non word characters) with a single underscore.
fn sub_nonword_plus(text: &str) -> String {
    let mut out = String::new();
    let mut in_run = false;
    for ch in text.chars() {
        if is_word_char(ch) {
            out.push(ch);
            in_run = false;
        } else if !in_run {
            out.push('_');
            in_run = true;
        }
    }
    out
}

/// Map a JSON object key to a unique, valid Python attribute name.
pub fn field_name(key: &str, used: &mut HashSet<String>) -> String {
    let mut base = key.to_string();
    if !is_py_identifier(&base) {
        base = sub_nonword_plus(&base);
        if base.is_empty() {
            base = "field".to_string();
        } else if let Some(first) = base.chars().next() {
            if is_py_digit(first) {
                base = format!("_{}", base);
            }
        }
    }
    if is_keyword(&base) {
        base.push('_');
    }
    let mut name = base.clone();
    let mut counter = 2;
    while used.contains(&name) {
        name = format!("{}_{}", base, counter);
        counter += 1;
    }
    used.insert(name.clone());
    name
}

#[derive(Debug, Clone)]
pub struct PyField {
    pub key: String,
    pub name: String,
    pub annotation: String,
    pub required: bool,
    pub has_none: bool,
}

#[derive(Debug, Clone)]
pub struct PyClass {
    pub name: String,
    pub fields: Vec<PyField>,
}

struct CodeBuilder {
    strict_required: bool,
    classes: Vec<PyClass>,
    used_class_names: HashSet<String>,
    uses_any: bool,
    uses_literal: bool,
}

impl CodeBuilder {
    fn new(strict_required: bool) -> CodeBuilder {
        let mut used_class_names = HashSet::new();
        for name in RESERVED_CLASS_NAMES {
            used_class_names.insert(name.to_string());
        }
        CodeBuilder {
            strict_required,
            classes: Vec::new(),
            used_class_names,
            uses_any: false,
            uses_literal: false,
        }
    }

    fn reserve_class_name(&mut self, name: &str) -> String {
        let mut candidate = name.to_string();
        let mut counter = 2;
        while self.used_class_names.contains(&candidate) {
            candidate = format!("{}{}", name, counter);
            counter += 1;
        }
        self.used_class_names.insert(candidate.clone());
        candidate
    }

    fn annotation(&mut self, node: &TypeInfo, hint: &str) -> String {
        let types = json_types(node);
        let mut parts: Vec<String> = types.iter().map(|t| self.single(t, node, hint)).collect();
        if node.null && !types.is_empty() {
            parts.push("None".to_string());
        }
        if types.is_empty() {
            if node.null {
                return "None".to_string();
            }
            self.uses_any = true;
            return "Any".to_string();
        }
        if parts.len() == 1 {
            parts.into_iter().next().unwrap()
        } else {
            parts.join(" | ")
        }
    }

    fn single(&mut self, type_name: &str, node: &TypeInfo, hint: &str) -> String {
        match type_name {
            "object" => self.build_class(node, hint),
            "array" => {
                let empty = TypeInfo::default();
                let item_node = match &node.items {
                    Some(items) => items.as_ref(),
                    None => &empty,
                };
                let inner = self.annotation(item_node, &format!("{}Item", hint));
                format!("list[{}]", inner)
            }
            "string" => match enum_candidates(&node.strings) {
                Some(values) => {
                    self.uses_literal = true;
                    let joined: Vec<String> = values.iter().map(|v| py_repr_str(v)).collect();
                    format!("Literal[{}]", joined.join(", "))
                }
                None => "str".to_string(),
            },
            "integer" => "int".to_string(),
            "number" => "float".to_string(),
            "boolean" => "bool".to_string(),
            _ => "Any".to_string(),
        }
    }

    /// Create a class for an object node (children are appended first: post-order).
    fn build_class(&mut self, node: &TypeInfo, name: &str) -> String {
        let class_name = self.reserve_class_name(name);
        let mut used_fields: HashSet<String> = HashSet::new();
        used_fields.insert("self".to_string());
        let mut fields: Vec<PyField> = Vec::new();
        for (key, child) in &node.properties {
            let hint = format!("{}{}", class_name, pascal_case(key));
            let annotation = self.annotation(child, &hint);
            let required = self.strict_required || node.prop_count(key) >= node.object_samples;
            let has_none = child.null || json_types(child).is_empty();
            fields.push(PyField {
                key: key.clone(),
                name: field_name(key, &mut used_fields),
                annotation,
                required,
                has_none,
            });
        }
        let class_def = PyClass {
            name: class_name.clone(),
            fields,
        };
        self.classes.push(class_def);
        class_name
    }
}

fn docstring(sample_count: usize) -> String {
    format!(
        "\"\"\"Auto-generated by {} {} from {} JSON sample(s) — review before use.\"\"\"",
        TOOL_NAME, VERSION, sample_count
    )
}

fn field_comment(field: &PyField) -> String {
    if field.name == field.key {
        String::new()
    } else {
        format!("  # JSON key: {}", py_repr_str(&field.key))
    }
}

fn typing_names(builder: &CodeBuilder) -> Vec<&'static str> {
    let mut names: Vec<&'static str> = Vec::new();
    if builder.uses_any {
        names.push("Any");
    }
    if builder.uses_literal {
        names.push("Literal");
    }
    names.sort();
    names
}

fn render_typeddict(builder: &CodeBuilder, sample_count: usize, alias: Option<&str>) -> String {
    let uses_not_required = builder
        .classes
        .iter()
        .any(|cls| cls.fields.iter().any(|f| !f.required));
    let mut blocks: Vec<String> = Vec::new();

    let mut header: Vec<String> = vec![docstring(sample_count), String::new()];
    let mut names: Vec<&str> = typing_names(builder);
    names.push("TypedDict");
    header.push(format!("from typing import {}", names.join(", ")));
    if uses_not_required {
        header.push(String::new());
        header.push("try:  # Python 3.11+".to_string());
        header.push("    from typing import NotRequired".to_string());
        header
            .push("except ImportError:  # Python 3.10 (pip install typing_extensions)".to_string());
        header.push("    from typing_extensions import NotRequired".to_string());
    }
    blocks.push(header.join("\n"));

    for cls in &builder.classes {
        let mut body: Vec<String> = vec![format!("class {}(TypedDict):", cls.name)];
        if cls.fields.is_empty() {
            body.push("    pass".to_string());
        }
        for field in &cls.fields {
            let annotation = if field.required {
                field.annotation.clone()
            } else {
                format!("NotRequired[{}]", field.annotation)
            };
            body.push(format!(
                "    {}: {}{}",
                field.name,
                annotation,
                field_comment(field)
            ));
        }
        blocks.push(body.join("\n"));
    }

    if let Some(a) = alias {
        blocks.push(a.to_string());
    }
    blocks.join("\n\n\n") + "\n"
}

fn render_dataclass(
    builder: &CodeBuilder,
    sample_count: usize,
    alias: Option<&str>,
    frozen: bool,
) -> String {
    let mut blocks: Vec<String> = Vec::new();

    let mut header: Vec<String> = vec![
        docstring(sample_count),
        String::new(),
        "from dataclasses import dataclass".to_string(),
    ];
    let names = typing_names(builder);
    if !names.is_empty() {
        header.push(format!("from typing import {}", names.join(", ")));
    }
    blocks.push(header.join("\n"));

    let decorator = if frozen {
        "@dataclass(frozen=True)"
    } else {
        "@dataclass"
    };
    for cls in &builder.classes {
        let mut body: Vec<String> = vec![decorator.to_string(), format!("class {}:", cls.name)];
        let required: Vec<&PyField> = cls.fields.iter().filter(|f| f.required).collect();
        let optional: Vec<&PyField> = cls.fields.iter().filter(|f| !f.required).collect();
        if cls.fields.is_empty() {
            body.push("    pass".to_string());
        }
        for field in required {
            body.push(format!(
                "    {}: {}{}",
                field.name,
                field.annotation,
                field_comment(field)
            ));
        }
        for field in optional {
            let mut annotation = field.annotation.clone();
            if !field.has_none && annotation != "Any" {
                annotation = format!("{} | None", annotation);
            }
            body.push(format!(
                "    {}: {} = None{}",
                field.name,
                annotation,
                field_comment(field)
            ));
        }
        blocks.push(body.join("\n"));
    }

    if let Some(a) = alias {
        blocks.push(a.to_string());
    }
    blocks.join("\n\n\n") + "\n"
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StubKind {
    TypedDict,
    Dataclass,
}

fn generate(
    samples: &[JsonValue],
    name: &str,
    kind: StubKind,
    strict_required: bool,
    frozen: bool,
) -> Result<String, String> {
    if samples.is_empty() {
        return Err("at least one sample is required".to_string());
    }
    let root = infer_types(samples)?;
    let base_name = pascal_case(name);
    let mut builder = CodeBuilder::new(strict_required);
    let root_types = json_types(&root);
    let alias: Option<String> = if root_types == vec!["object"] && !root.null {
        builder.build_class(&root, &base_name);
        None
    } else if root_types == vec!["array"]
        && !root.null
        && root.items.is_some()
        && json_types(root.items.as_ref().unwrap()) == vec!["object"]
        && !root.items.as_ref().unwrap().null
    {
        builder.build_class(root.items.as_ref().unwrap(), &base_name);
        Some(format!("{}List = list[{}]", base_name, base_name))
    } else {
        let annotation = builder.annotation(&root, &format!("{}Root", base_name));
        Some(format!("{} = {}", base_name, annotation))
    };

    let code = match kind {
        StubKind::TypedDict => render_typeddict(&builder, samples.len(), alias.as_deref()),
        StubKind::Dataclass => render_dataclass(&builder, samples.len(), alias.as_deref(), frozen),
    };
    Ok(code)
}

/// Generate a `TypedDict` module for `samples`.
pub fn generate_typeddict(
    samples: &[JsonValue],
    name: &str,
    strict_required: bool,
) -> Result<String, String> {
    generate(samples, name, StubKind::TypedDict, strict_required, false)
}

/// Generate a `dataclass` module for `samples`.
pub fn generate_dataclass(
    samples: &[JsonValue],
    name: &str,
    strict_required: bool,
    frozen: bool,
) -> Result<String, String> {
    generate(samples, name, StubKind::Dataclass, strict_required, frozen)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::parse;

    fn samples(rows: &[&str]) -> Vec<JsonValue> {
        rows.iter().map(|r| parse(r).unwrap()).collect()
    }

    #[test]
    fn pascal_case_examples() {
        assert_eq!(pascal_case("events"), "Events");
        assert_eq!(pascal_case("user_id"), "UserId");
        assert_eq!(pascal_case("user-profile"), "UserProfile");
        assert_eq!(pascal_case("User"), "User");
        assert_eq!(pascal_case("123abc"), "T123abc");
        assert_eq!(pascal_case(""), "Root");
        assert_eq!(pascal_case("!!!"), "Root");
        assert_eq!(pascal_case("이름"), "이름");
    }

    #[test]
    fn field_name_examples() {
        assert_eq!(field_name("from", &mut HashSet::new()), "from_");
        assert_eq!(field_name("class", &mut HashSet::new()), "class_");
        assert_eq!(field_name("user-id", &mut HashSet::new()), "user_id");
        assert_eq!(field_name("2fa", &mut HashSet::new()), "_2fa");
        assert_eq!(field_name("", &mut HashSet::new()), "field");
        let mut used: HashSet<String> = ["self".to_string()].into_iter().collect();
        assert_eq!(field_name("self", &mut used), "self_2");
        assert_eq!(field_name("user-id", &mut used), "user_id");
        assert_eq!(field_name("user_id", &mut used), "user_id_2");
        assert_eq!(field_name("user_id", &mut used), "user_id_3");
    }

    #[test]
    fn typeddict_simple_object() {
        let code = generate_typeddict(
            &samples(&[
                "{\"id\": 1, \"name\": \"a\", \"note\": \"x\"}",
                "{\"id\": 2, \"name\": \"b\"}",
            ]),
            "Item",
            false,
        )
        .unwrap();
        assert!(code.contains("class Item(TypedDict):"));
        assert!(code.contains("    id: int\n"));
        assert!(code.contains("    name: str\n"));
        assert!(code.contains("    note: NotRequired[str]\n"));
        assert!(code.contains("from typing import TypedDict"));
        assert!(code.contains("    from typing import NotRequired"));
        assert!(code.contains("    from typing_extensions import NotRequired"));
        assert!(!code.contains("from __future__ import annotations"));
    }

    #[test]
    fn typeddict_without_optional_fields_has_no_not_required() {
        let code = generate_typeddict(&samples(&["{\"a\": 1}"]), "Simple", false).unwrap();
        assert!(!code.contains("NotRequired"));
        assert!(code.contains("from typing import TypedDict"));
    }

    #[test]
    fn dataclass_orders_required_before_optional() {
        let code = generate_dataclass(
            &samples(&["{\"note\": \"x\", \"id\": 1, \"opt\": 5}", "{\"id\": 2}"]),
            "Item",
            false,
            false,
        )
        .unwrap();
        assert!(code.contains("    id: int\n"));
        assert!(code.contains("    note: str | None = None\n"));
        assert!(code.contains("    opt: int | None = None\n"));
        let id_pos = code.find("    id: int").unwrap();
        let note_pos = code.find("    note: str | None").unwrap();
        assert!(id_pos < note_pos);
    }

    #[test]
    fn frozen_flag_and_required_nullable() {
        let code = generate_dataclass(&samples(&["{\"a\": 1}"]), "Frozen", false, true).unwrap();
        assert!(code.contains("@dataclass(frozen=True)"));
        let code = generate_dataclass(
            &samples(&["{\"when\": \"2026-12-01T00:00:00Z\"}", "{\"when\": null}"]),
            "Evt",
            false,
            false,
        )
        .unwrap();
        assert!(code.contains("    when: str | None\n"));
    }

    #[test]
    fn nested_classes_are_post_order() {
        let code = generate_dataclass(
            &samples(&[
                "{\"id\": 1, \"address\": {\"city\": \"Seoul\", \"zip\": null}, \"lines\": [{\"sku\": \"A\", \"qty\": 1}]}",
                "{\"id\": 2, \"address\": {\"city\": \"Busan\", \"zip\": \"48000\"}, \"lines\": []}",
            ]),
            "Order",
            false,
            false,
        )
        .unwrap();
        assert!(code.contains("class OrderAddress:"));
        assert!(code.contains("class OrderLinesItem:"));
        assert!(code.find("class OrderAddress").unwrap() < code.find("class Order:").unwrap());
        assert!(code.find("class OrderLinesItem").unwrap() < code.find("class Order:").unwrap());
    }

    #[test]
    fn union_enum_and_any_annotations() {
        let code = generate_dataclass(
            &samples(&[
                "{\"target\": 1, \"level\": \"info\", \"meta\": null}",
                "{\"target\": \"id-2\", \"level\": \"warn\", \"meta\": {\"k\": 1}}",
                "{\"target\": 3, \"level\": \"error\", \"meta\": \"text\"}",
                "{\"target\": 4, \"level\": \"info\"}",
                "{\"target\": 5, \"level\": \"warn\"}",
                "{\"target\": 6, \"level\": \"error\"}",
            ]),
            "Rec",
            false,
            false,
        )
        .unwrap();
        assert!(code.contains("target: str | int"));
        assert!(code.contains("level: Literal['error', 'info', 'warn']"));
        assert!(code.contains("meta: RecMeta | str | None = None"));
    }

    #[test]
    fn keyword_and_invalid_identifier_keys() {
        let code = generate_typeddict(
            &samples(&[
                "{\"from\": \"a\", \"to\": \"b\", \"user-id\": 1, \"2fa\": true, \"class\": \"x\"}",
            ]),
            "Msg",
            false,
        )
        .unwrap();
        assert!(code.contains("    from_: str  # JSON key: 'from'\n"));
        assert!(code.contains("    user_id: int  # JSON key: 'user-id'\n"));
        assert!(code.contains("    _2fa: bool  # JSON key: '2fa'\n"));
        assert!(code.contains("    class_: str  # JSON key: 'class'\n"));
    }

    #[test]
    fn root_array_scalars_and_nullable_object_aliases() {
        let code = generate_typeddict(&samples(&["[{\"id\": 1}]"]), "Row", false).unwrap();
        assert!(code.contains("class Row(TypedDict):"));
        assert!(code.contains("RowList = list[Row]"));
        let code = generate_dataclass(&samples(&["1", "2", "3"]), "Counts", false, false).unwrap();
        assert!(code.contains("Counts = int"));
        let code =
            generate_dataclass(&samples(&["{\"a\": 1}", "null"]), "Root", false, false).unwrap();
        assert!(code.contains("class RootRoot:"));
        assert!(code.contains("Root = RootRoot | None"));
    }

    #[test]
    fn name_collisions_and_reserved_names() {
        let code = generate_dataclass(
            &samples(&["{\"a_b\": {\"x\": 1}, \"aB\": {\"y\": 2}}"]),
            "Clash",
            false,
            false,
        )
        .unwrap();
        assert!(code.contains("class ClashAB:"));
        assert!(code.contains("class ClashAB2:"));
        let code = generate_typeddict(&samples(&["{\"a\": 1}"]), "TypedDict", false).unwrap();
        assert!(code.contains("class TypedDict2(TypedDict):"));
    }

    #[test]
    fn strict_required_marks_every_field() {
        let code = generate_typeddict(
            &samples(&["{\"a\": 1, \"b\": \"x\"}", "{\"a\": 2}"]),
            "S",
            true,
        )
        .unwrap();
        assert!(code.contains("    b: str\n"));
        let dc = generate_dataclass(
            &samples(&["{\"a\": 1, \"b\": \"x\"}", "{\"a\": 2}"]),
            "S",
            true,
            false,
        )
        .unwrap();
        assert!(!dc.contains("= None"));
    }
}
