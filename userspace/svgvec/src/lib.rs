use std::collections::HashMap;
use std::f32::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    Move(f32, f32),
    Line(f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    Close,
}

#[derive(Clone, Debug)]
pub struct Radial {
    pub cx: f32,
    pub cy: f32,
    pub rx: f32,
    pub ry: f32,
    pub stops: Vec<(f32, u32)>,
}

#[derive(Clone, Debug)]
pub enum Fill {
    Solid(u32),
    Radial(Radial),
}

#[derive(Clone, Debug)]
pub struct Shape {
    pub fill: Fill,
    pub subpaths: Vec<Vec<Seg>>,
    pub rotation: Option<(f32, f32, f32)>,
}

#[derive(Clone, Debug)]
pub struct Doc {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub shapes: Vec<Shape>,
}

type Attrs = HashMap<String, String>;
type Gradient = (Attrs, Vec<(f32, u32)>);

fn tags(svg: &str) -> Vec<(String, HashMap<String, String>, usize)> {
    let mut out = Vec::new();
    let mut rest = svg;
    let mut offset = 0;
    while let Some(start) = rest.find('<') {
        let Some(end) = rest[start..].find('>') else { break };
        let body = &rest[start + 1..start + end];
        let pos = offset + start;
        offset += start + end + 1;
        rest = &rest[start + end + 1..];
        if body.starts_with('/') || body.starts_with('!') || body.starts_with('?') {
            continue;
        }
        let body = body.trim_end_matches('/');
        let name_end = body.find(|c: char| c.is_whitespace()).unwrap_or(body.len());
        let name = body[..name_end].to_string();
        let mut attrs = HashMap::new();
        let mut a = &body[name_end..];
        while let Some(eq) = a.find("=\"") {
            let key = a[..eq].trim().to_string();
            let Some(close) = a[eq + 2..].find('"') else { break };
            attrs.insert(key, a[eq + 2..eq + 2 + close].to_string());
            a = &a[eq + 2 + close + 1..];
        }
        out.push((name, attrs, pos));
    }
    out
}

fn color(s: &str) -> Option<u32> {
    let hex = s.trim().strip_prefix('#')?;
    match hex.len() {
        6 => u32::from_str_radix(hex, 16).ok(),
        3 => {
            let v = u32::from_str_radix(hex, 16).ok()?;
            let (r, g, b) = ((v >> 8) & 15, (v >> 4) & 15, v & 15);
            Some((r * 17) << 16 | (g * 17) << 8 | (b * 17))
        }
        _ => None,
    }
}

fn length(s: &str, total: f32) -> f32 {
    match s.trim().strip_suffix('%') {
        Some(p) => p.parse::<f32>().unwrap_or(0.0) / 100.0 * total,
        None => s.trim().parse().unwrap_or(0.0),
    }
}

fn numbers(s: &str) -> Vec<f32> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let flush = |cur: &mut String, out: &mut Vec<f32>| {
        if !cur.is_empty() {
            if let Ok(v) = cur.parse() {
                out.push(v);
            }
            cur.clear();
        }
    };
    for c in s.chars() {
        let new_sign = c == '-' && !cur.is_empty() && !cur.ends_with('e') && !cur.ends_with('E');
        let new_dot = c == '.' && cur.contains('.') && !cur.contains('e');
        if new_sign || new_dot {
            flush(&mut cur, &mut out);
            cur.push(c);
        } else if c.is_ascii_digit() || c == '.' || c == '-' || c == 'e' || c == 'E' || c == '+' {
            cur.push(c);
        } else {
            flush(&mut cur, &mut out);
        }
    }
    flush(&mut cur, &mut out);
    out
}

