//! The title of a new conversation: derived from its first prompt, and optionally replaced
//! by one a model writes. A port of the reference, pattern by pattern.

mod ai;
mod images;
mod js;
mod references;
mod vocabulary;

pub use ai::validate_title;
pub(crate) use ai::{has_meaningful_input, prepare_input};

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;

use images::has_image;
use js::{compile, js};
use nerve_compat::regex::Regex;
use nerve_compat::{text, utf16};
use references::{Reference, placeholder, protect_references};
use std::collections::HashSet;
use std::sync::LazyLock;
use unicode_segmentation::UnicodeSegmentation;
use vocabulary::{ACTIONS, EXTENSIONS, IMAGE_EXTENSIONS};

const DEFAULT_TITLE: &str = "New Conversation";
const IMAGE_TITLE: &str = "Image Review";
const MAX_TITLE: usize = 100;
const SOFT_TITLE: usize = 70;
const MAX_WORDS: usize = 9;
const MAX_INPUT: usize = 32_768;
const MAX_TOKEN: usize = 512;

/// Several patterns take time quadratic in a run without whitespace, so a pasted blob would
/// hold the database thread for seconds. No title reaches into a run this long.
fn cap_tokens(value: &str, limit: usize) -> std::borrow::Cow<'_, str> {
    let mut run = 0;
    if value.chars().all(|c| {
        run = if text::is_whitespace(c) { 0 } else { run + 1 };
        run <= limit
    }) {
        return value.into();
    }
    let mut run = 0;
    value
        .chars()
        .filter(|&c| {
            run = if text::is_whitespace(c) { 0 } else { run + 1 };
            run <= limit
        })
        .collect::<String>()
        .into()
}

static LEADING_ACTION: LazyLock<Regex> =
    LazyLock::new(|| compile(&format!(r"^(?:{})(?:\s|:|$)", *ACTIONS), "iu"));
static ANY_ACTION: LazyLock<Regex> =
    LazyLock::new(|| compile(&format!(r"\b(?:{})\b", *ACTIONS), "iu"));
static FILE_REFERENCE: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        &format!(
            r"(?:\b[A-Za-z]:[\\\/][^\s),;]+|(?:^|\s)(?:~|\.{{1,2}}|\/)?(?:[\w.\-]+[\\\/])+[\w.\-]+(?::\d+(?::\d+)?)?|\b[\w.\-]+\.(?:{EXTENSIONS})(?::\d+(?::\d+)?)?)"
        ),
        "i",
    )
});
static LEADING_IMAGE_NAME: LazyLock<Regex> =
    LazyLock::new(|| compile(&format!(r"^[\w.\-]+\.(?:{IMAGE_EXTENSIONS})\s+"), "iu"));
static BARE_PRONOUN: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        &format!(
            r"^(?:{})\s+(?:this|that|it|them|these|those)(?:\s+(?:please|for me))?$",
            *ACTIONS
        ),
        "iu",
    )
});

js!(
    SEQUENCING,
    r"^(?:then|finally|also|afterwards?|after\s+that|lastly|next)\b",
    "iu"
);
js!(
    PROCESS,
    r"\b(?:review\s+your\s+own|finish\s+with|short\s+summary|step\s+by\s+step|separate\s+tool\s+calls|keep\s+the\s+todo\s+list|as\s+you\s+go)\b",
    "iu"
);
js!(BACKTICK_BLOCK, r"```[\s\S]*?```", "gu");
js!(TILDE_BLOCK, r"~~~[\s\S]*?~~~", "gu");
js!(OPEN_BLOCK, r"(?:```|~~~)[\s\S]*$", "u");
js!(URLS, r"https?:\/\/\S+|www\.\S+", "giu");

fn strip_code_blocks(value: &str) -> String {
    let value = js::replace(&BACKTICK_BLOCK, value, "\n");
    let value = js::replace(&TILDE_BLOCK, &value, "\n");
    js::replace(&OPEN_BLOCK, &value, "\n")
}

