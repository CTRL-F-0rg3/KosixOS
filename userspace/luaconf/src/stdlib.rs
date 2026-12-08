use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::interp::Lua;
use crate::value::{TableRef, Value, fmt_num};

type R = Result<Vec<Value>, String>;

fn arg(args: &[Value], i: usize) -> Value {
    args.get(i).cloned().unwrap_or_default()
}

fn num(args: &[Value], i: usize, f: &str) -> Result<f64, String> {
    arg(args, i).as_num().ok_or_else(|| format!("bad argument #{} to '{f}' (number expected)", i + 1))
}

fn string(args: &[Value], i: usize, f: &str) -> Result<String, String> {
    match arg(args, i) {
        Value::Str(s) => Ok(String::from(&*s)),
        Value::Num(n) => Ok(fmt_num(n)),
        _ => Err(format!("bad argument #{} to '{f}' (string expected)", i + 1)),
    }
}

fn table(args: &[Value], i: usize, f: &str) -> Result<TableRef, String> {
    arg(args, i).as_table().cloned().ok_or_else(|| format!("bad argument #{} to '{f}' (table expected)", i + 1))
}

fn s(v: &str) -> Value {
    Value::Str(v.into())
}

fn native(f: impl Fn(&mut Lua, Vec<Value>) -> R + 'static) -> Value {
    Value::Native(Rc::new(f))
}

fn lib(entries: Vec<(&str, Value)>) -> Value {
    let t = TableRef::new();
    for (k, v) in entries {
        t.set_str(k, v);
    }
    Value::Table(t)
}

fn math1(f: fn(f64) -> f64, name: &'static str) -> Value {
    native(move |_, a| Ok(vec![Value::Num(f(num(&a, 0, name)?))]))
}

fn format(args: &[Value]) -> Result<String, String> {
    let fmt = string(args, 0, "format")?;
    let mut out = String::new();
    let mut n = 1;
    let mut chars = fmt.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let mut spec = String::new();
        while let Some(&d) = chars.peek() {
            if d.is_ascii_digit() || d == '.' || d == '-' {
                spec.push(d);
                chars.next();
            } else {
                break;
            }
        }
        let conv = chars.next().ok_or("invalid format string")?;
        let (zero, width) = (spec.starts_with('0'), spec.split('.').next().unwrap_or("").parse::<usize>().unwrap_or(0));
        let pad = |s: String| -> String {
            if s.len() >= width {
                return s;
            }
            let fill: String = core::iter::repeat_n(if zero { '0' } else { ' ' }, width - s.len()).collect();
            if spec.starts_with('-') { format!("{s}{}", fill.replace('0', " ")) } else { format!("{fill}{s}") }
        };
        match conv {
            '%' => out.push('%'),
            'd' | 'i' => out.push_str(&pad(format!("{}", num(args, n, "format")? as i64))),
            'x' => out.push_str(&pad(format!("{:x}", num(args, n, "format")? as i64))),
            'X' => out.push_str(&pad(format!("{:X}", num(args, n, "format")? as i64))),
            'f' => {
                let prec = spec.split('.').nth(1).and_then(|p| p.parse().ok()).unwrap_or(6);
                out.push_str(&pad(format!("{:.*}", prec, num(args, n, "format")?)));
            }
            's' => out.push_str(&pad(arg(args, n).to_display())),
            'q' => out.push_str(&format!("{:?}", arg(args, n).to_display())),
            other => return Err(format!("invalid conversion '%{other}'")),
        }
        if conv != '%' {
            n += 1;
        }
    }
    Ok(out)
}

fn hex_color(r: f64, g: f64, b: f64) -> Value {
    let c = |v: f64| v.clamp(0.0, 255.0) as u32;
    s(&format!("#{:02x}{:02x}{:02x}", c(r), c(g), c(b)))
}

