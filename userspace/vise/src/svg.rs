use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::image::Image;
use crate::path::Path;

const CURVE_STEPS: usize = 16;
const ARC_STEPS: usize = 24;

#[derive(Clone, Copy)]
struct Matrix([f32; 6]);

impl Matrix {
    const IDENTITY: Matrix = Matrix([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    fn then(self, next: Matrix) -> Matrix {
        let [a, b, c, d, e, f] = self.0;
        let [na, nb, nc, nd, ne, nf] = next.0;
        Matrix([a * na + c * nb, b * na + d * nb, a * nc + c * nd, b * nc + d * nd, a * ne + c * nf + e, b * ne + d * nf + f])
    }

    fn apply(&self, (x, y): (f32, f32)) -> (f32, f32) {
        let [a, b, c, d, e, f] = self.0;
        (a * x + c * y + e, b * x + d * y + f)
    }

    fn scale_factor(&self) -> f32 {
        let [a, b, c, d, ..] = self.0;
        libm::sqrtf((a * d - b * c).abs())
    }
}

#[derive(Clone, Copy)]
struct Rgba([f32; 4]);

#[derive(Clone)]
enum Paint {
    None,
    Solid(Rgba),
    Linear { from: (f32, f32), to: (f32, f32), stops: Vec<(f32, Rgba)> },
    Radial { center: (f32, f32), radius: f32, stops: Vec<(f32, Rgba)> },
}

#[derive(Clone)]
struct Gradient {
    id: String,
    radial: bool,
    coords: [f32; 4],
    transform: Matrix,
    stops: Vec<(f32, Rgba)>,
}

#[derive(Clone)]
struct Style {
    fill: Option<String>,
    stroke: Option<String>,
    width: f32,
    opacity: f32,
    fill_opacity: f32,
    stroke_opacity: f32,
    round_caps: bool,
    transform: Matrix,
}

impl Style {
    fn root() -> Style {
        Style { fill: Some(String::from("#000")), stroke: None, width: 1.0, opacity: 1.0, fill_opacity: 1.0, stroke_opacity: 1.0, round_caps: false, transform: Matrix::IDENTITY }
    }
}

struct Tag<'a> {
    name: &'a str,
    attrs: Vec<(&'a str, &'a str)>,
    closing: bool,
    empty: bool,
}

impl<'a> Tag<'a> {
    fn get(&self, key: &str) -> Option<&'a str> {
        self.attrs.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
    }

    fn num(&self, key: &str) -> f32 {
        self.get(key).and_then(number).unwrap_or(0.0)
    }
}

fn tags(text: &str) -> Vec<Tag<'_>> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        rest = &rest[start + 1..];
        let Some(end) = rest.find('>') else { break };
        let body = &rest[..end];
        rest = &rest[end + 1..];
        if body.starts_with('?') || body.starts_with('!') {
            continue;
        }
        let closing = body.starts_with('/');
        let empty = body.ends_with('/');
        let body = body.trim_start_matches('/').trim_end_matches('/');
        let name_end = body.find(|c: char| c.is_whitespace()).unwrap_or(body.len());
        let mut attrs = Vec::new();
        let mut a = &body[name_end..];
        while let Some(eq) = a.find('=') {
            let key = a[..eq].trim();
            let after = a[eq + 1..].trim_start();
            let Some(quote) = after.chars().next() else { break };
            let Some(close) = after[1..].find(quote) else { break };
            attrs.push((key, &after[1..1 + close]));
            a = &after[close + 2..];
        }
        out.push(Tag { name: &body[..name_end], attrs, closing, empty });
    }
    out
}

fn number(s: &str) -> Option<f32> {
    let s = s.trim().trim_end_matches("px");
    if let Some(p) = s.strip_suffix('%') {
        return p.parse::<f32>().ok().map(|v| v / 100.0);
    }
    s.parse().ok()
}

fn numbers(s: &str) -> Vec<f32> {
    let mut out = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if c.is_ascii_digit() || c == b'-' || c == b'+' || c == b'.' {
            let start = i;
            i += 1;
            let mut dot = c == b'.';
            while i < bytes.len() {
                let d = bytes[i];
                if d.is_ascii_digit() {
                    i += 1;
                } else if d == b'.' && !dot {
                    dot = true;
                    i += 1;
                } else if (d == b'e' || d == b'E') && i + 1 < bytes.len() {
                    i += if bytes[i + 1] == b'-' || bytes[i + 1] == b'+' { 2 } else { 1 };
                } else {
                    break;
                }
            }
            if let Ok(v) = s[start..i].parse() {
                out.push(v);
            }
        } else {
            i += 1;
        }
    }
    out
}

