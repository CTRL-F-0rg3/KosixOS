use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Name(String),
    Str(String),
    Num(f64),
    Sym(&'static str),
    Eof,
}

#[derive(Clone, Debug)]
pub struct Token {
    pub tok: Tok,
    pub line: u32,
}

const SYMBOLS: &[&str] = &[
    "...", "..", "==", "~=", "<=", ">=", "//", "::", "+", "-", "*", "/", "%", "^", "#", "<", ">", "=", "(", ")", "{", "}",
    "[", "]", ";", ":", ",", ".",
];

pub fn lex(src: &str) -> Result<Vec<Token>, String> {
    let b = src.as_bytes();
    let mut i = 0;
    let mut line = 1u32;
    let mut out = Vec::new();
    while i < b.len() {
        let c = b[i];
        if c == b'\n' {
            line += 1;
            i += 1;
            continue;
        }
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if c == b'-' && b.get(i + 1) == Some(&b'-') {
            i += 2;
            if let Some(level) = long_bracket(b, i) {
                let (_, end) = long_string(b, i, level, &mut line)?;
                i = end;
            } else {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            continue;
        }
        if c.is_ascii_alphabetic() || c == b'_' {
            let start = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            out.push(Token { tok: Tok::Name(String::from(&src[start..i])), line });
            continue;
        }
        if c.is_ascii_digit() || (c == b'.' && b.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let (n, end) = number(src, i).ok_or_else(|| alloc::format!("line {line}: malformed number"))?;
            out.push(Token { tok: Tok::Num(n), line });
            i = end;
            continue;
        }
        if c == b'"' || c == b'\'' {
            let (s, end) = quoted(src, i, line)?;
            out.push(Token { tok: Tok::Str(s), line });
            i = end;
            continue;
        }
        if c == b'['
            && let Some(level) = long_bracket(b, i) {
                let (s, end) = long_string(b, i, level, &mut line)?;
                out.push(Token { tok: Tok::Str(s), line });
                i = end;
                continue;
            }
        let sym = SYMBOLS
            .iter()
            .find(|s| src[i..].starts_with(**s))
            .ok_or_else(|| alloc::format!("line {line}: unexpected character '{}'", c as char))?;
        out.push(Token { tok: Tok::Sym(sym), line });
        i += sym.len();
    }
    out.push(Token { tok: Tok::Eof, line });
    Ok(out)
}

fn long_bracket(b: &[u8], i: usize) -> Option<usize> {
    if b.get(i) != Some(&b'[') {
        return None;
    }
    let mut j = i + 1;
    while b.get(j) == Some(&b'=') {
        j += 1;
    }
    (b.get(j) == Some(&b'[')).then_some(j - i - 1)
}

fn long_string(b: &[u8], i: usize, level: usize, line: &mut u32) -> Result<(String, usize), String> {
    let mut j = i + level + 2;
    if b.get(j) == Some(&b'\n') {
        *line += 1;
        j += 1;
    }
    let start = j;
    while j < b.len() {
        if b[j] == b']' && b[j + 1..].iter().take(level).all(|&c| c == b'=') && b.get(j + 1 + level) == Some(&b']') {
            let s = String::from_utf8_lossy(&b[start..j]).into_owned();
            return Ok((s, j + level + 2));
        }
        if b[j] == b'\n' {
            *line += 1;
        }
        j += 1;
    }
    Err(alloc::format!("line {line}: unfinished long string"))
}

fn number(src: &str, i: usize) -> Option<(f64, usize)> {
    let b = src.as_bytes();
    if b[i] == b'0' && matches!(b.get(i + 1), Some(b'x' | b'X')) {
        let mut j = i + 2;
        while j < b.len() && b[j].is_ascii_hexdigit() {
            j += 1;
        }
        return Some((u64::from_str_radix(&src[i + 2..j], 16).ok()? as f64, j));
    }
    let mut j = i;
    while j < b.len() && (b[j].is_ascii_digit() || b[j] == b'.') {
        j += 1;
    }
    if j < b.len() && matches!(b[j], b'e' | b'E') {
        j += 1;
        if j < b.len() && matches!(b[j], b'+' | b'-') {
            j += 1;
        }
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
    }
    Some((src[i..j].parse().ok()?, j))
}

fn quoted(src: &str, i: usize, line: u32) -> Result<(String, usize), String> {
    let b = src.as_bytes();
    let quote = b[i];
    let mut out = String::new();
    let mut chars = src[i + 1..].char_indices();
    while let Some((off, ch)) = chars.next() {
        match ch {
            c if c as u32 == quote as u32 => return Ok((out, i + 1 + off + 1)),
            '\n' => break,
            '\\' => {
                let (_, e) = chars.next().ok_or_else(|| alloc::format!("line {line}: bad escape"))?;
                out.push(match e {
                    'n' => '\n',
                    't' => '\t',
                    'r' => '\r',
                    '0' => '\0',
                    other => other,
                });
            }
            c => out.push(c),
        }
    }
    Err(alloc::format!("line {line}: unfinished string"))
}
