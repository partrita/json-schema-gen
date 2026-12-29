"""Infer a JSON Schema (Draft 2020-12) from sample JSON values."""

from __future__ import annotations

import datetime
import re
from dataclasses import dataclass, field

JSON_SCHEMA_DIALECT = "https://json-schema.org/draft/2020-12/schema"

#: Enum candidates: at least this many string samples ...
ENUM_MIN_SAMPLES = 4
#: ... at most this many distinct values ...
ENUM_MAX_DISTINCT = 5
#: ... and the distinct values make up at most half of the samples.
ENUM_MAX_RATIO = 2

_UUID_RE = re.compile(r"^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$")
_DATE_RE = re.compile(r"^\d{4}-\d{2}-\d{2}$")
_DATETIME_RE = re.compile(r"^\d{4}-\d{2}-\d{2}[Tt ]\d{2}:\d{2}:\d{2}(\.\d+)?([Zz]|[+-]\d{2}:\d{2})$")
_EMAIL_RE = re.compile(r"^[^@\s]+@[^@\s]+\.[^@\s]+$")
_URI_RE = re.compile(r"^[A-Za-z][A-Za-z0-9+.\-]*://\S+$")


@dataclass
class TypeInfo:
    """Merged type evidence collected from every sample that reached this position."""

    null: bool = False
    seen_bool: bool = False
    seen_integer: bool = False
    seen_number: bool = False
    seen_string: bool = False
    seen_array: bool = False
    seen_object: bool = False
    strings: list[str] = field(default_factory=list)
    items: TypeInfo | None = None
    array_samples: int = 0
    properties: dict[str, TypeInfo] = field(default_factory=dict)
    prop_counts: dict[str, int] = field(default_factory=dict)
    object_samples: int = 0


def add_value(node: TypeInfo, value: object) -> None:
    """Fold one observed *value* into *node* (recursively for arrays and objects)."""
    if value is None:
        node.null = True
    elif isinstance(value, bool):
        node.seen_bool = True
    elif isinstance(value, int):
        node.seen_integer = True
    elif isinstance(value, float):
        node.seen_number = True
    elif isinstance(value, str):
        node.seen_string = True
        node.strings.append(value)
    elif isinstance(value, list):
        node.seen_array = True
        node.array_samples += 1
        if node.items is None:
            node.items = TypeInfo()
        for item in value:
            add_value(node.items, item)
    elif isinstance(value, dict):
        node.seen_object = True
        node.object_samples += 1
        for key, item in value.items():
            child = node.properties.get(key)
            if child is None:
                child = TypeInfo()
                node.properties[key] = child
            node.prop_counts[key] = node.prop_counts.get(key, 0) + 1
            add_value(child, item)
    else:  # pragma: no cover - json.loads only produces the types above
        raise TypeError(f"unsupported value type: {type(value).__name__}")


def infer_types(samples: list) -> TypeInfo:
    """Build the merged :class:`TypeInfo` for a non-empty list of samples."""
    if not samples:
        raise ValueError("infer_types() requires at least one sample")
    root = TypeInfo()
    for sample in samples:
        add_value(root, sample)
    return root


def json_types(node: TypeInfo) -> list[str]:
    """Non-null JSON types seen at *node*, in canonical order (``integer`` folds into ``number``)."""
    types: list[str] = []
    if node.seen_object:
        types.append("object")
    if node.seen_array:
        types.append("array")
    if node.seen_string:
        types.append("string")
    if node.seen_number or node.seen_integer:
        types.append("number" if node.seen_number else "integer")
    if node.seen_bool:
        types.append("boolean")
    return types


def _is_datetime(value: str) -> bool:
    if not _DATETIME_RE.match(value):
        return False
    normalized = re.sub(r"^(\d{4}-\d{2}-\d{2})[Tt ]", r"\1T", value)
    if normalized.endswith(("Z", "z")):
        normalized = normalized[:-1] + "+00:00"
    try:
        datetime.datetime.fromisoformat(normalized)
    except ValueError:
        return False
    return True


def _is_date(value: str) -> bool:
    if not _DATE_RE.match(value):
        return False
    try:
        datetime.date.fromisoformat(value)
    except ValueError:
        return False
    return True


def _is_uuid(value: str) -> bool:
    return bool(_UUID_RE.match(value))


