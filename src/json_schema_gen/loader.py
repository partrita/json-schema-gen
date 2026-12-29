"""Load JSON / JSONL sample files into a flat list of sample values."""

from __future__ import annotations

import json
from pathlib import Path

JSONL_SUFFIXES = (".jsonl", ".ndjson")


class InputError(Exception):
    """A user-facing input/parse error (CLI exit code 1)."""


def _load_json_text(text: str, path: str) -> list:
    try:
        data = json.loads(text)
    except json.JSONDecodeError as exc:
        raise InputError(f"invalid JSON in {path}: {exc.msg} (line {exc.lineno}, column {exc.colno})") from exc
    if isinstance(data, list):
        # A top-level array contributes each element as one sample (the schema describes an element).
        return list(data)
    return [data]


def _load_jsonl_text(text: str, path: str) -> list:
    samples: list = []
    for lineno, line in enumerate(text.splitlines(), start=1):
        stripped = line.strip()
        if not stripped:
            continue
        try:
            samples.append(json.loads(stripped))
        except json.JSONDecodeError as exc:
            raise InputError(f"invalid JSON on line {lineno} of {path}: {exc.msg}") from exc
    return samples


def load_file(path: str) -> list:
    """Return the samples contributed by one file.

    ``.jsonl`` / ``.ndjson`` files contribute one sample per non-empty line; any other file is
    parsed as one JSON document — a top-level array contributes each element, anything else
    contributes a single sample.
    """
    file_path = Path(path)
    try:
        text = file_path.read_text(encoding="utf-8")
    except OSError as exc:
        raise InputError(f"cannot read {path}: {exc.strerror or exc}") from exc
    except UnicodeDecodeError as exc:
        raise InputError(f"cannot decode {path} as UTF-8: {exc}") from exc
    if text.startswith("\ufeff"):
        text = text[1:]
    if file_path.suffix.lower() in JSONL_SUFFIXES:
        return _load_jsonl_text(text, path)
    return _load_json_text(text, path)


def load_samples(paths: list[str]) -> list:
    """Load and concatenate samples from every path; an empty result is an error."""
    samples: list = []
    for path in paths:
        samples.extend(load_file(path))
    if not samples:
        raise InputError("no JSON samples found in: " + ", ".join(paths))
    return samples
