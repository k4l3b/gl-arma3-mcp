//! SQF source handling done by the MCP server before an Exec is sent.

/// A `/*` with no closing `*/`; `line` is 1-based.
#[derive(Debug, PartialEq, Eq)]
pub struct UnclosedComment {
    pub line: usize,
}

impl std::fmt::Display for UnclosedComment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "unclosed /* comment at line {}", self.line)
    }
}

/// Replaces every `//` and `/* */` comment outside a string with one space per character,
/// keeping its `\n` and `\r`: `compile` rejects comments (only the preprocessor removes them,
/// and it works on files, not strings), while Script error lines and positions must still
/// point where the caller wrote them. Strings are `"..."` and `'...'`; a doubled quote inside
/// one reads as the string closing and reopening, which leaves it untouched all the same. An
/// unclosed string leaves the rest as is, for the engine to report. Preprocessor directives
/// (`#define`, ...) are not handled.
pub fn blank_comments(code: &str) -> Result<String, UnclosedComment> {
    let mut out = String::with_capacity(code.len());
    let mut chars = code.chars().peekable();
    let mut line = 1;
    while let Some(c) = chars.next() {
        if c == '\n' {
            line += 1;
        }
        if c == '"' || c == '\'' {
            out.push(c);
            for n in chars.by_ref() {
                out.push(n);
                if n == '\n' {
                    line += 1;
                }
                if n == c {
                    break;
                }
            }
        } else if c == '/' && chars.peek() == Some(&'/') {
            out.push(' ');
            while let Some(&n) = chars.peek() {
                if n == '\n' || n == '\r' {
                    break;
                }
                out.push(' ');
                chars.next();
            }
        } else if c == '/' && chars.peek() == Some(&'*') {
            chars.next();
            out.push_str("  ");
            let start = line;
            let mut prev = '\0';
            let mut closed = false;
            for n in chars.by_ref() {
                out.push(if n == '\n' || n == '\r' { n } else { ' ' });
                if n == '\n' {
                    line += 1;
                }
                if prev == '*' && n == '/' {
                    closed = true;
                    break;
                }
                prev = n;
            }
            if !closed {
                return Err(UnclosedComment { line: start });
            }
        } else {
            out.push(c);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_comment_becomes_spaces() {
        assert_eq!(blank_comments("1 + 1 // why\n2").unwrap(), "1 + 1       \n2");
        assert_eq!(blank_comments("// a\r\n1 // b").unwrap(), "    \r\n1     ");
    }

    #[test]
    fn block_comment_keeps_line_breaks_and_one_space_per_character() {
        assert_eq!(blank_comments("a /* ñ\r\nb */ c").unwrap(), "a     \r\n     c");
    }

    #[test]
    fn unclosed_block_comment_names_its_line() {
        assert_eq!(blank_comments("1;\r\n2; /* x\n3 */*"), Ok("1;\r\n2;     \n    *".into()));
        assert_eq!(blank_comments("1;\r\n2; /* x\n3 *"), Err(UnclosedComment { line: 2 }));
        assert_eq!(blank_comments("/*/"), Err(UnclosedComment { line: 1 }));
    }

    #[test]
    fn comments_inside_strings_stay() {
        let code = r#"["a // b", 'c /* d', "x""//""y", 'p''/*''q'] // z"#;
        assert_eq!(
            blank_comments(code).unwrap(),
            r#"["a // b", 'c /* d', "x""//""y", 'p''/*''q']     "#
        );
    }

    #[test]
    fn unclosed_string_leaves_the_rest_untouched() {
        assert_eq!(blank_comments("1 // a\n\"b // c\n/* d").unwrap(), "1     \n\"b // c\n/* d");
        assert_eq!(blank_comments("'b /* c").unwrap(), "'b /* c");
    }
}
