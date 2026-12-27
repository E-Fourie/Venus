//! 3D models: every type is read into one plain mesh of triangles (in millimetres, Z up) and written from it.
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{Cursor, Read, Write};

type Res<T> = Result<T, String>;
type P = [f64; 3];
#[derive(Default, Clone)]
pub struct Mesh {
    /// in millimetres
    pub points: Vec<P>,
    /// three point numbers, anticlockwise from outside
    pub faces: Vec<[u32; 3]>,
}
/// More than this and CAD programs struggle to open the STEP file at all.
pub const STEP_LIMIT: usize = 50_000;

/// Join points that are in the same place (STL repeats each one) and drop triangles that have collapsed to a line.
fn weld(m: Mesh) -> Res<Mesh> {
    let mut seen: HashMap<[u32; 3], u32> = HashMap::with_capacity(m.points.len() / 3);
    let mut out = Mesh::default();
    let mut at = Vec::with_capacity(m.points.len());
    for p in &m.points {
        if !p.iter().all(|x| x.is_finite()) { return Err("This model has broken points in it.".into()) }
        let n = out.points.len() as u32;
        at.push(*seen.entry(p.map(|x| (x as f32 + 0.0).to_bits())).or_insert_with(|| { out.points.push(*p); n }));
    }
    for f in &m.faces {
        let g = |i: u32| at.get(i as usize).copied().ok_or("This model refers to points it doesn't have.");
        let (a, b, c) = (g(f[0])?, g(f[1])?, g(f[2])?);
        if a != b && b != c && a != c { out.faces.push([a, b, c]) }
    }
    if out.faces.is_empty() { return Err("There's no 3D shape in this file.".into()) }
    Ok(out)
}
/// A face with more than three corners, as a fan of triangles.
fn fan(out: &mut Vec<[u32; 3]>, c: &[u32]) { for i in 2..c.len() { out.push([c[0], c[i - 1], c[i]]) } }
fn num(s: Option<&str>) -> f64 { s.and_then(|x| x.parse().ok()).unwrap_or(f64::NAN) }
fn text(b: &[u8]) -> String { String::from_utf8_lossy(b).into_owned() }

type Matrix = [f64; 16]; // column by column, as glTF has them
const SAME: Matrix = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
fn times(a: &Matrix, b: &Matrix) -> Matrix { std::array::from_fn(|i| (0..4).map(|k| a[i % 4 + k * 4] * b[i / 4 * 4 + k]).sum()) }
fn place(into: &mut Mesh, part: &Mesh, m: &Matrix) {
    let base = into.points.len() as u32;
    into.points.extend(part.points.iter().map(|p| std::array::from_fn::<f64, 3, _>(|r| m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2] + m[12 + r])));
    // A mirrored part would come out inside out
    let flip = m[0] * (m[5] * m[10] - m[6] * m[9]) - m[4] * (m[1] * m[10] - m[2] * m[9]) + m[8] * (m[1] * m[6] - m[2] * m[5]) < 0.;
    into.faces.extend(part.faces.iter().map(|&[a, b, c]| { let (b, c) = if flip { (c, b) } else { (b, c) }; [a.saturating_add(base), b.saturating_add(base), c.saturating_add(base)] }));
}

// ---- reading ----

fn read_stl(b: &[u8]) -> Mesh {
    let mut m = Mesh::default();
    let count = b.get(80..84).map(|x| u32::from_le_bytes(x.try_into().unwrap()) as usize);
    if let Some(n) = count.filter(|n| b.len() == 84 + n * 50 || b.len() > 84 + n * 50 && !b.starts_with(b"solid")) {
        for t in b[84..84 + n * 50].chunks_exact(50) {
            let i = m.points.len() as u32;
            for c in t[12..48].chunks_exact(12) { m.points.push(std::array::from_fn(|k| f32::from_le_bytes(c[k * 4..k * 4 + 4].try_into().unwrap()) as f64)) }
            m.faces.push([i, i + 1, i + 2]);
        }
        return m;
    }
    let t = text(b);
    let mut w = t.split_ascii_whitespace();
    while let Some(x) = w.next() { if x.eq_ignore_ascii_case("vertex") { m.points.push([num(w.next()), num(w.next()), num(w.next())]) } }
    m.faces = (0..m.points.len() as u32 / 3).map(|i| [i * 3, i * 3 + 1, i * 3 + 2]).collect();
    m
}
fn read_obj(b: &[u8]) -> Mesh {
    let mut m = Mesh::default();
    for line in text(b).replace("\\\r\n", " ").replace("\\\n", " ").lines() {
        let mut w = line.split_whitespace();
        match w.next() {
            Some("v") => m.points.push([num(w.next()), num(w.next()), num(w.next())]),
            Some("f") => {
                let c: Vec<u32> = w.map(|x| { let n: i64 = x.split('/').next().and_then(|n| n.parse().ok()).unwrap_or(0); (if n < 0 { m.points.len() as i64 + n } else { n - 1 }).try_into().unwrap_or(u32::MAX) }).collect();
                fan(&mut m.faces, &c);
            }
            _ => {}
        }
    }
    m
}
fn read_off(b: &[u8]) -> Res<Mesh> {
    let t = text(b);
    let mut w = t.lines().flat_map(|l| l.split('#').next().unwrap_or("").split_whitespace());
    let head = w.next().unwrap_or("");
    if head != "OFF" { return Err(if head.ends_with("OFF") { "This kind of OFF file isn't supported." } else { "This isn't an OFF file." }.into()) }
    let int = |w: &mut dyn Iterator<Item = &str>| w.next().and_then(|x| x.parse::<usize>().ok()).ok_or("This OFF file is damaged.");
    let (points, faces, _) = (int(&mut w)?, int(&mut w)?, int(&mut w)?);
    let mut m = Mesh::default();
    for _ in 0..points { let p = [num(w.next()), num(w.next()), num(w.next())]; if p[2].is_nan() { break } m.points.push(p) }
    // Faces may have a colour after them, so they go line by line
    let body = t.lines().map(|l| l.split('#').next().unwrap_or("").trim()).filter(|l| !l.is_empty()).collect::<Vec<_>>();
    for l in body.iter().skip(body.len().saturating_sub(faces)) {
        let n: Vec<u32> = l.split_whitespace().map_while(|x| x.parse().ok()).collect();
        if let Some(c) = n.first().and_then(|&k| n.get(1..1 + k as usize)) { fan(&mut m.faces, c) }
    }
    Ok(m)
}

