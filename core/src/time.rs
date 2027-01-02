//! Reading a time as people write it ("3pm Friday Sydney to London") and showing it in other places.
use chrono::{DateTime, Datelike, Duration, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, Offset, TimeZone, Utc, Weekday};
use chrono_tz::{OffsetComponents, Tz, TZ_VARIANTS};

/// Places people say that aren't in the time zone list, and short names. Where two places share a letter code,
/// it's the one an Australian most likely means for AEST/AWST, and the US one for EST, CST, MST and PST.
const NAMES: &[(&str, &str)] = &[
    ("utc", "UTC"), ("gmt", "UTC"), ("z", "UTC"), ("zulu", "UTC"),
    ("awst", "Australia/Perth"), ("acst", "Australia/Adelaide"), ("acdt", "Australia/Adelaide"), ("aest", "Australia/Sydney"), ("aedt", "Australia/Sydney"), ("nzst", "Pacific/Auckland"), ("nzdt", "Pacific/Auckland"),
    ("est", "America/New_York"), ("edt", "America/New_York"), ("et", "America/New_York"), ("cst", "America/Chicago"), ("cdt", "America/Chicago"), ("ct", "America/Chicago"),
    ("mst", "America/Denver"), ("mdt", "America/Denver"), ("mt", "America/Denver"), ("pst", "America/Los_Angeles"), ("pdt", "America/Los_Angeles"), ("pt", "America/Los_Angeles"),
    ("bst", "Europe/London"), ("wet", "Europe/Lisbon"), ("cet", "Europe/Paris"), ("cest", "Europe/Paris"), ("eet", "Europe/Athens"), ("eest", "Europe/Athens"), ("msk", "Europe/Moscow"),
    ("ist", "Asia/Kolkata"), ("jst", "Asia/Tokyo"), ("kst", "Asia/Seoul"), ("sgt", "Asia/Singapore"), ("hkt", "Asia/Hong_Kong"), ("wib", "Asia/Jakarta"), ("sast", "Africa/Johannesburg"), ("brt", "America/Sao_Paulo"),
    ("canberra", "Australia/Canberra"), ("act", "Australia/Canberra"), ("australian capital territory", "Australia/Canberra"), ("nsw", "Australia/Sydney"), ("new south wales", "Australia/Sydney"), ("vic", "Australia/Melbourne"), ("victoria", "Australia/Melbourne"),
    ("qld", "Australia/Brisbane"), ("queensland", "Australia/Brisbane"), ("wa", "Australia/Perth"), ("western australia", "Australia/Perth"), ("sa", "Australia/Adelaide"), ("south australia", "Australia/Adelaide"), ("tas", "Australia/Hobart"), ("tasmania", "Australia/Hobart"), ("nt", "Australia/Darwin"), ("northern territory", "Australia/Darwin"),
    ("gold coast", "Australia/Brisbane"), ("cairns", "Australia/Brisbane"), ("bali", "Asia/Makassar"), ("denpasar", "Asia/Makassar"),
    ("new zealand", "Pacific/Auckland"), ("wellington", "Pacific/Auckland"), ("christchurch", "Pacific/Auckland"), ("queenstown", "Pacific/Auckland"),
    ("uk", "Europe/London"), ("england", "Europe/London"), ("scotland", "Europe/London"), ("edinburgh", "Europe/London"), ("manchester", "Europe/London"), ("ireland", "Europe/Dublin"), ("france", "Europe/Paris"), ("germany", "Europe/Berlin"), ("munich", "Europe/Berlin"), ("frankfurt", "Europe/Berlin"), ("hamburg", "Europe/Berlin"),
    ("spain", "Europe/Madrid"), ("barcelona", "Europe/Madrid"), ("italy", "Europe/Rome"), ("milan", "Europe/Rome"), ("switzerland", "Europe/Zurich"), ("geneva", "Europe/Zurich"), ("netherlands", "Europe/Amsterdam"), ("sweden", "Europe/Stockholm"), ("norway", "Europe/Oslo"), ("denmark", "Europe/Copenhagen"), ("finland", "Europe/Helsinki"), ("greece", "Europe/Athens"), ("turkey", "Europe/Istanbul"), ("ukraine", "Europe/Kyiv"),
    ("nyc", "America/New_York"), ("ny", "America/New_York"), ("boston", "America/New_York"), ("washington", "America/New_York"), ("washington dc", "America/New_York"), ("miami", "America/New_York"), ("atlanta", "America/New_York"), ("philadelphia", "America/New_York"),
    ("la", "America/Los_Angeles"), ("sf", "America/Los_Angeles"), ("san francisco", "America/Los_Angeles"), ("seattle", "America/Los_Angeles"), ("san diego", "America/Los_Angeles"), ("las vegas", "America/Los_Angeles"), ("portland", "America/Los_Angeles"), ("california", "America/Los_Angeles"),
    ("texas", "America/Chicago"), ("austin", "America/Chicago"), ("dallas", "America/Chicago"), ("houston", "America/Chicago"), ("hawaii", "Pacific/Honolulu"), ("alaska", "America/Anchorage"), ("montreal", "America/Toronto"), ("calgary", "America/Edmonton"),
    ("india", "Asia/Kolkata"), ("mumbai", "Asia/Kolkata"), ("delhi", "Asia/Kolkata"), ("new delhi", "Asia/Kolkata"), ("bangalore", "Asia/Kolkata"), ("bengaluru", "Asia/Kolkata"), ("chennai", "Asia/Kolkata"), ("china", "Asia/Shanghai"), ("beijing", "Asia/Shanghai"), ("shenzhen", "Asia/Shanghai"),
    ("japan", "Asia/Tokyo"), ("osaka", "Asia/Tokyo"), ("korea", "Asia/Seoul"), ("south korea", "Asia/Seoul"), ("vietnam", "Asia/Ho_Chi_Minh"), ("hanoi", "Asia/Ho_Chi_Minh"), ("saigon", "Asia/Ho_Chi_Minh"), ("thailand", "Asia/Bangkok"), ("philippines", "Asia/Manila"), ("malaysia", "Asia/Kuala_Lumpur"), ("uae", "Asia/Dubai"), ("abu dhabi", "Asia/Dubai"), ("israel", "Asia/Jerusalem"), ("tel aviv", "Asia/Jerusalem"),
    ("south africa", "Africa/Johannesburg"), ("cape town", "Africa/Johannesburg"), ("durban", "Africa/Johannesburg"), ("egypt", "Africa/Cairo"), ("kenya", "Africa/Nairobi"), ("nigeria", "Africa/Lagos"), ("brazil", "America/Sao_Paulo"), ("rio", "America/Sao_Paulo"), ("rio de janeiro", "America/Sao_Paulo"), ("argentina", "America/Argentina/Buenos_Aires"),
];
/// Shown when nobody says where to: the Australian states and territories first, then the usual places.
pub const STATES: [(&str, &str); 8] = [("Australia/Sydney", "NSW"), ("Australia/Melbourne", "VIC"), ("Australia/Brisbane", "QLD"), ("Australia/Perth", "WA"), ("Australia/Adelaide", "SA"), ("Australia/Hobart", "TAS"), ("Australia/Canberra", "ACT"), ("Australia/Darwin", "NT")];
pub const USUAL: [&str; 8] = ["UTC", "Europe/London", "Europe/Paris", "America/New_York", "America/Los_Angeles", "Asia/Kolkata", "Asia/Singapore", "Asia/Tokyo"];
/// Then everywhere else, by name: the zones in the tz database's zone.tab, which leaves out old names for the same place.
pub const REST: &str = include_str!("zones.txt");

