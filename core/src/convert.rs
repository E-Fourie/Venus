//! Converting files. macOS's own image and PDF code is in helpers/image.swift, and CAD in helpers/cad.cpp; both are
//! separate programs that start when needed and stop when done, so nothing stays in memory.
use crate::types::{ext, format, free_name, kind, page_names, same, Kind};
use crate::{mesh, office};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

pub type Res<T> = Result<T, String>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Resize { Percent(f64), Width(u32), Height(u32), /// the longest side
    Longest(u32), /// no larger than this, keeping its shape
    Within(u32, u32), /// in bytes
    Bytes(u64) }
#[derive(Clone)]
pub struct Options { pub quality: u8, pub resize: Option<Resize>, /// next to the original if not given
    pub folder: Option<PathBuf> }
impl Options {
    /// Where copies of this file go
    pub fn folder(&self, file: &Path) -> Res<PathBuf> {
        let dir = self.folder.clone().unwrap_or_else(|| file.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")).into());
        if dir.is_dir() { Ok(dir) } else { Err(format!("There's no folder {}.", dir.display())) }
    }
}
impl Default for Options { fn default() -> Self { Options { quality: 90, resize: None, folder: None } } }

pub fn helper(name: &str) -> PathBuf {
    if let Some(d) = std::env::var_os("VENUS_HELPERS") { return Path::new(&d).join(name) }
    let exe = std::env::current_exe().and_then(fs::canonicalize).unwrap_or_default(); // the command is a link into the app
    exe.parent().and_then(Path::parent).unwrap_or(Path::new("/")).join("Helpers").join(name)
}
/// Run a program and return what it printed, or the last line of its complaint.
pub fn run(cmd: impl AsRef<Path>, args: &[&std::ffi::OsStr], seconds: u64) -> Res<String> {
    let cmd = cmd.as_ref();
    let dir = Temp::new()?;
    let (o, e) = (dir.0.join("out"), dir.0.join("err")); // files rather than pipes, which could fill up and stall it
    let file = |p: &Path| fs::File::create(p).map_err(|e| e.to_string());
    let mut c = Command::new(cmd).args(args).stdin(Stdio::null()).stdout(file(&o)?).stderr(file(&e)?).spawn().map_err(|_| format!("Part of Venus is missing ({}). Install it again.", cmd.file_name().unwrap_or_default().to_string_lossy()))?;
    let (start, mut nap) = (Instant::now(), 1);
    let status = loop {
        if let Some(s) = c.try_wait().map_err(|e| e.to_string())? { break s }
        if start.elapsed() > Duration::from_secs(seconds) { let _ = c.kill(); let _ = c.wait(); return Err("It took too long.".into()) }
        std::thread::sleep(Duration::from_millis(nap));
        nap = (nap * 2).min(50);
    };
    let read = |p: &Path| String::from_utf8_lossy(&fs::read(p).unwrap_or_default()).trim().to_string();
    if status.success() { return Ok(read(&o)) }
    let why = read(&e);
    Err(why.lines().last().map(str::to_string).filter(|w| !w.is_empty()).unwrap_or_else(|| "It stopped unexpectedly.".into()))
}
macro_rules! args { ($($x:expr),* $(,)?) => { &[$(std::ffi::OsStr::new(&$x)),*] } }

/// A folder of our own that's removed when we're done with it.
pub struct Temp(pub PathBuf);
impl Temp {
    pub fn new() -> Res<Temp> {
        static N: AtomicU32 = AtomicU32::new(0);
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let p = std::env::temp_dir().join(format!("venus-{}-{}-{t}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir(&p).map_err(|e| format!("Couldn't make a temporary folder: {e}"))?;
        Ok(Temp(p))
    }
}
impl Drop for Temp { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }

/// Copy into place without ever replacing a file, even one that appeared a moment ago.
fn keep(from: &Path, to: &Path) -> Res<()> {
    if !fs::metadata(from).is_ok_and(|m| m.len() > 0) { return Err("Nothing was saved.".into()) }
    let e = |e: std::io::Error| match e.kind() { std::io::ErrorKind::PermissionDenied => "Venus isn't allowed to save in this folder.".to_string(), std::io::ErrorKind::StorageFull => "The disk is full.".into(), _ => format!("Couldn't save: {e}") };
    let mut out = fs::OpenOptions::new().write(true).create_new(true).open(to).map_err(e)?;
    fs::File::open(from).and_then(|mut f| std::io::copy(&mut f, &mut out)).map_err(|x| { let _ = fs::remove_file(to); e(x) })?;
    Ok(())
}
pub fn save(outs: Vec<PathBuf>, make: impl FnOnce(&[PathBuf]) -> Res<()>) -> Res<Vec<PathBuf>> {
    let dir = Temp::new()?;
    let tmp: Vec<PathBuf> = outs.iter().enumerate().map(|(i, o)| dir.0.join(format!("{i}.{}", ext(o)))).collect();
    make(&tmp)?;
    for (t, o) in tmp.iter().zip(&outs) { keep(t, o)? }
    Ok(outs)
}
pub fn taken(p: &Path) -> bool { p.symlink_metadata().is_ok() }
fn img(a: &[&std::ffi::OsStr]) -> Res<String> { run(helper("venus-image"), a, 400) }

/// Save a picture as `out`'s type at this size and quality.
fn draw(file: &Path, out: &Path, w: u32, h: u32, quality: u8) -> Res<()> {
    let _ = fs::remove_file(out);
    let (ws, hs) = (w.to_string(), h.to_string());
    if ext(out) != "webp" { return img(args!["image", file, out, quality.to_string(), ws, hs]).map(|_| ()) }
    let raw = out.with_extension("rgba");
    img(args!["rgba", file, raw, ws, hs])?;
    let data = fs::read(&raw).map_err(|e| e.to_string())?;
    let _ = fs::remove_file(&raw);
    if data.len() != w as usize * h as usize * 4 { return Err("Couldn't read this image.".into()) }
    if w.max(h) > 16383 { return Err("WebP images can't be larger than 16383 pixels across.".into()) }
    let bytes = webp::Encoder::from_rgba(&data, w, h).encode_simple(false, quality as f32).map_err(|_| "Couldn't save as WebP.")?;
    fs::write(out, &*bytes).map_err(|e| e.to_string())
}
fn sized(file: &Path) -> Res<(u32, u32)> {
    let s = img(args!["size", file])?;
    s.split_once(' ').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))).ok_or_else(|| "Couldn't read this image.".into())
}
/// The types this Mac can save. Older ones can't write AVIF.
pub fn savable() -> Vec<String> {
    let images = img(args!["formats"]).unwrap_or_default();
    let mut l: Vec<String> = images.split_whitespace().map(str::to_string).collect();
    l.extend(["pdf", "webp"].map(str::to_string));
    l.extend(crate::types::FORMATS.iter().filter(|f| f.of != Kind::Image).map(|f| f.id.to_string()));
    l
}
/// The new size in pixels, keeping its shape.
pub fn fit((w, h): (u32, u32), r: Resize) -> Res<(u32, u32)> {
    let (fw, fh) = (w as f64, h as f64);
    let s = match r { Resize::Percent(p) => p / 100., Resize::Width(x) => x as f64 / fw, Resize::Height(x) => x as f64 / fh, Resize::Longest(x) => x as f64 / fw.max(fh), Resize::Within(a, b) => (a as f64 / fw).min(b as f64 / fh), Resize::Bytes(_) => 1. };
    if !(s.is_finite() && s > 0.) { return Err("That isn't a size.".into()) }
    let g = |x: f64| (x * s).round().max(1.);
    if g(fw).max(g(fh)) > 30000. { return Err("That's too large: images can be up to 30,000 pixels across.".into()) }
    Ok((g(fw) as u32, g(fh) as u32))
}
/// The best picture that fits in this many bytes: lower the quality first (where the type has one), then the size.
fn squeeze(limit: u64, size: (u32, u32), lossy: bool, top: u8, mut make: impl FnMut(u32, u32, u8) -> Res<u64>) -> Res<(u32, u32, u8)> {
    if make(size.0, size.1, top)? <= limit { return Ok((size.0, size.1, top)) }
    const FLOOR: u8 = 45; // below this a smaller picture looks better than a rougher one
    let at = |s: f64| (((size.0 as f64 * s).round() as u32).max(1), ((size.1 as f64 * s).round() as u32).max(1));
    let (mut s, mut last) = (1.0f64, if lossy { make(size.0, size.1, FLOOR)? } else { make(size.0, size.1, top)? });
    let q = if lossy { FLOOR } else { top };
    if last > limit {
        let mut too_big = 1.0f64;
        for step in 0..12 {
            // Bytes go with the area, roughly; aim a little under so it takes fewer tries
            s = (s * (limit as f64 / last as f64).sqrt() * 0.97).min(too_big * 0.98);
            let (w, h) = at(s);
            last = make(w, h, q)?;
            if last <= limit { break }
            too_big = s;
            if step == 11 || w.max(h) <= 8 { return Err("It can't be made that small. Try a larger limit, or JPG or WebP.".into()) }
        }
    }
    let (w, h) = at(s);
    if !lossy { return Ok((w, h, q)) }
    // Then use up what's left on quality
    let (mut lo, mut hi) = (FLOOR, top);
    while hi - lo > 2 { let mid = lo + (hi - lo) / 2; if make(w, h, mid)? <= limit { lo = mid } else { hi = mid } }
    Ok((w, h, lo))
}
pub fn bytes(n: u64) -> String { if n >= 1_000_000 { format!("{}MB", ((n as f64 / 1e5).round() / 10.)) } else { format!("{}KB", (n as f64 / 1e3).round().max(1.)) } }

