use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;

use crate::parse::{BinOp, Block, Expr, Field, FuncDef, Stat, UnOp};
use crate::value::{TableRef, Value, fmt_num};

const MAX_DEPTH: usize = 160;
const MAX_STEPS: u64 = 20_000_000;

pub struct Closure {
    pub def: Rc<FuncDef>,
    pub env: Rc<Scope>,
}

pub struct Scope {
    vars: RefCell<Vec<(String, Rc<RefCell<Value>>)>>,
    varargs: Option<Vec<Value>>,
    parent: Option<Rc<Scope>>,
}

impl Scope {
    fn child(parent: &Rc<Scope>) -> Rc<Scope> {
        Rc::new(Scope { vars: RefCell::new(Vec::new()), varargs: None, parent: Some(parent.clone()) })
    }

    fn declare(&self, name: &str, v: Value) {
        self.vars.borrow_mut().push((String::from(name), Rc::new(RefCell::new(v))));
    }

    fn lookup(&self, name: &str) -> Option<Rc<RefCell<Value>>> {
        if let Some((_, cell)) = self.vars.borrow().iter().rev().find(|(n, _)| n == name) {
            return Some(cell.clone());
        }
        self.parent.as_ref().and_then(|p| p.lookup(name))
    }

    fn varargs(&self) -> Vec<Value> {
        match &self.varargs {
            Some(v) => v.clone(),
            None => self.parent.as_ref().map(|p| p.varargs()).unwrap_or_default(),
        }
    }
}

enum Flow {
    Normal,
    Break,
    Return(Vec<Value>),
}

pub struct Lua {
    pub globals: TableRef,
    pub output: Vec<String>,
    line: u32,
    depth: usize,
    steps: u64,
}

type R<T> = Result<T, String>;

impl Default for Lua {
    fn default() -> Self {
        Self::new()
    }
}

impl Lua {
    pub fn new() -> Self {
        let mut lua = Lua { globals: TableRef::new(), output: Vec::new(), line: 0, depth: 0, steps: 0 };
        crate::stdlib::install(&mut lua);
        lua
    }

    pub fn exec(&mut self, src: &str) -> R<Vec<Value>> {
        let toks = crate::lex::lex(src)?;
        let block = crate::parse::Parser::new(toks).chunk()?;
        let root = Rc::new(Scope { vars: RefCell::new(Vec::new()), varargs: Some(Vec::new()), parent: None });
        self.steps = 0;
        match self.block(&block, &root).map_err(|e| self.located(e))? {
            Flow::Return(v) => Ok(v),
            _ => Ok(Vec::new()),
        }
    }

    pub fn eval(&mut self, src: &str) -> R<Vec<Value>> {
        let as_expr = format!("return {src}");
        if crate::lex::lex(&as_expr).and_then(|t| crate::parse::Parser::new(t).chunk()).is_ok() {
            return self.exec(&as_expr);
        }
        self.exec(src)
    }

    fn located(&self, e: String) -> String {
        if e.starts_with("line ") { e } else { format!("line {}: {}", self.line, e) }
    }

    pub fn global(&self, name: &str) -> Value {
        self.globals.get_str(name)
    }

    pub fn set_global(&mut self, name: &str, v: Value) {
        self.globals.set_str(name, v);
    }

    pub fn register(&mut self, name: &str, f: impl Fn(&mut Lua, Vec<Value>) -> R<Vec<Value>> + 'static) {
        self.set_global(name, Value::Native(Rc::new(f)));
    }

    fn block(&mut self, b: &Block, parent: &Rc<Scope>) -> R<Flow> {
        let scope = Scope::child(parent);
        for (s, line) in &b.stats {
            self.line = *line;
            self.steps += 1;
            if self.steps > MAX_STEPS {
                return Err(String::from("script is taking too long"));
            }
            match self.stat(s, &scope)? {
                Flow::Normal => {}
                other => return Ok(other),
            }
        }
        Ok(Flow::Normal)
    }

