//! Updating from Venus's own GitHub releases, which only the repository's owner can publish. Venus asks GitHub which
//! version is newest once a day at most, and installs it when told to. Nothing about you or your files is sent.
use crate::convert::{run, Res, Temp};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

const HOME: &str = "https://github.com/E-Fourie/Venus/releases";
const DAY: i64 = 86_400;
/// Tests point this at a pretend GitHub on the same Mac.
fn from() -> String { std::env::var("VENUS_RELEASES").ok().filter(|u| u.starts_with("http://127.0.0.1:")).unwrap_or(HOME.into()) }

fn file() -> PathBuf { std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join("Library/Application Support/Venus/update.json") }
fn state() -> Value { fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(json!({})) }
fn remember(k: &str, v: Value) {
    let mut s = state();
    s[k] = v;
    let _ = fs::create_dir_all(file().parent().unwrap());
    let _ = fs::write(file(), s.to_string());
}
pub fn daily() -> bool { state()["daily"].as_bool().unwrap_or(true) }
pub fn set_daily(on: bool) { remember("daily", on.into()) }

fn parts(v: &str) -> Option<[u32; 3]> { let l: Vec<u32> = v.split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?; l.try_into().ok() }
fn newer(v: &str, than: &str) -> bool { matches!((parts(v), parts(than)), (Some(a), Some(b)) if a > b) }
/// The version in the address GitHub sends "latest" on to
fn tag(url: &str, base: &str) -> Option<String> { url.trim().strip_prefix(base)?.strip_prefix("/tag/v").filter(|v| parts(v).is_some()).map(str::to_string) }

fn curl(url: &str, more: &[&str], seconds: u64) -> Res<String> {
    let mut a = vec!["-fsS", "--proto", if url.starts_with("https:") { "=https" } else { "=http" }, "--retry", "2", "-A", "Venus-update-check"];
    a.extend(more);
    a.push(url);
    run("/usr/bin/curl", &a.iter().map(std::ffi::OsStr::new).collect::<Vec<_>>(), seconds).map_err(|_| "Couldn't reach GitHub. Check the internet connection.".into())
}
/// A newer version, if there is one. Unless asked by a person, this looks once a day, and not at all if that's turned off.
pub fn check(asked: bool) -> Res<Option<String>> {
    let (s, now) = (state(), chrono::Utc::now().timestamp());
    let known = |v: &str| newer(v, env!("CARGO_PKG_VERSION")).then(|| v.to_string());
    if !asked {
        if !daily() { return Ok(None) }
        if (0..DAY).contains(&(now - s["looked"].as_i64().unwrap_or(0))) { return Ok(s["latest"].as_str().and_then(known)) }
    }
    let base = from();
    let to = curl(&format!("{base}/latest"), &["-o", "/dev/null", "-w", "%{redirect_url}", "--max-time", "20"], 60)?;
    let v = tag(&to, &base).ok_or("GitHub's answer didn't make sense. Try again later.")?;
    remember("looked", now.into());
    remember("latest", v.clone().into());
    Ok(known(&v))
}

/// The installed app this is running from
fn bundle() -> Res<PathBuf> {
    let exe = std::env::current_exe().and_then(fs::canonicalize).unwrap_or_default();
    let app = exe.ancestors().nth(3).filter(|p| p.extension().is_some_and(|e| e == "app")).ok_or("This copy of Venus isn't an installed app, so it can't update itself.")?;
    if app.starts_with("/Volumes") || app.to_string_lossy().contains("/AppTranslocation/") { return Err("Move Venus to Applications first, then open it from there.".into()) }
    Ok(app.into())
}
struct Mounted(PathBuf);
impl Drop for Mounted { fn drop(&mut self) { let _ = run("/usr/bin/hdiutil", args!["detach", "-quiet", "-force", self.0], 60); } }
struct Beside(PathBuf);
impl Drop for Beside { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }

