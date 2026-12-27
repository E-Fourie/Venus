//! Working on PDFs: combine, split, pull out, delete and turn pages, and make files smaller. Text and drawings are kept
//! as they are; only pictures are ever saved again, and only when compressing.
use crate::convert::{bytes, parse_size, save, taken, Options, Res, Resize};
use crate::types::{free_name, page_names};
use lopdf::{content::Content, dictionary, Dictionary, Document, Object, ObjectId, SaveOptions, Stream};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{atomic::{AtomicUsize, Ordering}, Mutex};

#[derive(Clone, Debug, PartialEq)]
pub enum Act { /// to fit in this many bytes, or a sensible balance
    Compress(Option<u64>), /// one file a page, or one for each of these
    Split(Option<String>), Extract(String), Delete(String), /// clockwise, and which pages
    Rotate(i64, Option<String>) }
/// What each is called, and what it does, for lists to choose from. The last part is what else it asks for.
pub const ACTS: [(&str, &str, &str, &str); 7] = [
    ("compress", "Compress", "Smaller file, same pages", "size"), ("split", "Split", "One file for each page", ""), ("extract", "Pull out pages", "Into a new PDF", "pages"),
    ("delete", "Delete pages", "Keeps the rest", "pages"), ("right", "Turn right", "A quarter turn clockwise", ""), ("left", "Turn left", "A quarter turn the other way", ""), ("flip", "Turn upside down", "Half a turn", ""),
];
/// From its name, and the size or pages typed with it
pub fn act(name: &str, detail: &str) -> Res<Act> {
    let d = detail.trim();
    let some = (!d.is_empty()).then(|| d.to_string());
    let need = || some.clone().ok_or("Which pages? For example: 1-3, 5");
    Ok(match name {
        "compress" => Act::Compress(match some { None => None, Some(s) => match parse_size(&s)? { Resize::Bytes(b) => Some(b), _ => return Err("How large may it be? For example: 2 MB".into()) } }),
        "split" => Act::Split(some), "extract" => Act::Extract(need()?), "delete" => Act::Delete(need()?),
        "right" => Act::Rotate(90, some), "left" => Act::Rotate(270, some), "flip" => Act::Rotate(180, some),
        _ => return Err(format!("There's no PDF tool called {name}.")),
    })
}

/// "1-3, 5, 8-" as page numbers, in that order. "-3" is up to 3, "last" the last one, "5-1" backwards.
pub fn pages(s: &str, count: u32) -> Res<Vec<u32>> {
    let bad = |p: &str| format!("\"{p}\" isn't a page. Try 1-3, 5 or 8-.");
    let one = |p: &str| -> Res<u32> {
        let p = p.trim();
        let n = if p.eq_ignore_ascii_case("last") { count } else { p.parse().map_err(|_| bad(p))? };
        if n < 1 || n > count { return Err(if count == 1 { "This PDF has one page.".into() } else { format!("There's no page {n}: this PDF has {count}.") }) }
        Ok(n)
    };
    let mut l = vec![];
    for p in s.replace(['–', '—'], "-").split([',', ';']).map(str::trim).filter(|p| !p.is_empty()) {
        match p.split_once('-') {
            None => l.push(one(p)?),
            Some((a, b)) => {
                if a.trim().is_empty() && b.trim().is_empty() { return Err(bad(p)) }
                let (a, b) = (if a.trim().is_empty() { 1 } else { one(a)? }, if b.trim().is_empty() { count } else { one(b)? });
                if a <= b { l.extend(a..=b) } else { l.extend((b..=a).rev()) }
            }
        }
    }
    if l.is_empty() { Err("Which pages? For example: 1-3, 5".into()) } else { Ok(l) }
}

