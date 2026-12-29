import pytest

from json_schema_gen.infer import (
    JSON_SCHEMA_DIALECT,
    TypeInfo,
    add_value,
    detect_format,
    enum_candidates,
    infer_schema,
    infer_types,
    json_types,
    to_schema,
)


def schema_of(*samples, **kwargs):
    return infer_schema(list(samples), **kwargs)


def test_infer_types_requires_samples():
    with pytest.raises(ValueError):
        infer_types([])


def test_scalar_types():
    assert schema_of(1) == {"$schema": JSON_SCHEMA_DIALECT, "type": "integer"}
    assert schema_of(1.5)["type"] == "number"
    assert schema_of(True)["type"] == "boolean"
    assert schema_of("x")["type"] == "string"
    assert schema_of(None)["type"] == "null"


def test_bool_is_not_an_integer():
    doc = schema_of(True)
    assert doc["type"] == "boolean"
    assert schema_of(True, 1)["anyOf"] == [{"type": "integer"}, {"type": "boolean"}]


def test_integer_and_float_merge_into_number():
    assert schema_of(1, 2)["type"] == "integer"
    assert schema_of(1, 2.5)["type"] == "number"
    assert schema_of(2.5)["type"] == "number"


def test_null_produces_nullable_type_array():
    assert schema_of("a", None)["type"] == ["string", "null"]
    assert schema_of(1, None)["type"] == ["integer", "null"]
    assert schema_of(1, None, "a")["anyOf"] == [{"type": "string"}, {"type": "integer"}, {"type": "null"}]


def test_union_of_types_uses_any_of_in_canonical_order():
    doc = schema_of(1, "a")
    assert doc["anyOf"] == [{"type": "string"}, {"type": "integer"}]
    doc = schema_of(None, 1.5, "a", True, [1], {"k": 1})
    assert [list(part.values())[0] for part in doc["anyOf"][:-1]] == [
        "object",
        "array",
        "string",
        "number",
        "boolean",
    ]
    assert doc["anyOf"][-1] == {"type": "null"}


def test_title_and_dialect():
    doc = schema_of({"a": 1}, title="Thing")
    assert list(doc)[:3] == ["$schema", "title", "type"]
    assert doc["$schema"] == "https://json-schema.org/draft/2020-12/schema"
    assert doc["title"] == "Thing"
    assert "$schema" in schema_of({"a": 1})


def test_object_properties_merge_and_required_is_intersection():
    doc = schema_of({"id": 1, "name": "a"}, {"id": 2, "extra": True})
    assert list(doc["properties"]) == ["id", "name", "extra"]
    assert doc["required"] == ["id"]
    assert doc["properties"]["extra"] == {"type": "boolean"}


def test_strict_required_marks_every_observed_property():
    doc = schema_of({"id": 1, "name": "a"}, {"id": 2, "extra": True}, strict_required=True)
    assert doc["required"] == ["id", "name", "extra"]


def test_nested_objects_merge_their_own_required_and_types():
    doc = schema_of({"a": {"x": 1}}, {"a": {"x": 2, "y": "s"}})
    nested = doc["properties"]["a"]
    assert nested["type"] == "object"
    assert nested["required"] == ["x"]
    assert nested["properties"]["y"] == {"type": "string"}


def test_object_with_no_keys_has_no_properties_block():
    doc = schema_of({}, {})
    assert doc["type"] == "object"
    assert "properties" not in doc
    assert "required" not in doc


def test_nullable_object_uses_type_array():
    doc = schema_of({"a": 1}, None)
    assert doc["type"] == ["object", "null"]
    assert doc["properties"] == {"a": {"type": "integer"}}


def test_array_items_merge_across_arrays():
    doc = schema_of([1, 2], [2.5])
    assert doc["type"] == "array"
    assert doc["items"] == {"type": "number"}


def test_empty_arrays_yield_empty_items_schema():
    doc = schema_of([], [])
    assert doc == {"$schema": JSON_SCHEMA_DIALECT, "type": "array", "items": {}}


def test_array_of_objects():
    doc = schema_of([{"k": 1}], [{"k": 2, "v": "x"}])
    items = doc["items"]
    assert items["type"] == "object"
    assert items["required"] == ["k"]
    assert list(items["properties"]) == ["k", "v"]