pub fn home() -> Tz {
    iana_time_zone::get_timezone().ok().and_then(|n| n.parse().ok()).unwrap_or(Tz::UTC)
}
fn plus(s: &str) -> Option<Tz> {
    // utc+8, gmt-3: whole hours only have a name in the list, with the sign the other way round
    let r = s.strip_prefix("utc").or_else(|| s.strip_prefix("gmt"))?.trim();
    let n: i32 = r.strip_prefix('+').map(|x| x.parse().ok()).unwrap_or_else(|| r.strip_prefix('-').and_then(|x| x.parse::<i32>().ok()).map(|x| -x))?;
    format!("Etc/GMT{:+}", -n).replace("+0", "").parse().ok()
}
pub fn zone(name: &str) -> Option<Tz> {
    let s = name.trim().trim_end_matches(" time").to_lowercase().replace('_', " ");
    if matches!(s.as_str(), "here" | "local" | "home" | "me") {
        return Some(home());
    }
    if let Some((_, z)) = NAMES.iter().find(|(n, _)| *n == s) {
        return z.parse().ok();
    }
    plus(&s).or_else(|| TZ_VARIANTS.iter().find(|z| { let n = z.name().to_lowercase().replace('_', " "); n == s || n.contains('/') && n.rsplit('/').next() == Some(&s) }).copied())
}
pub fn place(z: Tz) -> String {
    let n = z.name();
    if let Some(o) = n.strip_prefix("Etc/GMT") {
        return format!("UTC{}", if let Some(x) = o.strip_prefix('-') { format!("+{x}") } else { o.replace('+', "-") });
    }
    let city = n.rsplit('/').next().unwrap_or(n).replace('_', " ");
    match STATES.iter().find(|(z, _)| *z == n) { Some((_, state)) => format!("{city}, {state}"), None => city }
}

