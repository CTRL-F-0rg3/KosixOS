use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::cmp::Ordering;

use crate::value::Value;

fn arg(a: &[Value], i: usize) -> Value {
    a.get(i).cloned().unwrap_or_default()
}

fn items(a: &[Value]) -> Vec<Value> {
    if a.len() == 1 { a[0].iter() } else { a.to_vec() }
}

pub fn len(a: &[Value]) -> Value {
    Value::from(arg(a, 0).len())
}

pub fn str(a: &[Value]) -> Value {
    Value::from(a.first().map(Value::to_str).unwrap_or_default())
}

pub fn repr(a: &[Value]) -> Value {
    Value::from(arg(a, 0).repr())
}

pub fn int(a: &[Value]) -> Value {
    match arg(a, 0) {
        Value::Str(s) if a.len() > 1 => Value::Int(i64::from_str_radix(s.trim(), arg(a, 1).as_int() as u32).unwrap_or(0)),
        Value::Str(s) => Value::Int(s.trim().parse::<i64>().unwrap_or_else(|_| s.trim().parse::<f64>().map_or(0, |f| f as i64))),
        v => Value::Int(v.as_int()),
    }
}

pub fn float(a: &[Value]) -> Value {
    Value::Float(arg(a, 0).as_float())
}

pub fn bool(a: &[Value]) -> Value {
    Value::Bool(arg(a, 0).truthy())
}

pub fn abs(a: &[Value]) -> Value {
    match arg(a, 0) {
        Value::Float(f) => Value::Float(libm::fabs(f)),
        v => Value::Int(v.as_int().wrapping_abs()),
    }
}

fn extreme(a: &[Value], wanted: Ordering) -> Value {
    let mut best: Option<Value> = None;
    for v in items(a) {
        best = match best {
            Some(b) if v.compare(&b) != Some(wanted) => Some(b),
            _ => Some(v),
        };
    }
    best.unwrap_or_default()
}

pub fn min(a: &[Value]) -> Value {
    extreme(a, Ordering::Less)
}

pub fn max(a: &[Value]) -> Value {
    extreme(a, Ordering::Greater)
}

pub fn round(a: &[Value]) -> Value {
    let x = arg(a, 0).as_float();
    match a.get(1) {
        Some(n) => {
            let scale = libm::pow(10.0, n.as_int() as f64);
            Value::Float(libm::round(x * scale) / scale)
        }
        None => {
            let r = libm::round(x);
            let r = if libm::fabs(x - libm::trunc(x)) == 0.5 && (r as i64) % 2 != 0 { r - libm::copysign(1.0, x) } else { r };
            Value::Int(r as i64)
        }
    }
}

pub fn range(a: &[Value]) -> Value {
    let (start, stop, step) = match a.len() {
        1 => (0, arg(a, 0).as_int(), 1),
        2 => (arg(a, 0).as_int(), arg(a, 1).as_int(), 1),
        _ => (arg(a, 0).as_int(), arg(a, 1).as_int(), arg(a, 2).as_int()),
    };
    let mut out = Vec::new();
    let mut i = start;
    while step != 0 && ((step > 0 && i < stop) || (step < 0 && i > stop)) && out.len() < 1_000_000 {
        out.push(Value::Int(i));
        i += step;
    }
    Value::list(out)
}

pub fn list(a: &[Value]) -> Value {
    Value::list(a.first().map(Value::iter).unwrap_or_default())
}

pub fn dict(_a: &[Value]) -> Value {
    Value::dict(Vec::new())
}

pub fn sum(a: &[Value]) -> Value {
    arg(a, 0).iter().iter().fold(a.get(1).cloned().unwrap_or(Value::Int(0)), |acc, v| acc.add(v))
}

pub fn sorted(a: &[Value]) -> Value {
    let mut v = arg(a, 0).iter();
    v.sort_by(|x, y| x.compare(y).unwrap_or(Ordering::Equal));
    if a.get(1).is_some_and(Value::truthy) {
        v.reverse();
    }
    Value::list(v)
}

pub fn reversed(a: &[Value]) -> Value {
    let mut v = arg(a, 0).iter();
    v.reverse();
    Value::list(v)
}

pub fn enumerate(a: &[Value]) -> Value {
    let start = arg(a, 1).as_int();
    Value::list(arg(a, 0).iter().into_iter().enumerate().map(|(i, v)| Value::list(vec![Value::Int(start + i as i64), v])).collect())
}

pub fn zip(a: &[Value]) -> Value {
    let lists: Vec<Vec<Value>> = a.iter().map(Value::iter).collect();
    let n = lists.iter().map(Vec::len).min().unwrap_or(0);
    Value::list((0..n).map(|i| Value::list(lists.iter().map(|l| l[i].clone()).collect())).collect())
}

pub fn any(a: &[Value]) -> Value {
    Value::Bool(arg(a, 0).iter().iter().any(Value::truthy))
}

pub fn all(a: &[Value]) -> Value {
    Value::Bool(arg(a, 0).iter().iter().all(Value::truthy))
}

pub fn chr(a: &[Value]) -> Value {
    Value::from(char::from_u32(arg(a, 0).as_int() as u32).map(|c| c.to_string()).unwrap_or_default())
}

pub fn ord(a: &[Value]) -> Value {
    Value::Int(arg(a, 0).to_str().chars().next().map_or(0, |c| c as i64))
}

pub fn print(a: &[Value]) -> Value {
    let parts: Vec<String> = a.iter().map(Value::to_str).collect();
    rt::println!("{}", parts.join(" "));
    Value::None
}

pub fn isinstance(a: &[Value]) -> Value {
    Value::Bool(arg(a, 1).to_str() == arg(a, 0).type_name())
}
