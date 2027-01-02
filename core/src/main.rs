//! Venus: the Mac app, the command line, the MCP server and what the Raycast extension calls are all this one program.
#[macro_use]
mod convert;
#[cfg(target_os = "macos")]
mod gui;
mod dna;
mod mcp;
mod mesh;
mod office;
mod pdf;
mod raycast;
mod text;
mod time;
mod types;
mod update;

use convert::{Options, Res};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const HELP: &str = "Venus converts files, text and times.

  venus photo.heic --to jpg              one file or many; copies are saved next to the originals
  venus part.step --to stl               3D and CAD: stl 3mf step obj iges dxf glb ply brep off
  venus *.png --to webp --size 500kb     --size also takes 50%, 1200 (longest side), 1200w, 800h, 1200x800
  venus resize photo.jpg 1200            the same type, a new size
  venus combine a.pdf b.pdf scan.jpg     PDFs and images into one PDF
  venus compress report.pdf              a smaller PDF; --size 2mb for one under that
  venus split report.pdf [1-3,4-6]       a PDF for each page, or for each of those
  venus extract report.pdf 1-3,5         those pages as a new PDF
  venus delete report.pdf 4              a copy without those pages
  venus rotate report.pdf right [1-3]    or left, or 180
  venus plasmid.dna --to fa              DNA: fa gb gff csv, from SnapGene, GenBank, EMBL, FASTA, FASTQ, .ab1
  venus revcomp plasmid.gb               the other strand; also venus rna, dna and protein
  venus case snake \"Some text\"           or pipe text in; venus case lists the styles
  venus time \"3pm Friday Sydney to London\"
  venus time 3pm --all                   in every time zone, the Australian states first
  venus types [files]                    what can become what
  venus mcp                              the MCP server, for Claude and other assistants
  venus raycast                          add or update the Raycast extension
  venus update                           get the newest version; --check only looks
  venus link                             lets you type \"venus\" in any terminal

Options: --to TYPE  --size SIZE  --quality 1-100  --folder DIR  --json";

pub fn zones(m: &time::Moment, wanted: &[chrono_tz::Tz]) -> Value {
    let row = |z| { let s = time::show(m, z); json!({ "place": s.place, "zone": s.zone.name(), "time": s.time, "date": s.date, "offset": s.offset, "short": s.short, "days": s.days, "iso": s.iso }) };
    json!({ "from": row(m.from), "to": wanted.iter().map(|z| row(*z)).collect::<Vec<_>>(), "note": m.note, "unix": m.at.timestamp(), "utc": m.at.format("%Y-%m-%dT%H:%M:%SZ").to_string() })
}
/// Where to show a time: the places asked for, or home, the Australian states and the usual ones, then `every` other zone.
pub fn places(m: &time::Moment, every: bool) -> Vec<chrono_tz::Tz> {
    if !m.to.is_empty() { return m.to.clone() }
    let mut l = vec![time::home()];
    let rest = if every { time::REST } else { "" };
    l.extend(time::STATES.iter().map(|(z, _)| *z).chain(time::USUAL).chain(rest.lines()).filter_map(|n| n.parse::<chrono_tz::Tz>().ok()));
    let mut seen = std::collections::HashSet::from([m.from.name()]);
    l.retain(|z: &chrono_tz::Tz| seen.insert(z.name()));
    l
}
/// What a selection can become, for lists to choose from.
pub fn choices(files: &[PathBuf]) -> Value {
    let can = convert::savable();
    let ok: Vec<_> = types::FORMATS.iter().filter(|f| can.contains(&f.id.to_string())).map(|f| {
        let l: Vec<_> = files.iter().filter(|p| types::targets(p).contains(&f.id)).collect();
        json!({ "id": f.id, "name": f.name, "note": f.note, "model": f.of == types::Kind::Model, "dna": f.of == types::Kind::Dna, "files": l })
    }).filter(|v| files.is_empty() || !v["files"].as_array().unwrap().is_empty()).collect();
    let mut known: Vec<_> = files.iter().filter(|p| types::kind(p).is_some()).collect();
    known.sort_by(|a, b| types::natural(a, b));
    // One PDF can be made from any mix of these, so it's still on offer when nothing else is
    let together = files.len() > 1 && files.iter().all(|p| matches!(types::kind(p), Some(types::Kind::Image | types::Kind::Pdf)));
    json!({ "mixed": types::mixed(files), "together": together, "files": known.iter().map(|p| json!({ "path": p, "kind": format!("{:?}", types::kind(p).unwrap()).to_lowercase() })).collect::<Vec<_>>(), "types": ok })
}
pub fn all(files: &[PathBuf], to: Option<&str>, o: &Options, mut each: impl FnMut(&Path, &Res<Vec<PathBuf>>)) -> (Vec<PathBuf>, Vec<(PathBuf, String)>) {
    let (mut saved, mut failed) = (vec![], vec![]);
    for f in files {
        let own = types::same(&types::ext(f));
        // Resizing keeps the type, unless it's one that can be read but not saved
        let r = convert::convert(f, to.unwrap_or(if types::format(&own).is_some() { &own } else { "png" }), o);
        each(f, &r);
        match r { Ok(v) => saved.extend(v), Err(e) => failed.push((f.clone(), e)) }
    }
    (saved, failed)
}

