//! React Flight text and the library item mapping (`parseLibraryFlight`, `parseRedeemFlight`,
//! `mirrorPrevState`, `flightDateToIso` and `libraryItemToOrderDetail` in `adapter.ts`).
//!
//! A server action answers React Flight text: one row per line, `<hex id>:<json>`. The action's result
//! is the row that carries `"results"` (the library page) or `"success"` (a redeem); row `0` carries the
//! request URL's query back as `q`. Rows are read by hand (no regex, so no Unicode class table is
//! needed) and linearly, so a hostile body costs time proportional to its length (T-94-45).
//!
//! Values are [`JsValue`]s: objects keep the document's key order, which matters twice. The page's
//! result row is posted back as the NEXT request's previous state, and the browser's body has the keys
//! in the order the server wrote them; and `Object.keys` of a mapped order is what the classifier's
//! diagnostics list. [`to_json`] is `JSON.stringify` for them (integer-like keys first, as JavaScript
//! orders them).
//!
//! Nothing here logs. A row holds key codes of revealed items: it is never printed.

use crate::ctx::HumbleCtx;
use crate::js_date::{parse_js_date, to_iso_string, LocalZone};
use crate::js_value::{js_number_to_string, JsValue};

/// Why a result row is not a page: the action ran and reported `success: false`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowFailure {
    /// `error: "not_authenticated"`: the session is not signed in (the reply a real WKWebView received
    /// for an anonymous post from a page that stayed on the www origin).
    NotAuthenticated,
    /// Any other error text.
    Other,
}

/// One decoded library page (`FlightPage`). Its items can hold a revealed key (`keyFormatted`), so it
/// has no `Debug` that prints them.
#[derive(Clone, PartialEq)]
pub struct FlightPage {
    pub results: Vec<JsValue>,
    pub total_pages: f64,
    pub page: Option<f64>,
    pub total_docs: Option<f64>,
    /// Row `0`'s `q`: the request URL's query as the server saw it.
    pub echoed_query: Option<String>,
    /// The result row exactly as the server serialised it, threaded back as the next previous state.
    pub raw_row: JsValue,
    /// `Some` when the row says `success: false`; such a row is never read as a page.
    pub failure: Option<RowFailure>,
}

impl std::fmt::Debug for FlightPage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FlightPage")
            .field("items", &self.results.len())
            .field("total_pages", &self.total_pages)
            .field("page", &self.page)
            .field("total_docs", &self.total_docs)
            .field("failure", &self.failure)
            .finish_non_exhaustive()
    }
}

/// `<hex id>:<json object>` for one flight line, `None` for anything else.
fn split_row(line: &str) -> Option<(&str, &str)> {
    let (id, json) = line.split_once(':')?;
    let hex = !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    (hex && json.starts_with('{') && json.ends_with('}')).then_some((id, json))
}

fn is_string_nullish(value: Option<&JsValue>) -> bool {
    matches!(value, None | Some(JsValue::Null) | Some(JsValue::String(_)))
}

fn is_number_nullish(value: Option<&JsValue>) -> bool {
    matches!(value, None | Some(JsValue::Null) | Some(JsValue::Number(_)))
}

fn is_bool_nullish(value: Option<&JsValue>) -> bool {
    matches!(value, None | Some(JsValue::Null) | Some(JsValue::Bool(_)))
}

fn finite(value: Option<&JsValue>) -> Option<f64> {
    match value {
        Some(JsValue::Number(n)) if n.is_finite() => Some(*n),
        _ => None,
    }
}