fn size_of(kind: &str) -> Res<usize> {
    Ok(match kind { "char" | "int8" | "uchar" | "uint8" => 1, "short" | "int16" | "ushort" | "uint16" => 2, "int" | "int32" | "uint" | "uint32" | "float" | "float32" => 4, "double" | "float64" => 8, _ => return Err("This model uses a type of number this can't read.".into()) })
}
fn number(b: &[u8], at: usize, kind: &str, big: bool) -> Res<f64> {
    let n = size_of(kind)?;
    let mut x = [0u8; 8];
    x[..n].copy_from_slice(b.get(at..at + n).ok_or("This model is cut short.")?);
    if big { x[..n].reverse() }
    let u = u64::from_le_bytes(x);
    Ok(match kind {
        "char" | "int8" => u as u8 as i8 as f64, "uchar" | "uint8" => u as u8 as f64, "short" | "int16" => u as u16 as i16 as f64, "ushort" | "uint16" => u as u16 as f64,
        "int" | "int32" => u as u32 as i32 as f64, "uint" | "uint32" => u as u32 as f64, "float" | "float32" => f32::from_bits(u as u32) as f64, _ => f64::from_bits(u),
    })
}
fn read_ply(b: &[u8]) -> Res<Mesh> {
    let end = b.windows(10).take(1 << 16).position(|w| w == b"end_header").filter(|_| b.starts_with(b"ply")).ok_or("This isn't a PLY file.")?;
    struct Part { name: String, count: usize, props: Vec<(String, String, Option<String>)> }
    let (mut parts, mut format): (Vec<Part>, _) = (vec![], String::new());
    for l in text(&b[..end]).lines() {
        let w: Vec<&str> = l.split_whitespace().collect();
        match w[..] {
            ["format", f, ..] => format = f.into(),
            ["element", n, c] => parts.push(Part { name: n.into(), count: c.parse().map_err(|_| "This PLY file is damaged.")?, props: vec![] }),
            ["property", "list", c, t, n] => if let Some(p) = parts.last_mut() { p.props.push((n.into(), t.into(), Some(c.into()))) },
            ["property", t, n] => if let Some(p) = parts.last_mut() { p.props.push((n.into(), t.into(), None)) },
            _ => {}
        }
    }
    let mut at = end + 10 + b[end + 10..].iter().position(|&c| c == b'\n').ok_or("This PLY file is damaged.")? + 1;
    let words = if format == "ascii" { text(&b[at..]) } else { String::new() };
    let mut words = words.split_ascii_whitespace();
    let mut next = |kind: &str| -> Res<f64> {
        if format == "ascii" { return words.next().and_then(|x| x.parse().ok()).ok_or_else(|| "This model is cut short.".into()) }
        at += size_of(kind)?;
        number(b, at - size_of(kind)?, kind, format == "binary_big_endian")
    };
    let mut m = Mesh::default();
    for part in &parts {
        for _ in 0..part.count {
            let mut p = [f64::NAN; 3];
            for (name, kind, list) in &part.props {
                match list {
                    None => { let v = next(kind)?; if let Some(k) = ["x", "y", "z"].iter().position(|a| a == name) { p[k] = v } }
                    Some(c) => { let n = next(c)? as usize; let l = (0..n).map(|_| next(kind).map(|x| x as u32)).collect::<Res<Vec<_>>>()?; if part.name == "face" && name.starts_with("vertex_ind") { fan(&mut m.faces, &l) } }
                }
            }
            if part.name == "vertex" { m.points.push(p) }
        }
    }
    Ok(m)
}