js!(MD_IMAGE, r"!\[[^\]]*\]\([^)]*\)", "gu");
js!(MD_LINK, r"\[([^\]]+)\]\([^)]*\)", "gu");
js!(MD_CODE, r"`([^`]+)`", "gu");
js!(DOUBLE_QUOTES, r"[“”]", "gu");
js!(SINGLE_QUOTES, r"[‘’]", "gu");
js!(EMPHASIS, r"[*_~]", "gu");
js!(HEADING, r"^\s{0,3}#{1,6}\s+", "gu");
js!(BULLET, r"^\s*(?:[\-*+]|\d+[.)])\s+", "gu");

fn strip_markdown(value: &str) -> String {
    let mut value = value.to_owned();
    for (pattern, replacement) in [
        (&MD_IMAGE, " "),
        (&MD_LINK, "$1"),
        (&MD_CODE, "$1"),
        (&DOUBLE_QUOTES, "\""),
        (&SINGLE_QUOTES, "'"),
        (&EMPHASIS, ""),
        (&HEADING, ""),
        (&BULLET, ""),
    ] {
        value = js::replace(pattern, &value, replacement);
    }
    value
}

fn has_file_reference(value: &str) -> bool {
    js::test(&FILE_REFERENCE, value)
}

js!(SEPARATORS, r"[\s:;,.!?()\[\]{}\-]+", "gu");

fn is_only_file_reference(value: &str) -> bool {
    let rest = js::replace(&FILE_REFERENCE, value, "");
    js::replace(&SEPARATORS, &rest, "").is_empty()
}

js!(NOT_WORD_OR_SPACE, r"[^\p{L}\p{N}\s]", "gu");
js!(SPACES, r"\s+", "gu");

/// Lower-cased words separated by single spaces.
fn plain_words(value: &str) -> String {
    let value = js::replace(&NOT_WORD_OR_SPACE, &text::to_lower_case(value), " ");
    text::trim(&js::replace(&SPACES, &value, " ")).to_owned()
}

js!(
    GREETING,
    r"^(?:hi|hello|hey|hiya|greetings|yo|good\s+(?:morning|afternoon|evening))(?:\s+(?:there|nerve|everyone|team|all))?$",
    "u"
);

fn is_greeting(value: &str) -> bool {
    js::test(&GREETING, &plain_words(value))
}

js!(HAS_MD_IMAGE, r"!\[[^\]]*\]\(", "u");

fn fallback_title(value: &str) -> &'static str {
    if is_greeting(value) {
        "General Chat"
    } else if js::test(&HAS_MD_IMAGE, value) {
        IMAGE_TITLE
    } else if js::test(&URLS, value) {
        "Link Review"
    } else if has_image(value) {
        IMAGE_TITLE
    } else if has_file_reference(value) {
        "File Review"
    } else {
        DEFAULT_TITLE
    }
}

js!(LETTER_OR_NUMBER, r"[\p{L}\p{N}]", "gu");
js!(WORD, r"[\p{L}\p{N}]+", "gu");
js!(PLACEHOLDER, r"\uE000(\d+)\uE001", "gu");

fn readable_count(value: &str) -> usize {
    LETTER_OR_NUMBER.find_iter(value).count()
}

fn word_count(value: &str) -> usize {
    WORD.find_iter(value).count()
}

js!(
    NOISE_START,
    r"^(?:>|\$|>>>|\.\.\.|at\s+|\+{3}|-{3}|@@|\[[\w:\-]+\]|exit code:|exit\s+(?:\d|unknown)|status:)",
    "iu"
);
js!(LOG_LINE, r"^(?:error|warn|info|debug)\s*\[[^\]]+\]", "iu");
js!(
    TIMED_LOG,
    r"^\d{4}-\d{2}-\d{2}[T\s]\S*\s+(?:error|warn|info|debug)\b",
    "iu"
);
js!(LETTER_NUMBER_SPACE, r"[\p{L}\p{N}\s]", "gu");

