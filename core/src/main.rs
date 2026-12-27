//! Venus: the Mac app, the command line, the MCP server and what the Raycast extension calls are all this one program.
#[macro_use]
mod convert;
#[cfg(target_os = "macos")]
mod gui;
mod mcp;
mod mesh;
mod office;
mod raycast;
mod text;
mod time;
mod types;

use convert::{Options, Res};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const HELP: &str = "Venus converts files, text and times.

  venus photo.heic --to jpg              one file or many; copies are saved next to the originals
  venus part.step --to stl               3D and CAD: stl 3mf step obj iges dxf glb ply brep off
  venus *.png --to webp --size 500kb     --size also takes 50%, 1200 (longest side), 1200w, 800h, 1200x800
  venus resize photo.jpg 1200            the same type, a new size
  venus combine *.jpg                    images into one PDF
  venus case snake \"Some text\"           or pipe text in; venus case lists the styles
  venus time \"3pm Friday Sydney to London\"
  venus types [files]                    what can become what
  venus mcp                              the MCP server, for Claude and other assistants
  venus raycast                          add or update the Raycast extension
  venus link                             lets you type \"venus\" in any terminal

Options: --to TYPE  --size SIZE  --quality 1-100  --folder DIR  --json";

pub fn zones(m: &time::Moment, wanted: &[chrono_tz::Tz]) -> Value {
    let row = |z| { let s = time::show(m, z); json!({ "place": s.place, "zone": s.zone.name(), "time": s.time, "date": s.date, "offset": s.offset, "short": s.short, "days": s.days, "iso": s.iso }) };
    json!({ "from": row(m.from), "to": wanted.iter().map(|z| row(*z)).collect::<Vec<_>>(), "note": m.note, "unix": m.at.timestamp(), "utc": m.at.format("%Y-%m-%dT%H:%M:%SZ").to_string() })
}
/// Where to show a time: the places asked for, or home and the usual ones.
pub fn places(m: &time::Moment) -> Vec<chrono_tz::Tz> {
    if !m.to.is_empty() { return m.to.clone() }
    let mut l = vec![time::home()];
    l.extend(time::USUAL.iter().filter_map(|n| n.parse::<chrono_tz::Tz>().ok()));
    let mut seen = vec![m.from.name()];
    l.retain(|z: &chrono_tz::Tz| !seen.contains(&z.name()) && { seen.push(z.name()); true });
    l
}
/// What a selection can become, for lists to choose from.
pub fn choices(files: &[PathBuf]) -> Value {
    let can = convert::savable();
    let ok: Vec<_> = types::FORMATS.iter().filter(|f| can.contains(&f.id.to_string())).map(|f| {
        let l: Vec<_> = files.iter().filter(|p| types::targets(p).contains(&f.id)).collect();
        json!({ "id": f.id, "name": f.name, "note": f.note, "model": f.model, "files": l })
    }).filter(|v| files.is_empty() || !v["files"].as_array().unwrap().is_empty()).collect();
    let mut known: Vec<_> = files.iter().filter(|p| types::kind(p).is_some()).collect();
    known.sort_by(|a, b| types::natural(a, b));
    json!({ "files": known.iter().map(|p| json!({ "path": p, "kind": format!("{:?}", types::kind(p).unwrap()).to_lowercase() })).collect::<Vec<_>>(), "types": ok })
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

struct Args { words: Vec<String>, to: Option<String>, json: bool, o: Options }
fn parse(list: Vec<String>) -> Res<Args> {
    let mut a = Args { words: vec![], to: None, json: false, o: Options::default() };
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
    const COMMANDS: [&str; 10] = ["resize", "combine", "case", "time", "types", "mcp", "raycast", "link", "convert", "version"];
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
        }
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
            let v = zones(&m, &places(&m));
            if a.json { say(v); return Ok(()) }
            for r in std::iter::once(&v["from"]).chain(v["to"].as_array().unwrap()) { let g = |k: &str| r[k].as_str().unwrap_or("").to_string(); say(format!("{:16}{:>9}  {:16}  {}", g("place"), g("time"), g("date"), if g("short").is_empty() { g("offset") } else { format!("{} ({})", g("offset"), g("short")) })) }
            if let Some(n) = m.note { say(n) }
        }
        "combine" => { let p = convert::combine(&paths(&a.words), &a.o)?; if !a.json { say(p.display()) } finish(vec![p], vec![], a.json) }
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
