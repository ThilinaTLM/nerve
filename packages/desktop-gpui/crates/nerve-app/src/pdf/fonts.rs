//! Fonts a PDF does not embed. Latin text uses `hayro`'s bundled standard-14
//! substitutes. CJK text (a CID font with an Adobe-Japan1/GB1/CNS1/Korea1
//! collection and no embedded program) needs a real CJK font, which is
//! looked up in the fonts installed on this machine. These are the client's
//! system fonts, not project files.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use hayro::hayro_interpret::FontResolverFn;
use hayro::hayro_interpret::font::{FallbackFontQuery, FontData, FontQuery};
use hayro::hayro_interpret::hayro_cmap::CidFamily;

/// The resolver for a document. `missing` is set when text needs a font that
/// isn't installed, for the "Some text uses fonts that aren't installed"
/// notice.
pub fn resolver(missing: Arc<AtomicBool>) -> FontResolverFn {
    Arc::new(move |query| match query {
        FontQuery::Standard(font) => Some(font.get_font_data()),
        FontQuery::Fallback(query) => match cjk_family(query) {
            Some(family) => {
                let found = system_cjk_font(family);
                if found.is_none() {
                    missing.store(true, Ordering::Relaxed);
                }
                found
            }
            None => Some(query.pick_standard_font().get_font_data()),
        },
    })
}

fn cjk_family(query: &FallbackFontQuery) -> Option<&CidFamily> {
    let family = &query.character_collection.as_ref()?.family;
    matches!(
        family,
        CidFamily::AdobeJapan1
            | CidFamily::AdobeGB1
            | CidFamily::AdobeCNS1
            | CidFamily::AdobeKorea1
    )
    .then_some(family)
}

/// Family names to try per collection, best first: Noto/Source Han (every
/// OS where installed), then the platform's own.
fn candidates(family: &CidFamily) -> &'static [&'static str] {
    match family {
        CidFamily::AdobeJapan1 => &[
            "Noto Sans CJK JP",
            "Noto Serif CJK JP",
            "Source Han Sans JP",
            "Hiragino Sans",
            "Hiragino Kaku Gothic ProN",
            "Yu Gothic",
            "Meiryo",
            "MS Gothic",
            "IPAexGothic",
            "IPAGothic",
            "TakaoGothic",
            "VL Gothic",
            "Noto Sans JP",
        ],
        CidFamily::AdobeGB1 => &[
            "Noto Sans CJK SC",
            "Noto Serif CJK SC",
            "Source Han Sans SC",
            "PingFang SC",
            "Microsoft YaHei",
            "SimSun",
            "WenQuanYi Micro Hei",
            "Noto Sans SC",
        ],
        CidFamily::AdobeCNS1 => &[
            "Noto Sans CJK TC",
            "Noto Serif CJK TC",
            "Source Han Sans TC",
            "PingFang TC",
            "Microsoft JhengHei",
            "IBM Plex Sans TC",
            "Noto Sans TC",
        ],
        _ => &[
            "Noto Sans CJK KR",
            "Noto Serif CJK KR",
            "Source Han Sans KR",
            "Apple SD Gothic Neo",
            "Malgun Gothic",
            "NanumGothic",
            "Noto Sans KR",
        ],
    }
}

fn database() -> &'static fontdb::Database {
    static DB: OnceLock<fontdb::Database> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        db
    })
}

fn system_cjk_font(family: &CidFamily) -> Option<(FontData, u32)> {
    // Font files are large (a Noto CJK collection is 100 MB), so each is
    // read once and shared by every page and document.
    type Loaded = Option<(FontData, u32)>;
    static FILES: OnceLock<Mutex<HashMap<String, Loaded>>> = OnceLock::new();
    let key = format!("{family:?}");
    let files = FILES.get_or_init(Default::default);
    if let Some(found) = files.lock().ok()?.get(&key) {
        return found.clone();
    }
    let found = find(family);
    files.lock().ok()?.insert(key, found.clone());
    found
}

fn find(family: &CidFamily) -> Option<(FontData, u32)> {
    let db = database();
    for name in candidates(family) {
        let query = fontdb::Query {
            families: &[fontdb::Family::Name(name)],
            ..Default::default()
        };
        if let Some(id) = db.query(&query)
            && let Some(loaded) = db.with_face_data(id, |data, index| {
                let data: FontData = Arc::new(data.to_vec());
                (data, index)
            })
        {
            return Some(loaded);
        }
    }
    None
}
