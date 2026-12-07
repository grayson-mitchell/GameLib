//! The named auth log sanitizers (88.2-08, D-02): the gog and nile `authLogSanitizer` functions, which
//! the TS handed to `callRunner` as `logSanitizer` and which run on each chunk written to a log target
//! (never on the stream a caller watches, never on the result window).
//!
//! The TS functions ran `JSON.parse(line)`, assigned `<redacted>` to four top-level keys, and wrote
//! `JSON.stringify(output) + '\n'`. 88.2-03 recorded that in `golden/redaction` (34 vectors), including
//! what was wrong with it: a token under a nested object was left, and an absent key was added (D-20).
//!
//! The Rust redacts each key wherever it appears as an object key, at any depth, through objects and
//! arrays: the value, of any type, is replaced whole by `<redacted>` and the key keeps its place, and a
//! key the line does not hold is not added (quick 261204-l6v, delta
//! `auth-sanitizers-redact-at-any-depth-and-add-no-key` in `golden/redaction/deltas.json`). A parsed
//! object or array is printed as `JSON.stringify` prints it, plus one LF, and a top-level primitive
//! comes back as it came.
//!
//! The whole chunk is parsed first, so a chunk that is one JSON value (a pretty-printed reply included)
//! is answered whole and never split. A chunk that is not one value is answered line by line (quick
//! 261204-nne, delta `auth-sanitizers-line-by-line-when-a-chunk-is-not-one-value`): it is split after
//! each LF, and a line that is one object or array is redacted and printed with one LF (a CR before its
//! LF goes, as JSON whitespace; a last line with no LF gains one). The split is at LF only.
//!
//! Each run of consecutive other lines is answered by key (quick 261205-8rk, delta
//! `auth-sanitizers-hold-a-cut-line-and-redact-by-key-where-no-line-parses`): the value after each quoted
//! token key and a colon is replaced whole by `"<redacted>"`, and every other byte of the run, line ends
//! included, is kept, so a pretty-printed reply after a preamble line still redacts. A string value runs
//! to its closing quote or stops at its line end; an object or array runs to its matching bracket within
//! the run or stops at the run's end; any other value runs to the next comma, closing bracket or
//! whitespace. A key name not followed by a colon is left, and a run with no token key comes back byte for
//! byte. A sanitized call also holds, per pipe, the text after the last LF in a [`SanitizedStream`] until
//! its LF arrives, so a token object cut across reads is answered whole; what is still held is answered
//! when the run's chunk sink is dropped.
//!
//! Accepted residuals, each needing output gogdl and nile never print (one flat `json.dumps` object on
//! stdout): a key and its value on different lines with a read cut between them; a token's object or
//! array value cut by a read in text that does not parse (what follows the cut is answered by its own
//! keys); a single line over [`MAX_HELD`] cut inside a token value; a key spelled with escapes in text
//! that does not parse; and a held line written later than the read that carried it (log timing only).
//!
//! The parse and the stringify are written here rather than taken from `serde_json`, because the output
//! has to be what JavaScript prints: keys in the order the engine keeps them (integer-like keys first,
//! ascending, then insertion order, a repeated key keeping its first place and its last value), numbers
//! as `Number#toString` prints them (`12345678901234567890` is `12345678901234567000`, `1.0` is `1`,
//! `-0` is `0`), and strings as `JSON.stringify` writes them. `serde_json`'s order-preserving feature
//! stays off in every manifest (feature unification would change map order in every crate), so its maps
//! could not keep the parsed order anyway.

use serde::Deserialize;

/// The text a token is replaced with.
const REDACTED: &str = "<redacted>";

/// Deeper than this is not parsed and the line comes back as it is. Rust recurses here (the parse, the
/// redaction walk and the stringify), so this bound is the stack's guard. A token nested past it is not
/// redacted, because the line comes back unparsed; no auth reply nests that deep.
const MAX_DEPTH: usize = 512;

/// A sanitizer a call names. `camelCase` on the wire (`"gogAuth"`, `"nileAuth"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LogSanitizer {
    /// gog's `authLogSanitizer` (`gog/user.ts`).
    GogAuth,
    /// nile's `authLogSanitizer` (`nile/user.ts`).
    NileAuth,
}

impl LogSanitizer {
    /// The keys this sanitizer redacts wherever they appear as an object key.
    pub fn keys(self) -> [&'static str; 4] {
        match self {
            LogSanitizer::GogAuth => ["access_token", "session_id", "refresh_token", "user_id"],
            LogSanitizer::NileAuth => ["url", "code_verifier", "serial", "client_id"],
        }
    }

    /// The text to write for a complete `chunk` (one read, or what a [`SanitizedStream`] answers).
    ///
    /// Whole first: when the chunk is one JSON value it is answered as one value (see `answer_value`), and
    /// it is never split, so a pretty-printed reply still redacts. Otherwise it is answered line by line
    /// (delta `auth-sanitizers-line-by-line-when-a-chunk-is-not-one-value`): split after each LF, each
    /// line keeping its own LF, the answers joined in order. A line that is one object or array is
    /// redacted and printed with one LF (a CR before its LF is JSON whitespace and goes; a last line with
    /// no LF gains one). The split is at LF only.
    ///
    /// Each run of consecutive other lines (text, blank, a primitive, a fragment) is answered by key
    /// (delta `auth-sanitizers-hold-a-cut-line-and-redact-by-key-where-no-line-parses`, see
    /// `redact_by_key`): the value after each quoted token key and a colon is replaced whole, and every
    /// other byte of the run, line ends included, is kept. A run with no token key comes back byte for byte.
    pub fn apply(&self, chunk: &str) -> String {
        if let Some(answer) = self.answer_value(chunk) {
            return answer;
        }
        let mut out = String::with_capacity(chunk.len() + 64);
        let (mut run_from, mut at) = (0, 0);
        for line in chunk.split_inclusive('\n') {
            let next = at + line.len();
            if let Some(value @ (Json::Obj(_) | Json::Arr(_))) = parse(line) {
                out.push_str(&self.redact_by_key(&chunk[run_from..at]));
                out.push_str(&self.print_redacted(value));
                run_from = next;
            }
            at = next;
        }
        out.push_str(&self.redact_by_key(&chunk[run_from..]));
        out
    }

