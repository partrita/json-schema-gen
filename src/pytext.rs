//! Python `str` semantics needed for byte-identical output: Unicode whitespace,
//! `splitlines()`, `strip()`, `isidentifier()`, keywords and regex `\w`.

use crate::ident_table::{DIGITS, ID_CONTINUE, ID_START, WORD_CHARS};

/// Python `str.isspace()` / regex `\s` for `str` patterns (CPython 3.12).
pub fn is_py_space(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, '\u{1c}'..='\u{1f}')
}

fn in_ranges(table: &[(u32, u32)], cp: u32) -> bool {
    table
        .binary_search_by(|&(lo, hi)| {
            if cp < lo {
                std::cmp::Ordering::Greater
            } else if cp > hi {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

fn is_line_break(ch: char) -> bool {
    matches!(
        ch,
        '\n' | '\r'
            | '\u{0b}'
            | '\u{0c}'
            | '\u{1c}'
            | '\u{1d}'
            | '\u{1e}'
            | '\u{85}'
            | '\u{2028}'
            | '\u{2029}'
    )
}

/// Python `str.splitlines()` (keeps no line endings; `\r\n` is one break).
pub fn py_splitlines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0usize;
    let mut iter = text.char_indices().peekable();
    while let Some((idx, ch)) = iter.next() {
        if !is_line_break(ch) {
            continue;
        }
        lines.push(&text[start..idx]);
        let mut end = idx + ch.len_utf8();
        if ch == '\r' {
            if let Some(&(next_idx, '\n')) = iter.peek() {
                iter.next();
                end = next_idx + 1;
            }
        }
        start = end;
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

/// Python `str.strip()` (Unicode whitespace on both ends).
pub fn py_strip(text: &str) -> &str {
    text.trim_matches(is_py_space)
}

/// Python `str.casefold()`-free lower for ASCII suffixes: `str.lower()`.
pub fn py_lower(text: &str) -> String {
    text.chars().flat_map(|c| c.to_lowercase()).collect()
}

/// Python `str.isidentifier()` (XID_Start / XID_Continue plus underscore).
pub fn is_py_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !in_ranges(ID_START, first as u32) {
        return false;
    }
    chars.all(|c| in_ranges(ID_CONTINUE, c as u32))
}

/// Python `keyword.iskeyword(name)` (Python 3.13 keyword list).
pub fn is_keyword(name: &str) -> bool {
    matches!(
        name,
        "False"
            | "None"
            | "True"
            | "and"
            | "as"
            | "assert"
            | "async"
            | "await"
            | "break"
            | "class"
            | "continue"
            | "def"
            | "del"
            | "elif"
            | "else"
            | "except"
            | "finally"
            | "for"
            | "from"
            | "global"
            | "if"
            | "import"
            | "in"
            | "is"
            | "lambda"
            | "nonlocal"
            | "not"
            | "or"
            | "pass"
            | "raise"
            | "return"
            | "try"
            | "while"
            | "with"
            | "yield"
    )
}

/// Python regex `\w` for `str` patterns.
pub fn is_word_char(ch: char) -> bool {
    if ch.is_ascii() {
        return ch.is_ascii_alphanumeric() || ch == '_';
    }
    in_ranges(WORD_CHARS, ch as u32)
}

/// Python `str.isdigit()` for a single char.
pub fn is_py_digit(ch: char) -> bool {
    in_ranges(DIGITS, ch as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitlines_handles_all_python_breaks() {
        assert_eq!(py_splitlines(""), Vec::<&str>::new());
        assert_eq!(py_splitlines("a\nb"), vec!["a", "b"]);
        assert_eq!(py_splitlines("a\n"), vec!["a"]);
        assert_eq!(py_splitlines("a\r\nb\rc"), vec!["a", "b", "c"]);
        assert_eq!(py_splitlines("a\u{2028}b\u{85}c"), vec!["a", "b", "c"]);
    }

    #[test]
    fn strip_follows_python_whitespace() {
        assert_eq!(py_strip(" \t x \u{3000}"), "x");
        assert_eq!(py_strip("\u{00a0}"), "");
    }

    #[test]
    fn identifiers_and_keywords() {
        assert!(is_py_identifier("from"));
        assert!(is_py_identifier("_2fa"));
        assert!(is_py_identifier("이름"));
        assert!(!is_py_identifier("user-id"));
        assert!(!is_py_identifier("2fa"));
        assert!(!is_py_identifier(""));
        assert!(is_keyword("class"));
        assert!(is_keyword("None"));
        assert!(!is_keyword("type"));
    }

    #[test]
    fn word_chars_match_regex_w() {
        assert!(is_word_char('a'));
        assert!(is_word_char('_'));
        assert!(is_word_char('한'));
        assert!(!is_word_char('-'));
        assert!(!is_word_char(' '));
    }
}