fn is_noise_line(line: &str) -> bool {
    let line = text::trim(line);
    if line.is_empty()
        || js::test(&NOISE_START, line)
        || js::test(&LOG_LINE, line)
        || js::test(&TIMED_LOG, line)
    {
        return true;
    }
    let prose = js::replace(&PLACEHOLDER, line, "reference");
    let punctuation = js::replace(&LETTER_NUMBER_SPACE, &prose, "");
    utf16::len(line) >= 8 && utf16::len(&punctuation) as f64 / utf16::len(&prose) as f64 > 0.45
}

js!(LOCATION, r":\d+(?::\d+)?$", "u");

fn basename(reference: &str) -> String {
    js::replace(&LOCATION, reference, "")
        .split(['\\', '/'])
        .rfind(|s| !s.is_empty())
        .unwrap_or(reference)
        .to_owned()
}

js!(DRIVE_PATH, r"\b[A-Za-z]:[\\\/][^\s),;]+", "gu");
js!(
    SLASH_PATH,
    r"(?:~|\.{1,2}|\/)?(?:[\w.\-]+[\\\/])+[\w.\-]+(?::\d+(?::\d+)?)?",
    "gu"
);
js!(QUOTED, r"[`'“”]([^`'“”]{2,80})[`'“”]", "gu");
js!(
    IDENTIFIER,
    r"\b(?:[\p{Ll}\d]+[A-Z][\p{L}\p{N}]*|[A-Z][\p{Ll}\d]+(?:[A-Z][\p{L}\p{N}]*)+|[\p{L}\d]+_[\p{L}\d_]+|[\p{L}\d]+-[\p{L}\d\-]+)\b",
    "gu"
);

fn explicit_entities(value: &str) -> HashSet<String> {
    let mut entities = HashSet::new();
    let mut add = |found: &str| {
        let normalized = text::to_lower_case(&basename(text::trim(found)));
        if readable_count(&normalized) >= 2 {
            entities.insert(normalized);
        }
    };
    js::matches(&QUOTED, value).for_each(|found| add(found.get(1).unwrap_or_default()));
    js::matches(&FILE_REFERENCE, value).for_each(|found| add(found.all()));
    js::matches(&IDENTIFIER, value).for_each(|found| add(found.all()));
    entities
}

js!(
    REQUEST_PREFIX,
    r"^(?:(?:so|also|btw|by\s+the\s+way|ok|okay|currently|now|then)\s*,?\s+|i\s+think\s+|(?:please|kindly)\s+|(?:can|could|would|will|should|shall)\s+(?:you|we)\s+|(?:we|you)\s+should\s+|i\s+want\s+you\s+to\s+|i(?:'d|\s+would)\s+like\s+(?:you\s+)?to\s+|help\s+me\s+(?:to\s+)?|let(?:'s|\s+us)\s+)",
    "iu"
);

fn remove_request_prefix(value: &str) -> &str {
    let mut value = text::trim(value);
    while let Some(found) = REQUEST_PREFIX.find(value) {
        value = text::trim(&value[found.end()..]);
    }
    value
}

js!(OUTOFDATE, r"\boutofdate\b", "giu");
js!(LINE_BREAKS, r"[\r\n\t]+", "gu");
js!(SPACE_BEFORE_PUNCTUATION, r"\s+([,.;:!?])", "gu");

fn normalize_prose(value: &str) -> String {
    let value = js::replace(&URLS, &strip_markdown(value), " ");
    let value = js::replace_with(&DRIVE_PATH, &value, |found| basename(found.all()));
    let value = js::replace_with(&SLASH_PATH, &value, |found| basename(found.all()));
    let value = js::replace(&LEADING_IMAGE_NAME, &value, "");
    let value = js::replace(&OUTOFDATE, &value, "out of date");
    let value = js::replace(&LINE_BREAKS, &value, " ");
    let value = js::replace(&SPACES, &value, " ");
    let value = js::replace(&SPACE_BEFORE_PUNCTUATION, &value, "$1");
    remove_request_prefix(&value).to_owned()
}