fn parse_transform(s: &str) -> Matrix {
    let mut m = Matrix::IDENTITY;
    let mut rest = s;
    while let Some(open) = rest.find('(') {
        let name = rest[..open].trim().trim_start_matches(',').trim();
        let Some(close) = rest[open..].find(')') else { break };
        let v = numbers(&rest[open + 1..open + close]);
        let arg = |i: usize| v.get(i).copied().unwrap_or(0.0);
        let step = match name {
            "translate" => Matrix([1.0, 0.0, 0.0, 1.0, arg(0), arg(1)]),
            "scale" => {
                let sx = arg(0);
                let sy = if v.len() > 1 { arg(1) } else { sx };
                Matrix([sx, 0.0, 0.0, sy, 0.0, 0.0])
            }
            "rotate" => {
                let (s, c) = libm::sincosf(arg(0).to_radians());
                let r = Matrix([c, s, -s, c, 0.0, 0.0]);
                if v.len() >= 3 {
                    let (cx, cy) = (arg(1), arg(2));
                    Matrix([1.0, 0.0, 0.0, 1.0, cx, cy]).then(r).then(Matrix([1.0, 0.0, 0.0, 1.0, -cx, -cy]))
                } else {
                    r
                }
            }
            "matrix" if v.len() == 6 => Matrix([v[0], v[1], v[2], v[3], v[4], v[5]]),
            _ => Matrix::IDENTITY,
        };
        m = m.then(step);
        rest = &rest[open + close + 1..];
    }
    m
}

fn parse_color(s: &str, alpha: f32) -> Option<Rgba> {
    let s = s.trim();
    let hex = |h: &str| u32::from_str_radix(h, 16).ok();
    let (r, g, b, a) = if let Some(h) = s.strip_prefix('#') {
        match h.len() {
            3 => {
                let v = hex(h)?;
                (((v >> 8) & 15) * 17, ((v >> 4) & 15) * 17, (v & 15) * 17, 255)
            }
            6 => {
                let v = hex(h)?;
                (v >> 16, (v >> 8) & 255, v & 255, 255)
            }
            8 => {
                let v = hex(h)?;
                (v >> 24, (v >> 16) & 255, (v >> 8) & 255, v & 255)
            }
            _ => return None,
        }
    } else if s.starts_with("rgb") {
        let v = numbers(s);
        let a = v.get(3).map_or(255, |a| (a * 255.0) as u32);
        (*v.first()? as u32, *v.get(1)? as u32, *v.get(2)? as u32, a)
    } else {
        match s {
            "white" => (255, 255, 255, 255),
            "black" => (0, 0, 0, 255),
            "red" => (255, 0, 0, 255),
            "transparent" => (0, 0, 0, 0),
            _ => return None,
        }
    };
    let a = a as f32 / 255.0 * alpha;
    Some(Rgba([r as f32 / 255.0 * a, g as f32 / 255.0 * a, b as f32 / 255.0 * a, a]))
}