/// The tags of an XML file, with their attributes; 3MF needs no more than this.
fn tags(xml: &str) -> impl Iterator<Item = (&str, &str)> {
    let mut rest = xml;
    std::iter::from_fn(move || loop {
        let i = rest.find('<')?;
        rest = &rest[i + 1..];
        if rest.starts_with("!--") { rest = &rest[rest.find("-->")?..]; continue }
        let e = rest.find('>')?;
        let tag = &rest[..e];
        rest = &rest[e + 1..];
        let cut = tag.find(|c: char| c.is_whitespace() || c == '/' && !tag.starts_with('/')).unwrap_or(tag.len());
        let (name, attrs) = tag.split_at(cut);
        let close = name.starts_with('/');
        let local = name.rsplit([':', '/']).next().unwrap_or(name);
        return Some((if close { &name[..1] } else { local }, if close { local } else { attrs }));
    })
}
fn attr<'a>(attrs: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = attrs;
    while let Some(eq) = rest.find('=') {
        let key = rest[..eq].trim().rsplit(':').next().unwrap_or("");
        let after = rest[eq + 1..].trim_start();
        let q = after.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let end = after[1..].find(q)?;
        if key == name { return Some(&after[1..1 + end]) }
        rest = &after[end + 2..];
    }
    None
}
fn read_3mf(b: &[u8]) -> Res<Mesh> {
    let mut z = zip::ZipArchive::new(Cursor::new(b)).map_err(|_| "This 3MF file is damaged.")?;
    let (mut models, mut start) = (vec![], None);
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|_| "This 3MF file is damaged.")?;
        let name = f.name().trim_start_matches('/').to_string();
        if !name.to_lowercase().ends_with(".model") && name != "_rels/.rels" { continue }
        let mut s = String::new();
        f.read_to_string(&mut s).map_err(|_| "This 3MF file is damaged.")?;
        if name == "_rels/.rels" { start = tags(&s).find(|(t, a)| *t == "Relationship" && attr(a, "Type").is_some_and(|x| x.ends_with("3dmodel"))).and_then(|(_, a)| attr(a, "Target")).map(|x| x.trim_start_matches('/').to_string()) } else { models.push((name, s)) }
    }
    let main = start.filter(|s| models.iter().any(|m| m.0 == *s)).or_else(|| models.first().map(|m| m.0.clone())).ok_or("This 3MF file has no model in it.")?;
    #[derive(Clone)] struct Use { key: (String, String), m: Matrix }
    #[derive(Default)] struct Object { mesh: Mesh, parts: Vec<Use> }
    let (mut objects, mut items, mut unit) = (HashMap::<(String, String), Object>::new(), vec![], 1.0);
    for (path, xml) in &models {
        let using = |a: &str| {
            let n: Vec<f64> = attr(a, "transform").unwrap_or("").split_whitespace().map(|x| num(Some(x))).collect();
            let m = if let [a, b, c, d, e, f, g, h, i, x, y, z] = n[..] { [a, b, c, 0., d, e, f, 0., g, h, i, 0., x, y, z, 1.] } else { SAME };
            Use { key: (attr(a, "path").map(|p| p.trim_start_matches('/').to_string()).unwrap_or(path.clone()), attr(a, "objectid").unwrap_or("").into()), m }
        };
        let mut o = Object::default();
        let mut id = String::new();
        for (t, a) in tags(xml) {
            match t {
                "model" if *path == main => unit = match attr(a, "unit") { Some("micron") => 0.001, Some("centimeter") => 10., Some("inch") => 25.4, Some("foot") => 304.8, Some("meter") => 1000., _ => 1. },
                "object" => { o = Object::default(); id = attr(a, "id").unwrap_or("").into() }
                "vertex" => o.mesh.points.push([num(attr(a, "x")), num(attr(a, "y")), num(attr(a, "z"))]),
                "triangle" => { let g = |n| attr(a, n).and_then(|x| x.parse().ok()).unwrap_or(u32::MAX); o.mesh.faces.push([g("v1"), g("v2"), g("v3")]) }
                "component" => o.parts.push(using(a)),
                "item" if *path == main => items.push(using(a)),
                "/" if a == "object" => { objects.insert((path.clone(), id.clone()), std::mem::take(&mut o)); }
                _ => {}
            }
        }
    }
    fn add(out: &mut Mesh, all: &HashMap<(String, String), Object>, u: &Use, m: &Matrix, depth: u8) {
        let (Some(o), here) = (all.get(&u.key), times(m, &u.m)) else { return };
        if depth > 20 { return }
        place(out, &o.mesh, &here);
        for p in &o.parts { add(out, all, p, &here, depth + 1) }
    }
    let mut out = Mesh::default();
    let mut scale = SAME;
    (scale[0], scale[5], scale[10]) = (unit, unit, unit);
    for i in &items { add(&mut out, &objects, i, &scale, 0) }
    Ok(out)
}

