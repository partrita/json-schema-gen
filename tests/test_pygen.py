import ast
import dataclasses
import typing

import pytest

from json_schema_gen.pygen import (
    GeneratedCodeError,
    field_name,
    generate_dataclass,
    generate_typeddict,
    pascal_case,
    validate_python,
)


def run(code: str) -> dict:
    """ast.parse + exec a generated module in a fresh namespace."""
    ast.parse(code)
    namespace: dict = {}
    exec(compile(code, "<generated>", "exec"), namespace)  # noqa: S102 - generated stub validated by tests
    return namespace


def test_pascal_case():
    assert pascal_case("events") == "Events"
    assert pascal_case("user_id") == "UserId"
    assert pascal_case("user-profile") == "UserProfile"
    assert pascal_case("User") == "User"
    assert pascal_case("123abc") == "T123abc"
    assert pascal_case("") == "Root"
    assert pascal_case("!!!") == "Root"
    assert pascal_case("이름") == "이름"


def test_field_name_sanitises_and_deduplicates():
    assert field_name("from", set()) == "from_"
    assert field_name("class", set()) == "class_"
    assert field_name("user-id", set()) == "user_id"
    assert field_name("2fa", set()) == "_2fa"
    assert field_name("", set()) == "field"

    used = {"self"}
    assert field_name("self", used) == "self_2"
    assert field_name("user-id", used) == "user_id"
    assert field_name("user_id", used) == "user_id_2"
    assert field_name("user_id", used) == "user_id_3"


def test_typeddict_simple_object():
    samples = [{"id": 1, "name": "a", "note": "x"}, {"id": 2, "name": "b"}]
    code = generate_typeddict(samples, name="Item")
    assert 'class Item(TypedDict):' in code
    assert "    id: int" in code
    assert "    name: str" in code
    assert "    note: NotRequired[str]" in code
    assert "from typing import TypedDict" in code
    assert "from typing import NotRequired" in code  # inside the try: block for 3.11+
    assert "from typing_extensions import NotRequired" in code
    assert "from __future__ import annotations" not in code
    ns = run(code)
    item = ns["Item"]
    assert item.__required_keys__ == frozenset({"id", "name"})
    assert item.__optional_keys__ == frozenset({"note"})
    assert typing.get_type_hints(item) == {"id": int, "name": str, "note": str}


def test_typeddict_without_optional_fields_has_no_not_required_import():
    code = generate_typeddict([{"a": 1}], name="Simple")
    assert "NotRequired" not in code
    assert "from typing import TypedDict" in code


def test_dataclass_orders_required_before_optional_and_defaults_to_none():
    samples = [{"note": "x", "id": 1, "opt": 5}, {"id": 2}]
    code = generate_dataclass(samples, name="Item")
    ns = run(code)
    Item = ns["Item"]
    assert [f.name for f in dataclasses.fields(Item)] == ["id", "note", "opt"]
    item = Item(id=1)
    assert item.id == 1 and item.note is None and item.opt is None
    assert Item(id=1, note="n", opt=3).opt == 3
    lines = code.splitlines()
    assert any(line == "    note: str | None = None" for line in lines)
    assert any(line == "    opt: int | None = None" for line in lines)


def test_dataclass_frozen_flag():
    code = generate_dataclass([{"a": 1}], name="Frozen", frozen=True)
    assert "@dataclass(frozen=True)" in code
    ns = run(code)
    instance = ns["Frozen"](a=1)
    with pytest.raises(dataclasses.FrozenInstanceError):
        instance.a = 2


def test_dataclass_required_nullable_field_has_no_default():
    samples = [{"when": "2026-12-01T00:00:00Z"}, {"when": None}]
    code = generate_dataclass(samples, name="Evt")
    assert "    when: str | None\n" in code
    instance = run(code)["Evt"](when=None)
    assert instance.when is None


def test_nested_object_and_list_of_objects_get_prefixed_classes():
    samples = [
        {"id": 1, "address": {"city": "Seoul", "zip": None}, "lines": [{"sku": "A", "qty": 1}]},
        {"id": 2, "address": {"city": "Busan", "zip": "48000"}, "lines": []},
    ]
    code = generate_dataclass(samples, name="Order")
    ns = run(code)
    assert {"OrderAddress", "OrderLinesItem", "Order"} <= set(ns)
    order = ns["Order"](
        id=1,
        address=ns["OrderAddress"](city="Seoul", zip=None),
        lines=[ns["OrderLinesItem"](sku="A", qty=1)],
    )
    assert order.address.city == "Seoul"
    assert order.lines[0].qty == 1
    # post-order: children are defined before the parent that annotates them
    assert code.index("class OrderAddress") < code.index("class Order:")
    assert code.index("class OrderLinesItem") < code.index("class Order:")