fn load(file: &Path) -> Res<Document> {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    if !file.exists() { return Err(format!("{name} isn't there.")) }
    let mut d = Document::load(file).map_err(|e| if format!("{e:?}").to_lowercase().contains("password") { format!("{name} has a password.") } else { format!("Couldn't read {name}.") })?;
    // Many PDFs are locked with an empty password, only to ask people not to print or copy
    if d.is_encrypted() { d.decrypt("").map_err(|_| format!("{name} has a password."))? }
    d.trailer.remove(b"Encrypt");
    if d.get_pages().is_empty() { return Err(format!("{name} has no pages Venus can read.")) }
    Ok(d)
}
fn write(mut d: Document, out: &Path) -> Res<()> {
    d.prune_objects();
    d.renumber_objects();
    let mut b = std::io::BufWriter::new(std::fs::File::create(out).map_err(|e| e.to_string())?);
    if d.version.as_str() < "1.5" { d.version = "1.5".into() }
    d.save_with_options(&mut b, SaveOptions::builder().use_object_streams(true).use_xref_streams(true).compression_level(9).build()).map_err(|e| format!("Couldn't save the PDF: {e}"))
}
fn dict(o: &Object) -> Option<&Dictionary> { match o { Object::Dictionary(d) => Some(d), Object::Stream(s) => Some(&s.dict), _ => None } }
fn get<'a>(d: &'a Document, o: &'a Object) -> &'a Object { let mut o = o; for _ in 0..16 { match o { Object::Reference(r) => match d.get_object(*r) { Ok(x) => o = x, Err(_) => return &Object::Null }, _ => return o } } &Object::Null }
fn at<'a>(d: &'a Document, of: &'a Dictionary, key: &[u8]) -> Option<&'a Object> { of.get(key).ok().map(|o| get(d, o)).filter(|o| !matches!(o, Object::Null)) }
fn number(o: &Object) -> Option<f64> { match o { Object::Integer(i) => Some(*i as f64), Object::Real(r) => Some(*r as f64), _ => None } }

/// What a page can take from the groups of pages it's in
const HANDED_DOWN: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];
fn handed_down(d: &Document, page: ObjectId, key: &[u8]) -> Option<Object> {
    let mut at = d.get_dictionary(page).ok()?;
    for _ in 0..64 {
        if let Ok(v) = at.get(key) { return Some(v.clone()) }
        at = d.get_dictionary(at.get(b"Parent").ok()?.as_reference().ok()?).ok()?;
    }
    None
}

/// One PDF from pages of several, each given as page numbers in the order wanted.
fn assemble(sources: Vec<(Document, Vec<u32>)>) -> Res<Document> {
    let single = sources.len() == 1;
    let mut out = Document::with_version("1.5");
    let (mut kids, mut next) = (vec![], 1u32);
    let (mut root, mut info) = (Dictionary::new(), None);
    let mut forms: Vec<(Vec<Object>, Dictionary)> = vec![];
    for (mut d, wanted) in sources {
        d.renumber_objects_with(next);
        let all = d.get_pages();
        let keep: HashSet<ObjectId> = wanted.iter().filter_map(|n| all.get(n).copied()).collect();
        let whole = keep.len() == all.len();
        // Whatever a removed page says must be gone from the file, not only out of sight: links, notes and form
        // boxes can still lead to it
        let notes = |d: &Document, p: &ObjectId| -> Vec<ObjectId> { d.get_dictionary(*p).ok().and_then(|p| at(d, p, b"Annots")).and_then(|a| a.as_array().ok()).map(|a| a.iter().filter_map(|x| x.as_reference().ok()).collect()).unwrap_or_default() };
        let kept_notes: HashSet<ObjectId> = keep.iter().flat_map(|p| notes(&d, p)).collect();
        let gone: Vec<ObjectId> = all.values().filter(|p| !keep.contains(p)).flat_map(|p| notes(&d, p).into_iter().filter(|n| !kept_notes.contains(n)).chain([*p]).collect::<Vec<_>>()).collect();
        let mut seen = HashSet::new();
        for n in &wanted {
            let id = *all.get(n).ok_or("A page is missing from this PDF.")?;
            let mut page = d.get_dictionary(id).map_err(|_| "A page can't be read.")?.clone();
            for k in HANDED_DOWN { if !page.has(k) { if let Some(v) = handed_down(&d, id, k) { page.set(k, v) } } }
            let id = if seen.insert(id) { id } else { d.max_id += 1; (d.max_id, 0) }; // the same page twice
            d.objects.insert(id, page.into());
            kids.push(id);
        }
        for g in &gone { d.objects.remove(g); }
        let catalog = d.catalog().cloned().unwrap_or_default();
        if let Some(Object::Dictionary(f)) = at(&d, &catalog, b"AcroForm") {
            let fields = at(&d, f, b"Fields").and_then(|a| a.as_array().ok()).cloned().unwrap_or_default();
            forms.push((fields.into_iter().filter(|x| !x.as_reference().is_ok_and(|r| gone.contains(&r))).collect(), f.clone()));
        }
        if single {
            root = catalog;
            // These describe every page, including ones that are gone
            if !whole { for k in [&b"StructTreeRoot"[..], b"MarkInfo", b"Outlines", b"PageLabels", b"Threads", b"OpenAction", b"Names", b"Dests"] { root.remove(k); } }
        }
        if info.is_none() { info = d.trailer.get(b"Info").ok().cloned() }
        if d.version > out.version { out.version = d.version.clone() }
        next = d.max_id + 1;
        out.objects.append(&mut d.objects);
        out.max_id = next - 1;
    }
    let tree = out.new_object_id();
    for k in &kids { if let Ok(Object::Dictionary(p)) = out.get_object_mut(*k) { p.set("Parent", tree) } }
    let count = kids.len() as i64;
    out.objects.insert(tree, dictionary! { "Type" => "Pages", "Count" => count, "Kids" => kids.into_iter().map(Object::Reference).collect::<Vec<_>>() }.into());
    root.set("Type", "Catalog");
    root.set("Pages", tree);
    if let Some((_, first)) = forms.first() {
        let mut f = first.clone();
        f.set("Fields", forms.iter().flat_map(|x| x.0.clone()).collect::<Vec<_>>());
        if !single { f.remove(b"XFA"); }
        root.set("AcroForm", f);
    }
    let root = out.add_object(root);
    out.trailer.set("Root", root);
    if let Some(i) = info { out.trailer.set("Info", i) }
    Ok(out)
}

