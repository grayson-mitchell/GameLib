//! Integer CLDR plural categories (cardinal), for the locale directories under `public/locales`.
//!
//! Ported rather than pulled in: every count GameLib renders is a whole number, so only the CLDR
//! operands of an integer apply (`n = i`, `v = 0`, `e = 0`). The oracle is `Intl.PluralRules`, which
//! is what i18next asks; `tests/plural.rs` compares every row of `tests/fixtures/plural.json`.

/// The CLDR cardinal category (`zero`, `one`, `two`, `few`, `many` or `other`) of the integer `count`
/// in `language`, given as a locale directory name (`pt_BR`) or a BCP-47 tag (`pt-BR`). A language
/// without a rule here is `other`.
pub fn plural_category(language: &str, count: u64) -> &'static str {
    let primary = language.split(['_', '-']).next().unwrap_or(language);
    let (mod10, mod100) = (count % 10, count % 100);
    match primary {
        // one: i = 1 and v = 0.
        "en" => match count {
            1 => "one",
            _ => "other",
        },
        // one: i = 1; few: i % 10 = 2..4 and i % 100 != 12..14; many: every other integer.
        "pl" => match () {
            _ if count == 1 => "one",
            _ if (2..=4).contains(&mod10) && !(12..=14).contains(&mod100) => "few",
            _ => "many",
        },
        _ => "other",
    }
}