pub fn install(lua: &mut Lua) {
    lua.register("print", |lua, a| {
        let line: Vec<String> = a.iter().map(|v| v.to_display()).collect();
        lua.output.push(line.join("\t"));
        Ok(vec![])
    });
    lua.register("type", |_, a| Ok(vec![s(arg(&a, 0).type_name())]));
    lua.register("tostring", |_, a| Ok(vec![s(&arg(&a, 0).to_display())]));
    lua.register("tonumber", |_, a| {
        let v = arg(&a, 0);
        Ok(vec![match (&v, arg(&a, 1).as_num()) {
            (Value::Str(st), Some(base)) => i64::from_str_radix(st.trim(), base as u32).map(|n| Value::Num(n as f64)).unwrap_or_default(),
            _ => v.as_num().map(Value::Num).unwrap_or_default(),
        }])
    });
    lua.register("error", |_, a| Err(arg(&a, 0).to_display()));
    lua.register("assert", |_, a| {
        if arg(&a, 0).truthy() {
            Ok(a)
        } else {
            Err(a.get(1).map(|m| m.to_display()).unwrap_or_else(|| String::from("assertion failed!")))
        }
    });
    lua.register("next", |_, a| {
        let t = table(&a, 0, "next")?;
        Ok(match t.next(&arg(&a, 1)) {
            Some((k, v)) => vec![k, v],
            None => vec![Value::Nil],
        })
    });
    lua.register("pairs", |lua, a| {
        let t = table(&a, 0, "pairs")?;
        Ok(vec![lua.global("next"), Value::Table(t), Value::Nil])
    });
    lua.register("ipairs", |_, a| {
        let t = table(&a, 0, "ipairs")?;
        let iter = native(|_, a| {
            let t = table(&a, 0, "ipairs")?;
            let i = num(&a, 1, "ipairs")? + 1.0;
            let v = t.get(&Value::Num(i));
            Ok(if v.is_nil() { vec![Value::Nil] } else { vec![Value::Num(i), v] })
        });
        Ok(vec![iter, Value::Table(t), Value::Num(0.0)])
    });
    lua.register("select", |_, a| match arg(&a, 0) {
        Value::Str(st) if &*st == "#" => Ok(vec![Value::Num((a.len() - 1) as f64)]),
        v => {
            let n = v.as_num().ok_or("bad argument #1 to 'select'")? as usize;
            Ok(a.into_iter().skip(n.max(1)).collect())
        }
    });
    lua.register("rgb", |_, a| Ok(vec![hex_color(num(&a, 0, "rgb")?, num(&a, 1, "rgb")?, num(&a, 2, "rgb")?)]));
    lua.register("hsl", |_, a| {
        let (h, sat, l) = (num(&a, 0, "hsl")? / 360.0, num(&a, 1, "hsl")? / 100.0, num(&a, 2, "hsl")? / 100.0);
        let q = if l < 0.5 { l * (1.0 + sat) } else { l + sat - l * sat };
        let p = 2.0 * l - q;
        let ch = |mut t: f64| {
            t -= libm::floor(t);
            255.0 * if t < 1.0 / 6.0 {
                p + (q - p) * 6.0 * t
            } else if t < 0.5 {
                q
            } else if t < 2.0 / 3.0 {
                p + (q - p) * (2.0 / 3.0 - t) * 6.0
            } else {
                p
            }
        };
        Ok(vec![hex_color(ch(h + 1.0 / 3.0), ch(h), ch(h - 1.0 / 3.0))])
    });

    let unpack = native(|_, a| Ok(table(&a, 0, "unpack")?.array()));
    lua.set_global("unpack", unpack.clone());

    lua.set_global(
        "math",
        lib(vec![
            ("floor", math1(libm::floor, "floor")),
            ("ceil", math1(libm::ceil, "ceil")),
            ("abs", math1(libm::fabs, "abs")),
            ("sqrt", math1(libm::sqrt, "sqrt")),
            ("sin", math1(libm::sin, "sin")),
            ("cos", math1(libm::cos, "cos")),
            ("pi", Value::Num(core::f64::consts::PI)),
            ("huge", Value::Num(f64::INFINITY)),
            ("min", native(|_, a| Ok(vec![Value::Num((0..a.len()).try_fold(f64::INFINITY, |m, i| num(&a, i, "min").map(|v| m.min(v)))?)]))),
            ("max", native(|_, a| Ok(vec![Value::Num((0..a.len()).try_fold(f64::NEG_INFINITY, |m, i| num(&a, i, "max").map(|v| m.max(v)))?)]))),
        ]),
    );
    lua.set_global(
        "string",
        lib(vec![
            ("len", native(|_, a| Ok(vec![Value::Num(string(&a, 0, "len")?.len() as f64)]))),
            ("upper", native(|_, a| Ok(vec![s(&string(&a, 0, "upper")?.to_uppercase())]))),
            ("lower", native(|_, a| Ok(vec![s(&string(&a, 0, "lower")?.to_lowercase())]))),
            ("rep", native(|_, a| Ok(vec![s(&string(&a, 0, "rep")?.repeat(num(&a, 1, "rep")?.max(0.0) as usize))]))),
            ("reverse", native(|_, a| Ok(vec![s(&string(&a, 0, "reverse")?.chars().rev().collect::<String>())]))),
            ("format", native(|_, a| Ok(vec![s(&format(&a)?)]))),
            (
                "sub",
                native(|_, a| {
                    let st = string(&a, 0, "sub")?;
                    let len = st.len() as i64;
                    let norm = |i: i64| if i < 0 { (len + i + 1).max(1) } else { i.max(1) };
                    let i = norm(num(&a, 1, "sub")? as i64);
                    let j = a.get(2).and_then(|v| v.as_num()).map(|v| v as i64).map(|j| if j < 0 { len + j + 1 } else { j.min(len) }).unwrap_or(len);
                    let piece = if i > j { "" } else { st.get((i - 1) as usize..j as usize).unwrap_or("") };
                    Ok(vec![s(piece)])
                }),
            ),
            (
                "find",
                native(|_, a| {
                    let st = string(&a, 0, "find")?;
                    let pat = string(&a, 1, "find")?;
                    Ok(match st.find(&pat) {
                        Some(i) => vec![Value::Num((i + 1) as f64), Value::Num((i + pat.len()) as f64)],
                        None => vec![Value::Nil],
                    })
                }),
            ),
        ]),
    );
    lua.set_global(
        "table",
        lib(vec![
            (
                "insert",
                native(|_, a| {
                    let t = table(&a, 0, "insert")?;
                    let n = t.len();
                    match a.len() {
                        2 => t.set(Value::Num((n + 1) as f64), arg(&a, 1))?,
                        _ => {
                            let pos = num(&a, 1, "insert")? as i64;
                            for i in (pos..=n).rev() {
                                t.set(Value::Num((i + 1) as f64), t.get(&Value::Num(i as f64)))?;
                            }
                            t.set(Value::Num(pos as f64), arg(&a, 2))?;
                        }
                    }
                    Ok(vec![])
                }),
            ),
            (
                "remove",
                native(|_, a| {
                    let t = table(&a, 0, "remove")?;
                    let n = t.len();
                    let pos = a.get(1).and_then(|v| v.as_num()).map(|v| v as i64).unwrap_or(n);
                    let v = t.get(&Value::Num(pos as f64));
                    for i in pos..n {
                        t.set(Value::Num(i as f64), t.get(&Value::Num((i + 1) as f64)))?;
                    }
                    t.set(Value::Num(n as f64), Value::Nil)?;
                    Ok(vec![v])
                }),
            ),
            (
                "concat",
                native(|_, a| {
                    let t = table(&a, 0, "concat")?;
                    let sep = a.get(1).map(|v| v.to_display()).unwrap_or_default();
                    let parts: Vec<String> = t.array().iter().map(|v| v.to_display()).collect();
                    Ok(vec![s(&parts.join(&sep))])
                }),
            ),
            ("unpack", unpack),
        ]),
    );
}
