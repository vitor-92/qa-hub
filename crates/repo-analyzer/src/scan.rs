//! Small text-scanning helpers shared by the heuristics.

use crate::lang::Language;

/// Longest evidence snippet, in characters.
pub const EVIDENCE_CHARS: usize = 160;

/// Trims a line and cuts it to [`EVIDENCE_CHARS`], on a char boundary.
pub fn evidence(line: &str) -> String {
    let line = line.trim();
    if line.chars().count() <= EVIDENCE_CHARS {
        return line.to_string();
    }
    let mut out: String = line.chars().take(EVIDENCE_CHARS - 3).collect();
    out.push_str("...");
    out
}

/// Byte offsets where each line starts.
pub struct Lines {
    starts: Vec<usize>,
}

impl Lines {
    pub fn new(text: &str) -> Self {
        let mut starts = vec![0];
        starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
        Self { starts }
    }

    /// 1-based line number of a byte offset.
    pub fn line_of(&self, offset: usize) -> usize {
        match self.starts.binary_search(&offset) {
            Ok(i) => i + 1,
            Err(i) => i,
        }
    }
}

/// The text of a 1-based line.
pub fn line_text(text: &str, line: usize) -> &str {
    text.lines().nth(line.saturating_sub(1)).unwrap_or("")
}

/// Lexical details needed to skip strings and comments while matching
/// brackets.
#[derive(Debug, Clone, Copy)]
pub struct Syntax {
    /// `'...'` is a string (JS, Python, PHP, Ruby), not a char or lifetime.
    pub single_quote_strings: bool,
    /// `` `...` `` is a string (JS, Go).
    pub backtick_strings: bool,
    /// `//` and `/* */` comments.
    pub slash_comments: bool,
    /// `#` comments.
    pub hash_comments: bool,
}

impl Syntax {
    pub fn for_language(lang: Language) -> Self {
        use Language::*;
        Self {
            single_quote_strings: matches!(
                lang,
                JavaScript | TypeScript | Python | Php | Ruby | Dart
            ),
            backtick_strings: matches!(lang, JavaScript | TypeScript | Go),
            slash_comments: !matches!(lang, Python | Ruby | Shell | Elixir),
            hash_comments: matches!(lang, Python | Ruby | Shell | Elixir | Php),
        }
    }
}

/// Longest span scanned for a closing bracket. Keeps a missing bracket in a
/// large file from making the scan quadratic.
const MAX_SPAN: usize = 128 * 1024;

