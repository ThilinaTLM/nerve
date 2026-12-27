//! JavaScript string order: `.sort()` and `localeCompare`.

use std::cmp::Ordering;
use std::sync::LazyLock;

use icu_collator::options::{CollatorOptions, Strength};
use icu_collator::preferences::CollationNumericOrdering;
use icu_collator::{Collator, CollatorBorrowed, CollatorPreferences};

/// The order of `.sort()` without a comparator and of `<`: UTF-16 code units. It differs
/// from `str::cmp` between U+E000..U+FFFF and characters outside the basic plane.
pub fn compare_code_units(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// The options of `localeCompare` that the code base uses.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct LocaleOptions {
    /// `{ numeric: true }`: digit runs compare as numbers.
    pub numeric: bool,
    /// `{ sensitivity: "base" }`: case and accents do not count.
    pub base_sensitivity: bool,
}

fn collator(options: LocaleOptions) -> CollatorBorrowed<'static> {
    let mut preferences = CollatorPreferences::default();
    if options.numeric {
        preferences.numeric_ordering = Some(CollationNumericOrdering::True);
    }
    let mut settings = CollatorOptions::default();
    if options.base_sensitivity {
        settings.strength = Some(Strength::Primary);
    }
    // The data is compiled in, so this cannot fail.
    Collator::try_new(preferences, settings).expect("compiled collation data")
}

static COLLATORS: LazyLock<[CollatorBorrowed<'static>; 4]> = LazyLock::new(|| {
    [(false, false), (true, false), (false, true), (true, true)].map(
        |(numeric, base_sensitivity)| {
            collator(LocaleOptions {
                numeric,
                base_sensitivity,
            })
        },
    )
});

/// `a.localeCompare(b)` in Node's `en-US` locale (the Unicode root collation).
pub fn locale_compare(a: &str, b: &str) -> Ordering {
    locale_compare_with(a, b, LocaleOptions::default())
}

/// `a.localeCompare(b, undefined, options)`.
pub fn locale_compare_with(a: &str, b: &str, options: LocaleOptions) -> Ordering {
    let index = usize::from(options.numeric) + 2 * usize::from(options.base_sensitivity);
    COLLATORS[index].compare(a, b)
}