/// Convert one file. Returns what it saved: one file, or one for each page of a PDF.
pub fn convert(file: &Path, to: &str, o: &Options) -> Res<Vec<PathBuf>> {
    let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
    if !file.exists() { return Err(format!("{name} isn't there.")) }
    let to = format(to).ok_or_else(|| format!("Venus can't save {} files.", to.trim_start_matches('.').to_uppercase()))?;
    let (to, of) = (to.id, to.of);
    let no = || format!("{name} can't be saved as {}.", to.to_uppercase());
    let dir = o.folder(file)?;
    let plain = || vec![free_name(&dir, file, "", to, &taken)];
    match kind(file).ok_or_else(|| format!("{name} isn't a type Venus can convert."))? {
        Kind::Image if to == "pdf" => save(plain(), |t| img(args!["images-pdf", t[0], file]).map(|_| ())),
        Kind::Image if of == Kind::Image => {
            let full = sized(file)?;
            let Some(r) = o.resize else { return save(plain(), |t| draw(file, &t[0], full.0, full.1, o.quality)) };
            let t = Temp::new()?;
            let tmp = t.0.join(format!("0.{to}"));
            let (w, h) = if let Resize::Bytes(limit) = r {
                if same(&ext(file)) == to && fs::metadata(file).is_ok_and(|m| m.len() <= limit) { return Err(format!("{name} is already under {}.", bytes(limit))) }
                let mut last = (0, 0, 0);
                let best = squeeze(limit, full, matches!(to, "jpg" | "webp" | "heic" | "avif"), o.quality.max(50), |w, h, q| { last = (w, h, q); draw(file, &tmp, w, h, q)?; Ok(fs::metadata(&tmp).map(|m| m.len()).unwrap_or(u64::MAX)) })?;
                if best != last { draw(file, &tmp, best.0, best.1, best.2)? }
                (best.0, best.1)
            } else { let (w, h) = fit(full, r)?; draw(file, &tmp, w, h, o.quality)?; (w, h) };
            let extra = if matches!(r, Resize::Bytes(_)) { format!(" {}", bytes(fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0))) } else { format!(" {w}x{h}") };
            let out = free_name(&dir, file, &extra, to, &taken);
            keep(&tmp, &out)?;
            Ok(vec![out])
        }
        Kind::Pdf if matches!(to, "jpg" | "png") => {
            let pages = img(args!["pages", file])?.parse().map_err(|_| "Couldn't read this PDF.")?;
            save(page_names(&dir, file, to, pages, &taken), |t| {
                let q = o.quality.to_string();
                let mut a = args!["pdf-images", file, q].to_vec();
                a.extend(t.iter().map(|p| p.as_os_str()));
                img(&a).map(|_| ())
            })
        }
        k @ (Kind::Doc | Kind::Slides | Kind::Sheet) if to == "pdf" => save(plain(), |t| office::to_pdf(file, k, &t[0])),
        Kind::Model if of == Kind::Model => save(plain(), |t| model(file, to, &t[0])),
        Kind::Dna if of == Kind::Dna => { let out = plain(); let b = crate::dna::convert(file, to, &out[0])?; save(out, |t| fs::write(&t[0], b).map_err(|e| e.to_string())) }
        _ => Err(no()),
    }
}

