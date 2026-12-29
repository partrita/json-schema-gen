"""Command-line interface for json-schema-gen."""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

from . import __version__
from .infer import infer_schema
from .loader import InputError, load_samples
from .pygen import generate_dataclass, generate_typeddict, pascal_case

TOOL_NAME = "json-schema-gen"

EXIT_OK = 0
EXIT_INPUT_ERROR = 1


def _default_name(path: str) -> str:
    return pascal_case(Path(path).stem)


def _emit(text: str, output: str | None) -> None:
    if output:
        try:
            Path(output).write_text(text, encoding="utf-8")
        except OSError as exc:
            raise InputError(f"cannot write {output}: {exc.strerror or exc}") from exc
        print(f"wrote {output}", file=sys.stderr)
    else:
        sys.stdout.write(text)


def _cmd_schema(args: argparse.Namespace) -> int:
    samples = load_samples(args.files)
    document = infer_schema(
        samples,
        title=args.title,
        strict_required=args.strict_required,
        detect_formats=args.detect_formats,
    )
    rendered = json.dumps(document, ensure_ascii=False, indent=2) + "\n"
    _emit(rendered, args.output)
    return EXIT_OK


def _cmd_typeddict(args: argparse.Namespace) -> int:
    samples = load_samples(args.files)
    name = args.name or _default_name(args.files[0])
    code = generate_typeddict(samples, name=name)
    _emit(code, args.output)
    return EXIT_OK


def _cmd_dataclass(args: argparse.Namespace) -> int:
    samples = load_samples(args.files)
    name = args.name or _default_name(args.files[0])
    code = generate_dataclass(samples, name=name, frozen=args.frozen)
    _emit(code, args.output)
    return EXIT_OK


def _cmd_version(_args: argparse.Namespace) -> int:
    print(f"{TOOL_NAME} {__version__}")
    return EXIT_OK


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog=TOOL_NAME,
        description=(
            "Infer JSON Schema (Draft 2020-12), Python TypedDict and dataclass stubs "
            "from JSON / JSONL sample files."
        ),
    )
    parser.add_argument("--version", action="version", version=f"%(prog)s {__version__}")
    subparsers = parser.add_subparsers(dest="command", required=True)

    schema_parser = subparsers.add_parser("schema", help="infer a JSON Schema Draft 2020-12 document")
    schema_parser.add_argument("files", nargs="+", metavar="FILE", help="JSON or JSONL sample files")
    schema_parser.add_argument("--title", metavar="NAME", help="set the schema title")
    schema_parser.add_argument(
        "--strict-required",
        action="store_true",
        help="mark every observed property as required (default: only properties present in every sample)",
    )
    schema_parser.add_argument(
        "--detect-formats",
        action="store_true",
        help="infer string formats (date-time, date, uuid, email, uri)",
    )
    schema_parser.add_argument("--output", metavar="FILE", help="write to FILE instead of stdout")
    schema_parser.set_defaults(func=_cmd_schema)

    typeddict_parser = subparsers.add_parser("typeddict", help="generate a Python TypedDict module")
    typeddict_parser.add_argument("files", nargs="+", metavar="FILE", help="JSON or JSONL sample files")
    typeddict_parser.add_argument(
        "--name", metavar="NAME", help="root class name (default: derived from the first file name)"
    )
    typeddict_parser.add_argument("--output", metavar="FILE", help="write to FILE instead of stdout")
    typeddict_parser.set_defaults(func=_cmd_typeddict)

    dataclass_parser = subparsers.add_parser("dataclass", help="generate a Python dataclass module")
    dataclass_parser.add_argument("files", nargs="+", metavar="FILE", help="JSON or JSONL sample files")
    dataclass_parser.add_argument(
        "--name", metavar="NAME", help="root class name (default: derived from the first file name)"
    )
    dataclass_parser.add_argument(
        "--frozen", action="store_true", help="emit @dataclass(frozen=True)"
    )
    dataclass_parser.add_argument("--output", metavar="FILE", help="write to FILE instead of stdout")
    dataclass_parser.set_defaults(func=_cmd_dataclass)

    version_parser = subparsers.add_parser("version", help="print the version and exit")
    version_parser.set_defaults(func=_cmd_version)
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    try:
        return int(args.func(args))
    except InputError as exc:
        print(f"{TOOL_NAME}: error: {exc}", file=sys.stderr)
        return EXIT_INPUT_ERROR
