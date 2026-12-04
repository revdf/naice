//! Structured compiler diagnostics for nAIce.
//!
//! Error codes in use:
//! - `E001` — parse error
//! - `E002` — undefined variable
//! - `E003` — generic codegen error
//! - `E004` — linker undefined symbol
//! - `E005` — invalid type in `extern c`
//! - `E006` — name collision (`fn` / `extern c fn`)
//! - `E007` — invalid `[link]` / `--link` configuration

/// A single compiler diagnostic ready to print to the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Error code such as `E001`, `E002`.
    pub code: &'static str,
    /// Short summary shown after `error[CODE]:`.
    pub message: String,
    /// Source file path (or `<stdin>`).
    pub file: String,
    /// 1-based line number.
    pub line: usize,
    /// 1-based column number.
    pub col: usize,
    /// The source line contents (without trailing newline).
    pub snippet: String,
    /// Caret underline, optionally followed by a short note.
    pub pointer: String,
}

impl Diagnostic {
    /// Build a diagnostic from a byte offset into `source`.
    pub fn at_offset(
        code: &'static str,
        message: impl Into<String>,
        file: impl Into<String>,
        source: &str,
        offset: usize,
        highlight_len: usize,
        note: impl Into<String>,
    ) -> Self {
        let (line, col, snippet) = location_at(source, offset);
        let len = highlight_len.max(1);
        let mut pointer = String::new();
        // col is 1-based; pad with spaces then carets.
        for _ in 1..col {
            pointer.push(' ');
        }
        for _ in 0..len {
            pointer.push('^');
        }
        let note = note.into();
        if !note.is_empty() {
            pointer.push(' ');
            pointer.push_str(&note);
        }
        Self {
            code,
            message: message.into(),
            file: file.into(),
            line,
            col,
            snippet,
            pointer,
        }
    }

    /// Diagnostic without a precise source location (still attaches the file name).
    pub fn at_file(
        code: &'static str,
        message: impl Into<String>,
        file: impl Into<String>,
    ) -> Self {
        Self {
            code,
            message: message.into(),
            file: file.into(),
            line: 1,
            col: 1,
            snippet: String::new(),
            pointer: String::new(),
        }
    }

    /// Try to locate `needle` in `source` and highlight it; falls back to [`at_file`].
    pub fn at_name(
        code: &'static str,
        message: impl Into<String>,
        file: impl Into<String>,
        source: &str,
        needle: &str,
        note: impl Into<String>,
    ) -> Self {
        let file = file.into();
        let message = message.into();
        if needle.is_empty() {
            return Self::at_file(code, message, file);
        }
        if let Some(offset) = source.find(needle) {
            Self::at_offset(code, message, file, source, offset, needle.len(), note)
        } else {
            Self::at_file(code, message, file)
        }
    }

    /// Print this diagnostic to stderr with ANSI colors.
    pub fn emit(&self) {
        eprintln!("{self}");
    }
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // error[E001]: message
        writeln!(f, "\x1b[31merror\x1b[0m[{}]: {}", self.code, self.message)?;
        //  --> file:line:col
        write!(f, " \x1b[36m-->\x1b[0m {}", self.file)?;
        if self.line > 0 {
            write!(f, ":{}:{}", self.line, self.col)?;
        }
        writeln!(f)?;

        if !self.snippet.is_empty() {
            writeln!(f, "  |")?;
            writeln!(f, "{} | {}", self.line, self.snippet)?;
            writeln!(f, "  | {}", self.pointer)?;
        }
        Ok(())
    }
}

/// Map a byte offset to `(line, col, line_text)` with 1-based line/col.
pub fn location_at(source: &str, offset: usize) -> (usize, usize, String) {
    let offset = offset.min(source.len());
    let mut line = 1usize;
    let mut col = 1usize;
    let mut line_start = 0usize;

    for (i, ch) in source.char_indices() {
        if i >= offset {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 1;
            line_start = i + 1;
        } else {
            col += 1;
        }
    }

    let rest = &source[line_start..];
    let line_end = rest
        .find('\n')
        .map(|i| line_start + i)
        .unwrap_or(source.len());
    let snippet = source[line_start..line_end]
        .trim_end_matches('\r')
        .to_string();
    (line, col, snippet)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn location_basic() {
        let src = "fn main() {\n    let x =\n}\n";
        let (line, col, snippet) = location_at(src, src.find('=').unwrap() + 1);
        assert_eq!(line, 2);
        assert!(col >= 1);
        assert!(snippet.contains("let x"));
    }

    #[test]
    fn diagnostic_display_contains_code() {
        let src = "fn main() {\n    print(xyz)\n}\n";
        let offset = src.find("xyz").unwrap();
        let d = Diagnostic::at_offset(
            "E002",
            "undefined variable",
            "hello.naice",
            src,
            offset,
            3,
            "variable `xyz` not declared in this scope",
        );
        let text = d.to_string();
        assert!(text.contains("E002"));
        assert!(text.contains("undefined variable"));
        assert!(text.contains("hello.naice"));
        assert!(text.contains('^'));
    }
}