/// Several images and PDFs, in the order given, as one PDF named after the first.
pub fn combine(files: &[PathBuf], o: &Options) -> Res<PathBuf> {
    let first = files.first().ok_or("There's nothing to combine.")?;
    if let Some(f) = files.iter().find(|f| !matches!(kind(f), Some(Kind::Image | Kind::Pdf))) { return Err(format!("{} isn't an image or a PDF.", f.file_name().unwrap_or_default().to_string_lossy())) }
    let dir = o.folder(first)?;
    if files.iter().any(|f| kind(f) == Some(Kind::Pdf)) {
        if files.len() < 2 { return Err("Choose at least two files to combine.".into()) }
        let t = Temp::new()?;
        let mut parts = vec![];
        for (i, f) in files.iter().enumerate() {
            if kind(f) == Some(Kind::Pdf) { parts.push(f.clone()); continue }
            let p = t.0.join(format!("{i}.pdf"));
            img(args!["images-pdf", p, f])?;
            parts.push(p);
        }
        return save(vec![free_name(&dir, first, " combined", "pdf", &taken)], |t| crate::pdf::merge(&parts, &t[0])).map(|mut v| v.remove(0));
    }
    save(vec![free_name(&dir, first, "", "pdf", &taken)], |t| {
        let mut a = args!["images-pdf", t[0]].to_vec();
        a.extend(files.iter().map(|p| p.as_os_str()));
        img(&a).map(|_| ())
    }).map(|mut v| v.remove(0))
}

