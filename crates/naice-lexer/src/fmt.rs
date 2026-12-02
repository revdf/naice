//! Source formatter for nAIce (`naice fmt`).
//!
//! Rewrites keyword/type synonyms to the canonical spelling, normalizes
//! indentation to 4 spaces, and strips trailing whitespace.

/// Canonical surface form for a keyword or type synonym.
///
/// Returns `None` when `word` is not a known alias (ordinary identifier).
pub fn canonical_form(word: &str) -> Option<&'static str> {
    match word {
        // Function
        "fn" | "def" | "func" | "function" => Some("fn"),
        // Variables
        "let" | "var" | "mut" => Some("let"),
        "const" => Some("const"),
        // Import
        "use" | "import" | "include" => Some("use"),
        "as" => Some("as"),
        // Control
        "return" => Some("return"),
        "if" => Some("if"),
        "else" => Some("else"),
        "for" => Some("for"),
        "in" => Some("in"),
        "while" => Some("while"),
        // Booleans
        "true" | "True" => Some("true"),
        "false" | "False" => Some("false"),
        // Null
        "none" | "None" | "null" | "nil" => Some("none"),
        // Logic (word form)
        "and" => Some("and"),
        "or" => Some("or"),
        "not" => Some("not"),
        // Builtin output
        "print" | "println" | "printf" => Some("print"),
        // Types
        "String" | "str" | "string" => Some("String"),
        "Int" | "int" | "i32" | "i64" => Some("Int"),
        "Float" | "float" | "double" | "f64" => Some("Float"),
        "Bool" | "bool" => Some("Bool"),
        "List" | "list" | "Vec" | "vector" => Some("List"),
        "void" => Some("void"),
        _ => None,
    }
}

/// Format nAIce source: normalize aliases, indent with 4 spaces, trim lines.
pub fn format_source(source: &str) -> String {
    let rewritten = rewrite_aliases(source);
    normalize_layout(&rewritten)
}

/// Replace keyword/type synonyms with their canonical spelling.
/// Strings and comments are left untouched.
fn rewrite_aliases(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut out = String::with_capacity(source.len());
    let mut i = 0;

    while i < bytes.len() {
        let c = bytes[i];

        // Line comment: // ...
        if c == b'/' && bytes.get(i + 1) == Some(&b'/') {
            let start = i;
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            out.push_str(&source[start..i]);
            continue;
        }

        // Block comment: /* ... */
        if c == b'/' && bytes.get(i + 1) == Some(&b'*') {
            let start = i;
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            if i + 1 < bytes.len() {
                i += 2;
            } else {
                i = bytes.len();
            }
            out.push_str(&source[start..i]);
            continue;
        }

        // String literal (preserve escapes and contents)
        if c == b'"' {
            let start = i;
            i += 1;
            while i < bytes.len() {
                match bytes[i] {
                    b'\\' => {
                        i += 1;
                        if i < bytes.len() {
                            i += 1;
                        }
                    }
                    b'"' => {
                        i += 1;
                        break;
                    }
                    _ => i += 1,
                }
            }
            out.push_str(&source[start..i]);
            continue;
        }

        // Identifier / keyword
        if is_ident_start(c) {
            let start = i;
            i += 1;
            while i < bytes.len() && is_ident_continue(bytes[i]) {
                i += 1;
            }
            let word = &source[start..i];
            if let Some(canon) = canonical_form(word) {
                out.push_str(canon);
            } else {
                out.push_str(word);
            }
            continue;
        }

        out.push(c as char);
        i += 1;
    }

    out
}

fn is_ident_start(c: u8) -> bool {
    matches!(c, b'A'..=b'Z' | b'a'..=b'z' | b'_')
}

fn is_ident_continue(c: u8) -> bool {
    matches!(c, b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_')
}

/// Apply 4-space indentation from brace nesting and strip trailing whitespace.
fn normalize_layout(source: &str) -> String {
    const INDENT: &str = "    ";
    let mut out = String::with_capacity(source.len());
    let mut depth: i32 = 0;
    let ends_with_newline = source.ends_with('\n');

    for (line_idx, raw_line) in source.lines().enumerate() {
        if line_idx > 0 {
            out.push('\n');
        }

        let trimmed_end = raw_line.trim_end();
        let trimmed = trimmed_end.trim_start();

        if trimmed.is_empty() {
            // Blank lines stay blank (no trailing spaces).
            continue;
        }

        // Dedent before lines that start with closing braces.
        let leading_closes = trimmed.chars().take_while(|&ch| ch == '}').count() as i32;
        let line_depth = (depth - leading_closes).max(0) as usize;

        for _ in 0..line_depth {
            out.push_str(INDENT);
        }
        out.push_str(trimmed);

        // Update depth from braces outside strings/comments on this line.
        depth = (depth + brace_delta(trimmed)).max(0);
    }

    if ends_with_newline || !out.is_empty() {
        // Preserve a final newline when the input had one, or always end files cleanly.
        if ends_with_newline || source.contains('\n') {
            out.push('\n');
        }
    }

    out
}

/// Net brace depth change on a single line, ignoring braces inside strings/comments.
fn brace_delta(line: &str) -> i32 {
    let bytes = line.as_bytes();
    let mut i = 0;
    let mut delta: i32 = 0;

    while i < bytes.len() {
        let c = bytes[i];

        if c == b'/' && bytes.get(i + 1) == Some(&b'/') {
            break; // rest of line is comment
        }
        if c == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        if c == b'"' {
            i += 1;
            while i < bytes.len() {
                match bytes[i] {
                    b'\\' => {
                        i += 1;
                        if i < bytes.len() {
                            i += 1;
                        }
                    }
                    b'"' => {
                        i += 1;
                        break;
                    }
                    _ => i += 1,
                }
            }
            continue;
        }

        match c {
            b'{' => delta += 1,
            b'}' => delta -= 1,
            _ => {}
        }
        i += 1;
    }

    delta
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_def_to_fn() {
        let src = "def main() {\n}\n";
        let formatted = format_source(src);
        assert!(formatted.contains("fn main()"));
        assert!(!formatted.contains("def "));
    }

    #[test]
    fn formats_str_to_string() {
        let src = "fn greet(name: str) {\n}\n";
        let formatted = format_source(src);
        assert!(formatted.contains("name: String"));
        assert!(!formatted.contains(": str"));
    }

    #[test]
    fn removes_trailing_whitespace() {
        let src = "fn main() {   \n    print(\"hi\")   \n}\n";
        let formatted = format_source(src);
        for line in formatted.lines() {
            assert_eq!(
                line,
                line.trim_end(),
                "line has trailing whitespace: {line:?}"
            );
        }
    }

    #[test]
    fn normalizes_indent_to_four_spaces() {
        let src = "fn main() {\nprint(\"x\")\n}\n";
        let formatted = format_source(src);
        assert!(formatted.contains("\n    print(\"x\")\n"));
    }
}
