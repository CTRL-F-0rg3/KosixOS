use alloc::collections::BTreeMap;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

use crate::interp::{Closure, Lua};

pub type NativeFn = Rc<dyn Fn(&mut Lua, Vec<Value>) -> Result<Vec<Value>, String>>;

#[derive(Clone, Default)]
pub enum Value {
    #[default]
    Nil,
    Bool(bool),
    Num(f64),
    Str(Rc<str>),
    Table(TableRef),
    Func(Rc<Closure>),
    Native(NativeFn),
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Key {
    Bool(bool),
    Int(i64),
    Float(u64),
    Str(Rc<str>),
    Ref(usize),
}

#[derive(Clone, Default)]
pub struct TableRef(pub Rc<RefCell<Table>>);

#[derive(Default)]
pub struct Table {
    pub map: BTreeMap<Key, (Value, Value)>,
}

impl TableRef {
    pub fn new() -> Self {
        TableRef(Rc::new(RefCell::new(Table::default())))
    }

    pub fn get(&self, k: &Value) -> Value {
        match k.key() {
            Some(key) => self.0.borrow().map.get(&key).map(|(_, v)| v.clone()).unwrap_or_default(),
            None => Value::Nil,
        }
    }

    pub fn get_str(&self, k: &str) -> Value {
        self.get(&Value::Str(k.into()))
    }

    pub fn set(&self, k: Value, v: Value) -> Result<(), String> {
        let key = k.key().ok_or_else(|| String::from("table index is nil or NaN"))?;
        let mut t = self.0.borrow_mut();
        if matches!(v, Value::Nil) {
            t.map.remove(&key);
        } else {
            t.map.insert(key, (k, v));
        }
        Ok(())
    }

    pub fn set_str(&self, k: &str, v: Value) {
        let _ = self.set(Value::Str(k.into()), v);
    }

    pub fn len(&self) -> i64 {
        let t = self.0.borrow();
        let mut n = 0;
        while t.map.contains_key(&Key::Int(n + 1)) {
            n += 1;
        }
        n
    }

    pub fn is_empty(&self) -> bool {
        self.0.borrow().map.is_empty()
    }

    pub fn next(&self, after: &Value) -> Option<(Value, Value)> {
        let t = self.0.borrow();
        let mut it: alloc::boxed::Box<dyn Iterator<Item = (&Key, &(Value, Value))>> = match after {
            Value::Nil => alloc::boxed::Box::new(t.map.iter()),
            v => {
                let k = v.key()?;
                alloc::boxed::Box::new(t.map.range(k..).skip(1))
            }
        };
        it.next().map(|(_, (k, v))| (k.clone(), v.clone()))
    }

    pub fn entries(&self) -> Vec<(Value, Value)> {
        self.0.borrow().map.values().cloned().collect()
    }

    pub fn array(&self) -> Vec<Value> {
        (1..=self.len()).map(|i| self.get(&Value::Num(i as f64))).collect()
    }

    pub fn ptr(&self) -> usize {
        Rc::as_ptr(&self.0) as *const u8 as usize
    }
}

impl Value {
    pub fn key(&self) -> Option<Key> {
        Some(match self {
            Value::Nil => return None,
            Value::Bool(b) => Key::Bool(*b),
            Value::Num(n) if n.is_nan() => return None,
            Value::Num(n) if *n == libm::trunc(*n) && n.abs() < 9.0e15 => Key::Int(*n as i64),
            Value::Num(n) => Key::Float(n.to_bits()),
            Value::Str(s) => Key::Str(s.clone()),
            Value::Table(t) => Key::Ref(t.ptr()),
            Value::Func(f) => Key::Ref(Rc::as_ptr(f) as *const u8 as usize),
            Value::Native(f) => Key::Ref(Rc::as_ptr(f) as *const u8 as usize),
        })
    }

    pub fn truthy(&self) -> bool {
        !matches!(self, Value::Nil | Value::Bool(false))
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Nil => "nil",
            Value::Bool(_) => "boolean",
            Value::Num(_) => "number",
            Value::Str(_) => "string",
            Value::Table(_) => "table",
            Value::Func(_) | Value::Native(_) => "function",
        }
    }

    pub fn as_num(&self) -> Option<f64> {
        match self {
            Value::Num(n) => Some(*n),
            Value::Str(s) => s.trim().parse().ok(),
            _ => None,
        }
    }

    pub fn as_int(&self) -> Option<i64> {
        self.as_num().map(|n| n as i64)
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_table(&self) -> Option<&TableRef> {
        match self {
            Value::Table(t) => Some(t),
            _ => None,
        }
    }

    pub fn field(&self, k: &str) -> Value {
        self.as_table().map(|t| t.get_str(k)).unwrap_or_default()
    }

    pub fn is_nil(&self) -> bool {
        matches!(self, Value::Nil)
    }

    pub fn to_display(&self) -> String {
        match self {
            Value::Nil => String::from("nil"),
            Value::Bool(b) => format!("{b}"),
            Value::Num(n) => fmt_num(*n),
            Value::Str(s) => String::from(&**s),
            Value::Table(t) => format!("table: 0x{:08x}", t.ptr()),
            Value::Func(_) | Value::Native(_) => String::from("function"),
        }
    }

    pub fn raw_eq(&self, o: &Value) -> bool {
        match (self, o) {
            (Value::Nil, Value::Nil) => true,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Num(a), Value::Num(b)) => a == b,
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::Table(a), Value::Table(b)) => Rc::ptr_eq(&a.0, &b.0),
            (Value::Func(a), Value::Func(b)) => Rc::ptr_eq(a, b),
            (Value::Native(a), Value::Native(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl core::fmt::Debug for Value {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Value::Str(s) => write!(f, "{s:?}"),
            other => f.write_str(&other.to_display()),
        }
    }
}

pub fn fmt_num(n: f64) -> String {
    if n == libm::trunc(n) && n.abs() < 1.0e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}
