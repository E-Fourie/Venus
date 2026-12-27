//! What each type of file can become, and what the copies are called.
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Image, Pdf, Doc, Slides, Sheet, Model }
const KINDS: [(Kind, &[&str]); 6] = [
    (Kind::Image, &["jpg", "jpeg", "png", "webp", "heic", "heif", "avif", "tif", "tiff", "gif", "bmp", "svg", "psd", "ico", "icns", "jp2", "dng", "cr2", "cr3", "nef", "arw", "raf"]),
    (Kind::Pdf, &["pdf"]),
    (Kind::Doc, &["docx", "doc", "rtf", "odt", "txt", "html", "htm", "pages"]),
    (Kind::Slides, &["pptx", "ppt", "key", "odp"]),
    (Kind::Sheet, &["xlsx", "xls", "csv", "numbers", "ods"]),
    (Kind::Model, &["stl", "obj", "3mf", "step", "stp", "iges", "igs", "brep", "brp", "glb", "gltf", "ply", "off"]),
];
pub struct Format { pub id: &'static str, pub name: &'static str, pub note: &'static str, pub model: bool }
const fn f(id: &'static str, name: &'static str, note: &'static str, model: bool) -> Format { Format { id, name, note, model } }
/// The order they're listed in: what people convert to most comes first.
pub const FORMATS: [Format; 19] = [
    f("jpg", "JPG", "Opens everywhere, small", false), f("png", "PNG", "No quality loss, keeps transparency", false), f("pdf", "PDF", "A document", false),
    f("webp", "WebP", "Small, for websites", false), f("heic", "HEIC", "Small, for Apple devices", false), f("avif", "AVIF", "Smallest, for newer browsers", false),
    f("tiff", "TIFF", "For printing and editing", false), f("gif", "GIF", "256 colours, first frame only", false), f("bmp", "BMP", "Uncompressed, for older programs", false),
    f("stl", "STL", "For 3D printing", true), f("3mf", "3MF", "For 3D printing, keeps the units", true), f("step", "STEP", "For CAD and CNC programs", true), f("obj", "OBJ", "For 3D design programs", true),
    f("iges", "IGES", "For older CAD and CNC programs", true), f("dxf", "DXF", "3D faces, for AutoCAD and CAM", true), f("glb", "GLB", "For websites, AR and games", true),
    f("ply", "PLY", "For 3D scans", true), f("brep", "BREP", "For FreeCAD and OpenCascade", true), f("off", "OFF", "For geometry programs", true),
];
pub fn format(id: &str) -> Option<&'static Format> { let id = same(id.trim_start_matches('.')); FORMATS.iter().find(|f| f.id == id) }
pub fn ext(p: &Path) -> String { p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default() }
/// One name for types that have two.
pub fn same(e: &str) -> String {
    let e = e.to_lowercase();
    match e.as_str() { "jpeg" => "jpg", "tif" => "tiff", "heif" => "heic", "stp" => "step", "igs" => "iges", "brp" => "brep", _ => return e }.into()
}
pub fn kind(p: &Path) -> Option<Kind> { let e = ext(p); KINDS.iter().find(|k| k.1.contains(&e.as_str())).map(|k| k.0) }

/// Never the type it already is.
pub fn targets(p: &Path) -> Vec<&'static str> {
    let now = same(&ext(p));
    match kind(p) {
        None => vec![],
        Some(Kind::Pdf) => vec!["jpg", "png"],
        Some(k @ (Kind::Image | Kind::Model)) => FORMATS.iter().filter(|f| f.model == (k == Kind::Model) && f.id != now).map(|f| f.id).collect(),
        Some(_) => vec!["pdf"],
    }
}
fn stem(p: &Path) -> String { p.file_stem().unwrap_or_default().to_string_lossy().into_owned() }
/// The same name with a new extension. If that's taken, "name 2.jpg", as Finder does. Nothing is ever replaced.
pub fn free_name(dir: &Path, file: &Path, extra: &str, ext: &str, taken: &dyn Fn(&Path) -> bool) -> PathBuf {
    let base = stem(file) + extra;
    (1..).map(|n| dir.join(if n > 1 { format!("{base} {n}.{ext}") } else { format!("{base}.{ext}") })).find(|p| !taken(p)).unwrap()
}
/// "report 01.png", "report 02.png"; just "report.png" when there's one page.
pub fn page_names(dir: &Path, file: &Path, ext: &str, pages: usize, taken: &dyn Fn(&Path) -> bool) -> Vec<PathBuf> {
    if pages == 1 { return vec![free_name(dir, file, "", ext, taken)] }
    let (base, w) = (stem(file), pages.to_string().len().max(2));
    (1..).map(|n| (1..=pages).map(|i| dir.join(if n > 1 { format!("{base} ({n}) {i:0w$}.{ext}") } else { format!("{base} {i:0w$}.{ext}") })).collect::<Vec<_>>()).find(|l| !l.iter().any(|p| taken(p))).unwrap()
}
/// So "page 2" comes before "page 10".
pub fn natural(a: &Path, b: &Path) -> std::cmp::Ordering {
    let key = |p: &Path| {
        let (mut out, mut digits) = (vec![], String::new());
        for c in p.to_string_lossy().to_lowercase().chars() { if c.is_ascii_digit() { digits.push(c) } else { if !digits.is_empty() { out.push((0, digits.trim_start_matches('0').len(), std::mem::take(&mut digits))) } out.push((1, 0, c.to_string())) } }
        if !digits.is_empty() { out.push((0, digits.trim_start_matches('0').len(), digits)) }
        out
    };
    key(a).cmp(&key(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(s: &str) -> &Path { Path::new(s) }
    #[test]
    fn never_offered_its_own_type() {
        assert!(!targets(p("x.JPEG")).contains(&"jpg") && !targets(p("x.tif")).contains(&"tiff") && !targets(p("x.stp")).contains(&"step"));
        assert_eq!(targets(p("x.pdf")), ["jpg", "png"]);
        assert_eq!(targets(p("x.docx")), ["pdf"]);
        assert!(targets(p("x.stl")).contains(&"step") && !targets(p("x.stl")).contains(&"jpg") && !targets(p("x.png")).contains(&"stl"));
        assert!(targets(p("x.zip")).is_empty());
        assert_eq!(format(".JPEG").unwrap().id, "jpg");
    }
    #[test]
    fn names_never_land_on_another_file() {
        let has = |l: &'static [&str]| move |x: &Path| l.iter().any(|y| p(y) == x);
        assert_eq!(free_name(p("/a"), p("/a/my photo.v2.heic"), "", "jpg", &has(&[])), p("/a/my photo.v2.jpg"));
        assert_eq!(free_name(p("/a"), p("/a/x.png"), "", "jpg", &has(&["/a/x.jpg", "/a/x 2.jpg"])), p("/a/x 3.jpg"));
        assert_eq!(page_names(p("/a"), p("x.pdf"), "png", 2, &has(&[])), [p("/a/x 01.png"), p("/a/x 02.png")]);
        assert_eq!(page_names(p("/a"), p("x.pdf"), "png", 2, &has(&["/a/x 02.png"]))[0], p("/a/x (2) 01.png"));
        let mut l = vec![p("page 10.png"), p("Page 2.png"), p("page 1.png")];
        l.sort_by(|a, b| natural(a, b));
        assert_eq!(l, [p("page 1.png"), p("Page 2.png"), p("page 10.png")]);
    }
}