    fn assign(&mut self, target: &Expr, v: Value, scope: &Rc<Scope>) -> R<()> {
        match target {
            Expr::Name(n) => {
                match scope.lookup(n) {
                    Some(cell) => *cell.borrow_mut() = v,
                    None => self.globals.set_str(n, v),
                }
                Ok(())
            }
            Expr::Index(obj, key) => {
                let o = self.expr(obj, scope)?;
                let k = self.expr(key, scope)?;
                match o {
                    Value::Table(t) => t.set(k, v),
                    other => Err(format!("attempt to index a {} value", other.type_name())),
                }
            }
            _ => Err(String::from("cannot assign")),
        }
    }

    fn stat(&mut self, s: &Stat, scope: &Rc<Scope>) -> R<Flow> {
        match s {
            Stat::Local(names, exprs) => {
                let vals = self.exprlist(exprs, scope)?;
                for (i, n) in names.iter().enumerate() {
                    scope.declare(n, vals.get(i).cloned().unwrap_or_default());
                }
            }
            Stat::LocalFunc(name, def) => {
                scope.declare(name, Value::Nil);
                let f = Value::Func(Rc::new(Closure { def: def.clone(), env: scope.clone() }));
                *scope.lookup(name).expect("declared").borrow_mut() = f;
            }
            Stat::Assign(targets, exprs) => {
                let vals = self.exprlist(exprs, scope)?;
                for (i, t) in targets.iter().enumerate() {
                    self.assign(t, vals.get(i).cloned().unwrap_or_default(), scope)?;
                }
            }
            Stat::Call(e) => {
                self.multi(e, scope)?;
            }
            Stat::If(arms, other) => {
                for (cond, body) in arms {
                    if self.expr(cond, scope)?.truthy() {
                        return self.block(body, scope);
                    }
                }
                if let Some(b) = other {
                    return self.block(b, scope);
                }
            }
            Stat::While(cond, body) => {
                while self.expr(cond, scope)?.truthy() {
                    match self.block(body, scope)? {
                        Flow::Break => break,
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                        Flow::Normal => {}
                    }
                }
            }
            Stat::Repeat(body, cond) => loop {
                match self.block(body, scope)? {
                    Flow::Break => break,
                    Flow::Return(v) => return Ok(Flow::Return(v)),
                    Flow::Normal => {}
                }
                if self.expr(cond, scope)?.truthy() {
                    break;
                }
            },
            Stat::Do(b) => return self.block(b, scope),
            Stat::NumFor(name, start, stop, step, body) => {
                let num = |v: Value, what: &str| v.as_num().ok_or_else(|| format!("'for' {what} must be a number"));
                let mut i = num(self.expr(start, scope)?, "initial value")?;
                let stop = num(self.expr(stop, scope)?, "limit")?;
                let step = match step {
                    Some(e) => num(self.expr(e, scope)?, "step")?,
                    None => 1.0,
                };
                if step == 0.0 {
                    return Err(String::from("'for' step is zero"));
                }
                while (step > 0.0 && i <= stop) || (step < 0.0 && i >= stop) {
                    let iter = Scope::child(scope);
                    iter.declare(name, Value::Num(i));
                    match self.block(body, &iter)? {
                        Flow::Break => break,
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                        Flow::Normal => {}
                    }
                    i += step;
                }
            }
            Stat::GenFor(names, exprs, body) => {
                let init = self.exprlist(exprs, scope)?;
                let f = init.first().cloned().unwrap_or_default();
                let state = init.get(1).cloned().unwrap_or_default();
                let mut control = init.get(2).cloned().unwrap_or_default();
                loop {
                    let vals = self.call(&f, vec![state.clone(), control.clone()])?;
                    let first = vals.first().cloned().unwrap_or_default();
                    if first.is_nil() {
                        break;
                    }
                    control = first;
                    let iter = Scope::child(scope);
                    for (i, n) in names.iter().enumerate() {
                        iter.declare(n, vals.get(i).cloned().unwrap_or_default());
                    }
                    match self.block(body, &iter)? {
                        Flow::Break => break,
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                        Flow::Normal => {}
                    }
                }
            }
            Stat::Return(exprs) => return Ok(Flow::Return(self.exprlist(exprs, scope)?)),
            Stat::Break => return Ok(Flow::Break),
        }
        Ok(Flow::Normal)
    }