fn model(file: &Path, to: &str, out: &Path) -> Res<()> {
    const CAD: [&str; 3] = ["step", "iges", "brep"];
    let from = same(&ext(file));
    let cad = |a: &[&std::ffi::OsStr]| run(helper("venus-cad"), a, 600).map(|_| ());
    let (is_cad, to_cad) = (CAD.contains(&from.as_str()), CAD.contains(&to));
    if is_cad && to_cad { return cad(args!["convert", file, from, out, to]) } // keeps true curves
    let t = Temp::new()?;
    let raw = t.0.join("model.raw");
    let m = if is_cad { cad(args!["mesh", file, from, raw])?; mesh::read("raw", &fs::read(&raw).map_err(|e| e.to_string())?, &|_| Err(String::new()))? } else {
        let b = fs::read(file).map_err(|e| format!("Couldn't read it: {e}"))?;
        mesh::read(&from, &b, &|n| {
            // A .gltf keeps its shape in a file beside it. Only beside it: a file can't point anywhere else on the Mac.
            let n = Path::new(n);
            if n.components().any(|c| !matches!(c, std::path::Component::Normal(_))) { return Err("This model points to a file outside its folder.".into()) }
            fs::read(file.parent().unwrap_or(Path::new(".")).join(n)).map_err(|_| format!("This model also needs {}, which isn't beside it.", n.display()))
        })?
    };
    let name = file.file_stem().unwrap_or_default().to_string_lossy();
    let put = |p: &Path, b: Vec<u8>| fs::write(p, b).map_err(|e| e.to_string());
    if to_cad && to != "step" {
        let step = t.0.join("model.step");
        put(&step, mesh::write("step", &m, &name)?)?;
        return cad(args!["convert", step, "step", out, to]);
    }
    put(out, mesh::write(to, &m, &name)?)
}