/// glTF is in metres with Y up.
const FROM_GLTF: Matrix = [1000., 0., 0., 0., 0., 0., 1000., 0., 0., -1000., 0., 0., 0., 0., 0., 1.];
fn read_gltf(b: &[u8], beside: &dyn Fn(&str) -> Res<Vec<u8>>) -> Res<Mesh> {
    let (mut json, mut chunk) = (b, None);
    if b.starts_with(b"glTF") {
        let n = number(b, 12, "uint", false)? as usize;
        json = b.get(20..20 + n).ok_or("This model is cut short.")?;
        chunk = b.get(28 + n..);
    }
    let j: Value = serde_json::from_slice(json).map_err(|_| "This glTF file is damaged.")?;
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    if list(&j["extensionsRequired"]).iter().any(|x| x.as_str().is_some_and(|x| ["draco", "meshopt", "quantization"].iter().any(|k| x.contains(k)))) {
        return Err("This model is compressed in a way this can't read. Export it again without compression.".into());
    }
    let mut buffers = vec![];
    for x in list(&j["buffers"]) {
        buffers.push(match x["uri"].as_str() {
            None => chunk.ok_or("This model's data is missing.")?.to_vec(),
            Some(u) if u.starts_with("data:") => { use base64::Engine; base64::engine::general_purpose::STANDARD.decode(u.split_once(',').ok_or("This model's data is missing.")?.1).map_err(|_| "This glTF file is damaged.")? }
            Some(u) => beside(u)?,
        });
    }
    let get = |v: &Value, n: usize| v[n].clone();
    let numbers = |i: &Value, width: usize| -> Res<Vec<f64>> {
        let a = get(&j["accessors"], i.as_u64().unwrap_or(u64::MAX) as usize);
        let (Some(v), None) = (a["bufferView"].as_u64(), a.get("sparse")) else { return Err("This model stores its shape in a way this can't read.".into()) };
        let v = get(&j["bufferViews"], v as usize);
        let kind = match a["componentType"].as_u64() { Some(5120) => "char", Some(5121) => "uchar", Some(5122) => "short", Some(5123) => "ushort", Some(5125) => "uint", _ => "float" };
        let size = size_of(kind)?;
        let int = |x: &Value| x.as_u64().unwrap_or(0) as usize;
        let data = buffers.get(int(&v["buffer"])).ok_or("This model's data is missing.")?;
        let (step, from) = (v["byteStride"].as_u64().map(|x| x as usize).unwrap_or(size * width), int(&v["byteOffset"]) + int(&a["byteOffset"]));
        (0..int(&a["count"])).flat_map(|n| (0..width).map(move |k| (n, k))).map(|(n, k)| number(data, from + n * step + k * size, kind, false)).collect()
    };
    let local = |n: &Value| -> Matrix {
        let f = |v: &Value, or: &[f64]| -> Vec<f64> { v.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.)).collect::<Vec<_>>()).filter(|a| a.len() == or.len()).unwrap_or(or.to_vec()) };
        if n["matrix"].is_array() { return f(&n["matrix"], &SAME).try_into().unwrap_or(SAME) }
        let (r, s, t) = (f(&n["rotation"], &[0., 0., 0., 1.]), f(&n["scale"], &[1., 1., 1.]), f(&n["translation"], &[0., 0., 0.]));
        let (x, y, z, w) = (r[0], r[1], r[2], r[3]);
        [(1. - 2. * (y * y + z * z)) * s[0], 2. * (x * y + z * w) * s[0], 2. * (x * z - y * w) * s[0], 0., 2. * (x * y - z * w) * s[1], (1. - 2. * (x * x + z * z)) * s[1], 2. * (y * z + x * w) * s[1], 0.,
         2. * (x * z + y * w) * s[2], 2. * (y * z - x * w) * s[2], (1. - 2. * (x * x + y * y)) * s[2], 0., t[0], t[1], t[2], 1.]
    };
    let nodes = list(&j["nodes"]);
    let mut out = Mesh::default();
    let inside: Vec<Value> = nodes.iter().flat_map(|n| list(&n["children"])).collect();
    let roots = get(&j["scenes"], j["scene"].as_u64().unwrap_or(0) as usize)["nodes"].as_array().cloned().unwrap_or_else(|| (0..nodes.len()).map(|i| json!(i)).filter(|i| !inside.contains(i)).collect());
    let mut todo: Vec<(Value, Matrix, u8)> = roots.into_iter().map(|r| (r, FROM_GLTF, 0)).collect();
    while let Some((i, m, depth)) = todo.pop() {
        let Some(n) = nodes.get(i.as_u64().unwrap_or(u64::MAX) as usize).filter(|_| depth < 100) else { continue };
        let here = times(&m, &local(n));
        if let Some(k) = n["mesh"].as_u64() {
            for p in list(&get(&j["meshes"], k as usize)["primitives"]) {
                let mode = p["mode"].as_u64().unwrap_or(4);
                if mode < 4 || p["attributes"]["POSITION"].is_null() { continue } // points and lines
                let points: Vec<P> = numbers(&p["attributes"]["POSITION"], 3)?.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
                let order: Vec<u32> = if p["indices"].is_null() { (0..points.len() as u32).collect() } else { numbers(&p["indices"], 1)?.iter().map(|&x| x as u32).collect() };
                let faces = match mode {
                    4 => order.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect(),
                    6 => { let mut f = vec![]; fan(&mut f, &order); f }
                    _ => (2..order.len()).map(|k| if k % 2 == 1 { [order[k - 2], order[k], order[k - 1]] } else { [order[k - 2], order[k - 1], order[k]] }).collect(),
                };
                place(&mut out, &Mesh { points, faces }, &here);
            }
        }
        todo.extend(list(&n["children"]).into_iter().map(|c| (c, here, depth + 1)));
    }
    Ok(out)
}
/// What venus-cad hands over: a count and 3 doubles a point, then a count and 3 numbers a triangle.
fn read_raw(b: &[u8]) -> Res<Mesh> {
    let n = number(b, 0, "uint", false)? as usize;
    let points = b.get(4..4 + n * 24).ok_or("This model is cut short.")?.chunks_exact(24).map(|c| std::array::from_fn(|k| f64::from_le_bytes(c[k * 8..k * 8 + 8].try_into().unwrap()))).collect();
    let faces = b.get(8 + n * 24..).ok_or("This model is cut short.")?.chunks_exact(12).map(|c| std::array::from_fn(|k| u32::from_le_bytes(c[k * 4..k * 4 + 4].try_into().unwrap()))).collect();
    Ok(Mesh { points, faces })
}
pub fn read(kind: &str, b: &[u8], beside: &dyn Fn(&str) -> Res<Vec<u8>>) -> Res<Mesh> {
    weld(match kind { "stl" => read_stl(b), "obj" => read_obj(b), "off" => read_off(b)?, "ply" => read_ply(b)?, "3mf" => read_3mf(b)?, "glb" | "gltf" => read_gltf(b, beside)?, "raw" => read_raw(b)?, _ => return Err(format!("Can't read {} models.", kind.to_uppercase())) })
}