fn clock(w: &str, next: Option<&str>) -> Option<(NaiveTime, usize)> {
    match w {
        "noon" | "midday" => return NaiveTime::from_hms_opt(12, 0, 0).map(|t| (t, 1)),
        "midnight" => return NaiveTime::from_hms_opt(0, 0, 0).map(|t| (t, 1)),
        _ => {}
    }
    let half = |s: &str| match s { "am" | "a.m." | "a.m" | "a" => Some(false), "pm" | "p.m." | "p.m" | "p" => Some(true), _ => None };
    let cut = w.find(|c: char| !c.is_ascii_digit() && c != ':' && c != '.').unwrap_or(w.len());
    let (digits, tail) = w.split_at(cut);
    let (pm, used) = match (half(tail), next.and_then(half)) { (Some(x), _) => (Some(x), 1), (_, Some(x)) if tail.is_empty() => (Some(x), 2), _ if tail.is_empty() => (None, 1), _ => return None };
    let digits = digits.trim_end_matches('.');
    let p: Vec<&str> = digits.split([':', '.']).collect();
    let mut n: Vec<u32> = p.iter().map(|x| x.parse().ok()).collect::<Option<_>>()?;
    if n.len() == 1 && (digits.len() == 4 || digits.len() == 3 && pm.is_some()) { n = vec![n[0] / 100, n[0] % 100] } // 1530, 330pm
    else if n.len() == 1 && pm.is_none() { return None } // a bare "3" could be anything
    if n.len() == 2 && p.len() == 2 && p[1].len() != 2 { return None }
    let mut h = n[0];
    if let Some(pm) = pm {
        if !(1..=12).contains(&h) { return None }
        h = h % 12 + if pm { 12 } else { 0 };
    }
    NaiveTime::from_hms_opt(h, *n.get(1).unwrap_or(&0), *n.get(2).unwrap_or(&0)).map(|t| (t, used))
}
fn month(w: &str) -> Option<u32> {
    const M: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
    if w.len() < 3 { return None }
    if w == "sept" { return Some(9) }
    M.iter().position(|m| *m == w || w.len() == 3 && m.starts_with(w)).map(|i| i as u32 + 1)
}
fn weekday(w: &str) -> Option<Weekday> {
    const D: [&str; 7] = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];
    if w.len() < 3 { return None }
    D.iter().position(|d| *d == w || (w.len() <= 5 && d.starts_with(w))).and_then(|i| Weekday::try_from(i as u8).ok())
}
fn day_number(w: &str) -> Option<u32> {
    let t = w.trim_end_matches("st").trim_end_matches("nd").trim_end_matches("rd").trim_end_matches("th");
    (t.len() <= 2).then(|| t.parse().ok()).flatten().filter(|d| (1..=31).contains(d))
}

#[derive(Debug, Clone)]
pub struct Moment { pub at: DateTime<Utc>, pub from: Tz, pub to: Vec<Tz>, /// something worth saying about how it was read
    pub note: Option<String> }

