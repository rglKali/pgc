//! The `pgc` command: parse, format and model PostgreSQL schemas.

mod input;
mod report;
mod summary;

use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use pgc::schema::{Catalog, NoteKind};

use report::Reporter;

#[derive(Parser)]
#[command(version, about = "PostgreSQL schemas as code", max_term_width = 100)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Print the syntax tree of SQL files.
    Parse {
        /// Files to read, or `-` for standard input.
        #[arg(default_value = "-")]
        files: Vec<PathBuf>,
    },
    /// Print SQL files in a normalised form.
    ///
    /// Comments and the original layout are not kept.
    Fmt {
        /// Files to read, or `-` for standard input.
        #[arg(default_value = "-")]
        files: Vec<PathBuf>,
    },
    /// Build the schema that SQL files describe, and summarise it.
    ///
    /// Statements are applied in order, as PostgreSQL would run them. The
    /// files of a directory are read in name order, including subdirectories.
    /// `pg_dump` output can be read as is.
    Schema {
        /// Files or directories to read, or `-` for standard input.
        #[arg(default_value = "-")]
        paths: Vec<PathBuf>,
        /// Print the schema as SQL instead of a summary.
        #[arg(long)]
        sql: bool,
        /// List every statement that was ignored, not just how many.
        #[arg(short, long)]
        verbose: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let mut reporter = Reporter::new();
    let output = match cli.command {
        Command::Parse { files } => {
            each_file(&files, &mut reporter, |statements| format!("{statements:#?}\n"))
        }
        Command::Fmt { files } => each_file(&files, &mut reporter, pgc::to_sql),
        Command::Schema { paths, sql, verbose } => schema(&paths, sql, verbose, &mut reporter),
    };
    if let Some(output) = output {
        // A closed pipe, as in `pgc fmt x.sql | head`, is not worth reporting.
        let _ = io::stdout().write_all(output.as_bytes());
    }
    if reporter.failed() { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}

/// Parses each file and joins the output of `print` for each. Stops at the
/// first file that cannot be read or parsed.
fn each_file(
    files: &[PathBuf],
    reporter: &mut Reporter,
    print: impl Fn(&[pgc::ast::Statement]) -> String,
) -> Option<String> {
    let sources = input::read_files(files).map_err(|error| reporter.io_error(&error)).ok()?;
    let mut output = String::new();
    for source in &sources {
        let statements =
            pgc::parse(&source.text).map_err(|error| reporter.parse_error(source, &error)).ok()?;
        output.push_str(&print(&statements));
    }
    Some(output)
}

fn schema(paths: &[PathBuf], sql: bool, verbose: bool, reporter: &mut Reporter) -> Option<String> {
    let sources = input::read_paths(paths).map_err(|error| reporter.io_error(&error)).ok()?;
    if sources.is_empty() {
        reporter.message("error", "no .sql files found");
        return None;
    }
    let mut catalog = Catalog::new();
    let mut ignored: Vec<(String, usize)> = Vec::new();
    for source in &sources {
        let statements =
            pgc::parse(&source.text).map_err(|error| reporter.parse_error(source, &error)).ok()?;
        for statement in &statements {
            let notes = match catalog.apply(statement) {
                Ok(notes) => notes,
                Err(error) => {
                    reporter.schema_error(source, &error);
                    return None;
                }
            };
            for note in notes {
                match note.kind {
                    NoteKind::Warning => reporter.warning(source, &note.message, note.span),
                    NoteKind::Ignored if verbose => reporter.note(source, &note.message, note.span),
                    NoteKind::Ignored => match ignored.iter_mut().find(|(reason, _)| *reason == note.message)
                    {
                        Some((_, count)) => *count += 1,
                        None => ignored.push((note.message, 1)),
                    },
                }
            }
        }
    }
    if !ignored.is_empty() {
        let total: usize = ignored.iter().map(|(_, count)| count).sum();
        let mut message = format!("ignored {total} statement{} (-v lists them):", plural(total));
        for (reason, count) in &ignored {
            message.push_str(&format!("\n  {count:>4}  {reason}"));
        }
        reporter.message("note", &message);
    }
    Some(if sql { catalog.to_sql() } else { summary::summary(&catalog) })
}

fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}
