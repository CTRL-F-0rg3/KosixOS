use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;
use core::cmp::Ordering;
use core::fmt;

pub type List = Rc<RefCell<Vec<Value>>>;
pub type Dict = Rc<RefCell<Vec<(Value, Value)>>>;

#[derive(Clone, Default)]
pub enum Value {
    #[default]
    None,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(Rc<str>),
    List(List),
    Dict(Dict),
}

impl From<bool> for Value {
    fn from(v: bool) -> Self {
        Value::Bool(v)
    }
}

impl From<i64> for Value {
    fn from(v: i64) -> Self {
        Value::Int(v)
    }
}

impl From<i32> for Value {
    fn from(v: i32) -> Self {
        Value::Int(v as i64)
    }
}

impl From<usize> for Value {
    fn from(v: usize) -> Self {
        Value::Int(v as i64)
    }
}

impl From<u64> for Value {
    fn from(v: u64) -> Self {
        Value::Int(v as i64)
    }
}

impl From<f64> for Value {
    fn from(v: f64) -> Self {
        Value::Float(v)
    }
}

impl From<&str> for Value {
    fn from(v: &str) -> Self {
        Value::Str(Rc::from(v))
    }
}

impl From<String> for Value {
    fn from(v: String) -> Self {
        Value::Str(Rc::from(v.as_str()))
    }
}

impl From<Vec<Value>> for Value {
    fn from(v: Vec<Value>) -> Self {
        Value::list(v)
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_str())
    }
}

impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.repr())
    }
}

