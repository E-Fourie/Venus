//! What each type of file can become, and what the copies are called.
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Image, Pdf, Doc, Slides, Sheet, Model, Dna }
const KINDS: [(Kind, &[&str]); 7] = [
    (Kind::Image, &["jpg", "jpeg", "png", "webp", "heic", "heif", "avif", "tif", "tiff", "gif", "bmp", "svg", "psd", "ico", "icns", "jp2", "dng", "cr2", "cr3", "nef", "arw", "raf"]),
    (Kind::Pdf, &["pdf"]),
    (Kind::Doc, &["docx", "doc", "rtf", "odt", "txt", "html", "htm", "pages"]),
    (Kind::Slides, &["pptx", "ppt", "key", "odp"]),
    (Kind::Sheet, &["xlsx", "xls", "csv", "numbers", "ods"]),
    (Kind::Model, &["stl", "obj", "3mf", "step", "stp", "iges", "igs", "brep", "brp", "glb", "gltf", "ply", "off"]),
    (Kind::Dna, &["dna", "gb", "gbk", "gbff", "gbf", "genbank", "ape", "embl", "fa", "fasta", "fna", "ffn", "frn", "faa", "fas", "fsa", "fastq", "fq", "ab1", "abi", "seq"]),
];
pub struct Format { pub id: &'static str, pub name: &'static str, pub note: &'static str, /// the kind of file it's saved from: pictures, models or sequences
    pub of: Kind }
