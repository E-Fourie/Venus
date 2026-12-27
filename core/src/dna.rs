//! DNA, RNA and protein sequences: SnapGene, GenBank, EMBL, FASTA, FASTQ and Sanger traces, to FASTA, GenBank, FASTQ,
//! GFF3 and CSV, and the simple changes: to RNA or DNA, the other strand, and protein.
use crate::convert::{save, taken, Options, Res};
use crate::types::{free_name, stem};
use std::fmt::Write;
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Clone, Default, Debug)]
pub struct Record { pub name: String, pub about: String, pub seq: String, pub circular: bool, /// one for each letter
    pub quality: Option<Vec<u8>>, pub features: Vec<Feature> }
#[derive(Clone, Default, Debug)]
pub struct Feature { pub kind: String, /// as GenBank writes it: complement(join(1..10,20..30))
    pub place: String, pub notes: Vec<(String, Option<String>)> }
impl Feature { fn note(&self, k: &str) -> Option<&str> { self.notes.iter().find(|n| n.0 == k).and_then(|n| n.1.as_deref()) } }

/// What each is called, what it does, and what's added to the name of the copy.
pub const ACTS: [(&str, &str, &str, &str); 4] = [
    ("revcomp", "Reverse complement", "The other strand, read forwards", " reverse complement"), ("rna", "To RNA", "T becomes U", " RNA"),
    ("dna", "To DNA", "U becomes T", " DNA"), ("protein", "To protein", "Each marked gene, or the whole sequence from its first base", " protein"),
];

