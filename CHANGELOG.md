# Changelog

All notable changes to this project are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and this project adheres to [Semantic Versioning](https://semver.org/).

## [0.1.0] - 2026-12-30

### Added

- `json-schema-gen schema FILE [FILE ...] [--title NAME] [--strict-required] [--detect-formats] [--output FILE]`
  — infers a **JSON Schema Draft 2020-12** document (`$schema`, optional `title`, `type`, `properties`,
  `required`, `items`, `enum`, `format`, `anyOf`) by merging every sample from JSON/JSONL files.
- `json-schema-gen typeddict FILE [FILE ...] [--name NAME] [--output FILE]` — generates `typing.TypedDict`
  classes (`NotRequired[...]` for optional keys, `Literal[...]` for enums, nested classes, `X | Y` unions,
  `list[T]`), with a Python 3.10-safe `NotRequired` import fallback and no `from __future__ import
  annotations` (so `__required_keys__`/`__optional_keys__`/`typing.get_type_hints` work at runtime).
- `json-schema-gen dataclass FILE [FILE ...] [--name NAME] [--frozen] [--output FILE]` — generates
  `@dataclass` (optionally `frozen=True`) classes: required fields first, optional fields `T | None = None`,
  required-but-nullable fields without a default; children-first class order.
- `json-schema-gen version`, `--version`, `python -m json_schema_gen`.
- Sample loading: `.jsonl`/`.ndjson` one sample per non-empty line (BOM stripped); other files parsed as
  one JSON document where a top-level array contributes each element as a sample; multiple files merged in
  order; empty input (`[]`, blank file) is exit `1`.
- Type inference: `string`/`integer`/`number`/`boolean`/`array`/`object`/`null`, integer+float → `number`,
  `bool` never treated as `integer`, `null` → `"type": [T, "null"]` (or `T | None`), mixed types →
  `anyOf` in canonical order (`object`, `array`, `string`, `number`/`integer`, `boolean`, `null`).
- Object inference: first-seen property order, `required` = intersection of keys over all object samples at
  that path, `--strict-required` marks every observed property required, nested objects merged recursively,
  empty objects emit `{"type": "object"}` only.
- Array inference: `items` merged across all elements of all array samples; empty arrays yield `items: {}`.
- Enum candidates: string nodes with ≥ 4 samples, 2–5 distinct values and `distinct * 2 <= samples` become
  `enum` (sorted) / `Literal[...]`; single-value constants are not enums.
- Format inference behind `--detect-formats`: `date-time` (ISO/RFC3339 with offset or `Z`, validated with
  `datetime.fromisoformat`), `date`, `uuid`, `email`, `uri`; format requires every value to match and takes
  precedence over enum.
- Python generation details: PascalCase class naming from `--name` or first file stem, nested class names
  `Parent` + PascalCase(key) (with `Item` for array items), collision suffixes and reserved-name avoidance,
  keyword/invalid-identifier field renaming (`from` → `from_`, `user-id` → `user_id`, `2fa` → `_2fa`) with
  `# JSON key: '...'` comments, root array-of-objects → class + `<Name>List = list[<Name>]`, other
  non-object roots → type alias.
- Generated Python is validated with `ast.parse` + `compile` inside the generator (`validate_python`) before
  output; the test suite additionally `exec`s every generated module and instantiates demo dataclasses.
- Exit codes: `0` ok, `1` input/parse error (missing/unreadable file, directory, invalid UTF-8, invalid
  JSON with line/column, invalid JSONL line with line number, no samples, unwritable `--output`),
  `2` invalid option / missing arguments.
- Demo assets under `examples/`: `events.jsonl` (8 event objects with enums, uuid, date-time, date, email,
  uri formats, optional nested actor, nullable fields, `str | int` union, array of change objects with a
  `from` keyword key), `users.json` (array of 3 user objects with nested address), `run_demo.sh` and the
  deterministic committed outputs `events.schema.json`, `events_typeddict.py`, `events_dataclass.py`,
  `users.schema.json`, `users_typeddict.py`, `users_dataclass.py`.
- Test suite (`pytest`, 96 tests) covering loader formats and errors, every inference rule and boundary,
  enum/format heuristics, JSON Schema rendering, Python code generation with `ast.parse` + `exec` +
  runtime type-hint checks, CLI exit codes and error paths, and byte-for-byte reproduction of the committed
  demo outputs.
- CI workflow template in `ci/ci.yml` (Python 3.10–3.13, ruff, pytest, demo diff, CLI smoke test, build).

[0.1.0]: https://github.com/partrita/json-schema-gen/releases/tag/v0.1.0