/// `now` and `here` are given, so tests can choose them.
pub fn read(text: &str, now: DateTime<Utc>, here: Tz) -> Result<Moment, String> {
    let raw = text.trim();
    // Exact forms first: 2026-01-05T09:00:00Z, and seconds or milliseconds since 1970
    let (body, to) = split_to(raw)?;
    let done = |at: DateTime<Utc>, from: Tz| Ok(Moment { at, from, to: to.clone(), note: None });
    if let Ok(d) = DateTime::parse_from_rfc3339(body).or_else(|_| DateTime::parse_from_rfc2822(body)) { return done(d.with_timezone(&Utc), here) }
    if body.len() >= 9 && body.bytes().all(|b| b.is_ascii_digit()) {
        let n: i64 = body.parse().map_err(|_| "That number is too long to be a time.")?;
        if let Some(d) = if body.len() >= 12 { DateTime::from_timestamp_millis(n) } else { DateTime::from_timestamp(n, 0) } { return done(d, here) }
    }
    let low = body.to_lowercase().replace([',', '@'], " ").replace('t', "t");
    let low = match low.find('t') { Some(i) if i >= 10 && low.as_bytes()[i - 1].is_ascii_digit() && low.as_bytes().get(i + 1).is_some_and(u8::is_ascii_digit) => format!("{} {}", &low[..i], &low[i + 1..]), _ => low };
    let w: Vec<&str> = low.split_whitespace().collect();
    let (mut time, mut from, mut note) = (None, None, None);
    #[derive(Clone, Copy)]
    enum Day { On(NaiveDate), In(i64), Next(Weekday), Date(u32, u32) }
    let mut day: Option<Day> = None;
    let mut shift = Duration::zero();
    let mut current = false; // the time was "now", rather than one that was written
    let mut i = 0;
    while i < w.len() {
        let x = w[i];
        let next = w.get(i + 1).copied();
        // the longest place name that fits, up to three words
        let named = || (1..=3.min(w.len() - i)).rev().find_map(|n| zone(&w[i..i + n].join(" ")).map(|z| (z, n)));
        if matches!(x, "at" | "on" | "in" | "the" | "of" | "time" | "this" | "from") && !(x == "in" && next.is_some_and(|n| n.parse::<i64>().is_ok())) { i += 1; continue }
        if x == "now" { let l = now.with_timezone(&from.unwrap_or(here)); time = Some(l.time()); current = true; i += 1; continue }
        if let Some(d) = match x { "today" | "tonight" => Some(0), "tomorrow" | "tmrw" | "tmr" => Some(1), "yesterday" => Some(-1), _ => None } { day = Some(Day::In(d)); i += 1; continue }
        if x == "in" { // in 3 hours
            let n: i64 = w[i + 1].parse().unwrap();
            let unit = w.get(i + 2).copied().unwrap_or("");
            shift = if unit.starts_with("min") { Duration::try_minutes(n) } else if unit.starts_with('h') { Duration::try_hours(n) } else if unit.starts_with("day") { Duration::try_days(n) } else if unit.starts_with("week") { Duration::try_weeks(n) } else { None }.ok_or_else(|| format!("I didn't understand \"in {n} {unit}\"."))?;
            if time.is_none() { time = Some(now.with_timezone(&from.unwrap_or(here)).time()); current = true; }
            i += 3; continue;
        }
        if x == "next" { if let Some(d) = next.and_then(weekday) { day = Some(Day::Next(d)); i += 2; continue } }
        if let Ok(d) = NaiveDate::parse_from_str(x, "%Y-%m-%d") { day = Some(Day::On(d)); i += 1; continue }
        if x.matches('/').count() == 2 {
            let p: Vec<i32> = x.split('/').filter_map(|n| n.parse().ok()).collect();
            if p.len() == 3 {
                let (d, m, y) = if p[0] > 31 { (p[2], p[1], p[0]) } else { (p[0], p[1], if p[2] < 100 { p[2] + 2000 } else { p[2] }) };
                let (d, m) = if m > 12 && d <= 12 { (m, d) } else { if d <= 12 && m <= 12 && d != m && p[0] <= 31 { note = Some("Read as day/month/year.".to_string()) } (d, m) };
                day = Some(Day::On(NaiveDate::from_ymd_opt(y, m as u32, d as u32).ok_or_else(|| format!("{x} isn't a real date."))?)); i += 1; continue;
            }
        }
        let after = |k: usize| w.get(k).and_then(|y| y.parse::<i32>().ok().filter(|y| (1900..2200).contains(y) && w[k].len() == 4 && (time.is_some() || w[k + 1..].iter().enumerate().any(|(j, t)| clock(t, w.get(k + 2 + j).copied()).is_some()))));
        let pair = if let (Some(d), Some(m)) = (day_number(x), next.and_then(month)) { Some((d, m)) } else if let (Some(m), Some(d)) = (month(x), next.and_then(day_number)) { Some((d, m)) } else { None };
        if let Some((d, m)) = pair {
            i += 2;
            day = Some(if let Some(y) = after(i) { i += 1; Day::On(NaiveDate::from_ymd_opt(y, m, d).ok_or("That isn't a real date.")?) } else { Day::Date(d, m) });
            continue;
        }
        if let Some((t, used)) = clock(x, next) { if time.is_some() { return Err("There are two times there. Give one, like \"3pm Friday Sydney\".".into()) } time = Some(t); i += used; continue }
        if let Some((z, n)) = named() { from = Some(z); i += n; continue }
        if let Some(d) = weekday(x) { if day.is_none() { day = Some(Day::Next(d)) } i += 1; continue }
        // 3pm+... or 15:00z, 3pmAEST: a zone stuck to the time
        if let Some(cut) = x.find(|c: char| c.is_alphabetic()) { if let (Some((t, _)), Some(z)) = (clock(&x[..cut], None), zone(&x[cut..])) { time = Some(t); from = Some(z); i += 1; continue } }
        return Err(format!("I didn't understand \"{x}\". Try something like \"3pm Friday Sydney to London\"."));
    }
    let from = from.unwrap_or(here);
    let local = now.with_timezone(&from);
    if time.is_none() && day.is_none() && !w.is_empty() { time = Some(local.time()); current = true } // just a place: what time is it there?
    if current && matches!(day, None | Some(Day::In(0))) { return Ok(Moment { at: now + shift, from, to, note }) }
    // "tomorrow" and "Friday" are by the calendar of whoever is asking, not of the place they're asking about
    let asked = now.with_timezone(&here);
    let today = asked.date_naive();
    let Some(time) = time else { return Err(if w.is_empty() { "Type a time, like \"3pm Friday Sydney to London\".".into() } else { "What time? For example \"3pm Friday Sydney to London\".".to_string() }) };
    let date = match day {
        None | Some(Day::In(0)) => Some(today),
        Some(Day::In(n)) => Some(today + Duration::days(n)),
        Some(Day::On(d)) => Some(d),
        Some(Day::Next(d)) => { let ahead = (d.num_days_from_monday() + 7 - today.weekday().num_days_from_monday()) % 7; Some(today + Duration::days(if ahead == 0 && time <= asked.time() { 7 } else { ahead as i64 })) }
        Some(Day::Date(d, m)) => { let y = today.year(); (0..5).filter_map(|k| NaiveDate::from_ymd_opt(y + k, m, d)).find(|x| *x >= today) }
    }.ok_or("That isn't a real date.")?;
    let wall: NaiveDateTime = date.and_time(time);
    let at = match from.from_local_datetime(&wall) {
        LocalResult::Single(t) => t,
        LocalResult::Ambiguous(a, _) => { note = Some("The clocks go back then, so this time happens twice. This is the first.".into()); a }
        LocalResult::None => { note = Some("The clocks go forward then and skip this time, so this is an hour later.".into()); from.from_local_datetime(&(wall + Duration::hours(1))).earliest().ok_or("That time doesn't exist there.")? }
    };
    Ok(Moment { at: at.with_timezone(&Utc) + shift, from, to, note })
}

