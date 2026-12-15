use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Join {
    Always,
    And,
    Or,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RedirKind {
    In,
    Out,
    Append,
    Err,
    ErrAppend,
    ErrToOut,
}

#[derive(Clone, Debug)]
pub struct Redir {
    pub kind: RedirKind,
    pub target: String,
}

#[derive(Clone, Debug, Default)]
pub struct Command {
    pub args: Vec<String>,
    pub redirs: Vec<Redir>,
    pub assigns: Vec<(String, String)>,
}

#[derive(Clone, Debug)]
pub struct Pipeline {
    pub join: Join,
    pub stages: Vec<Command>,
    pub background: bool,
}

#[derive(Clone, PartialEq, Eq, Debug)]
enum Tok {
    Word(String, bool),
    Semi,
    Background,
    And,
    Or,
    Pipe,
    Redir(RedirKind),
}

pub trait Vars {
    fn get(&self, name: &str) -> Option<String>;
}

fn var_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn expand_var(chars: &[char], i: &mut usize, vars: &dyn Vars, out: &mut String) {
    *i += 1;
    if *i >= chars.len() {
        out.push('$');
        return;
    }
    let name: String = if chars[*i] == '{' {
        let start = *i + 1;
        let mut j = start;
        while j < chars.len() && chars[j] != '}' {
            j += 1;
        }
        let n = chars[start..j].iter().collect();
        *i = (j + 1).min(chars.len());
        n
    } else if chars[*i] == '?' || chars[*i] == '$' {
        *i += 1;
        String::from(chars[*i - 1])
    } else {
        let start = *i;
        while *i < chars.len() && var_char(chars[*i]) {
            *i += 1;
        }
        if start == *i {
            out.push('$');
            return;
        }
        chars[start..*i].iter().collect()
    };
    if let Some(v) = vars.get(&name) {
        out.push_str(&v);
    }
}

fn lex(src: &str, vars: &dyn Vars) -> Result<Vec<Tok>, String> {
    let chars: Vec<char> = src.chars().collect();
    let mut toks = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            ' ' | '\t' | '\r' => i += 1,
            '#' => break,
            '\n' | ';' => {
                toks.push(Tok::Semi);
                i += 1;
            }
            '&' if chars.get(i + 1) == Some(&'&') => {
                toks.push(Tok::And);
                i += 2;
            }
            '|' if chars.get(i + 1) == Some(&'|') => {
                toks.push(Tok::Or);
                i += 2;
            }
            '|' => {
                toks.push(Tok::Pipe);
                i += 1;
            }
            '&' => {
                toks.push(Tok::Background);
                i += 1;
            }
            '<' => {
                toks.push(Tok::Redir(RedirKind::In));
                i += 1;
            }
            '>' => {
                if chars.get(i + 1) == Some(&'>') {
                    toks.push(Tok::Redir(RedirKind::Append));
                    i += 2;
                } else {
                    toks.push(Tok::Redir(RedirKind::Out));
                    i += 1;
                }
            }
            '2' if chars.get(i + 1) == Some(&'>') && toks_boundary(&chars, i) => {
                if chars.get(i + 2) == Some(&'&') && chars.get(i + 3) == Some(&'1') {
                    toks.push(Tok::Redir(RedirKind::ErrToOut));
                    i += 4;
                } else if chars.get(i + 2) == Some(&'>') {
                    toks.push(Tok::Redir(RedirKind::ErrAppend));
                    i += 3;
                } else {
                    toks.push(Tok::Redir(RedirKind::Err));
                    i += 2;
                }
            }
            _ => {
                let mut word = String::new();
                let mut quoted = false;
                if c == '~' && matches!(chars.get(i + 1), None | Some('/') | Some(' ') | Some('\t') | Some(';')) {
                    word.push_str(&vars.get("HOME").unwrap_or_else(|| String::from("/")));
                    i += 1;
                }
                while i < chars.len() {
                    let c = chars[i];
                    match c {
                        ' ' | '\t' | '\r' | '\n' | ';' | '|' | '&' | '<' | '>' => break,
                        '\\' => {
                            if let Some(&n) = chars.get(i + 1) {
                                word.push(n);
                            }
                            i += 2;
                            quoted = true;
                        }
                        '\'' => {
                            quoted = true;
                            i += 1;
                            while i < chars.len() && chars[i] != '\'' {
                                word.push(chars[i]);
                                i += 1;
                            }
                            if i >= chars.len() {
                                return Err(String::from("niezamknięty cudzysłów '"));
                            }
                            i += 1;
                        }
                        '"' => {
                            quoted = true;
                            i += 1;
                            while i < chars.len() && chars[i] != '"' {
                                match chars[i] {
                                    '\\' if matches!(chars.get(i + 1), Some('"') | Some('\\') | Some('$')) => {
                                        word.push(chars[i + 1]);
                                        i += 2;
                                    }
                                    '$' => expand_var(&chars, &mut i, vars, &mut word),
                                    c => {
                                        word.push(c);
                                        i += 1;
                                    }
                                }
                            }
                            if i >= chars.len() {
                                return Err(String::from("niezamknięty cudzysłów \""));
                            }
                            i += 1;
                        }
                        '$' => expand_var(&chars, &mut i, vars, &mut word),
                        c => {
                            word.push(c);
                            i += 1;
                        }
                    }
                }
                toks.push(Tok::Word(word, quoted));
            }
        }
    }
    Ok(toks)
}

