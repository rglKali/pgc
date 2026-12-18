//! Names in generated code.

/// The words of a name: `GetUserByID`, `get_user_by_id` and `user-id` all
/// split into lower case words.
pub fn words(name: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = name.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if !c.is_alphanumeric() {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            continue;
        }
        // A new word at a capital after a lower case letter or digit, or
        // before a lower case letter in a run of capitals: `ByID`, `HTTPServer`.
        let previous = i.checked_sub(1).map(|j| chars[j]);
        let next = chars.get(i + 1);
        let boundary = c.is_uppercase()
            && (previous.is_some_and(|p| p.is_lowercase() || p.is_ascii_digit())
                || (previous.is_some_and(char::is_uppercase) && next.is_some_and(|n| n.is_lowercase())));
        if boundary && !current.is_empty() {
            words.push(std::mem::take(&mut current));
        }
        current.extend(c.to_lowercase());
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

/// Words that Go spells in capitals.
const INITIALISMS: &[&str] = &[
    "acl", "api", "ascii", "cpu", "css", "dns", "eof", "guid", "html", "http", "https", "id", "ip", "json",
    "lhs", "qps", "ram", "rhs", "rpc", "sla", "smtp", "sql", "ssh", "tcp", "tls", "ttl", "udp", "ui", "uid",
    "uri", "url", "utf8", "uuid", "vm", "xml", "xsrf", "xss",
];

fn go_word(word: &str) -> String {
    if INITIALISMS.contains(&word) {
        return word.to_uppercase();
    }
    let mut chars = word.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

/// `GetUserByID`, for exported Go names.
pub fn go_exported(name: &str) -> String {
    let name: String = words(name).iter().map(|w| go_word(w)).collect();
    match name.chars().next() {
        Some(c) if c.is_ascii_digit() => format!("X{name}"),
        None => "X".into(),
        _ => name,
    }
}

const GO_KEYWORDS: &[&str] = &[
    "break",
    "case",
    "chan",
    "const",
    "continue",
    "default",
    "defer",
    "else",
    "fallthrough",
    "for",
    "func",
    "go",
    "goto",
    "if",
    "import",
    "interface",
    "map",
    "package",
    "range",
    "return",
    "select",
    "struct",
    "switch",
    "type",
    "var",
    "ctx",
    "q",
    "err",
    "rows",
    "row",
    "items",
    "tag",
    "r",
];

/// `userID`, for Go parameters. Avoids keywords and the names the generated
/// code uses itself.
pub fn go_local(name: &str) -> String {
    let words = words(name);
    let mut out = String::new();
    for (i, word) in words.iter().enumerate() {
        if i == 0 {
            out.push_str(word);
        } else {
            out.push_str(&go_word(word));
        }
    }
    if out.is_empty() || out.starts_with(|c: char| c.is_ascii_digit()) {
        out = format!("v{out}");
    }
    if GO_KEYWORDS.contains(&out.as_str()) { format!("{out}_") } else { out }
}

/// Whether a name can be a Go package's.
pub fn go_package(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        && !GO_KEYWORDS[..25].contains(&name)
}

const PYTHON_KEYWORDS: &[&str] = &[
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue", "def",
    "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is",
    "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while", "with", "yield",
];

pub fn is_python_keyword(name: &str) -> bool {
    PYTHON_KEYWORDS.contains(&name)
}

/// The operating systems and architectures that Go reads from a file name's
/// last `_` part: `users_linux.go` builds only on Linux.
const GO_BUILD_SUFFIXES: &[&str] = &[
    "test",
    "aix",
    "android",
    "darwin",
    "dragonfly",
    "freebsd",
    "hurd",
    "illumos",
    "ios",
    "js",
    "linux",
    "nacl",
    "netbsd",
    "openbsd",
    "plan9",
    "solaris",
    "wasip1",
    "windows",
    "zos",
    "386",
    "amd64",
    "amd64p32",
    "arm",
    "armbe",
    "arm64",
    "arm64be",
    "loong64",
    "mips",
    "mipsle",
    "mips64",
    "mips64le",
    "mips64p32",
    "mips64p32le",
    "ppc",
    "ppc64",
    "ppc64le",
    "riscv",
    "riscv64",
    "s390",
    "s390x",
    "sparc",
    "sparc64",
    "wasm",
];

/// Why Go would not build a file of this name everywhere, if it would not.
pub fn go_file_problem(stem: &str) -> Option<String> {
    let (_, last) = stem.rsplit_once('_')?;
    GO_BUILD_SUFFIXES.contains(&last).then(|| {
        if last == "test" {
            "Go reads a file ending in _test.go as tests".to_string()
        } else {
            format!("Go builds a file ending in _{last}.go only for {last}")
        }
    })
}

/// `user_id`, for Python names.
pub fn snake(name: &str) -> String {
    let mut out = words(name).join("_");
    if out.is_empty() || out.starts_with(|c: char| c.is_ascii_digit()) {
        out = format!("v_{out}");
    }
    out
}

/// A Python parameter: avoids keywords and the names the generated code
/// uses itself.
pub fn python_local(name: &str) -> String {
    let out = snake(name);
    let taken =
        PYTHON_KEYWORDS.contains(&out.as_str()) || ["conn", "r", "rows", "tag"].contains(&out.as_str());
    if taken { format!("{out}_") } else { out }
}

/// A dataclass field: only keywords are a problem there.
pub fn python_field(name: &str) -> String {
    let out = snake(name);
    if PYTHON_KEYWORDS.contains(&out.as_str()) { format!("{out}_") } else { out }
}

/// `GetUser`, for Python classes.
pub fn pascal(name: &str) -> String {
    let name: String = words(name)
        .iter()
        .map(|w| {
            let mut chars = w.chars();
            chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
        })
        .collect();
    if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) { format!("X{name}") } else { name }
}

/// `getUser`, for TypeScript functions, fields and parameters.
pub fn camel(name: &str) -> String {
    let pascal = pascal(name);
    if pascal.starts_with('X') && words(name).first().is_none_or(|w| !w.starts_with('x')) {
        // A name that starts with a digit keeps the X that `pascal` gave it.
        return format!("x{}", &pascal[1..]);
    }
    let mut chars = pascal.chars();
    chars.next().map_or_else(String::new, |first| first.to_lowercase().chain(chars).collect())
}

/// Words a TypeScript function cannot be named, in strict mode and in
/// modules.
const TYPESCRIPT_RESERVED: &[&str] = &[
    "arguments",
    "as",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "eval",
    "export",
    "extends",
    "false",
    "finally",
    "for",
    "function",
    "if",
    "implements",
    "import",
    "in",
    "instanceof",
    "interface",
    "let",
    "new",
    "null",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "static",
    "super",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "var",
    "void",
    "while",
    "with",
    "yield",
];

/// A TypeScript function of a generated module: avoids reserved words and
/// `pgc`, the name the module imports pgc.ts as.
pub fn typescript_function(name: &str) -> String {
    let out = camel(name);
    if TYPESCRIPT_RESERVED.contains(&out.as_str()) || out == "pgc" { format!("{out}_") } else { out }
}

/// Makes each name unique by adding `_2`, `_3` and so on.
pub fn unique(names: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in names {
        let mut candidate = name.clone();
        let mut n = 2;
        while out.contains(&candidate) {
            candidate = format!("{name}_{n}");
            n += 1;
        }
        out.push(candidate);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(words("GetUserByID"), ["get", "user", "by", "id"]);
        assert_eq!(words("HTTPServer"), ["http", "server"]);
        assert_eq!(go_exported("get_user_by_id"), "GetUserByID");
        assert_eq!(go_exported("created_at"), "CreatedAt");
        assert_eq!(go_local("user_id"), "userID");
        assert_eq!(go_local("type"), "type_");
        assert!(go_package("store") && !go_package("go") && !go_package("Store"));
        assert_eq!(snake("GetUserByID"), "get_user_by_id");
        assert_eq!(python_local("from"), "from_");
        assert_eq!(pascal("get_user"), "GetUser");
        assert_eq!(camel("GetUserByID"), "getUserById");
        assert_eq!(camel("created_at"), "createdAt");
        assert_eq!(camel("2fa"), "x2fa");
        assert_eq!(typescript_function("Delete"), "delete_");
        assert_eq!(unique(vec!["id".into(), "id".into(), "name".into()]), ["id", "id_2", "name"]);
    }
}