const fn f(id: &'static str, name: &'static str, note: &'static str, of: Kind) -> Format { Format { id, name, note, of } }
/// The order they're listed in: what people convert to most comes first.
pub const FORMATS: [Format; 24] = [
    f("jpg", "JPG", "Opens everywhere, small", Kind::Image), f("png", "PNG", "No quality loss, keeps transparency", Kind::Image), f("pdf", "PDF", "A document", Kind::Image),
    f("webp", "WebP", "Small, for websites", Kind::Image), f("heic", "HEIC", "Small, for Apple devices", Kind::Image), f("avif", "AVIF", "Smallest, for newer browsers", Kind::Image),
    f("tiff", "TIFF", "For printing and editing", Kind::Image), f("gif", "GIF", "256 colours, first frame only", Kind::Image), f("bmp", "BMP", "Uncompressed, for older programs", Kind::Image),
    f("stl", "STL", "For 3D printing", Kind::Model), f("3mf", "3MF", "For 3D printing, keeps the units", Kind::Model), f("step", "STEP", "For CAD and CNC programs", Kind::Model), f("obj", "OBJ", "For 3D design programs", Kind::Model),
    f("iges", "IGES", "For older CAD and CNC programs", Kind::Model), f("dxf", "DXF", "3D faces, for AutoCAD and CAM", Kind::Model), f("glb", "GLB", "For websites, AR and games", Kind::Model),
    f("ply", "PLY", "For 3D scans", Kind::Model), f("brep", "BREP", "For FreeCAD and OpenCascade", Kind::Model), f("off", "OFF", "For geometry programs", Kind::Model),
    f("fa", "FASTA", "The sequence alone, for nearly any program", Kind::Dna), f("gb", "GenBank", "The sequence with its features", Kind::Dna), f("fastq", "FASTQ", "With quality scores", Kind::Dna),
    f("gff", "GFF3", "The features alone, as a table", Kind::Dna), f("csv", "CSV", "Names, lengths, GC and sequences, for spreadsheets", Kind::Dna),
];
pub fn format(id: &str) -> Option<&'static Format> { let id = same(id.trim_start_matches('.')); FORMATS.iter().find(|f| f.id == id) }
pub fn ext(p: &Path) -> String {
    let e = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    unzipped(p).map(|p| ext(&p)).unwrap_or(e)
}
/// "reads.fastq.gz" is a FASTQ file: sequences are often kept squashed.
fn unzipped(p: &Path) -> Option<PathBuf> {
    if !p.extension()?.eq_ignore_ascii_case("gz") { return None }
    Some(p.with_extension("")).filter(|p| kind(p) == Some(Kind::Dna))
}
/// One name for types that have two.
pub fn same(e: &str) -> String {
    let e = e.to_lowercase();
    match e.as_str() { "jpeg" => "jpg", "tif" => "tiff", "heif" => "heic", "stp" => "step", "igs" => "iges", "brp" => "brep", "fasta" | "fna" | "ffn" | "frn" | "faa" | "fas" | "fsa" => "fa", "gbk" | "gbff" | "gbf" | "genbank" | "ape" => "gb", "fq" => "fastq", "abi" => "ab1", "gff3" => "gff", _ => return e }.into()
}
pub fn kind(p: &Path) -> Option<Kind> { let e = ext(p); KINDS.iter().find(|k| k.1.contains(&e.as_str())).map(|k| k.0) }

/// What to say when a selection isn't all one type, so can't be converted together. JPG and JPEG are one type.
pub fn mixed(files: &[PathBuf]) -> Option<String> {
    let mut l: Vec<String> = vec![];
    for f in files { let e = same(&ext(f)).to_uppercase(); if !l.contains(&e) { l.push(e) } }
    if l.len() < 2 { return None }
    // Folders, and files with nothing after a dot
    let blank = l.iter().position(|e| e.is_empty()).map(|i| l.remove(i)).is_some();
    let more = l.len().saturating_sub(3);
    l.truncate(3);
    if more > 0 || blank { l.push("other".into()) }
    let last = l.pop()?;
    Some(format!("You selected {} and {last} files. To convert several at once, select files of the same type.", l.join(", ")))
}

/// Never the type it already is.
pub fn targets(p: &Path) -> Vec<&'static str> {
    let now = same(&ext(p));
    match kind(p) {
        None => vec![],
        Some(Kind::Pdf) => vec!["jpg", "png"],
        // Only some have features or quality scores to keep
        Some(Kind::Dna) => FORMATS.iter().filter(|f| f.of == Kind::Dna && f.id != now && match f.id { "gff" => matches!(now.as_str(), "gb" | "dna" | "embl"), "fastq" => now == "ab1", _ => true }).map(|f| f.id).collect(),
        Some(k @ (Kind::Image | Kind::Model)) => FORMATS.iter().filter(|f| f.of == k && f.id != now).map(|f| f.id).collect(),
        Some(_) => vec!["pdf"],
    }
}
pub fn stem(p: &Path) -> String { let q = unzipped(p); q.as_deref().unwrap_or(p).file_stem().unwrap_or_default().to_string_lossy().into_owned() }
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
        assert!(targets(p("x.zip")).is_empty() && targets(p("x.txt.gz")).is_empty());
        assert_eq!((targets(p("x.dna")), targets(p("x.fastq.gz"))), (vec!["fa", "gb", "gff", "csv"], vec!["fa", "gb", "csv"]));
        assert_eq!(free_name(p("/a"), p("/a/r.1.fastq.gz"), "", "fa", &|_| false), p("/a/r.1.fa"));
        assert_eq!(format(".JPEG").unwrap().id, "jpg");
    }
    #[test]
    fn only_one_type_at_a_time() {
        let say = |l: &[&str]| mixed(&l.iter().map(PathBuf::from).collect::<Vec<_>>());
        assert_eq!((say(&[]), say(&["a.png"]), say(&["a.jpg", "b.JPEG", "c.JPG"]), say(&["a.fa", "b.fasta.gz"])), (None, None, None, None));
        assert!(say(&["a.jpg", "b.png", "c.jpeg"]).unwrap().starts_with("You selected JPG and PNG files."));
        assert!(say(&["a.jpg", "b.png", "c.zip"]).unwrap().starts_with("You selected JPG, PNG and ZIP files."));
        assert!(say(&["a.jpg", "a folder"]).unwrap().starts_with("You selected JPG and other files."));
        assert!(say(&["a.jpg", "b.png", "c.gif", "d.bmp", "e.pdf"]).unwrap().starts_with("You selected JPG, PNG, GIF and other files."));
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
