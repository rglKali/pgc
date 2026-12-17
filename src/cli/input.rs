//! Reading SQL from files, directories and standard input.

use std::io::{self, Read};
use std::path::{Path, PathBuf};

pub struct Source {
    /// The path as given, or `<stdin>`.
    pub name: String,
    pub text: String,
}

/// Reads files, with `-` for standard input.
pub fn read_files(paths: &[PathBuf]) -> io::Result<Vec<Source>> {
    paths.iter().map(|path| read(path)).collect()
}

/// Like `read_files`, also reading the `.sql` files of directories, in
/// name order.
pub fn read_paths(paths: &[PathBuf]) -> io::Result<Vec<Source>> {
    let mut sources = Vec::new();
    for path in paths {
        if path.is_dir() {
            let mut files = Vec::new();
            find_sql_files(path, &mut files)?;
            files.sort();
            for file in files {
                sources.push(read(&file)?);
            }
        } else {
            sources.push(read(path)?);
        }
    }
    Ok(sources)
}

fn find_sql_files(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            find_sql_files(&path, out)?;
        } else if path.extension().is_some_and(|extension| extension == "sql") {
            out.push(path);
        }
    }
    Ok(())
}

pub fn read(path: &Path) -> io::Result<Source> {
    let (name, text) = if path == Path::new("-") {
        let mut text = String::new();
        io::stdin().read_to_string(&mut text)?;
        ("<stdin>".to_string(), text)
    } else {
        let text = std::fs::read_to_string(path)
            .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", path.display())))?;
        (path.display().to_string(), text)
    };
    Ok(Source { name, text: blank_psql_commands(&text) })
}

/// Blanks the psql commands that `pg_dump` writes, such as `\connect`, so
/// that dumps can be read. Keeps every other character where it was, so that
/// positions in errors stay right.
fn blank_psql_commands(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let command = line.strip_prefix('\\').map(|rest| rest.split_whitespace().next().unwrap_or(""));
        if matches!(command, Some("restrict" | "unrestrict" | "connect" | "c")) {
            let content = line.trim_end_matches(['\r', '\n']);
            out.push_str(&" ".repeat(content.len()));
            out.push_str(&line[content.len()..]);
        } else {
            out.push_str(line);
        }
    }
    out
}
