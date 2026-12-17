//! `pgc [--sql] [FILE]` prints the syntax tree of a SQL file, or of standard
//! input. With `--sql`, prints it as normalised SQL instead.

use std::io::{self, Read, Write};
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args: Vec<_> = std::env::args().skip(1).collect();
    let as_sql = args.first().is_some_and(|arg| arg == "--sql");
    if as_sql {
        args.remove(0);
    }
    let path = args.into_iter().next().filter(|path| path != "-");
    let name = path.as_deref().unwrap_or("<stdin>");

    let source = match &path {
        Some(path) => std::fs::read_to_string(path),
        None => {
            let mut source = String::new();
            io::stdin().read_to_string(&mut source).map(|_| source)
        }
    };
    let source = match source {
        Ok(source) => source,
        Err(error) => {
            eprintln!("{name}: {error}");
            return ExitCode::FAILURE;
        }
    };

    let statements = match pgc::parse(&source) {
        Ok(statements) => statements,
        Err(error) => {
            eprintln!("{name}:{error}");
            return ExitCode::FAILURE;
        }
    };
    let output = if as_sql { pgc::to_sql(&statements) } else { format!("{statements:#?}\n") };
    // A closed pipe (`pgc x.sql | head`) is not worth reporting.
    match io::stdout().write_all(output.as_bytes()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