/// `LibraryPageSchema.safeParse(json)`: `results` an array, `pagination` an object whose `totalPages`
/// is a number and whose `page` and `totalDocs` are numbers or absent.
fn read_page(row: &JsValue) -> Option<FlightPage> {
    let JsValue::Array(results) = row.get("results")? else {
        return None;
    };
    let pagination = row.get("pagination")?;
    if !matches!(pagination, JsValue::Object(_)) {
        return None;
    }
    let total_pages = finite(pagination.get("totalPages"))?;
    let page = pagination.get("page");
    let total_docs = pagination.get("totalDocs");
    if !is_number_nullish(page) || !is_number_nullish(total_docs) {
        return None;
    }
    let failure = match row.get("success") {
        Some(JsValue::Bool(false)) => Some(
            if row.get("error").and_then(JsValue::as_str) == Some("not_authenticated") {
                RowFailure::NotAuthenticated
            } else {
                RowFailure::Other
            },
        ),
        _ => None,
    };
    Some(FlightPage {
        results: results.clone(),
        total_pages,
        page: finite(page),
        total_docs: finite(total_docs),
        echoed_query: None,
        raw_row: row.clone(),
        failure,
    })
}

/// Extracts the action's result row (`{results, pagination}`) from a flight body.
pub fn parse_library_flight(text: &str) -> Option<FlightPage> {
    let mut echoed_query: Option<String> = None;
    let mut found: Option<FlightPage> = None;
    for line in text.split('\n') {
        let Some((id, json)) = split_row(line) else {
            continue;
        };
        let Ok(row) = serde_json::from_str::<JsValue>(json) else {
            continue;
        };
        if json.contains("\"results\"") {
            if found.is_none() {
                found = read_page(&row);
            }
        } else if id == "0" {
            if let Some(JsValue::String(q)) = row.get("q") {
                echoed_query = Some(q.clone());
            }
        }
    }
    found.map(|mut page| {
        page.echoed_query = echoed_query;
        page
    })
}

/// A decoded redeem result (`RedeemActionResultSchema`). Holds a key value: it has no `Debug` that
/// prints it.
pub struct RedeemRow {
    pub success: bool,
    pub key: Option<String>,
    pub error_kind: Option<String>,
    pub order_status: Option<String>,
}

impl std::fmt::Debug for RedeemRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RedeemRow")
            .field("success", &self.success)
            .finish_non_exhaustive()
    }
}

fn string_of(value: Option<&JsValue>) -> Option<String> {
    match value {
        Some(JsValue::String(s)) => Some(s.clone()),
        _ => None,
    }
}

/// The first row whose object has a boolean `success` (and string-or-absent `key`, `errorKind` and
/// `orderStatus`).
pub fn parse_redeem_flight(text: &str) -> Option<RedeemRow> {
    for line in text.split('\n') {
        let Some((_, json)) = split_row(line) else {
            continue;
        };
        if !json.contains("\"success\"") {
            continue;
        }
        let Ok(row) = serde_json::from_str::<JsValue>(json) else {
            continue;
        };
        let Some(JsValue::Bool(success)) = row.get("success") else {
            continue;
        };
        if !(is_string_nullish(row.get("key"))
            && is_string_nullish(row.get("errorKind"))
            && is_string_nullish(row.get("orderStatus")))
        {
            continue;
        }
        return Some(RedeemRow {
            success: *success,
            key: string_of(row.get("key")),
            error_kind: string_of(row.get("errorKind")),
            order_status: string_of(row.get("orderStatus")),
        });
    }
    None
}

// ------------------------------------------------------------------------------------------------
// The previous state posted back, and JSON.stringify
// ------------------------------------------------------------------------------------------------

/// The client's initial `useActionState` value (`INITIAL_LIBRARY_STATE`).
pub fn initial_library_state() -> JsValue {
    JsValue::object_of(vec![
        ("results", JsValue::Array(Vec::new())),
        (
            "pagination",
            JsValue::object_of(vec![
                ("page", JsValue::Number(1.0)),
                ("totalPages", JsValue::Number(1.0)),
                ("totalDocs", JsValue::Number(0.0)),
            ]),
        ),
        ("success", JsValue::Bool(true)),
    ])
}