/// Several PDFs into one, in the order given.
pub fn merge(files: &[PathBuf], out: &Path) -> Res<()> {
    let l = files.iter().map(|f| { let d = load(f)?; let n = d.get_pages().len() as u32; Ok((d, (1..=n).collect())) }).collect::<Res<Vec<_>>>()?;
    write(assemble(l)?, out)
}

/// Do something to one PDF. Returns what it saved.
pub fn work(file: &Path, act: &Act, o: &Options) -> Res<Vec<PathBuf>> {
    let dir = o.folder(file)?;
    if crate::types::ext(file) != "pdf" { return Err(format!("{} isn't a PDF.", file.file_name().unwrap_or_default().to_string_lossy())) }
    let name = |extra: &str| free_name(&dir, file, extra, "pdf", &taken);
    let tidy = |s: &str| { let t = s.replace(['–', '—'], "-").split([',', ';']).map(|p| p.split_whitespace().collect::<String>()).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", "); if t.chars().count() > 40 { "some pages".into() } else { t } };
    if let Act::Compress(limit) = act { return compress(file, *limit, name(" compressed"), o) }
    let d = load(file)?;
    let count = d.get_pages().len() as u32;
    match act {
        Act::Compress(_) => unreachable!(),
        Act::Extract(s) => { let l = pages(s, count)?; let word = if l.len() == 1 { "page" } else { "pages" }; save(vec![name(&format!(" {word} {}", tidy(s)))], |t| write(assemble(vec![(d, l)])?, &t[0])) }
        Act::Delete(s) => {
            let cut: BTreeSet<u32> = pages(s, count)?.into_iter().collect();
            let l: Vec<u32> = (1..=count).filter(|n| !cut.contains(n)).collect();
            if l.is_empty() { return Err("That would delete every page.".into()) }
            save(vec![name(&format!(" without {}", tidy(s)))], |t| write(assemble(vec![(d, l)])?, &t[0]))
        }
        Act::Split(None) if count == 1 => Err("This PDF has one page.".into()),
        Act::Split(None) => save(page_names(&dir, file, "pdf", count as usize, &taken), |t| { for (i, p) in t.iter().enumerate() { write(assemble(vec![(d.clone(), vec![i as u32 + 1])])?, p)? } Ok(()) }),
        Act::Split(Some(s)) => {
            let parts = s.split([',', ';']).map(str::trim).filter(|p| !p.is_empty()).map(|p| pages(p, count)).collect::<Res<Vec<_>>>()?;
            if parts.is_empty() { return Err("Split where? For example: 1-3, 4-6".into()) }
            save(page_names(&dir, file, "pdf", parts.len(), &taken), |t| { for (l, p) in parts.into_iter().zip(t) { write(assemble(vec![(d.clone(), l)])?, p)? } Ok(()) })
        }
        Act::Rotate(by, which) => {
            let turn: HashSet<u32> = match which { Some(s) => pages(s, count)?.into_iter().collect(), None => (1..=count).collect() };
            let mut d = d;
            for (n, id) in d.get_pages() {
                if !turn.contains(&n) { continue }
                let now = handed_down(&d, id, b"Rotate").and_then(|r| number(get(&d, &r))).unwrap_or(0.) as i64;
                if let Ok(Object::Dictionary(p)) = d.get_object_mut(id) { p.set("Rotate", (now + by).rem_euclid(360)) }
            }
            save(vec![name(" turned")], |t| write(d, &t[0]))
        }
    }
}

