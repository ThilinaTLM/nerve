//! JavaScript casing for the engine. ASCII text needs nothing extra; other text gets
//! its `toLowerCase` form and, where casing changes lengths, the offset spans that
//! map highlights back to the original.

use nerve_compat::{text, utf16};

use super::document::{Alignment, Field, FieldKey, PathInput};
use super::{Candidate, Query, Term, Text};

fn units(value: &str) -> Text {
    value.encode_utf16().collect::<Vec<u16>>().into()
}

/// The lower-cased text padded so that each character keeps a whole number of
/// units, plus `[original, lower, original width, lower width]` for every character
/// whose length changed. `None` when nothing changed length.
fn case_alignment(value: &str, lower: &str) -> Option<(Vec<u16>, Vec<[u32; 4]>)> {
    if utf16::len(value) == utf16::len(lower) {
        return None;
    }
    let mut aligned = Vec::new();
    let mut spans = Vec::new();
    let (mut original, mut normalized) = (0_u32, 0_u32);
    for character in value.chars() {
        let mut buffer = [0_u16; 2];
        let source = character.encode_utf16(&mut buffer);
        let width = text::to_lower_case(&character.to_string())
            .encode_utf16()
            .count();
        let length = source.len();
        if length == width {
            aligned.extend_from_slice(source);
        } else {
            let last = source.last().copied().unwrap_or_default();
            aligned.extend((0..width).map(|i| source.get(i).copied().unwrap_or(last)));
            spans.push([original, normalized, length as u32, width as u32]);
        }
        original += length as u32;
        normalized += width as u32;
    }
    Some((aligned, spans))
}

pub(super) fn compact_field(key: &str, value: &str) -> Result<Field, &'static str> {
    let key = FieldKey::parse(key)?;
    let original = units(value);
    let source_length = original.len();
    let lower_string = (!value.is_ascii()).then(|| text::to_lower_case(value));
    let lower = lower_string
        .as_deref()
        .map(units)
        .unwrap_or_else(|| original.ascii_lower());
    let mut alignment = lower_string
        .as_deref()
        .and_then(|lower| case_alignment(value, lower))
        .map(|(aligned, spans)| {
            Box::new(Alignment {
                value: aligned.into(),
                spans,
                cached_path: None,
            })
        });
    if key != FieldKey::Path {
        return Ok(Field::Text {
            key,
            value: original,
            lower,
            alignment,
        });
    }
    let directory = value.ends_with('/');
    let trim = |text: Text| {
        if !directory {
            return text;
        }
        let end = text.iter().rposition(|c| *c != 47).map_or(0, |i| i + 1);
        text.slice(0..end)
    };
    if let Some(alignment) = &mut alignment {
        alignment.value = trim(alignment.value.clone());
    }
    let mut input = PathInput {
        lower: Some(trim(lower)),
        name_lower: None,
        stem_lower: None,
        segments_lower: None,
    };
    // Lower-casing a part alone can differ from the part of the lower-cased path
    // (the Greek final sigma), so those parts are passed separately.
    if let Some(lower) = &lower_string {
        let stem = |name: &str| -> String {
            match name.rfind('.') {
                Some(dot) if !directory => name[..dot].to_string(),
                _ => name.to_string(),
            }
        };
        let segments: Vec<&str> = value.split('/').collect();
        let name = segments.last().copied().unwrap_or_default();
        let lowered: Vec<String> = segments.iter().map(|s| text::to_lower_case(s)).collect();
        if lowered.iter().map(String::as_str).ne(lower.split('/')) {
            input.segments_lower = Some(lowered.iter().map(|s| units(s)).collect());
        }
        let name_lower = text::to_lower_case(name);
        if Some(&name_lower) != lowered.last() {
            input.name_lower = Some(units(&name_lower));
        }
        let stem_lower = text::to_lower_case(&stem(name));
        if stem_lower != stem(&name_lower) {
            input.stem_lower = Some(units(&stem_lower));
        }
    }
    Ok(Field::Path {
        candidate: Candidate::compact(trim(original), directory, input)?,
        alignment,
        source_length,
    })
}

pub(super) fn prepare_query(input: &str) -> Query {
    let value = text::trim(input).replace('\\', "/");
    let lower = text::to_lower_case(&value);
    let aligned = |value: &str, lower: &str| {
        case_alignment(value, lower).map(|(aligned, _)| Text::from(aligned))
    };
    let terms = value
        .trim_end_matches('/')
        .split(|c: char| c == '/' || text::is_whitespace(c))
        .filter(|term| !term.is_empty())
        .map(|term| {
            let lower = text::to_lower_case(term);
            Term {
                aligned: aligned(term, &lower),
                value: units(term),
                lower: units(&lower),
            }
        })
        .collect();
    Query {
        aligned: aligned(&value, &lower),
        path: units(lower.trim_end_matches('/')),
        folder: value.ends_with('/'),
        ordered: value.contains('/'),
        value: units(&value),
        lower: units(&lower),
        terms,
    }
}