js!(SENTENCE_BREAK, r"(?<=[.!?])\s+", "gu");
js!(FINAL_PUNCTUATION, r"[.!?]+$", "gu");
js!(
    HOW,
    r"^how\s+(?:do|can|should|would)\s+(?:i|we|you)\s+(.+)$",
    "iu"
);
js!(QUESTION, r"^(?:why|how|what|when|where|who)\b", "iu");
js!(
    OUTDATED,
    r"^the\s+(.+?)\s+(is|are)\s+(?:out\s+of\s+date|outdated)$",
    "iu"
);
js!(
    BROKEN,
    r"^(.+?)\s+(?:is|are|keeps?\s+)?(?:broken|failing|fails|crashing|crashes)$",
    "iu"
);
js!(TRAILING_VERB, r"\s+(?:is|are|keeps?)$", "iu");

/// A few English phrasings that read better as a task.
fn transform(value: &str) -> String {
    let trimmed = js::replace(&FINAL_PUNCTUATION, value, "");
    let trimmed = text::trim(&trimmed);
    if let Some(how) = js::matches(&HOW, trimmed).next().and_then(|f| f.get(1))
        && js::test(&ANY_ACTION, how)
    {
        return how.to_owned();
    }
    if !js::test(&QUESTION, trimmed) && !js::test(&LEADING_ACTION, trimmed) {
        if let Some(found) = js::matches(&OUTDATED, trimmed).next()
            && let (Some(subject), Some(verb)) = (found.get(1), found.get(2))
        {
            return format!("{subject} {verb} out of date");
        }
        if let Some(subject) = js::matches(&BROKEN, trimmed).next().and_then(|f| f.get(1)) {
            let subject = js::replace(&TRAILING_VERB, subject, "");
            let subject = text::trim(&subject);
            if !subject.is_empty()
                && (readable_count(subject) >= 2 || js::test(&PLACEHOLDER, subject))
            {
                return format!("Fix {subject}");
            }
        }
    }
    value.to_owned()
}

js!(
    EMPTY_TOPIC,
    r"^(?:request|context|question|task|issue|problem|help|thoughts|what do you think|wdyt)$",
    "u"
);
js!(DOGFOOD, r"^use agent browser\b.*\bdogfood skills\b", "u");
js!(
    BARE_VERB,
    r"^(?:(?:please|can you|could you|would you)\s+)?(?:see|look|look at|check|review|open|inspect|read|fix|update|edit|change|help)$",
    "u"
);

fn is_low_information(value: &str) -> bool {
    let normalized = plain_words(value);
    readable_count(&normalized) < 3
        || js::test(&EMPTY_TOPIC, &normalized)
        || js::test(&DOGFOOD, &normalized)
        || js::test(&BARE_VERB, &normalized)
        || js::test(&BARE_PRONOUN, &normalized)
}

struct Candidate {
    text: String,
    source_index: usize,
    explicit_entity: bool,
    /// Starts with a sequencing word or is a generic process instruction.
    process: bool,
}

js!(CLAUSES, r"[,;:]\s+", "u");
js!(COLON, r":\s", "u");
js!(AND, r"\s+and\s+", "u");
js!(THERE, r"\s+(?:there|here)$", "iu");
js!(NEWLINES, r"\r?\n+", "u");