    /// The answer to `text` when it is one JSON value, `None` when it is not (the TS `catch`): every
    /// member named by one of its keys, at any depth, redacted, and the value printed on one line with a
    /// trailing newline.
    ///
    /// A top-level array is walked too (the TS assigned named properties onto it, which `JSON.stringify`
    /// dropped). A top-level value that is not an object or an array (a number, a string, `true`,
    /// `null`) is answered as it came: the TS assigns a property to it, which throws in strict mode (a
    /// module's mode) and is caught.
    fn answer_value(&self, text: &str) -> Option<String> {
        let value = parse(text)?;
        if !matches!(value, Json::Obj(_) | Json::Arr(_)) {
            return Some(text.to_string());
        }
        Some(self.print_redacted(value))
    }

    /// A parsed object or array with every member named by one of the keys, at any depth, redacted,
    /// printed as `JSON.stringify` prints it plus one LF.
    fn print_redacted(&self, mut value: Json) -> String {
        let keys = self.keys().map(utf16);
        redact(&mut value, &keys);
        let mut out = String::new();
        stringify(&value, &mut out);
        out.push('\n');
        out
    }

    /// A run of lines that do not parse, answered by key, left to right (quick 261205-8rk). At each `"`
    /// that opens one of the keys written exactly and closed by `"`, JSON whitespace (space, tab, CR, LF)
    /// is skipped, a `:` is required, and whitespace is skipped again. The value that starts there is
    /// replaced whole by `"<redacted>"`, and the scan resumes after it. A key with no colon after it is
    /// left. Every byte outside a replaced value is copied unchanged.
    ///
    /// The extents: a string runs through its closing quote not escaped by a backslash, or stops before
    /// its line's LF (less a CR right before it), or at the run's end. An object or array runs through its
    /// matching bracket, counting `{[` and `]}` outside strings, across line ends within the run, or stops
    /// at the run's end less its final LF or CR LF. Anything else runs up to the first `,`, `}`, `]`, JSON
    /// whitespace or the run's end, and an empty extent replaces nothing. Iterative and linear in the run.
    fn redact_by_key(&self, run: &str) -> String {
        let bytes = run.as_bytes();
        let keys = self.keys();
        let mut out = String::with_capacity(run.len());
        let (mut copied, mut at) = (0, 0);
        while let Some(offset) = bytes[at..].iter().position(|b| *b == b'"') {
            let quote = at + offset;
            let key_end = keys.iter().find_map(|key| {
                let close = quote + 1 + key.len();
                (bytes.get(quote + 1..close) == Some(key.as_bytes())
                    && bytes.get(close) == Some(&b'"'))
                .then_some(close + 1)
            });
            let Some(key_end) = key_end else {
                at = quote + 1;
                continue;
            };
            let colon = skip_json_space(bytes, key_end);
            if bytes.get(colon) != Some(&b':') {
                at = key_end;
                continue;
            }
            let start = skip_json_space(bytes, colon + 1);
            let end = value_end(bytes, start);
            if end > start {
                // Every bound is an ASCII byte's index or the run's end, so each slice is on a char boundary.
                out.push_str(&run[copied..start]);
                out.push('"');
                out.push_str(REDACTED);
                out.push('"');
                copied = end;
            }
            at = end;
        }
        out.push_str(&run[copied..]);
        out
    }
}

fn skip_json_space(bytes: &[u8], mut at: usize) -> usize {
    while matches!(bytes.get(at), Some(b' ' | b'\t' | b'\r' | b'\n')) {
        at += 1;
    }
    at
}

/// The end (exclusive) of the value that starts at `start` in a run (see `redact_by_key`).
fn value_end(bytes: &[u8], start: usize) -> usize {
    match bytes.get(start) {
        None => start,
        Some(b'"') => string_end(bytes, start),
        Some(b'{' | b'[') => bracket_end(bytes, start),
        Some(_) => bytes[start..]
            .iter()
            .position(|b| matches!(b, b',' | b'}' | b']' | b' ' | b'\t' | b'\r' | b'\n'))
            .map_or(bytes.len(), |n| start + n),
    }
}

/// The end (exclusive) of the string that opens at `open`: through its closing quote, or before its line's
/// LF (less a CR right before it), or at the run's end.
fn string_end(bytes: &[u8], open: usize) -> usize {
    let mut at = open + 1;
    while at < bytes.len() {
        match bytes[at] {
            b'"' => return at + 1,
            b'\n' => return if bytes[at - 1] == b'\r' { at - 1 } else { at },
            // An escape takes the next byte, unless that byte is the LF that ends the line.
            b'\\' if bytes.get(at + 1) != Some(&b'\n') => at += 2,
            _ => at += 1,
        }
    }
    bytes.len()
}

/// The end (exclusive) of the object or array that opens at `open`: through its matching bracket, or the
/// run's end less its final LF or CR LF.
fn bracket_end(bytes: &[u8], open: usize) -> usize {
    let (mut depth, mut at) = (0usize, open);
    while at < bytes.len() {
        match bytes[at] {
            b'"' => {
                at = string_end(bytes, at);
                continue;
            }
            b'{' | b'[' => depth += 1,
            b'}' | b']' => {
                depth -= 1;
                if depth == 0 {
                    return at + 1;
                }
            }
            _ => {}
        }
        at += 1;
    }
    let mut end = bytes.len();
    if end > open + 1 && bytes[end - 1] == b'\n' {
        end -= 1;
        if end > open + 1 && bytes[end - 1] == b'\r' {
            end -= 1;
        }
    }
    end
}