pub fn parse_path(d: &str) -> Vec<Vec<Seg>> {
    let mut subpaths: Vec<Vec<Seg>> = Vec::new();
    let mut cur: Vec<Seg> = Vec::new();
    let (mut x, mut y, mut sx, mut sy) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let mut last_ctrl: Option<(f32, f32)> = None;
    let mut chunks: Vec<(char, Vec<f32>)> = Vec::new();
    let mut start = None;
    for (i, c) in d.char_indices() {
        if c.is_ascii_alphabetic() && c != 'e' && c != 'E' {
            if let Some((cmd, s)) = start {
                chunks.push((cmd, numbers(&d[s..i])));
            }
            start = Some((c, i + 1));
        }
    }
    if let Some((cmd, s)) = start {
        chunks.push((cmd, numbers(&d[s..])));
    }
    for (cmd, args) in chunks {
        let rel = cmd.is_ascii_lowercase();
        let (ox, oy) = if rel { (x, y) } else { (0.0, 0.0) };
        match cmd.to_ascii_uppercase() {
            'M' => {
                for (k, p) in args.as_chunks::<2>().0.iter().enumerate() {
                    let (nx, ny) = (p[0] + if rel { x } else { 0.0 }, p[1] + if rel { y } else { 0.0 });
                    if k == 0 {
                        if !cur.is_empty() {
                            subpaths.push(std::mem::take(&mut cur));
                        }
                        cur.push(Seg::Move(nx, ny));
                        (sx, sy) = (nx, ny);
                    } else {
                        cur.push(Seg::Line(nx, ny));
                    }
                    (x, y) = (nx, ny);
                }
                last_ctrl = None;
            }
            'L' => {
                for p in args.as_chunks::<2>().0 {
                    let (nx, ny) = (p[0] + if rel { x } else { 0.0 }, p[1] + if rel { y } else { 0.0 });
                    cur.push(Seg::Line(nx, ny));
                    (x, y) = (nx, ny);
                }
                last_ctrl = None;
            }
            'H' => {
                for &v in &args {
                    x = v + if rel { x } else { 0.0 };
                    cur.push(Seg::Line(x, y));
                }
                last_ctrl = None;
            }
            'V' => {
                for &v in &args {
                    y = v + if rel { y } else { 0.0 };
                    cur.push(Seg::Line(x, y));
                }
                last_ctrl = None;
            }
            'C' => {
                for p in args.as_chunks::<6>().0 {
                    let (bx, by) = if rel { (x, y) } else { (0.0, 0.0) };
                    let s = Seg::Cubic(p[0] + bx, p[1] + by, p[2] + bx, p[3] + by, p[4] + bx, p[5] + by);
                    cur.push(s);
                    last_ctrl = Some((p[2] + bx, p[3] + by));
                    (x, y) = (p[4] + bx, p[5] + by);
                }
            }
            'S' => {
                for p in args.as_chunks::<4>().0 {
                    let (bx, by) = if rel { (x, y) } else { (0.0, 0.0) };
                    let (c1x, c1y) = last_ctrl.map(|(cx, cy)| (2.0 * x - cx, 2.0 * y - cy)).unwrap_or((x, y));
                    cur.push(Seg::Cubic(c1x, c1y, p[0] + bx, p[1] + by, p[2] + bx, p[3] + by));
                    last_ctrl = Some((p[0] + bx, p[1] + by));
                    (x, y) = (p[2] + bx, p[3] + by);
                }
            }
            'Q' => {
                for p in args.as_chunks::<4>().0 {
                    let (qx, qy) = (p[0] + ox, p[1] + oy);
                    let (ex, ey) = (p[2] + ox, p[3] + oy);
                    cur.push(Seg::Cubic(x + 2.0 / 3.0 * (qx - x), y + 2.0 / 3.0 * (qy - y), ex + 2.0 / 3.0 * (qx - ex), ey + 2.0 / 3.0 * (qy - ey), ex, ey));
                    (x, y) = (ex, ey);
                }
                last_ctrl = None;
            }
            'Z' => {
                cur.push(Seg::Close);
                (x, y) = (sx, sy);
                last_ctrl = None;
            }
            _ => {}
        }
    }
    if !cur.is_empty() {
        subpaths.push(cur);
    }
    subpaths
}

fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<Seg> {
    let (kx, ky) = (0.552_284_8 * rx, 0.552_284_8 * ry);
    vec![
        Seg::Move(cx + rx, cy),
        Seg::Cubic(cx + rx, cy + ky, cx + kx, cy + ry, cx, cy + ry),
        Seg::Cubic(cx - kx, cy + ry, cx - rx, cy + ky, cx - rx, cy),
        Seg::Cubic(cx - rx, cy - ky, cx - kx, cy - ry, cx, cy - ry),
        Seg::Cubic(cx + kx, cy - ry, cx + rx, cy - ky, cx + rx, cy),
        Seg::Close,
    ]
}

fn rotation(t: &str) -> Option<(f32, f32, f32)> {
    let inner = t.trim().strip_prefix("rotate(")?.strip_suffix(')')?;
    let n = numbers(inner);
    Some((n.first().copied()? * PI / 180.0, n.get(1).copied().unwrap_or(0.0), n.get(2).copied().unwrap_or(0.0)))
}

fn rotate(p: (f32, f32), r: (f32, f32, f32)) -> (f32, f32) {
    let (s, c) = r.0.sin_cos();
    let (dx, dy) = (p.0 - r.1, p.1 - r.2);
    (r.1 + dx * c - dy * s, r.2 + dx * s + dy * c)
}

fn map_seg(s: Seg, f: impl Fn((f32, f32)) -> (f32, f32)) -> Seg {
    match s {
        Seg::Move(x, y) => {
            let p = f((x, y));
            Seg::Move(p.0, p.1)
        }
        Seg::Line(x, y) => {
            let p = f((x, y));
            Seg::Line(p.0, p.1)
        }
        Seg::Cubic(a, b, c, d, e, g) => {
            let (p, q, r) = (f((a, b)), f((c, d)), f((e, g)));
            Seg::Cubic(p.0, p.1, q.0, q.1, r.0, r.1)
        }
        Seg::Close => Seg::Close,
    }
}

pub fn parse(svg: &str) -> Doc {
    let all = tags(svg);
    let mut doc = Doc { x: 0.0, y: 0.0, width: 0.0, height: 0.0, shapes: Vec::new() };
    let mut gradients: HashMap<String, Gradient> = HashMap::new();
    let mut open: Option<String> = None;
    let mut depth_skip = false;
    for (name, attrs, _) in &all {
        match name.as_str() {
            "svg" => {
                if let Some(v) = attrs.get("viewBox") {
                    let n = numbers(v);
                    if n.len() == 4 {
                        (doc.x, doc.y, doc.width, doc.height) = (n[0], n[1], n[2], n[3]);
                    }
                }
            }
            "radialGradient" => {
                let id = attrs.get("id").cloned().unwrap_or_default();
                gradients.insert(id.clone(), (attrs.clone(), Vec::new()));
                open = Some(id);
            }
            "linearGradient" | "clipPath" | "filter" => {
                open = None;
                depth_skip = name == "clipPath";
            }
            "stop" => {
                if let Some(id) = &open {
                    let off = attrs.get("offset").map(|o| length(o, 1.0)).unwrap_or(0.0);
                    let col = attrs.get("stop-color").and_then(|c| color(c)).unwrap_or(0);
                    if let Some(g) = gradients.get_mut(id) {
                        g.1.push((off, col));
                    }
                }
            }
            "path" | "ellipse" => {
                if depth_skip && !attrs.contains_key("fill") {
                    continue;
                }
                depth_skip = false;
                let fill_attr = attrs.get("fill").map(String::as_str).unwrap_or("#000000");
                let rot = attrs.get("transform").and_then(|t| rotation(t));
                let (subpaths, bbox) = if name == "path" {
                    (parse_path(attrs.get("d").map(String::as_str).unwrap_or("")), None)
                } else {
                    let g = |k: &str| attrs.get(k).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
                    let (cx, cy, rx, ry) = (g("cx"), g("cy"), g("rx"), g("ry"));
                    (vec![ellipse(cx, cy, rx, ry)], Some((cx - rx, cy - ry, 2.0 * rx, 2.0 * ry)))
                };
                let fill = if let Some(id) = fill_attr.strip_prefix("url(#").and_then(|s| s.strip_suffix(')')) {
                    let Some((g, stops)) = gradients.get(id) else { continue };
                    let Some((bx, by, bw, bh)) = bbox else { continue };
                    let user = g.get("gradientUnits").is_some_and(|u| u == "userSpaceOnUse");
                    let get = |k: &str, def: &str| g.get(k).map(String::as_str).unwrap_or(def).to_string();
                    let (cx, cy, rx, ry) = if user {
                        let r = length(&get("r", "0"), 1.0);
                        (length(&get("cx", "0"), 1.0), length(&get("cy", "0"), 1.0), r, r)
                    } else {
                        let r = length(&get("r", "50%"), 1.0);
                        (bx + length(&get("cx", "50%"), bw), by + length(&get("cy", "50%"), bh), r * bw, r * bh)
                    };
                    Fill::Radial(Radial { cx, cy, rx, ry, stops: stops.clone() })
                } else if fill_attr == "none" {
                    continue;
                } else {
                    match color(fill_attr) {
                        Some(c) => Fill::Solid(c),
                        None => continue,
                    }
                };
                let subpaths = match (rot, &fill) {
                    (Some(r), Fill::Solid(_)) => subpaths.into_iter().map(|sp| sp.into_iter().map(|s| map_seg(s, |p| rotate(p, r))).collect()).collect(),
                    _ => subpaths,
                };
                doc.shapes.push(Shape { fill, subpaths, rotation: rot });
            }
            _ => {}
        }
    }
    doc
}

