//! Documents, slides and sheets to PDF, using whichever app on this Mac does it best.
use crate::convert::{helper, run, Res};
use crate::types::{ext, Kind};
use std::fs;
use std::path::{Path, PathBuf};

const STEM: &str = "Converting to PDF"; // our own copy's name, so your open documents are never the ones touched
fn home() -> PathBuf { std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default() }
fn app(name: &str) -> Option<PathBuf> { [PathBuf::from("/Applications"), home().join("Applications")].iter().map(|d| d.join(format!("{name}.app"))).find(|p| p.exists()) }

/// Microsoft apps are given a copy to open from one fixed folder, and save the PDF there too. They're sandboxed, so the
/// first time each may ask for access to that folder; a new folder each time would mean asking every time.
const MICROSOFT: &str = r#"
on run argv
  set {stem, outPath, wasOpen} to argv
  set outFile to POSIX file outPath
  set oldStyle to outFile as text -- "Macintosh HD:Users:…", which some versions want instead
  tell application "NAME"
    set d to missing value
    repeat 240 times
      repeat with openDoc in (get ITEMS)
        if (name of openDoc) starts with stem then set d to contents of openDoc
      end repeat
      if d is not missing value then exit repeat
      delay 0.25
    end repeat
    if d is missing value then error "NAME didn't open the file."
    repeat with q in {outPath, oldStyle}
      set p to contents of q
      set oops to ""
      try
        with timeout of 170 seconds
          SAVE
        end timeout
        exit repeat
      on error m
        set oops to m
      end try
    end repeat
    repeat with openDoc in (get ITEMS)
      if (name of openDoc) starts with stem then
        close openDoc saving no
        exit repeat
      end if
    end repeat
    if wasOpen is "no" and (count of ITEMS) is 0 then quit
    if oops is not "" then error oops
  end tell
end run"#;
const IWORK: &str = r#"
on run argv
  set {inPath, outPath, wasOpen} to argv
  set inFile to POSIX file inPath
  set outFile to POSIX file outPath
  tell application "NAME"
    set d to open inFile
    set oops to ""
    try
      with timeout of 170 seconds
        export d to outFile as PDF
      end timeout
    on error m
      set oops to m
    end try
    close d saving no
    if wasOpen is "no" and (count of documents) is 0 then quit
    if oops is not "" then error oops
  end tell
end run"#;
fn is_open(name: &str) -> &'static str { if run("/usr/bin/pgrep", args!["-f", format!("/{name}.app/Contents/MacOS/")], 10).is_ok() { "yes" } else { "no" } }

pub fn to_pdf(file: &Path, kind: Kind, out: &Path) -> Res<()> {
    let (ms, items, how, apple, own) = match kind {
        Kind::Slides => ("Microsoft PowerPoint", "presentations", "save d in outFile as save as PDF", "Keynote", "key"),
        Kind::Sheet => ("Microsoft Excel", "workbooks", "save workbook as d filename p file format PDF file format with overwrite", "Numbers", "numbers"),
        _ => ("Microsoft Word", "documents", "save as d file name p file format format PDF", "Pages", "pages"),
    };
    let e = ext(file);
    if let Some(a) = app(ms).filter(|_| e != own) {
        let work = home().join("Library/Application Support/Venus/work");
        fs::create_dir_all(&work).map_err(|e| e.to_string())?;
        // One at a time: the copy always has the same name
        let lock = fs::File::create(work.join("lock")).map_err(|e| e.to_string())?;
        lock.lock().map_err(|e| e.to_string())?;
        let (copy, pdf) = (work.join(format!("{STEM}.{e}")), work.join(format!("{STEM}.pdf")));
        let clean = || { let _ = (fs::remove_file(&copy), fs::remove_file(&pdf)); };
        clean();
        let go = || -> Res<()> {
            fs::copy(file, &copy).map_err(|e| e.to_string())?;
            let was = is_open(ms);
            // `open` hands the app permission to read the file, which asking it by script wouldn't. -g keeps it in the background.
            run("/usr/bin/open", args!["-g", "-a", a, copy], 60)?;
            run("/usr/bin/osascript", args!["-e", MICROSOFT.replace("NAME", ms).replace("ITEMS", items).replace("SAVE", how), STEM, pdf, was], 400)?;
            fs::copy(&pdf, out).map(|_| ()).map_err(|e| e.to_string())
        };
        let r = go();
        clean();
        return r;
    }
    if app(apple).is_some() && !matches!(e.as_str(), "html" | "htm" | "odt" | "odp" | "ods") {
        let full = fs::canonicalize(file).map_err(|e| e.to_string())?;
        return run("/usr/bin/osascript", args!["-e", IWORK.replace("NAME", apple), full, out, is_open(apple)], 400).map(|_| ());
    }
    if let Some(l) = app("LibreOffice").filter(|_| e != own) {
        let dir = out.parent().unwrap_or(Path::new("."));
        run(l.join("Contents/MacOS/soffice"), args!["--headless", "--convert-to", "pdf", "--outdir", dir, file], 400)?;
        return fs::rename(dir.join(format!("{}.pdf", file.file_stem().unwrap_or_default().to_string_lossy())), out).map_err(|_| "LibreOffice couldn't convert it.".into());
    }
    if kind == Kind::Doc && e != own { return run(helper("venus-image"), args!["text-pdf", file, out], 120).map(|_| ()) } // text and basic formatting only
    Err(if e == own { format!("This needs {apple}.") } else { format!("This needs {ms}, {apple} or LibreOffice.") })
}
