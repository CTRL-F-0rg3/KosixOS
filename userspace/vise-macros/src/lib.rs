use proc_macro::{Delimiter, Group, Ident, Literal, Punct, Spacing, Span, TokenStream, TokenTree};

type Result<T> = core::result::Result<T, (Span, String)>;

const KEYWORDS: &[&str] = &["regular", "medium", "bold", "left", "center", "right"];

#[proc_macro]
pub fn vise(input: TokenStream) -> TokenStream {
    let tokens: Vec<TokenTree> = input.into_iter().collect();
    match compile_vise(&tokens) {
        Ok(ts) => ts,
        Err((span, msg)) => compile_error(span, &msg),
    }
}

#[proc_macro]
pub fn palette(input: TokenStream) -> TokenStream {
    let tokens: Vec<TokenTree> = input.into_iter().collect();
    match compile_palette(&tokens) {
        Ok(ts) => ts,
        Err((span, msg)) => compile_error(span, &msg),
    }
}

fn compile_error(span: Span, msg: &str) -> TokenStream {
    let mut lit = Literal::string(msg);
    lit.set_span(span);
    let mut out = code("::core::compile_error!");
    out.extend([TokenTree::Group(Group::new(Delimiter::Parenthesis, TokenStream::from(TokenTree::Literal(lit))))]);
    out.extend(code(";"));
    out
}

fn code(s: &str) -> TokenStream {
    s.parse().expect("vise: internal codegen error")
}

fn group(delim: Delimiter, inner: TokenStream) -> TokenTree {
    TokenTree::Group(Group::new(delim, inner))
}

fn is_punct(t: Option<&TokenTree>, c: char) -> bool {
    matches!(t, Some(TokenTree::Punct(p)) if p.as_char() == c)
}

fn is_ident(t: Option<&TokenTree>, name: &str) -> bool {
    matches!(t, Some(TokenTree::Ident(i)) if i.to_string() == name)
}

fn is_brace(t: Option<&TokenTree>) -> bool {
    matches!(t, Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Brace)
}

struct Cursor<'a> {
    toks: &'a [TokenTree],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(toks: &'a [TokenTree]) -> Self {
        Cursor { toks, pos: 0 }
    }

    fn peek(&self) -> Option<&'a TokenTree> {
        self.toks.get(self.pos)
    }

    fn peek_at(&self, n: usize) -> Option<&'a TokenTree> {
        self.toks.get(self.pos + n)
    }

    fn next(&mut self) -> Option<&'a TokenTree> {
        let t = self.toks.get(self.pos);
        self.pos += 1;
        t
    }

    fn done(&self) -> bool {
        self.pos >= self.toks.len()
    }

    fn span(&self) -> Span {
        self.peek().or(self.toks.last()).map(|t| t.span()).unwrap_or_else(Span::call_site)
    }

    fn until_brace(&mut self) -> Vec<TokenTree> {
        let mut out = Vec::new();
        while let Some(t) = self.peek() {
            if is_brace(Some(t)) {
                break;
            }
            out.push(t.clone());
            self.pos += 1;
        }
        out
    }

    fn until_punct(&mut self, c: char) -> Vec<TokenTree> {
        let mut out = Vec::new();
        while let Some(t) = self.peek() {
            if is_punct(Some(t), c) {
                self.pos += 1;
                break;
            }
            out.push(t.clone());
            self.pos += 1;
        }
        out
    }

    fn brace(&mut self, what: &str) -> Result<&'a Group> {
        match self.next() {
            Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Brace => Ok(g),
            other => Err((other.map(|t| t.span()).unwrap_or_else(Span::call_site), format!("vise: expected `{{` after {what}"))),
        }
    }
}

fn compile_vise(tokens: &[TokenTree]) -> Result<TokenStream> {
    let arrow = (0..tokens.len().saturating_sub(1))
        .find(|&i| is_punct(tokens.get(i), '=') && is_punct(tokens.get(i + 1), '>'))
        .ok_or((Span::call_site(), "vise: expected `canvas => ...`".to_string()))?;
    let canvas = match &tokens[..arrow] {
        [TokenTree::Ident(id)] => id.clone(),
        other => {
            let span = other.first().map(|t| t.span()).unwrap_or_else(Span::call_site);
            return Err((span, "vise: the render target before `=>` must be a `&mut Canvas` variable".into()));
        }
    };
    let body = items(&mut Cursor::new(&tokens[arrow + 2..]), &canvas)?;
    Ok(TokenStream::from(group(Delimiter::Brace, body)))
}

fn items(c: &mut Cursor, canvas: &Ident) -> Result<TokenStream> {
    let mut out = TokenStream::new();
    while !c.done() {
        out.extend(item(c, canvas)?);
    }
    Ok(out)
}