pub fn flatten(sub: &[Seg], scale: f32, ox: f32, oy: f32, tolerance: f32) -> Vec<(f32, f32)> {
    let mut pts: Vec<(f32, f32)> = Vec::new();
    let t = |x: f32, y: f32| ((x - ox) * scale, (y - oy) * scale);
    let mut cur = (0.0, 0.0);
    for s in sub {
        match *s {
            Seg::Move(x, y) | Seg::Line(x, y) => {
                cur = t(x, y);
                pts.push(cur);
            }
            Seg::Cubic(a, b, c, d, e, f) => {
                let (p1, p2, p3) = (t(a, b), t(c, d), t(e, f));
                let len = ((p1.0 - cur.0).hypot(p1.1 - cur.1) + (p2.0 - p1.0).hypot(p2.1 - p1.1) + (p3.0 - p2.0).hypot(p3.1 - p2.1)).max(0.0);
                let n = ((len / tolerance).sqrt().ceil() as usize).clamp(1, 32);
                for i in 1..=n {
                    let u = i as f32 / n as f32;
                    let v = 1.0 - u;
                    let w = (v * v * v, 3.0 * v * v * u, 3.0 * v * u * u, u * u * u);
                    pts.push((
                        w.0 * cur.0 + w.1 * p1.0 + w.2 * p2.0 + w.3 * p3.0,
                        w.0 * cur.1 + w.1 * p1.1 + w.2 * p2.1 + w.3 * p3.1,
                    ));
                }
                cur = p3;
            }
            Seg::Close => {}
        }
    }
    pts
}