/// The most text one pipe of a sanitized call holds between reads: 16 reads of 64 KiB. Past it, what is
/// held is answered at once, which keeps the memory a pipe can take bounded.
pub const MAX_HELD: usize = 1024 * 1024;

/// One pipe of a sanitized call, read by read (quick 261205-8rk). A line cut by a read is held until its
/// LF arrives, so a token object cut across two reads is answered whole by [`LogSanitizer::apply`].
///
/// Whole first, across reads: when what is held plus the new read is one JSON value, it is answered at
/// once, as one read holding it would be. Otherwise everything through the last LF is answered and the
/// text after it is held; a held text longer than [`MAX_HELD`] is answered at once instead. What is still
/// held at the end of the stream is answered by [`SanitizedStream::finish`].
pub struct SanitizedStream {
    sanitizer: LogSanitizer,
    held: String,
}

impl SanitizedStream {
    pub fn new(sanitizer: LogSanitizer) -> SanitizedStream {
        SanitizedStream {
            sanitizer,
            held: String::new(),
        }
    }

    /// The text to write for one read: empty when the whole read is held.
    pub fn feed(&mut self, chunk: &str) -> String {
        self.held.push_str(chunk);
        if parse(&self.held).is_some() {
            let whole = std::mem::take(&mut self.held);
            return self.sanitizer.apply(&whole);
        }
        // Just after an ASCII LF, at 0, or at the end: always a char boundary.
        let mut cut = self.held.rfind('\n').map_or(0, |at| at + 1);
        if self.held.len() - cut > MAX_HELD {
            cut = self.held.len();
        }
        if cut == 0 {
            return String::new();
        }
        let answered: String = self.held.drain(..cut).collect();
        self.sanitizer.apply(&answered)
    }

    /// The text to write for what is still held at the end of the stream: empty when nothing is.
    pub fn finish(&mut self) -> String {
        if self.held.is_empty() {
            return String::new();
        }
        let held = std::mem::take(&mut self.held);
        self.sanitizer.apply(&held)
    }
}

/// Replaces, in every object at any depth, the value of a member whose key is one of `keys` with
/// `<redacted>`, and does not enter that value; every other member's value and every array item is
/// walked. Nothing is added. The depth is the parse's, which `MAX_DEPTH` bounds.
fn redact(value: &mut Json, keys: &[Vec<u16>]) {
    match value {
        Json::Obj(members) => {
            for (key, member) in members.iter_mut() {
                if keys.contains(key) {
                    *member = Json::Str(utf16(REDACTED));
                } else {
                    redact(member, keys);
                }
            }
        }
        Json::Arr(items) => {
            for item in items.iter_mut() {
                redact(item, keys);
            }
        }
        Json::Null | Json::Bool(_) | Json::Num(_) | Json::Str(_) => {}
    }
}

// ---------------------------------------------------------------------------------------------
// The value model
// ---------------------------------------------------------------------------------------------

/// A parsed JSON value. A string is a sequence of UTF-16 code units, as in JavaScript, so a lone
/// surrogate (`"\ud800"` parses) survives to the output.
#[derive(Debug, Clone, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(Vec<u16>),
    Arr(Vec<Json>),
    Obj(Vec<(Vec<u16>, Json)>),
}

fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// An assignment to an own property: the value of a key that is there changes in place, a key that is
/// not there goes last.
fn set(members: &mut Vec<(Vec<u16>, Json)>, key: Vec<u16>, value: Json) {
    match members.iter_mut().find(|(existing, _)| *existing == key) {
        Some(slot) => slot.1 = value,
        None => members.push((key, value)),
    }
}

/// The value of an array index key (`"0"`, `"17"`; not `"01"`, not `"-1"`, at most 2^32 - 2), which
/// JavaScript lists before every other key, ascending.
fn array_index(key: &[u16]) -> Option<u32> {
    if key.is_empty() || key.len() > 10 || (key.len() > 1 && key[0] == u16::from(b'0')) {
        return None;
    }
    let mut value: u64 = 0;
    for unit in key {
        let digit = unit.checked_sub(u16::from(b'0')).filter(|d| *d <= 9)?;
        value = value * 10 + u64::from(digit);
    }
    u32::try_from(value).ok().filter(|v| *v != u32::MAX)
}

/// An object's own keys in the order `JSON.stringify` visits them.
fn js_key_order(members: Vec<(Vec<u16>, Json)>) -> Vec<(Vec<u16>, Json)> {
    let (mut indexed, others): (Vec<_>, Vec<_>) = members
        .into_iter()
        .partition(|(key, _)| array_index(key).is_some());
    indexed.sort_by_key(|(key, _)| array_index(key));
    indexed.extend(others);
    indexed
}

// ---------------------------------------------------------------------------------------------
// JSON.parse
// ---------------------------------------------------------------------------------------------

struct Parser<'a> {
    chars: &'a [char],
    at: usize,
}