fn path_points(d: &str) -> Vec<(Vec<(f32, f32)>, bool)> {
    let mut shapes: Vec<(Vec<(f32, f32)>, bool)> = Vec::new();
    let mut current: Vec<(f32, f32)> = Vec::new();
    let (mut x, mut y, mut sx, mut sy) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let mut last_ctrl: Option<(f32, f32)> = None;
    let mut cmd = b'M';
    let bytes = d.as_bytes();
    let mut i = 0;
    let mut args: Vec<f32> = Vec::new();
    let flush = |current: &mut Vec<(f32, f32)>, shapes: &mut Vec<(Vec<(f32, f32)>, bool)>, closed: bool| {
        if current.len() > 1 {
            shapes.push((core::mem::take(current), closed));
        } else {
            current.clear();
        }
    };
    while i <= bytes.len() {
        let c = bytes.get(i).copied().unwrap_or(b'Z');
        let at_end = i == bytes.len();
        if c.is_ascii_alphabetic() || at_end {
            let nums = &args;
            let rel = cmd.is_ascii_lowercase();
            let upper = cmd.to_ascii_uppercase();
            let arity = match upper {
                b'M' | b'L' | b'T' => 2,
                b'H' | b'V' => 1,
                b'C' => 6,
                b'S' | b'Q' => 4,
                b'A' => 7,
                _ => 0,
            };
            if upper == b'Z' {
                flush(&mut current, &mut shapes, true);
                x = sx;
                y = sy;
            }
            let mut k = 0;
            while arity > 0 && k + arity <= nums.len() {
                let a = &nums[k..k + arity];
                let (ox, oy) = if rel { (x, y) } else { (0.0, 0.0) };
                let mut ctrl = None;
                match upper {
                    b'M' => {
                        if k == 0 {
                            flush(&mut current, &mut shapes, false);
                            (x, y) = (ox + a[0], oy + a[1]);
                            (sx, sy) = (x, y);
                            current.push((x, y));
                        } else {
                            (x, y) = (ox + a[0], oy + a[1]);
                            current.push((x, y));
                        }
                    }
                    b'L' => {
                        (x, y) = (ox + a[0], oy + a[1]);
                        current.push((x, y));
                    }
                    b'H' => {
                        x = if rel { x + a[0] } else { a[0] };
                        current.push((x, y));
                    }
                    b'V' => {
                        y = if rel { y + a[0] } else { a[0] };
                        current.push((x, y));
                    }
                    b'C' | b'S' => {
                        let (c1, c2, end) = if upper == b'C' {
                            ((ox + a[0], oy + a[1]), (ox + a[2], oy + a[3]), (ox + a[4], oy + a[5]))
                        } else {
                            let c1 = last_ctrl.map_or((x, y), |(cx, cy)| (2.0 * x - cx, 2.0 * y - cy));
                            (c1, (ox + a[0], oy + a[1]), (ox + a[2], oy + a[3]))
                        };
                        cubic(&mut current, (x, y), c1, c2, end);
                        (x, y) = end;
                        ctrl = Some(c2);
                    }
                    b'Q' | b'T' => {
                        let (c, end) = if upper == b'Q' {
                            ((ox + a[0], oy + a[1]), (ox + a[2], oy + a[3]))
                        } else {
                            (last_ctrl.map_or((x, y), |(cx, cy)| (2.0 * x - cx, 2.0 * y - cy)), (ox + a[0], oy + a[1]))
                        };
                        let c1 = (x + 2.0 / 3.0 * (c.0 - x), y + 2.0 / 3.0 * (c.1 - y));
                        let c2 = (end.0 + 2.0 / 3.0 * (c.0 - end.0), end.1 + 2.0 / 3.0 * (c.1 - end.1));
                        cubic(&mut current, (x, y), c1, c2, end);
                        (x, y) = end;
                        ctrl = Some(c);
                    }
                    b'A' => {
                        let end = (ox + a[5], oy + a[6]);
                        arc(&mut current, (x, y), a[0], a[1], a[2], a[3] != 0.0, a[4] != 0.0, end);
                        (x, y) = end;
                    }
                    _ => {}
                }
                last_ctrl = ctrl;
                k += arity;
            }
            args.clear();
            if at_end {
                break;
            }
            cmd = c;
            i += 1;
        } else {
            let start = i;
            let mut j = i;
            if bytes[j] == b'-' || bytes[j] == b'+' {
                j += 1;
            }
            let mut dot = false;
            let mut digits = false;
            while j < bytes.len() {
                let d = bytes[j];
                if d.is_ascii_digit() {
                    digits = true;
                    j += 1;
                } else if d == b'.' && !dot {
                    dot = true;
                    j += 1;
                } else if (d == b'e' || d == b'E') && digits && j + 1 < bytes.len() && !bytes[j + 1].is_ascii_alphabetic() {
                    j += if bytes[j + 1] == b'-' || bytes[j + 1] == b'+' { 2 } else { 1 };
                } else {
                    break;
                }
            }
            if digits {
                if let Ok(v) = d[start..j].parse() {
                    args.push(v);
                }
                i = j;
            } else {
                i += 1;
            }
        }
    }
    flush(&mut current, &mut shapes, false);
    shapes
}