/// The same thing done to each PDF
pub fn edit(files: &[PathBuf], act: &pdf::Act, o: &Options) -> (Vec<PathBuf>, Vec<(PathBuf, String)>) {
    let (mut saved, mut failed) = (vec![], vec![]);
    for f in files { match pdf::work(f, act, o) { Ok(v) => saved.extend(v), Err(e) => failed.push((f.clone(), e)) } }
    (saved, failed)
}

/// The same change to each sequence file
pub fn change(files: &[PathBuf], act: &str, o: &Options) -> (Vec<PathBuf>, Vec<(PathBuf, String)>) {
    let (mut saved, mut failed) = (vec![], vec![]);
    for f in files { match dna::work(f, act, o) { Ok(v) => saved.extend(v), Err(e) => failed.push((f.clone(), e)) } }
    (saved, failed)
}

struct Args { words: Vec<String>, to: Option<String>, json: bool, look: bool, every: bool, o: Options }
fn parse(list: Vec<String>) -> Res<Args> {
    let mut a = Args { words: vec![], to: None, json: false, look: false, every: false, o: Options::default() };
    let mut it = list.into_iter();
    while let Some(x) = it.next() {
        let (k, stuck) = match x.split_once('=') { Some((k, v)) if k.starts_with("--") => (k.to_string(), Some(v.to_string())), _ => (x.clone(), None) };
        let mut value = || stuck.clone().or_else(|| it.next()).ok_or(format!("{k} needs something after it."));
        match k.as_str() {
            "--to" | "-t" => a.to = Some(value()?),
            "--size" | "-s" => a.o.resize = Some(convert::parse_size(&value()?)?),
            "--quality" | "-q" => a.o.quality = value()?.parse().ok().filter(|q| (1..=100).contains(q)).ok_or("--quality is from 1 to 100.")?,
            "--folder" | "-f" => a.o.folder = Some(value()?.into()),
            "--json" => a.json = true,
            "--check" => a.look = true,
            "--all" => a.every = true,
            "--" => a.words.extend(it.by_ref()),
            _ if k.starts_with("--") => return Err(format!("There's no {k}. venus --help lists what there is.")),
            _ => a.words.push(x),
        }
    }
    Ok(a)
}
fn say(s: impl std::fmt::Display) { let _ = writeln!(std::io::stdout(), "{s}"); }
fn paths(w: &[String]) -> Vec<PathBuf> { w.iter().map(PathBuf::from).collect() }

fn main() {
    let list: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).filter(|a| !a.starts_with("-psn")).collect();
    #[cfg(target_os = "macos")]
    if list.is_empty() && std::env::var_os("TERM").is_none() || list.first().is_some_and(|a| a == "--window") { return gui::open() }
    if let Err(e) = cli(list) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
