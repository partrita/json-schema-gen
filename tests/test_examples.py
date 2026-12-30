import ast
import dataclasses
import json
import os
import subprocess
import sys
import typing
from dataclasses import FrozenInstanceError
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]
EXAMPLES = ROOT / "examples"
OUTPUTS = (
    "events.schema.json",
    "events_typeddict.py",
    "events_dataclass.py",
    "users.schema.json",
    "users_typeddict.py",
    "users_dataclass.py",
)


def load_module(name: str) -> dict:
    source = (EXAMPLES / name).read_text(encoding="utf-8")
    ast.parse(source, filename=name)
    namespace: dict = {}
    exec(compile(source, name, "exec"), namespace)  # noqa: S102 - generated stub validated by tests
    return namespace


def test_run_demo_reproduces_committed_examples(tmp_path):
    env = dict(os.environ)
    env["JSON_SCHEMA_GEN_DEMO_OUT"] = str(tmp_path)
    env["JSON_SCHEMA_GEN_BIN"] = f"{sys.executable} -m json_schema_gen"
    env["PYTHON"] = sys.executable
    result = subprocess.run(
        ["bash", str(EXAMPLES / "run_demo.sh")],
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )
    assert result.returncode == 0, result.stderr
    assert "ok " in result.stdout
    for name in OUTPUTS:
        fresh = (tmp_path / name).read_text(encoding="utf-8")
        committed = (EXAMPLES / name).read_text(encoding="utf-8")
        assert fresh == committed, f"{name} is stale — rerun examples/run_demo.sh"