pub fn c_header(doc: &Doc, width: i32) -> String {
    let scale = width as f32 / doc.width;
    let height = (doc.height * scale).round() as i32;
    let (mut xs, mut ys) = (Vec::<i32>::new(), Vec::<i32>::new());
    let mut contours = Vec::new();
    let mut polys = Vec::new();
    for shape in &doc.shapes {
        let rgb = match &shape.fill {
            Fill::Solid(c) => *c,
            Fill::Radial(r) => r.stops.first().map(|s| s.1).unwrap_or(0),
        };
        let first = contours.len();
        for sub in &shape.subpaths {
            let sub: Vec<Seg> = match (shape.rotation, &shape.fill) {
                (Some(r), Fill::Radial(_)) => sub.iter().map(|s| map_seg(*s, |p| rotate(p, r))).collect(),
                _ => sub.clone(),
            };
            let mut pts: Vec<(i32, i32)> = flatten(&sub, scale, doc.x, doc.y, 0.6).into_iter().map(|(x, y)| (x.round() as i32, y.round() as i32)).collect();
            pts.dedup();
            if pts.len() < 3 {
                continue;
            }
            contours.push((xs.len(), pts.len()));
            for (x, y) in pts {
                xs.push(x);
                ys.push(y);
            }
        }
        if contours.len() > first {
            polys.push((rgb, first, contours.len() - first));
        }
    }
    let list = |v: &[i32]| v.chunks(16).map(|c| c.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(", ")).collect::<Vec<_>>().join(",\n    ");
    let mut out = String::new();
    out.push_str("#pragma once\n#include <stdint.h>\n\n");
    out.push_str(&format!("#define AXOLOTL_VEC_W {width}\n#define AXOLOTL_VEC_H {height}\n#define AXOLOTL_POLY_COUNT {}\n#define AXOLOTL_CONTOUR_COUNT {}\n\n", polys.len(), contours.len()));
    out.push_str("typedef struct {\n    uint16_t offset;\n    uint16_t count;\n} axolotl_contour_t;\n\n");
    out.push_str("typedef struct {\n    uint32_t color;\n    uint16_t first;\n    uint16_t count;\n} axolotl_poly_t;\n\n");
    out.push_str(&format!("static const int16_t g_axolotl_x[{}] = {{\n    {}\n}};\n\n", xs.len(), list(&xs)));
    out.push_str(&format!("static const int16_t g_axolotl_y[{}] = {{\n    {}\n}};\n\n", ys.len(), list(&ys)));
    out.push_str("static const axolotl_contour_t g_axolotl_contours[AXOLOTL_CONTOUR_COUNT] = {\n");
    for (o, n) in &contours {
        out.push_str(&format!("    {{{o}, {n}}},\n"));
    }
    out.push_str("};\n\nstatic const axolotl_poly_t g_axolotl_polys[AXOLOTL_POLY_COUNT] = {\n");
    for (c, f, n) in &polys {
        out.push_str(&format!("    {{0x{c:06X}u, {f}, {n}}},\n"));
    }
    out.push_str("};\n");
    out
}

fn seg_ops(sub: &[Seg], ox: f32, oy: f32, out: &mut Vec<f32>) {
    for s in sub {
        match *s {
            Seg::Move(x, y) => out.extend([0.0, x - ox, y - oy]),
            Seg::Line(x, y) => out.extend([1.0, x - ox, y - oy]),
            Seg::Cubic(a, b, c, d, e, f) => out.extend([2.0, a - ox, b - oy, c - ox, d - oy, e - ox, f - oy]),
            Seg::Close => out.push(3.0),
        }
    }
}

pub fn rust_module(doc: &Doc, name: &str) -> String {
    let mut out = format!("pub static {name}: Logo = Logo {{ width: {:?}, height: {:?}, layers: &[\n", doc.width, doc.height);
    for shape in &doc.shapes {
        let subs: Vec<String> = shape
            .subpaths
            .iter()
            .map(|sp| {
                let mut ops = Vec::new();
                seg_ops(sp, doc.x, doc.y, &mut ops);
                format!("&{ops:?}")
            })
            .collect();
        let fill = match &shape.fill {
            Fill::Solid(c) => format!("Fill::Solid(0x{c:06X})"),
            Fill::Radial(r) => {
                let stops: Vec<String> = r.stops.iter().map(|(o, c)| format!("({o:?}, 0x{c:06X})")).collect();
                format!("Fill::Radial {{ cx: {:?}, cy: {:?}, rx: {:?}, ry: {:?}, stops: &[{}] }}", r.cx - doc.x, r.cy - doc.y, r.rx, r.ry, stops.join(", "))
            }
        };
        let rotate = match (&shape.fill, shape.rotation) {
            (Fill::Radial(_), Some((a, cx, cy))) => format!("Some(({a:?}, {:?}, {:?}))", cx - doc.x, cy - doc.y),
            _ => "None".into(),
        };
        out.push_str(&format!("    Layer {{ fill: {fill}, rotate: {rotate}, subpaths: &[{}] }},\n", subs.join(", ")));
    }
    out.push_str("] };\n");
    out
}