fn candidates(value: &str, entities: &HashSet<String>) -> Vec<Candidate> {
    let mut result = Vec::new();
    let mut source_index = 0;
    for line in js::split(&NEWLINES, &strip_code_blocks(value)) {
        let raw = text::trim(line);
        if is_noise_line(raw) || (has_file_reference(raw) && is_only_file_reference(raw)) {
            continue;
        }
        let normalized = normalize_prose(raw);
        let sentences = js::split(&SENTENCE_BREAK, &normalized);
        for fragment in sentences
            .into_iter()
            .map(text::trim)
            .filter(|s| !s.is_empty())
        {
            let process = js::test(&SEQUENCING, fragment) || js::test(&PROCESS, fragment);
            let mut variants = vec![remove_request_prefix(fragment).to_owned()];
            for clause in js::split(&CLAUSES, fragment).into_iter().skip(1) {
                let clause = normalize_prose(clause);
                if js::test(&LEADING_ACTION, &clause) {
                    variants.push(clause);
                }
            }
            // The main task usually precedes a colon and may join two actions with "and".
            let before = js::split(&COLON, fragment)[0];
            if before != fragment {
                variants.push(before.to_owned());
            }
            let main = if before.is_empty() { fragment } else { before };
            if word_count(main) > MAX_WORDS {
                for clause in js::split(&AND, main).into_iter().skip(1) {
                    if js::test(&LEADING_ACTION, clause) {
                        variants.push(js::replace(&THERE, clause, ""));
                    }
                }
            }
            for variant in variants {
                let transformed = transform(&variant);
                let marked = js::test(&PLACEHOLDER, &transformed);
                if marked || !is_low_information(&transformed) {
                    let lower = text::to_lower_case(&transformed);
                    result.push(Candidate {
                        explicit_entity: marked || entities.iter().any(|e| lower.contains(e)),
                        text: transformed,
                        source_index,
                        process,
                    });
                }
            }
            source_index += 1;
        }
    }
    result
}

js!(
    TROUBLE,
    r"\b(?:bug|broken|crash|error|fail|failing|issue|out of date|outdated|problem)\b",
    "iu"
);
js!(
    FILLER,
    r"^(?:because|for context|here is|this is|i think|we need)\b",
    "iu"
);

fn score(candidate: &Candidate) -> f64 {
    let value = candidate.text.as_str();
    let words = word_count(&js::replace(&PLACEHOLDER, value, "reference"));
    if words == 0 {
        return f64::NEG_INFINITY;
    }
    let mut score = words.min(12) as f64 * 2.0;
    // Prefer compact titles of about four to nine words.
    if words > MAX_WORDS {
        score -= (words - MAX_WORDS) as f64 * 3.0;
    }
    if candidate.process {
        score -= 40.0;
    }
    if candidate.source_index == 0 {
        score += 20.0;
    }
    let leading = js::test(&LEADING_ACTION, value);
    if leading {
        score += 36.0;
    } else if js::test(&ANY_ACTION, value) {
        score += 14.0;
    }
    if js::test(&QUESTION, value) {
        score += 12.0;
    }
    if candidate.explicit_entity {
        score += 12.0;
    }
    if js::test(&TROUBLE, value) {
        score += 8.0;
    }
    if js::test(&FILLER, value) {
        score -= 16.0;
    }
    if words <= 2 && !leading && !candidate.explicit_entity {
        score -= 12.0;
    }
    score - candidate.source_index as f64 * 1.5
}

js!(FIRST_WORD, r"^[\p{L}\p{N}_\-]+", "u");
js!(FIRST_LOWER, r"^\p{Ll}", "u");

fn capitalize(value: &str) -> String {
    let first = FIRST_WORD.find(value).map_or("", |m| &value[m.range()]);
    if first
        .chars()
        .skip(1)
        .any(|c| c.is_ascii_uppercase() || c == '_')
    {
        return value.to_owned();
    }
    js::replace_with(&FIRST_LOWER, value, |found| {
        text::to_upper_case(found.all())
    })
}

fn length(value: &str) -> usize {
    utf16::code_point_len(value)
}