fn cubic(out: &mut Vec<(f32, f32)>, p0: (f32, f32), c1: (f32, f32), c2: (f32, f32), p3: (f32, f32)) {
    for s in 1..=CURVE_STEPS {
        let t = s as f32 / CURVE_STEPS as f32;
        let u = 1.0 - t;
        let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
        out.push((a * p0.0 + b * c1.0 + c * c2.0 + d * p3.0, a * p0.1 + b * c1.1 + c * c2.1 + d * p3.1));
    }
}

#[allow(clippy::too_many_arguments)]
fn arc(out: &mut Vec<(f32, f32)>, from: (f32, f32), rx: f32, ry: f32, rotation: f32, large: bool, sweep: bool, to: (f32, f32)) {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx == 0.0 || ry == 0.0 {
        out.push(to);
        return;
    }
    let (sin, cos) = libm::sincosf(rotation.to_radians());
    let (dx, dy) = ((from.0 - to.0) / 2.0, (from.1 - to.1) / 2.0);
    let (x1, y1) = (cos * dx + sin * dy, -sin * dx + cos * dy);
    let lambda = x1 * x1 / (rx * rx) + y1 * y1 / (ry * ry);
    if lambda > 1.0 {
        let s = libm::sqrtf(lambda);
        rx *= s;
        ry *= s;
    }
    let num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut coef = libm::sqrtf((num / den).max(0.0));
    if large == sweep {
        coef = -coef;
    }
    let (cx1, cy1) = (coef * rx * y1 / ry, -coef * ry * x1 / rx);
    let (cx, cy) = (cos * cx1 - sin * cy1 + (from.0 + to.0) / 2.0, sin * cx1 + cos * cy1 + (from.1 + to.1) / 2.0);
    let angle = |ux: f32, uy: f32| libm::atan2f(uy, ux);
    let start = angle((x1 - cx1) / rx, (y1 - cy1) / ry);
    let mut delta = angle((-x1 - cx1) / rx, (-y1 - cy1) / ry) - start;
    let tau = core::f32::consts::TAU;
    if sweep && delta < 0.0 {
        delta += tau;
    } else if !sweep && delta > 0.0 {
        delta -= tau;
    }
    for s in 1..=ARC_STEPS {
        let t = start + delta * s as f32 / ARC_STEPS as f32;
        let (st, ct) = libm::sincosf(t);
        let (ex, ey) = (rx * ct, ry * st);
        out.push((cos * ex - sin * ey + cx, sin * ex + cos * ey + cy));
    }
}

fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<(f32, f32)> {
    let steps = 64;
    (0..steps)
        .map(|i| {
            let (s, c) = libm::sincosf(i as f32 / steps as f32 * core::f32::consts::TAU);
            (cx + rx * c, cy + ry * s)
        })
        .collect()
}

fn rounded_rect(x: f32, y: f32, w: f32, h: f32, rx: f32, ry: f32) -> Vec<(f32, f32)> {
    let (rx, ry) = (rx.min(w / 2.0), ry.min(h / 2.0));
    if rx <= 0.0 || ry <= 0.0 {
        return vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
    }
    let mut pts = Vec::new();
    let corners = [(x + w - rx, y + ry, -90.0f32), (x + w - rx, y + h - ry, 0.0), (x + rx, y + h - ry, 90.0), (x + rx, y + ry, 180.0)];
    for (cx, cy, start) in corners {
        for s in 0..=8 {
            let (sn, cs) = libm::sincosf((start + 90.0 * s as f32 / 8.0).to_radians());
            pts.push((cx + rx * cs, cy + ry * sn));
        }
    }
    pts
}

fn shape(tag: &Tag) -> Vec<(Vec<(f32, f32)>, bool)> {
    match tag.name {
        "path" => path_points(tag.get("d").unwrap_or("")),
        "rect" => {
            let (rx, ry) = match (tag.get("rx"), tag.get("ry")) {
                (Some(_), None) => (tag.num("rx"), tag.num("rx")),
                (None, Some(_)) => (tag.num("ry"), tag.num("ry")),
                _ => (tag.num("rx"), tag.num("ry")),
            };
            vec![(rounded_rect(tag.num("x"), tag.num("y"), tag.num("width"), tag.num("height"), rx, ry), true)]
        }
        "circle" => vec![(ellipse(tag.num("cx"), tag.num("cy"), tag.num("r"), tag.num("r")), true)],
        "ellipse" => vec![(ellipse(tag.num("cx"), tag.num("cy"), tag.num("rx"), tag.num("ry")), true)],
        "line" => vec![(vec![(tag.num("x1"), tag.num("y1")), (tag.num("x2"), tag.num("y2"))], false)],
        "polyline" | "polygon" => {
            let v = numbers(tag.get("points").unwrap_or(""));
            vec![(v.chunks_exact(2).map(|p| (p[0], p[1])).collect(), tag.name == "polygon")]
        }
        _ => Vec::new(),
    }
}