    fn exprlist(&mut self, exprs: &[Expr], scope: &Rc<Scope>) -> R<Vec<Value>> {
        let mut out = Vec::with_capacity(exprs.len());
        for (i, e) in exprs.iter().enumerate() {
            if i + 1 == exprs.len() {
                out.extend(self.multi(e, scope)?);
            } else {
                out.push(self.expr(e, scope)?);
            }
        }
        Ok(out)
    }

    fn multi(&mut self, e: &Expr, scope: &Rc<Scope>) -> R<Vec<Value>> {
        match e {
            Expr::Call(f, args) => {
                let fv = self.expr(f, scope)?;
                let a = self.exprlist(args, scope)?;
                self.call(&fv, a).map_err(|err| self.named(err, f))
            }
            Expr::Method(obj, name, args) => {
                let o = self.expr(obj, scope)?;
                let f = self.index(&o, &Value::Str(name.clone()))?;
                let mut a = vec![o];
                a.extend(self.exprlist(args, scope)?);
                self.call(&f, a)
            }
            Expr::Vararg => Ok(scope.varargs()),
            other => Ok(vec![self.expr(other, scope)?]),
        }
    }

    fn named(&self, err: String, f: &Expr) -> String {
        match (err.as_str(), f) {
            ("attempt to call a nil value", Expr::Name(n)) => format!("attempt to call a nil value (global '{n}')"),
            _ => err,
        }
    }

    pub fn index(&self, o: &Value, k: &Value) -> R<Value> {
        match o {
            Value::Table(t) => Ok(t.get(k)),
            Value::Str(_) => Ok(self.globals.get_str("string").as_table().map(|t| t.get(k)).unwrap_or_default()),
            other => Err(format!("attempt to index a {} value", other.type_name())),
        }
    }

    pub fn call(&mut self, f: &Value, args: Vec<Value>) -> R<Vec<Value>> {
        if self.depth >= MAX_DEPTH {
            return Err(String::from("stack overflow"));
        }
        self.depth += 1;
        let r = match f {
            Value::Native(n) => {
                let n = n.clone();
                n(self, args)
            }
            Value::Func(c) => {
                let scope = Rc::new(Scope {
                    vars: RefCell::new(Vec::new()),
                    varargs: Some(if c.def.vararg { args.iter().skip(c.def.params.len()).cloned().collect() } else { Vec::new() }),
                    parent: Some(c.env.clone()),
                });
                for (i, p) in c.def.params.iter().enumerate() {
                    scope.declare(p, args.get(i).cloned().unwrap_or_default());
                }
                let saved = self.line;
                let r = self.block(&c.def.body, &scope).map(|flow| match flow {
                    Flow::Return(v) => v,
                    _ => Vec::new(),
                });
                if r.is_ok() {
                    self.line = saved;
                }
                r
            }
            other => Err(format!("attempt to call a {} value", other.type_name())),
        };
        self.depth -= 1;
        r
    }