// ---- making it smaller -------------------------------------------------------------------------------------------
type Matrix = [f64; 6];
fn times(a: Matrix, b: Matrix) -> Matrix { [a[0] * b[0] + a[1] * b[2], a[0] * b[1] + a[1] * b[3], a[2] * b[0] + a[3] * b[2], a[2] * b[1] + a[3] * b[3], a[4] * b[0] + a[5] * b[2] + b[4], a[4] * b[1] + a[5] * b[3] + b[5]] }
fn six(l: &[Object]) -> Option<Matrix> { let v: Vec<f64> = l.iter().filter_map(number).collect(); v.try_into().ok() }

/// How large each picture is drawn, in inches: the largest, if it's drawn more than once.
fn drawn(d: &Document) -> HashMap<ObjectId, (f64, f64)> {
    fn walk(d: &Document, code: &[u8], res: &Dictionary, start: Matrix, deep: u8, seen: &mut HashMap<ObjectId, (f64, f64)>) {
        let Ok(c) = Content::decode(code) else { return };
        let things = at(d, res, b"XObject").and_then(dict);
        let (mut m, mut stack) = (start, vec![]);
        for op in c.operations {
            match op.operator.as_str() {
                "q" => stack.push(m), "Q" => m = stack.pop().unwrap_or(m),
                "cm" => if let Some(x) = six(&op.operands) { m = times(x, m) },
                "Do" => {
                    let Some(id) = op.operands.first().and_then(|n| n.as_name().ok()).and_then(|n| things?.get(n).ok()).and_then(|o| o.as_reference().ok()) else { continue };
                    let Ok(Object::Stream(s)) = d.get_object(id) else { continue };
                    if s.dict.get(b"Subtype").and_then(Object::as_name).is_ok_and(|n| n == b"Form") {
                        if deep >= 8 { continue }
                        let inner = at(d, &s.dict, b"Matrix").and_then(|a| six(a.as_array().ok()?)).unwrap_or([1., 0., 0., 1., 0., 0.]);
                        let own = at(d, &s.dict, b"Resources").and_then(dict).unwrap_or(res);
                        if let Ok(code) = s.get_plain_content() { walk(d, &code, own, times(inner, m), deep + 1, seen) }
                    } else {
                        let (w, h) = (m[0].hypot(m[1]) / 72., m[2].hypot(m[3]) / 72.);
                        let e = seen.entry(id).or_insert((0., 0.));
                        *e = (e.0.max(w), e.1.max(h));
                    }
                }
                _ => {}
            }
        }
    }
    let mut seen = HashMap::new();
    for id in d.get_pages().into_values() {
        let res = handed_down(d, id, b"Resources");
        let empty = Dictionary::new();
        let res = res.as_ref().and_then(|r| dict(get(d, r))).unwrap_or(&empty);
        let unit = d.get_dictionary(id).ok().and_then(|p| at(d, p, b"UserUnit")).and_then(number).unwrap_or(1.);
        walk(d, &d.get_page_content(id), res, [unit, 0., 0., unit, 0., 0.], 0, &mut seen);
    }
    seen
}