/// `JSON.parse`: one value with only JSON whitespace around it, or `None` where JavaScript throws.
fn parse(text: &str) -> Option<Json> {
    let chars: Vec<char> = text.chars().collect();
    let mut parser = Parser {
        chars: &chars,
        at: 0,
    };
    let value = parser.value(0)?;
    parser.skip_whitespace();
    (parser.at == chars.len()).then_some(value)
}

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn skip_whitespace(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t' | '\n' | '\r')) {
            self.at += 1;
        }
    }

    fn eat(&mut self, expected: char) -> Option<()> {
        (self.peek() == Some(expected)).then(|| self.at += 1)
    }

    fn literal(&mut self, word: &str, value: Json) -> Option<Json> {
        for expected in word.chars() {
            self.eat(expected)?;
        }
        Some(value)
    }

    fn value(&mut self, depth: usize) -> Option<Json> {
        self.skip_whitespace();
        match self.peek()? {
            '{' => self.object(depth),
            '[' => self.array(depth),
            '"' => self.string().map(Json::Str),
            't' => self.literal("true", Json::Bool(true)),
            'f' => self.literal("false", Json::Bool(false)),
            'n' => self.literal("null", Json::Null),
            '-' | '0'..='9' => self.number(),
            _ => None,
        }
    }

    fn object(&mut self, depth: usize) -> Option<Json> {
        if depth >= MAX_DEPTH {
            return None;
        }
        self.eat('{')?;
        let mut members: Vec<(Vec<u16>, Json)> = Vec::new();
        self.skip_whitespace();
        if self.eat('}').is_some() {
            return Some(Json::Obj(members));
        }
        loop {
            self.skip_whitespace();
            let key = self.string()?;
            self.skip_whitespace();
            self.eat(':')?;
            let value = self.value(depth + 1)?;
            // A repeated key keeps its first place and takes its last value.
            set(&mut members, key, value);
            self.skip_whitespace();
            match self.peek()? {
                ',' => self.at += 1,
                '}' => {
                    self.at += 1;
                    return Some(Json::Obj(js_key_order(members)));
                }
                _ => return None,
            }
        }
    }

    fn array(&mut self, depth: usize) -> Option<Json> {
        if depth >= MAX_DEPTH {
            return None;
        }
        self.eat('[')?;
        let mut items = Vec::new();
        self.skip_whitespace();
        if self.eat(']').is_some() {
            return Some(Json::Arr(items));
        }
        loop {
            items.push(self.value(depth + 1)?);
            self.skip_whitespace();
            match self.peek()? {
                ',' => self.at += 1,
                ']' => {
                    self.at += 1;
                    return Some(Json::Arr(items));
                }
                _ => return None,
            }
        }
    }

    fn string(&mut self) -> Option<Vec<u16>> {
        self.eat('"')?;
        let mut out: Vec<u16> = Vec::new();
        loop {
            let c = self.peek()?;
            self.at += 1;
            match c {
                '"' => return Some(out),
                // A raw control character is not allowed inside a JSON string.
                c if (c as u32) < 0x20 => return None,
                '\\' => {
                    let escaped = self.peek()?;
                    self.at += 1;
                    let unit = match escaped {
                        '"' => u16::from(b'"'),
                        '\\' => u16::from(b'\\'),
                        '/' => u16::from(b'/'),
                        'b' => 0x08,
                        'f' => 0x0c,
                        'n' => 0x0a,
                        'r' => 0x0d,
                        't' => 0x09,
                        'u' => {
                            let mut unit: u16 = 0;
                            for _ in 0..4 {
                                let digit = self.peek()?.to_digit(16)?;
                                self.at += 1;
                                unit = unit * 16 + u16::try_from(digit).ok()?;
                            }
                            unit
                        }
                        _ => return None,
                    };
                    out.push(unit);
                }
                other => {
                    let mut buffer = [0u16; 2];
                    out.extend_from_slice(other.encode_utf16(&mut buffer));
                }
            }
        }
    }

    fn digits(&mut self) -> Option<()> {
        let from = self.at;
        while matches!(self.peek(), Some('0'..='9')) {
            self.at += 1;
        }
        (self.at > from).then_some(())
    }

    /// `-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][+-]?[0-9]+)?`, read as the nearest double.
    fn number(&mut self) -> Option<Json> {
        let from = self.at;
        self.eat('-');
        if self.eat('0').is_none() {
            // `[1-9][0-9]*`: a leading zero is its own whole integer part.
            if !matches!(self.peek(), Some('1'..='9')) {
                return None;
            }
            self.digits()?;
        }
        if self.eat('.').is_some() {
            self.digits()?;
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            self.at += 1;
            if matches!(self.peek(), Some('+' | '-')) {
                self.at += 1;
            }
            self.digits()?;
        }
        let text: String = self.chars[from..self.at].iter().collect();
        text.parse::<f64>().ok().map(Json::Num)
    }
}

// ---------------------------------------------------------------------------------------------
// JSON.stringify
// ---------------------------------------------------------------------------------------------

/// `Number#toString` for a finite number: the shortest digits that read back as the same double, laid out
/// as ECMAScript's `Number::toString` does (positional up to 21 digits, exponent form beyond, and below
/// 1e-6).
pub(crate) fn js_number(value: f64) -> String {
    if value == 0.0 {
        // Both zeros print as `0`.
        return "0".to_string();
    }
    let magnitude = format!("{:e}", value.abs());
    let (mantissa, exponent) = magnitude.split_once('e').unwrap_or((&magnitude, "0"));
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let exponent: i32 = exponent.parse().unwrap_or(0);
    // `k` digits, and the decimal point sits after the first `n` of them.
    let k = i32::try_from(digits.len()).unwrap_or(i32::MAX);
    let n = exponent + 1;
    let sign = if value < 0.0 { "-" } else { "" };
    let body = if k <= n && n <= 21 {
        format!(
            "{digits}{}",
            "0".repeat(usize::try_from(n - k).unwrap_or(0))
        )
    } else if 0 < n && n <= 21 {
        let split = usize::try_from(n).unwrap_or(0);
        format!("{}.{}", &digits[..split], &digits[split..])
    } else if -6 < n && n <= 0 {
        format!("0.{}{digits}", "0".repeat(usize::try_from(-n).unwrap_or(0)))
    } else {
        let shown = n - 1;
        let sign_of_exponent = if shown < 0 { '-' } else { '+' };
        if k == 1 {
            format!("{digits}e{sign_of_exponent}{}", shown.abs())
        } else {
            format!(
                "{}.{}e{sign_of_exponent}{}",
                &digits[..1],
                &digits[1..],
                shown.abs()
            )
        }
    };
    format!("{sign}{body}")
}

