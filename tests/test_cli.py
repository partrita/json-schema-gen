import ast
import json

import pytest

from json_schema_gen import __version__
from json_schema_gen.cli import main


@pytest.fixture
def samples(tmp_path):
    jsonl = tmp_path / "events.jsonl"
    jsonl.write_text(
        "\n".join(
            [
                '{"id": 1, "kind": "click", "at": "2026-12-01T09:15:00Z", "who": {"name": "a"}}',
                '{"id": 2, "kind": "view", "at": "2026-12-01T09:16:00Z", "who": {"name": "b", "email": "b@example.com"}}',
                '{"id": 3, "kind": "click", "at": "2026-12-01T09:17:00Z", "who": {"name": "c"}}',
                '{"id": 4, "kind": "click", "at": "2026-12-01T09:18:00Z", "who": {"name": "d"}}',
            ]
        )
        + "\n",
        encoding="utf-8",
    )
    users = tmp_path / "users.json"
    users.write_text(
        json.dumps([{"id": 1, "tags": ["a"]}, {"id": 2, "tags": []}]),
        encoding="utf-8",
    )
    return jsonl, users


def test_version_command(capsys):
    assert main(["version"]) == 0
    assert capsys.readouterr().out == f"json-schema-gen {__version__}\n"


def test_dash_dash_version_flag(capsys):
    with pytest.raises(SystemExit) as excinfo:
        main(["--version"])
    assert excinfo.value.code == 0
    assert __version__ in capsys.readouterr().out


def test_schema_stdout_is_draft_2020_12_json(samples, capsys):
    jsonl, _ = samples
    assert main(["schema", str(jsonl), "--title", "Event", "--detect-formats"]) == 0
    doc = json.loads(capsys.readouterr().out)
    assert doc["$schema"] == "https://json-schema.org/draft/2020-12/schema"
    assert doc["title"] == "Event"
    assert doc["type"] == "object"
    assert doc["required"] == ["id", "kind", "at", "who"]
    assert doc["properties"]["at"] == {"type": "string", "format": "date-time"}
    assert doc["properties"]["kind"] == {"type": "string", "enum": ["click", "view"]}
    who = doc["properties"]["who"]
    assert who["required"] == ["name"]
    assert who["properties"]["email"] == {"type": "string", "format": "email"}


def test_schema_without_detect_formats_has_no_format(samples, capsys):
    jsonl, _ = samples
    assert main(["schema", str(jsonl)]) == 0
    doc = json.loads(capsys.readouterr().out)
    assert "format" not in doc["properties"]["at"]
    assert "title" not in doc


def test_schema_strict_required(samples, capsys):
    jsonl, _ = samples
    assert main(["schema", str(jsonl), "--strict-required"]) == 0
    doc = json.loads(capsys.readouterr().out)
    assert doc["properties"]["who"]["required"] == ["name", "email"]


def test_schema_output_file_and_stderr_note(samples, tmp_path, capsys):
    jsonl, _ = samples
    target = tmp_path / "out.schema.json"
    assert main(["schema", str(jsonl), "--output", str(target)]) == 0
    captured = capsys.readouterr()
    assert captured.out == ""
    assert captured.err.strip() == f"wrote {target}"
    assert json.loads(target.read_text(encoding="utf-8"))["type"] == "object"


def test_schema_merges_multiple_files(samples, capsys):
    jsonl, users = samples
    assert main(["schema", str(jsonl), str(users)]) == 0
    doc = json.loads(capsys.readouterr().out)
    assert doc["required"] == ["id"]
    assert list(doc["properties"]) == ["id", "kind", "at", "who", "tags"]


def test_typeddict_output(samples, capsys):
    jsonl, _ = samples
    assert main(["typeddict", str(jsonl)]) == 0
    code = capsys.readouterr().out
    ast.parse(code)
    assert "class Events(TypedDict):" in code  # default name from the file stem
    assert "class EventsWho(TypedDict):" in code
    assert "    kind: Literal['click', 'view']" in code
    assert "    email: NotRequired[str]" in code