/// A picture's pixels, 1 (grey) or 3 (colour) bytes each. None for the kinds that are left alone.
fn pixels(d: &Document, s: &Stream) -> Option<(u32, u32, u8, Vec<u8>)> {
    let whole = |k: &[u8]| at(d, &s.dict, k).and_then(|o| o.as_i64().ok());
    let (w, h) = (u32::try_from(whole(b"Width")?).ok()?, u32::try_from(whole(b"Height")?).ok()?);
    if w < 32 || h < 32 || w as u64 * h as u64 > 200_000_000 || whole(b"BitsPerComponent")? != 8 { return None }
    if s.dict.has(b"Decode") || s.dict.has(b"ImageMask") || at(d, &s.dict, b"Mask").is_some_and(|m| m.as_array().is_ok()) { return None }
    let filters: Vec<&[u8]> = match at(d, &s.dict, b"Filter") { None => vec![], Some(Object::Name(n)) => vec![n], Some(Object::Array(a)) => a.iter().filter_map(|n| get(d, n).as_name().ok()).collect(), _ => return None };
    // How many numbers make a colour. Print colours (four of them) and spot colours are left alone.
    let space = at(d, &s.dict, b"ColorSpace")?;
    let n = match space {
        Object::Name(n) => match n.as_slice() { b"DeviceRGB" | b"RGB" => 3, b"DeviceGray" | b"G" => 1, _ => return None },
        Object::Array(a) => match get(d, a.first()?).as_name().ok()? {
            b"ICCBased" => at(d, dict(get(d, a.get(1)?))?, b"N")?.as_i64().ok()? as u8, b"CalRGB" => 3, b"CalGray" => 1, _ => return None,
        },
        _ => return None,
    };
    if n != 1 && n != 3 { return None }
    match filters.as_slice() {
        [b"DCTDecode"] => {
            if s.dict.has(b"DecodeParms") { return None }
            let i = image::load_from_memory_with_format(&s.content, image::ImageFormat::Jpeg).ok()?;
            if i.width() != w || i.height() != h { return None }
            match (n, i) { (3, image::DynamicImage::ImageRgb8(p)) => Some((w, h, 3, p.into_raw())), (1, image::DynamicImage::ImageLuma8(p)) => Some((w, h, 1, p.into_raw())), _ => None }
        }
        [b"FlateDecode"] | [] => {
            let odd = at(d, &s.dict, b"DecodeParms").and_then(|p| match p { Object::Array(a) => a.first().map(|x| get(d, x)), p => Some(p) }).and_then(dict).and_then(|p| at(d, p, b"Predictor")).and_then(|p| p.as_i64().ok()) == Some(2);
            let size = w as usize * h as usize * n as usize;
            if odd { return None }
            let raw = if filters.is_empty() { s.content.clone() } else { s.decompressed_content_with_limit(size + 4096).ok()? };
            (raw.len() >= size && raw.len() <= size + 4096).then(|| (w, h, n, raw[..size].to_vec()))
        }
        _ => None,
    }
}
fn jpeg((w, h, n, raw): &(u32, u32, u8, Vec<u8>), nw: u32, nh: u32, q: u8) -> Option<Vec<u8>> {
    use image::{imageops, ExtendedColorType, ImageBuffer, ImageEncoder, Luma, Rgb};
    let raw = if (*w, *h) == (nw, nh) { raw.clone() } else if *n == 3 { imageops::resize(&ImageBuffer::<Rgb<u8>, _>::from_raw(*w, *h, raw.as_slice())?, nw, nh, imageops::FilterType::CatmullRom).into_raw() } else { imageops::resize(&ImageBuffer::<Luma<u8>, _>::from_raw(*w, *h, raw.as_slice())?, nw, nh, imageops::FilterType::CatmullRom).into_raw() };
    let mut out = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, q).write_image(&raw, nw, nh, if *n == 3 { ExtendedColorType::Rgb8 } else { ExtendedColorType::L8 }).ok()?;
    Some(out)
}

/// The same thing stored twice (a logo on every page, or a font in each of the files combined) is kept once.
fn share(d: &mut Document) {
    for _ in 0..3 { // sharing one thing can make those that use it the same too
        let mut first: HashMap<Vec<u8>, ObjectId> = HashMap::new();
        let mut same: BTreeMap<ObjectId, ObjectId> = BTreeMap::new();
        for (id, o) in &d.objects {
            let Object::Stream(s) = o else { continue };
            if s.content.len() < 200 { continue }
            let mut e: Vec<_> = s.dict.iter().filter(|(k, _)| k.as_slice() != b"Length").map(|(k, v)| format!("{}={v:?}", String::from_utf8_lossy(k))).collect();
            e.sort();
            let key = [e.join("|").into_bytes(), s.content.clone()].concat();
            match first.get(&key) { Some(f) => { same.insert(*id, *f); } None => { first.insert(key, *id); } }
        }
        if same.is_empty() { return }
        for id in same.keys() { d.objects.remove(id); }
        fn fix(o: &mut Object, same: &BTreeMap<ObjectId, ObjectId>) {
            match o {
                Object::Reference(r) => if let Some(n) = same.get(r) { *r = *n },
                Object::Array(a) => a.iter_mut().for_each(|x| fix(x, same)),
                Object::Dictionary(m) => m.iter_mut().for_each(|(_, x)| fix(x, same)),
                Object::Stream(s) => s.dict.iter_mut().for_each(|(_, x)| fix(x, same)),
                _ => {}
            }
        }
        d.objects.values_mut().for_each(|o| fix(o, &same));
    }
}