// ---- writing ----

fn n(x: f64) -> String { let s = format!("{x:.6}"); let s = s.trim_end_matches('0').trim_end_matches('.'); if s == "-0" { "0".into() } else { s.into() } }
fn minus(a: P, b: P) -> P { std::array::from_fn(|i| a[i] - b[i]) }
fn unit(a: P) -> P { let l = a.iter().map(|x| x * x).sum::<f64>().sqrt(); if l > 0. { a.map(|x| x / l) } else { a } }
fn cross(u: P, w: P) -> P { [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]] }
impl Mesh {
    fn corners(&self, f: &[u32; 3]) -> [P; 3] { f.map(|i| self.points[i as usize]) }
    fn normal(&self, f: &[u32; 3]) -> P { let [a, b, c] = self.corners(f); unit(cross(minus(b, a), minus(c, a))) }
}
fn write_stl(m: &Mesh) -> Vec<u8> {
    let mut o = vec![0u8; 80];
    o[..23].copy_from_slice(b"Binary STL, millimetres");
    o.extend((m.faces.len() as u32).to_le_bytes());
    for f in &m.faces { for p in std::iter::once(m.normal(f)).chain(m.corners(f)) { for x in p { o.extend((x as f32).to_le_bytes()) } } o.extend([0, 0]) }
    o
}
fn write_ply(m: &Mesh) -> Vec<u8> {
    let mut o = format!("ply\nformat binary_little_endian 1.0\ncomment millimetres\nelement vertex {}\nproperty float x\nproperty float y\nproperty float z\nelement face {}\nproperty list uchar int vertex_indices\nend_header\n", m.points.len(), m.faces.len()).into_bytes();
    for x in m.points.iter().flatten() { o.extend((*x as f32).to_le_bytes()) }
    for f in &m.faces { o.push(3); for i in f { o.extend(i.to_le_bytes()) } }
    o
}
fn write_3mf(m: &Mesh) -> Res<Vec<u8>> {
    let mut x = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"millimeter\" xml:lang=\"en-US\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\"><resources><object id=\"1\" type=\"model\"><mesh><vertices>\n");
    for p in &m.points { let _ = writeln!(x, "<vertex x=\"{}\" y=\"{}\" z=\"{}\"/>", n(p[0]), n(p[1]), n(p[2])); }
    x += "</vertices><triangles>\n";
    for f in &m.faces { let _ = writeln!(x, "<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>", f[0], f[1], f[2]); }
    x += "</triangles></mesh></object></resources><build><item objectid=\"1\"/></build></model>";
    let mut z = zip::ZipWriter::new(Cursor::new(vec![]));
    let head = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>";
    for (name, body) in [
        ("[Content_Types].xml", format!("{head}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/></Types>")),
        ("_rels/.rels", format!("{head}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Target=\"/3D/3dmodel.model\" Id=\"rel0\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/></Relationships>")),
        ("3D/3dmodel.model", x),
    ] {
        z.start_file(name, zip::write::SimpleFileOptions::default()).and_then(|_| Ok(z.write_all(body.as_bytes())?)).map_err(|e| e.to_string())?;
    }
    Ok(z.finish().map_err(|e| e.to_string())?.into_inner())
}
fn write_glb(m: &Mesh) -> Vec<u8> {
    // Each triangle has corners of its own, so its faces look flat rather than smoothed over the edges.
    let turn = |p: P, s: f64| [(p[0] / s) as f32, (p[2] / s) as f32, (-p[1] / s) as f32];
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    let (mut bin, count) = (vec![], m.faces.len() * 3);
    for p in m.faces.iter().flat_map(|f| m.corners(f)) { for (k, x) in turn(p, 1000.).into_iter().enumerate() { lo[k] = lo[k].min(x); hi[k] = hi[k].max(x); bin.extend(x.to_le_bytes()) } }
    for f in &m.faces { let u = turn(m.normal(f), 1.); for _ in 0..3 { for x in u { bin.extend(x.to_le_bytes()) } } }
    let mut j = json!({
        "asset": { "version": "2.0", "generator": "Venus" }, "scene": 0, "scenes": [{ "nodes": [0] }], "nodes": [{ "mesh": 0 }],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0, "NORMAL": 1 }, "material": 0 }] }],
        "materials": [{ "pbrMetallicRoughness": { "baseColorFactor": [0.8, 0.8, 0.8, 1.0], "metallicFactor": 0.0, "roughnessFactor": 0.7 } }],
        "accessors": [{ "bufferView": 0, "componentType": 5126, "count": count, "type": "VEC3", "min": lo, "max": hi }, { "bufferView": 1, "componentType": 5126, "count": count, "type": "VEC3" }],
        "bufferViews": [{ "buffer": 0, "byteOffset": 0, "byteLength": count * 12, "target": 34962 }, { "buffer": 0, "byteOffset": count * 12, "byteLength": count * 12, "target": 34962 }],
        "buffers": [{ "byteLength": bin.len() }],
    }).to_string();
    while j.len() % 4 > 0 { j.push(' ') }
    let mut o = vec![];
    for x in [0x46546c67, 2, (28 + j.len() + bin.len()) as u32, j.len() as u32, 0x4e4f534a] { o.extend(u32::to_le_bytes(x)) }
    o.extend(j.as_bytes());
    for x in [bin.len() as u32, 0x004e4942] { o.extend(x.to_le_bytes()) }
    o.extend(bin);
    o
}
/// The oldest and plainest DXF, which every CAD program reads: a 3DFACE for each triangle.
fn write_dxf(m: &Mesh) -> String {
    let mut o = String::from("0\nSECTION\n2\nENTITIES\n");
    for f in &m.faces {
        o += "0\n3DFACE\n8\n0\n";
        let c = m.corners(f);
        for (i, p) in [c[0], c[1], c[2], c[2]].iter().enumerate() { for (axis, x) in p.iter().enumerate() { let _ = writeln!(o, "{}\n{}", (axis + 1) * 10 + i, n(*x)); } }
    }
    o + "0\nENDSEC\n0\nEOF\n"
}
/// A STEP solid with a flat face for each triangle. CAD programs open it, but curves are facets, not true curves.
fn write_step(m: &Mesh, name: &str) -> Res<String> {
    if m.faces.len() > STEP_LIMIT { return Err(format!("This model has {} triangles, too many for a CAD file that programs could open. Simplify it to under {STEP_LIMIT} first.", m.faces.len())) }
    let (mut out, mut last) = (String::new(), 0u32);
    let mut add = |x: String| { last += 1; let _ = writeln!(out, "#{last}={x};"); last };
    let f = |x: f64| { let s = n(x); if s.contains('.') { s } else { s + "." } };
    let xyz = |p: P| format!("({},{},{})", f(p[0]), f(p[1]), f(p[2]));
    let safe: String = name.chars().map(|c| if c.is_ascii_graphic() && !matches!(c, '\'' | '\\') || c == ' ' { c } else { '_' }).collect();
    let app = add("APPLICATION_CONTEXT('automotive design')".into());
    add(format!("APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#{app})"));
    let ctx = add(format!("PRODUCT_CONTEXT('',#{app},'mechanical')"));
    let product = add(format!("PRODUCT('{safe}','{safe}','',(#{ctx}))"));
    add(format!("PRODUCT_RELATED_PRODUCT_CATEGORY('part',$,(#{product}))"));
    let form = add(format!("PRODUCT_DEFINITION_FORMATION('','',#{product})"));
    let dc = add(format!("PRODUCT_DEFINITION_CONTEXT('part definition',#{app},'design')"));
    let def = add(format!("PRODUCT_DEFINITION('design','',#{form},#{dc})"));
    let shape = add(format!("PRODUCT_DEFINITION_SHAPE('','',#{def})"));
    let mm = add("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))".into());
    let rad = add("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))".into());
    let sr = add("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())".into());
    let fuzz = add(format!("UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-04),#{mm},'distance_accuracy_value','')"));
    let world = add(format!("(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{fuzz}))GLOBAL_UNIT_ASSIGNED_CONTEXT((#{mm},#{rad},#{sr}))REPRESENTATION_CONTEXT('',''))"));
    let places: Vec<u32> = m.points.iter().map(|p| add(format!("CARTESIAN_POINT('',{})", xyz(*p)))).collect();
    let ends: Vec<u32> = places.iter().map(|p| add(format!("VERTEX_POINT('',#{p})"))).collect();
    // Neighbouring triangles share the edge between them; that's what makes it one solid rather than loose faces.
    let mut edges: HashMap<(u32, u32), (u32, u8)> = HashMap::new();
    let mut faces = vec![];
    for t in &m.faces {
        let up = m.normal(t);
        if up == [0.; 3] || up.iter().any(|x| x.is_nan()) { continue } // no area
        let mut loop_ = vec![];
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            let (lo, hi) = (a.min(b), a.max(b));
            let e = edges.entry((lo, hi)).or_insert_with(|| {
                let d = add(format!("DIRECTION('',{})", xyz(unit(minus(m.points[hi as usize], m.points[lo as usize])))));
                let v = add(format!("VECTOR('',#{d},1.)"));
                let l = add(format!("LINE('',#{},#{v})", places[lo as usize]));
                (add(format!("EDGE_CURVE('',#{},#{},#{l},.T.)", ends[lo as usize], ends[hi as usize])), 0)
            });
            e.1 = e.1.saturating_add(1);
            loop_.push(add(format!("ORIENTED_EDGE('',*,*,#{},{})", e.0, if a < b { ".T." } else { ".F." })));
        }
        let l = add(format!("EDGE_LOOP('',(#{},#{},#{}))", loop_[0], loop_[1], loop_[2]));
        let [a, b, _] = m.corners(t);
        let (z, x) = (add(format!("DIRECTION('',{})", xyz(up))), add(format!("DIRECTION('',{})", xyz(unit(minus(b, a))))));
        let ax = add(format!("AXIS2_PLACEMENT_3D('',#{},#{z},#{x})", places[t[0] as usize]));
        let plane = add(format!("PLANE('',#{ax})"));
        let bound = add(format!("FACE_OUTER_BOUND('',#{l},.T.)"));
        faces.push(format!("#{}", add(format!("ADVANCED_FACE('',(#{bound}),#{plane},.T.)"))));
    }
    let (o, z, x) = (add("CARTESIAN_POINT('',(0.,0.,0.))".into()), add("DIRECTION('',(0.,0.,1.))".into()), add("DIRECTION('',(1.,0.,0.))".into()));
    let origin = add(format!("AXIS2_PLACEMENT_3D('',#{o},#{z},#{x})"));
    let list = faces.join(",");
    let body = if edges.values().all(|e| e.1 == 2) {
        let s = add(format!("CLOSED_SHELL('',({list}))"));
        let b = add(format!("MANIFOLD_SOLID_BREP('{safe}',#{s})"));
        add(format!("ADVANCED_BREP_SHAPE_REPRESENTATION('',(#{origin},#{b}),#{world})"))
    } else {
        let s = add(format!("OPEN_SHELL('',({list}))"));
        let b = add(format!("SHELL_BASED_SURFACE_MODEL('{safe}',(#{s}))"));
        add(format!("MANIFOLD_SURFACE_SHAPE_REPRESENTATION('',(#{origin},#{b}),#{world})"))
    };
    add(format!("SHAPE_DEFINITION_REPRESENTATION(#{shape},#{body})"));
    Ok(format!("ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('faceted model'),'2;1');\nFILE_NAME('{safe}','',(''),(''),'Venus','Venus','');\nFILE_SCHEMA(('AUTOMOTIVE_DESIGN {{ 1 0 10303 214 1 1 1 1 }}'));\nENDSEC;\nDATA;\n{out}ENDSEC;\nEND-ISO-10303-21;\n"))
}
pub fn write(kind: &str, m: &Mesh, name: &str) -> Res<Vec<u8>> {
    let lines = |head: String, points: &str, faces: &dyn Fn(&[u32; 3]) -> String| {
        let mut o = head;
        for p in &m.points { let _ = writeln!(o, "{points}{} {} {}", n(p[0]), n(p[1]), n(p[2])); }
        for f in &m.faces { let _ = writeln!(o, "{}", faces(f)); }
        o.into_bytes()
    };
    Ok(match kind {
        "stl" => write_stl(m), "ply" => write_ply(m), "3mf" => write_3mf(m)?, "glb" => write_glb(m), "dxf" => write_dxf(m).into_bytes(), "step" => write_step(m, name)?.into_bytes(),
        "obj" => lines("# millimetres\n".into(), "v ", &|f| format!("f {} {} {}", f[0] + 1, f[1] + 1, f[2] + 1)),
        "off" => lines(format!("OFF\n{} {} 0\n", m.points.len(), m.faces.len()), "", &|f| format!("3 {} {} {}", f[0], f[1], f[2])),
        _ => return Err(format!("Can't save {} models.", kind.to_uppercase())),
    })
}