/// At most `limit` code points, cut between graphemes.
fn grapheme_cut(value: &str, limit: usize) -> &str {
    let mut end = 0;
    let mut used = 0;
    for segment in value.graphemes(true) {
        used += length(segment);
        if used > limit {
            break;
        }
        end += segment.len();
    }
    text::trim_end(&value[..end])
}

js!(ARE, r"^are\b", "iu");
js!(QUESTION_MARK, r"\?$", "u");
js!(LEADING_PUNCTUATION, r"^[\s:;,.!?\-–—]+", "u");
js!(TRAILING_PUNCTUATION, r"[\s:;,.!。！？\-–—]+$", "u");
js!(REPEATED, r"\b([\p{L}\p{N}_\-]+)(?:\s+\1\b)+", "giu");
js!(
    LABELLED,
    r"(?:\s+and\s+|,\s*|(^|\s)([\p{L}\p{N}_\-]+)\s+)?\uE000(\d+)\uE001",
    "gu"
);
js!(JOINED, r"^(?:\s+and\s+|,)", "u");
js!(ISSUE_OR_COMMIT, r"^(issue|commit)\b", "u");

fn number(digits: Option<&str>) -> usize {
    digits.and_then(|d| d.parse().ok()).unwrap_or(usize::MAX)
}

fn final_clean(title: &str, references: &mut Vec<Reference>) -> String {
    let title = if js::test(&ARE, title) {
        title.to_owned()
    } else {
        js::replace(&QUESTION_MARK, title, "")
    };
    let cleaned = js::replace(&LEADING_PUNCTUATION, &title, "");
    let cleaned = js::replace(&TRAILING_PUNCTUATION, &cleaned, "");
    let cleaned = js::replace(&REPEATED, &cleaned, "$1");
    let cleaned = js::replace(&SPACES, &cleaned, " ");
    let cleaned = text::trim(&cleaned);
    if cleaned.is_empty() {
        return String::new();
    }
    // Reference labels are deduplicated at prose boundaries, never inside identifiers.
    let mut seen = HashSet::new();
    let mut cleaned = js::replace_with(&LABELLED, cleaned, |found| {
        let index = number(found.get(3));
        let Some(reference) = references.get(index) else {
            return found.all().to_owned();
        };
        if !seen.insert(reference.identity.clone()) && js::test(&JOINED, found.all()) {
            return String::new();
        }
        let kind = reference.display.split(char::is_whitespace).next();
        let repeats = found.get(2).is_some_and(|word| {
            kind.is_some_and(|kind| text::to_lower_case(word) == text::to_lower_case(kind))
        });
        if repeats {
            format!("{}{}", found.get(1).unwrap_or_default(), placeholder(index))
        } else {
            found.all().to_owned()
        }
    });
    let identities: Vec<(usize, String)> = js::matches(&PLACEHOLDER, &cleaned)
        .filter_map(|found| {
            let reference = references.get(number(found.get(1)))?;
            Some((found.range.end, reference.identity.clone()))
        })
        .collect();
    let distinct: HashSet<&str> = identities.iter().map(|i| i.1.as_str()).collect();
    if distinct.len() > 3 {
        let mut kept = HashSet::new();
        for (end, identity) in &identities {
            kept.insert(identity.as_str());
            if kept.len() == 2 {
                references.push(Reference::new(
                    format!("and {} more", distinct.len() - 2),
                    "summary",
                ));
                cleaned = format!("{} {}", &cleaned[..*end], placeholder(references.len() - 1));
                break;
            }
        }
    }
    let render = |value: &str| {
        js::replace_with(&PLACEHOLDER, value, |found| {
            references
                .get(number(found.get(1)))
                .map_or_else(String::new, |r| r.display.clone())
        })
    };
    let labels: Vec<&str> = js::matches(&PLACEHOLDER, &cleaned)
        .filter_map(|found| references.get(number(found.get(1)))?.label.as_deref())
        .collect();
    // Drop the trailing description before truncating the relationship or identity.
    if length(&render(&cleaned)) > MAX_TITLE
        && let Some(end) = PLACEHOLDER.find_iter(&cleaned).last().map(|m| m.end())
    {
        cleaned.truncate(end);
    }
    // Every identifier keeps its space; only prose is cut.
    let mut pieces: Vec<(bool, &str)> = Vec::new();
    let mut end = 0;
    for found in PLACEHOLDER.find_iter(&cleaned) {
        pieces.push((false, &cleaned[end..found.start()]));
        pieces.push((true, &cleaned[found.range()]));
        end = found.end();
    }
    pieces.push((false, &cleaned[end..]));
    let reference_size: usize = pieces
        .iter()
        .filter(|p| p.0)
        .map(|p| length(&render(p.1)))
        .sum();
    let mut budget = MAX_TITLE.saturating_sub(reference_size);
    let mut result = String::new();
    for (is_reference, piece) in pieces {
        let display = render(piece);
        if is_reference {
            // A very long identifier cannot be shortened without changing its identity.
            if length(&result) + length(&display) <= MAX_TITLE {
                result += &display;
            }
        } else if length(&display) <= budget {
            budget -= length(&display);
            result += &display;
        } else if budget > 0 {
            let cut = grapheme_cut(&display, budget);
            let shortened = match cut.rfind(' ') {
                Some(at) if utf16::unit_offset(cut, at) * 2 > budget => &cut[..at],
                _ => cut,
            };
            let spacer = if display.ends_with(text::is_whitespace) && !shortened.is_empty() {
                " "
            } else {
                ""
            };
            result += grapheme_cut(shortened, budget.saturating_sub(spacer.len()));
            result += spacer;
            budget = 0;
        }
    }
    if !labels.is_empty() {
        let description = format!(": {}", labels.join("; "));
        if length(&result) + length(&description) <= SOFT_TITLE {
            result += &description;
        }
    }
    let result = js::replace(&TRAILING_PUNCTUATION, &result, "");
    let result = text::trim(&result);
    // Locators and path identifiers keep their case; resource labels capitalize at the start.
    if cleaned.starts_with('\u{E000}') {
        js::replace_with(&ISSUE_OR_COMMIT, result, |found| capitalize(found.all()))
    } else {
        capitalize(result)
    }
}