fn item(c: &mut Cursor, canvas: &Ident) -> Result<TokenStream> {
    let t = c.peek().expect("item called at end");
    if is_punct(Some(t), ';') {
        c.next();
        return Ok(TokenStream::new());
    }
    if is_brace(Some(t)) {
        c.next();
        return Ok(TokenStream::from(t.clone()));
    }
    if is_ident(Some(t), "if") {
        return if_item(c, canvas);
    }
    if is_ident(Some(t), "for") {
        c.next();
        let head = c.until_brace();
        let body = c.brace("for")?;
        let mut out = code("for");
        out.extend(head);
        out.extend([group(Delimiter::Brace, items(&mut Cursor::new(&collect(body)), canvas)?)]);
        return Ok(out);
    }
    if is_ident(Some(t), "let") {
        let mut out: TokenStream = c.until_punct(';').into_iter().collect();
        out.extend(code(";"));
        return Ok(out);
    }
    node(c, canvas)
}

fn collect(g: &Group) -> Vec<TokenTree> {
    g.stream().into_iter().collect()
}

fn if_item(c: &mut Cursor, canvas: &Ident) -> Result<TokenStream> {
    c.next();
    let cond = c.until_brace();
    let body = c.brace("if condition")?;
    let mut out = code("if");
    out.extend(cond);
    out.extend([group(Delimiter::Brace, items(&mut Cursor::new(&collect(body)), canvas)?)]);
    if is_ident(c.peek(), "else") {
        c.next();
        out.extend(code("else"));
        if is_ident(c.peek(), "if") {
            out.extend(if_item(c, canvas)?);
        } else {
            let alt = c.brace("else")?;
            out.extend([group(Delimiter::Brace, items(&mut Cursor::new(&collect(alt)), canvas)?)]);
        }
    }
    Ok(out)
}

fn node_path(c: &mut Cursor) -> Result<TokenStream> {
    let mut path = Vec::new();
    loop {
        match c.next() {
            Some(TokenTree::Ident(id)) => path.push(TokenTree::Ident(id.clone())),
            other => {
                let span = other.map(|t| t.span()).unwrap_or_else(|| c.span());
                return Err((span, "vise: expected a node name such as `rect`, `text` or `glass`".into()));
            }
        }
        if is_punct(c.peek(), ':') && is_punct(c.peek_at(1), ':') {
            path.push(c.next().unwrap().clone());
            path.push(c.next().unwrap().clone());
        } else {
            break;
        }
    }
    let mut out = TokenStream::new();
    if path.len() == 1 {
        out.extend(code("::vise::dsl::"));
    }
    out.extend(path);
    Ok(out)
}

fn is_prop(c: &Cursor) -> bool {
    matches!(c.peek(), Some(TokenTree::Ident(_)))
        && matches!(c.peek_at(1), Some(TokenTree::Punct(p)) if p.as_char() == ':' && p.spacing() == Spacing::Alone)
}

fn node(c: &mut Cursor, canvas: &Ident) -> Result<TokenStream> {
    let mut builder = node_path(c)?;
    match c.peek() {
        Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Parenthesis => {
            c.next();
            builder.extend([group(Delimiter::Parenthesis, args(&collect(g))?)]);
        }
        _ => builder.extend([group(Delimiter::Parenthesis, TokenStream::new())]),
    }

    let mut children = TokenStream::new();
    let mut has_children = false;
    if is_brace(c.peek()) {
        let body = collect(c.brace("node")?);
        let mut bc = Cursor::new(&body);
        while !bc.done() {
            if is_prop(&bc) {
                let name = bc.next().unwrap().clone();
                bc.next();
                let value = bc.until_punct(';');
                if value.is_empty() {
                    return Err((name.span(), format!("vise: property `{name}` has no value")));
                }
                builder.extend(code("."));
                builder.extend([name]);
                builder.extend([group(Delimiter::Parenthesis, args(&value)?)]);
            } else {
                has_children = true;
                children.extend(item(&mut bc, canvas)?);
            }
        }
    } else if is_punct(c.peek(), ';') {
        c.next();
    }

    let canvas_tt = TokenTree::Ident(canvas.clone());
    let mut out = TokenStream::new();
    if has_children {
        out.extend(code("::vise::dsl::Scope::scope"));
        let mut call = builder;
        call.extend(code(", &mut *"));
        call.extend([canvas_tt.clone()]);
        call.extend(code(", |"));
        call.extend([canvas_tt]);
        call.extend(code(": &mut ::vise::Canvas|"));
        call.extend([group(Delimiter::Brace, children)]);
        out.extend([group(Delimiter::Parenthesis, call)]);
    } else {
        out.extend(code("::vise::dsl::Node::draw"));
        let mut call = builder;
        call.extend(code(", &mut *"));
        call.extend([canvas_tt]);
        out.extend([group(Delimiter::Parenthesis, call)]);
    }
    out.extend(code(";"));
    Ok(TokenStream::from(group(Delimiter::Brace, out)))
}

