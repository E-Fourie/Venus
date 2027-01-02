//! An MCP server on stdin and stdout, so Claude and other assistants can use Venus. One JSON message a line.
use crate::convert::{combine, parse_size, Options, Res};
use crate::{all, change, dna, edit, pdf, places, text, time, types, zones};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::PathBuf;

fn tools() -> Value {
    let files = json!({ "type": "array", "items": { "type": "string" }, "minItems": 1, "description": "Full paths" });
    let folder = json!({ "type": "string", "description": "Where to save. Next to each original if left out." });
    let quality = json!({ "type": "integer", "minimum": 1, "maximum": 100, "description": "For JPG, WebP, HEIC and AVIF. 90 if left out." });
    let ids: Vec<_> = types::FORMATS.iter().map(|f| f.id).collect();
    let styles: Vec<_> = text::STYLES.iter().map(|s| s.0).collect();
    let safe = json!({ "readOnlyHint": false, "destructiveHint": false, "openWorldHint": false });
    let reads = json!({ "readOnlyHint": true, "openWorldHint": false });
    json!([
        { "name": "convert_files", "title": "Convert files", "annotations": safe, "description": "Convert files on this Mac to another type, saving copies; originals are never changed or replaced. Images to jpg, png, webp, heic, avif, tiff, gif, bmp or pdf. PDFs to jpg or png, one per page. Documents, slides and sheets to pdf. 3D and CAD models (stl, obj, 3mf, step, iges, brep, glb, gltf, ply, off) to each other or dxf. DNA, RNA and protein (SnapGene .dna, GenBank, EMBL, FASTA, FASTQ, Sanger .ab1, or any of them gzipped) to fa, gb, gff, csv or fastq; a file with one sequence takes the file's name as its header. Triangle models saved as step, iges or brep become flat facets, not true curves.",
          "inputSchema": { "type": "object", "required": ["files", "to"], "properties": { "files": files, "to": { "type": "string", "enum": ids }, "size": { "type": "string", "description": "Also resize images: see resize_images" }, "quality": quality, "folder": folder } } },
        { "name": "resize_images", "title": "Resize images", "annotations": safe, "description": "Save resized copies of images, keeping their shape and type.",
          "inputSchema": { "type": "object", "required": ["files", "size"], "properties": { "files": files, "size": { "type": "string", "description": "50% for a percentage, 1200 for the longest side in pixels, 1200w or 800h for the width or height, 1200x800 to fit inside, or 500 KB / 2 MB for the largest file size" }, "to": { "type": "string", "enum": ids, "description": "Change the type too" }, "quality": quality, "folder": folder } } },
        { "name": "combine_to_pdf", "title": "Combine into one PDF", "annotations": safe, "description": "Put several PDFs and images into one PDF, in the order given.",
          "inputSchema": { "type": "object", "required": ["files"], "properties": { "files": files, "folder": folder } } },
        { "name": "edit_pdf", "title": "PDF tools", "annotations": safe, "description": "Save a changed copy of each PDF: compress it (pictures are made lighter, text is untouched), split it, extract or delete pages, or turn pages.",
          "inputSchema": { "type": "object", "required": ["files", "action"], "properties": { "files": files, "action": { "type": "string", "enum": ["compress", "split", "extract", "delete", "turn_right", "turn_left", "turn_180"] }, "pages": { "type": "string", "description": "Such as \"1-3, 5, 8-\" or \"last\". Needed for extract and delete. For split, each part becomes a file; one for each page if left out. For turning, every page if left out." }, "max_size": { "type": "string", "description": "For compress: the largest the file may be, such as 2 MB. A sensible balance if left out." }, "folder": folder } } },
        { "name": "change_sequence", "title": "Change DNA or RNA", "annotations": safe, "description": "Save a changed copy of each sequence file as FASTA: the reverse complement, as RNA, as DNA, or as protein (each annotated coding sequence, or the whole sequence from its first base if none is marked).",
          "inputSchema": { "type": "object", "required": ["files", "action"], "properties": { "files": files, "action": { "type": "string", "enum": dna::ACTS.map(|a| a.0) }, "folder": folder } } },
        { "name": "change_case", "title": "Change case", "annotations": reads, "description": "Change the case or naming style of text. Each line is changed on its own.",
          "inputSchema": { "type": "object", "required": ["text", "style"], "properties": { "text": { "type": "string" }, "style": { "type": "string", "enum": styles } } } },
        { "name": "convert_time", "title": "Convert time zones", "annotations": reads, "description": "Show a time in other places, allowing for daylight saving on that date.",
          "inputSchema": { "type": "object", "required": ["time"], "properties": { "time": { "type": "string", "description": "As a person would write it: \"3pm Friday Sydney\", \"2026-03-01 14:00 New York\", \"now\", or a Unix timestamp. This Mac's own time zone if no place is given. Dates like 5/3/2026 are day first." }, "to": { "type": "array", "items": { "type": "string" }, "description": "Cities, countries or time zones" } } } },
    ])
}
fn call(name: &str, a: &Value) -> Res<(String, Value)> {
    let str = |k: &str| a[k].as_str().map(str::to_string);
    let need = |k: &str| str(k).ok_or(format!("\"{k}\" is needed."));
    let mut files = vec![];
    for f in a["files"].as_array().unwrap_or(&vec![]) {
        let s = f.as_str().ok_or("Each file should be a path.")?;
        let p = match (s.strip_prefix("~/"), std::env::var_os("HOME")) { (Some(r), Some(h)) => PathBuf::from(h).join(r), _ => s.into() };
        if !p.is_absolute() { return Err(format!("{s} isn't a full path.")) }
        files.push(p);
    }
    let mut o = Options { folder: str("folder").map(PathBuf::from), ..Default::default() };
    if let Some(q) = a["quality"].as_u64() { o.quality = q.clamp(1, 100) as u8 }
    if let Some(s) = str("size") { o.resize = Some(parse_size(&s)?) }
    let files_out = |saved: Vec<PathBuf>, failed: Vec<(PathBuf, String)>| {
        let mut l: Vec<String> = saved.iter().map(|p| format!("Saved {}", p.display())).collect();
        l.extend(failed.iter().map(|(f, e)| format!("Couldn't convert {}: {e}", f.display())));
        if saved.is_empty() { Err(l.join("\n")) } else { Ok((l.join("\n"), json!({ "saved": saved, "failed": failed.iter().map(|(f, e)| json!({ "file": f, "why": e })).collect::<Vec<_>>() }))) }
    };
    match name {
        "convert_files" | "resize_images" => {
            if files.is_empty() { return Err("Which files?".into()) }
            let to = if name == "convert_files" { Some(need("to")?) } else { need("size")?; str("to") };
            let (s, f) = all(&files, to.as_deref(), &o, |_, _| {});
            files_out(s, f)
        }
        "combine_to_pdf" => files_out(vec![combine(&files, &o)?], vec![]),
        "edit_pdf" => {
            if files.is_empty() { return Err("Which files?".into()) }
            let action = need("action")?;
            let name = match action.as_str() { "turn_right" => "right", "turn_left" => "left", "turn_180" => "flip", a => a };
            let (s, f) = edit(&files, &pdf::act(name, &str(if name == "compress" { "max_size" } else { "pages" }).unwrap_or_default())?, &o);
            files_out(s, f)
        }
        "change_sequence" => {
            if files.is_empty() { return Err("Which files?".into()) }
            let (s, f) = change(&files, &need("action")?, &o);
            files_out(s, f)
        }
        "change_case" => { let t = text::change(&need("text")?, &need("style")?)?; Ok((t.clone(), json!({ "text": t }))) }
        "convert_time" => {
            let mut m = time::read(&need("time")?, chrono::Utc::now(), time::home())?;
            for p in a["to"].as_array().unwrap_or(&vec![]) { let p = p.as_str().unwrap_or(""); m.to.push(time::zone(p).ok_or(format!("I don't know the place \"{p}\". Try the nearest big city."))?) }
            let v = zones(&m, &places(&m, false));
            let line = |r: &Value| format!("{}: {} {} ({})", r["place"].as_str().unwrap(), r["time"].as_str().unwrap(), r["date"].as_str().unwrap(), r["offset"].as_str().unwrap());
            let mut l = vec![line(&v["from"])];
            l.extend(v["to"].as_array().unwrap().iter().map(line));
            l.extend(m.note);
            Ok((l.join("\n"), v))
        }
        _ => Err(format!("There's no tool called {name}.")),
    }
}
fn answer(m: &Value) -> Option<Value> {
    let id = m.get("id").filter(|i| !i.is_null())?; // no id: a notice, which needs no answer
    let method = m["method"].as_str()?; // no method: a reply to something, and Venus never asks anything
    let p = &m["params"];
    let r = match method {
        "initialize" => {
            const KNOWN: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
            let v = p["protocolVersion"].as_str().filter(|v| KNOWN.contains(v)).unwrap_or(KNOWN[0]);
            json!({ "protocolVersion": v, "capabilities": { "tools": {} }, "serverInfo": { "name": "venus", "title": "Venus", "version": env!("CARGO_PKG_VERSION") } })
        }
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools() }),
        "tools/call" => match call(p["name"].as_str().unwrap_or(""), &p["arguments"]) {
            Ok((t, v)) => json!({ "content": [{ "type": "text", "text": t }], "structuredContent": v }),
            Err(e) => json!({ "content": [{ "type": "text", "text": e }], "isError": true }),
        },
        _ => return Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("Unknown method {method}") } })),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": r }))
}
pub fn serve() {
    let mut out = std::io::stdout();
    for line in std::io::stdin().lock().split(b'\n') {
        let Ok(line) = line else { break };
        if line.iter().all(u8::is_ascii_whitespace) { continue }
        let reply = match serde_json::from_slice::<Value>(&line) {
            Ok(Value::Array(l)) => { let r: Vec<_> = l.iter().filter_map(answer).collect(); if r.is_empty() { None } else { Some(json!(r)) } }
            Ok(m) => answer(&m),
            Err(_) => Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "Not JSON" } })),
        };
        if let Some(r) = reply { if writeln!(out, "{r}").and_then(|_| out.flush()).is_err() { break } }
    }
}
