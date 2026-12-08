use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

use crate::lex::{Tok, Token};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    IDiv,
    Mod,
    Pow,
    Concat,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UnOp {
    Neg,
    Not,
    Len,
}

#[derive(Debug)]
pub enum Expr {
    Nil,
    True,
    False,
    Num(f64),
    Str(Rc<str>),
    Vararg,
    Func(Rc<FuncDef>),
    Table(Vec<Field>),
    Name(String),
    Index(Box<Expr>, Box<Expr>),
    Call(Box<Expr>, Vec<Expr>),
    Method(Box<Expr>, Rc<str>, Vec<Expr>),
    Bin(BinOp, Box<Expr>, Box<Expr>),
    Un(UnOp, Box<Expr>),
}

#[derive(Debug)]
pub enum Field {
    Pos(Expr),
    Named(Expr, Expr),
}

#[derive(Debug)]
pub struct FuncDef {
    pub params: Vec<String>,
    pub vararg: bool,
    pub body: Block,
}

#[derive(Debug)]
pub enum Stat {
    Local(Vec<String>, Vec<Expr>),
    Assign(Vec<Expr>, Vec<Expr>),
    Call(Expr),
    If(Vec<(Expr, Block)>, Option<Block>),
    While(Expr, Block),
    Repeat(Block, Expr),
    NumFor(String, Expr, Expr, Option<Expr>, Block),
    GenFor(Vec<String>, Vec<Expr>, Block),
    Do(Block),
    Return(Vec<Expr>),
    Break,
    LocalFunc(String, Rc<FuncDef>),
}

#[derive(Debug, Default)]
pub struct Block {
    pub stats: Vec<(Stat, u32)>,
}

pub struct Parser {
    toks: Vec<Token>,
    pos: usize,
}

type PResult<T> = Result<T, String>;

impl Parser {
    pub fn new(toks: Vec<Token>) -> Self {
        Parser { toks, pos: 0 }
    }

    fn peek(&self) -> &Tok {
        &self.toks[self.pos].tok
    }

    fn line(&self) -> u32 {
        self.toks[self.pos].line
    }

    fn advance(&mut self) -> Tok {
        let t = self.toks[self.pos].tok.clone();
        if self.pos + 1 < self.toks.len() {
            self.pos += 1;
        }
        t
    }

    fn is_sym(&self, s: &str) -> bool {
        matches!(self.peek(), Tok::Sym(x) if *x == s)
    }

    fn is_kw(&self, s: &str) -> bool {
        matches!(self.peek(), Tok::Name(x) if x == s)
    }

    fn accept_sym(&mut self, s: &str) -> bool {
        let ok = self.is_sym(s);
        if ok {
            self.advance();
        }
        ok
    }

    fn accept_kw(&mut self, s: &str) -> bool {
        let ok = self.is_kw(s);
        if ok {
            self.advance();
        }
        ok
    }

    fn err<T>(&self, what: &str) -> PResult<T> {
        Err(alloc::format!("line {}: {} near {:?}", self.line(), what, self.peek()))
    }

    fn expect_sym(&mut self, s: &str) -> PResult<()> {
        if self.accept_sym(s) { Ok(()) } else { self.err(&alloc::format!("'{s}' expected")) }
    }

    fn expect_kw(&mut self, s: &str) -> PResult<()> {
        if self.accept_kw(s) { Ok(()) } else { self.err(&alloc::format!("'{s}' expected")) }
    }

    fn name(&mut self) -> PResult<String> {
        match self.peek().clone() {
            Tok::Name(n) if !is_keyword(&n) => {
                self.advance();
                Ok(n)
            }
            _ => self.err("name expected"),
        }
    }

    pub fn chunk(&mut self) -> PResult<Block> {
        let b = self.block()?;
        if *self.peek() != Tok::Eof {
            return self.err("unexpected token");
        }
        Ok(b)
    }

    fn block_end(&self) -> bool {
        matches!(self.peek(), Tok::Eof)
            || ["end", "else", "elseif", "until"].iter().any(|k| self.is_kw(k))
    }

    fn block(&mut self) -> PResult<Block> {
        let mut b = Block::default();
        while !self.block_end() {
            if self.accept_sym(";") {
                continue;
            }
            let line = self.line();
            let s = self.statement()?;
            let is_return = matches!(s, Stat::Return(_));
            b.stats.push((s, line));
            if is_return {
                self.accept_sym(";");
                break;
            }
        }
        Ok(b)
    }