fn float_text(v: f64) -> String {
    if v.is_nan() {
        return "nan".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let s = format!("{v}");
    if s.contains('.') || s.contains('e') { s } else { s + ".0" }
}

fn normalize_index(i: i64, len: usize) -> Option<usize> {
    let i = if i < 0 { i + len as i64 } else { i };
    (0..len as i64).contains(&i).then_some(i as usize)
}

fn clamp_bound(v: &Value, len: usize, default: usize) -> usize {
    match v {
        Value::None => default,
        v => {
            let i = v.as_int();
            let i = if i < 0 { i + len as i64 } else { i };
            i.clamp(0, len as i64) as usize
        }
    }
}

fn floor_div(a: i64, b: i64) -> i64 {
    let q = a.wrapping_div(b);
    if (a % b != 0) && ((a < 0) != (b < 0)) { q - 1 } else { q }
}

fn py_mod(a: i64, b: i64) -> i64 {
    let r = a.wrapping_rem(b);
    if r != 0 && ((r < 0) != (b < 0)) { r + b } else { r }
}

impl Value {
    pub fn str(s: &str) -> Value {
        Value::from(s)
    }

    pub fn list(items: Vec<Value>) -> Value {
        Value::List(Rc::new(RefCell::new(items)))
    }

    pub fn dict(items: Vec<(Value, Value)>) -> Value {
        let d = Value::Dict(Rc::new(RefCell::new(Vec::new())));
        for (k, v) in items {
            d.set_index(&k, v);
        }
        d
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Value::None => "NoneType",
            Value::Bool(_) => "bool",
            Value::Int(_) => "int",
            Value::Float(_) => "float",
            Value::Str(_) => "str",
            Value::List(_) => "list",
            Value::Dict(_) => "dict",
        }
    }

    pub fn truthy(&self) -> bool {
        match self {
            Value::None => false,
            Value::Bool(b) => *b,
            Value::Int(i) => *i != 0,
            Value::Float(f) => *f != 0.0,
            Value::Str(s) => !s.is_empty(),
            Value::List(l) => !l.borrow().is_empty(),
            Value::Dict(d) => !d.borrow().is_empty(),
        }
    }

    pub fn is_none(&self) -> bool {
        matches!(self, Value::None)
    }

    pub fn as_int(&self) -> i64 {
        match self {
            Value::Bool(b) => *b as i64,
            Value::Int(i) => *i,
            Value::Float(f) => *f as i64,
            Value::Str(s) => s.trim().parse().unwrap_or(0),
            _ => 0,
        }
    }

    pub fn as_float(&self) -> f64 {
        match self {
            Value::Bool(b) => *b as i64 as f64,
            Value::Int(i) => *i as f64,
            Value::Float(f) => *f,
            Value::Str(s) => s.trim().parse().unwrap_or(0.0),
            _ => 0.0,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    fn is_number(&self) -> bool {
        matches!(self, Value::Bool(_) | Value::Int(_) | Value::Float(_))
    }

    fn is_float(&self) -> bool {
        matches!(self, Value::Float(_))
    }

    pub fn to_str(&self) -> String {
        match self {
            Value::Str(s) => s.to_string(),
            v => v.repr(),
        }
    }

    pub fn repr(&self) -> String {
        match self {
            Value::None => "None".into(),
            Value::Bool(true) => "True".into(),
            Value::Bool(false) => "False".into(),
            Value::Int(i) => i.to_string(),
            Value::Float(f) => float_text(*f),
            Value::Str(s) => format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'")),
            Value::List(l) => {
                let items: Vec<String> = l.borrow().iter().map(Value::repr).collect();
                format!("[{}]", items.join(", "))
            }
            Value::Dict(d) => {
                let items: Vec<String> = d.borrow().iter().map(|(k, v)| format!("{}: {}", k.repr(), v.repr())).collect();
                format!("{{{}}}", items.join(", "))
            }
        }
    }

    pub fn eq(&self, other: &Value) -> bool {
        match (self, other) {
            (Value::None, Value::None) => true,
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::List(a), Value::List(b)) => {
                let (a, b) = (a.borrow(), b.borrow());
                a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| x.eq(y))
            }
            (Value::Dict(a), Value::Dict(b)) => {
                let (a, b) = (a.borrow(), b.borrow());
                a.len() == b.len() && a.iter().all(|(k, v)| b.iter().any(|(k2, v2)| k.eq(k2) && v.eq(v2)))
            }
            (a, b) if a.is_number() && b.is_number() => {
                if a.is_float() || b.is_float() { a.as_float() == b.as_float() } else { a.as_int() == b.as_int() }
            }
            _ => false,
        }
    }

    pub fn ne(&self, other: &Value) -> bool {
        !self.eq(other)
    }

    pub fn compare(&self, other: &Value) -> Option<Ordering> {
        match (self, other) {
            (Value::Str(a), Value::Str(b)) => Some(a.cmp(b)),
            (Value::List(a), Value::List(b)) => {
                let (a, b) = (a.borrow(), b.borrow());
                for (x, y) in a.iter().zip(b.iter()) {
                    match x.compare(y)? {
                        Ordering::Equal => continue,
                        o => return Some(o),
                    }
                }
                Some(a.len().cmp(&b.len()))
            }
            (a, b) if a.is_number() && b.is_number() => {
                if a.is_float() || b.is_float() { a.as_float().partial_cmp(&b.as_float()) } else { Some(a.as_int().cmp(&b.as_int())) }
            }
            _ => None,
        }
    }

    pub fn lt(&self, other: &Value) -> bool {
        self.compare(other) == Some(Ordering::Less)
    }

    pub fn le(&self, other: &Value) -> bool {
        matches!(self.compare(other), Some(Ordering::Less | Ordering::Equal))
    }

    pub fn gt(&self, other: &Value) -> bool {
        self.compare(other) == Some(Ordering::Greater)
    }

    pub fn ge(&self, other: &Value) -> bool {
        matches!(self.compare(other), Some(Ordering::Greater | Ordering::Equal))
    }

    fn numeric(&self, other: &Value, int: impl Fn(i64, i64) -> i64, float: impl Fn(f64, f64) -> f64) -> Value {
        if !self.is_number() || !other.is_number() {
            return Value::None;
        }
        if self.is_float() || other.is_float() {
            Value::Float(float(self.as_float(), other.as_float()))
        } else {
            Value::Int(int(self.as_int(), other.as_int()))
        }
    }

    pub fn add(&self, other: &Value) -> Value {
        match (self, other) {
            (Value::Str(a), Value::Str(b)) => Value::from(format!("{a}{b}")),
            (Value::List(a), Value::List(b)) => {
                let mut items = a.borrow().clone();
                items.extend(b.borrow().iter().cloned());
                Value::list(items)
            }
            _ => self.numeric(other, i64::wrapping_add, |a, b| a + b),
        }
    }

    pub fn iadd(&self, other: &Value) -> Value {
        if let (Value::List(a), Value::List(_)) = (self, other) {
            let extra = other.iter();
            a.borrow_mut().extend(extra);
            return self.clone();
        }
        self.add(other)
    }

    pub fn sub(&self, other: &Value) -> Value {
        self.numeric(other, i64::wrapping_sub, |a, b| a - b)
    }

    pub fn mul(&self, other: &Value) -> Value {
        match (self, other) {
            (Value::Str(s), n) | (n, Value::Str(s)) if matches!(n, Value::Int(_) | Value::Bool(_)) => Value::from(s.repeat(n.as_int().max(0) as usize)),
            (Value::List(l), n) | (n, Value::List(l)) if matches!(n, Value::Int(_) | Value::Bool(_)) => {
                let items = l.borrow();
                let mut out = Vec::new();
                for _ in 0..n.as_int().max(0) {
                    out.extend(items.iter().cloned());
                }
                Value::list(out)
            }
            _ => self.numeric(other, i64::wrapping_mul, |a, b| a * b),
        }
    }

    pub fn div(&self, other: &Value) -> Value {
        if !self.is_number() || !other.is_number() {
            return Value::None;
        }
        let b = other.as_float();
        if b == 0.0 {
            rt::println!("[studio] dzielenie przez zero");
            return Value::Float(0.0);
        }
        Value::Float(self.as_float() / b)
    }

    pub fn floordiv(&self, other: &Value) -> Value {
        if other.is_number() && other.as_float() == 0.0 {
            rt::println!("[studio] dzielenie przez zero");
            return Value::Int(0);
        }
        self.numeric(other, floor_div, |a, b| libm::floor(a / b))
    }

    pub fn rem(&self, other: &Value) -> Value {
        if other.is_number() && other.as_float() == 0.0 {
            return Value::Int(0);
        }
        self.numeric(other, py_mod, |a, b| a - b * libm::floor(a / b))
    }

    pub fn pow(&self, other: &Value) -> Value {
        match (self, other) {
            (a, Value::Int(e)) if !a.is_float() && a.is_number() && *e >= 0 => Value::Int(a.as_int().wrapping_pow(*e as u32)),
            _ => self.numeric(other, |a, _| a, libm::pow),
        }
    }

    pub fn bitand(&self, other: &Value) -> Value {
        match (self, other) {
            (Value::Bool(a), Value::Bool(b)) => Value::Bool(*a & *b),
            _ => Value::Int(self.as_int() & other.as_int()),
        }
    }

    pub fn bitor(&self, other: &Value) -> Value {
        match (self, other) {
            (Value::Bool(a), Value::Bool(b)) => Value::Bool(*a | *b),
            _ => Value::Int(self.as_int() | other.as_int()),
        }
    }

    pub fn bitxor(&self, other: &Value) -> Value {
        match (self, other) {
            (Value::Bool(a), Value::Bool(b)) => Value::Bool(*a ^ *b),
            _ => Value::Int(self.as_int() ^ other.as_int()),
        }
    }

    pub fn shl(&self, other: &Value) -> Value {
        Value::Int(self.as_int().wrapping_shl(other.as_int() as u32))
    }

    pub fn shr(&self, other: &Value) -> Value {
        Value::Int(self.as_int().wrapping_shr(other.as_int() as u32))
    }

    pub fn neg(&self) -> Value {
        match self {
            Value::Float(f) => Value::Float(-f),
            v => Value::Int(v.as_int().wrapping_neg()),
        }
    }

    pub fn not(&self) -> Value {
        Value::Bool(!self.truthy())
    }

    pub fn len(&self) -> usize {
        match self {
            Value::Str(s) => s.chars().count(),
            Value::List(l) => l.borrow().len(),
            Value::Dict(d) => d.borrow().len(),
            _ => 0,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn iter(&self) -> Vec<Value> {
        match self {
            Value::Str(s) => s.chars().map(|c| Value::from(c.to_string())).collect(),
            Value::List(l) => l.borrow().clone(),
            Value::Dict(d) => d.borrow().iter().map(|(k, _)| k.clone()).collect(),
            _ => Vec::new(),
        }
    }

    pub fn contains(&self, item: &Value) -> bool {
        match (self, item) {
            (Value::Str(s), Value::Str(sub)) => s.contains(&**sub),
            (Value::List(l), item) => l.borrow().iter().any(|v| v.eq(item)),
            (Value::Dict(d), key) => d.borrow().iter().any(|(k, _)| k.eq(key)),
            _ => false,
        }
    }

    pub fn index(&self, key: &Value) -> Value {
        match self {
            Value::Str(s) => {
                let chars: Vec<char> = s.chars().collect();
                normalize_index(key.as_int(), chars.len()).map_or(Value::None, |i| Value::from(chars[i].to_string()))
            }
            Value::List(l) => {
                let l = l.borrow();
                normalize_index(key.as_int(), l.len()).map_or(Value::None, |i| l[i].clone())
            }
            Value::Dict(d) => d.borrow().iter().find(|(k, _)| k.eq(key)).map_or(Value::None, |(_, v)| v.clone()),
            _ => Value::None,
        }
    }

    pub fn set_index(&self, key: &Value, value: Value) {
        match self {
            Value::List(l) => {
                let mut l = l.borrow_mut();
                if let Some(i) = normalize_index(key.as_int(), l.len()) {
                    l[i] = value;
                }
            }
            Value::Dict(d) => {
                let mut d = d.borrow_mut();
                match d.iter_mut().find(|(k, _)| k.eq(key)) {
                    Some(slot) => slot.1 = value,
                    None => d.push((key.clone(), value)),
                }
            }
            _ => {}
        }
    }

    pub fn slice(&self, start: &Value, end: &Value) -> Value {
        match self {
            Value::Str(s) => {
                let chars: Vec<char> = s.chars().collect();
                let a = clamp_bound(start, chars.len(), 0);
                let b = clamp_bound(end, chars.len(), chars.len());
                Value::from(if a < b { chars[a..b].iter().collect::<String>() } else { String::new() })
            }
            Value::List(l) => {
                let l = l.borrow();
                let a = clamp_bound(start, l.len(), 0);
                let b = clamp_bound(end, l.len(), l.len());
                Value::list(if a < b { l[a..b].to_vec() } else { Vec::new() })
            }
            _ => Value::None,
        }
    }

    pub fn format(&self, spec: &str) -> String {
        if spec.is_empty() {
            return self.to_str();
        }
        let (body, kind) = match spec.chars().last() {
            Some(c @ ('f' | 'd' | 's' | '%')) => (&spec[..spec.len() - 1], Some(c)),
            _ => (spec, None),
        };
        let (align, body) = match body.chars().next() {
            Some(c @ ('<' | '>' | '^')) => (Some(c), &body[1..]),
            _ => (None, body),
        };
        let zero = body.starts_with('0');
        let (width, precision) = match body.split_once('.') {
            Some((w, p)) => (w.parse::<usize>().unwrap_or(0), p.parse::<usize>().ok()),
            None => (body.parse::<usize>().unwrap_or(0), None),
        };
        let text = match kind {
            Some('f') => format!("{:.*}", precision.unwrap_or(6), self.as_float()),
            Some('%') => format!("{:.*}%", precision.unwrap_or(6), self.as_float() * 100.0),
            Some('d') => self.as_int().to_string(),
            _ => match (self, precision) {
                (v, Some(p)) if v.is_float() => format!("{:.*}", p, v.as_float()),
                (Value::Str(s), Some(p)) => s.chars().take(p).collect(),
                (v, _) => v.to_str(),
            },
        };
        let len = text.chars().count();
        if len >= width {
            return text;
        }
        let pad = width - len;
        if zero && align.is_none() {
            let (sign, digits) = if let Some(rest) = text.strip_prefix('-') { ("-", rest) } else { ("", text.as_str()) };
            return format!("{sign}{}{digits}", "0".repeat(pad));
        }
        let numeric = self.is_number();
        match align.unwrap_or(if numeric { '>' } else { '<' }) {
            '>' => format!("{}{text}", " ".repeat(pad)),
            '^' => format!("{}{text}{}", " ".repeat(pad / 2), " ".repeat(pad - pad / 2)),
            _ => format!("{text}{}", " ".repeat(pad)),
        }
    }

    pub fn method(&self, name: &str, args: &[Value]) -> Value {
        let arg = |i: usize| args.get(i).cloned().unwrap_or_default();
        match self {
            Value::Str(s) => str_method(s, name, args),
            Value::List(l) => match name {
                "append" => {
                    l.borrow_mut().push(arg(0));
                    Value::None
                }
                "extend" => {
                    let extra = arg(0).iter();
                    l.borrow_mut().extend(extra);
                    Value::None
                }
                "insert" => {
                    let mut l = l.borrow_mut();
                    let len = l.len() as i64;
                    let i = arg(0).as_int();
                    let i = if i < 0 { (i + len).max(0) } else { i.min(len) };
                    l.insert(i as usize, arg(1));
                    Value::None
                }
                "pop" => {
                    let mut l = l.borrow_mut();
                    let len = l.len();
                    let i = if args.is_empty() { len.checked_sub(1) } else { normalize_index(arg(0).as_int(), len) };
                    i.map_or(Value::None, |i| l.remove(i))
                }
                "remove" => {
                    let mut l = l.borrow_mut();
                    if let Some(i) = l.iter().position(|v| v.eq(&arg(0))) {
                        l.remove(i);
                    }
                    Value::None
                }
                "index" => l.borrow().iter().position(|v| v.eq(&arg(0))).map_or(Value::Int(-1), Value::from),
                "count" => Value::from(l.borrow().iter().filter(|v| v.eq(&arg(0))).count()),
                "clear" => {
                    l.borrow_mut().clear();
                    Value::None
                }
                "reverse" => {
                    l.borrow_mut().reverse();
                    Value::None
                }
                "sort" => {
                    l.borrow_mut().sort_by(|a, b| a.compare(b).unwrap_or(Ordering::Equal));
                    if args.first().is_some_and(Value::truthy) {
                        l.borrow_mut().reverse();
                    }
                    Value::None
                }
                "copy" => Value::list(l.borrow().clone()),
                _ => Value::None,
            },
            Value::Dict(d) => match name {
                "get" => {
                    let found = d.borrow().iter().find(|(k, _)| k.eq(&arg(0))).map(|(_, v)| v.clone());
                    found.unwrap_or_else(|| arg(1))
                }
                "keys" => Value::list(d.borrow().iter().map(|(k, _)| k.clone()).collect()),
                "values" => Value::list(d.borrow().iter().map(|(_, v)| v.clone()).collect()),
                "items" => Value::list(d.borrow().iter().map(|(k, v)| Value::list(vec![k.clone(), v.clone()])).collect()),
                "pop" => {
                    let mut d = d.borrow_mut();
                    match d.iter().position(|(k, _)| k.eq(&arg(0))) {
                        Some(i) => d.remove(i).1,
                        None => arg(1),
                    }
                }
                "clear" => {
                    d.borrow_mut().clear();
                    Value::None
                }
                "copy" => Value::Dict(Rc::new(RefCell::new(d.borrow().clone()))),
                _ => Value::None,
            },
            _ => Value::None,
        }
    }
}

fn str_method(s: &str, name: &str, args: &[Value]) -> Value {
    let text = |i: usize| args.get(i).map(Value::to_str).unwrap_or_default();
    match name {
        "upper" => Value::from(s.to_uppercase()),
        "lower" => Value::from(s.to_lowercase()),
        "strip" => Value::from(s.trim()),
        "lstrip" => Value::from(s.trim_start()),
        "rstrip" => Value::from(s.trim_end()),
        "title" => {
            let mut out = String::new();
            let mut start = true;
            for c in s.chars() {
                if start { out.extend(c.to_uppercase()) } else { out.extend(c.to_lowercase()) }
                start = !c.is_alphanumeric();
            }
            Value::from(out)
        }
        "capitalize" => {
            let mut chars = s.chars();
            Value::from(chars.next().map(|c| c.to_uppercase().chain(chars.flat_map(char::to_lowercase)).collect::<String>()).unwrap_or_default())
        }
        "startswith" => Value::Bool(s.starts_with(text(0).as_str())),
        "endswith" => Value::Bool(s.ends_with(text(0).as_str())),
        "find" => Value::Int(s.find(text(0).as_str()).map_or(-1, |b| s[..b].chars().count() as i64)),
        "count" => Value::from(s.matches(text(0).as_str()).count()),
        "replace" => Value::from(s.replace(text(0).as_str(), &text(1))),
        "split" => {
            let parts: Vec<Value> = match args.first().filter(|v| !v.is_none()) {
                Some(sep) => s.split(sep.to_str().as_str()).map(Value::from).collect(),
                None => s.split_whitespace().map(Value::from).collect(),
            };
            Value::list(parts)
        }
        "splitlines" => Value::list(s.lines().map(Value::from).collect()),
        "join" => {
            let items: Vec<String> = args.first().map(Value::iter).unwrap_or_default().iter().map(Value::to_str).collect();
            Value::from(items.join(s))
        }
        "isdigit" => Value::Bool(!s.is_empty() && s.chars().all(|c| c.is_ascii_digit())),
        "isalpha" => Value::Bool(!s.is_empty() && s.chars().all(char::is_alphabetic)),
        "isspace" => Value::Bool(!s.is_empty() && s.chars().all(char::is_whitespace)),
        "zfill" => Value::from(s).format(&format!("0{}", args.first().map_or(0, Value::as_int))).into(),
        "center" => Value::from(s).format(&format!("^{}", args.first().map_or(0, Value::as_int))).into(),
        "ljust" => Value::from(s).format(&format!("<{}", args.first().map_or(0, Value::as_int))).into(),
        "rjust" => Value::from(s).format(&format!(">{}", args.first().map_or(0, Value::as_int))).into(),
        _ => Value::None,
    }
}
