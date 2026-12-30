//! Command-line interface for json-schema-gen (argparse-compatible behaviour:
//! same options, help texts, error messages and exit codes as v0.1.0).
//! Deliberate difference: long options must be spelled out in full (argparse's
//! unambiguous-prefix abbreviation is not supported).

use std::fs;
use std::io::Write;

use crate::helptext::{
    DATACLASS_HELP, DATACLASS_USAGE, SCHEMA_HELP, SCHEMA_USAGE, TOP_HELP, TOP_USAGE,
    TYPEDDICT_HELP, TYPEDDICT_USAGE, VERSION_HELP, VERSION_USAGE,
};
use crate::infer::infer_schema;
use crate::json::dump_pretty;
use crate::loader::{load_samples, path_stem, InputError};
use crate::pygen::{generate_dataclass, generate_typeddict, pascal_case};
use crate::{TOOL_NAME, VERSION};

pub const EXIT_OK: i32 = 0;
pub const EXIT_INPUT_ERROR: i32 = 1;

#[derive(Default, Debug)]
struct Parsed {
    files: Vec<String>,
    output: Option<String>,
    title: Option<String>,
    name: Option<String>,
    strict_required: bool,
    detect_formats: bool,
    frozen: bool,
}

enum SubFlow {
    Help(&'static str),
    Error { msg: String },
    Unrecognized(Vec<String>),
}

fn is_negative_number(tok: &str) -> bool {
    let Some(body) = tok.strip_prefix('-') else {
        return false;
    };
    if !body.is_empty() && body.bytes().all(|b| b.is_ascii_digit()) {
        return true;
    }
    if let Some((int_part, frac)) = body.split_once('.') {
        return int_part.bytes().all(|b| b.is_ascii_digit())
            && !frac.is_empty()
            && frac.bytes().all(|b| b.is_ascii_digit());
    }
    false
}

fn looks_like_option(tok: &str) -> bool {
    tok.starts_with('-') && tok != "-" && !is_negative_number(tok) && !tok.contains(' ')
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OptKind {
    Value(&'static str),
    Flag(&'static str),
}

/// Known long options for each subcommand.
fn option_kind(cmd: &str, tok: &str) -> Option<OptKind> {
    let flags: &[&str] = match cmd {
        "schema" => &["--strict-required", "--detect-formats"],
        "dataclass" => &["--frozen"],
        _ => &[],
    };
    let values: &[&str] = match cmd {
        "schema" => &["--title", "--output"],
        "typeddict" | "dataclass" => &["--name", "--output"],
        _ => &[],
    };
    for name in values {
        if tok == *name {
            return Some(OptKind::Value(name));
        }
        if let Some(rest) = tok.strip_prefix(name) {
            if rest.starts_with('=') {
                return Some(OptKind::Value(name));
            }
        }
    }
    for name in flags {
        if tok == *name {
            return Some(OptKind::Flag(name));
        }
        if let Some(rest) = tok.strip_prefix(name) {
            if rest.starts_with('=') {
                return Some(OptKind::Flag(name));
            }
        }
    }
    None
}

fn parse_args(cmd: &str, args: &[String], help: &'static str) -> Result<Parsed, SubFlow> {
    let mut parsed = Parsed::default();
    let mut extras: Vec<String> = Vec::new();
    let mut files_started = false;
    let mut files_closed = false;
    let mut after_dd = false;
    let mut i = 0usize;
    while i < args.len() {
        let tok = args[i].as_str();
        if after_dd {
            if files_closed {
                extras.push(tok.to_string());
            } else {
                parsed.files.push(tok.to_string());
                files_started = true;
            }
            i += 1;
            continue;
        }
        if tok == "--" {
            after_dd = true;
            i += 1;
            continue;
        }
        if tok == "-h" || tok == "--help" {
            return Err(SubFlow::Help(help));
        }
        // argparse: a token containing a space is never treated as an option
        if !tok.contains(' ') {
            if let Some(kind) = option_kind(cmd, tok) {
                if files_started {
                    files_closed = true;
                }
                match kind {
                    OptKind::Flag(name) => {
                        if let Some(rest) = tok.strip_prefix(name) {
                            if let Some(value) = rest.strip_prefix('=') {
                                return Err(SubFlow::Error {
                                    msg: format!(
                                        "argument {}: ignored explicit argument '{}'",
                                        name, value
                                    ),
                                });
                            }
                        }
                        match name {
                            "--strict-required" => parsed.strict_required = true,
                            "--detect-formats" => parsed.detect_formats = true,
                            "--frozen" => parsed.frozen = true,
                            _ => {}
                        }
                        i += 1;
                        continue;
                    }
                    OptKind::Value(name) => {
                        let rest = &tok[name.len()..];
                        let (value, next) = if let Some(v) = rest.strip_prefix('=') {
                            (v.to_string(), i + 1)
                        } else {
                            match args.get(i + 1) {
                                Some(next_tok) if !looks_like_option(next_tok) => {
                                    (next_tok.clone(), i + 2)
                                }
                                _ => {
                                    return Err(SubFlow::Error {
                                        msg: format!("argument {}: expected one argument", name),
                                    });
                                }
                            }
                        };
                        match name {
                            "--title" => parsed.title = Some(value),
                            "--name" => parsed.name = Some(value),
                            "--output" => parsed.output = Some(value),
                            _ => {}
                        }
                        i = next;
                        continue;
                    }
                }
            }
        }
        if looks_like_option(tok) {
            extras.push(tok.to_string());
            if files_started {
                files_closed = true;
            }
            i += 1;
            continue;
        }
        // positional (A token)
        if files_closed {
            extras.push(tok.to_string());
        } else {
            parsed.files.push(tok.to_string());
            files_started = true;
        }
        i += 1;
    }
    if parsed.files.is_empty() {
        return Err(SubFlow::Error {
            msg: "the following arguments are required: FILE".to_string(),
        });
    }
    if !extras.is_empty() {
        return Err(SubFlow::Unrecognized(extras));
    }
    Ok(parsed)
}

fn parse_version_sub(args: &[String]) -> Result<(), SubFlow> {
    let mut unrecognized: Vec<String> = Vec::new();
    let mut after_dd = false;
    for tok in args {
        if after_dd {
            unrecognized.push(tok.clone());
            continue;
        }
        if tok == "--" {
            after_dd = true;
            continue;
        }
        if tok == "-h" || tok == "--help" {
            return Err(SubFlow::Help(VERSION_HELP));
        }
        unrecognized.push(tok.clone());
    }
    if !unrecognized.is_empty() {
        return Err(SubFlow::Unrecognized(unrecognized));
    }
    Ok(())
}

fn os_error_text(err: &std::io::Error) -> String {
    match err.raw_os_error() {
        Some(2) => "No such file or directory".to_string(),
        Some(13) => "Permission denied".to_string(),
        Some(21) => "Is a directory".to_string(),
        Some(20) => "Not a directory".to_string(),
        Some(36) => "File name too long".to_string(),
        _ => err.to_string(),
    }
}

fn emit(text: &str, output: &Option<String>) -> Result<(), InputError> {
    match output {
        Some(path) => {
            fs::write(path, text.as_bytes()).map_err(|err| {
                InputError(format!("cannot write {}: {}", path, os_error_text(&err)))
            })?;
            eprintln!("wrote {}", path);
            Ok(())
        }
        None => {
            let mut stdout = std::io::stdout();
            let _ = stdout.write_all(text.as_bytes());
            let _ = stdout.flush();
            Ok(())
        }
    }
}

fn default_name(path: &str) -> String {
    pascal_case(&path_stem(path))
}

fn cmd_schema(args: &Parsed) -> i32 {
    let samples = match load_samples(&args.files) {
        Ok(s) => s,
        Err(err) => return input_error(&err.0),
    };
    let document = match infer_schema(
        &samples,
        args.title.as_deref(),
        args.strict_required,
        args.detect_formats,
    ) {
        Ok(doc) => doc,
        Err(msg) => return input_error(&msg),
    };
    let rendered = dump_pretty(&document) + "\n";
    match emit(&rendered, &args.output) {
        Ok(()) => EXIT_OK,
        Err(err) => input_error(&err.0),
    }
}

fn cmd_typeddict(args: &Parsed) -> i32 {
    let samples = match load_samples(&args.files) {
        Ok(s) => s,
        Err(err) => return input_error(&err.0),
    };
    let name = match &args.name {
        Some(n) if !n.is_empty() => n.clone(),
        _ => default_name(&args.files[0]),
    };
    let code = match generate_typeddict(&samples, &name, false) {
        Ok(c) => c,
        Err(msg) => return input_error(&msg),
    };
    match emit(&code, &args.output) {
        Ok(()) => EXIT_OK,
        Err(err) => input_error(&err.0),
    }
}

fn cmd_dataclass(args: &Parsed) -> i32 {
    let samples = match load_samples(&args.files) {
        Ok(s) => s,
        Err(err) => return input_error(&err.0),
    };
    let name = match &args.name {
        Some(n) if !n.is_empty() => n.clone(),
        _ => default_name(&args.files[0]),
    };
    let code = match generate_dataclass(&samples, &name, false, args.frozen) {
        Ok(c) => c,
        Err(msg) => return input_error(&msg),
    };
    match emit(&code, &args.output) {
        Ok(()) => EXIT_OK,
        Err(err) => input_error(&err.0),
    }
}

fn input_error(message: &str) -> i32 {
    eprintln!("{}: error: {}", TOOL_NAME, message);
    EXIT_INPUT_ERROR
}

fn top_error(msg: &str) -> i32 {
    eprintln!("{}{}: error: {}", TOP_USAGE, TOOL_NAME, msg);
    2
}

fn sub_error(usage: &str, prog: &str, msg: &str) -> i32 {
    eprintln!("{}{}: error: {}", usage, prog, msg);
    2
}

const COMMANDS: [&str; 4] = ["schema", "typeddict", "dataclass", "version"];

pub fn run(args: &[String]) -> i32 {
    let mut top_extras: Vec<String> = Vec::new();
    let mut i = 0usize;
    let mut command: Option<&str> = None;
    while i < args.len() {
        let tok = args[i].as_str();
        if tok == "-h" || tok == "--help" {
            print!("{}", TOP_HELP);
            let _ = std::io::stdout().flush();
            return EXIT_OK;
        }
        if tok == "--version" {
            println!("{} {}", TOOL_NAME, VERSION);
            return EXIT_OK;
        }
        if tok == "--" {
            i += 1;
            if i < args.len() {
                command = Some(args[i].as_str());
                i += 1;
            }
            break;
        }
        if looks_like_option(tok) {
            top_extras.push(tok.to_string());
            i += 1;
            continue;
        }
        command = Some(tok);
        i += 1;
        break;
    }
    let Some(command) = command else {
        return top_error("the following arguments are required: command");
    };
    if !COMMANDS.contains(&command) {
        return top_error(&format!(
            "argument command: invalid choice: '{}' (choose from schema, typeddict, dataclass, version)",
            command
        ));
    }
    let rest = &args[i..];

    let flow = match command {
        "schema" => match parse_args("schema", rest, SCHEMA_HELP) {
            Ok(parsed) => {
                return finish(parsed, &top_extras, cmd_schema);
            }
            Err(flow) => (flow, SCHEMA_USAGE, "json-schema-gen schema"),
        },
        "typeddict" => match parse_args("typeddict", rest, TYPEDDICT_HELP) {
            Ok(parsed) => {
                return finish(parsed, &top_extras, cmd_typeddict);
            }
            Err(flow) => (flow, TYPEDDICT_USAGE, "json-schema-gen typeddict"),
        },
        "dataclass" => match parse_args("dataclass", rest, DATACLASS_HELP) {
            Ok(parsed) => {
                return finish(parsed, &top_extras, cmd_dataclass);
            }
            Err(flow) => (flow, DATACLASS_USAGE, "json-schema-gen dataclass"),
        },
        _ => match parse_version_sub(rest) {
            Ok(()) => {
                if !top_extras.is_empty() {
                    return top_error(&format!("unrecognized arguments: {}", top_extras.join(" ")));
                }
                println!("{} {}", TOOL_NAME, VERSION);
                return EXIT_OK;
            }
            Err(flow) => (flow, VERSION_USAGE, "json-schema-gen version"),
        },
    };
    let (flow, usage, prog) = flow;
    handle_flow(flow, usage, prog, &top_extras)
}

fn finish(parsed: Parsed, top_extras: &[String], run: impl FnOnce(&Parsed) -> i32) -> i32 {
    if !top_extras.is_empty() {
        return top_error(&format!("unrecognized arguments: {}", top_extras.join(" ")));
    }
    run(&parsed)
}

fn handle_flow(flow: SubFlow, usage: &str, prog: &str, top_extras: &[String]) -> i32 {
    match flow {
        SubFlow::Help(text) => {
            print!("{}", text);
            let _ = std::io::stdout().flush();
            EXIT_OK
        }
        SubFlow::Error { msg } => sub_error(usage, prog, &msg),
        SubFlow::Unrecognized(mut extras) => {
            let mut all = top_extras.to_vec();
            all.append(&mut extras);
            top_error(&format!("unrecognized arguments: {}", all.join(" ")))
        }
    }
}