/// What the browser's re-encode of a result row looks like: keys whose value is the flight marker
/// `"$undefined"` are dropped (React omits undefined props). Keys come out in JavaScript's order.
pub fn mirror_prev_state(value: &JsValue) -> JsValue {
    match value {
        JsValue::Array(items) => JsValue::Array(items.iter().map(mirror_prev_state).collect()),
        JsValue::Object(_) => {
            let mut entries: Vec<(String, JsValue)> = Vec::new();
            for key in value.keys() {
                let Some(v) = value.get(&key) else { continue };
                if matches!(v, JsValue::String(s) if s == "$undefined") {
                    continue;
                }
                entries.push((key, mirror_prev_state(v)));
            }
            JsValue::Object(entries)
        }
        other => other.clone(),
    }
}

/// `Number(value)` for the values a result row's `requestId` can take; `NaN` for anything else (the
/// caller treats a non-finite number as `0`).
pub fn js_to_number(value: Option<&JsValue>) -> f64 {
    match value {
        Some(JsValue::Number(n)) => *n,
        Some(JsValue::Bool(true)) => 1.0,
        Some(JsValue::Bool(false)) | Some(JsValue::Null) => 0.0,
        Some(JsValue::String(s)) => {
            let trimmed = s.trim_matches(crate::js_date::is_js_whitespace);
            if trimmed.is_empty() {
                return 0.0;
            }
            // A decimal literal only: no `inf` or `nan`, which Rust parses and JavaScript does not.
            if trimmed
                .bytes()
                .any(|b| b.is_ascii_alphabetic() && b != b'e' && b != b'E')
            {
                return f64::NAN;
            }
            trimmed.parse::<f64>().unwrap_or(f64::NAN)
        }
        _ => f64::NAN,
    }
}

fn json_string(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn write_json(value: &JsValue, out: &mut String) {
    match value {
        JsValue::Null => out.push_str("null"),
        JsValue::Bool(true) => out.push_str("true"),
        JsValue::Bool(false) => out.push_str("false"),
        JsValue::Number(n) if n.is_finite() => out.push_str(&js_number_to_string(*n)),
        JsValue::Number(_) => out.push_str("null"),
        JsValue::String(s) => json_string(s, out),
        JsValue::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_json(item, out);
            }
            out.push(']');
        }
        JsValue::Object(_) => {
            out.push('{');
            let mut first = true;
            for key in value.keys() {
                let Some(v) = value.get(&key) else { continue };
                if !first {
                    out.push(',');
                }
                first = false;
                json_string(&key, out);
                out.push(':');
                write_json(v, out);
            }
            out.push('}');
        }
    }
}

/// `JSON.stringify(value)`.
pub fn to_json(value: &JsValue) -> String {
    let mut out = String::new();
    write_json(value, &mut out);
    out
}

/// `JSON.stringify` of a list of strings (the redeem action's arguments).
pub fn to_json_strings(items: &[&str]) -> String {
    let mut out = String::from("[");
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        json_string(item, &mut out);
    }
    out.push(']');
    out
}

// ------------------------------------------------------------------------------------------------
// libraryItemToOrderDetail
// ------------------------------------------------------------------------------------------------

/// React Flight serialises a Date as `"$D<iso>"`; anything else is not a date (`flightDateToIso`).
pub fn flight_date_to_iso(value: Option<&JsValue>, zone: LocalZone<'_>) -> Option<String> {
    let Some(JsValue::String(text)) = value else {
        return None;
    };
    let raw = text.strip_prefix("$D").unwrap_or(text);
    if text.starts_with('$') && !text.starts_with("$D") {
        return None;
    }
    parse_js_date(raw, zone).and_then(to_iso_string)
}

/// `LibraryKeySchema.safeParse`: an object whose `id`, `title` and `keyIntegrationId` are strings or
/// absent and whose `expired` is a boolean or absent.
fn key_is_valid(key: &JsValue) -> bool {
    matches!(key, JsValue::Object(_))
        && is_string_nullish(key.get("id"))
        && is_string_nullish(key.get("title"))
        && is_string_nullish(key.get("keyIntegrationId"))
        && is_bool_nullish(key.get("expired"))
}