fn compress(file: &Path, limit: Option<u64>, out: PathBuf, _: &Options) -> Res<Vec<PathBuf>> {
    let before = std::fs::metadata(file).map(|m| m.len()).unwrap_or(0);
    let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
    if limit.is_some_and(|l| before <= l) { return Err(format!("{name} is already under {}.", bytes(limit.unwrap()))) }
    let mut d = load(file)?;
    d.prune_objects();
    share(&mut d);
    d.compress();
    let sizes = drawn(&d);
    let pictures: Vec<ObjectId> = d.objects.iter().filter(|(_, o)| matches!(o, Object::Stream(s) if s.dict.get(b"Subtype").and_then(Object::as_name).is_ok_and(|n| n == b"Image"))).map(|(i, _)| *i).collect();
    // Dots per inch, and quality. The first is hard to tell from the original; the last is for reading on a screen.
    const STEPS: [(f64, u8); 6] = [(220., 82), (150., 72), (120., 62), (96., 52), (72., 42), (50., 32)];
    let shrink = |(dpi, q): (f64, u8)| -> Document {
        let one = |id: &ObjectId| -> Option<Stream> {
            let Ok(Object::Stream(s)) = d.get_object(*id) else { return None };
            let p = pixels(&d, s)?;
            let by = sizes.get(id).filter(|x| x.0 > 0. && x.1 > 0.).map(|x| (dpi / (p.0 as f64 / x.0).min(p.1 as f64 / x.1)).min(1.)).unwrap_or(1.);
            let by = if by > 0.85 { 1. } else { by }; // not worth blurring for
            let to = |x: u32| ((x as f64 * by).round() as u32).max(1);
            let j = jpeg(&p, to(p.0), to(p.1), q)?;
            if j.len() as f64 > s.content.len() as f64 * 0.9 { return None }
            let mut dict = s.dict.clone();
            dict.set("Filter", "DCTDecode");
            dict.remove(b"DecodeParms");
            dict.set("Width", to(p.0) as i64);
            dict.set("Height", to(p.1) as i64);
            Some(Stream::new(dict, j).with_compression(false))
        };
        // On every core, each holding one picture at a time, so memory stays low however many pages there are
        let (next, done) = (AtomicUsize::new(0), Mutex::new(vec![]));
        std::thread::scope(|t| for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()).min(8).min(pictures.len()) {
            t.spawn(|| while let Some(id) = pictures.get(next.fetch_add(1, Ordering::Relaxed)) { if let Some(s) = one(id) { done.lock().unwrap().push((*id, s)) } });
        });
        let mut n = d.clone();
        for (id, s) in done.into_inner().unwrap() { n.objects.insert(id, s.into()); }
        n
    };
    let mut reached = 0;
    save(vec![out], |t| {
        let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(u64::MAX);
        match limit {
            None => {
                write(shrink(STEPS[1]), &t[0])?;
                reached = size(&t[0]);
                if reached as f64 > before as f64 * 0.95 { return Err(format!("{name} is already about as small as it can be.")) }
            }
            Some(l) => {
                for s in STEPS { write(shrink(s), &t[0])?; reached = size(&t[0]); if reached <= l { return Ok(()) } }
                return Err(format!("{name} can't be made that small. The smallest is about {}.", bytes(reached)));
            }
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn page_lists() {
        for (s, l) in [("1-3, 5", vec![1, 2, 3, 5]), ("8-", vec![8, 9, 10]), ("-2", vec![1, 2]), ("3–1", vec![3, 2, 1]), ("last", vec![10]), ("9-last;1", vec![9, 10, 1]), ("2,2", vec![2, 2])] { assert_eq!(pages(s, 10).unwrap(), l, "{s}") }
        for s in ["", ",", "-", "0", "11", "a", "1-2-3", "1-99"] { assert!(pages(s, 10).is_err(), "{s}") }
        assert_eq!(act("compress", "2 MB").unwrap(), Act::Compress(Some(2_000_000)));
        assert!(act("compress", "50%").is_err() && act("delete", " ").is_err());
    }
}