/// "3pm Sydney to London and Tokyo" splits into the time and the places. "in" works too: "3pm Sydney in London".
fn split_to(s: &str) -> Result<(&str, Vec<Tz>), String> {
    let low = s.to_ascii_lowercase();
    for sep in [" to ", " in ", " -> ", " → ", " as "] {
        let Some(i) = low.rfind(sep) else { continue };
        let rest = &s[i + sep.len()..];
        let parts: Vec<&str> = rest.split([',', '&']).flat_map(|p| p.split(" and ")).map(str::trim).filter(|p| !p.is_empty()).collect();
        let zones: Vec<Option<Tz>> = parts.iter().map(|p| zone(p)).collect();
        if !zones.is_empty() && zones.iter().all(Option::is_some) {
            // "3pm in Perth" has only one place: that's where the time is, not where it's going
            if sep == " in " && read_places(&s[..i]) == 0 { continue }
            return Ok((s[..i].trim(), zones.into_iter().flatten().collect()));
        }
        if sep != " in " { let bad = parts.iter().zip(&zones).find(|(_, z)| z.is_none()).map(|(p, _)| *p).unwrap_or(""); return Err(format!("I don't know the place \"{bad}\". Try the nearest big city.")) }
    }
    Ok((s, vec![]))
}
fn read_places(s: &str) -> usize {
    let l = s.to_lowercase();
    let w: Vec<&str> = l.split_whitespace().collect();
    if w.contains(&"now") || w.is_empty() { return 1 }
    (0..w.len()).filter(|&i| (1..=3.min(w.len() - i)).any(|n| zone(&w[i..i + n].join(" ")).is_some())).count()
}