def test_committed_events_schema():
    doc = json.loads((EXAMPLES / "events.schema.json").read_text(encoding="utf-8"))
    assert doc["$schema"] == "https://json-schema.org/draft/2020-12/schema"
    assert doc["title"] == "Event"
    assert doc["type"] == "object"
    props = doc["properties"]
    assert list(props) == [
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
    assert props["request_id"] == {"type": "string", "format": "uuid"}
    assert props["type"] == {
        "type": "string",
        "enum": ["issue_comment.created", "pull_request.closed", "pull_request.opened", "push"],
    }
    assert props["level"] == {"type": "string", "enum": ["debug", "error", "info", "warn"]}
    assert props["created_at"] == {"type": "string", "format": "date-time"}
    assert props["due_date"] == {"type": "string", "format": "date"}
    assert props["url"] == {"type": "string", "format": "uri"}
    actor = props["actor"]
    assert actor["required"] == ["id", "login", "is_bot"]
    assert actor["properties"]["email"] == {"type": "string", "format": "email"}
    assert props["target_id"] == {"anyOf": [{"type": "string"}, {"type": "integer"}]}
    assert props["duration_ms"] == {"type": "number"}
    assert props["retry"] == {"type": ["integer", "null"]}
    assert props["merged_at"] == {"type": ["string", "null"], "format": "date-time"}
    assert props["tags"] == {"type": "array", "items": {"type": "string"}}
    changes = props["changes"]
    assert changes["type"] == "array"
    assert changes["items"]["required"] == ["field", "from", "to"]
    assert doc["required"] == [
        "id",
        "request_id",
        "type",
        "level",
        "created_at",
        "due_date",
        "repo",
        "url",
        "target_id",
        "duration_ms",
        "merged_at",
        "tags",
    ]
    assert "actor" in props and "actor" not in doc["required"]
    assert "retry" not in doc["required"]
    assert "changes" not in doc["required"]


def test_committed_users_schema():
    doc = json.loads((EXAMPLES / "users.schema.json").read_text(encoding="utf-8"))
    assert doc["title"] == "User"
    assert doc["properties"]["email"] == {"type": "string", "format": "email"}
    assert doc["properties"]["manager_id"] == {"type": ["integer", "null"]}
    assert "manager_id" not in doc["required"]
    assert doc["properties"]["role"] == {"type": "string"}  # only 3 samples -> not enough for enum
    assert doc["properties"]["address"]["required"] == ["city", "zip", "country"]


def test_committed_events_typeddict_is_valid_python():
    ns = load_module("events_typeddict.py")
    Event = ns["Event"]
    assert Event.__required_keys__ == frozenset(
        {
            "id",
            "request_id",
            "type",
            "level",
            "created_at",
            "due_date",
            "repo",
            "url",
            "target_id",
            "duration_ms",
            "merged_at",
            "tags",
        }
    )
    assert Event.__optional_keys__ == frozenset({"actor", "retry", "changes"})
    hints = typing.get_type_hints(Event, globalns=ns)
    assert hints["type"] == typing.Literal[
        "issue_comment.created", "pull_request.closed", "pull_request.opened", "push"
    ]
    assert hints["target_id"] == str | int
    assert hints["retry"] == int | None
    changes_cls = ns["EventChangesItem"]
    assert hints["changes"] == list[changes_cls]
    assert hints["actor"] == ns["EventActor"]
    assert "from_" in ns["EventChangesItem"].__annotations__
    source = (EXAMPLES / "events_typeddict.py").read_text(encoding="utf-8")
    top_level_imports = [line for line in source.splitlines() if line.startswith("from typing import")]
    assert top_level_imports == ["from typing import Literal, TypedDict"]  # NotRequired stays in the try block
    assert "    from typing import NotRequired" in source


def test_committed_events_dataclass_instantiates_samples():
    ns = load_module("events_dataclass.py")
    Event = ns["Event"]
    EventActor = ns["EventActor"]
    EventChangesItem = ns["EventChangesItem"]
    field_names = [field.name for field in dataclasses.fields(Event)]
    required = [field.name for field in dataclasses.fields(Event) if field.default is dataclasses.MISSING]
    assert field_names[: len(required)] == required  # required fields come first
    assert set(required) == {
        "id",
        "request_id",
        "type",
        "level",
        "created_at",
        "due_date",
        "repo",
        "url",
        "target_id",
        "duration_ms",
        "merged_at",
        "tags",
    }
    assert [field.name for field in dataclasses.fields(Event)][-3:] == ["actor", "retry", "changes"]

    lines = [json.loads(line) for line in (EXAMPLES / "events.jsonl").read_text(encoding="utf-8").splitlines()]
    first = lines[0]
    event = Event(
        id=first["id"],
        request_id=first["request_id"],
        type=first["type"],
        level=first["level"],
        created_at=first["created_at"],
        due_date=first["due_date"],
        repo=first["repo"],
        url=first["url"],
        target_id=first["target_id"],
        duration_ms=first["duration_ms"],
        merged_at=first["merged_at"],
        tags=first["tags"],
        actor=EventActor(
            id=first["actor"]["id"],
            login=first["actor"]["login"],
            is_bot=first["actor"]["is_bot"],
            email=first["actor"]["email"],
        ),
        retry=first["retry"],
        changes=[
            EventChangesItem(**{"field": c["field"], "from_": c["from"], "to": c["to"]}) for c in first["changes"]
        ],
    )
    assert event.actor.email == "partrita@example.com"
    assert event.changes[0].from_ == "draft"
    assert event.retry == 0

    eighth = lines[7]
    event8 = Event(
        id=eighth["id"],
        request_id=eighth["request_id"],
        type=eighth["type"],
        level=eighth["level"],
        created_at=eighth["created_at"],
        due_date=eighth["due_date"],
        repo=eighth["repo"],
        url=eighth["url"],
        target_id=eighth["target_id"],
        duration_ms=eighth["duration_ms"],
        merged_at=eighth["merged_at"],
        tags=eighth["tags"],
        changes=[EventChangesItem(field=c["field"], from_=c["from"], to=c["to"]) for c in eighth["changes"]],
    )
    assert event8.actor is None
    assert event8.retry is None
    assert len(event8.changes) == 2

    # every sample's values type-check against the generated annotations
    hints = typing.get_type_hints(Event, globalns=ns)
    for sample in lines:
        assert isinstance(sample["id"], str)
        assert isinstance(sample["tags"], list) and all(isinstance(tag, str) for tag in sample["tags"])
        assert isinstance(sample["duration_ms"], (int, float)) and not isinstance(sample["duration_ms"], bool)
        assert isinstance(sample["target_id"], (int, str))
        assert (sample["retry"] is None or isinstance(sample["retry"], int)) if "retry" in sample else True
        assert (sample["merged_at"] is None or isinstance(sample["merged_at"], str))
    allowed_types = set(typing.get_args(hints["type"]))
    allowed_levels = set(typing.get_args(hints["level"]))
    assert {line["type"] for line in lines} <= allowed_types
    assert {line["level"] for line in lines} <= allowed_levels


def test_committed_users_dataclass_is_frozen_and_nested():
    ns = load_module("users_dataclass.py")
    address = ns["UserAddress"](city="Seoul", zip="07505", country="KR")
    user = ns["User"](
        id=1,
        name="Taeyoon Kim",
        email="partrita@example.com",
        role="admin",
        active=True,
        tags=["ba", "data"],
        address=address,
    )
    assert user.manager_id is None
    assert user.address.city == "Seoul"
    with pytest.raises(FrozenInstanceError):
        user.id = 5  # type: ignore[misc]


def test_committed_users_typeddict():
    ns = load_module("users_typeddict.py")
    User = ns["User"]
    assert User.__optional_keys__ == frozenset({"manager_id"})
    assert User.__required_keys__ == frozenset({"id", "name", "email", "role", "active", "tags", "address"})
    hints = typing.get_type_hints(User, globalns=ns)
    assert hints["address"] == ns["UserAddress"]
    assert hints["manager_id"] == int | None


def test_python_module_entrypoint_version():
    result = subprocess.run(
        [sys.executable, "-m", "json_schema_gen", "version"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    assert result.returncode == 0
    assert result.stdout == "json-schema-gen 0.1.0\n"
