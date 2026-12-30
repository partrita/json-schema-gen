# Changelog

All notable changes to this project are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and this project adheres to [Semantic Versioning](https://semver.org/).

## [0.2.0] - 2026-12-30

### Changed

- **Rewritten in pure Rust** — the CLI is now a single statically linked binary (x86_64 Linux musl,
  574,904 B / 0.57 MB, stripped, static-pie) with **zero external crates** and no Python runtime, no libc and
  no C compiler needed. The v0.1.0 Python implementation (zero dependencies) remains in git history at tag
  `v0.1.0`.
- CLI parity preserved 1:1: `schema`, `typeddict`, `dataclass`, `version`, `--title`, `--strict-required`,
  `--detect-formats`, `--name`, `--frozen`, `--output`, `--version`, `--help`, JSON Schema / stub output,
  help/usage/error messages and exit codes (`0`/`1`/`2`), input-error wording (including CPython's
  `JSONDecodeError` messages with line/column and the UTF-8 decoder wording) are byte-identical to v0.1.0
  output (only the embedded version string changed to `0.2.0`) — verified by a 529-case Python-vs-Rust parity
  harness (527 byte-identical stdout, stderr, exit codes and generated files across 30 crafted inputs in all
  three subcommands, 48 broken-JSON inputs, 40 seeded fuzz sample sets, missing/unicode/special keys, number
  corner cases and argparse error paths; 2 known differences: JSON nested >512 levels returns a clean
  `Maximum recursion depth exceeded` input error (exit 1) instead of the uncaught Python `RecursionError`
  traceback (exit 1)). Deliberate difference: long options must be spelled out in full (argparse's unambiguous
  prefix abbreviation is not accepted).
- In-crate JSON parser/serializer (`src/json.rs`, no serde): reproduces `json.loads` semantics — `NaN` /
  `Infinity` / `-Infinity`, unbounded integers kept as decimal digits, float formatting in Python `repr` style,
  duplicate keys (last value, first position), lone surrogate escapes decoded to U+FFFD (paired surrogates
  combine normally), and CPython's `JSONDecodeError` messages/positions (including `$`/dot/exponent
  backtracking cases like `1.`, `1e`, `01`, `Invalid \escape`, `Invalid \uXXXX escape` positions).
- Inference ported from v0.1.0: first-seen property order with a hash-indexed lookup (faster merge of large
  JSONL), `required` intersection / `--strict-required`, canonical `anyOf` order, integer+float → `number`,
  bool never integer, enum rule (≥ 4 samples, 2–5 distinct, distinct·2 ≤ samples, sorted by code point) and
  format detection (`date-time`, `date`, `uuid`, `email`, `uri`) with Python `date`/`datetime.fromisoformat`
  validation (leap years, hour/minute/second/offset ranges, `$` trailing-newline behaviour).
- Python stub generation ported byte-for-byte: `TypedDict` / `dataclass` layouts, `NotRequired[...]` import
  fallback, children-first classes, collision suffixes and reserved names, keyword/invalid-identifier field
  renaming (`from` → `from_`, `2fa` → `_2fa`) with `# JSON key: '...'` comments (`repr(str)` via an embedded
  CPython printable-character table), enum `Literal[...]` quoting, root array-of-objects `XList = list[X]`
  aliases. Unicode `str.isidentifier()`, keyword list, regex `\w`, `str.isdigit()`, `str.splitlines()`,
  `str.strip()` tables are embedded from CPython 3.12 (`src/ident_table.rs`, `src/printable_table.rs`).
  The v0.1.0 in-generator `ast.parse` + `compile` check (`validate_python`) is dropped; generated modules are
  still parsed and `exec`'d by `examples/run_demo.sh` (and by the Rust `examples` test) with `python3`.
- Obsolete Python packaging (`pyproject.toml`, `src/json_schema_gen/`, pytest suite, wheel/sdist) removed;
  crate layout is `Cargo.toml`, `src/lib.rs` + `src/main.rs`, `tests/cli.rs`, `tests/examples.rs`.
- `examples/run_demo.sh` runs the Rust binary (`JSON_SCHEMA_GEN_BIN`,
  `target/.../release/json-schema-gen` or `json-schema-gen` on `PATH`); all committed `examples/` outputs were
  regenerated for `0.2.0` (only the version string in the stub docstrings changed).
- `ci/ci.yml` rewritten for Rust CI: `cargo fmt --check`, `cargo clippy --all-targets -D warnings`,
  `cargo test --locked`, release build, demo-reproducibility diff (incl. `python3` `ast.parse` + `exec` of the
  generated stubs), CLI exit-code smoke tests, and a static `x86_64-unknown-linux-musl` build job that uploads
  the binary as an artifact.

### Added

- **Benchmarks (Python v0.1.0 → Rust v0.2.0, warm median of 3 runs, byte-identical output):** synthetic
  deterministic corpus (seed 20261230): `events.jsonl` 120,000 event objects (60 MB), `users.json` 60,000
  user objects in one array (10.7 MB), `logs.ndjson` 30,000 records (3 MB).
  - `schema events.jsonl --title Event --detect-formats`: **2.525 s → 0.865 s (2.9×)**
  - `schema events.jsonl --strict-required`: **2.420 s → 0.967 s (2.5×)**
  - `schema users.json --detect-formats`: **0.389 s → 0.189 s (2.1×)**
  - `typeddict events.jsonl --name Event`: **2.328 s → 0.952 s (2.4×)**
  - `dataclass events.jsonl --name Event --frozen`: **2.365 s → 1.008 s (2.3×)**
  - `schema events.jsonl users.json logs.ndjson --detect-formats`: **3.249 s → 1.087 s (3.0×)**
  - `typeddict users.json --name User`: **0.394 s → 0.195 s (2.0×)**
  - `schema logs.ndjson --detect-formats`: **0.132 s → 0.045 s (2.9×)**
- 74 Rust tests (43 unit: JSON parser/serializer + CPython error positions, loader rules, type inference,
  enums, formats, schema rendering, Python stub generation, `repr`/identifier helpers; 25 CLI end-to-end;
  6 bundled demo/examples) replacing the v0.1.0 pytest suite (96 tests).
- Prebuilt static binary asset attached to the GitHub Release:
  `json-schema-gen-x86_64-unknown-linux-musl`.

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
