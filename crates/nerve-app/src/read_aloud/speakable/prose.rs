//! Plain prose for read aloud (the web's `speakable-prose.ts`): emoji
//! dropped, bare URLs said as their host, and symbols, abbreviations, units
//! and ISO dates said as words, because the speech engine reads characters it
//! does not know literally or not at all.

use std::sync::LazyLock;

use fancy_regex::{Regex, Replacer};

pub(super) type Captures<'t> = fancy_regex::Captures<'t, str>;

/// Compiles a rule. The patterns are constants, so a bad one is a bug that
/// the tests find.
pub(super) fn rule(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a valid pattern")
}

/// Replaces every match; text a rule gives up on (its backtracking limit) is
/// left as it is.
pub(super) fn replace(text: &str, rule: &Regex, with: impl Replacer) -> String {
    match rule.try_replacen(text, 0, with) {
        Ok(out) => out.into_owned(),
        Err(_) => text.to_string(),
    }
}

static EMOJI: LazyLock<Regex> = LazyLock::new(|| {
    rule(
        r"[\p{Extended_Pictographic}\p{Regional_Indicator}\x{1F3FB}-\x{1F3FF}\x{FE0F}\x{200D}\x{20E3}]",
    )
});

static BARE_URL: LazyLock<Regex> =
    LazyLock::new(|| rule(r#"(?i)\b(?:https?://|www\.)[^\s<>()]+[^\s<>().,;:!?'"]"#));

/// Symbols, then abbreviations (said in full; their dots would also end a
/// sentence), in the order they apply.
static WORDS: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
    [
        (r"\s*(?:->|=>|→|⇒)\s*", " to "),
        (r"\s*(?:>=|≥)\s*", " at least "),
        (r"\s*(?:<=|≤)\s*", " at most "),
        (r"\s*(?:!==|!=|≠)\s*", " not equal to "),
        (r"\s*&&\s*", " and "),
        (r"\s*\|\|\s*", " or "),
        (r"\s*={2,3}\s*", " equals "),
        // "[V] = verified" defines a term; "x = 5", "a+b=c" state a value.
        (
            r"(?i)\s+=\s+(?=(?:true|false|null|none|\d|\w\b))",
            " equals ",
        ),
        (r"\s+=\s+(?=\p{L})", " means "),
        (r"(?<=\w)=(?=\w)", " equals "),
        // A colon is a pause, and "10:30" a time; these two lose words
        // otherwise.
        (r"\b([A-Za-z][\w.-]*):(\d{2,5})\b", "${1} port ${2}"),
        (r"(?<![\d:])(\d+):(\d)(?![\d:])", "${1} to ${2}"),
        // A middle dot separates items: "a · b · c".
        (r"\s*·\s*", ", "),
        (r"(?<![\w~])[~≈](?=\s?\d)", "about "),
        (r"±\s?(?=\d)", "plus or minus "),
        (r"(?<=\d)\s*\+\s*(?=\d)", " plus "),
        (r"(?<=\d)\s*×\s*(?=\d)", " times "),
        (r"§\s?(?=\d)", "section "),
        (r"(?<![\w&])#(?=\d)", "number "),
        (r"(?i)\be\.g\.(?=[\s,)]|$)", "for example"),
        (r"(?i)\bi\.e\.(?=[\s,)]|$)", "that is"),
        (r"(?i)\betc\.(?=[\s,)])", "and so on"),
        (r"(?i)\bvs\.?(?=\s)", "versus"),
        (r"\bchars\b", "characters"),
    ]
    .map(|(pattern, words)| (rule(pattern), words))
    .into()
});

/// "300 km/h" → "300 kilometres per hour".
static NUMBER_WITH_UNIT: LazyLock<Regex> = LazyLock::new(|| {
    rule(r"(\d+(?:[.,]\d+)?)\s?(km/h|mph|ms|KB|MB|GB|TB|KiB|MiB|GiB|%|°C|°F)(?![\w/])")
});