// ---- reading -----------------------------------------------------------------------------------------------------
const MOST: u64 = 1 << 30;
pub fn read(file: &Path) -> Res<Vec<Record>> {
    let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let size = std::fs::metadata(file).map_err(|_| format!("{name} isn't there."))?.len();
    let large = || format!("{name} is too large: Venus can take up to 1 GB of sequence.");
    if size > MOST { return Err(large()) }
    let mut b = std::fs::read(file).map_err(|e| format!("Couldn't read {name}: {e}"))?;
    if b.starts_with(&[0x1f, 0x8b]) {
        let mut out = vec![];
        flate2::read::MultiGzDecoder::new(b.as_slice()).take(MOST + 1).read_to_end(&mut out).map_err(|_| format!("{name} is damaged."))?;
        if out.len() as u64 > MOST { return Err(large()) }
        b = out;
    }
    // By what's inside, as names are often wrong
    let l = if b.first() == Some(&9) && b.get(5..13) == Some(b"SnapGene") { snapgene(&b).map(|r| vec![r]) } else if b.starts_with(b"ABIF") { trace(&b).map(|r| vec![r]) } else { written(&String::from_utf8_lossy(&b)) };
    let l = l.map_err(|e| format!("{name} {e}"))?;
    if l.is_empty() || l.iter().all(|r| r.seq.is_empty()) { return Err(format!("{name} has no sequence in it.")) }
    Ok(l)
}
fn written(t: &str) -> Res<Vec<Record>> {
    let t = t.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    let t = t.trim_start();
    if t.starts_with('>') || t.starts_with(';') { fasta(t) } else if t.starts_with('@') { fastq(t) } else if t.starts_with("ID ") { Ok(annotated(t, true)) } else if t.starts_with("LOCUS") || t.contains("\nLOCUS ") { Ok(annotated(&t[t.find("LOCUS").unwrap_or(0)..], false)) } else {
        // Only letters. DNAStar puts a heading above them, ending in ^^
        let seq = t.rsplit("^^").next().unwrap_or("").chars().filter(|c| !c.is_whitespace() && !c.is_ascii_digit()).collect::<String>();
        if seq.is_empty() || !nucleic(&seq) { return Err("isn't a sequence file Venus knows.".into()) }
        Ok(vec![Record { seq, ..Default::default() }])
    }
}
/// The name, then what it says about it
fn heading(s: &str) -> (String, String) { let s = s.trim(); let (a, b) = s.split_once(char::is_whitespace).unwrap_or((s, "")); (a.into(), b.trim().into()) }
fn letters(line: &str, out: &mut String) -> Res<()> {
    for c in line.chars().filter(|c| !c.is_whitespace()) { if c.is_ascii_alphabetic() || "*-.".contains(c) { out.push(c) } else { return Err(format!("has something that isn't a sequence in it: \"{c}\".")) } }
    Ok(())
}
fn fasta(t: &str) -> Res<Vec<Record>> {
    let mut l: Vec<Record> = vec![];
    for line in t.lines() {
        if let Some(h) = line.strip_prefix('>') { let (name, about) = heading(h); l.push(Record { name, about, ..Default::default() }) } else if line.starts_with(';') { } else if let Some(r) = l.last_mut() { letters(line, &mut r.seq)? } else if !line.trim().is_empty() { return Err("isn't a FASTA file.".into()) }
    }
    Ok(l)
}
fn fastq(t: &str) -> Res<Vec<Record>> {
    let bad = || "is damaged: a read has the wrong number of quality scores.".to_string();
    let (mut l, mut lines) = (vec![], t.lines().peekable());
    while let Some(h) = lines.next() {
        if h.trim().is_empty() { continue }
        let (name, about) = heading(h.strip_prefix('@').ok_or_else(bad)?);
        let (mut seq, mut q) = (String::new(), vec![]);
        loop { let s = lines.next().ok_or_else(bad)?; if s.starts_with('+') { break } letters(s, &mut seq)? }
        // A line of scores can start with @ too, so it's the count that says when they end
        while q.len() < seq.len() || (seq.is_empty() && lines.peek().is_some_and(|s| s.trim().is_empty())) { let s = lines.next().ok_or_else(bad)?; for c in s.trim_end().bytes() { q.push(c.checked_sub(33).filter(|q| *q <= 93).ok_or_else(bad)?) } if seq.is_empty() { break } }
        if q.len() != seq.len() { return Err(bad()) }
        l.push(Record { name, about, seq, quality: Some(q), ..Default::default() });
    }
    Ok(l)
}
/// GenBank or EMBL. Both write their features the same way.
fn annotated(t: &str, embl: bool) -> Vec<Record> {
    #[derive(PartialEq)]
    enum In { Other, About, Features, Letters }
    let (mut l, mut r, mut at, mut open) = (vec![], Record::default(), In::Other, false);
    let mut begun = false;
    let mut end = |r: &mut Record| { r.seq.make_ascii_uppercase(); let mut r = std::mem::take(r); for f in &mut r.features { for n in &mut f.notes { if let Some(v) = &mut n.1 { if v.len() > 1 && v.starts_with('"') { *v = v[1..].strip_suffix('"').unwrap_or(&v[1..]).replace("\"\"", "\"") } } } } l.push(r) };
    for line in t.lines() {
        if line.trim_end() == "//" { if begun { end(&mut r) } begun = false; at = In::Other; open = false; continue }
        let head = line.split_whitespace().next().unwrap_or("");
        if embl {
            let rest = line.get(5..).unwrap_or("").trim();
            match line.get(..2).unwrap_or("") {
                "ID" => { begun = true; r.name = rest.split([';', ' ']).next().unwrap_or("").into(); r.circular = rest.split(';').any(|p| p.trim().eq_ignore_ascii_case("circular")); continue }
                "DE" => { if !r.about.is_empty() { r.about.push(' ') } r.about += rest; continue }
                "SQ" => { at = In::Letters; continue }
                "FT" => at = In::Features, "  " if at == In::Letters => {} _ => { continue }
            }
        } else if !line.starts_with(' ') && !head.is_empty() {
            open = false;
            let rest = line[head.len()..].trim();
            at = match head {
                "LOCUS" => {
                    begun = true;
                    let w: Vec<&str> = rest.split_whitespace().collect();
                    let n = w.iter().position(|x| matches!(*x, "bp" | "aa")).unwrap_or(2).saturating_sub(1).clamp(1, w.len().max(1)); // some programs allow spaces in it
                    r.name = w.get(..n).map(|w| w.join("_")).unwrap_or_default();
                    r.circular = w.iter().skip(n).any(|x| x.eq_ignore_ascii_case("circular"));
                    In::Other
                }
                "DEFINITION" => { r.about = rest.trim_end_matches('.').into(); In::About }
                "VERSION" => { if let Some(v) = rest.split_whitespace().next().filter(|v| *v != ".") { r.name = v.into() } In::Other }
                "FEATURES" => In::Features, "ORIGIN" => In::Letters, _ => In::Other,
            };
            continue;
        }
        match at {
            In::About => { r.about = format!("{} {}", r.about, line.trim()).trim_end_matches('.').into() }
            In::Letters => r.seq.extend(line.chars().filter(|c| c.is_ascii_alphabetic() || "*-".contains(*c))),
            In::Features => {
                let line = if embl { format!("  {}", line.get(2..).unwrap_or("")) } else { line.replace('\t', "    ") };
                let text = line.trim();
                let deep = line.len() - line.trim_start().len();
                if text.is_empty() { continue }
                if !open && deep < 15 && !text.starts_with('/') {
                    if text.starts_with("Key ") && text.contains("Location") { continue }
                    let (kind, place) = heading(text);
                    r.features.push(Feature { kind, place: place.replace(' ', ""), notes: vec![] });
                    continue;
                }
                let Some(f) = r.features.last_mut() else { continue };
                if !open && text.starts_with('/') {
                    let (k, v) = match text[1..].split_once('=') { Some((k, v)) => (k, Some(v.to_string())), None => (&text[1..], None) };
                    open = v.as_ref().is_some_and(|v| v.starts_with('"') && v.matches('"').count() % 2 == 1);
                    f.notes.push((k.into(), v));
                } else if let Some((k, Some(v))) = f.notes.last_mut() {
                    // Long values are cut at spaces, except these, which are cut anywhere
                    if k != "translation" { v.push(' ') }
                    *v += text;
                    if open { open = v.matches('"').count() % 2 == 1 }
                } else if f.notes.is_empty() { f.place += &text.replace(' ', "") }
            }
            In::Other => {}
        }
    }
    if begun { end(&mut r) }
    l
}
fn number(b: &[u8], at: usize, n: usize) -> Option<usize> { b.get(at..at.checked_add(n)?).map(|s| s.iter().fold(0, |a, x| a << 8 | *x as usize)) }
/// SnapGene notes are sometimes small web pages
fn plain(s: &str) -> String {
    if !s.contains('<') { return s.trim().into() }
    let (mut out, mut tag) = (String::new(), false);
    for c in s.chars() { match c { '<' => tag = true, '>' if tag => { tag = false; out.push(' ') } _ if !tag => out.push(c), _ => {} } }
    out.replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&").split_whitespace().collect::<Vec<_>>().join(" ")
}
/// Blocks, each a type, a length and what's in it. Only the sequence, notes and features matter here.
fn snapgene(b: &[u8]) -> Res<Record> {
    let (mut r, mut at, mut found) = (Record::default(), 0, false);
    let broken = || "is damaged.".to_string();
    let mut marks = None;
    while at < b.len() {
        let size = number(b, at + 1, 4).ok_or_else(broken)?;
        let d = b.get(at + 5..at + 5 + size).ok_or_else(broken)?;
        match b[at] {
            0 if !d.is_empty() => { found = true; r.circular = d[0] & 1 == 1; letters(&String::from_utf8_lossy(&d[1..]), &mut r.seq)? }
            6 => if let Some(x) = std::str::from_utf8(d).ok().and_then(|t| roxmltree::Document::parse(t).ok()) { if let Some(t) = x.descendants().find(|n| n.has_tag_name("Description")).and_then(|n| n.text()) { r.about = plain(t) } },
            10 => marks = Some(d),
            _ => {}
        }
        at += 5 + size;
    }
    if !found { return Err("has no DNA in it.".into()) }
    let Some(x) = marks.and_then(|d| std::str::from_utf8(d).ok()) else { return Ok(r) };
    let x = roxmltree::Document::parse(x).map_err(|_| broken())?;
    for f in x.descendants().filter(|n| n.has_tag_name("Feature")) {
        let mut parts: Vec<(usize, usize)> = f.children().filter(|n| n.has_tag_name("Segment") && n.attribute("type") != Some("gap")).filter_map(|n| { let (a, b) = n.attribute("range")?.split_once('-')?; Some((a.parse().ok()?, b.parse().ok()?)) }).collect();
        if parts.is_empty() { continue }
        parts = parts.into_iter().flat_map(|(a, b)| if a > b { if r.circular { vec![(a, r.seq.len()), (1, b)] } else { vec![(b, a)] } } else { vec![(a, b)] }).collect();
        let mut place = parts.iter().map(|(a, b)| if a == b { a.to_string() } else { format!("{a}..{b}") }).collect::<Vec<_>>().join(",");
        if parts.len() > 1 { place = format!("join({place})") }
        if f.attribute("directionality") == Some("2") { place = format!("complement({place})") }
        let mut notes: Vec<(String, Option<String>)> = vec![];
        for q in f.children().filter(|n| n.has_tag_name("Q")) {
            let k = q.attribute("name").unwrap_or("note").to_string();
            let all: Vec<_> = q.children().filter(|n| n.has_tag_name("V")).filter_map(|v| ["text", "int", "predef"].iter().find_map(|a| v.attribute(*a))).collect();
            if all.is_empty() { notes.push((k, None)) } else { notes.extend(all.into_iter().map(|v| (k.clone(), Some(plain(v))))) }
        }
        if let Some(n) = f.attribute("name").filter(|_| !notes.iter().any(|n| n.0 == "label")) { notes.insert(0, ("label".into(), Some(n.into()))) }
        r.features.push(Feature { kind: f.attribute("type").unwrap_or("misc_feature").split_whitespace().collect::<Vec<_>>().join("_"), place, notes });
    }
    Ok(r)
}
/// The letters and their scores from a Sanger trace (.ab1), as edited if someone has, or as the machine called them.
fn trace(b: &[u8]) -> Res<Record> {
    let broken = || "is damaged.".to_string();
    let (count, start) = (number(b, 18, 4).ok_or_else(broken)?, number(b, 26, 4).ok_or_else(broken)?);
    let get = |tag: &[u8], n: usize| (0..count.min(100_000)).find_map(|i| {
        let e = start.checked_add(i * 28)?;
        if b.get(e..e + 4)? != tag || number(b, e + 4, 4)? != n { return None }
        let size = number(b, e + 16, 4)?;
        let at = if size <= 4 { e + 20 } else { number(b, e + 20, 4)? };
        b.get(at..at.checked_add(size)?)
    });
    for n in [1, 2] {
        let Some(s) = get(b"PBAS", n).filter(|s| !s.is_empty()) else { continue };
        let seq: String = s.iter().map(|c| *c as char).filter(|c| c.is_ascii_alphabetic() || *c == '-').collect();
        let quality = get(b"PCON", n).filter(|q| q.len() == seq.len() && q.iter().all(|x| *x <= 93)).map(<[u8]>::to_vec);
        let name = get(b"SMPL", 1).and_then(|s| s.get(1..)).map(|s| String::from_utf8_lossy(s).trim().replace(char::is_whitespace, "_")).unwrap_or_default();
        return Ok(Record { name, seq, quality, ..Default::default() });
    }
    Err("has no bases called in it.".into())
}

