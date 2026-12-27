//! Adding the Raycast extension that's inside the app, the way Raycast's own `ray build` does: put it in Raycast's folder,
//! then tell Raycast to look.
use crate::convert::{run, Res};
use std::fs;
use std::path::{Path, PathBuf};

const VERSION: &str = env!("CARGO_PKG_VERSION");
fn home() -> PathBuf { std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default() }
fn exe() -> PathBuf { std::env::current_exe().and_then(fs::canonicalize).unwrap_or_default() }
fn bundled() -> PathBuf { std::env::var_os("VENUS_RAYCAST").map(PathBuf::from).unwrap_or_else(|| exe().parent().and_then(Path::parent).unwrap_or(Path::new("/")).join("Resources/raycast")) }
fn place() -> PathBuf { home().join(".config/raycast/extensions/venus") }
/// Remembers that it was added, so taking it out of Raycast isn't undone the next time the app opens.
fn added() -> PathBuf { home().join("Library/Application Support/Venus/raycast-added") }
fn note() -> String { serde_json::json!({ "version": VERSION, "app": exe() }).to_string() }

pub fn present() -> bool { [PathBuf::from("/Applications/Raycast.app"), home().join("Applications/Raycast.app")].iter().any(|p| p.exists()) }
#[derive(PartialEq, Debug)]
pub enum State { NoRaycast, Missing, /// it was there, and someone took it out
    Removed, Old, Current }
pub fn state() -> State {
    if !present() { return State::NoRaycast }
    match fs::read_to_string(place().join("venus.json")) { Ok(s) if s == note() => State::Current, Ok(_) => State::Old, Err(_) if added().exists() => State::Removed, Err(_) => State::Missing }
}
fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for e in fs::read_dir(from)? { let e = e?; let t = to.join(e.file_name()); if e.file_type()?.is_dir() { copy(&e.path(), &t)? } else { fs::copy(e.path(), t)?; } }
    Ok(())
}
fn tell(what: &str) -> Res<()> {
    let cwd: String = bundled().to_string_lossy().bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    run("/usr/bin/open", args!["-g", "-b", "com.raycast.macos", format!("raycast://cli/venus/{what}?cwd={cwd}&info=")], 30).map(|_| ())
}
/// Add it, or bring it up to date. Returns what to say.
pub fn install() -> Res<String> {
    let was = state();
    if was == State::NoRaycast { return Err("Raycast isn't installed. Get it from raycast.com, then try again.".into()) }
    if exe().starts_with("/Volumes") || exe().to_string_lossy().contains("/AppTranslocation/") { return Err("Move Venus to Applications first, then open it from there.".into()) }
    let from = bundled();
    if !from.join("package.json").exists() { return Err("This copy of Venus doesn't have the Raycast extension in it. Install it again.".into()) }
    // Ready beside it first, then swapped in, so Raycast never sees half of one
    let (to, new, old) = (place(), place().with_file_name(".venus-new"), place().with_file_name(".venus-old"));
    let e = |e: std::io::Error| format!("Couldn't add it to Raycast: {e}");
    let gone = |p: &Path| { let _ = fs::remove_dir_all(p); };
    gone(&new);
    gone(&old);
    copy(&from, &new).and_then(|_| fs::write(new.join("venus.json"), note())).map_err(e)?;
    if to.exists() { fs::rename(&to, &old).map_err(e)? }
    if let Err(x) = fs::rename(&new, &to) { let _ = fs::rename(&old, &to); return Err(e(x)) }
    gone(&old);
    let _ = fs::create_dir_all(added().parent().unwrap());
    let _ = fs::write(added(), VERSION);
    if matches!(was, State::Old | State::Current) {
        // Raycast already knows it; if it isn't open it will see the new files when it starts
        if run("/usr/bin/pgrep", args!["-x", "Raycast"], 10).is_ok() { tell("build-refresh")? }
        return Ok("Raycast has the latest Venus.".into());
    }
    for w in ["start", "build-success", "stop"] { tell(w)?; std::thread::sleep(std::time::Duration::from_millis(700)) }
    Ok("Venus is in Raycast. Search for \"Venus\" there.".into())
}
/// What the app does when it opens, and the extension when it's used: only what's needed, and nothing if it was removed.
pub fn sync() -> Res<Option<String>> { match state() { State::Missing | State::Old => install().map(Some), _ => Ok(None) } }

/// Make `venus` work in a terminal.
pub fn link() -> Res<String> {
    let me = exe();
    if me.starts_with("/Volumes") || me.to_string_lossy().contains("/AppTranslocation/") { return Err("Move Venus to Applications first, then open it from there.".into()) }
    let own = home().join(".local/bin");
    for d in [PathBuf::from("/opt/homebrew/bin"), PathBuf::from("/usr/local/bin"), own.clone()] {
        if d == own { let _ = fs::create_dir_all(&d); }
        let l = d.join("venus");
        match fs::read_link(&l) { Ok(t) if t == me => {} Ok(t) if t.ends_with("Contents/MacOS/Venus") => { if fs::remove_file(&l).is_err() { continue } } Ok(_) => continue, Err(_) if l.exists() => continue, Err(_) => {} }
        if l.symlink_metadata().is_err() { #[cfg(unix)] if std::os::unix::fs::symlink(&me, &l).is_err() { continue } }
        let on_path = d != own || std::env::var("PATH").is_ok_and(|p| std::env::split_paths(&p).any(|x| x == own));
        return Ok(if on_path { "You can now type \"venus\" in a terminal.".into() } else { "The command is at ~/.local/bin/venus. To use it, add that folder to your PATH:\n  echo 'export PATH=\"$HOME/.local/bin:$PATH\"' >> ~/.zshrc".into() });
    }
    Err("There's already another command called \"venus\" on this Mac.".into())
}
/// To paste into an assistant's settings.
pub fn mcp_setup() -> String { serde_json::to_string_pretty(&serde_json::json!({ "mcpServers": { "venus": { "command": exe(), "args": ["mcp"] } } })).unwrap() }
