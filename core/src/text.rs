//! Changing the case of text: words are found first, so any style can become any other.
pub const STYLES: [(&str, &str, &str); 13] = [
    ("upper", "UPPERCASE", "HELLO BIG WORLD"),
    ("lower", "lowercase", "hello big world"),
    ("title", "Title Case", "Hello Big World"),
    ("sentence", "Sentence case", "Hello big world"),
    ("camel", "camelCase", "helloBigWorld"),
    ("pascal", "PascalCase", "HelloBigWorld"),
    ("snake", "snake_case", "hello_big_world"),
    ("constant", "CONSTANT_CASE", "HELLO_BIG_WORLD"),
    ("kebab", "kebab-case", "hello-big-world"),
    ("train", "Train-Case", "Hello-Big-World"),
    ("dot", "dot.case", "hello.big.world"),
    ("path", "path/case", "hello/big/world"),
    ("swap", "sWAP cASE", "hELLO bIG wORLD"),
];
const SMALL: [&str; 20] = ["a", "an", "and", "as", "at", "but", "by", "for", "from", "in", "into", "nor", "of", "on", "or", "the", "to", "via", "vs", "with"];

/// "parseHTTPResponse2_old-name" is parse, HTTP, Response2, old, name.
pub fn words(line: &str) -> Vec<String> {
    let c: Vec<char> = line.chars().collect();
    let mut out: Vec<String> = vec![];
    let mut now = String::new();
    for i in 0..c.len() {
        let ch = c[i];
        if (ch == '\'' || ch == '’') && !now.is_empty() && c.get(i + 1).is_some_and(|n| n.is_alphabetic()) {
            continue; // don't is one word: dont
        }
        if !ch.is_alphanumeric() {
            if !now.is_empty() {
                out.push(std::mem::take(&mut now));
            }
            continue;
        }
        if ch.is_uppercase() && !now.is_empty() {
            let before = c[i - 1];
            if before.is_lowercase() || before.is_numeric() || (before.is_uppercase() && c.get(i + 1).is_some_and(|n| n.is_lowercase())) {
                out.push(std::mem::take(&mut now));
            }
        }
        now.push(ch);
    }
    if !now.is_empty() {
        out.push(now);
    }
    out
}

fn capital(w: &str) -> String {
    let mut c = w.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase()).unwrap_or_default()
}
/// Capitals for the first letter of each word, keeping the punctuation and spaces as they were.
fn title(line: &str) -> String {
    let parts: Vec<&str> = line.split(' ').collect();
    let real: Vec<usize> = (0..parts.len()).filter(|&i| parts[i].chars().any(char::is_alphanumeric)).collect();
    let mut start = true;
    parts.iter().enumerate().map(|(i, p)| {
        let low = p.to_lowercase();
        let edge = start || Some(&i) == real.last();
        if real.contains(&i) {
            start = p.ends_with([':', '.', '!', '?']);
        }
        if !edge && SMALL.contains(&low.as_str()) {
            return low;
        }
        let mut up = true;
        low.chars().map(|ch| {
            let x = if up && ch.is_alphanumeric() { ch.to_uppercase().collect() } else { ch.to_string() };
            up = if ch.is_alphanumeric() { false } else { matches!(ch, '-' | '/' | '(' | '"' | '“' | '[') || (up && !ch.is_alphanumeric()) };
            x
        }).collect::<String>()
    }).collect::<Vec<_>>().join(" ")
}
fn sentence(line: &str) -> String {
    let mut up = true;
    let mut ended = false;
    let low = line.to_lowercase();
    let c: Vec<char> = low.chars().collect();
    let mut out = String::new();
    for (i, &ch) in c.iter().enumerate() {
        let lone = |k: usize| !(k > 0 && c[k - 1].is_alphanumeric()) && !c.get(k + 1).is_some_and(|n| n.is_alphanumeric());
        if ch.is_alphanumeric() {
            if up || (ch == 'i' && lone(i)) { out.extend(ch.to_uppercase()) } else { out.push(ch) }
            up = false;
            ended = false;
        } else {
            if matches!(ch, '.' | '!' | '?') { ended = true } else if ch.is_whitespace() && ended { up = true }
            out.push(ch);
        }
    }
    out
}

pub fn change(text: &str, style: &str) -> Result<String, String> {
    let join = |line: &str, with: &str, f: &dyn Fn(usize, &str) -> String| words(line).iter().enumerate().map(|(i, w)| f(i, w)).collect::<Vec<_>>().join(with);
    let low = |_: usize, w: &str| w.to_lowercase();
    let cap = |_: usize, w: &str| capital(w);
    // A name written as code (big_red-fox, bigRedFox) becomes ordinary words when asked for as a title or sentence
    let plain = |line: &str| if line.trim().contains(' ') || words(line).len() < 2 || line.contains("://") || line.contains('@') { line.to_string() } else { words(line).join(" ") };
    let one = |line: &str| -> Option<String> {
        Some(match style {
            "upper" => line.to_uppercase(),
            "lower" => line.to_lowercase(),
            "title" => title(&plain(line)),
            "sentence" => sentence(&plain(line)),
            "swap" => line.chars().map(|c| if c.is_uppercase() { c.to_lowercase().collect::<String>() } else { c.to_uppercase().collect() }).collect(),
            "camel" => join(line, "", &|i, w| if i == 0 { w.to_lowercase() } else { capital(w) }),
            "pascal" => join(line, "", &cap),
            "snake" => join(line, "_", &low),
            "constant" => join(line, "_", &|_, w| w.to_uppercase()),
            "kebab" => join(line, "-", &low),
            "train" => join(line, "-", &cap),
            "dot" => join(line, ".", &low),
            "path" => join(line, "/", &low),
            _ => return None,
        })
    };
    // Each line on its own, so a list stays a list
    text.split('\n').map(one).collect::<Option<Vec<_>>>().map(|l| l.join("\n")).ok_or_else(|| format!("There's no \"{style}\" case. Choose from: {}.", STYLES.map(|s| s.0).join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_style_from_every_other() {
        for (a, _, example) in STYLES {
            for (b, _, want) in STYLES {
                if a == "swap" || b == "swap" && a != "title" { continue }
                if matches!(b, "upper" | "lower" | "swap") && !example.contains(' ') { continue } // these keep the punctuation
                assert_eq!(change(example, b).unwrap(), want, "{a} to {b}");
            }
        }
    }
    #[test]
    fn hard_words() {
        assert_eq!(words("parseHTTPResponse2_old-name"), ["parse", "HTTP", "Response2", "old", "name"]);
        assert_eq!(change("Don't stop – café n°5", "snake").unwrap(), "dont_stop_café_n_5");
        assert_eq!(change("the lord of the rings: the two towers", "title").unwrap(), "The Lord of the Rings: The Two Towers");
        assert_eq!(change("WHAT I SAID. it's (REALLY) ok? yes", "sentence").unwrap(), "What I said. It's (really) ok? Yes");
        assert_eq!(change("first item\nsecondItem\n", "kebab").unwrap(), "first-item\nsecond-item\n");
        assert_eq!(change("ÉCOLE straße", "pascal").unwrap(), "ÉcoleStraße");
        assert!(change("x", "nope").is_err());
        assert_eq!(change("", "title").unwrap(), "");
    }
}