def test_enum_rule():
    assert enum_candidates(["a", "b", "a", "b"]) == ["a", "b"]  # 4 samples, 2 distinct
    assert enum_candidates(["a", "b", "c", "a", "b", "c", "a", "b"]) == ["a", "b", "c"]  # 8, 3
    assert enum_candidates(["a", "b", "c", "d", "a", "b", "c", "d"]) == ["a", "b", "c", "d"]  # 8, 4 (boundary)
    assert enum_candidates(["a", "b", "c", "a"]) is None  # 4, 3 distinct > 4/2
    assert enum_candidates(["a", "b", "c"]) is None  # fewer than 4 samples
    assert enum_candidates(["a"] * 6) is None  # single distinct value
    assert enum_candidates(["a", "b", "c", "d", "e", "f", "a", "b", "c", "d"]) is None  # 6 distinct > 5
    assert enum_candidates([]) is None


def test_enum_appears_in_schema_sorted():
    samples = [
        {"level": "warn"},
        {"level": "info"},
        {"level": "error"},
        {"level": "warn"},
        {"level": "info"},
        {"level": "warn"},
    ]
    doc = schema_of(*samples)
    assert doc["properties"]["level"] == {"type": "string", "enum": ["error", "info", "warn"]}


def test_enum_is_not_applied_to_high_cardinality_strings():
    samples = [{"name": f"user-{i}"} for i in range(8)]
    assert schema_of(*samples)["properties"]["name"] == {"type": "string"}


@pytest.mark.parametrize(
    ("value", "expected"),
    [
        ("2026-12-01T09:15:00Z", "date-time"),
        ("2026-12-01T09:15:00+09:00", "date-time"),
        ("2026-12-01 09:15:00.123Z", "date-time"),
        ("2026-12-01", "date"),
        ("3f2b8c1e-9a4d-4f6b-8e2a-1c5d7f9b0a3e", "uuid"),
        ("partrita@example.com", "email"),
        ("https://github.com/partrita/json-schema-gen", "uri"),
    ],
)
def test_detect_format_recognises_each_format(value, expected):
    assert detect_format([value]) == expected


@pytest.mark.parametrize(
    "value",
    [
        "2026-13-40T09:15:00Z",  # impossible date-time
        "2026-13-40",  # impossible date
        "2026-12-01T09:15",  # date-time without seconds
        "not-a-uuid",
        "not-an-email",
        "github.com/partrita",  # no scheme://
        "plain text",
    ],
)
def test_detect_format_rejects_non_matches(value):
    assert detect_format([value]) is None


def test_format_requires_every_value_to_match():
    assert detect_format(["2026-12-01", "not a date"]) is None
    assert detect_format(["a@b.co", "c@d.co"]) == "email"


def test_detect_formats_flag_controls_format_output():
    doc = schema_of({"when": "2026-12-01T00:00:00Z"}, detect_formats=False)
    assert doc["properties"]["when"] == {"type": "string"}
    doc = schema_of({"when": "2026-12-01T00:00:00Z"}, detect_formats=True)
    assert doc["properties"]["when"] == {"type": "string", "format": "date-time"}


def test_format_takes_precedence_over_enum():
    samples = [{"contact": "a@b.co"}, {"contact": "c@d.co"}, {"contact": "a@b.co"}, {"contact": "c@d.co"}]
    doc = schema_of(*samples, detect_formats=True)
    assert doc["properties"]["contact"] == {"type": "string", "format": "email"}
    # without format detection the same low-cardinality strings become an enum
    doc = schema_of(*samples, detect_formats=False)
    assert doc["properties"]["contact"] == {"type": "string", "enum": ["a@b.co", "c@d.co"]}


def test_nullable_string_with_format():
    doc = schema_of({"when": "2026-12-01T00:00:00Z"}, {"when": None}, detect_formats=True)
    assert doc["properties"]["when"] == {"type": ["string", "null"], "format": "date-time"}


def test_to_schema_for_array_node_with_mixed_nullable_items():
    node = TypeInfo()
    add_value(node, [1, "a"])
    add_value(node, [None])
    assert json_types(node) == ["array"]
    assert to_schema(node) == {
        "type": "array",
        "items": {"anyOf": [{"type": "string"}, {"type": "integer"}, {"type": "null"}]},
    }
