//! Layout: text with places where a line may break, in groups that break
//! together, after Wadler's "prettier printer".

/// The indent of each nesting level.
pub(super) const INDENT: usize = 4;

#[derive(Debug, Clone)]
pub(super) enum Doc {
    Text(String),
    /// A space, or a line break if the group breaks.
    Line,
    /// Nothing, or a line break if the group breaks.
    SoftLine,
    /// Always a line break; the groups around it break.
    HardLine,
    /// An empty line, if at the start of a line.
    Blank,
    /// A `--` comment: written at the end of the line, before the next
    /// line break. A group with more after it breaks.
    LineSuffix(String),
    /// A comment on its own line.
    Comment(String),
    /// Breaks all its lines, or none: none if it fits on the line.
    Group {
        force: bool,
        docs: Vec<Doc>,
    },
    /// Lines inside are indented one level more.
    Nest(Vec<Doc>),
}

pub(super) fn text(text: impl Into<String>) -> Doc {
    Doc::Text(text.into())
}

pub(super) fn group(docs: Vec<Doc>) -> Doc {
    Doc::Group { force: false, docs }
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Flat,
    Break,
}

struct Output {
    text: String,
    column: usize,
    at_line_start: bool,
    indent: usize,
    blank: bool,
    suffix: Vec<String>,
}

impl Output {
    fn newline(&mut self, indent: usize) {
        for suffix in std::mem::take(&mut self.suffix) {
            self.text.push_str(&suffix);
            self.at_line_start = false;
        }
        if !self.at_line_start {
            self.text.push('\n');
            self.at_line_start = true;
            self.column = 0;
        }
        self.indent = indent;
    }

    fn write(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if self.at_line_start {
            if text == " " {
                return;
            }
            if self.blank && !self.text.is_empty() {
                self.text.push('\n');
            }
            self.blank = false;
            self.text.extend(std::iter::repeat_n(' ', self.indent));
            self.column = self.indent;
            self.at_line_start = false;
        }
        self.text.push_str(text);
        match text.rfind('\n') {
            Some(i) => self.column = text.len() - i - 1,
            None => self.column += text.chars().count(),
        }
    }
}

pub(super) fn render(doc: &Doc, width: usize) -> String {
    let mut out = Output {
        text: String::new(),
        column: 0,
        at_line_start: true,
        indent: 0,
        blank: false,
        suffix: Vec::new(),
    };
    let mut stack: Vec<(usize, Mode, &Doc)> = vec![(0, Mode::Break, doc)];
    while let Some((indent, mode, doc)) = stack.pop() {
        match doc {
            Doc::Text(text) | Doc::Comment(text) => out.write(text),
            Doc::Line if mode == Mode::Flat => out.write(" "),
            Doc::SoftLine if mode == Mode::Flat => {}
            Doc::Line | Doc::SoftLine | Doc::HardLine => out.newline(indent),
            Doc::Blank => out.blank |= out.at_line_start,
            Doc::LineSuffix(text) => out.suffix.push(text.clone()),
            Doc::Group { force, docs } => {
                let mode = if mode == Mode::Flat
                    || (!force && fits(width.saturating_sub(out.column), docs, &stack))
                {
                    Mode::Flat
                } else {
                    Mode::Break
                };
                stack.extend(docs.iter().rev().map(|d| (indent, mode, d)));
            }
            Doc::Nest(docs) => stack.extend(docs.iter().rev().map(|d| (indent + INDENT, mode, d))),
        }
    }
    out.newline(0);
    out.text
}

/// Whether `docs`, flat, and what follows them up to the next line break,
/// fit in `width` columns.
fn fits(width: usize, docs: &[Doc], rest: &[(usize, Mode, &Doc)]) -> bool {
    let mut remaining = width as isize;
    // (in the group being measured, mode, doc)
    let mut todo: Vec<(bool, Mode, &Doc)> = docs.iter().rev().map(|d| (true, Mode::Flat, d)).collect();
    let mut rest = rest.iter().rev();
    // A comment in the group, which must end the line.
    let mut comment = false;
    // Whether code in the group has been measured: comments on their own
    // lines before it do not break the group.
    let mut code = false;
    loop {
        let (inside, mode, doc) = match todo.pop() {
            Some(next) => next,
            None => match rest.next() {
                Some(&(_, mode, doc)) => (false, mode, doc),
                None => return true,
            },
        };
        match doc {
            Doc::Comment(_) => {}
            Doc::Text(text) => {
                if inside && text != " " {
                    if comment {
                        return false;
                    }
                    code = true;
                }
                match text.split_once('\n') {
                    Some((first, _)) => return !inside && remaining >= first.chars().count() as isize,
                    None => remaining -= text.chars().count() as isize,
                }
            }
            Doc::Line if mode == Mode::Flat => remaining -= 1,
            Doc::SoftLine if mode == Mode::Flat => {}
            Doc::Line | Doc::SoftLine => return true,
            Doc::HardLine if inside && !code => remaining = width as isize,
            Doc::HardLine => return !inside,
            Doc::Blank => {}
            Doc::LineSuffix(_) => comment |= inside,
            Doc::Group { force, docs } => {
                let mode = if *force && !inside { Mode::Break } else { mode };
                if *force && inside {
                    return false;
                }
                todo.extend(docs.iter().rev().map(|d| (inside, mode, d)));
            }
            Doc::Nest(docs) => todo.extend(docs.iter().rev().map(|d| (inside, mode, d))),
        }
        if remaining < 0 {
            return false;
        }
    }
}