fn unit_words(unit: &str) -> &'static str {
    match unit {
        "km/h" => "kilometres per hour",
        "mph" => "miles per hour",
        "ms" => "milliseconds",
        "KB" => "kilobytes",
        "MB" => "megabytes",
        "GB" => "gigabytes",
        "TB" => "terabytes",
        "KiB" => "kibibytes",
        "MiB" => "mebibytes",
        "GiB" => "gibibytes",
        "°C" => "degrees Celsius",
        "°F" => "degrees Fahrenheit",
        _ => "percent",
    }
}

/// "10 K", "15.9K chars" → thousand. Written together ("4K") only before a
/// counted noun, so "4K video" keeps its K.
static THOUSANDS: LazyLock<Regex> = LazyLock::new(|| {
    rule(
        r"(\d+(?:\.\d+)?)(?:\s[Kk](?![\w/])|[Kk](?=\s+(?:characters|chars|tokens|lines|items|rows|files|words|requests|users)\b))",
    )
});

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
static ISO_DATE: LazyLock<Regex> = LazyLock::new(|| rule(r"\b(\d{4})-(\d{2})-(\d{2})\b"));

/// Acronyms said as a word that the pronunciation step spells out instead.
/// Others are left in capitals: it knows many (SQL, GUI, ASCII) and spells
/// the rest.
static ACRONYM: LazyLock<Regex> = LazyLock::new(|| rule(r"\b(JSON|YAML|TOML|WASM|CORS|NaN)(s?)\b"));

/// Says the acronyms of [`ACRONYM`] as words.
pub fn say_acronyms(text: &str) -> String {
    replace(text, &ACRONYM, |c: &Captures| {
        let word = match &c[1] {
            "JSON" => "Jason",
            "YAML" => "yam l",
            "TOML" => "Tom l",
            "WASM" => "was m",
            "CORS" => "cors",
            _ => "nan",
        };
        format!("{word}{}", &c[2])
    })
}

/// `dryRun`, `quick_script` in prose: the pronunciation step merges them.
static PROSE_IDENTIFIER: LazyLock<Regex> =
    LazyLock::new(|| rule(r"\b(?:[a-z]{2,}(?:[A-Z][a-z]+)+|[a-z][a-z0-9]*(?:_[a-z0-9]+)+)\b"));
static CAMEL_HUMP: LazyLock<Regex> = LazyLock::new(|| rule(r"([a-z])([A-Z])"));

/// Cleans plain prose: emoji dropped, symbols and bare URLs said as words.
pub fn clean_prose(text: &str) -> String {
    let mut next = replace(text, &EMOJI, "");
    next = replace(&next, &PROSE_IDENTIFIER, |c: &Captures| {
        replace(&c[0].replace('_', " "), &CAMEL_HUMP, "${1} ${2}").to_lowercase()
    });
    next = replace(&next, &BARE_URL, |c: &Captures| {
        let url = &c[0];
        let www = url.get(..4).is_some_and(|s| s.eq_ignore_ascii_case("www."));
        let host = if www {
            url_host(&format!("http://{url}"))
        } else {
            url_host(url)
        };
        link_words(host)
    });
    next = replace(&next, &ISO_DATE, |c: &Captures| {
        let month = c[2].parse::<usize>().ok().and_then(|m| m.checked_sub(1));
        let day = c[3].parse::<u32>().unwrap_or(0);
        match month.and_then(|m| MONTHS.get(m)) {
            Some(month) if (1..=31).contains(&day) => format!("{month} {day}, {}", &c[1]),
            _ => c[0].to_string(),
        }
    });
    for (pattern, words) in WORDS.iter() {
        next = replace(&next, pattern, *words);
    }
    next = replace(&next, &THOUSANDS, "${1} thousand");
    replace(&next, &NUMBER_WITH_UNIT, |c: &Captures| {
        format!("{} {}", &c[1], unit_words(&c[2]))
    })
}

/// How a link without a readable label is said.
pub fn link_words(host: Option<String>) -> String {
    match host {
        Some(host) => format!("a link to {host}"),
        None => "a link".to_string(),
    }
}

pub fn url_host(url: &str) -> Option<String> {
    let url = url::Url::parse(url).ok()?;
    let host = url.host_str()?;
    let host = host.strip_prefix("www.").unwrap_or(host);
    (!host.is_empty()).then(|| host.to_string())
}
