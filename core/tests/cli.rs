//! The real program, end to end. Needs the helpers: VENUS_HELPERS=folder cargo test
use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Dir { let p = std::env::temp_dir().join(format!("venus test {name} {}", std::process::id())); let _ = fs::remove_dir_all(&p); fs::create_dir(&p).unwrap(); Dir(p) } // a space, as real folders have
    fn at(&self, n: &str) -> PathBuf { self.0.join(n) }
    fn names(&self) -> Vec<String> { let mut l: Vec<_> = fs::read_dir(&self.0).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect(); l.sort(); l }
}
impl Drop for Dir { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }
fn venus(args: &[&dyn AsRef<std::ffi::OsStr>]) -> Output { let mut c = Command::new(env!("CARGO_BIN_EXE_venus")); for a in args { c.arg(a); } c.stdin(Stdio::null()).output().unwrap() }
fn ok(args: &[&dyn AsRef<std::ffi::OsStr>]) -> String { let o = venus(args); assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr)); String::from_utf8(o.stdout).unwrap().trim_end().into() }
fn fails(args: &[&dyn AsRef<std::ffi::OsStr>]) -> String { let o = venus(args); assert!(!o.status.success()); String::from_utf8(o.stderr).unwrap().trim_end().into() }
fn helper(n: &str) -> Option<PathBuf> { let p = Path::new(&std::env::var_os("VENUS_HELPERS")?).join(n); assert!(p.exists(), "{} is missing", p.display()); Some(p) }
fn help(a: &[&dyn AsRef<std::ffi::OsStr>]) -> String { let mut c = Command::new(helper("venus-image").unwrap()); for x in a { c.arg(x); } String::from_utf8(c.output().unwrap().stdout).unwrap().trim().into() }
/// Width, height, and the colour at a point (0–1 across and down).
struct Look { w: usize, h: usize, b: Vec<u8> }
fn look(d: &Dir, f: &Path) -> Look {
    let s = help(&[&"size", &f]);
    let (w, h) = s.split_once(' ').unwrap_or_else(|| panic!("no size for {}", f.display()));
    let raw = d.at("look.rgba");
    help(&[&"rgba", &f, &raw, &w, &h]);
    let b = fs::read(&raw).unwrap();
    fs::remove_file(raw).unwrap();
    Look { w: w.parse().unwrap(), h: h.parse().unwrap(), b }
}
impl Look {
    fn at(&self, x: f64, y: f64) -> &[u8] { let i = ((y * (self.h - 1) as f64) as usize * self.w + (x * (self.w - 1) as f64) as usize) * 4; &self.b[i..i + 4] }
    fn is(&self, x: f64, y: f64, c: [u8; 4]) -> bool { self.at(x, y).iter().zip(c).all(|(a, b)| a.abs_diff(b) <= 32) }
}
const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const WHITE: [u8; 4] = [255; 4];
/// Red top left, blue bottom right, see-through elsewhere
fn art(d: &Dir) -> PathBuf { fs::write(d.at("art.svg"), r##"<svg xmlns="http://www.w3.org/2000/svg" width="300" height="200"><rect width="150" height="100" fill="#f00"/><rect x="150" y="100" width="150" height="100" fill="#00f"/></svg>"##).unwrap(); d.at("art.svg") }
fn size(p: &Path) -> u64 { fs::metadata(p).unwrap().len() }

#[test]
fn images_to_every_type() {
    if helper("venus-image").is_none() { return }
    let d = Dir::new("images");
    let png = PathBuf::from(ok(&[&art(&d), &"--to", &"png"]));
    let p = look(&d, &png);
    assert!(p.w == 1024 && p.h.abs_diff(683) < 2 && p.is(0.2, 0.2, RED) && p.is(0.8, 0.8, BLUE) && p.at(0.8, 0.2)[3] == 0);
    let can = help(&[&"formats"]);
    println!("saves: {can}");
    for f in ["jpg", "webp", "heic", "avif", "tiff", "gif", "bmp"] {
        if f != "webp" && !can.split(' ').any(|c| c == f) { println!("{f} skipped"); continue }
        let out = PathBuf::from(ok(&[&png, &"-t", &f]));
        assert_eq!(out, d.at(&format!("art.{f}")));
        let o = look(&d, &out);
        assert!(o.w == p.w && o.h == p.h && o.is(0.2, 0.2, RED) && o.is(0.8, 0.8, BLUE), "{f}");
        if f == "jpg" || f == "bmp" { assert!(o.is(0.8, 0.2, WHITE), "{f}: see-through turns white") }
        if f == "webp" { assert_eq!(o.at(0.8, 0.2)[3], 0) }
        println!("{f} fine");
    }
    assert!(ok(&[&d.at("art.webp"), &"--to", &"jpg"]).ends_with("art 2.jpg"));
    // A photo stored on its side, with a note to turn it (as phones do)
    let jpg = fs::read(d.at("art.jpg")).unwrap();
    let mut rest = &jpg[2..];
    while rest[0] == 0xff && matches!(rest[1], 0xe0 | 0xe1) { rest = &rest[2 + u16::from_be_bytes([rest[2], rest[3]]) as usize..] } // its own header would win
    let exif = [0xff, 0xe1, 0, 0x22, 0x45, 0x78, 0x69, 0x66, 0, 0, 0x4d, 0x4d, 0, 0x2a, 0, 0, 0, 8, 0, 1, 1, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0, 0, 0, 0, 0];
    fs::write(d.at("phone.jpg"), [&jpg[..2], &exif, rest].concat()).unwrap();
    for f in ["png", "webp"] { let o = look(&d, Path::new(&ok(&[&d.at("phone.jpg"), &"--to", &f]))); assert!(o.w == p.h && o.h == p.w && o.is(0.8, 0.2, RED) && o.is(0.2, 0.8, BLUE), "{f} upright") }
    // PDFs
    let pdf = ok(&[&"combine", &d.at("phone.jpg"), &png, &d.at("art.jpg")]);
    assert!(pdf.ends_with("phone.pdf") && help(&[&"pages", &pdf]) == "3");
    let pages = ok(&[&pdf, &"--to", &"png"]);
    assert_eq!(pages.lines().map(|l| Path::new(l).file_name().unwrap().to_str().unwrap()).collect::<Vec<_>>(), ["phone 01.png", "phone 02.png", "phone 03.png"]);
    if cfg!(target_os = "macos") { let o = look(&d, &d.at("phone 01.png")); assert!(o.h > o.w && o.is(0.8, 0.2, RED) && o.is(0.2, 0.8, BLUE)) }
}
#[test]
fn resizing() {
    if helper("venus-image").is_none() { return }
    let d = Dir::new("resize");
    // Something with detail in it, so its file size matters
    let (w, h) = (1600usize, 1200usize);
    let mut bmp = vec![0u8; 54];
    bmp[..2].copy_from_slice(b"BM");
    for (at, v) in [(2, 54 + w * h * 3), (10, 54), (14, 40), (18, w), (22, h), (26, 1 | 24 << 16)] { bmp[at..at + 4].copy_from_slice(&(v as u32).to_le_bytes()) }
    let mut n = 7u32;
    for y in 0..h { for x in 0..w { n = n.wrapping_mul(1664525).wrapping_add(1013904223); let k = (n >> 27) as usize; bmp.extend([(x * 200 / w + k) as u8, (y * 200 / h + k) as u8, ((x / 80 + y / 80) % 2 * 150 + k) as u8]) } }
    fs::write(d.at("photo.bmp"), bmp).unwrap();
    let jpg = PathBuf::from(ok(&[&d.at("photo.bmp"), &"--to", &"jpg"]));
    println!("jpg is {} bytes", size(&jpg));
    for (s, name, dims) in [("50%", "photo 800x600.jpg", (800, 600)), ("400", "photo 400x300.jpg", (400, 300)), ("300h", "photo 400x300 2.jpg", (400, 300)), ("500x500", "photo 500x375.jpg", (500, 375))] {
        let out = ok(&[&"resize", &jpg, &s]);
        assert!(out.ends_with(name), "{out}");
        let o = look(&d, Path::new(&out));
        assert_eq!((o.w, o.h), dims);
    }
    for (to, limit) in [("jpg", 100_000), ("webp", 60_000), ("png", 300_000)] {
        let out = PathBuf::from(ok(&[&d.at("photo.bmp"), &"--to", &to, &"--size", &format!("{limit}k").replace("000k", "KB")]));
        let (b, o) = (size(&out), look(&d, &out));
        println!("{to} under {limit}: {b} bytes, {}x{} ({})", o.w, o.h, out.file_name().unwrap().to_string_lossy());
        assert!(b <= limit && b > limit / 2 && (o.w * 3).abs_diff(o.h * 4) <= 8);
    }
    assert!(fails(&[&"resize", &jpg, &"50MB"]).contains("already under"));
}
#[test]
fn documents() {
    if helper("venus-image").is_none() { return }
    let d = Dir::new("docs");
    fs::write(d.at("notes.txt"), (1..=150).map(|n| format!("Line {n} of some notes — café.\n")).collect::<String>()).unwrap();
    help(&[&"text-pdf", &d.at("notes.txt"), &d.at("plain.pdf")]);
    assert!(help(&[&"pages", &d.at("plain.pdf")]).parse::<u32>().unwrap() >= 2);
    if !cfg!(target_os = "macos") { return }
    let page = look(&d, Path::new(ok(&[&d.at("plain.pdf"), &"--to", &"png"]).lines().next().unwrap()));
    let ink = (0..500).flat_map(|y| (0..100).map(move |x| (x, y))).filter(|(x, y)| page.at(*x as f64 / 200., *y as f64 / 500.)[0] < 128).count();
    assert!(ink > 50, "{ink}");
    Command::new("/usr/bin/textutil").args(["-convert", "docx"]).arg(d.at("notes.txt")).arg("-output").arg(d.at("report.docx")).status().unwrap();
    let pdf = ok(&[&d.at("report.docx"), &"--to", &"pdf"]);
    assert!(pdf.ends_with("report.pdf") && help(&[&"pages", &pdf]).parse::<u32>().unwrap() >= 2);
}
/// A cylinder standing on its end, as a real solid with a true curve: made here from a STEP file.
#[test]
fn cad_and_3d() {
    if helper("venus-cad").is_none() { return }
    let d = Dir::new("cad");
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/part.step");
    fs::copy(&src, d.at("part.step")).unwrap();
    let bounds = |stl: &Path| {
        let b = fs::read(stl).unwrap();
        let n = u32::from_le_bytes(b[80..84].try_into().unwrap()) as usize;
        let (mut lo, mut hi, mut volume) = ([f32::MAX; 3], [f32::MIN; 3], 0f64);
        for t in b[84..].chunks_exact(50) {
            let p: Vec<[f32; 3]> = (1..4).map(|c| std::array::from_fn(|k| f32::from_le_bytes(t[c * 12 + k * 4..c * 12 + k * 4 + 4].try_into().unwrap()))).collect();
            for q in &p { for k in 0..3 { lo[k] = lo[k].min(q[k]); hi[k] = hi[k].max(q[k]) } }
            let [a, b, c] = [p[0], p[1], p[2]].map(|v| v.map(|x| x as f64));
            volume += (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.;
        }
        (n, [0, 1, 2].map(|k| (hi[k] - lo[k]) as f64), volume)
    };
    let stl = PathBuf::from(ok(&[&d.at("part.step"), &"--to", &"stl"]));
    let (n, dims, volume) = bounds(&stl);
    println!("part: {n} triangles, {dims:?} mm, {volume} mm³");
    assert!(n > 20 && volume > 0.);
    let same = |what: &str, f: &Path, by: f64| { let (n, s, v) = bounds(f); assert!((v / volume - 1.).abs() < by && s.iter().zip(dims).all(|(a, b)| (a - b).abs() < b * by), "{what}: {n} {s:?} {v}"); n };
    for cad in ["iges", "brep"] { // and back, with the curves still curves
        let f = PathBuf::from(ok(&[&d.at("part.step"), &"--to", &cad]));
        let back = PathBuf::from(ok(&[&f, &"--to", &"step"]));
        assert!(fs::read_to_string(&back).unwrap().contains("CYLINDRICAL_SURFACE") || cad == "iges" && fs::read_to_string(&back).unwrap().contains("SURFACE"), "{cad} lost its curves");
        same(cad, Path::new(&ok(&[&back, &"--to", &"stl"])), 0.01);
    }
    for f in ["3mf", "obj", "glb", "ply", "off", "step", "iges", "brep"] { // from triangles
        let out = PathBuf::from(ok(&[&stl, &"--to", &f]));
        same(f, Path::new(&ok(&[&out, &"--to", &"stl"])), 0.01);
    }
    assert!(ok(&[&stl, &"--to", &"dxf"]).ends_with("part.dxf"));
    fs::write(d.at("bad.step"), "hello").unwrap();
    assert_eq!(fails(&[&d.at("bad.step"), &"--to", &"stl"]), "Couldn't read this CAD file.");
}
#[test]
fn text_and_time() {
    assert_eq!(ok(&[&"case", &"snake", &"Hello big World"]), "hello_big_world");
    let mut c = Command::new(env!("CARGO_BIN_EXE_venus")).args(["case", "camel"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    c.stdin.take().unwrap().write_all("one two\nthree four".as_bytes()).unwrap();
    assert_eq!(c.wait_with_output().unwrap().stdout, b"oneTwo\nthreeFour");
    assert_eq!(serde_json::from_str::<Value>(&ok(&[&"case", &"all", &"a b"])).unwrap()[6]["text"], "a_b");
    let v: Value = serde_json::from_str(&ok(&[&"time", &"2026-07-01 3pm Sydney to London", &"--json"])).unwrap();
    assert_eq!((v["to"][0]["time"].as_str(), v["to"][0]["place"].as_str()), (Some("6:00 am"), Some("London")));
    // With nowhere asked for: the states first, then the usual places, and with --all every zone once
    let list = |a: &[&dyn AsRef<std::ffi::OsStr>]| serde_json::from_str::<Value>(&ok(a)).unwrap()["to"].as_array().unwrap().iter().map(|r| r["zone"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let (few, every) = (list(&[&"time", &"3pm Tokyo", &"--json"]), list(&[&"time", &"3pm Tokyo", &"--json", &"--all"]));
    assert!(few.len() < 20 && every.len() > 400 && every.starts_with(&few), "{} {}", few.len(), every.len());
    assert!(few[..9].iter().filter(|z| z.starts_with("Australia/")).count() == 8, "{few:?}");
    assert_eq!(every.iter().collect::<std::collections::HashSet<_>>().len(), every.len());
    assert!(fails(&[&"time", &"3pm narnia"]).contains("narnia"));
}
#[test]
fn several_at_once() {
    let d = Dir::new("several");
    let file = |n: &str| { fs::write(d.at(n), ">x\nACGT\n").unwrap(); d.at(n) };
    let (a, b, c, zip) = (file("a.fa"), file("b.fasta"), file("c.FA"), file("d.zip"));
    let types = |l: &[&PathBuf]| -> Value { let mut w: Vec<&dyn AsRef<std::ffi::OsStr>> = vec![&"types", &"--json", &"--"]; for f in l { w.push(f) } serde_json::from_str(&ok(&w)).unwrap() };
    let same = types(&[&a, &b, &c]);
    assert!(same["mixed"].is_null() && same["types"].as_array().unwrap().iter().all(|t| t["files"].as_array().unwrap().len() == 3));
    ok(&[&a, &b, &c, &"--to", &"gb"]);
    assert_eq!(d.names().iter().filter(|n| n.ends_with(".gb")).count(), 3);
    // Something it can't read counts as another type, rather than being left out quietly
    assert!(types(&[&a, &zip])["mixed"].as_str().unwrap().contains("FA and ZIP"));
    let (jpg, pdf) = (d.at("p.jpg"), d.at("p.pdf"));
    let v = types(&[&jpg, &pdf]);
    assert!(v["mixed"].is_string() && v["together"] == true);
    assert_eq!((types(&[&jpg, &zip])["together"].clone(), types(&[&pdf])["together"].clone()), (json!(false), json!(false)));
}
#[test]
fn mistakes_leave_nothing_behind() {
    let d = Dir::new("mistakes");
    fs::write(d.at("broken.stl"), "not a model").unwrap();
    fs::write(d.at("x.zip"), "zip").unwrap();
    assert!(fails(&[&d.at("broken.stl"), &"--to", &"obj"]).contains("no 3D shape"));
    assert!(fails(&[&d.at("x.zip"), &"--to", &"pdf"]).contains("isn't a type"));
    assert!(fails(&[&d.at("broken.stl"), &"--to", &"mp3"]).contains("can't save MP3"));
    assert!(fails(&[&d.at("broken.stl"), &"--to", &"jpg"]).contains("can't be saved as JPG"));
    assert!(fails(&[&d.at("gone.png"), &"--to", &"jpg"]).contains("isn't there"));
    assert!(fails(&[&d.at("broken.stl")]).contains("To what?"));
    assert!(fails(&[&"convrt"]).contains("no command"));
    if helper("venus-image").is_some() { fs::write(d.at("broken.png"), "no").unwrap(); assert_eq!(fails(&[&d.at("broken.png"), &"--to", &"jpg"]), "Couldn't read this image."); fs::remove_file(d.at("broken.png")).unwrap() }
    // A .gltf that points outside its own folder
    fs::write(d.at("sly.gltf"), r#"{"buffers":[{"uri":"../../etc/hosts","byteLength":1}]}"#).unwrap();
    assert!(fails(&[&d.at("sly.gltf"), &"--to", &"stl"]).contains("outside its folder"));
    assert_eq!(d.names(), ["broken.stl", "sly.gltf", "x.zip"]);
}
#[test]
fn mcp() {
    let d = Dir::new("mcp");
    fs::write(d.at("t.obj"), "v 0 0 0\nv 9 0 0\nv 0 9 0\nv 0 0 9\nf 1 3 2\nf 1 2 4\nf 1 4 3\nf 2 3 4\n").unwrap();
    let mut c = Command::new(env!("CARGO_BIN_EXE_venus")).arg("mcp").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut i = c.stdin.take().unwrap();
    let call = |id: u32, name: &str, a: Value| json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "arguments": a } });
    for m in [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18" } }), json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }), json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
        call(3, "convert_files", json!({ "files": [d.at("t.obj")], "to": "stl" })), call(4, "convert_files", json!({ "files": ["t.obj"], "to": "stl" })),
        call(5, "change_case", json!({ "text": "a b", "style": "pascal" })), call(6, "convert_time", json!({ "time": "2026-07-01 3pm Sydney", "to": ["London"] })), json!({ "jsonrpc": "2.0", "id": 7, "method": "nope" }),
    ] { writeln!(i, "{m}").unwrap() }
    writeln!(i, "rubbish").unwrap();
    drop(i);
    let o = String::from_utf8(c.wait_with_output().unwrap().stdout).unwrap();
    let r: Vec<Value> = o.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(r.len(), 8, "{o}");
    assert_eq!(r[0]["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(r[1]["result"]["tools"].as_array().unwrap().len(), 7);
    assert!(r[2]["result"]["structuredContent"]["saved"][0].as_str().unwrap().ends_with("t.stl") && d.at("t.stl").exists());
    assert!(r[3]["result"]["isError"] == true);
    assert_eq!(r[4]["result"]["content"][0]["text"], "AB");
    assert!(r[5]["result"]["content"][0]["text"].as_str().unwrap().contains("London: 6:00 am Wed 1 Jul 2026"));
    assert_eq!((&r[6]["error"]["code"], &r[7]["error"]["code"]), (&json!(-32601), &json!(-32700)));
}

/// Pages of 200x100, each with its own words, link and form box, and a noisy picture they share
fn pages(d: &Dir, name: &str, n: usize) -> PathBuf {
    use lopdf::{dictionary, Document, Object, Stream};
    let mut p = Document::with_version("1.4");
    let (tree, mut x) = (p.new_object_id(), 7u32);
    let raw: Vec<u8> = (0..600 * 600 * 3).map(|i| { x = x.wrapping_mul(1664525).wrapping_add(1013904223); (i / 7200) as u8 / 2 + (x >> 28) as u8 }).collect();
    let picture = p.add_object(Stream::new(dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => 600, "Height" => 600, "BitsPerComponent" => 8, "ColorSpace" => "DeviceRGB" }, raw));
    let font = p.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" });
    let kids: Vec<Object> = (1..=n).map(|i| {
        let words = p.add_object(Stream::new(dictionary! {}, format!("q 100 0 0 100 0 0 cm /P Do Q BT /F 12 Tf 110 50 Td (Page {i} of {name}) Tj ET").into_bytes()));
        let link = p.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Link", "Rect" => vec![0.into(), 0.into(), 9.into(), 9.into()], "Contents" => Object::string_literal(format!("NOTE{i}")) });
        p.add_object(dictionary! { "Type" => "Page", "Parent" => tree, "Contents" => words, "Annots" => vec![link.into()] }).into()
    }).collect();
    // Size and fonts are handed down from the group, as many programs write them
    p.objects.insert(tree, dictionary! { "Type" => "Pages", "Count" => n as i64, "Kids" => kids, "MediaBox" => vec![0.into(), 0.into(), 200.into(), 100.into()], "Resources" => dictionary! { "Font" => dictionary! { "F" => font }, "XObject" => dictionary! { "P" => picture } } }.into());
    let root = p.add_object(dictionary! { "Type" => "Catalog", "Pages" => tree });
    p.trailer.set("Root", root);
    p.save(d.at(name)).unwrap();
    d.at(name)
}
/// The page numbers in a PDF, in order
fn found(p: impl AsRef<Path>) -> Vec<u32> {
    let d = lopdf::Document::load(p.as_ref()).unwrap();
    d.get_pages().values().map(|id| { let s = String::from_utf8(d.get_page_content(*id)).unwrap(); s.split("(Page ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap() }).collect()
}
#[test]
fn pdf_tools() {
    let d = Dir::new("pdf");
    let a = pages(&d, "a.pdf", 12);
    let before = fs::read(&a).unwrap();
    let out = ok(&[&"extract", &a, &"2-3,", &"12"]);
    assert!(out.ends_with("a pages 2-3, 12.pdf"), "{out}");
    assert_eq!(found(&out), [2, 3, 12]);
    let left = format!("{:?}", lopdf::Document::load(&out).unwrap().objects);
    assert!(left.contains("NOTE2") && !left.contains("NOTE1\"") && !left.contains("NOTE4") && left.contains("MediaBox"), "nothing from the other pages stays");
    assert_eq!(found(ok(&[&"delete", &a, &"2-11"])), [1, 12]);
    assert_eq!(ok(&[&"split", &a]).lines().map(|f| found(f)[0]).collect::<Vec<_>>(), (1..=12).collect::<Vec<_>>());
    assert_eq!(ok(&[&"split", &a, &"1-2, 9-"]).lines().map(found).collect::<Vec<_>>(), [vec![1, 2], vec![9, 10, 11, 12]]);
    let turned = lopdf::Document::load(ok(&[&"rotate", &a, &"left", &"2"])).unwrap();
    assert_eq!(turned.get_pages().values().map(|p| turned.get_dictionary(*p).unwrap().get(b"Rotate").and_then(|r| r.as_i64()).unwrap_or(0)).take(3).collect::<Vec<_>>(), [0, 270, 0]);
    let b = pages(&d, "b.pdf", 2);
    assert_eq!(found(ok(&[&"combine", &b, &a])), [1, 2].into_iter().chain(1..=12).collect::<Vec<_>>());
    let small = PathBuf::from(ok(&[&"compress", &a]));
    println!("compressed: {} to {}", before.len(), size(&small));
    assert!(size(&small) * 5 < before.len() as u64 && found(&small).len() == 12);
    let tight = PathBuf::from(ok(&[&"compress", &a, &"--size", &"4kb"]));
    assert!(size(&tight) <= 4_000 && size(&tight) < size(&small));
    for (args, why) in [(["delete", "1-"], "every page"), (["extract", "13"], "has 12"), (["compress", "9mb"], "already under")] { let e = fails(&[&args[0], &a, &args[1]]); assert!(e.contains(why), "{e}") }
    assert_eq!(fs::read(&a).unwrap(), before);
    if helper("venus-image").is_some() && cfg!(target_os = "macos") {
        // As macOS sees it: the picture on the left still looks the same after compressing
        let look_at = |f: &Path| look(&d, Path::new(ok(&[&f, &"--to", &"png"]).lines().next().unwrap()));
        let (x, y) = (look_at(&a), look_at(&small));
        for (u, v) in [(0.1, 0.1), (0.4, 0.5), (0.1, 0.9)] { assert!(x.at(u, v).iter().zip(y.at(u, v)).all(|(a, b)| a.abs_diff(*b) <= 32)) }
        let mixed = ok(&[&"combine", &a, &art(&d)]);
        assert_eq!(help(&[&"pages", &mixed]), "13");
    }
}

#[test]
fn sequences() {
    let d = Dir::new("dna");
    // A small SnapGene file: a cookie, a circular sequence, and one feature on the other strand
    let xml = br##"<?xml version="1.0"?><Features><Feature name="my gene" directionality="2" type="CDS"><Segment range="4-12" color="#fff"/><Q name="note"><V text="&lt;html&gt;a &lt;b&gt;bold&lt;/b&gt; note"/></Q></Feature></Features>"##;
    let mut b = vec![];
    for (kind, data) in [(9u8, &b"SnapGene\0\x01\0\x0f\0\x13"[..]), (0, b"\x03TTTCTACGCCATGGG"), (10, xml)] { b.push(kind); b.extend((data.len() as u32).to_be_bytes()); b.extend(data) }
    let p = d.at("pUC my.dna");
    fs::write(&p, b).unwrap();
    let text = |f: String| fs::read_to_string(f).unwrap();
    assert_eq!(text(ok(&[&p, &"--to", &"fasta"])), ">pUC my\nTTTCTACGCCATGGG\n");
    let gb = ok(&[&p, &"--to", &"gb"]);
    let t = text(gb.clone());
    assert!(t.contains("circular") && t.contains("complement(4..12)") && t.contains("/label=\"my gene\"") && t.contains("/note=\"a bold note\"") && t.contains("        1 tttctacgcc atggg\n//"), "{t}");
    assert_eq!(text(ok(&[&"protein", &gb])), ">pUC my protein\nMA\n");
    assert_eq!(text(ok(&[&"revcomp", &p])), ">pUC my reverse complement\nCCCATGGCGTAGAAA\n");
    assert!(text(ok(&[&gb, &"--to", &"gff"])).lines().any(|l| l.starts_with("pUC my\tVenus\tCDS\t4\t12\t.\t-\t0\t") || l.starts_with("pUC%20my\tVenus\tCDS\t4\t12\t.\t-\t0\t")));
    fs::write(d.at("two.fasta"), ">one first\nACG\nT\n>two\nGGTT\n").unwrap();
    assert_eq!(text(ok(&[&"rna", &d.at("two.fasta")])), ">one first\nACGU\n>two\nGGUU\n");
    fs::write(d.at("bad.dna"), "nonsense!").unwrap();
    assert!(fails(&[&d.at("bad.dna"), &"--to", &"fa"]).contains("isn't a sequence file") && !d.at("bad.fa").exists());
}
