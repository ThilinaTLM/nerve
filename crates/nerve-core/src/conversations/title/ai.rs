//! What a model is asked for a title, and which answers are accepted.

use super::images::replace_images;
use super::js::{self, js};
use nerve_compat::{text, utf16};

js!(PRIVATE_USE, r"[\uE000-\uF8FF]", "gu");
js!(
    TAGGED,
    r"<(?:attachments?|command|system-reminder)\b[^>]*>[\s\S]*?<\/(?:attachments?|command|system-reminder)>",
    "giu"
);
js!(COMMANDS, r"@(?:skill|command):\S+", "giu");
js!(
    PRIVATE_KEY,
    r"-----BEGIN [^\-]*PRIVATE KEY-----[\s\S]*?(?:-----END [^\-]*PRIVATE KEY-----|$)",
    "gu"
);
js!(BEARER, r"\b(?:Bearer|Basic)\s+[\w.+\/=\-]+", "giu");
js!(JWT, r"\beyJ[\w\-]+\.[\w\-]+\.[\w\-]+\b", "gu");
js!(
    KEYS,
    r"\b(?:sk-[\w\-]{12,}|gh[pousr]_[\w]{16,}|github_pat_[\w]+|AKIA[A-Z0-9]{16})\b",
    "gu"
);
js!(
    ASSIGNED,
    r#"\b((?:[\w\-]*[_\-])?(?:password|passwd|token|api[_\-]?key|access[_\-]?key|secret)|authorization)\s*[:=]\s*["']?[^\s"',;]+"#,
    "giu"
);
js!(
    URL_CREDENTIALS,
    r"([a-z][a-z\d+.\-]*:\/\/)[^\s\/@]+:[^\s\/@]+@",
    "giu"
);
js!(SPACES, r"\s+", "gu");
js!(FENCED, r"(`{3,}|~{3,})[^\n]*\n[\s\S]*?(?:\1|$)", "gu");

/// The prompt without code, injected context and secrets, bounded for a small model.
pub(crate) fn prepare_input(source: &str) -> String {
    // Long enough to keep every real secret whole for the redaction below.
    let value = js::replace(&PRIVATE_USE, &super::cap_tokens(source, 8_000), "");
    let mut value = replace_images(&value, "[image]");
    for (pattern, replacement) in [
        (&FENCED, " "),
        (&TAGGED, " "),
        (&COMMANDS, " "),
        (&PRIVATE_KEY, "[secret]"),
        (&BEARER, "[secret]"),
        (&JWT, "[secret]"),
        (&KEYS, "[secret]"),
        (&ASSIGNED, "$1=[secret]"),
        (&URL_CREDENTIALS, "$1[secret]@"),
        (&SPACES, " "),
    ] {
        value = js::replace(pattern, &value, replacement);
    }
    let value = text::trim(&value);
    if utf16::len(value) > 2400 {
        format!(
            "{} … {}",
            utf16::slice(value, 0, Some(1590)),
            utf16::slice(value, -807, None)
        )
    } else {
        value.to_owned()
    }
}

js!(MARKERS, r"\[(?:image|secret)\]", "gu");
js!(NOT_WORD, r"[^\p{L}\p{N}]", "gu");
js!(
    SMALL_TALK,
    r"^(?:(?:hi|hello|hey|hiya|greetings|yo|good\s+(?:morning|afternoon|evening))(?:\s+(?:there|nerve|everyone|team|all))?|thanks|thank you)$",
    "iu"
);

pub(crate) fn has_meaningful_input(value: &str) -> bool {
    let words = js::replace(&MARKERS, value, "");
    let words = js::replace(&NOT_WORD, &words, " ");
    let words = text::trim(&words);
    utf16::len(words) >= 4 && !js::test(&SMALL_TALK, words)
}

/// Writing systems a title may only use when the prompt does. Japanese mixes the CJK
/// scripts freely, so they are one group.
static SCRIPTS: std::sync::LazyLock<Vec<nerve_compat::regex::Regex>> =
    std::sync::LazyLock::new(|| {
        [
            r"\p{Script=Latin}",
            r"\p{Script=Cyrillic}",
            r"\p{Script=Greek}",
            r"[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}]",
            r"\p{Script=Arabic}",
            r"\p{Script=Hebrew}",
            r"\p{Script=Devanagari}",
            r"\p{Script=Thai}",
            r"\p{Script=Bengali}",
            r"\p{Script=Tamil}",
            r"\p{Script=Sinhala}",
            r"\p{Script=Georgian}",
            r"\p{Script=Armenian}",
        ]
        .iter()
        .map(|pattern| js::compile(pattern, "u"))
        .collect()
    });

js!(QUOTES, r#"^["'“‘]|["'”’]$"#, "gu");
js!(NONE, r"^NONE[.!]?$", "iu");
js!(CONTROL, r"[\r\n\p{Cc}\p{Co}\p{Zl}\p{Zp}]", "u");
js!(
    REFUSAL,
    r"^(?:I (?:cannot|can't|am unable)|Sorry|I['’]m (?:sorry|unable)|As an AI|Here(?:'s| is)|Sure\b|(?:The|A) (?:suggested |suitable |short )?title\b|Title\s*[:：])",
    "iu"
);
js!(
    IDENTIFIERS,
    r"\b[\w.\-]+\/[\w.\-]+(?:#\d+)?|#\d+|\b(?:PR|issue)\s+\d+",
    "giu"
);

pub(crate) fn validate_title(output: &str, source: &str) -> Option<String> {
    let title = js::replace(&QUOTES, text::trim(output), "");
    let title = text::trim(&title);
    if title.is_empty()
        || js::test(&NONE, title)
        || js::test(&CONTROL, title)
        || utf16::code_point_len(title) > 80
        || js::test(&REFUSAL, title)
    {
        return None;
    }
    if SCRIPTS
        .iter()
        .any(|script| js::test(script, title) && !js::test(script, source))
    {
        return None;
    }
    let source = text::to_lower_case(source);
    js::matches(&IDENTIFIERS, title)
        .all(|id| source.contains(&text::to_lower_case(id.all())))
        .then(|| title.to_owned())
}