pub(crate) fn derive_title(value: &str) -> String {
    // Caps every later scan, also of unclosed code fences.
    let value = utf16::truncate(value, MAX_INPUT).replace(['\u{E000}', '\u{E001}', '\u{E002}'], "");
    let value = cap_tokens(&value, MAX_TOKEN);
    if is_greeting(&value) {
        return "General Chat".into();
    }
    let (protected, mut references) = protect_references(&value);
    let prose = js::replace(&PLACEHOLDER, &protected, "");
    if !js::test(&LETTER_OR_NUMBER, &prose)
        && (has_image(&value) || js::test(&HAS_MD_IMAGE, &value))
    {
        return IMAGE_TITLE.into();
    }
    let entities = explicit_entities(&protected);
    let image = references
        .iter()
        .position(|r| r.identity == "image")
        .map(placeholder);
    let mut best: Option<Candidate> = None;
    let mut best_score = f64::NEG_INFINITY;
    for candidate in candidates(&protected, &entities) {
        if image.as_deref() == Some(text::trim(&candidate.text)) {
            continue;
        }
        let score = score(&candidate);
        if score > best_score {
            best_score = score;
            best = Some(candidate);
        }
    }
    let title = best
        .map(|best| match &image {
            Some(image) if !best.text.contains(image.as_str()) => {
                format!("{} {image}", best.text)
            }
            _ => best.text,
        })
        .filter(|best| !best.is_empty())
        .map(|best| final_clean(&best, &mut references))
        .filter(|title| !title.is_empty());
    title.unwrap_or_else(|| fallback_title(&value).to_owned())
}
