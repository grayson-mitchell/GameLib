//! The JavaScript semantics the gogdl parsers copy (the same set legendary's parsers copy, kept here because the one-way
//! rule bars a `gamelib-legendary` dependency): `parseFloat`, `Number(text)`, `Math.round`, number to
//! text, the whitespace and line-terminator sets. The TypeScript used these on the text gogdl prints, so
//! a Rust `str::parse` (which accepts `inf`, `nan` and `1_0`-free forms JS reads differently) would answer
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

/// `parseFloat(text)`: the longest decimal (or `Infinity`) prefix after leading white space, NaN when there is
/// none.
pub fn parse_float(text: &str) -> f64 {
    let text = text.trim_start_matches(is_js_whitespace);
    let (negative, rest) = split_sign(text);
    if rest.starts_with("Infinity") {
        return signed(negative, f64::INFINITY);
    }
    match decimal_prefix_len(rest) {
        0 => f64::NAN,
        n => signed(negative, rest[..n].parse::<f64>().unwrap_or(f64::NAN)),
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

/// `Math.round`: halves go up, the sign of a zero result follows the input, NaN and infinities pass through.
pub fn round(x: f64) -> f64 {
    if !x.is_finite() || x == 0.0 {
        return x;
    }
    let floor = x.floor();
    let rounded = if x - floor >= 0.5 { floor + 1.0 } else { floor };
    if rounded == 0.0 && x < 0.0 {
        -0.0
    } else {
        rounded
    }
}

/// `${x}` for a number: NaN, Infinity and -Infinity by name, otherwise the shortest round-trip text the store
/// crate prints for JSON (`-0` is `0`, `1e21` is `1e+21`).
pub fn number_text(x: f64) -> String {
    if x.is_nan() {
        "NaN".to_string()
    } else if x == f64::INFINITY {
        "Infinity".to_string()
    } else if x == f64::NEG_INFINITY {
        "-Infinity".to_string()
    } else {
        gamelib_store::json::js_number_text(x)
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
    fn parse_float_reads_the_longest_prefix() {
        assert_eq!(parse_float("9.95MB"), 9.95);
        assert_eq!(parse_float("  -3.5e2x"), -350.0);
        assert_eq!(parse_float("5."), 5.0);
        assert_eq!(parse_float(".5"), 0.5);
        assert_eq!(parse_float("1e"), 1.0);
        assert_eq!(parse_float("Infinityx"), f64::INFINITY);
        assert!(parse_float(".").is_nan());
        assert!(parse_float("abc").is_nan());
        assert!(parse_float("").is_nan());
        assert!(parse_float("inf").is_nan());
        assert!(parse_float("nan").is_nan());
        assert_eq!(parse_float("1.2.3"), 1.2);
    }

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
    fn round_matches_math_round() {
        assert_eq!(round(2.5), 3.0);
        assert_eq!(round(-2.5), -2.0);
        assert_eq!(round(0.49999999999999994), 0.0);
        assert!(round(-0.2).is_sign_negative());
        assert!(round(f64::NAN).is_nan());
        assert_eq!(round(f64::INFINITY), f64::INFINITY);
    }

    #[test]
    fn number_text_is_js_text() {
        assert_eq!(number_text(7.18), "7.18");
        assert_eq!(number_text(2.0), "2");
        assert_eq!(number_text(-0.0), "0");
        assert_eq!(number_text(f64::INFINITY), "Infinity");
        assert_eq!(number_text(f64::NAN), "NaN");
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
        assert_eq!(to_number("0B11"), 3.0);
        assert_eq!(to_number("0o17"), 15.0);
        assert_eq!(to_number("0XfF"), 255.0);
        assert_eq!(to_number("+Infinity"), f64::INFINITY);
        assert_eq!(to_number("\u{A0}12.5\u{3000}"), 12.5);
        assert_eq!(to_number("\u{FEFF} 7 \n"), 7.0);
        assert_eq!(to_number(".5"), 0.5);
        assert_eq!(to_number("5."), 5.0);
        assert_eq!(to_number("+.5e1"), 5.0);
        assert!(to_number("0x").is_nan());
        assert!(to_number("0b2").is_nan());
        assert!(to_number("0o8").is_nan());
        assert!(to_number("-0b1").is_nan());
        assert!(to_number("infinity").is_nan());
        assert!(to_number("1 2").is_nan());
        assert!(to_number("1,5").is_nan());
        assert!(to_number("1e1000").is_infinite());
        assert!(
            to_number("\u{200B}1").is_nan(),
            "a zero-width space is not JS white space"
        );
    }
}