fn args(tokens: &[TokenTree]) -> Result<TokenStream> {
    let mut out = TokenStream::new();
    for (i, arg) in tokens.split(|t| is_punct(Some(t), ',')).enumerate() {
        if i > 0 {
            out.extend([TokenTree::Punct(Punct::new(',', Spacing::Alone))]);
        }
        out.extend(value(arg)?);
    }
    Ok(out)
}

fn value(arg: &[TokenTree]) -> Result<TokenStream> {
    if let [TokenTree::Punct(p), rest @ ..] = arg
        && p.as_char() == '#' && !rest.is_empty() {
            return color(p.span(), rest);
        }
    if let [TokenTree::Literal(lit)] = arg {
        let text = lit.to_string();
        if let Some(hex) = text.strip_prefix("\"#").and_then(|t| t.strip_suffix('"')) {
            return raw_color(lit.span(), hex);
        }
    }
    if let [TokenTree::Ident(id)] = arg {
        let name = id.to_string();
        if KEYWORDS.contains(&name.as_str()) {
            let mut out = code("::vise::dsl::kw::");
            out.extend([TokenTree::Ident(id.clone())]);
            return Ok(out);
        }
    }
    if let [head @ .., TokenTree::Literal(lit), TokenTree::Punct(p)] = arg
        && p.as_char() == '%' {
            let mut inner: TokenStream = head.iter().cloned().collect();
            inner.extend([TokenTree::Literal(unit(lit).unwrap_or_else(|| lit.clone()))]);
            let mut out = code("::vise::pct");
            out.extend([group(Delimiter::Parenthesis, inner)]);
            return Ok(out);
        }
    Ok(arg
        .iter()
        .map(|t| match t {
            TokenTree::Literal(lit) => TokenTree::Literal(unit(lit).unwrap_or_else(|| lit.clone())),
            other => other.clone(),
        })
        .collect())
}

fn unit(lit: &Literal) -> Option<Literal> {
    let s = lit.to_string();
    let num = s.strip_suffix("px")?;
    if num.is_empty() || !num.chars().all(|ch| ch.is_ascii_digit() || ch == '_') {
        return None;
    }
    let mut out: Literal = num.parse().ok()?;
    out.set_span(lit.span());
    Some(out)
}

fn color(span: Span, rest: &[TokenTree]) -> Result<TokenStream> {
    let text: String = rest.iter().map(|t| t.to_string()).collect();
    raw_color(span, &text)
}

fn raw_color(span: Span, text: &str) -> Result<TokenStream> {
    let hex: String = match text.len() {
        3 => text.chars().flat_map(|ch| [ch, ch]).collect(),
        6 | 8 => text.to_string(),
        _ => String::new(),
    };
    let parsed = if hex.is_empty() { None } else { u32::from_str_radix(&hex, 16).ok() };
    let Some(v) = parsed else {
        return Err((span, format!("vise: `#{text}` is not a color, use #rgb, #rrggbb or #rrggbbaa")));
    };
    let argb = if hex.len() == 8 { v.rotate_right(8) } else { 0xFF00_0000 | v };
    Ok(code(&format!("::vise::Color(0x{argb:08X}u32)")))
}

fn compile_palette(tokens: &[TokenTree]) -> Result<TokenStream> {
    let mut c = Cursor::new(tokens);
    let mut out = TokenStream::new();
    while !c.done() {
        let mut head = Vec::new();
        while !c.done() && !(is_punct(c.peek(), ':') && !is_punct(c.peek_at(1), ':')) {
            head.push(c.next().unwrap().clone());
        }
        let Some(TokenTree::Ident(name)) = head.pop() else {
            return Err((c.span(), "vise: expected `NAME: Type { field: value; ... }`".into()));
        };
        c.next();
        let ty: TokenStream = c.until_brace().into_iter().collect();
        let body = collect(c.brace("palette type")?);
        let mut fields = TokenStream::new();
        let mut bc = Cursor::new(&body);
        while !bc.done() {
            if !is_prop(&bc) {
                return Err((bc.span(), "vise: expected `field: value;`".into()));
            }
            let field = bc.next().unwrap().clone();
            bc.next();
            let v = bc.until_punct(';');
            fields.extend([field]);
            fields.extend(code(":"));
            fields.extend(value(&v)?);
            fields.extend(code(","));
        }
        out.extend(head);
        out.extend(code("const"));
        out.extend([TokenTree::Ident(name)]);
        out.extend(code(":"));
        out.extend(ty.clone());
        out.extend(code("="));
        out.extend(ty);
        out.extend([group(Delimiter::Brace, fields)]);
        out.extend(code(";"));
        if is_punct(c.peek(), ';') {
            c.next();
        }
    }
    Ok(out)
}