def _is_email(value: str) -> bool:
    return bool(_EMAIL_RE.match(value))


def _is_uri(value: str) -> bool:
    return bool(_URI_RE.match(value))


#: Checked in this order; a format is attached when every observed string matches it.
FORMAT_CHECKS = (
    ("date-time", _is_datetime),
    ("date", _is_date),
    ("uuid", _is_uuid),
    ("email", _is_email),
    ("uri", _is_uri),
)


def detect_format(values: list[str]) -> str | None:
    """Return the JSON Schema ``format`` shared by all *values*, or ``None``."""
    if not values:
        return None
    for name, check in FORMAT_CHECKS:
        if all(check(value) for value in values):
            return name
    return None


def enum_candidates(values: list[str]) -> list[str] | None:
    """Sorted distinct values when they look like a closed enum, else ``None``.

    Rule: ``len(values) >= 4``, ``2 <= distinct <= 5`` and ``distinct * 2 <= len(values)``.
    """
    if len(values) < ENUM_MIN_SAMPLES:
        return None
    distinct = sorted(set(values))
    if not (2 <= len(distinct) <= ENUM_MAX_DISTINCT):
        return None
    if len(distinct) * ENUM_MAX_RATIO > len(values):
        return None
    return distinct


def _string_extras(node: TypeInfo, detect_formats: bool) -> dict:
    if detect_formats:
        fmt = detect_format(node.strings)
        if fmt is not None:
            return {"format": fmt}
    enum = enum_candidates(node.strings)
    if enum is not None:
        return {"enum": enum}
    return {}


def _type_schema(type_name: str, node: TypeInfo, *, detect_formats: bool, strict_required: bool) -> dict:
    schema: dict = {"type": type_name}
    if type_name == "object":
        properties: dict = {}
        required: list[str] = []
        for key, child in node.properties.items():
            properties[key] = to_schema(child, detect_formats=detect_formats, strict_required=strict_required)
            if strict_required or node.prop_counts.get(key, 0) >= node.object_samples:
                required.append(key)
        if properties:
            schema["properties"] = properties
        if required:
            schema["required"] = required
    elif type_name == "array":
        item_node = node.items if node.items is not None else TypeInfo()
        schema["items"] = to_schema(item_node, detect_formats=detect_formats, strict_required=strict_required)
    elif type_name == "string":
        schema.update(_string_extras(node, detect_formats))
    return schema


def to_schema(node: TypeInfo, *, detect_formats: bool = False, strict_required: bool = False) -> dict:
    """Render *node* as a JSON Schema fragment.

    - a single non-null type becomes ``{"type": t, ...}``; ``null`` observed as well makes it
      ``"type": [t, "null"]``;
    - two or more non-null types become ``{"anyOf": [...]}`` (with ``{"type": "null"}`` appended
      when null was observed too);
    - a node with no evidence becomes ``{}`` (accept anything), or ``{"type": "null"}`` when
      only nulls were observed.
    """
    types = json_types(node)
    if not types:
        return {"type": "null"} if node.null else {}
    if len(types) == 1:
        schema = _type_schema(types[0], node, detect_formats=detect_formats, strict_required=strict_required)
        if node.null:
            schema["type"] = [types[0], "null"]
        return schema
    variants = [
        _type_schema(type_name, node, detect_formats=detect_formats, strict_required=strict_required)
        for type_name in types
    ]
    if node.null:
        variants.append({"type": "null"})
    return {"anyOf": variants}


def infer_schema(
    samples: list,
    *,
    title: str | None = None,
    strict_required: bool = False,
    detect_formats: bool = False,
) -> dict:
    """Infer the root JSON Schema document for *samples*."""
    root = infer_types(samples)
    document: dict = {"$schema": JSON_SCHEMA_DIALECT}
    if title:
        document["title"] = title
    document.update(to_schema(root, detect_formats=detect_formats, strict_required=strict_required))
    return document


__all__ = [
    "ENUM_MAX_DISTINCT",
    "ENUM_MAX_RATIO",
    "ENUM_MIN_SAMPLES",
    "FORMAT_CHECKS",
    "JSON_SCHEMA_DIALECT",
    "TypeInfo",
    "add_value",
    "detect_format",
    "enum_candidates",
    "infer_schema",
    "infer_types",
    "json_types",
    "to_schema",
]