/// "50%", "1200" (longest side), "1200w", "800h", "1200x800", "500kb", "2 MB"
pub fn parse_size(s: &str) -> Res<Resize> {
    let t: String = s.to_lowercase().replace('×', "x").replace(',', "").split_whitespace().collect();
    let cut = t.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(t.len());
    let (n, unit) = t.split_at(cut);
    let bad = || format!("\"{s}\" isn't a size. Try 50%, 1200, 1200x800 or 500 KB.");
    let v: f64 = n.parse().ok().filter(|v| *v > 0. && *v < 1e12).ok_or_else(bad)?;
    Ok(match unit {
        "%" | "percent" => Resize::Percent(v), "" | "px" | "pixels" => Resize::Longest(v as u32), "w" | "wide" | "pxwide" => Resize::Width(v as u32), "h" | "high" | "tall" | "pxhigh" => Resize::Height(v as u32),
        "kb" | "k" => Resize::Bytes((v * 1e3) as u64), "mb" | "m" => Resize::Bytes((v * 1e6) as u64),
        u => Resize::Within(v as u32, u.strip_prefix('x').and_then(|h| h.trim_end_matches("px").parse().ok()).filter(|h| *h > 0).ok_or_else(bad)?),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sizes() {
        for (s, r) in [("50%", Resize::Percent(50.)), ("1200", Resize::Longest(1200)), ("1200px", Resize::Longest(1200)), ("1200w", Resize::Width(1200)), ("800 h", Resize::Height(800)), ("1200 × 800", Resize::Within(1200, 800)), ("500 KB", Resize::Bytes(500_000)), ("1.5mb", Resize::Bytes(1_500_000)), ("1,200", Resize::Longest(1200))] { assert_eq!(parse_size(s).unwrap(), r, "{s}") }
        for s in ["", "0", "-5", "big", "10x", "x10", "10x0", "5 cats"] { assert!(parse_size(s).is_err(), "{s}") }
        assert_eq!(fit((4000, 3000), Resize::Longest(1200)).unwrap(), (1200, 900));
        assert_eq!(fit((3000, 4000), Resize::Within(1000, 1000)).unwrap(), (750, 1000));
        assert_eq!(fit((4000, 10), Resize::Percent(1.)).unwrap(), (40, 1));
        assert!(fit((4000, 3000), Resize::Percent(5000.)).is_err());
        assert_eq!((bytes(499_600).as_str(), bytes(1_540_000).as_str()), ("500KB", "1.5MB"));
    }
    #[test]
    fn squeezing_gets_close_without_going_over() {
        for lossy in [true, false] { for limit in [5_000u64, 40_000, 300_000, 900_000, 5_000_000, 50_000_000] {
            let (mut tries, mut got) = (0, 0);
            let make = |w: u32, h: u32, q: u8| (w as f64 * h as f64 * if lossy { (q as f64 / 100.).powi(3) * 0.8 } else { 1.5 }) as u64 + 600;
            let (w, h, q) = squeeze(limit, (4000, 3000), lossy, 90, |w, h, q| { tries += 1; got = make(w, h, q); Ok(got) }).unwrap();
            let b = make(w, h, q);
            assert!(b <= limit && (b as f64 > limit as f64 * 0.8 || (w, q) == (4000, 90)), "{lossy} {limit}: {w}x{h} q{q} = {b}");
            assert!(tries <= 14, "{tries}");
        } }
        assert!(squeeze(100, (4000, 3000), true, 90, |_, _, _| Ok(5000)).is_err());
    }
}
