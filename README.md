# json-schema-gen

[![CI](https://github.com/partrita/json-schema-gen/actions/workflows/ci.yml/badge.svg)](https://github.com/partrita/json-schema-gen/actions/workflows/ci.yml)
[![GitHub release](https://img.shields.io/github/release/partrita/json-schema-gen?color=blue)](https://github.com/partrita/json-schema-gen/releases)
[![Rust 1.80+](https://img.shields.io/badge/rust-1.80%2B-orange.svg?logo=rust&logoColor=white)](Cargo.toml)
[![pure Rust](https://img.shields.io/badge/pure%20Rust-single%20binary-brightgreen.svg)](Cargo.toml)
[![License: MIT](https://img.shields.io/badge/license-MIT-yellow.svg)](LICENSE)

**Infer a JSON Schema (Draft 2020-12) document, a Python `TypedDict` module or a Python `dataclass`
module from JSON / JSONL sample files — merging every sample you give it — from a zero-dependency
pure Rust CLI, one static binary.**

`json-schema-gen` **v0.2.0 — a pure Rust rewrite (single static binary, zero dependencies)** — produces the
same schemas and Python stubs as v0.1.0 with byte-identical output.

<sub>v0.2.0 is a pure Rust rewrite of the v0.1.0 Python CLI (the zero-dependency Python 3.10+ baseline is
preserved at git tag `v0.1.0`). Zero external crates: no C compiler, no Python runtime, no libc (the release
asset is a statically linked x86_64 Linux musl binary). Everything is processed offline; nothing is uploaded
anywhere.</sub>

`json-schema-gen` looks at real payloads instead of making you write schemas by hand:

- **`schema FILE...`** — emits a **JSON Schema Draft 2020-12** document (`$schema`, optional `title`,
  `type`, `properties`, `required`, `items`, `enum`, `format`, `anyOf`). Multiple samples — JSONL lines,
  elements of a top-level JSON array, several files — are **merged** into one schema.
- **`typeddict FILE...`** — emits `typing.TypedDict` classes (`NotRequired[...]` for optional keys,
  `Literal[...]` for low-cardinality strings, nested classes for nested objects, `X | Y` unions,
  `list[T]` arrays).
- **`dataclass FILE...`** — emits `@dataclass` classes (optionally `--frozen`); required fields come first,
  optional fields get `= None` and `| None`; nested objects become their own classes.
- **Generated Python is validated** by the bundled `examples/run_demo.sh` (run by the Rust test suite):
  every demo module is parsed with `ast.parse` and `exec`'d by `python3`, and the demo dataclasses are
  instantiated from the sample rows.
- **Optional / nullable / union inference** — a property is `required` only when it appears in **every**
  sample (`--strict-required` marks all observed properties required); `null` values produce
  `"type": ["T", "null"]` (or `T | None` in Python); mixed types produce `anyOf` (`A | B` in Python).
- **Enum candidates** — a string field becomes `enum` / `Literal[...]` when it has **at least 4 samples**,
  **2–5 distinct values** and those distinct values are **at most half of the samples**.
- **Format inference** (`--detect-formats`) — `date-time`, `date`, `uuid`, `email`, `uri` are attached when
  **every** observed string value matches that format (format wins over enum).
- **Exit codes** — `0` ok · `1` input/parse error (missing/unreadable file, invalid JSON/JSONL, invalid
  UTF-8, no samples, unwritable `--output`) · `2` invalid option / missing arguments (argparse).

## Install

**Prebuilt static binary (Linux x86_64, musl — no libc, no Python):** download the
`json-schema-gen-x86_64-unknown-linux-musl` asset from the
[v0.2.0 release](https://github.com/partrita/json-schema-gen/releases/tag/v0.2.0), `chmod +x` it and run it:

```bash
curl -LO https://github.com/partrita/json-schema-gen/releases/download/v0.2.0/json-schema-gen-x86_64-unknown-linux-musl
chmod +x json-schema-gen-x86_64-unknown-linux-musl
mv json-schema-gen-x86_64-unknown-linux-musl ~/.local/bin/json-schema-gen
json-schema-gen schema events.jsonl --title Event --detect-formats
```

**From source** (Rust 1.80+):

```bash
git clone https://github.com/partrita/json-schema-gen && cd json-schema-gen
cargo build --release            # target/release/json-schema-gen
# or a fully static musl build:
rustup target add x86_64-unknown-linux-musl
cargo build --release --target x86_64-unknown-linux-musl
```

Zero dependencies (no crates at all), no network access.

## Quick start

```bash
# 1. JSON Schema Draft 2020-12 from a JSONL sample (with format detection)
json-schema-gen schema events.jsonl --title Event --detect-formats --output events.schema.json

# 2. JSON Schema from an array-of-objects JSON file, requiring every observed property
json-schema-gen schema users.json --title User --strict-required --detect-formats

# 3. Python stubs
json-schema-gen typeddict events.jsonl --name Event --output events_typeddict.py
json-schema-gen dataclass events.jsonl --name Event --output events_dataclass.py
json-schema-gen dataclass users.json --name User --frozen --output users_dataclass.py

# 4. Merge several files into one schema
json-schema-gen schema events.jsonl users.json --title Mixed

# 5. version
json-schema-gen version
```

## Demo (real output)

[`examples/run_demo.sh`](examples/run_demo.sh) runs every subcommand on
[`examples/events.jsonl`](examples/events.jsonl) (8 webhook-style event objects with enums, a nullable
timestamp, an optional nested actor, an array of change objects with a `from` keyword key, a `int | str`
union id, a `uuid`, dates, an email and a URL) and [`examples/users.json`](examples/users.json)
(3 user objects with a nested address and an optional nullable `manager_id`), regenerates the committed
outputs [`events.schema.json`](examples/events.schema.json), [`events_typeddict.py`](examples/events_typeddict.py),
[`events_dataclass.py`](examples/events_dataclass.py), [`users.schema.json`](examples/users.schema.json),
[`users_typeddict.py`](examples/users_typeddict.py) and [`users_dataclass.py`](examples/users_dataclass.py),
then `ast.parse`s and `exec`s all four generated Python modules:

```text
ok .../examples/events_typeddict.py: Event, EventActor, EventChangesItem
ok .../examples/events_dataclass.py: Event, EventActor, EventChangesItem
ok .../examples/users_typeddict.py: User, UserAddress
ok .../examples/users_dataclass.py: User, UserAddress
examples regenerated: events.schema.json events_typeddict.py events_dataclass.py users.schema.json users_typeddict.py users_dataclass.py
```

`json-schema-gen schema examples/events.jsonl --title Event --detect-formats` →
[`examples/events.schema.json`](examples/events.schema.json):

```json
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "title": "Event",
  "type": "object",
  "properties": {
    "id": {
      "type": "string"
    },
    "request_id": {
      "type": "string",
      "format": "uuid"
    },
    "type": {
      "type": "string",
      "enum": [
        "issue_comment.created",
        "pull_request.closed",
        "pull_request.opened",
        "push"
      ]
    },
    "level": {
      "type": "string",
      "enum": [
        "debug",
        "error",
        "info",
        "warn"
      ]
    },
    "created_at": {
      "type": "string",
      "format": "date-time"
    },
    "due_date": {
      "type": "string",
      "format": "date"
    },
    "actor": {
      "type": "object",
      "properties": {
        "id": {
          "type": "integer"
        },
        "login": {
          "type": "string"
        },
        "is_bot": {
          "type": "boolean"
        },
        "email": {
          "type": "string",
          "format": "email"
        }
      },
      "required": [
        "id",
        "login",
        "is_bot"
      ]
    },
    "repo": {
      "type": "string"
    },
    "url": {
      "type": "string",
      "format": "uri"
    },
    "target_id": {
      "anyOf": [
        {
          "type": "string"
        },
        {
          "type": "integer"
        }
      ]
    },
    "duration_ms": {
      "type": "number"
    },
    "retry": {
      "type": [
        "integer",
        "null"
      ]
    },
    "merged_at": {
      "type": [
        "string",
        "null"
      ],
      "format": "date-time"
    },
    "tags": {
      "type": "array",
      "items": {
        "type": "string"
      }
    },
    "changes": {
      "type": "array",
      "items": {
        "type": "object",
        "properties": {
          "field": {
            "type": "string"
          },
          "from": {
            "type": "string"
          },
          "to": {
            "type": "string"
          }
        },
        "required": [
          "field",
          "from",
          "to"
        ]
      }
    }
  },
  "required": [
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
    "tags"
  ]
}
```

`json-schema-gen typeddict examples/events.jsonl --name Event` → [`examples/events_typeddict.py`](examples/events_typeddict.py):

```python
"""Auto-generated by json-schema-gen 0.2.0 from 8 JSON sample(s) — review before use."""

from typing import Literal, TypedDict

try:  # Python 3.11+
    from typing import NotRequired
except ImportError:  # Python 3.10 (pip install typing_extensions)
    from typing_extensions import NotRequired


class EventActor(TypedDict):
    id: int
    login: str
    is_bot: bool
    email: NotRequired[str]


class EventChangesItem(TypedDict):
    field: str
    from_: str  # JSON key: 'from'
    to: str


class Event(TypedDict):
    id: str
    request_id: str
    type: Literal['issue_comment.created', 'pull_request.closed', 'pull_request.opened', 'push']
    level: Literal['debug', 'error', 'info', 'warn']
    created_at: str
    due_date: str
    actor: NotRequired[EventActor]
    repo: str
    url: str
    target_id: str | int
    duration_ms: float
    retry: NotRequired[int | None]
    merged_at: str | None
    tags: list[str]
    changes: NotRequired[list[EventChangesItem]]
```

`json-schema-gen dataclass examples/events.jsonl --name Event` → [`examples/events_dataclass.py`](examples/events_dataclass.py):

```python
"""Auto-generated by json-schema-gen 0.2.0 from 8 JSON sample(s) — review before use."""

from dataclasses import dataclass
from typing import Literal


@dataclass
class EventActor:
    id: int
    login: str
    is_bot: bool
    email: str | None = None


@dataclass
class EventChangesItem:
    field: str
    from_: str  # JSON key: 'from'
    to: str


@dataclass
class Event:
    id: str
    request_id: str
    type: Literal['issue_comment.created', 'pull_request.closed', 'pull_request.opened', 'push']
    level: Literal['debug', 'error', 'info', 'warn']
    created_at: str
    due_date: str
    repo: str
    url: str
    target_id: str | int
    duration_ms: float
    merged_at: str | None
    tags: list[str]
    actor: EventActor | None = None
    retry: int | None = None
    changes: list[EventChangesItem] | None = None
```

`json-schema-gen dataclass examples/users.json --name User --frozen` → [`examples/users_dataclass.py`](examples/users_dataclass.py):

```python
"""Auto-generated by json-schema-gen 0.2.0 from 3 JSON sample(s) — review before use."""

from dataclasses import dataclass


@dataclass(frozen=True)
class UserAddress:
    city: str
    zip: str
    country: str


@dataclass(frozen=True)
class User:
    id: int
    name: str
    email: str
    role: str
    active: bool
    tags: list[str]
    address: UserAddress
    manager_id: int | None = None
```

`--strict-required` puts every observed property into `required` (the same demo events file):

```console
$ json-schema-gen schema examples/events.jsonl --title Event --strict-required --detect-formats \
    | python -c "import json,sys; print(json.load(sys.stdin)['required'])"
['id', 'request_id', 'type', 'level', 'created_at', 'due_date', 'actor', 'repo', 'url', 'target_id', 'duration_ms', 'retry', 'merged_at', 'tags', 'changes']
```

## CLI reference

```
json-schema-gen schema    FILE [FILE ...] [--title NAME] [--strict-required] [--detect-formats] [--output FILE]
json-schema-gen typeddict FILE [FILE ...] [--name NAME] [--output FILE]
json-schema-gen dataclass FILE [FILE ...] [--name NAME] [--frozen] [--output FILE]
json-schema-gen version
json-schema-gen --version
```

| Option | Meaning |
| --- | --- |
| `FILE ...` | one or more JSON / JSONL sample files (all samples merged) |
| `--title NAME` | `schema`: set the schema `title` (omitted when not given) |
| `--strict-required` | `schema`: list every observed property in `required` (default: only properties present in every object sample) |
| `--detect-formats` | `schema`: infer `format` (`date-time`, `date`, `uuid`, `email`, `uri`) on string fields |
| `--name NAME` | `typeddict` / `dataclass`: root class name (default: derived from the first file's stem, e.g. `events.jsonl` → `Events`); converted to a valid PascalCase identifier |
| `--frozen` | `dataclass`: emit `@dataclass(frozen=True)` |
| `--output FILE` | write to `FILE` (a `wrote FILE` note goes to stderr) instead of stdout |

### Exit codes

| Code | Meaning |
| --- | --- |
| `0` | ok — schema / stub printed or written |
| `1` | input/parse error — missing or unreadable file, directory, invalid UTF-8, invalid JSON (with line/column) or JSONL line (with line number), no samples in the input (`[]`, blank file), unwritable `--output` |
| `2` | invalid option, unknown command or missing arguments (argparse usage error) |

## How samples are read

- **`.jsonl` / `.ndjson`** — one sample per non-empty line (UTF-8 BOM stripped, blank lines skipped).
- **Any other file** — parsed as one JSON document: a **top-level array contributes each element as a
  sample** (the inferred schema describes an element, e.g. one user); an object or scalar contributes a
  single sample. An empty array contributes nothing; if no file yields a sample the command exits `1`.
- **Several files** — samples from all files are concatenated in argument order and merged into one schema.

## Inference rules

### Types

| Observed values | JSON Schema | Python |
| --- | --- | --- |
| strings | `{"type": "string"}` | `str` |
| integers | `{"type": "integer"}` | `int` |
| any float, or integers mixed with floats | `{"type": "number"}` | `float` |
| booleans (`bool` never counts as `int`) | `{"type": "boolean"}` | `bool` |
| `null` only | `{"type": "null"}` | `None` |
| single type + `null` | `"type": ["T", "null"]` | `T | None` |
| no values at all (e.g. empty array items) | `{}` | `Any` |
| two or more types | `{"anyOf": [...]}` (with `{"type": "null"}` appended if null appeared) | `A | B` |

Canonical type order: `object`, `array`, `string`, `number`/`integer`, `boolean` (then `null`).

### Objects

- Properties appear in **first-seen order** across samples; required is the **intersection** of keys over
  all object samples at that path (nested objects count only their own samples).
- `--strict-required` lists **every** observed property as required.
- `additionalProperties` is not emitted (unknown extra keys stay allowed).
- Objects with no observed keys render as `{"type": "object"}` only.

### Arrays

- `items` is the merged schema of every element from every array sample; empty arrays leave `items: {}`.

### Enum candidates

A string field (or string array item) becomes `enum` / `Literal[...]` when **all** of these hold:

1. at least **4** string samples,
2. **2 to 5** distinct values,
3. `distinct * 2 <= samples` (distinct values are at most half of the samples).

Values are sorted alphabetically. A single repeated value is not turned into an enum.

### Format inference (`--detect-formats`)

Checked in order `date-time`, `date`, `uuid`, `email`, `uri`; the first format that **every** observed
string matches is attached, and **format takes precedence over enum** (e.g. four rows of two email addresses
become `"format": "email"`, not an `enum`).

| Format | Pattern / validation |
| --- | --- |
| `date-time` | `YYYY-MM-DD[Tt ]HH:MM:SS[.f][Z±HH:MM]`, validated with `datetime.fromisoformat` |
| `date` | `YYYY-MM-DD`, validated with `date.fromisoformat` |
| `uuid` | 8-4-4-4-12 hex digits |
| `email` | `local@domain.tld` (no whitespace) |
| `uri` | `scheme://non-whitespace` |

## Python code generation

- **Validation** — stubs are valid Python by construction (keywords get `_`, invalid characters are sanitised,
  reserved class names get a numeric suffix); the bundled demo (`examples/run_demo.sh`, also run by
  `cargo test`) parses and `exec`s every generated module with `python3` and instantiates the demo classes.
- **Imports** — `from typing import TypedDict` (plus `Any`, `Literal` when used). When any field is
  optional the TypedDict gets `try: from typing import NotRequired except ImportError: from
  typing_extensions import NotRequired` so it works on Python 3.10. No `from __future__ import annotations`
  is emitted, so `__required_keys__`, `__optional_keys__` and `typing.get_type_hints` work at runtime.
- **TypedDict** — required keys are plain annotations; optional keys are `NotRequired[T]`.
- **Dataclass** — required fields first (no default), then optional fields with default `None`; an optional
  field whose type does not already allow `None` becomes `T | None = None`. A required-but-nullable field
  stays `T | None` with **no** default.
- **Enums** — low-cardinality strings become `Literal['a', 'b']`.
- **Nested classes** — an object property `key` of class `Parent` becomes class `Parent` +
  PascalCase(`key`) (e.g. `User` + `address` → `UserAddress`); an object inside an array adds `Item`
  (e.g. `Event` + `changes` → `EventChangesItem`). Classes are emitted children-first (post-order) and name
  collisions get a numeric suffix (`ClashAB`, `ClashAB2`).
- **Field names** — JSON keys that are valid identifiers stay as-is; Python keywords get `_` (`from` →
  `from_`); invalid identifiers are sanitised (`user-id` → `user_id`, `2fa` → `_2fa`); duplicates get `_2`,
  `_3`; a renamed field carries a comment `# JSON key: 'from'`. `self` is always renamed.
- **Root shapes** — an object root becomes class `--name`; an **array of objects** root becomes class
  `--name` for the item plus `--nameList = list[--name]`; any other root (scalar, union, nullable object)
  is emitted as a type alias `--name = <annotation>`.
- **Library use** — `use json_schema_gen::pygen::{generate_typeddict, generate_dataclass};` (both also take
  `strict_required: bool`); `use json_schema_gen::infer::infer_schema;` and
  `json_schema_gen::loader::load_samples`; `json_schema_gen::json::{parse, dump_pretty}` for the in-crate
  Python-compatible JSON parser/serializer.

## Use in CI

```yaml
# keep the committed schema in sync with the sample fixtures
- run: |
    curl -fsSL -o /usr/local/bin/json-schema-gen https://github.com/partrita/json-schema-gen/releases/download/v0.2.0/json-schema-gen-x86_64-unknown-linux-musl
    chmod +x /usr/local/bin/json-schema-gen
    json-schema-gen schema fixtures/events.jsonl --title Event --detect-formats --output schema/events.schema.json
    git diff --exit-code -- schema/events.schema.json
```

## CI

A ready-to-use GitHub Actions workflow lives at [`ci/ci.yml`](ci/ci.yml) (Rust: `cargo fmt --check`,
`clippy -D warnings`, `cargo test`, release build, demo regeneration with a clean `git diff`, CLI exit-code
smoke test, and a static `x86_64-unknown-linux-musl` build job that uploads the binary as an artifact).
GitHub Apps without `workflows`
permission cannot push `.github/workflows/`, so copy it from the GitHub web UI (or a token with `workflow`
scope):

```bash
mkdir -p .github/workflows && cp ci/ci.yml .github/workflows/ci.yml
```

## Benchmarks — Python v0.1.0 vs Rust v0.2.0

Warm median of 3 runs, byte-identical stdout and exit code verified on every run (only the embedded version
string is normalised). Synthetic deterministic corpus (seed 20261230): `events.jsonl` — 120,000 webhook-style
event objects (60 MB) with enums, uuid, date-time, date, email, uri, optional nested actor, nullable fields,
unions, arrays of change objects and a `from` keyword key; `users.json` — 60,000 user objects in one JSON
array (10.7 MB); `logs.ndjson` — 30,000 small numeric/string records (3 MB). Scripts and raw results live in
`work/rust-migration/benchmarks/` of the workspace that built this release.

| Workload | Python v0.1.0 | Rust v0.2.0 | Speed-up |
|---|---:|---:|---:|
| `schema events.jsonl --title Event --detect-formats` (120k events, 60 MB) | 2.580 s | 0.885 s | **2.9×** |
| `schema events.jsonl --strict-required` | 2.408 s | 1.015 s | **2.4×** |
| `schema users.json --detect-formats` (60k objects, 10.7 MB) | 0.401 s | 0.194 s | **2.1×** |
| `typeddict events.jsonl --name Event` | 2.487 s | 1.013 s | **2.5×** |
| `dataclass events.jsonl --name Event --frozen` | 2.436 s | 0.982 s | **2.5×** |
| `schema events.jsonl users.json logs.ndjson --detect-formats` (merged) | 3.334 s | 1.071 s | **3.1×** |
| `typeddict users.json --name User` | 0.375 s | 0.193 s | **1.9×** |
| `schema logs.ndjson --detect-formats` (30k records, 3 MB) | 0.132 s | 0.043 s | **3.1×** |

## Development

```bash
cargo fmt --all -- --check
cargo clippy --target x86_64-unknown-linux-musl --all-targets -- -D warnings
cargo test --locked --target x86_64-unknown-linux-musl   # 74 tests (unit + CLI + bundled demo)
bash examples/run_demo.sh   # regenerate examples/ + ast.parse/exec validation (needs python3)
cargo build --release --target x86_64-unknown-linux-musl  # static binary
```

Test suite: 74 Rust tests — 43 unit (JSON parser/serializer and CPython error positions, loader rules, type
inference, enums, formats, schema rendering, Python stub generation, `repr`/identifier helpers), 25 CLI
end-to-end tests and 6 bundled demo/examples tests.

## Limitations

- Inference is only as good as the samples: a field missing from every sample cannot appear, a value that
  never showed up as `null` is not nullable, and rare union members need a sample to appear.
- Enum and format rules are heuristics (documented above) — review the schema before enforcing it.
- `additionalProperties: false`, `minItems`/`maxItems`, numeric ranges and string length constraints are not
  inferred.
- A single JSON Schema document cannot express tuple-like heterogeneous arrays (`prefixItems`); such
  arrays become one merged `items` schema / `list[A | B]`.
- Python stubs have no `from_dict`/`to_dict` helpers; they are type stubs only, and renamed fields are
  documented with a `# JSON key:` comment for your own (de)serialisation code.
- Deliberate difference from v0.1.0: long options must be spelled out in full (`--title`, not `--tit`);
  argparse's unambiguous-prefix abbreviation is not supported. As in argparse, a token containing a space is
  treated as a positional argument, and unknown options after the first file push the remaining positionals
  into `unrecognized arguments`.
- JSON parsing reproduces CPython 3.12 `json.loads` behaviour: `JSONDecodeError` messages with line/column
  positions, `NaN`/`Infinity`/`-Infinity` accepted, unbounded integers, Python `repr`-style floats, duplicate
  keys keep the first position with the last value. Lone UTF-16 surrogate escapes (`"\uD800"` without a pair)
  become U+FFFD because Rust strings must be valid UTF-8 (paired surrogates decode normally); JSON nested
  deeper than 512 levels returns a clean `Maximum recursion depth exceeded` error (exit 1) instead of the
  uncaught Python `RecursionError` traceback (also exit 1).
- Unicode behaviour is ported from CPython 3.12: `str.isidentifier()`, keyword list, regex `\w`, `str.isdigit()`,
  `str.splitlines()`, `str.strip()` and `repr(str)` printable-character tables are embedded as generated tables.

## License

MIT — see [LICENSE](LICENSE).
