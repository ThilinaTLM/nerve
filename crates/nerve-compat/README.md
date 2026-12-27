# nerve-compat

JavaScript behaviour for the Rust backend. The table of helpers is in [src/lib.rs](src/lib.rs).

```sh
node crates/nerve-compat/tests/golden/generate.mjs      # Node 24, Linux
cargo test -p nerve-compat --features bounded-regex
```

## Decisions

- `localeCompare` uses the root collation (`icu_collator`), Node's order for `en-US`. A server started with another locale sorted differently; that is not reproduced.
- Two regular expression engines: `regress` (pure Rust, also in WebAssembly) cannot be interrupted, so patterns from users, models and files use QuickJS behind the feature `bounded-regex`, which calls its interrupt handler while backtracking.
- `Date.parse` reads the ECMAScript format and HTTP dates. For other text V8 guesses; here it is `None`.
- `node_fs_error` names the codes listed in `fs_error.rs`; Windows maps by `ErrorKind`, which is not tested against Node.

## Known differences

- Half surrogate pairs become U+FFFD.
- `json::parse` rejects nesting deeper than 127 and numbers beyond the double range.
- Syntax error texts of regular expressions are QuickJS's.
- `regex::Regex` accepts some patterns that JavaScript rejects, and reads `\u{…}` as a code point without the flag `u`.