    fn expr(&mut self, e: &Expr, scope: &Rc<Scope>) -> R<Value> {
        Ok(match e {
            Expr::Nil => Value::Nil,
            Expr::True => Value::Bool(true),
            Expr::False => Value::Bool(false),
            Expr::Num(n) => Value::Num(*n),
            Expr::Str(s) => Value::Str(s.clone()),
            Expr::Vararg => scope.varargs().into_iter().next().unwrap_or_default(),
            Expr::Func(def) => Value::Func(Rc::new(Closure { def: def.clone(), env: scope.clone() })),
            Expr::Name(n) => match scope.lookup(n) {
                Some(cell) => cell.borrow().clone(),
                None => self.globals.get_str(n),
            },
            Expr::Index(obj, key) => {
                let o = self.expr(obj, scope)?;
                let k = self.expr(key, scope)?;
                self.index(&o, &k)?
            }
            Expr::Call(..) | Expr::Method(..) => self.multi(e, scope)?.into_iter().next().unwrap_or_default(),
            Expr::Table(fields) => {
                let t = TableRef::new();
                let mut n = 1.0;
                for (i, f) in fields.iter().enumerate() {
                    match f {
                        Field::Named(k, v) => {
                            let k = self.expr(k, scope)?;
                            let v = self.expr(v, scope)?;
                            t.set(k, v)?;
                        }
                        Field::Pos(v) if i + 1 == fields.len() => {
                            for v in self.multi(v, scope)? {
                                t.set(Value::Num(n), v)?;
                                n += 1.0;
                            }
                        }
                        Field::Pos(v) => {
                            let v = self.expr(v, scope)?;
                            t.set(Value::Num(n), v)?;
                            n += 1.0;
                        }
                    }
                }
                Value::Table(t)
            }
            Expr::Un(op, a) => {
                let v = self.expr(a, scope)?;
                match op {
                    UnOp::Not => Value::Bool(!v.truthy()),
                    UnOp::Neg => Value::Num(-v.as_num().ok_or_else(|| arith_err(&v))?),
                    UnOp::Len => match &v {
                        Value::Str(s) => Value::Num(s.len() as f64),
                        Value::Table(t) => Value::Num(t.len() as f64),
                        other => return Err(format!("attempt to get length of a {} value", other.type_name())),
                    },
                }
            }
            Expr::Bin(BinOp::And, a, b) => {
                let l = self.expr(a, scope)?;
                if l.truthy() { self.expr(b, scope)? } else { l }
            }
            Expr::Bin(BinOp::Or, a, b) => {
                let l = self.expr(a, scope)?;
                if l.truthy() { l } else { self.expr(b, scope)? }
            }
            Expr::Bin(op, a, b) => {
                let l = self.expr(a, scope)?;
                let r = self.expr(b, scope)?;
                binary(*op, &l, &r)?
            }
        })
    }
}

fn arith_err(v: &Value) -> String {
    format!("attempt to perform arithmetic on a {} value", v.type_name())
}

fn binary(op: BinOp, l: &Value, r: &Value) -> R<Value> {
    let nums = || -> R<(f64, f64)> {
        let a = l.as_num().ok_or_else(|| arith_err(l))?;
        let b = r.as_num().ok_or_else(|| arith_err(r))?;
        Ok((a, b))
    };
    let cmp = |less: bool, eq: bool, greater: bool| -> R<Value> {
        let ord = match (l, r) {
            (Value::Num(a), Value::Num(b)) => a.partial_cmp(b),
            (Value::Str(a), Value::Str(b)) => Some(a.cmp(b)),
            _ => return Err(format!("attempt to compare {} with {}", l.type_name(), r.type_name())),
        };
        Ok(Value::Bool(match ord {
            Some(core::cmp::Ordering::Less) => less,
            Some(core::cmp::Ordering::Equal) => eq,
            Some(core::cmp::Ordering::Greater) => greater,
            None => false,
        }))
    };
    Ok(match op {
        BinOp::Add => nums().map(|(a, b)| Value::Num(a + b))?,
        BinOp::Sub => nums().map(|(a, b)| Value::Num(a - b))?,
        BinOp::Mul => nums().map(|(a, b)| Value::Num(a * b))?,
        BinOp::Div => nums().map(|(a, b)| Value::Num(a / b))?,
        BinOp::IDiv => nums().map(|(a, b)| Value::Num(libm::floor(a / b)))?,
        BinOp::Mod => nums().map(|(a, b)| Value::Num(a - libm::floor(a / b) * b))?,
        BinOp::Pow => nums().map(|(a, b)| Value::Num(libm::pow(a, b)))?,
        BinOp::Concat => {
            let piece = |v: &Value| -> R<String> {
                match v {
                    Value::Str(s) => Ok(String::from(&**s)),
                    Value::Num(n) => Ok(fmt_num(*n)),
                    other => Err(format!("attempt to concatenate a {} value", other.type_name())),
                }
            };
            Value::Str(format!("{}{}", piece(l)?, piece(r)?).as_str().into())
        }
        BinOp::Eq => Value::Bool(l.raw_eq(r)),
        BinOp::Ne => Value::Bool(!l.raw_eq(r)),
        BinOp::Lt => cmp(true, false, false)?,
        BinOp::Le => cmp(true, true, false)?,
        BinOp::Gt => cmp(false, false, true)?,
        BinOp::Ge => cmp(false, true, true)?,
        BinOp::And | BinOp::Or => unreachable!(),
    })
}