/// A value that is present and not `null` (`??`).
fn present(value: Option<&JsValue>) -> Option<&JsValue> {
    value.filter(|v| !matches!(v, JsValue::Null))
}

fn non_empty_string(value: Option<&JsValue>) -> Option<&str> {
    match value {
        Some(JsValue::String(s)) if !s.is_empty() => Some(s),
        _ => None,
    }
}

/// Maps one library item onto the legacy order-detail shape the classifier understands (one tpk per
/// `entitlements.keys[]` element), so the classification, freeze and dedup stack is unchanged. `None` when the
/// item is not a library item (no string `id`, or a field of the wrong type), as the TypeScript's
/// schema check.
///
/// - `gamekey` is the item id; `machine_name` is the key id (stable per-key identity);
/// - `key_type` is `keyIntegrationId` (steam, epic_keyless, generic, ...);
/// - `redeemed_key_val` is `redemptionData.keyFormatted` (or `gameKey`) when Humble returns it (a revealed
///   key), `true` when only `redeemedAt` is set, absent when unrevealed;
/// - `is_expired` and `expiry_date` come from `expired` and `redemptionExpiryDate`;
/// - `keyindex` is NOT provided by the new API: it carries `keyIntegrationId`, the second argument of
///   the reveal action.
///
/// Keys come out in the order the TypeScript's schema parse produced them: the schema's own keys first
/// (`redeemed_key_val`, `is_expired`, `key_type`, `human_name`, `machine_name`, `keyindex`), then the
/// rest in the order they were written (`direct_redeem`, `expiry_date`).
pub fn library_item_to_order_detail(item: &JsValue, zone: LocalZone<'_>) -> Option<JsValue> {
    if !matches!(item, JsValue::Object(_)) {
        return None;
    }
    let Some(JsValue::String(id)) = item.get("id") else {
        return None;
    };
    if !(is_string_nullish(item.get("title"))
        && is_string_nullish(item.get("itemType"))
        && is_string_nullish(item.get("type")))
    {
        return None;
    }
    let raw_keys: &[JsValue] = match present(item.get("entitlements")) {
        None => &[],
        Some(entitlements @ JsValue::Object(_)) => match present(entitlements.get("keys")) {
            None => &[],
            Some(JsValue::Array(keys)) => keys,
            Some(_) => return None,
        },
        Some(_) => return None,
    };
    let item_title = item.get("title").and_then(JsValue::as_str);

    let mut tpks: Vec<JsValue> = Vec::new();
    for raw in raw_keys {
        if !key_is_valid(raw) {
            continue;
        }
        let key_formatted = raw
            .get("redemptionData")
            .filter(|d| matches!(d, JsValue::Object(_)))
            .and_then(|d| d.get("keyFormatted"));
        let game_key = non_empty_string(key_formatted)
            .or_else(|| non_empty_string(raw.get("gameKey")))
            .map(str::to_string);
        let expiry = flight_date_to_iso(raw.get("redemptionExpiryDate"), zone);
        let key_id = raw.get("id").and_then(JsValue::as_str);
        let machine_name = match key_id {
            Some(k) => k.to_string(),
            None => format!("{id}:{}", tpks.len()),
        };
        let human_name = raw
            .get("title")
            .and_then(JsValue::as_str)
            .or(item_title)
            .map(str::to_string);
        let key_type = raw
            .get("keyIntegrationId")
            .and_then(JsValue::as_str)
            .unwrap_or("generic")
            .to_string();
        let redeemed_key_val = match game_key {
            Some(value) => Some(JsValue::String(value)),
            None if raw.get("redeemedAt").is_some_and(JsValue::is_truthy) => {
                Some(JsValue::Bool(true))
            }
            None => None,
        };

        let mut entries: Vec<(String, JsValue)> = Vec::new();
        if let Some(value) = redeemed_key_val {
            entries.push(("redeemed_key_val".to_string(), value));
        }
        entries.push((
            "is_expired".to_string(),
            JsValue::Bool(matches!(raw.get("expired"), Some(JsValue::Bool(true)))),
        ));
        entries.push(("key_type".to_string(), JsValue::String(key_type.clone())));
        if let Some(name) = human_name {
            entries.push(("human_name".to_string(), JsValue::String(name)));
        }
        entries.push(("machine_name".to_string(), JsValue::String(machine_name)));
        entries.push(("keyindex".to_string(), JsValue::String(key_type)));
        if matches!(raw.get("directRedeem"), Some(JsValue::Bool(true))) {
            entries.push(("direct_redeem".to_string(), JsValue::Bool(true)));
        }
        if let Some(date) = expiry {
            entries.push(("expiry_date".to_string(), JsValue::String(date)));
        }
        tpks.push(JsValue::Object(entries));
    }

    let mut order: Vec<(String, JsValue)> = vec![
        ("gamekey".to_string(), JsValue::String(id.clone())),
        (
            "tpkd_dict".to_string(),
            JsValue::object_of(vec![("all_tpks", JsValue::Array(tpks))]),
        ),
    ];
    if let Some(title) = item_title {
        order.push(("human_name".to_string(), JsValue::String(title.to_string())));
    }
    Some(JsValue::Object(order))
}

