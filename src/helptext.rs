//! Verbatim `--help` texts and usage lines (argparse wording from v0.1.0).

pub const TOP_USAGE: &str =
    "usage: json-schema-gen [-h] [--version]\n                       {schema,typeddict,dataclass,version} ...\n";

pub const TOP_HELP: &str = r#"usage: json-schema-gen [-h] [--version]
                       {schema,typeddict,dataclass,version} ...

Infer JSON Schema (Draft 2020-12), Python TypedDict and dataclass stubs from
JSON / JSONL sample files.

positional arguments:
  {schema,typeddict,dataclass,version}
    schema              infer a JSON Schema Draft 2020-12 document
    typeddict           generate a Python TypedDict module
    dataclass           generate a Python dataclass module
    version             print the version and exit

options:
  -h, --help            show this help message and exit
  --version             show program's version number and exit
"#;

pub const SCHEMA_USAGE: &str = "usage: json-schema-gen schema [-h] [--title NAME] [--strict-required]\n                              [--detect-formats] [--output FILE]\n                              FILE [FILE ...]\n";

pub const SCHEMA_HELP: &str = r#"usage: json-schema-gen schema [-h] [--title NAME] [--strict-required]
                              [--detect-formats] [--output FILE]
                              FILE [FILE ...]

positional arguments:
  FILE               JSON or JSONL sample files

options:
  -h, --help         show this help message and exit
  --title NAME       set the schema title
  --strict-required  mark every observed property as required (default: only
                     properties present in every sample)
  --detect-formats   infer string formats (date-time, date, uuid, email, uri)
  --output FILE      write to FILE instead of stdout
"#;

pub const TYPEDDICT_USAGE: &str = "usage: json-schema-gen typeddict [-h] [--name NAME] [--output FILE]\n                                 FILE [FILE ...]\n";

pub const TYPEDDICT_HELP: &str = r#"usage: json-schema-gen typeddict [-h] [--name NAME] [--output FILE]
                                 FILE [FILE ...]

positional arguments:
  FILE           JSON or JSONL sample files

options:
  -h, --help     show this help message and exit
  --name NAME    root class name (default: derived from the first file name)
  --output FILE  write to FILE instead of stdout
"#;

pub const DATACLASS_USAGE: &str = "usage: json-schema-gen dataclass [-h] [--name NAME] [--frozen] [--output FILE]\n                                 FILE [FILE ...]\n";

pub const DATACLASS_HELP: &str = r#"usage: json-schema-gen dataclass [-h] [--name NAME] [--frozen] [--output FILE]
                                 FILE [FILE ...]

positional arguments:
  FILE           JSON or JSONL sample files

options:
  -h, --help     show this help message and exit
  --name NAME    root class name (default: derived from the first file name)
  --frozen       emit @dataclass(frozen=True)
  --output FILE  write to FILE instead of stdout
"#;

pub const VERSION_USAGE: &str = "usage: json-schema-gen version [-h]\n";

pub const VERSION_HELP: &str = r#"usage: json-schema-gen version [-h]

options:
  -h, --help  show this help message and exit
"#;