fn cli(mut list: Vec<String>) -> Res<()> {
    let cmd = list.first().cloned().unwrap_or_default();
    const COMMANDS: [&str; 21] = ["update", "revcomp", "rna", "dna", "protein", "merge", "compress", "split", "extract", "delete", "rotate", "resize", "combine", "case", "time", "types", "mcp", "raycast", "link", "convert", "version"];
    if cmd.is_empty() || matches!(cmd.as_str(), "help" | "--help" | "-h") { say(HELP); return Ok(()) }
    if matches!(cmd.as_str(), "--version" | "-v") { say(env!("CARGO_PKG_VERSION")); return Ok(()) }
    if COMMANDS.contains(&cmd.as_str()) { list.remove(0); }
    let mut a = parse(list)?;
    let finish = |saved: Vec<PathBuf>, failed: Vec<(PathBuf, String)>, json: bool| {
        if json { say(json!({ "saved": saved, "failed": failed.iter().map(|(f, e)| json!({ "file": f, "why": e })).collect::<Vec<_>>() })) }
        if !failed.is_empty() { std::process::exit(1) }
    };
    match cmd.as_str() {
        "version" => say(env!("CARGO_PKG_VERSION")),
        "mcp" => mcp::serve(),
        "raycast" => {
            let quiet = a.words.first().is_some_and(|w| w == "sync");
            let r = if quiet { raycast::sync() } else { raycast::install().map(Some) };
            match r { Ok(Some(m)) => say(m), Ok(None) => {} Err(e) if quiet => eprintln!("{e}"), Err(e) => return Err(e) }
            // For the extension to mention, once a day
            if quiet { if let Ok(Some(v)) = update::check(false) { say(format!("UPDATE {v}")) } }
        }
        "update" => match update::check(true)? {
            None => say(format!("Venus {} is the newest version.", env!("CARGO_PKG_VERSION"))),
            Some(v) if a.look => say(format!("Venus {v} is out. To get it: venus update")),
            Some(v) => { update::install(&v)?; say(format!("Updated to Venus {v}.")) }
        },
        "link" => say(raycast::link()?),
        "types" => {
            let c = choices(&paths(&a.words));
            if a.json { say(c) } else { for t in c["types"].as_array().unwrap() { say(format!("{:6}{}", t["id"].as_str().unwrap(), t["note"].as_str().unwrap())) } }
        }
        "case" => {
            if a.words.is_empty() { for (id, _, example) in text::STYLES { say(format!("{id:10}{example}")) } return Ok(()) }
            let style = a.words.remove(0);
            let piped = a.words.is_empty();
            let mut t = a.words.join(" ");
            if piped { std::io::stdin().read_to_string(&mut t).map_err(|_| "That isn't text.")?; }
            if style == "all" { // every style at once, for the Raycast list
                say(json!(text::STYLES.iter().map(|(id, name, _)| json!({ "id": id, "name": name, "text": text::change(&t, id).unwrap() })).collect::<Vec<_>>()));
            } else { let out = text::change(&t, &style)?; if piped { print!("{out}") } else { say(out) } }
        }
        "time" => {
            let mut q = a.words.join(" ");
            if q.trim().is_empty() { q = "now".into() }
            if let Some(t) = &a.to { q = format!("{q} to {t}") }
            let m = time::read(&q, chrono::Utc::now(), time::home())?;
            let v = zones(&m, &places(&m, a.every));
            if a.json { say(v); return Ok(()) }
            for r in std::iter::once(&v["from"]).chain(v["to"].as_array().unwrap()) { let g = |k: &str| r[k].as_str().unwrap_or("").to_string(); say(format!("{:16}{:>9}  {:16}  {}", g("place"), g("time"), g("date"), if g("short").is_empty() { g("offset") } else { format!("{} ({})", g("offset"), g("short")) })) }
            if let Some(n) = m.note { say(n) }
        }
        "revcomp" | "rna" | "dna" | "protein" => {
            if a.words.is_empty() { return Err("Which files?".into()) }
            let (s, f) = change(&paths(&a.words), &cmd, &a.o);
            if !a.json { s.iter().for_each(|p| say(p.display())); f.iter().for_each(|(_, e)| eprintln!("{e}")) }
            finish(s, f, a.json);
        }
        "compress" | "split" | "extract" | "delete" | "rotate" => {
            if a.words.is_empty() { return Err("Which PDF?".into()) }
            // What isn't a file is the turn or the pages, whichever order they come in
            let (files, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut a.words).into_iter().partition(|w| w.to_lowercase().ends_with(".pdf") || Path::new(w).exists() && !w.chars().all(|c| c.is_ascii_digit() || " ,;-".contains(c)));
            let mut rest = rest;
            let name = if cmd != "rotate" { cmd.as_str() } else {
                let turn = |w: &String| match w.to_lowercase().as_str() { "right" | "90" => Some("right"), "left" | "-90" | "270" => Some("left"), "180" | "flip" => Some("flip"), _ => None };
                let i = rest.iter().position(|w| turn(w).is_some()).ok_or("Which way? For example: venus rotate report.pdf right")?;
                turn(&rest.remove(i)).unwrap()
            };
            let detail = match a.o.resize { Some(convert::Resize::Bytes(b)) => format!("{}kb", b as f64 / 1e3), Some(_) => return Err("How large may it be? For example: --size 2mb".into()), None => rest.join(if cmd == "compress" { "" } else { "," }) };
            if files.is_empty() { return Err(format!("There's no file called \"{}\".", rest.first().cloned().unwrap_or_default())) }
            let (s, f) = edit(&paths(&files), &pdf::act(name, &detail)?, &a.o);
            if !a.json { s.iter().for_each(|p| say(p.display())); for (p, e) in &f { if files.len() > 1 { eprintln!("{}: {e}", p.display()) } else { eprintln!("{e}") } } }
            finish(s, f, a.json);
        }
        "combine" | "merge" => { let p = convert::combine(&paths(&a.words), &a.o)?; if !a.json { say(p.display()) } finish(vec![p], vec![], a.json) }
        _ => {
            if cmd == "resize" && a.o.resize.is_none() {
                // the size can come first or last: whichever isn't a file
                let i = [0, a.words.len().saturating_sub(1)].into_iter().find(|&i| a.words.get(i).is_some_and(|w| !Path::new(w).exists() && convert::parse_size(w).is_ok())).ok_or("What size? For example: venus resize photo.jpg 1200")?;
                a.o.resize = Some(convert::parse_size(&a.words.remove(i))?);
            }
            if a.words.is_empty() { return Err("Which files?".into()) }
            if a.to.is_none() && a.o.resize.is_none() { return Err(if Path::new(&a.words[0]).exists() { "To what? For example: --to jpg".into() } else { format!("There's no command or file called \"{}\". venus --help lists what there is.", a.words[0]) }) }
            let (json, many) = (a.json, a.words.len() > 1);
            let (s, f) = all(&paths(&a.words), a.to.as_deref(), &a.o, |file, r| if !json { match r { Ok(v) => v.iter().for_each(|p| say(p.display())), Err(e) => if many { eprintln!("{}: {e}", file.display()) } else { eprintln!("{e}") } } });
            finish(s, f, json);
        }
    }
    Ok(())
}