/// `JSON.stringify`'s quoting of a string: the two quote characters, the five short escapes, every other
/// control character as `\u00xx`, and a lone surrogate as `\udxxx` (lowercase hex); the rest as it is.
fn quote(units: &[u16], out: &mut String) {
    out.push('"');
    for decoded in char::decode_utf16(units.iter().copied()) {
        match decoded {
            Ok('"') => out.push_str("\\\""),
            Ok('\\') => out.push_str("\\\\"),
            Ok('\u{8}') => out.push_str("\\b"),
            Ok('\u{c}') => out.push_str("\\f"),
            Ok('\n') => out.push_str("\\n"),
            Ok('\r') => out.push_str("\\r"),
            Ok('\t') => out.push_str("\\t"),
            Ok(c) if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            Ok(c) => out.push(c),
            Err(lone) => out.push_str(&format!("\\u{:04x}", lone.unpaired_surrogate())),
        }
    }
    out.push('"');
}

fn stringify(value: &Json, out: &mut String) {
    match value {
        Json::Null => out.push_str("null"),
        Json::Bool(true) => out.push_str("true"),
        Json::Bool(false) => out.push_str("false"),
        // `Infinity` (a literal too large for a double) stringifies as `null`.
        Json::Num(number) if !number.is_finite() => out.push_str("null"),
        Json::Num(number) => out.push_str(&js_number(*number)),
        Json::Str(units) => quote(units, out),
        Json::Arr(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                stringify(item, out);
            }
            out.push(']');
        }
        Json::Obj(members) => {
            out.push('{');
            for (index, (key, member)) in members.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                quote(key, out);
                out.push(':');
                stringify(member, out);
            }
            out.push('}');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gog_line_loses_the_tokens_it_holds_and_keeps_the_rest_in_order() {
        let line = r#"{"zebra":1,"refresh_token":"t","apple":2,"access_token":"a","mid":3}"#;
        assert_eq!(
            LogSanitizer::GogAuth.apply(line),
            "{\"zebra\":1,\"refresh_token\":\"<redacted>\",\"apple\":2,\"access_token\":\"<redacted>\",\"mid\":3}\n"
        );
    }

    #[test]
    fn a_nile_line_is_redacted_on_nile_keys_only() {
        let line = r#"{"access_token":"kept","url":"u"}"#;
        assert_eq!(
            LogSanitizer::NileAuth.apply(line),
            "{\"access_token\":\"kept\",\"url\":\"<redacted>\"}\n"
        );
    }

    #[test]
    fn a_token_key_is_redacted_at_any_depth_through_objects_and_arrays() {
        let gog = LogSanitizer::GogAuth.apply(
            r#"{"data":[{"user":{"access_token":"a1-synth","name":"kept"}},[{"refresh_token":"r1-synth"}],"session_id"],"meta":{"list":[[{"user_id":7}]]}}"#,
        );
        assert_eq!(
            gog,
            "{\"data\":[{\"user\":{\"access_token\":\"<redacted>\",\"name\":\"kept\"}},[{\"refresh_token\":\"<redacted>\"}],\"session_id\"],\"meta\":{\"list\":[[{\"user_id\":\"<redacted>\"}]]}}\n"
        );
        let nile =
            LogSanitizer::NileAuth.apply(r#"[{"url":"u-synth"},{"x":{"client_id":"c-synth"}}]"#);
        assert_eq!(
            nile,
            "[{\"url\":\"<redacted>\"},{\"x\":{\"client_id\":\"<redacted>\"}}]\n"
        );
        assert!(!gog.contains("synth") && !nile.contains("synth"));
    }

    #[test]
    fn a_token_value_of_any_type_is_replaced_whole() {
        let got = LogSanitizer::GogAuth.apply(
            r#"{"access_token":{"value":"v-synth","exp":1},"session_id":["s1-synth","s2-synth"],"refresh_token":null,"user_id":12345}"#,
        );
        assert_eq!(
            got,
            "{\"access_token\":\"<redacted>\",\"session_id\":\"<redacted>\",\"refresh_token\":\"<redacted>\",\"user_id\":\"<redacted>\"}\n"
        );
    }

    #[test]
    fn a_token_at_the_deepest_parsed_level_is_redacted() {
        // The parse bound is the walk's bound, so this is the deepest token the sanitizer can see: 511
        // arrays put the object at depth 511, and `object` refuses depth 512.
        let around = |inner: &str| format!("{}{inner}{}", "[".repeat(511), "]".repeat(511));
        let got = LogSanitizer::GogAuth.apply(&around(r#"{"access_token":"deep-synth"}"#));
        assert_eq!(
            got,
            format!("{}\n", around(r#"{"access_token":"<redacted>"}"#))
        );
    }

    #[test]
    fn a_line_without_a_token_key_gains_no_key() {
        for (sanitizer, line) in [
            (LogSanitizer::GogAuth, "{}"),
            (LogSanitizer::GogAuth, r#"{"status":"ok","count":2}"#),
            // A gog key under nile.
            (LogSanitizer::NileAuth, r#"{"access_token":"kept"}"#),
            // Key names that appear as values are not keys.
            (
                LogSanitizer::GogAuth,
                r#"{"field":"access_token","list":["user_id"]}"#,
            ),
        ] {
            let got = sanitizer.apply(line);
            assert_eq!(got, format!("{line}\n"), "{line}");
            assert!(!got.contains(REDACTED), "{got}");
        }
    }

    #[test]
    fn a_chunk_with_no_line_that_parses_comes_back_as_it_was() {
        for chunk in [
            "",
            "   ",
            "Traceback: not json at all",
            "{\"a\":1,}",
            "{'a':1}",
            "{\"a\":01}",
            "{\"a\":\"\u{1}\"}",
            "\u{feff}{}",
            "line one\nline two\n",
            "\n\n",
            "{\n\"a\":1,\n",
            "not json\r\nstill not\r\n",
            "Traceback (most recent call last):\n  File \"x\", line 1",
        ] {
            assert_eq!(LogSanitizer::GogAuth.apply(chunk), chunk, "{chunk:?}");
        }
    }

    #[test]
    fn a_chunk_that_is_not_one_value_is_sanitized_line_by_line() {
        let gog = LogSanitizer::GogAuth;
        let nile = LogSanitizer::NileAuth;
        for (sanitizer, chunk, answer) in [
            // Two token objects, one per line: each line is redacted and re-printed.
            (
                gog,
                "{\"access_token\":\"a1-synth\"}\n{\"session_id\":\"s1-synth\",\"x\":1}\n",
                "{\"access_token\":\"<redacted>\"}\n{\"session_id\":\"<redacted>\",\"x\":1}\n",
            ),
            // A preamble comes back byte for byte; the object line is redacted at any depth.
            (
                gog,
                "Logging in...\n{\"refresh_token\":\"r1-synth\",\"nested\":{\"user_id\":7}}\n",
                "Logging in...\n{\"refresh_token\":\"<redacted>\",\"nested\":{\"user_id\":\"<redacted>\"}}\n",
            ),
            // An unparsed last line keeps having no LF.
            (
                gog,
                "{\"access_token\":\"a2-synth\"}\ndone",
                "{\"access_token\":\"<redacted>\"}\ndone",
            ),
            // A parsed last line gains one LF.
            (
                gog,
                "Starting\n{\"access_token\":\"a3-synth\"}",
                "Starting\n{\"access_token\":\"<redacted>\"}\n",
            ),
            // A parsed line's CR goes; an unparsed line keeps its CRLF.
            (
                gog,
                "{\"access_token\":\"a4-synth\"}\r\nok\r\n",
                "{\"access_token\":\"<redacted>\"}\nok\r\n",
            ),
            // A primitive line and a blank line come back as they came.
            (
                gog,
                "123\n{\"user_id\":\"u1-synth\"}\n\n",
                "123\n{\"user_id\":\"<redacted>\"}\n\n",
            ),
            (
                nile,
                "{\"url\":\"u1-synth\"}\n[{\"client_id\":\"c1-synth\"}]\n",
                "{\"url\":\"<redacted>\"}\n[{\"client_id\":\"<redacted>\"}]\n",
            ),
            // Two token-free values are re-printed line by line, so they read the same.
            (gog, "{\"a\":1}\n{\"b\":2}\n", "{\"a\":1}\n{\"b\":2}\n"),
        ] {
            let got = sanitizer.apply(chunk);
            assert_eq!(got, answer, "{chunk:?}");
            assert!(!got.contains("synth"), "{got:?}");
        }
    }

    /// Asserts each `(sanitizer, chunk, answer)` through `apply`, and that no answer holds `-syn`.
    fn assert_by_key(table: &[(LogSanitizer, &str, &str)]) {
        for (sanitizer, chunk, answer) in table {
            let got = sanitizer.apply(chunk);
            assert_eq!(got, *answer, "{chunk:?}");
            assert!(!got.contains("-syn"), "{got:?}");
        }
    }

    #[test]
    fn a_run_of_lines_that_do_not_parse_is_redacted_by_key() {
        let gog = LogSanitizer::GogAuth;
        let nile = LogSanitizer::NileAuth;
        assert_by_key(&[
            // A pretty-printed reply after a preamble line: no line parses alone.
            (
                gog,
                "Logging in...\n{\n  \"access_token\": \"a-synth\",\n  \"x\": [1, 2]\n}\n",
                "Logging in...\n{\n  \"access_token\": \"<redacted>\",\n  \"x\": [1, 2]\n}\n",
            ),
            (
                nile,
                "Opening the browser\n{\n  \"url\": \"https://example.invalid/?code=u-synth\",\n  \"client_id\": \"c-synth\",\n  \"note\": \"kept\"\n}\n",
                "Opening the browser\n{\n  \"url\": \"<redacted>\",\n  \"client_id\": \"<redacted>\",\n  \"note\": \"kept\"\n}\n",
            ),
            // Truncated: the string stops at the run's end.
            (gog, "{\"access_token\":\"a-synt", "{\"access_token\":\"<redacted>\""),
            (nile, "{\"url\":\"a-synt", "{\"url\":\"<redacted>\""),
            // A run beside a parsed line.
            (
                gog,
                "{\"session_id\":\"s1-synth\"}\n  \"user_id\": \"u1-synth\",\n",
                "{\"session_id\":\"<redacted>\"}\n  \"user_id\": \"<redacted>\",\n",
            ),
            // An object value spread over lines in one run.
            (
                gog,
                "Reply:\n{\"access_token\": {\n  \"value\": \"v-synth\",\n  \"exp\": 1\n}, \"x\": 2}\n",
                "Reply:\n{\"access_token\": \"<redacted>\", \"x\": 2}\n",
            ),
            // A key with its value on the next line, in one run.
            (
                gog,
                "pre\n\"access_token\":\n  \"a-synth\"\n",
                "pre\n\"access_token\":\n  \"<redacted>\"\n",
            ),
            // CRLF is kept.
            (
                gog,
                "Logging in\r\n  \"refresh_token\": \"r-synth\"\r\n",
                "Logging in\r\n  \"refresh_token\": \"<redacted>\"\r\n",
            ),
        ]);
    }

    #[test]
    fn a_token_value_of_each_form_is_redacted_whole_by_key() {
        let gog = LogSanitizer::GogAuth;
        let nile = LogSanitizer::NileAuth;
        assert_by_key(&[
            (
                gog,
                "x {\"access_token\": \"a-synth\", \"k\": 1}\n",
                "x {\"access_token\": \"<redacted>\", \"k\": 1}\n",
            ),
            // An escaped quote does not close the string.
            (
                gog,
                "x {\"refresh_token\": \"r\\\"-synth\", \"k\": 1}\n",
                "x {\"refresh_token\": \"<redacted>\", \"k\": 1}\n",
            ),
            (
                gog,
                "x {\"user_id\": 12345, \"refresh_token\": null, \"session_id\": true}\n",
                "x {\"user_id\": \"<redacted>\", \"refresh_token\": \"<redacted>\", \"session_id\": \"<redacted>\"}\n",
            ),
            // A bracket inside a string does not count.
            (
                gog,
                "x {\"access_token\": {\"v\": \"}-synth\", \"l\": [1, {\"a\": 2}]}, \"k\": 1}\n",
                "x {\"access_token\": \"<redacted>\", \"k\": 1}\n",
            ),
            (
                gog,
                "x {\"session_id\": [\"s1-synth\", \"s2-synth\"]}\n",
                "x {\"session_id\": \"<redacted>\"}\n",
            ),
            // An unterminated string stops at its line end, and the CRLF is kept.
            (
                gog,
                "{\"access_token\":\"a-syn\r\nnext\r\n",
                "{\"access_token\":\"<redacted>\"\r\nnext\r\n",
            ),
            // An unterminated object stops at the run's end, and its LF is kept.
            (
                gog,
                "x {\"access_token\": {\"v\": \"a-synth\",\n",
                "x {\"access_token\": \"<redacted>\"\n",
            ),
            // An empty value replaces nothing.
            (gog, "x \"access_token\":\n", "x \"access_token\":\n"),
            // Key names that are not member keys are left.
            (
                gog,
                "note: {\"field\": \"access_token\", \"list\": [\"user_id\"]}\n",
                "note: {\"field\": \"access_token\", \"list\": [\"user_id\"]}\n",
            ),
            (
                gog,
                "note \"access_token\" is not set\n",
                "note \"access_token\" is not set\n",
            ),
            // nile ignores gog keys.
            (
                nile,
                "x {\"access_token\": \"kept\", \"url\": \"u-synth\"}\n",
                "x {\"access_token\": \"kept\", \"url\": \"<redacted>\"}\n",
            ),
        ]);
    }

    #[test]
    fn a_chunk_that_parses_whole_is_answered_whole_before_any_split() {
        for (sanitizer, chunk, answer) in [
            // A pretty-printed reply is one value.
            (
                LogSanitizer::GogAuth,
                "{\n  \"access_token\": \"a-synth\",\n  \"x\": [1, 2]\n}\n",
                "{\"access_token\":\"<redacted>\",\"x\":[1,2]}\n",
            ),
            // The token's value sits on its own line: split first, neither line would parse.
            (
                LogSanitizer::GogAuth,
                "{\"access_token\":\n\"b-synth\"}\n",
                "{\"access_token\":\"<redacted>\"}\n",
            ),
            (LogSanitizer::NileAuth, "[1,\n2]\n", "[1,2]\n"),
            // A whole primitive comes back as it came.
            (LogSanitizer::GogAuth, "123\n", "123\n"),
        ] {
            assert_eq!(sanitizer.apply(chunk), answer, "{chunk:?}");
        }
    }

    /// Feeds `reads` to a fresh stream, read by read, then finishes it.
    fn stream_answers(sanitizer: LogSanitizer, reads: &[&str]) -> (Vec<String>, String) {
        let mut stream = SanitizedStream::new(sanitizer);
        let answers = reads.iter().map(|read| stream.feed(read)).collect();
        (answers, stream.finish())
    }

    #[test]
    fn a_line_cut_across_reads_is_held_until_its_lf_and_answered_whole() {
        let gog = LogSanitizer::GogAuth;
        let nile = LogSanitizer::NileAuth;
        let table: [(LogSanitizer, &[&str], &[&str], &str); 6] = [
            (
                gog,
                &["{\"access_token\":\"a1-syn", "th\",\"x\":1}\n"],
                &["", "{\"access_token\":\"<redacted>\",\"x\":1}\n"],
                "",
            ),
            (
                gog,
                &["Logging in...\n{\"refresh_token\":\"r1", "-synth\"}\nok\n"],
                &[
                    "Logging in...\n",
                    "{\"refresh_token\":\"<redacted>\"}\nok\n",
                ],
                "",
            ),
            // Whole first, across reads: no LF ever arrives.
            (
                gog,
                &["{\"session_id\":\"s1-sy", "nth\"}"],
                &["", "{\"session_id\":\"<redacted>\"}\n"],
                "",
            ),
            (
                gog,
                &["{\"user_id\":", "\"u1-sy", "nth\"}\n"],
                &["", "", "{\"user_id\":\"<redacted>\"}\n"],
                "",
            ),
            (
                nile,
                &["{\"url\":\"u1-syn", "th\"}\r\n"],
                &["", "{\"url\":\"<redacted>\"}\n"],
                "",
            ),
            // One whole read is answered at once, as `apply` answers it.
            (
                gog,
                &["{\"access_token\":\"a2-synth\"}\n"],
                &["{\"access_token\":\"<redacted>\"}\n"],
                "",
            ),
        ];
        for (sanitizer, reads, answers, finished) in table {
            let (got, end) = stream_answers(sanitizer, reads);
            assert_eq!(got, answers.to_vec(), "{reads:?}");
            assert_eq!(end, finished, "{reads:?}");
            for answer in got.iter().chain([&end]) {
                assert!(
                    !answer.contains("synth")
                        && !answer.contains("-syn")
                        && !answer.contains("-sy"),
                    "{answer:?}"
                );
            }
        }
        // The stream's answer to one whole read is `apply`'s.
        let read = "{\"access_token\":\"a2-synth\"}\n";
        assert_eq!(SanitizedStream::new(gog).feed(read), gog.apply(read));
    }

    #[test]
    fn what_is_still_held_is_answered_at_the_end_of_the_stream() {
        let mut stream = SanitizedStream::new(LogSanitizer::GogAuth);
        assert_eq!(
            stream.feed("{\"access_token\":\"a3-synth\"}\nDone"),
            "{\"access_token\":\"<redacted>\"}\n"
        );
        assert_eq!(stream.finish(), "Done");
        assert_eq!(stream.finish(), "");

        let mut stream = SanitizedStream::new(LogSanitizer::GogAuth);
        assert_eq!(stream.feed("   "), "");
        assert_eq!(stream.finish(), "   ");
    }

    #[test]
    fn a_held_line_longer_than_the_bound_is_answered_at_once() {
        let over = "x".repeat(MAX_HELD + 1);
        let mut stream = SanitizedStream::new(LogSanitizer::GogAuth);
        assert_eq!(stream.feed(&over), over);
        assert_eq!(stream.finish(), "");

        let at = "x".repeat(MAX_HELD);
        let mut stream = SanitizedStream::new(LogSanitizer::GogAuth);
        assert_eq!(stream.feed(&at), "");
        assert_eq!(stream.finish(), at);
    }

    #[test]
    fn a_top_level_primitive_comes_back_as_it_was_and_an_array_is_printed_alone() {
        for line in ["123", "\"text\"", "true", "null"] {
            assert_eq!(LogSanitizer::GogAuth.apply(line), line);
        }
        assert_eq!(
            LogSanitizer::NileAuth.apply("[1, 2, {\"a\": 3}]"),
            "[1,2,{\"a\":3}]\n"
        );
    }

    #[test]
    fn a_repeated_key_keeps_its_first_place_and_its_last_value() {
        assert_eq!(
            LogSanitizer::GogAuth.apply(r#"{"x":1,"y":2,"x":3}"#),
            "{\"x\":3,\"y\":2}\n"
        );
    }

    #[test]
    fn integer_like_keys_come_first_in_ascending_order() {
        assert_eq!(
            LogSanitizer::GogAuth.apply(r#"{"b":1,"10":2,"2":3,"01":4,"a":5}"#),
            "{\"2\":3,\"10\":2,\"b\":1,\"01\":4,\"a\":5}\n"
        );
    }

    #[test]
    fn numbers_print_as_number_to_string_does() {
        for (written, printed) in [
            ("12345678901234567890", "12345678901234567000"),
            ("1.0", "1"),
            ("1e3", "1000"),
            ("-0", "0"),
            ("0.000001", "0.000001"),
            ("0.0000001", "1e-7"),
            ("1e21", "1e+21"),
            ("123456789012345678901", "123456789012345680000"),
            ("1e300", "1e+300"),
            ("1.5e-10", "1.5e-10"),
            ("-12.5", "-12.5"),
            ("0.1", "0.1"),
            ("100", "100"),
            ("5e-324", "5e-324"),
            ("1e999", "null"),
        ] {
            let got = LogSanitizer::GogAuth.apply(&format!("{{\"n\":{written}}}"));
            assert_eq!(got, format!("{{\"n\":{printed}}}\n"), "{written}");
        }
    }

    #[test]
    fn strings_are_decoded_and_written_as_json_stringify_writes_them() {
        // `\u0061` is `a`; `\ud83d\ude00` is one character; `\/` is `/`.
        let got = LogSanitizer::GogAuth
            .apply(r#"{"s":"\u0061 \u00e9 \ud83d\ude00 a\/b \u0001 \t \"q\" \\ \u007f"}"#);
        assert_eq!(
            got,
            "{\"s\":\"a \u{e9} \u{1f600} a/b \\u0001 \\t \\\"q\\\" \\\\ \u{7f}\"}\n"
        );
    }

    #[test]
    fn a_lone_surrogate_is_written_as_an_escape() {
        let got = LogSanitizer::GogAuth.apply(r#"{"s":"\ud800","t":"\ude00x"}"#);
        assert_eq!(got, "{\"s\":\"\\ud800\",\"t\":\"\\ude00x\"}\n");
    }

    #[test]
    fn a_nested_token_is_redacted_and_whitespace_around_the_value_is_allowed() {
        let got = LogSanitizer::GogAuth.apply(" \n{ \"o\" : { \"access_token\" : \"n\" } }\r\n");
        assert_eq!(got, "{\"o\":{\"access_token\":\"<redacted>\"}}\n");
    }

    #[test]
    fn nesting_past_the_bound_is_not_parsed_and_the_line_comes_back() {
        let deep = format!("{}{}", "[".repeat(600), "]".repeat(600));
        assert_eq!(LogSanitizer::GogAuth.apply(&deep), deep);
        let fine = format!("{}{}", "[".repeat(100), "]".repeat(100));
        assert_eq!(LogSanitizer::GogAuth.apply(&fine), format!("{fine}\n"));
    }

    #[test]
    fn a_sanitizer_is_named_in_camel_case_on_the_wire() {
        let named: LogSanitizer = serde_json::from_str("\"gogAuth\"").expect("gogAuth");
        assert_eq!(named, LogSanitizer::GogAuth);
        let named: LogSanitizer = serde_json::from_str("\"nileAuth\"").expect("nileAuth");
        assert_eq!(named, LogSanitizer::NileAuth);
        assert!(serde_json::from_str::<LogSanitizer>("\"mask-secret\"").is_err());
    }
}