fn signed_area(pts: &[(f32, f32)]) -> f32 {
    let mut a = 0.0;
    for i in 0..pts.len() {
        let (x0, y0) = pts[i];
        let (x1, y1) = pts[(i + 1) % pts.len()];
        a += x0 * y1 - x1 * y0;
    }
    a
}

fn positive(mut pts: Vec<(f32, f32)>) -> Vec<(f32, f32)> {
    if signed_area(&pts) < 0.0 {
        pts.reverse();
    }
    pts
}

fn polygon_path(pts: &[(f32, f32)]) -> Path {
    Path::polygon(pts)
}

fn stroke_path(lines: &[(Vec<(f32, f32)>, bool)], width: f32, round: bool) -> Path {
    let half = width / 2.0;
    let mut path = Path::new();
    for (pts, closed) in lines {
        let n = pts.len();
        let segments = if *closed { n } else { n.saturating_sub(1) };
        for i in 0..segments {
            let (x0, y0) = pts[i];
            let (x1, y1) = pts[(i + 1) % n];
            let (dx, dy) = (x1 - x0, y1 - y0);
            let len = libm::sqrtf(dx * dx + dy * dy);
            if len < 1e-4 {
                continue;
            }
            let (nx, ny) = (-dy / len * half, dx / len * half);
            let quad = positive(vec![(x0 + nx, y0 + ny), (x1 + nx, y1 + ny), (x1 - nx, y1 - ny), (x0 - nx, y0 - ny)]);
            path = path.append(polygon_path(&quad));
        }
        for (i, &(x, y)) in pts.iter().enumerate() {
            let end = !closed && (i == 0 || i == n - 1);
            if end && !round {
                continue;
            }
            path = path.append(polygon_path(&positive(ellipse(x, y, half, half))));
        }
    }
    path
}

fn lerp(stops: &[(f32, Rgba)], t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    let Some(first) = stops.first() else { return Rgba([0.0; 4]) };
    if t <= first.0 {
        return first.1;
    }
    for w in stops.windows(2) {
        let ((a, ca), (b, cb)) = (w[0], w[1]);
        if t <= b {
            let f = if b > a { (t - a) / (b - a) } else { 1.0 };
            let mut out = [0.0; 4];
            for k in 0..4 {
                out[k] = ca.0[k] + (cb.0[k] - ca.0[k]) * f;
            }
            return Rgba(out);
        }
    }
    stops[stops.len() - 1].1
}

fn sample(paint: &Paint, x: f32, y: f32) -> Rgba {
    match paint {
        Paint::None => Rgba([0.0; 4]),
        Paint::Solid(c) => *c,
        Paint::Linear { from, to, stops } => {
            let (dx, dy) = (to.0 - from.0, to.1 - from.1);
            let len2 = (dx * dx + dy * dy).max(1e-6);
            lerp(stops, ((x - from.0) * dx + (y - from.1) * dy) / len2)
        }
        Paint::Radial { center, radius, stops } => {
            let (dx, dy) = (x - center.0, y - center.1);
            lerp(stops, libm::sqrtf(dx * dx + dy * dy) / radius.max(1e-4))
        }
    }
}

struct Doc {
    gradients: Vec<Gradient>,
    view: Matrix,
    size: usize,
    acc: Vec<[f32; 4]>,
}

