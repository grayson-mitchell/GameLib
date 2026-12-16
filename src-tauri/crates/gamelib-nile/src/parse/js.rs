//! The JavaScript semantics the nile parsers copy (the same set `gamelib-gog` and `gamelib-legendary` copy, kept here
//! because the one-way rule bars a dependency on either): `Number(text)`, `String.prototype.trim`, the whitespace and
//! line-terminator sets and what `JSON.stringify` makes of a number. The TypeScript used these on the text nile prints,
//! so a Rust `str::parse` (which accepts `inf`, `nan` and `1_0`-free forms JS reads differently) would answer
//! differently on the edge inputs the goldens pin.

/// The code points JS `\s`, `String.prototype.trim` and `Number(text)` treat as white space (the WhiteSpace and
/// LineTerminator productions).
pub fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{B}' | '\u{C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

/// The JS line terminators (`.` excludes them, and `^` and `$` in a multiline pattern sit next to them).
pub fn is_js_line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// `String.prototype.trim`.
pub fn trim(text: &str) -> &str {
    text.trim_matches(is_js_whitespace)
}

/// The byte length of the longest StrDecimalLiteral digits prefix of `rest` (no sign, no `Infinity`): digits
/// with an optional fraction, or a fraction alone, then an optional exponent that has digits. 0 when there is
/// none (`.`, `e5`, empty).
fn decimal_prefix_len(rest: &str) -> usize {
    let bytes = rest.as_bytes();
    let digits = |from: usize| {
        bytes[from..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count()
    };
    let int = digits(0);
    let mut end = int;
    let mut frac = 0;
    if bytes.get(end) == Some(&b'.') {
        frac = digits(end + 1);
        // `5.` is a literal (the dot belongs to it); `.` alone is not.
        if int > 0 || frac > 0 {
            end += 1 + frac;
        }
    }
    if int == 0 && frac == 0 {
        return 0;
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let mut at = end + 1;
        if matches!(bytes.get(at), Some(b'+' | b'-')) {
            at += 1;
        }
        let exp = digits(at);
        if exp > 0 {
            end = at + exp;
        }
    }
    end
}

fn signed(negative: bool, value: f64) -> f64 {
    if negative {
        -value
    } else {
        value
    }
}

fn split_sign(text: &str) -> (bool, &str) {
    match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    }
}

/// `Number(text)` for a string: trimmed, empty is 0, `0x`/`0o`/`0b` integers, `Infinity`, a decimal literal
/// that fills the whole text; anything else is NaN.
pub fn to_number(text: &str) -> f64 {
    let text = trim(text);
    if text.is_empty() {
        return 0.0;
    }
    let radix = match text.get(..2) {
        Some("0x" | "0X") => Some(16),
        Some("0o" | "0O") => Some(8),
        Some("0b" | "0B") => Some(2),
        _ => None,
    };
    if let Some(radix) = radix {
        let digits = &text[2..];
        if digits.is_empty() {
            return f64::NAN;
        }
        let mut value = 0.0_f64;
        for c in digits.chars() {
            match c.to_digit(radix) {
                Some(d) => value = value * f64::from(radix) + f64::from(d),
                None => return f64::NAN,
            }
        }
        return value;
    }
    let (negative, rest) = split_sign(text);
    if rest == "Infinity" {
        return signed(negative, f64::INFINITY);
    }
    match decimal_prefix_len(rest) {
        n if n > 0 && n == rest.len() => signed(negative, rest.parse::<f64>().unwrap_or(f64::NAN)),
        _ => f64::NAN,
    }
}

/// What `JSON.stringify` makes of a number: a non-finite one is `null`, an integer prints without a fraction.
pub fn json_number(x: f64) -> serde_json::Value {
    if !x.is_finite() {
        serde_json::Value::Null
    } else if x.fract() == 0.0 && x.abs() < 9_007_199_254_740_992.0 {
        // `-0` prints as `0`.
        serde_json::Value::from(x as i64)
    } else {
        serde_json::Value::from(x)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_number_requires_the_whole_text() {
        assert_eq!(to_number("9.85"), 9.85);
        assert_eq!(to_number(" 9.85 "), 9.85);
        assert_eq!(to_number(""), 0.0);
        assert_eq!(to_number("0x10"), 16.0);
        assert_eq!(to_number("-Infinity"), f64::NEG_INFINITY);
        assert!(to_number("9.85x").is_nan());
        assert!(to_number("inf").is_nan());
        assert!(to_number("NaN").is_nan());
        assert!(to_number("1_0").is_nan());
        assert!(to_number("1e").is_nan());
        assert!(to_number("-0x10").is_nan());
    }

    #[test]
    fn json_number_prints_integers_without_a_fraction() {
        assert_eq!(json_number(2.0), serde_json::json!(2));
        assert_eq!(json_number(7.18), serde_json::json!(7.18));
        assert_eq!(json_number(f64::INFINITY), serde_json::Value::Null);
    }

    #[test]
    fn to_number_reads_the_prefixed_integers_infinity_and_padding_like_js() {
        assert_eq!(to_number("0b101"), 5.0);
        assert_eq!(to_number("0o17"), 15.0);
        assert_eq!(to_number("0XfF"), 255.0);
        assert_eq!(to_number("+Infinity"), f64::INFINITY);
        assert_eq!(to_number("\u{A0}12.5\u{3000}"), 12.5);
        assert_eq!(to_number("\u{FEFF} 7 \n"), 7.0);
        assert_eq!(to_number(".5"), 0.5);
        assert_eq!(to_number("5."), 5.0);
        assert_eq!(to_number("+.5e1"), 5.0);
        assert!(to_number("0x").is_nan());
        assert!(to_number("infinity").is_nan());
        assert!(to_number("1 2").is_nan());
        assert!(to_number("1e1000").is_infinite());
        assert!(
            to_number("\u{200B}1").is_nan(),
            "a zero-width space is not JS white space"
        );
    }
}