/// Given the byte offset of an opening bracket, returns the offset of its
/// matching closing bracket, skipping strings and comments roughly.
pub fn matching_close(text: &str, open_at: usize, syntax: Syntax) -> Option<usize> {
    let bytes = text.as_bytes();
    let open = *bytes.get(open_at)?;
    let close = match open {
        b'(' => b')',
        b'{' => b'}',
        b'[' => b']',
        _ => return None,
    };
    let end = bytes.len().min(open_at.saturating_add(MAX_SPAN));
    let mut depth = 0usize;
    let mut i = open_at;
    while i < end {
        let b = bytes[i];
        match b {
            b'"' => i = skip_string(bytes, i, b'"', end),
            b'\'' if syntax.single_quote_strings => i = skip_string(bytes, i, b'\'', end),
            b'\'' => i = skip_char_literal(bytes, i, end),
            b'`' if syntax.backtick_strings => i = skip_string(bytes, i, b'`', end),
            b'/' if syntax.slash_comments && bytes.get(i + 1) == Some(&b'/') => {
                i = skip_to_newline(bytes, i, end);
            }
            b'/' if syntax.slash_comments && bytes.get(i + 1) == Some(&b'*') => {
                i = find_from(bytes, i + 2, b"*/", end).map_or(end, |p| p + 1);
            }
            b'#' if syntax.hash_comments => i = skip_to_newline(bytes, i, end),
            _ if b == open => depth += 1,
            _ if b == close => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Returns the index of the closing quote (or `end - 1`).
fn skip_string(bytes: &[u8], start: usize, quote: u8, end: usize) -> usize {
    let mut i = start + 1;
    while i < end {
        match bytes[i] {
            b'\\' => i += 2,
            b if b == quote => return i,
            b'\n' if quote != b'`' && quote != b'"' => return i,
            _ => i += 1,
        }
    }
    end.saturating_sub(1)
}

/// Skips `'x'` or `'\n'`; leaves lifetimes and generics alone.
fn skip_char_literal(bytes: &[u8], start: usize, end: usize) -> usize {
    if bytes.get(start + 1) == Some(&b'\\') {
        // '\n', '\'', '\\', '\x7f', '\u{1F600}'
        let limit = end.min(start + 12);
        return (start + 3..limit)
            .find(|&i| bytes[i] == b'\'')
            .unwrap_or(start);
    }
    // One UTF-8 scalar between the quotes, so `'a` lifetimes stay untouched.
    for len in 1..=4 {
        let close = start + 1 + len;
        if close < end
            && bytes[close] == b'\''
            && std::str::from_utf8(&bytes[start + 1..close]).is_ok_and(|s| s.chars().count() == 1)
        {
            return close;
        }
    }
    start
}

fn skip_to_newline(bytes: &[u8], start: usize, end: usize) -> usize {
    bytes[start..end]
        .iter()
        .position(|&b| b == b'\n')
        .map_or(end.saturating_sub(1), |p| start + p)
}

fn find_from(bytes: &[u8], start: usize, needle: &[u8], end: usize) -> Option<usize> {
    if start >= end {
        return None;
    }
    bytes[start..end]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| start + p)
}

/// Removes `//` and `/* */` comments, for checking whether a block is empty.
pub fn strip_slash_comments(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let mut last = 0;
    while i < bytes.len() {
        if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'/') {
            out.push_str(&text[last..i]);
            i = skip_to_newline(bytes, i, bytes.len());
            last = i;
        } else if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
            out.push_str(&text[last..i]);
            i = find_from(bytes, i + 2, b"*/", bytes.len()).map_or(bytes.len(), |p| p + 2);
            last = i;
            continue;
        }
        i += 1;
    }
    if last < text.len() {
        out.push_str(&text[last..]);
    }
    out
}

/// Leading whitespace width of a line, tabs counting as four.
pub fn indent(line: &str) -> usize {
    line.chars()
        .take_while(|c| c.is_whitespace())
        .map(|c| if c == '\t' { 4 } else { 1 })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    const JS: Syntax = Syntax {
        single_quote_strings: true,
        backtick_strings: true,
        slash_comments: true,
        hash_comments: false,
    };
    const RUST: Syntax = Syntax {
        single_quote_strings: false,
        backtick_strings: false,
        slash_comments: true,
        hash_comments: false,
    };

    #[test]
    fn matches_brackets_past_strings_and_comments() {
        let text = "f(\"(\", ')', `)`, // don't )\n x)";
        assert_eq!(matching_close(text, 1, JS), Some(text.len() - 1));
    }

    #[test]
    fn rust_lifetimes_do_not_open_strings() {
        let text = "{ fn a<'a>(x: &'a str) -> char { '}' } }";
        assert_eq!(matching_close(text, 0, RUST), Some(text.len() - 1));
    }

    #[test]
    fn evidence_is_cut_on_char_boundaries() {
        let long = "é".repeat(300);
        let cut = evidence(&long);
        assert_eq!(cut.chars().count(), EVIDENCE_CHARS);
        assert!(cut.ends_with("..."));
    }

    #[test]
    fn strips_comments() {
        assert_eq!(strip_slash_comments(" // expected\n ").trim(), "");
        assert_eq!(strip_slash_comments("/* a */x").trim(), "x");
    }

    #[test]
    fn line_numbers_are_one_based() {
        let lines = Lines::new("a\nb\nc");
        assert_eq!(lines.line_of(0), 1);
        assert_eq!(lines.line_of(2), 2);
        assert_eq!(lines.line_of(4), 3);
    }
}