impl Doc {
    fn paint(&self, spec: Option<&str>, alpha: f32, m: &Matrix, bbox: [f32; 4]) -> Paint {
        let Some(spec) = spec.map(str::trim) else { return Paint::None };
        if spec == "none" {
            return Paint::None;
        }
        if let Some(id) = spec.strip_prefix("url(#").and_then(|s| s.strip_suffix(')')) {
            let Some(g) = self.gradients.iter().find(|g| g.id == id) else { return Paint::None };
            let stops = g.stops.iter().map(|&(o, c)| (o, Rgba([c.0[0] * alpha, c.0[1] * alpha, c.0[2] * alpha, c.0[3] * alpha]))).collect();
            let [x0, y0, x1, y1] = g.coords;
            let full = m.then(g.transform);
            let pt = |x: f32, y: f32| full.apply((x, y));
            let unit = |x: f32, y: f32| (bbox[0] + x * (bbox[2] - bbox[0]), bbox[1] + y * (bbox[3] - bbox[1]));
            return if g.radial {
                let (c, r) = if g.coords[3] < 0.0 { (unit(x0, y0), x1 * (bbox[2] - bbox[0]).max(bbox[3] - bbox[1])) } else { (pt(x0, y0), x1 * full.scale_factor()) };
                Paint::Radial { center: c, radius: r, stops }
            } else if g.coords.iter().all(|v| v.is_nan()) {
                Paint::Linear { from: (bbox[0], bbox[1]), to: (bbox[2], bbox[1]), stops }
            } else {
                Paint::Linear { from: pt(x0, y0), to: pt(x1, y1), stops }
            };
        }
        parse_color(spec, alpha).map_or(Paint::None, Paint::Solid)
    }

    fn composite(&mut self, path: &Path, paint: &Paint) {
        if matches!(paint, Paint::None) {
            return;
        }
        let n = self.size as i32;
        let mask = path.rasterize(n, n, 1.0);
        for y in 0..n {
            for x in 0..n {
                let cov = mask.at(x, y) as f32 / 255.0;
                if cov <= 0.0 {
                    continue;
                }
                let c = sample(paint, x as f32 + 0.5, y as f32 + 0.5).0;
                let px = &mut self.acc[(y * n + x) as usize];
                let a = c[3] * cov;
                let keep = 1.0 - a;
                for k in 0..3 {
                    px[k] = c[k] * cov + px[k] * keep;
                }
                px[3] = a + px[3] * keep;
            }
        }
    }

    fn draw(&mut self, tag: &Tag, style: &Style) {
        let m = self.view.then(style.transform);
        let lines: Vec<(Vec<(f32, f32)>, bool)> = shape(tag).into_iter().map(|(pts, closed)| (pts.into_iter().map(|p| m.apply(p)).collect(), closed)).collect();
        if lines.is_empty() {
            return;
        }
        let mut bbox = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for (pts, _) in &lines {
            for &(x, y) in pts {
                bbox = [bbox[0].min(x), bbox[1].min(y), bbox[2].max(x), bbox[3].max(y)];
            }
        }
        let fill = self.paint(style.fill.as_deref(), style.opacity * style.fill_opacity, &m, bbox);
        if !matches!(fill, Paint::None) {
            let mut path = Path::new();
            for (pts, _) in &lines {
                if pts.len() > 2 {
                    path = path.append(polygon_path(pts));
                }
            }
            self.composite(&path, &fill);
        }
        let stroke = self.paint(style.stroke.as_deref(), style.opacity * style.stroke_opacity, &m, bbox);
        if !matches!(stroke, Paint::None) && style.width > 0.0 {
            let path = stroke_path(&lines, style.width * m.scale_factor(), style.round_caps);
            self.composite(&path, &stroke);
        }
    }
}

fn apply_style(style: &mut Style, tag: &Tag) {
    let mut set = |key: &str, value: &str| match key {
        "fill" => style.fill = Some(String::from(value)),
        "stroke" => style.stroke = Some(String::from(value)),
        "stroke-width" => style.width = number(value).unwrap_or(1.0),
        "opacity" => style.opacity *= number(value).unwrap_or(1.0),
        "fill-opacity" => style.fill_opacity = number(value).unwrap_or(1.0),
        "stroke-opacity" => style.stroke_opacity = number(value).unwrap_or(1.0),
        "stroke-linecap" => style.round_caps = value.trim() == "round",
        _ => {}
    };
    for &(k, v) in &tag.attrs {
        if k == "style" {
            for decl in v.split(';') {
                if let Some((a, b)) = decl.split_once(':') {
                    set(a.trim(), b.trim());
                }
            }
        } else {
            set(k, v);
        }
    }
    if let Some(t) = tag.get("transform") {
        style.transform = style.transform.then(parse_transform(t));
    }
}