// ---- writing -----------------------------------------------------------------------------------------------------
/// Letters that only stand for amino acids give a protein away.
fn nucleic(s: &str) -> bool { !s.bytes().any(|c| !c.is_ascii() || b"EFIJLOPQXZ".contains(&c.to_ascii_uppercase())) }
fn rna(s: &str) -> bool { let has = |x: u8| s.bytes().any(|c| c.eq_ignore_ascii_case(&x)); has(b'U') && !has(b'T') }
/// One sequence takes the file's name, so the two always agree. Several keep their own.
fn named(mut l: Vec<Record>, file: &str) -> Vec<Record> {
    if let [r] = l.as_mut_slice() { r.name = file.into(); return l }
    for (i, r) in l.iter_mut().enumerate() { if r.name.is_empty() { r.name = format!("{file}_{}", i + 1) } }
    l
}
fn write_fasta(l: &[Record]) -> String {
    let mut o = String::with_capacity(l.iter().map(|r| r.seq.len() + r.name.len() + r.about.len() + 4).sum());
    for r in l { o.push('>'); o += &r.name; if l.len() > 1 && !r.about.is_empty() { o.push(' '); o += &r.about } o.push('\n'); o += &r.seq; o.push('\n') }
    o
}
/// GenBank lines are 80 wide: cut at a space or comma when there is one.
fn wrap(first: &str, indent: usize, text: &str, tight: bool, out: &mut String) {
    let w = 79 - indent;
    let (mut rest, mut lead) = (text.to_string(), first.to_string());
    loop {
        let cut = if rest.chars().count() <= w { rest.len() } else {
            let most = rest.char_indices().nth(w).map(|x| x.0).unwrap_or(rest.len());
            if tight { most } else { rest[..most].rfind([' ', ',']).filter(|i| *i > 0).map(|i| i + 1).unwrap_or(most) }
        };
        let _ = writeln!(out, "{lead:<indent$}{}", rest[..cut].trim_end());
        rest = rest[cut..].to_string();
        if rest.trim().is_empty() { return }
        lead.clear();
    }
}
fn write_genbank(l: &[Record], today: &str) -> String {
    const BARE: [&str; 11] = ["codon_start", "transl_table", "number", "estimated_length", "citation", "compare", "direction", "rpt_type", "rpt_unit_range", "anticodon", "transl_except"];
    let mut o = String::new();
    for r in l {
        let name: String = r.name.split_whitespace().collect::<Vec<_>>().join("_");
        let n = r.seq.len().to_string();
        let gap = 28usize.saturating_sub(name.chars().count() + n.len()).max(1);
        let _ = writeln!(o, "LOCUS       {name}{:gap$}{n} bp    {:<6}  {:<8} SYN {today}", "", if rna(&r.seq) { "RNA" } else { "DNA" }, if r.circular { "circular" } else { "linear" });
        wrap("DEFINITION  ", 12, &if r.about.is_empty() { ".".into() } else { format!("{}.", r.about) }, false, &mut o);
        let _ = writeln!(o, "ACCESSION   {name}\nVERSION     {name}\nKEYWORDS    .\nSOURCE      .\n  ORGANISM  .\nFEATURES             Location/Qualifiers");
        for f in &r.features {
            wrap(&format!("     {:<15} ", f.kind), 21, &f.place, false, &mut o);
            for (k, v) in &f.notes {
                let t = match v { None => format!("/{k}"), Some(v) if BARE.contains(&k.as_str()) => format!("/{k}={v}"), Some(v) => format!("/{k}=\"{}\"", v.replace('"', "\"\"")) };
                wrap("", 21, &t, k == "translation", &mut o);
            }
        }
        o += "ORIGIN\n";
        let s = r.seq.to_ascii_lowercase();
        for (i, line) in s.as_bytes().chunks(60).enumerate() {
            let _ = write!(o, "{:>9}", i * 60 + 1);
            for ten in line.chunks(10) { o.push(' '); o += std::str::from_utf8(ten).unwrap_or("") }
            o.push('\n');
        }
        o += "//\n";
    }
    o
}
/// The pieces of a feature in the order they're read: from, to, and whether on the other strand. Pieces that are in
/// another file are left out.
fn pieces(s: &str) -> Vec<(usize, usize, bool)> {
    if let Some(i) = s.strip_prefix("complement(").and_then(|s| s.strip_suffix(')')) { return pieces(i).into_iter().rev().map(|(a, b, r)| (a, b, !r)).collect() }
    if let Some(i) = ["join(", "order(", "bond("].iter().find_map(|p| s.strip_prefix(p)).and_then(|s| s.strip_suffix(')')) {
        let (mut l, mut deep, mut from) = (vec![], 0, 0);
        for (k, c) in i.char_indices() { match c { '(' => deep += 1, ')' => deep -= 1, ',' if deep == 0 => { l.extend(pieces(&i[from..k])); from = k + 1 } _ => {} } }
        l.extend(pieces(&i[from..]));
        return l;
    }
    if s.contains([':', '(']) { return vec![] }
    let n = |x: &str| x.trim_matches(['<', '>']).parse::<usize>().ok();
    let (a, b) = s.split_once("..").or_else(|| s.split_once('^')).unwrap_or((s, s));
    match (n(a), n(b)) { (Some(a), Some(b)) if a > 0 && b > 0 => vec![(a.min(b), a.max(b), false)], _ => vec![] }
}
fn write_gff(l: &[Record]) -> String {
    let safe = |s: &str, more: &str| s.chars().map(|c| if c == '%' || c.is_control() || more.contains(c) { format!("%{:02X}", c as u32) } else { c.to_string() }).collect::<String>();
    let mut o = String::from("##gff-version 3\n");
    for r in l { let _ = writeln!(o, "##sequence-region {} 1 {}", safe(&r.name, " >"), r.seq.len()); }
    for r in l {
        let id = safe(&r.name, " >");
        for (i, f) in r.features.iter().enumerate() {
            let mut notes = vec![format!("ID=f{}", i + 1)];
            if let Some(n) = ["label", "gene", "locus_tag", "product"].iter().find_map(|k| f.note(k)) { notes.push(format!("Name={}", safe(n, ";=&,"))) }
            if r.circular && f.kind == "source" { notes.push("Is_circular=true".into()) }
            let mut done: Vec<&str> = vec![];
            for (k, _) in &f.notes {
                if done.contains(&k.as_str()) || k == "translation" { continue }
                done.push(k);
                let v: Vec<String> = f.notes.iter().filter(|n| n.0 == *k).map(|n| safe(n.1.as_deref().unwrap_or("true"), ";=&,")).collect();
                notes.push(format!("{}={}", safe(&k.to_lowercase(), ";=&, "), v.join(",")));
            }
            let mut phase = f.note("codon_start").and_then(|c| c.trim().parse::<usize>().ok()).unwrap_or(1).clamp(1, 3) - 1;
            for (a, b, back) in pieces(&f.place) {
                let p = if f.kind == "CDS" { phase.to_string() } else { ".".into() };
                let _ = writeln!(o, "{id}\tVenus\t{}\t{a}\t{b}\t.\t{}\t{p}\t{}", safe(&f.kind, " "), if back { '-' } else { '+' }, notes.join(";"));
                phase = (3 - ((b - a + 1 + 3 - phase) % 3)) % 3;
            }
        }
    }
    o
}
fn write_csv(l: &[Record]) -> String {
    let q = |s: &str| if s.contains([',', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.into() };
    let mut o = String::from("name,description,length,gc_percent,sequence\n");
    for r in l {
        let n = |of: &[u8]| r.seq.bytes().filter(|c| of.contains(&c.to_ascii_uppercase())).count();
        let (gc, all) = (n(b"GCS"), n(b"ACGTUSW"));
        let gc = if all > 0 && nucleic(&r.seq) { format!("{:.1}", gc as f64 * 100. / all as f64) } else { String::new() };
        let _ = writeln!(o, "{},{},{},{gc},{}", q(&r.name), q(&r.about), r.seq.len(), r.seq);
    }
    o
}
pub fn convert(file: &Path, to: &str, out: &Path) -> Res<Vec<u8>> {
    let l = named(read(file)?, &stem(out));
    let name = || file.file_name().unwrap_or_default().to_string_lossy().into_owned();
    Ok(match to {
        "fa" => write_fasta(&l),
        "gb" => { if l.iter().any(|r| !nucleic(&r.seq)) { return Err(format!("{} looks like protein, which Venus can't save as GenBank.", name())) } write_genbank(&l, &chrono::Local::now().format("%d-%b-%Y").to_string().to_uppercase()) }
        "csv" => write_csv(&l),
        "gff" => { if l.iter().all(|r| r.features.is_empty()) { return Err(format!("{} has no features marked in it.", name())) } write_gff(&l) }
        "fastq" => {
            let mut o = String::new();
            for r in &l {
                let q = r.quality.as_ref().ok_or(format!("{} has no quality scores. Only FASTQ files and Sanger traces do.", name()))?;
                let _ = write!(o, "@{}{}{}\n{}\n+\n", r.name, if r.about.is_empty() || l.len() == 1 { "" } else { " " }, if l.len() == 1 { "" } else { &r.about }, r.seq);
                o.extend(q.iter().map(|q| (q + 33) as char));
                o.push('\n');
            }
            o
        }
        _ => return Err(format!("{} can't be saved as {}.", name(), to.to_uppercase())),
    }.into_bytes())
}

// ---- changing ----------------------------------------------------------------------------------------------------
/// What each letter can stand for, as one bit each for A, C, G and T
fn bits(c: u8) -> u8 { match c.to_ascii_uppercase() { b'A' => 1, b'C' => 2, b'G' => 4, b'T' | b'U' => 8, b'R' => 5, b'Y' => 10, b'S' => 6, b'W' => 9, b'K' => 12, b'M' => 3, b'B' => 14, b'D' => 13, b'H' => 11, b'V' => 7, b'N' => 15, _ => 0 } }
pub fn revcomp(s: &str) -> String {
    let u = rna(s);
    s.bytes().rev().map(|c| {
        let b = bits(c);
        if b == 0 { return c as char }
        let other = (b & 1) << 3 | (b & 2) << 1 | (b & 4) >> 1 | (b & 8) >> 3;
        let x = b"-ACMGRSVTWYHKDBN"[other as usize];
        let x = if x == b'T' && u { b'U' } else { x };
        (if c.is_ascii_lowercase() { x.to_ascii_lowercase() } else { x }) as char
    }).collect()
}
/// The standard code. X where the letters could mean more than one amino acid.
fn amino(c: &[u8]) -> char {
    const CODE: &[u8; 64] = b"KNKNTTTTRSRSIIMIQHQHPPPPRRRRLLLLEDEDAAAAGGGGVVVV*Y*YSSSS*CWCLFLF"; // A C G T, first letter slowest
    let mut is = None;
    let m: Vec<u8> = c.iter().map(|x| bits(*x)).collect();
    if c == b"---" { return '-' }
    if m.contains(&0) { return 'X' }
    for i in 0..64 { if m[0] >> (i / 16) & 1 == 1 && m[1] >> (i / 4 % 4) & 1 == 1 && m[2] >> (i % 4) & 1 == 1 { if is.is_some_and(|x| x != CODE[i]) { return 'X' } is = Some(CODE[i]) } }
    is.unwrap_or(b'X') as char
}
fn translate(s: &str) -> String { s.as_bytes().chunks_exact(3).map(amino).collect() }
fn proteins(l: &[Record]) -> Vec<Record> {
    let mut out = vec![];
    for r in l {
        for f in r.features.iter().filter(|f| f.kind == "CDS" && !f.notes.iter().any(|n| n.0.starts_with("pseudo"))) {
            let seq = match f.note("translation").map(|t| t.split_whitespace().collect::<String>()).filter(|t| !t.is_empty()) {
                Some(t) => t, // as published, which allows for codes other than the standard one
                None => {
                    if f.note("transl_table").is_some_and(|t| !matches!(t.trim(), "1" | "11")) { continue }
                    let s: String = pieces(&f.place).into_iter().filter_map(|(a, b, back)| { let s = r.seq.get(a - 1..b)?; Some(if back { revcomp(s) } else { s.into() }) }).collect();
                    let from = f.note("codon_start").and_then(|c| c.trim().parse::<usize>().ok()).unwrap_or(1).clamp(1, 3) - 1;
                    let mut p = translate(s.get(from..).unwrap_or(""));
                    if p.ends_with('*') { p.pop(); }
                    // GTG and TTG also start genes, and are read as M there
                    if f.note("transl_table").is_some_and(|t| t.trim() == "11") && !f.place.contains('<') && s.get(..3).is_some_and(|c| ["GTG", "TTG", "CTG", "GUG", "UUG", "CUG"].contains(&c.to_uppercase().as_str())) { p.replace_range(..1, "M") }
                    p
                }
            };
            if seq.is_empty() { continue }
            let name = ["protein_id", "locus_tag", "gene", "label", "product"].iter().find_map(|k| f.note(k)).map(|n| n.split_whitespace().collect::<Vec<_>>().join("_")).unwrap_or_default();
            out.push(Record { name, about: f.note("product").unwrap_or("").into(), seq, ..Default::default() });
        }
    }
    if out.is_empty() { l.iter().map(|r| Record { name: r.name.clone(), about: r.about.clone(), seq: translate(&r.seq), ..Default::default() }).filter(|r| !r.seq.is_empty()).collect() } else { out }
}
/// Change the sequence itself, saved as FASTA.
pub fn work(file: &Path, act: &str, o: &Options) -> Res<Vec<PathBuf>> {
    let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let extra = ACTS.iter().find(|a| a.0 == act).ok_or(format!("There's no sequence tool called {act}."))?.3;
    let dir = o.folder(file)?;
    if crate::types::kind(file).is_some_and(|k| k != crate::types::Kind::Dna) { return Err(format!("{name} isn't a sequence.")) }
    let l = read(file)?;
    if let Some(r) = l.iter().find(|r| !nucleic(&r.seq)) { return Err(format!("{} is protein, not DNA or RNA.", if l.len() > 1 { &r.name } else { &name })) }
    let swap = |s: &str, a: [char; 2], b: [char; 2]| s.chars().map(|c| if c == a[0] { b[0] } else if c == a[1] { b[1] } else { c }).collect::<String>();
    let each = |f: &dyn Fn(&str) -> String| l.iter().map(|r| Record { seq: f(&r.seq), name: r.name.clone(), about: r.about.clone(), ..Default::default() }).collect::<Vec<_>>();
    let new = match act { "rna" => each(&|s| swap(s, ['T', 't'], ['U', 'u'])), "dna" => each(&|s| swap(s, ['U', 'u'], ['T', 't'])), "revcomp" => each(&revcomp), _ => proteins(&l) };
    if new.is_empty() { return Err(format!("{name} is too short to make a protein.")) }
    let out = free_name(&dir, file, extra, "fa", &taken);
    let text = write_fasta(&named(new, &stem(&out)));
    save(vec![out], |t| std::fs::write(&t[0], text).map_err(|e| e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strands_and_proteins() {
        assert_eq!(revcomp("AAcgNRt-"), "-aYNcgTT");
        assert_eq!(revcomp("AUGC"), "GCAU");
        for c in "ACGTRYSWKMBDHVN".chars() { assert_eq!(revcomp(&revcomp(&c.to_string())), c.to_string()) }
        assert_eq!(translate("ATGGCNTTRTAYTGGNNNTAAat"), "MALYWX*");
        assert_eq!(translate("AUGUUUAUU"), "MFI");
    }
    #[test]
    fn places() {
        assert_eq!(pieces("complement(join(1..10,<20..>30))"), [(20, 30, true), (1, 10, true)]);
        assert_eq!(pieces("join(complement(5..6),9)"), [(5, 6, true), (9, 9, false)]);
        assert_eq!(pieces("join(J00194.1:1..5,7..9)"), [(7, 9, false)]);
        for s in ["", "join(", "0..5", "a..b", "complement()", ")", "one-of(3,5)..9"] { assert!(pieces(s).is_empty(), "{s}") }
    }
    #[test]
    fn broken_files_say_so_and_never_crash() {
        let mut s = vec![9, 0, 0, 0, 14]; s.extend(b"SnapGene\0\x01\0\x01\0\x01\0\0\0\0\x05\x01ACGT\x0a\0\0\0\x15<Features></Features>");
        assert_eq!(snapgene(&s).unwrap().seq, "ACGT");
        let mut n = 9u32;
        for i in 0..s.len() { let _ = snapgene(&s[..i]); let mut t = s.clone(); n = n.wrapping_mul(1664525).wrapping_add(1013904223); t[i] = (n >> 24) as u8; let _ = snapgene(&t); }
        let g = "LOCUS       a b 9 bp DNA circular\nDEFINITION  é one.\nFEATURES             Location/Qualifiers\n     CDS             1..\n                     9\n                     /note=\"say \"\"hi\"\"\n                     there\"\n                     /pseudo\nORIGIN\n        1 atggcg tga\n//\n";
        let r = &written(g).unwrap()[0];
        assert_eq!((r.name.as_str(), r.circular, r.seq.as_str(), r.features[0].place.as_str(), r.features[0].note("note")), ("a_b", true, "ATGGCGTGA", "1..9", Some("say \"hi\" there")));
        for i in (0..g.len()).filter(|i| g.is_char_boundary(*i)) { let _ = written(&g[..i]); let _ = written(&g[i..]); let _ = annotated(&g[..i], true); }
        for bad in ["hello there", ">a\nAC!T", "@a\nACGT\n+\nII", "@a\nACGT", "%PDF-1.4"] { assert!(written(bad).is_err(), "{bad}") }
        let _ = trace(&[b'A'; 40]);
    }
}
