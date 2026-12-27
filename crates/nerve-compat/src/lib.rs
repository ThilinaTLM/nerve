//! Helpers that behave exactly like JavaScript (Node 24). The Rust server reads data that
//! the TypeScript server wrote and produces text that clients, models and digests compare,
//! so use these instead of a local or `std` equivalent.
//!
//! Golden tests compare them with Node: `node crates/nerve-compat/tests/golden/generate.mjs`
//! writes the expected values (JSON in `*.golden`, so that formatters leave it alone).
//!
//! | You need, as in JavaScript                  | Use |
//! | ------------------------------------------- | --- |
//! | `s.length`                                  | [`utf16::len`] |
//! | `s.slice(a, b)`                             | [`utf16::slice`] |
//! | cut to N units without breaking a pair      | [`utf16::truncate`] |
//! | UTF-16 offset to and from byte offset       | [`utf16::byte_offset`], [`utf16::unit_offset`] |
//! | Zod `min`/`max`/`length` (code points)      | [`utf16::code_point_len`] |
//! | `.sort()`, `a < b`                          | [`order::compare_code_units`] |
//! | `a.localeCompare(b)`                        | [`order::locale_compare`] |
//! | `localeCompare` with `numeric`, `sensitivity: "base"` | [`order::locale_compare_with`] |
//! | `trim`, `trimStart`, `trimEnd`              | [`text::trim`], [`text::trim_start`], [`text::trim_end`] |
//! | `toLowerCase`, `toUpperCase`                | [`text::to_lower_case`], [`text::to_upper_case`] |
//! | `normalize("NFC")`                          | [`text::nfc`] |
//! | UTF-8 bytes to string, also in chunks       | [`text::decode_utf8`], [`text::Utf8Decoder`] |
//! | `String(n)`                                 | [`number::to_js_string`] |
//! | `n.toFixed(d)`                              | [`number::to_fixed`] |
//! | `Math.round(n)`                             | [`number::math_round`] |
//! | `Number(s)`                                 | [`number::parse_number`] |
//! | `formatByteSize(n)` of `@nervekit/tools`    | [`number::format_byte_size`] |
//! | `JSON.stringify(v)`, `JSON.stringify(v, null, 2)` | [`json::stringify`], [`json::stringify_pretty`] |
//! | `JSON.parse`, also with lone surrogates     | [`json::parse`] |
//! | permission policy `canonicalJson` (`localeCompare` keys) | [`json::canonical_by_locale`] |
//! | admission `canonicalDigest`, MCP and launch catalog (code unit keys) | [`json::canonical_by_code_units`] |
//! | `new Date(ms).toISOString()`                | [`date::to_iso_string`] |
//! | `Date.parse(s)`                             | [`date::parse`] |
//! | `Buffer.from(s, "base64")`, `toString("base64"/"base64url")` | [`base64::decode`], [`base64::encode`], [`base64::encode_url`] |
//! | `encodeURIComponent`, `encodeURI`, `decodeURIComponent` | [`url::encode_uri_component`], [`url::encode_uri`], [`url::decode_uri_component`] |
//! | `new URLSearchParams(..)`                   | [`url::serialize_search_params`], [`url::parse_search_params`] |
//! | `new RegExp(p, f)` for a pattern in our source | [`regex::Regex`] |
//! | `new RegExp(p, f)` for a user, model or file pattern | `regex::BoundedRegex` (feature `bounded-regex`) |
//! | `realpath`                                  | [`path::realpath`], [`path::RealPath`] |
//! | Node's file system error messages           | [`fs_error::node_fs_error`] |
//!
//! A Rust `String` cannot hold half of a surrogate pair. Wherever JavaScript would produce
//! one (slicing, parsing), these helpers produce U+FFFD, which is also what Node writes when
//! it encodes such a string as UTF-8.

pub mod base64;
pub mod date;
pub mod fs_error;
pub mod json;
pub mod number;
pub mod order;
pub mod path;
pub mod regex;
pub mod text;
pub mod url;
pub mod utf16;