/// Download this version, check it, and swap it in. The old one stays until the new one is whole and in place.
pub fn install(v: &str) -> Res<PathBuf> {
    if !newer(v, env!("CARGO_PKG_VERSION")) { return Err("Venus is already up to date.".into()) }
    let app = bundle()?;
    let folder = app.parent().unwrap_or(Path::new("/")).to_path_buf();
    // In the same folder, so the swap is only a change of name
    let beside = Beside(folder.join(format!(".Venus-update-{}", std::process::id())));
    fs::create_dir(&beside.0).map_err(|_| format!("Venus isn't allowed to change {}. Get the new version from github.com/E-Fourie/Venus instead.", folder.display()))?;
    let t = Temp::new()?;
    let (dmg, sum, disk, new, old) = (t.0.join("Venus.dmg"), t.0.join("sum"), t.0.join("disk"), beside.0.join("Venus.app"), beside.0.join("old.app"));
    for (name, to) in [("Venus.dmg", &dmg), ("Venus.dmg.sha256", &sum)] { curl(&format!("{}/download/v{v}/{name}", from()), &["-L", "--max-time", "900", "-o", &to.to_string_lossy()], 1000)?; }
    let first = |s: String| s.split_whitespace().next().unwrap_or("").to_lowercase();
    let (want, got) = (first(fs::read_to_string(&sum).unwrap_or_default()), first(run("/usr/bin/shasum", args!["-a", "256", dmg], 120)?));
    if want.len() != 64 || want != got { return Err("The download doesn't match the release, so it wasn't installed. Try again.".into()) }
    {
        fs::create_dir(&disk).map_err(|e| e.to_string())?;
        run("/usr/bin/hdiutil", args!["attach", "-quiet", "-nobrowse", "-readonly", "-mountpoint", disk, dmg], 120).map_err(|_| "Couldn't open the download.")?;
        let _m = Mounted(disk.clone());
        run("/usr/bin/ditto", args![disk.join("Venus.app"), new], 300).map_err(|_| "Couldn't copy the new version.")?;
    }
    // Whole, and really the version it says it is
    run("/usr/bin/codesign", args!["--verify", "--deep", "--strict", new], 60).map_err(|_| "The new version is damaged, so it wasn't installed.")?;
    let says = |k: &str| run("/usr/bin/plutil", args!["-extract", k, "raw", "-o", "-", new.join("Contents/Info.plist")], 20).unwrap_or_default();
    if says("CFBundleIdentifier") != "io.github.e-fourie.venus" || says("CFBundleShortVersionString") != v { return Err("The download isn't the version it should be, so it wasn't installed.".into()) }
    fs::rename(&app, &old).map_err(|_| "macOS didn't let Venus be replaced. Allow it in System Settings, Privacy & Security, App Management, then try again.")?;
    if let Err(e) = fs::rename(&new, &app) { let _ = fs::rename(&old, &app); return Err(format!("Couldn't put the new version in place: {e}")) }
    // The new one brings its own Raycast extension
    let _ = run(app.join("Contents/MacOS/Venus"), args!["raycast", "sync"], 60);
    Ok(app)
}
/// Open the new version once this one has closed.
pub fn reopen(app: &Path) {
    let _ = std::process::Command::new("/bin/sh").args(["-c", "i=0; while kill -0 \"$1\" 2>/dev/null && [ $i -lt 100 ]; do sleep 0.1; i=$((i+1)); done; open \"$2\"", "sh", &std::process::id().to_string()]).arg(app)
        .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_newer_ones_from_the_right_place() {
        for (a, b, is) in [("1.10.0", "1.9.9", true), ("2.0.0", "1.9.9", true), ("1.1.0", "1.1.0", false), ("1.0.9", "1.1.0", false), ("1.2", "1.1.0", false), ("1.2.0-x", "1.1.0", false), ("", "1.1.0", false)] { assert_eq!(newer(a, b), is, "{a} {b}") }
        assert_eq!(tag(&format!("{HOME}/tag/v1.2.3\n"), HOME).as_deref(), Some("1.2.3"));
        for u in ["https://evil.example/E-Fourie/Venus/releases/tag/v9.0.0", "https://github.com/E-Fourie/Venus/releases", "https://github.com/E-Fourie/Venus/releases/tag/v1.2.3/../x", ""] { assert_eq!(tag(u, HOME), None, "{u}") }
    }
}