    fn statement(&mut self) -> PResult<Stat> {
        if self.accept_kw("local") {
            if self.accept_kw("function") {
                let n = self.name()?;
                return Ok(Stat::LocalFunc(n, self.funcbody()?));
            }
            let mut names = alloc::vec![self.name()?];
            while self.accept_sym(",") {
                names.push(self.name()?);
            }
            let exprs = if self.accept_sym("=") { self.exprlist()? } else { Vec::new() };
            return Ok(Stat::Local(names, exprs));
        }
        if self.accept_kw("if") {
            let mut arms = Vec::new();
            let cond = self.expr()?;
            self.expect_kw("then")?;
            arms.push((cond, self.block()?));
            let mut other = None;
            loop {
                if self.accept_kw("elseif") {
                    let c = self.expr()?;
                    self.expect_kw("then")?;
                    arms.push((c, self.block()?));
                } else if self.accept_kw("else") {
                    other = Some(self.block()?);
                    self.expect_kw("end")?;
                    break;
                } else {
                    self.expect_kw("end")?;
                    break;
                }
            }
            return Ok(Stat::If(arms, other));
        }
        if self.accept_kw("while") {
            let c = self.expr()?;
            self.expect_kw("do")?;
            let b = self.block()?;
            self.expect_kw("end")?;
            return Ok(Stat::While(c, b));
        }
        if self.accept_kw("repeat") {
            let b = self.block()?;
            self.expect_kw("until")?;
            return Ok(Stat::Repeat(b, self.expr()?));
        }
        if self.accept_kw("do") {
            let b = self.block()?;
            self.expect_kw("end")?;
            return Ok(Stat::Do(b));
        }
        if self.accept_kw("for") {
            let first = self.name()?;
            if self.accept_sym("=") {
                let start = self.expr()?;
                self.expect_sym(",")?;
                let stop = self.expr()?;
                let step = if self.accept_sym(",") { Some(self.expr()?) } else { None };
                self.expect_kw("do")?;
                let b = self.block()?;
                self.expect_kw("end")?;
                return Ok(Stat::NumFor(first, start, stop, step, b));
            }
            let mut names = alloc::vec![first];
            while self.accept_sym(",") {
                names.push(self.name()?);
            }
            self.expect_kw("in")?;
            let exprs = self.exprlist()?;
            self.expect_kw("do")?;
            let b = self.block()?;
            self.expect_kw("end")?;
            return Ok(Stat::GenFor(names, exprs, b));
        }
        if self.accept_kw("function") {
            let mut target = Expr::Name(self.name()?);
            let mut method = false;
            while self.is_sym(".") || self.is_sym(":") {
                method = self.is_sym(":");
                self.advance();
                let key = self.name()?;
                target = Expr::Index(Box::new(target), Box::new(Expr::Str(key.as_str().into())));
                if method {
                    break;
                }
            }
            let mut f = self.funcbody()?;
            if method {
                let def = Rc::get_mut(&mut f).expect("fresh function");
                def.params.insert(0, String::from("self"));
            }
            return Ok(Stat::Assign(alloc::vec![target], alloc::vec![Expr::Func(f)]));
        }
        if self.accept_kw("return") {
            let exprs = if self.block_end() || self.is_sym(";") { Vec::new() } else { self.exprlist()? };
            return Ok(Stat::Return(exprs));
        }
        if self.accept_kw("break") {
            return Ok(Stat::Break);
        }
        let e = self.suffixed()?;
        if self.is_sym("=") || self.is_sym(",") {
            let mut targets = alloc::vec![e];
            while self.accept_sym(",") {
                targets.push(self.suffixed()?);
            }
            self.expect_sym("=")?;
            for t in &targets {
                if !matches!(t, Expr::Name(_) | Expr::Index(..)) {
                    return self.err("cannot assign to this expression");
                }
            }
            return Ok(Stat::Assign(targets, self.exprlist()?));
        }
        if !matches!(e, Expr::Call(..) | Expr::Method(..)) {
            return self.err("syntax error");
        }
        Ok(Stat::Call(e))
    }

    fn funcbody(&mut self) -> PResult<Rc<FuncDef>> {
        self.expect_sym("(")?;
        let mut params = Vec::new();
        let mut vararg = false;
        if !self.is_sym(")") {
            loop {
                if self.accept_sym("...") {
                    vararg = true;
                    break;
                }
                params.push(self.name()?);
                if !self.accept_sym(",") {
                    break;
                }
            }
        }
        self.expect_sym(")")?;
        let body = self.block()?;
        self.expect_kw("end")?;
        Ok(Rc::new(FuncDef { params, vararg, body }))
    }

    fn exprlist(&mut self) -> PResult<Vec<Expr>> {
        let mut v = alloc::vec![self.expr()?];
        while self.accept_sym(",") {
            v.push(self.expr()?);
        }
        Ok(v)
    }

    pub fn expr(&mut self) -> PResult<Expr> {
        self.binary(0)
    }

    fn binop(&self) -> Option<(BinOp, u8, u8)> {
        let op = match self.peek() {
            Tok::Name(n) if n == "or" => (BinOp::Or, 1, 1),
            Tok::Name(n) if n == "and" => (BinOp::And, 2, 2),
            Tok::Sym(s) => match *s {
                "<" => (BinOp::Lt, 3, 3),
                ">" => (BinOp::Gt, 3, 3),
                "<=" => (BinOp::Le, 3, 3),
                ">=" => (BinOp::Ge, 3, 3),
                "~=" => (BinOp::Ne, 3, 3),
                "==" => (BinOp::Eq, 3, 3),
                ".." => (BinOp::Concat, 9, 8),
                "+" => (BinOp::Add, 10, 10),
                "-" => (BinOp::Sub, 10, 10),
                "*" => (BinOp::Mul, 11, 11),
                "/" => (BinOp::Div, 11, 11),
                "//" => (BinOp::IDiv, 11, 11),
                "%" => (BinOp::Mod, 11, 11),
                "^" => (BinOp::Pow, 14, 13),
                _ => return None,
            },
            _ => return None,
        };
        Some(op)
    }