def test_typeddict_name_and_output(samples, tmp_path, capsys):
    jsonl, _ = samples
    target = tmp_path / "events_typeddict.py"
    assert main(["typeddict", str(jsonl), "--name", "event-model", "--output", str(target)]) == 0
    assert f"wrote {target}" in capsys.readouterr().err
    code = target.read_text(encoding="utf-8")
    assert "class EventModel(TypedDict):" in code
    namespace: dict = {}
    exec(compile(code, "gen.py", "exec"), namespace)  # noqa: S102
    assert "EventModel" in namespace


def test_dataclass_output_and_frozen(samples, tmp_path, capsys):
    jsonl, _ = samples
    target = tmp_path / "events_dataclass.py"
    assert main(["dataclass", str(jsonl), "--name", "Event", "--frozen", "--output", str(target)]) == 0
    code = target.read_text(encoding="utf-8")
    assert "@dataclass(frozen=True)" in code
    assert "class Event:" in code
    namespace: dict = {}
    exec(compile(code, "gen.py", "exec"), namespace)  # noqa: S102
    event = namespace["Event"](
        id=1,
        kind="click",
        at="2026-12-01T09:15:00Z",
        who=namespace["EventWho"](name="a"),
    )
    assert event.who.email is None


def test_dataclass_default_name(samples, capsys):
    jsonl, _ = samples
    assert main(["dataclass", str(jsonl)]) == 0
    assert "class Events:" in capsys.readouterr().out


def test_json_array_file_uses_elements_as_samples(samples, capsys):
    _, users = samples
    assert main(["schema", str(users), "--title", "User"]) == 0
    doc = json.loads(capsys.readouterr().out)
    assert doc["type"] == "object"
    assert doc["properties"]["tags"] == {"type": "array", "items": {"type": "string"}}
    assert doc["required"] == ["id", "tags"]


def test_missing_file_is_exit_1(tmp_path, capsys):
    assert main(["schema", str(tmp_path / "nope.json")]) == 1
    assert "cannot read" in capsys.readouterr().err


def test_invalid_json_is_exit_1(tmp_path, capsys):
    bad = tmp_path / "bad.json"
    bad.write_text("{broken", encoding="utf-8")
    assert main(["schema", str(bad)]) == 1
    assert "invalid JSON" in capsys.readouterr().err


def test_invalid_jsonl_line_is_exit_1(tmp_path, capsys):
    bad = tmp_path / "bad.jsonl"
    bad.write_text('{"a": 1}\nnot json\n', encoding="utf-8")
    assert main(["typeddict", str(bad)]) == 1
    err = capsys.readouterr().err
    assert "invalid JSON on line 2" in err


def test_empty_input_is_exit_1(tmp_path, capsys):
    empty = tmp_path / "empty.json"
    empty.write_text("[]", encoding="utf-8")
    assert main(["schema", str(empty)]) == 1
    assert "no JSON samples found" in capsys.readouterr().err

    blank = tmp_path / "blank.jsonl"
    blank.write_text("\n\n", encoding="utf-8")
    assert main(["dataclass", str(blank)]) == 1
    assert "no JSON samples found" in capsys.readouterr().err


def test_unwritable_output_is_exit_1(samples, tmp_path, capsys):
    jsonl, _ = samples
    target = tmp_path / "missing-dir" / "out.py"
    assert main(["typeddict", str(jsonl), "--output", str(target)]) == 1
    assert "cannot write" in capsys.readouterr().err


def test_bad_option_and_missing_args_exit_2(samples):
    jsonl, _ = samples
    with pytest.raises(SystemExit) as excinfo:
        main(["schema", str(jsonl), "--format", "yaml"])
    assert excinfo.value.code == 2
    with pytest.raises(SystemExit) as excinfo:
        main(["schema"])
    assert excinfo.value.code == 2
    with pytest.raises(SystemExit) as excinfo:
        main(["typeddict"])
    assert excinfo.value.code == 2
    with pytest.raises(SystemExit) as excinfo:
        main([])
    assert excinfo.value.code == 2
    with pytest.raises(SystemExit) as excinfo:
        main(["nope"])
    assert excinfo.value.code == 2
    with pytest.raises(SystemExit) as excinfo:
        main(["dataclass", str(jsonl), "--bogus"])
    assert excinfo.value.code == 2
