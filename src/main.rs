mod ast;
mod codegen;
mod lexer;
mod parser;

use std::env;
use std::fs;
use std::io::{self, Read, Write};
use std::path::PathBuf;

use codegen::Codegen;
use lexer::Lexer;
use parser::Parser;

fn usage() -> &'static str {
    "Usage: c2rs [INPUT.c] [-o OUTPUT.rs]\n\nTranspile a supported subset of C to Rust. Reads stdin when INPUT.c is omitted.\n"
}

fn run() -> Result<(), String> {
    let mut input_path: Option<PathBuf> = None;
    let mut output_path: Option<PathBuf> = None;
    let mut args = env::args().skip(1);

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print!("{}", usage());
                return Ok(());
            }
            "-o" | "--output" => {
                let path = args.next().ok_or("Missing path after -o/--output")?;
                output_path = Some(PathBuf::from(path));
            }
            _ if arg.starts_with('-') && arg != "-" => {
                return Err(format!("Unknown option: {}\n{}", arg, usage()));
            }
            _ if input_path.is_none() => input_path = Some(PathBuf::from(arg)),
            _ => return Err(format!("Unexpected argument: {}\n{}", arg, usage())),
        }
    }

    let source = if let Some(path) = &input_path {
        fs::read_to_string(path)
            .map_err(|e| format!("Could not read '{}': {}", path.display(), e))?
    } else {
        let mut source = String::new();
        io::stdin()
            .read_to_string(&mut source)
            .map_err(|e| format!("Could not read stdin: {}", e))?;
        source
    };

    let tokens = Lexer::new(&source)
        .tokenize_spanned()
        .map_err(|e| format!("Lexer error: {}", e))?;
    let program = Parser::new(tokens)
        .parse_program()
        .map_err(|e| format!("Parser error: {}", e))?;
    let rust = Codegen::new().generate(&program);

    if let Some(path) = output_path {
        fs::write(&path, rust)
            .map_err(|e| format!("Could not write '{}': {}", path.display(), e))?;
    } else {
        io::stdout()
            .write_all(rust.as_bytes())
            .map_err(|e| format!("Could not write stdout: {}", e))?;
    }
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("c2rs: {}", error);
        std::process::exit(1);
    }
}
