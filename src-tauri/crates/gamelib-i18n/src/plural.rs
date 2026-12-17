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
    // `few` of the Slavic families: i % 10 = 2..4 and i % 100 != 12..14.
    let slavic_few = (2..=4).contains(&mod10) && !(12..=14).contains(&mod100);
    // `many` of the Romance families: i != 0 and i % 1000000 = 0.
    let millions = count != 0 && count % 1_000_000 == 0;
    match primary {
        // one: n = 1.
        "az" | "bg" | "da" | "de" | "el" | "en" | "et" | "eu" | "fi" | "gl" | "hu" | "ka"
        | "ml" | "nb" | "nl" | "sv" | "ta" | "tr" | "uz" => match count {
            1 => "one",
            _ => "other",
        },
        // one: i = 0 or n = 1.
        "fa" => match count {
            0 | 1 => "one",
            _ => "other",
        },
        // one: n = 1; many: i != 0 and i % 1000000 = 0.
        "ca" | "es" | "it" => match count {
            1 => "one",
            _ if millions => "many",
            _ => "other",
        },
        // one: i = 0,1; many: i != 0 and i % 1000000 = 0. `pt` and `pt_BR` share it (pt-PT would not).
        "fr" | "pt" => match count {
            0 | 1 => "one",
            _ if millions => "many",
            _ => "other",
        },
        // one: n = 1; two: n = 2.
        "he" => match count {
            1 => "one",
            2 => "two",
            _ => "other",
        },
        // one: n = 1; two: n = 2; few: n = 3..6; many: n = 7..10.
        "ga" => match count {
            1 => "one",
            2 => "two",
            3..=6 => "few",
            7..=10 => "many",
            _ => "other",
        },
        // zero: n = 0; one: n = 1; two: n = 2; few: n % 100 = 3..10; many: n % 100 = 11..99.
        "ar" => match count {
            0 => "zero",
            1 => "one",
            2 => "two",
            _ => match mod100 {
                3..=10 => "few",
                11..=99 => "many",
                _ => "other",
            },
        },
        // one: n % 10 = 1 and n % 100 != 11,71,91; two: n % 10 = 2 and n % 100 != 12,72,92;
        // few: n % 10 = 3,4,9 and n % 100 != 10..19,70..79,90..99; many: n != 0 and n % 1000000 = 0.
        "br" => match mod10 {
            1 if !matches!(mod100, 11 | 71 | 91) => "one",
            2 if !matches!(mod100, 12 | 72 | 92) => "two",
            3 | 4 | 9 if !matches!(mod100, 10..=19 | 70..=79 | 90..=99) => "few",
            _ if millions => "many",
            _ => "other",
        },
        // one: i = 1; few: i = 2..4 (their `many` is decimals only).
        "cs" | "sk" => match count {
            1 => "one",
            2..=4 => "few",
            _ => "other",
        },
        // one: i = 1; few: i % 10 = 2..4 and i % 100 != 12..14; many: every other integer.
        "pl" => match count {
            1 => "one",
            _ if slavic_few => "few",
            _ => "many",
        },
        // one: i % 10 = 1 and i % 100 != 11; few: i % 10 = 2..4 and i % 100 != 12..14;
        // many: every other integer.
        "be" | "ru" | "uk" => match () {
            _ if mod10 == 1 && mod100 != 11 => "one",
            _ if slavic_few => "few",
            _ => "many",
        },
        // one: i % 10 = 1 and i % 100 != 11; few: i % 10 = 2..4 and i % 100 != 12..14; else other.
        "bs" | "hr" | "sr" => match () {
            _ if mod10 == 1 && mod100 != 11 => "one",
            _ if slavic_few => "few",
            _ => "other",
        },
        // one: n % 10 = 1 and n % 100 != 11..19; few: n % 10 = 2..9 and n % 100 != 11..19
        // (their `many` is decimals only).
        "lt" => match mod10 {
            _ if (11..=19).contains(&mod100) => "other",
            1 => "one",
            2..=9 => "few",
            _ => "other",
        },
        // one: i = 1; few: n = 0 or n % 100 = 1..19 (n != 1).
        "ro" => match count {
            1 => "one",
            0 => "few",
            _ if (1..=19).contains(&mod100) => "few",
            _ => "other",
        },
        // one: i % 100 = 1; two: i % 100 = 2; few: i % 100 = 3..4.
        "sl" => match mod100 {
            1 => "one",
            2 => "two",
            3 | 4 => "few",
            _ => "other",
        },
        // other only: id, ja, ko, th, vi, zh (`zh_Hans`, `zh_Hant`). Also any language not listed.
        _ => "other",
    }
}