/// [`library_item_to_order_detail`] in the context's zone.
pub fn item_to_order_detail(ctx: &HumbleCtx, item: &JsValue) -> Option<JsValue> {
    library_item_to_order_detail(item, ctx.local_zone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ctx::UtcZone;

    fn parse(text: &str) -> JsValue {
        serde_json::from_str(text).expect("valid JSON")
    }

    fn page_body(extra_row0: &str, result: &str) -> String {
        format!("0:{extra_row0}\n1:{result}\n")
    }

    #[test]
    fn a_flight_body_yields_the_result_row_its_pagination_and_the_echoed_query() {
        let body = page_body(
            r#"{"a":"$@1","q":"?page=2","i":false,"b":"x"}"#,
            r#"{"results":[{"id":"g1"}],"pagination":{"page":2,"totalPages":3,"totalDocs":11},"success":true,"requestId":"2"}"#,
        );
        let page = parse_library_flight(&body).expect("a page");
        assert_eq!(page.results.len(), 1);
        assert_eq!(page.total_pages, 3.0);
        assert_eq!(page.page, Some(2.0));
        assert_eq!(page.total_docs, Some(11.0));
        assert_eq!(page.echoed_query.as_deref(), Some("?page=2"));
        assert_eq!(page.failure, None);
        assert_eq!(
            page.raw_row.get("requestId"),
            Some(&JsValue::String("2".to_string()))
        );
    }

    #[test]
    fn a_row_that_is_not_a_page_is_skipped_and_the_first_page_row_wins() {
        // A results row with a non-array `results`, a non-object pagination, no `totalPages`: none is a page.
        for bad in [
            r#"{"results":{},"pagination":{"totalPages":1}}"#,
            r#"{"results":[],"pagination":[1]}"#,
            r#"{"results":[],"pagination":{}}"#,
            r#"{"results":[],"pagination":{"totalPages":"1"}}"#,
            r#"{"results":[],"pagination":{"totalPages":1,"page":"1"}}"#,
        ] {
            assert!(
                parse_library_flight(&format!("1:{bad}\n")).is_none(),
                "{bad}"
            );
        }
        let two = "1:{\"results\":[],\"pagination\":{\"totalPages\":1}}\n2:{\"results\":[{}],\"pagination\":{\"totalPages\":9}}\n";
        assert_eq!(parse_library_flight(two).expect("a page").total_pages, 1.0);
        // Non-JSON rows and lines that are not rows are ignored.
        assert!(parse_library_flight("1:{not json}\nplain text\nZZ:{\"results\":[]}\n").is_none());
        // A trailing CR leaves the row unmatched, as the JavaScript pattern does.
        assert!(
            parse_library_flight("1:{\"results\":[],\"pagination\":{\"totalPages\":1}}\r\n")
                .is_none()
        );
    }

    #[test]
    fn a_failed_action_row_is_marked_and_not_authenticated_is_told_apart() {
        let anonymous = parse_library_flight(
            "0:{\"a\":\"$@1\"}\n1:{\"results\":[],\"bundlesCount\":0,\"pagination\":{\"page\":1,\"totalPages\":1,\"totalDocs\":0},\"requestId\":\"1\",\"success\":false,\"error\":\"not_authenticated\",\"retryable\":false}\n",
        )
        .expect("the row parses as a page shape");
        assert_eq!(anonymous.failure, Some(RowFailure::NotAuthenticated));
        let other = parse_library_flight(
            "1:{\"results\":[],\"pagination\":{\"totalPages\":1},\"success\":false,\"error\":\"rate_limited\"}\n",
        )
        .expect("a page shape");
        assert_eq!(other.failure, Some(RowFailure::Other));
        let ok = parse_library_flight(
            "1:{\"results\":[],\"pagination\":{\"totalPages\":1},\"success\":true}\n",
        )
        .expect("a page");
        assert_eq!(ok.failure, None);
    }

    #[test]
    fn the_redeem_row_is_the_first_object_with_a_boolean_success() {
        let row = parse_redeem_flight(
            "0:{\"a\":1}\n1:{\"success\":true,\"key\":\"K-1\",\"orderStatus\":\"ok\"}\n",
        )
        .expect("a row");
        assert!(row.success);
        assert_eq!(row.key.as_deref(), Some("K-1"));
        assert_eq!(row.order_status.as_deref(), Some("ok"));
        assert_eq!(row.error_kind, None);
        // `success` must be a boolean, `key` a string or absent; a bad row is skipped for a later one.
        assert!(parse_redeem_flight("1:{\"success\":\"yes\"}\n").is_none());
        assert!(parse_redeem_flight("1:{\"success\":true,\"key\":5}\n").is_none());
        let later = parse_redeem_flight(
            "1:{\"success\":true,\"key\":5}\n2:{\"success\":false,\"errorKind\":\"already_redeemed\"}\n",
        )
        .expect("the second row");
        assert!(!later.success);
        assert_eq!(later.error_kind.as_deref(), Some("already_redeemed"));
        // The debug output never prints the key.
        let shown = format!("{row:?}");
        assert!(!shown.contains("K-1"), "{shown}");
    }

    #[test]
    fn the_previous_state_drops_the_undefined_marker_at_every_depth_and_keeps_the_rest() {
        let state = parse(
            r#"{"results":[{"id":"a","preOrder":"$undefined","keys":[{"gameKey":null,"releaseDate":"$undefined"}]}],"success":true,"requestId":"1"}"#,
        );
        assert_eq!(
            to_json(&mirror_prev_state(&state)),
            r#"{"results":[{"id":"a","keys":[{"gameKey":null}]}],"success":true,"requestId":"1"}"#
        );
    }

    #[test]
    fn json_stringify_orders_integer_keys_first_and_escapes_as_javascript_does() {
        let value = parse(r#"{"b":1,"2":"x","a":[true,null,1.5,-0.0],"1":"\u0001\"\\\n é"}"#);
        assert_eq!(
            to_json(&value),
            "{\"1\":\"\\u0001\\\"\\\\\\n é\",\"2\":\"x\",\"b\":1,\"a\":[true,null,1.5,0]}"
        );
        assert_eq!(to_json_strings(&["k\"1", "steam"]), r#"["k\"1","steam"]"#);
    }

    #[test]
    fn number_of_a_request_id_follows_javascript_for_the_values_a_row_holds() {
        assert_eq!(js_to_number(Some(&JsValue::String("2".to_string()))), 2.0);
        assert_eq!(js_to_number(Some(&JsValue::String(" 7 ".to_string()))), 7.0);
        assert_eq!(js_to_number(Some(&JsValue::String(String::new()))), 0.0);
        assert!(js_to_number(Some(&JsValue::String("inf".to_string()))).is_nan());
        assert!(js_to_number(Some(&JsValue::String("abc".to_string()))).is_nan());
        assert!(js_to_number(None).is_nan());
        assert_eq!(js_to_number(Some(&JsValue::Null)), 0.0);
        assert_eq!(js_to_number(Some(&JsValue::Number(4.0))), 4.0);
    }

    #[test]
    fn a_flight_date_is_an_iso_text_and_any_other_marker_is_not_a_date() {
        let zone = LocalZone::host(&UtcZone);
        let date = |s: &str| flight_date_to_iso(Some(&JsValue::String(s.to_string())), zone);
        assert_eq!(
            date("$D2030-01-02T00:00:00.000Z").as_deref(),
            Some("2030-01-02T00:00:00.000Z")
        );
        assert_eq!(
            date("2030-01-02T00:00:00.000Z").as_deref(),
            Some("2030-01-02T00:00:00.000Z")
        );
        assert_eq!(date("$undefined"), None);
        assert_eq!(date("$Dnot-a-date"), None);
        assert_eq!(flight_date_to_iso(Some(&JsValue::Number(1.0)), zone), None);
        assert_eq!(flight_date_to_iso(None, zone), None);
    }

    #[test]
    fn an_item_maps_to_the_order_shape_with_the_schemas_key_order() {
        let zone = LocalZone::host(&UtcZone);
        let item = parse(
            r#"{"id":"g1","title":"Bundle","entitlements":{"keys":[
              {"id":"k","keyIntegrationId":"steam","directRedeem":true,"redemptionData":{"keyFormatted":"VAL"},
               "expired":true,"redemptionExpiryDate":"$D2030-01-02T00:00:00.000Z"}]}}"#,
        );
        let order = library_item_to_order_detail(&item, zone).expect("an order");
        assert_eq!(
            to_json(&order),
            r#"{"gamekey":"g1","tpkd_dict":{"all_tpks":[{"redeemed_key_val":"VAL","is_expired":true,"key_type":"steam","human_name":"Bundle","machine_name":"k","keyindex":"steam","direct_redeem":true,"expiry_date":"2030-01-02T00:00:00.000Z"}]},"human_name":"Bundle"}"#
        );
    }

    #[test]
    fn an_item_that_is_not_a_library_item_is_dropped_and_a_malformed_key_is_skipped() {
        let zone = LocalZone::host(&UtcZone);
        for bad in [
            "null",
            "[]",
            r#"{"title":"no id"}"#,
            r#"{"id":5}"#,
            r#"{"id":"g","title":7}"#,
            r#"{"id":"g","entitlements":"x"}"#,
            r#"{"id":"g","entitlements":{"keys":"x"}}"#,
        ] {
            assert!(
                library_item_to_order_detail(&parse(bad), zone).is_none(),
                "{bad}"
            );
        }
        // A key that is not an object, or has a field of the wrong type, is skipped and not counted for the
        // indexed machine name of the next one.
        let item =
            parse(r#"{"id":"g","entitlements":{"keys":[7,{"id":3},{"keyIntegrationId":"gog"}]}}"#);
        let order = library_item_to_order_detail(&item, zone).expect("an order");
        assert_eq!(
            to_json(&order),
            r#"{"gamekey":"g","tpkd_dict":{"all_tpks":[{"is_expired":false,"key_type":"gog","machine_name":"g:0","keyindex":"gog"}]}}"#
        );
    }
}