def test_union_nullable_enum_and_any_annotations():
    samples = [
        {"target": 1, "level": "info", "meta": None},
        {"target": "id-2", "level": "warn", "meta": {"k": 1}},
        {"target": 3, "level": "error", "meta": "text"},
        {"target": 4, "level": "info"},
        {"target": 5, "level": "warn"},
        {"target": 6, "level": "error"},
    ]
    code = generate_dataclass(samples, name="Rec")
    assert "target: str | int" in code
    assert "level: Literal['error', 'info', 'warn']" in code
    assert "meta: RecMeta | str | None = None" in code
    ns = run(code)
    rec = ns["Rec"](target=1, level="info")
    assert rec.meta is None
    rec2 = ns["Rec"](target="x", level="warn", meta=ns["RecMeta"](k=1))
    assert rec2.meta.k == 1


def test_any_for_mixed_all_types_and_empty_items():
    samples = [{"value": 1}, {"value": "a"}, {"value": True}, {"value": [1]}]
    code = generate_dataclass(samples, name="Mix")
    ns = run(code)
    assert "value: list[int] | str | int | bool" in code
    assert ns["Mix"](value=1).value == 1
    empty_items = generate_typeddict([{"tags": []}], name="NoTags")
    assert "    tags: list[Any]" in empty_items
    assert "from typing import Any, TypedDict" in empty_items


def test_keyword_and_invalid_identifier_keys():
    samples = [{"from": "a", "to": "b", "user-id": 1, "2fa": True, "class": "x"}]
    code = generate_typeddict(samples, name="Msg")
    assert "    from_: str  # JSON key: 'from'" in code
    assert "    user_id: int  # JSON key: 'user-id'" in code
    assert "    _2fa: bool  # JSON key: '2fa'" in code
    assert "    class_: str  # JSON key: 'class'" in code
    ns = run(code)
    assert set(ns["Msg"].__annotations__) == {"from_", "to", "user_id", "_2fa", "class_"}
    dc = generate_dataclass(samples, name="Msg")
    assert "    from_: str  # JSON key: 'from'" in dc
    ns_dc = run(dc)
    instance = ns_dc["Msg"](**{"from_": "a", "to": "b", "user_id": 1, "_2fa": True, "class_": "x"})
    assert instance.from_ == "a"


def test_root_array_of_objects_emits_class_and_list_alias():
    samples = [[{"id": 1}, {"id": 2}], [{"id": 3}]]
    code = generate_typeddict(samples, name="Row")
    assert "class Row(TypedDict):" in code
    assert "RowList = list[Row]" in code
    ns = run(code)
    row = ns["Row"]
    assert ns["RowList"] == list[row]

    dc = generate_dataclass(samples, name="Row")
    ns_dc = run(dc)
    row_dc = ns_dc["Row"]
    assert ns_dc["RowList"] == list[row_dc]


def test_root_scalar_emits_alias_only():
    code = generate_dataclass([1, 2, 3], name="Counts")
    assert "Counts = int" in code
    ns = run(code)
    assert ns["Counts"] is int


def test_root_nullable_object_emits_class_and_nullable_alias():
    code = generate_dataclass([{"a": 1}, None], name="Root")
    assert "class RootRoot:" in code
    assert "Root = RootRoot | None" in code
    ns = run(code)
    assert ns["Root"] == ns["RootRoot"] | None


def test_name_collisions_and_reserved_names_are_avoided():
    # two different properties whose PascalCase names collide
    samples = [{"a_b": {"x": 1}, "aB": {"y": 2}}]
    code = generate_dataclass(samples, name="Clash")
    assert "class ClashAB:" in code
    assert "class ClashAB2:" in code
    run(code)
    # a --name that shadows the TypedDict import gets a suffix
    ns = run(generate_typeddict([{"a": 1}], name="TypedDict"))
    assert "TypedDict2" in ns


def test_multiple_samples_merge_types_across_nested_paths():
    samples = [{"a": 1}, {"a": 2.5}, {"a": None}]
    code = generate_typeddict(samples, name="Num")
    assert "    a: float | None" in code
    assert typing.get_type_hints(run(code)["Num"]) == {"a": float | None}


def test_generated_code_is_validated_with_ast_parse_and_compile():
    code = generate_typeddict([{"a": 1}], name="Ok")
    validate_python(code)  # does not raise
    with pytest.raises(GeneratedCodeError):
        validate_python("def broken(:\n    pass\n")


def test_empty_samples_raise():
    with pytest.raises(ValueError):
        generate_typeddict([], name="X")
    with pytest.raises(ValueError):
        generate_dataclass([], name="X")


def test_strict_required_option_for_python_stubs():
    samples = [{"a": 1, "b": "x"}, {"a": 2}]
    code = generate_typeddict(samples, name="S", strict_required=True)
    assert "    b: str\n" in code
    dc = generate_dataclass(samples, name="S", strict_required=True)
    assert "    b: str\n" in dc
    assert "= None" not in dc
