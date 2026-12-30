#!/usr/bin/env bash
# Run json-schema-gen on the bundled samples (events.jsonl, users.json) and regenerate the
# committed example outputs, then validate the generated Python modules with ast.parse + exec.
# Used by CI to dogfood the CLI: after running, `git diff --exit-code -- examples/` must be clean.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT_DIR="${JSON_SCHEMA_GEN_DEMO_OUT:-$ROOT/examples}"
PY="${PYTHON:-python3}"

if [ -n "${JSON_SCHEMA_GEN_BIN:-}" ]; then
  BIN="$JSON_SCHEMA_GEN_BIN"
elif [ -x "$ROOT/target/x86_64-unknown-linux-musl/release/json-schema-gen" ]; then
  BIN="$ROOT/target/x86_64-unknown-linux-musl/release/json-schema-gen"
elif [ -x "$ROOT/target/release/json-schema-gen" ]; then
  BIN="$ROOT/target/release/json-schema-gen"
elif command -v json-schema-gen >/dev/null 2>&1; then
  BIN="json-schema-gen"
else
  echo "::error::json-schema-gen binary not found - build it with: cargo build --release" >&2
  exit 1
fi

cd "$ROOT"

run() {
  $BIN "$@"
}

expect_exit() {
  local expected="$1"
  shift
  local status=0
  run "$@" >/dev/null 2>&1 || status=$?
  if [ "$status" -ne "$expected" ]; then
    echo "::error::expected exit $expected from '$*' but got $status" >&2
    exit 1
  fi
}

# 1) JSON Schema Draft 2020-12 (with format inference) from JSONL and array-of-objects JSON
expect_exit 0 schema examples/events.jsonl --title Event --detect-formats --output "$OUT_DIR/events.schema.json"
expect_exit 0 schema examples/users.json --title User --detect-formats --output "$OUT_DIR/users.schema.json"

# 2) Python stubs
expect_exit 0 typeddict examples/events.jsonl --name Event --output "$OUT_DIR/events_typeddict.py"
expect_exit 0 dataclass examples/events.jsonl --name Event --output "$OUT_DIR/events_dataclass.py"
expect_exit 0 typeddict examples/users.json --name User --output "$OUT_DIR/users_typeddict.py"
expect_exit 0 dataclass examples/users.json --name User --frozen --output "$OUT_DIR/users_dataclass.py"

# 3) other flag combinations (stdout only — not committed)
expect_exit 0 schema examples/events.jsonl --title Event --strict-required --detect-formats
expect_exit 0 schema examples/events.jsonl examples/users.json --detect-formats
expect_exit 0 dataclass examples/events.jsonl --frozen

# 4) every generated Python file must parse and execute cleanly (ast.parse + exec)
"$PY" - "$OUT_DIR/events_typeddict.py" "$OUT_DIR/events_dataclass.py" \
       "$OUT_DIR/users_typeddict.py" "$OUT_DIR/users_dataclass.py" <<'PY'
import ast
import sys

for path in sys.argv[1:]:
    source = open(path, encoding="utf-8").read()
    ast.parse(source, filename=path)
    namespace = {}
    exec(compile(source, path, "exec"), namespace)  # noqa: S102 - generated stub, validated in this script
    classes = sorted(name for name in namespace if isinstance(namespace[name], type) and name[0].isupper())
    print(f"ok {path}: {', '.join(classes)}")
PY

# 5) error paths: input/parse errors exit 1, bad options exit 2
BAD="$(mktemp)"
trap 'rm -f "$BAD"' EXIT
printf '{"broken": \n' > "$BAD"
expect_exit 1 schema examples/does-not-exist.json
expect_exit 1 schema "$BAD"
expect_exit 1 typeddict examples/does-not-exist.jsonl
expect_exit 2 schema
expect_exit 2 schema examples/events.jsonl --format yaml
expect_exit 0 version

echo "examples regenerated: events.schema.json events_typeddict.py events_dataclass.py users.schema.json users_typeddict.py users_dataclass.py"