fn gradients(list: &[Tag]) -> Vec<Gradient> {
    let mut out: Vec<Gradient> = Vec::new();
    let mut open: Option<Gradient> = None;
    for tag in list {
        match (tag.name, tag.closing) {
            ("linearGradient" | "radialGradient", false) => {
                let radial = tag.name == "radialGradient";
                let user = tag.get("gradientUnits") == Some("userSpaceOnUse");
                let coords = if radial {
                    let r = tag.get("r").and_then(number).unwrap_or(0.5);
                    let cx = tag.get("cx").and_then(number).unwrap_or(0.5);
                    let cy = tag.get("cy").and_then(number).unwrap_or(0.5);
                    [cx, cy, r, if user { 1.0 } else { -1.0 }]
                } else if user {
                    [tag.num("x1"), tag.num("y1"), tag.get("x2").and_then(number).unwrap_or(1.0), tag.num("y2")]
                } else {
                    [f32::NAN; 4]
                };
                let transform = tag.get("gradientTransform").map_or(Matrix::IDENTITY, parse_transform);
                let g = Gradient { id: String::from(tag.get("id").unwrap_or("")), radial, coords, transform, stops: Vec::new() };
                if tag.empty {
                    out.push(g);
                } else {
                    open = Some(g);
                }
            }
            ("stop", false) => {
                if let Some(g) = open.as_mut() {
                    let mut color = tag.get("stop-color").unwrap_or("#000");
                    let mut alpha = tag.get("stop-opacity").and_then(number).unwrap_or(1.0);
                    if let Some(style) = tag.get("style") {
                        for decl in style.split(';') {
                            match decl.split_once(':').map(|(a, b)| (a.trim(), b.trim())) {
                                Some(("stop-color", v)) => color = v,
                                Some(("stop-opacity", v)) => alpha = number(v).unwrap_or(1.0),
                                _ => {}
                            }
                        }
                    }
                    let offset = tag.get("offset").and_then(number).unwrap_or(0.0);
                    g.stops.push((offset, parse_color(color, alpha).unwrap_or(Rgba([0.0; 4]))));
                }
            }
            ("linearGradient" | "radialGradient", true) => {
                if let Some(g) = open.take() {
                    out.push(g);
                }
            }
            _ => {}
        }
    }
    out
}

/// Renders an SVG document into a square `size`×`size` image with alpha.
pub fn render(text: &str, size: i32) -> Option<Image> {
    let list = tags(text);
    let root = list.iter().find(|t| t.name == "svg" && !t.closing)?;
    let view = root.get("viewBox").map(numbers).filter(|v| v.len() == 4).unwrap_or_else(|| vec![0.0, 0.0, root.num("width").max(1.0), root.num("height").max(1.0)]);
    let scale = size as f32 / view[2].max(view[3]);
    let (ox, oy) = ((size as f32 - view[2] * scale) / 2.0, (size as f32 - view[3] * scale) / 2.0);
    let mut doc = Doc {
        gradients: gradients(&list),
        view: Matrix([scale, 0.0, 0.0, scale, ox - view[0] * scale, oy - view[1] * scale]),
        size: size.max(1) as usize,
        acc: vec![[0.0; 4]; (size.max(1) * size.max(1)) as usize],
    };
    let mut stack = vec![Style::root()];
    let mut skip = 0usize;
    for tag in &list {
        let top = stack.last().cloned().unwrap_or_else(Style::root);
        match tag.name {
            "defs" | "linearGradient" | "radialGradient" | "clipPath" | "mask" | "symbol" => {
                if tag.closing {
                    skip = skip.saturating_sub(1);
                } else if !tag.empty {
                    skip += 1;
                }
            }
            _ if skip > 0 => {}
            "svg" | "g" | "a" => {
                if tag.closing {
                    stack.pop();
                } else {
                    let mut style = top;
                    apply_style(&mut style, tag);
                    if !tag.empty {
                        stack.push(style);
                    }
                }
            }
            _ if tag.closing => {}
            _ => {
                let mut style = top;
                apply_style(&mut style, tag);
                doc.draw(tag, &style);
            }
        }
    }
    let pixels = doc
        .acc
        .iter()
        .map(|p| {
            let a = p[3].clamp(0.0, 1.0);
            if a <= 0.0 {
                return 0;
            }
            let ch = |v: f32| ((v / a).clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
            ((a * 255.0 + 0.5) as u32) << 24 | ch(p[0]) << 16 | ch(p[1]) << 8 | ch(p[2])
        })
        .collect();
    Some(Image { width: size, height: size, pixels })
}