#[cfg(test)]
#[derive(Debug)]
pub struct Measure { pub lo: P, pub hi: P, pub volume: f64, pub triangles: usize }
#[cfg(test)]
pub fn measure(m: &Mesh) -> Measure {
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in &m.points { for k in 0..3 { lo[k] = lo[k].min(p[k]); hi[k] = hi[k].max(p[k]) } }
    let volume = m.faces.iter().map(|f| { let [a, b, c] = m.corners(f); let x = cross(b, c); (a[0] * x[0] + a[1] * x[1] + a[2] * x[2]) / 6. }).sum();
    Measure { lo, hi, volume, triangles: m.faces.len() }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn none(_: &str) -> Res<Vec<u8>> { Err("no file beside it".into()) }
    fn get(kind: &str, b: &[u8]) -> Res<Mesh> { read(kind, b, &none) }
    /// 10 × 20 × 30 with a corner away from the origin, so a flipped or swapped axis shows
    pub fn cube() -> Mesh {
        let points = [[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 0], [0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]].iter().map(|p| [5. + p[0] as f64 * 10., -3. + p[1] as f64 * 20., 2. + p[2] as f64 * 30.]).collect();
        let mut faces = vec![];
        for q in [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]] { fan(&mut faces, &q) }
        Mesh { points, faces }
    }
    fn same(m: &Mesh, what: &str) {
        let a = measure(m);
        for (x, y) in a.lo.iter().chain(&a.hi).zip([5., -3., 2., 15., 17., 32.]) { assert!((x - y).abs() < 0.01, "{what}: {a:?}") }
        assert!((a.volume - 6000.).abs() < 1., "{what}: volume {}", a.volume); // negative if it were inside out
        assert_eq!(a.triangles, 12, "{what}");
    }
    #[test]
    fn every_type_to_every_other() {
        let all = ["stl", "obj", "3mf", "ply", "glb", "off"];
        for a in all { let m = get(a, &write(a, &cube(), "x").unwrap()).unwrap(); same(&m, a); for b in all { same(&get(b, &write(b, &m, "x").unwrap()).unwrap(), &format!("{a} to {b}")) } }
    }
    #[test]
    fn other_ways_the_same_files_are_written() {
        let c = cube();
        let v = |i: u32| { let p = c.points[i as usize]; format!("{} {} {}", p[0], p[1], p[2]) };
        let mut s = String::from("solid box\n");
        for f in &c.faces { s += &format!("facet normal 0 0 0\nouter loop\nvertex {}\nvertex {}\nvertex {}\nendloop\nendfacet\n", v(f[0]), v(f[1]), v(f[2])) }
        same(&get("stl", s.as_bytes()).unwrap(), "text STL");
        let mut b = write_stl(&c);
        b[..5].copy_from_slice(b"solid");
        same(&get("stl", &b).unwrap(), "binary STL that starts like text");
        let pts: String = (0..8).map(|i| format!("v {}\n", v(i))).collect();
        same(&get("obj", (pts.clone() + "f 1/1/1 4/1/1 3/1/1 2/1/1\nf 5//1 6//1 7//1 8//1\nf -8 -7 -3 -4\nf 2 3 7 \\\n 6\nf 3 4 8 7\nf 4 1 5 8\n").as_bytes()).unwrap(), "OBJ with quads");
        let pts: String = (0..8).map(|i| v(i) + "\n").collect();
        let quads = "4 0 3 2 1\n4 4 5 6 7\n4 0 1 5 4\n4 1 2 6 5\n4 2 3 7 6\n4 3 0 4 7\n";
        same(&get("off", format!("OFF # box\n8 6 0\n{pts}{}", quads.replace('\n', " 255 0 0\n")).as_bytes()).unwrap(), "OFF with colours");
        same(&get("ply", format!("ply\nformat ascii 1.0\nelement vertex 8\nproperty float x\nproperty float y\nproperty float z\nelement face 6\nproperty list uchar int vertex_index\nend_header\n{pts}{quads}").as_bytes()).unwrap(), "text PLY");
    }
    #[test]
    fn moved_and_mirrored_parts_land_in_place_right_side_out() {
        let g = write_glb(&cube());
        let n = u32::from_le_bytes(g[12..16].try_into().unwrap()) as usize;
        let mut j: Value = serde_json::from_slice(&g[20..20 + n]).unwrap();
        j["buffers"][0]["uri"] = "box.bin".into();
        j["nodes"] = json!([{ "children": [1], "translation": [1, 0, 0] }, { "mesh": 0, "scale": [-1, 1, 1] }]);
        let m = measure(&read("gltf", j.to_string().as_bytes(), &|f| { assert_eq!(f, "box.bin"); Ok(g[28 + n..].to_vec()) }).unwrap());
        assert!((m.lo[0] - 985.).abs() < 0.01 && (m.volume - 6000.).abs() < 1., "{m:?}");
        // 3MF: a part in inches, used inside another object, moved 1 inch up
        let x = String::from_utf8({ let mut z = zip::ZipArchive::new(Cursor::new(write_3mf(&cube()).unwrap())).unwrap(); let mut v = vec![]; z.by_name("3D/3dmodel.model").unwrap().read_to_end(&mut v).unwrap(); v }).unwrap();
        let x = x.replace("\"millimeter\"", "\"inch\"").replace("</object></resources><build><item objectid=\"1\"/>", "</object><object id=\"2\"><components><component objectid=\"1\" transform=\"1 0 0 0 1 0 0 0 1 0 0 1\"/></components></object></resources><build><item objectid=\"2\"/>");
        let mut z = zip::ZipWriter::new(Cursor::new(vec![]));
        z.start_file("3D/other.model", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(x.as_bytes()).unwrap();
        let m = measure(&get("3mf", &z.finish().unwrap().into_inner()).unwrap());
        assert!((m.lo[2] - 3. * 25.4).abs() < 0.01 && (m.hi[0] - 15. * 25.4).abs() < 0.01, "{m:?}");
    }
    #[test]
    fn broken_files_say_so_and_never_crash() {
        assert!(get("stl", b"hello").err().unwrap().contains("no 3D shape"));
        assert!(get("3mf", b"hello").err().unwrap().contains("damaged"));
        for kind in ["stl", "obj", "3mf", "ply", "glb", "off"] {
            let good = write(kind, &cube(), "x").unwrap();
            for cut in (0..good.len()).step_by(7) { let _ = get(kind, &good[..cut]); let mut b = good.clone(); b[cut] ^= 0xff; let _ = get(kind, &b); }
        }
        let big = Mesh { points: cube().points, faces: vec![[0, 1, 2]; STEP_LIMIT + 1] };
        assert!(write("step", &big, "x").err().unwrap().contains("too many"));
        assert_eq!(write_dxf(&cube()).matches("3DFACE").count(), 12);
    }
}