    fn binary(&mut self, limit: u8) -> PResult<Expr> {
        let mut left = if self.accept_kw("not") {
            Expr::Un(UnOp::Not, Box::new(self.binary(12)?))
        } else if self.accept_sym("-") {
            Expr::Un(UnOp::Neg, Box::new(self.binary(12)?))
        } else if self.accept_sym("#") {
            Expr::Un(UnOp::Len, Box::new(self.binary(12)?))
        } else {
            self.simple()?
        };
        while let Some((op, lp, rp)) = self.binop() {
            if lp <= limit {
                break;
            }
            self.advance();
            let right = self.binary(rp)?;
            left = Expr::Bin(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn simple(&mut self) -> PResult<Expr> {
        match self.peek().clone() {
            Tok::Num(n) => {
                self.advance();
                Ok(Expr::Num(n))
            }
            Tok::Str(s) => {
                self.advance();
                Ok(Expr::Str(s.as_str().into()))
            }
            Tok::Name(n) if n == "nil" => {
                self.advance();
                Ok(Expr::Nil)
            }
            Tok::Name(n) if n == "true" => {
                self.advance();
                Ok(Expr::True)
            }
            Tok::Name(n) if n == "false" => {
                self.advance();
                Ok(Expr::False)
            }
            Tok::Name(n) if n == "function" => {
                self.advance();
                Ok(Expr::Func(self.funcbody()?))
            }
            Tok::Sym("...") => {
                self.advance();
                Ok(Expr::Vararg)
            }
            Tok::Sym("{") => self.table(),
            _ => self.suffixed(),
        }
    }

    fn primary(&mut self) -> PResult<Expr> {
        if self.accept_sym("(") {
            let e = self.expr()?;
            self.expect_sym(")")?;
            return Ok(e);
        }
        Ok(Expr::Name(self.name()?))
    }

    fn suffixed(&mut self) -> PResult<Expr> {
        let mut e = self.primary()?;
        loop {
            if self.accept_sym(".") {
                let k = self.name()?;
                e = Expr::Index(Box::new(e), Box::new(Expr::Str(k.as_str().into())));
            } else if self.accept_sym("[") {
                let k = self.expr()?;
                self.expect_sym("]")?;
                e = Expr::Index(Box::new(e), Box::new(k));
            } else if self.accept_sym(":") {
                let m = self.name()?;
                let args = self.call_args()?;
                e = Expr::Method(Box::new(e), m.as_str().into(), args);
            } else if self.is_sym("(") || self.is_sym("{") || matches!(self.peek(), Tok::Str(_)) {
                let args = self.call_args()?;
                e = Expr::Call(Box::new(e), args);
            } else {
                return Ok(e);
            }
        }
    }

    fn call_args(&mut self) -> PResult<Vec<Expr>> {
        if let Tok::Str(s) = self.peek().clone() {
            self.advance();
            return Ok(alloc::vec![Expr::Str(s.as_str().into())]);
        }
        if self.is_sym("{") {
            return Ok(alloc::vec![self.table()?]);
        }
        self.expect_sym("(")?;
        if self.accept_sym(")") {
            return Ok(Vec::new());
        }
        let args = self.exprlist()?;
        self.expect_sym(")")?;
        Ok(args)
    }

    fn table(&mut self) -> PResult<Expr> {
        self.expect_sym("{")?;
        let mut fields = Vec::new();
        while !self.is_sym("}") {
            if self.accept_sym("[") {
                let k = self.expr()?;
                self.expect_sym("]")?;
                self.expect_sym("=")?;
                fields.push(Field::Named(k, self.expr()?));
            } else if matches!(self.peek(), Tok::Name(n) if !is_keyword(n))
                && matches!(self.toks.get(self.pos + 1).map(|t| &t.tok), Some(Tok::Sym("=")))
            {
                let k = self.name()?;
                self.advance();
                fields.push(Field::Named(Expr::Str(k.as_str().into()), self.expr()?));
            } else {
                fields.push(Field::Pos(self.expr()?));
            }
            if !self.accept_sym(",") && !self.accept_sym(";") {
                break;
            }
        }
        self.expect_sym("}")?;
        Ok(Expr::Table(fields))
    }
}

fn is_keyword(s: &str) -> bool {
    matches!(
        s,
        "and" | "break" | "do" | "else" | "elseif" | "end" | "false" | "for" | "function" | "if" | "in" | "local" | "nil"
            | "not" | "or" | "repeat" | "return" | "then" | "true" | "until" | "while"
    )
}
