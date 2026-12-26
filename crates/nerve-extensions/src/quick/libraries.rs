//! Third-party libraries scripts can use as globals. Each is evaluated inside the
//! sandbox on first access, and only a script that mentions the global gets it at all.

use nerve_compat::json::quote;

const MAMMOTH_WRAPPER: &str = include_str!("../../js/sandbox/mammoth-wrapper.js");
const PPTX_TEXT: &str = include_str!("../../js/sandbox/pptx-text.js");

/// Where the vendored library builds are read from (the xtask build step puts them there).
pub trait LibrarySources: Send + Sync {
    fn source(&self, file: &str) -> Result<String, String>;
}

struct Library {
    global: &'static str,
    file: &'static str,
    /// Other globals the same file defines.
    also: &'static [&'static str],
    /// Sandbox code run right after the file loads.
    after: &'static str,
}

const fn library(global: &'static str, file: &'static str) -> Library {
    Library {
        global,
        file,
        also: &[],
        after: "",
    }
}

const LIBRARIES: [Library; 6] = [
    library("XLSX", "xlsx.full.min.js"),
    library("Papa", "papaparse.min.js"),
    library("docx", "docx.min.js"),
    Library {
        after: MAMMOTH_WRAPPER,
        ..library("mammoth", "mammoth.browser.min.js")
    },
    // The bundle build is the only one that includes JSZip.
    Library {
        also: &["JSZip"],
        ..library("PptxGenJS", "pptxgen.bundle.js")
    },
    library("JSZip", "jszip.min.js"),
];

/// Whether `code` has `name` as a word (`\bname\b`).
fn mentions(code: &str, name: &str) -> bool {
    let word = |b: Option<&u8>| b.is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_');
    let bytes = code.as_bytes();
    code.match_indices(name).any(|(at, _)| {
        !word(at.checked_sub(1).and_then(|i| bytes.get(i))) && !word(bytes.get(at + name.len()))
    })
}

/// A classic script defining lazy getters for the libraries `code` mentions.
pub(super) fn libraries_prelude(
    code: &str,
    sources: &dyn LibrarySources,
) -> Result<String, String> {
    // `pptxText` is a plain helper over `JSZip`, defined eagerly.
    let pptx = mentions(code, "pptxText");
    let mut parts = Vec::new();
    for library in &LIBRARIES {
        if !(mentions(code, library.global) || (pptx && library.global == "JSZip")) {
            continue;
        }
        let name = quote(library.global);
        let owned: Vec<String> = std::iter::once(&library.global)
            .chain(library.also)
            .map(|global| format!("delete globalThis[{}];", quote(global)))
            .collect();
        let source = quote(&sources.source(library.file)?);
        let after = if library.after.is_empty() {
            String::new()
        } else {
            format!(" (0, eval)({});", quote(library.after))
        };
        // Indirect eval runs in the global scope; the getter replaces itself.
        parts.push(format!(
            "Object.defineProperty(globalThis, {name}, {{ configurable: true, get() {{ {} (0, eval)({source});{after} return globalThis[{name}]; }} }});",
            owned.join(" ")
        ));
    }
    if pptx {
        parts.push(PPTX_TEXT.to_string());
    }
    Ok(parts.join("\n"))
}