fn toks_boundary(chars: &[char], i: usize) -> bool {
    i == 0 || matches!(chars[i - 1], ' ' | '\t' | ';' | '|' | '&')
}

fn assignment(word: &str) -> Option<(String, String)> {
    let (k, v) = word.split_once('=')?;
    (!k.is_empty() && k.chars().all(var_char) && !k.starts_with(|c: char| c.is_ascii_digit())).then(|| (k.into(), v.into()))
}

pub fn parse(src: &str, vars: &dyn Vars) -> Result<Vec<Pipeline>, String> {
    let toks = lex(src, vars)?;
    let mut out = Vec::new();
    let mut join = Join::Always;
    let mut stages = Vec::new();
    let mut cmd = Command::default();
    let mut it = toks.into_iter().peekable();
    let finish = |cmd: &mut Command, stages: &mut Vec<Command>| -> Result<(), String> {
        if cmd.args.is_empty() && cmd.redirs.is_empty() && cmd.assigns.is_empty() {
            return if stages.is_empty() { Ok(()) } else { Err(String::from("pusty element potoku")) };
        }
        stages.push(core::mem::take(cmd));
        Ok(())
    };
    while let Some(t) = it.next() {
        match t {
            Tok::Word(w, quoted) => {
                if cmd.args.is_empty() && !quoted
                    && let Some(a) = assignment(&w)
                {
                    cmd.assigns.push(a);
                    continue;
                }
                cmd.args.push(w);
            }
            Tok::Redir(kind) => {
                if kind == RedirKind::ErrToOut {
                    cmd.redirs.push(Redir { kind, target: String::new() });
                    continue;
                }
                match it.next() {
                    Some(Tok::Word(w, _)) => cmd.redirs.push(Redir { kind, target: w }),
                    _ => return Err(String::from("brak pliku po przekierowaniu")),
                }
            }
            Tok::Pipe => {
                if cmd.args.is_empty() {
                    return Err(String::from("błąd składni przy '|'"));
                }
                finish(&mut cmd, &mut stages)?;
            }
            Tok::Semi | Tok::Background | Tok::And | Tok::Or => {
                finish(&mut cmd, &mut stages)?;
                if !stages.is_empty() {
                    let background = t == Tok::Background;
                    out.push(Pipeline { join, stages: core::mem::take(&mut stages), background });
                } else if t == Tok::Background {
                    return Err(String::from("błąd składni przy '&'"));
                } else if t != Tok::Semi {
                    return Err(String::from("błąd składni przy '&&' lub '||'"));
                }
                join = match t {
                    Tok::And => Join::And,
                    Tok::Or => Join::Or,
                    _ => Join::Always,
                };
            }
        }
    }
    finish(&mut cmd, &mut stages)?;
    if !stages.is_empty() {
        out.push(Pipeline { join, stages, background: false });
    } else if join != Join::Always {
        return Err(String::from("niedokończone polecenie"));
    }
    Ok(out)
}