pub struct Shown { pub zone: Tz, pub place: String, pub time: String, pub date: String, pub offset: String, pub short: String, /// days after (or before) the date where it was asked
    pub days: i64, pub iso: String }
pub fn show(m: &Moment, z: Tz) -> Shown {
    let l = m.at.with_timezone(&z);
    let secs = l.offset().fix().local_minus_utc();
    let mins = secs.abs() / 60;
    let offset = if secs == 0 { "UTC".into() } else { format!("UTC{}{}{}", if secs < 0 { '-' } else { '+' }, mins / 60, if mins % 60 > 0 { format!(":{:02}", mins % 60) } else { String::new() }) };
    let short = l.format("%Z").to_string();
    Shown {
        zone: z, place: place(z), time: l.format("%-I:%M %P").to_string(), date: l.format("%a %-d %b %Y").to_string(), offset,
        short: if short.starts_with(['+', '-']) { String::new() } else { short },
        days: (l.date_naive() - m.at.with_timezone(&m.from).date_naive()).num_days(), iso: l.to_rfc3339(),
    }
}
#[allow(dead_code)]
pub fn summer(m: &Moment, z: Tz) -> bool { m.at.with_timezone(&z).offset().dst_offset() != Duration::zero() }

#[cfg(test)]
mod tests {
    use super::*;
    use chrono_tz::Australia::Perth;
    // Wednesday 7 January 2026, 10:00 in Perth
    fn now() -> DateTime<Utc> { "2026-01-07T02:00:00Z".parse().unwrap() }
    fn iso(s: &str) -> String { read(s, now(), Perth).map(|m| m.at.format("%Y-%m-%dT%H:%MZ").to_string()).unwrap_or_else(|e| e) }
    #[test]
    fn times_as_people_write_them() {
        for (s, want) in [
            ("3pm", "2026-01-07T07:00Z"), ("3:30 pm", "2026-01-07T07:30Z"), ("15:30", "2026-01-07T07:30Z"), ("1530", "2026-01-07T07:30Z"), ("330pm", "2026-01-07T07:30Z"),
            ("3pm Sydney", "2026-01-07T04:00Z"), ("3pm AEDT", "2026-01-07T04:00Z"), ("3pm friday sydney to london", "2026-01-09T04:00Z"), ("Friday 3pm in Sydney", "2026-01-09T04:00Z"),
            ("9am tomorrow New York", "2026-01-08T14:00Z"), ("9am 4 July New York", "2026-07-04T13:00Z"), ("July 4th 9am nyc", "2026-07-04T13:00Z"), ("4 july 2027 9am nyc", "2027-07-04T13:00Z"),
            ("noon", "2026-01-07T04:00Z"), ("midnight tomorrow", "2026-01-07T16:00Z"), ("12am tomorrow", "2026-01-07T16:00Z"), ("12pm", "2026-01-07T04:00Z"),
            ("2026-03-01 14:00", "2026-03-01T06:00Z"), ("2026-03-01T14:00", "2026-03-01T06:00Z"), ("2026-03-01T14:00:00Z", "2026-03-01T14:00Z"), ("2026-03-01T14:00:00+02:00", "2026-03-01T12:00Z"), ("5/3/2026 2pm", "2026-03-05T06:00Z"),
            ("1767751200", "2026-01-07T02:00Z"), ("1767751200000", "2026-01-07T02:00Z"), ("now", "2026-01-07T02:00Z"), ("in 3 hours", "2026-01-07T05:00Z"), ("14:00 utc", "2026-01-07T14:00Z"), ("14:00z", "2026-01-07T14:00Z"),
            ("2pm utc+8", "2026-01-07T06:00Z"), ("2pm gmt-3", "2026-01-07T17:00Z"), ("wednesday 9am", "2026-01-14T01:00Z"), ("wednesday 11am", "2026-01-07T03:00Z"), ("Tokyo", "2026-01-07T02:00Z"), ("5 mar 8am los angeles", "2026-03-05T16:00Z"),
        ] { assert_eq!(iso(s), want, "{s}") }
    }
    #[test]
    fn where_to() {
        let to = |s: &str| read(s, now(), Perth).unwrap().to.iter().map(|z| z.name()).collect::<Vec<_>>().join(" ");
        assert_eq!(to("3pm Sydney to London and Tokyo"), "Europe/London Asia/Tokyo");
        assert_eq!(to("3pm Sydney in london"), "Europe/London");
        assert_eq!(to("3pm to new york, la & bali"), "America/New_York America/Los_Angeles Asia/Makassar");
        assert_eq!(to("3pm in Sydney"), "");
        assert_eq!(to("now in tokyo"), "Asia/Tokyo");
        assert_eq!(to("1767751200 to utc"), "UTC");
    }
    #[test]
    fn shown_with_the_day_it_falls_on() {
        let m = read("3pm Friday Sydney to New York", now(), Perth).unwrap();
        let s = show(&m, m.to[0]);
        assert_eq!((s.time.as_str(), s.date.as_str(), s.offset.as_str(), s.short.as_str(), s.days), ("11:00 pm", "Thu 8 Jan 2026", "UTC-5", "EST", -1));
        assert_eq!(show(&m, zone("mumbai").unwrap()).offset, "UTC+5:30");
        assert_eq!(place(zone("utc+8").unwrap()), "UTC+8");
    }
    #[test]
    fn every_zone_is_known() {
        for n in STATES.iter().map(|(z, _)| *z).chain(USUAL).chain(REST.lines()) { assert!(n.parse::<Tz>().is_ok(), "{n}") }
        for (s, want) in [("nsw", "Sydney, NSW"), ("Victoria", "Melbourne, VIC"), ("queensland", "Brisbane, QLD"), ("wa", "Perth, WA"), ("south australia", "Adelaide, SA"), ("tas", "Hobart, TAS"), ("canberra", "Canberra, ACT"), ("northern territory", "Darwin, NT")] { assert_eq!(place(zone(s).unwrap()), want) }
    }
    #[test]
    fn clock_changes() {
        assert!(read("2026-10-04 2:30 Sydney", now(), Perth).unwrap().note.unwrap().contains("forward"));
        assert!(read("2026-04-05 2:30 Sydney", now(), Perth).unwrap().note.unwrap().contains("twice"));
    }
    #[test]
    fn says_what_it_did_not_understand() {
        assert!(iso("3pm sydny").contains("\"sydny\""));
        assert!(iso("3pm to narnia").contains("narnia"));
        assert!(iso("25:00").contains("25:00"));
        assert!(iso("30 feb 3pm").contains("real date"));
        assert!(iso("tomorrow").contains("What time"));
        assert!(iso("").contains("Type a time"));
        assert!(iso("in 99999999999999 hours").contains("understand"));
        for s in ["é", "3pm é", "🙂 3pm", "tttttttttttt", "-", "//", ":", "in", "in 3", "next", "12:", "1:2:3:4"] { let _ = iso(s); }
    }
}
