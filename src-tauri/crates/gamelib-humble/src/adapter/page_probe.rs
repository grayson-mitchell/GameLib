//! TEMPORARY, debug-only probe for gap G-98.5-17 (page 2 of the Humble library answers HTTP 500).
//! Plan 98.5-30 adds it; plan 98.5-31 removes it, with its two call sites in `library_action.rs`, once the
//! cause is fixed. It is compiled only with debug assertions (`#[cfg(debug_assertions)]` on the module and
//! on each call site), so a release build holds no trace of it, and it does nothing unless the environment
//! variable [`ENV`] is `1`. (The crate otherwise reads no environment; this one read is the exception the
//! probe needs, and it goes away with the probe.)
//!
//! It does two things, both with fixed text, counts and key names only:
//!
//! 1. [`observe`]: for the answered body of page 1, one line `Humble probe: shape ...` naming the flight
//!    rows by id and kind, how many flight markers of each kind the result row holds, and the key names on
//!    the row, its pagination, an item, a key and a download that the recording
//!    (`tests/fixtures/recorded/real/NOTES.md`) does not have, and those it has that are missing.
//! 2. [`after_failure`]: when a page from 2 on answered 500 or more, at most four more posts of the same
//!    read-only library action in the same session, each after the normal page gap, each logged as
//!    `Humble probe: variant=<name> page=<n> status=<n> bytes=<n> reported-page=<n or none>`.
//!
//! No title, id, key, token, cookie or body is ever logged: a value is read only to be classified. A key
//! name is logged only when it is a plain identifier (letters, digits, underscores, short, at most three
//! digits), so a map keyed by an id cannot leak the id as a "name".

use super::library_action::{library_post, post_in, LIBRARY_PAGE_GAP_MS};
use super::{action_error_word, gap, js_length, AdapterError};
use crate::action::{ActionBody, ActionError, ActionSessionGuard};
use crate::ctx::HumbleCtx;
use crate::js_value::{js_number_to_string, JsValue};

use super::flight::{initial_library_state, parse_library_flight, to_json};

/// The environment variable that switches the probe on (`1`).
pub(crate) const ENV: &str = "GAMELIB_HUMBLE_PROBE";

/// The most key names one log line lists per level.
const MAX_NAMES: usize = 24;
/// The most rows one shape line lists.
const MAX_ROWS: usize = 16;

/// The key names the recording has (`NOTES.md`, items 3, 5, 6 and 11), per level.
const RECORDED_TOP: &[&str] = &[
    "results",
    "bundlesCount",
    "pagination",
    "success",
    "requestId",
];
const RECORDED_PAGINATION: &[&str] = &["page", "totalPages", "totalDocs"];
const RECORDED_ITEM: &[&str] = &[
    "id",
    "title",
    "subTitle",
    "itemType",
    "type",
    "userId",
    "contentId",
    "productEntitlementId",
    "collection",
    "entitlements",
    "deliveryMethods",
    "preOrder",
    "releaseDate",
    "choiceDate",
];
const RECORDED_KEY: &[&str] = &[
    "id",
    "title",
    "subTitle",
    "type",
    "redemptionData",
    "redeemedAt",
    "notGiftable",
    "unavailableBefore",
    "unavailableAfter",
    "redemptionExpiryDate",
    "customDisclaimer",
    "customCtaLabel",
    "customCtaUrl",
    "instructionsHtml",
    "keyIntegrationId",
    "directRedeem",
    "giftStatus",
    "gameKey",
    "expired",
    "preOrdered",
    "outOfStock",
    "redeemable",
];
const RECORDED_DOWNLOAD: &[&str] = &[
    "id",
    "title",
    "type",
    "redemptionData",
    "downloads",
    "signedUrls",
    "notGiftable",
    "unavailableBefore",
    "unavailableAfter",
    "giftStatus",
    "expired",
    "preOrdered",
    "outOfStock",
    "redeemable",
];

/// Whether the probe is switched on.
pub(crate) fn enabled() -> bool {
    std::env::var(ENV).is_ok_and(|v| v == "1")
}

// ------------------------------------------------------------------------------------------------
// The shape of page 1's answer
// ------------------------------------------------------------------------------------------------

/// The flight marker kinds a string value can be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Marker {
    Undefined,
    Date,
    RowRef,
    PathRef,
    EscapedDollar,
    Other,
}

const MARKERS: [(Marker, &str); 6] = [
    (Marker::Undefined, "undefined"),
    (Marker::Date, "date"),
    (Marker::RowRef, "row-ref"),
    (Marker::PathRef, "path-ref"),
    (Marker::EscapedDollar, "escaped-dollar"),
    (Marker::Other, "other"),
];

fn is_hex(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The flight marker a string value is, if it is one. A text that merely starts with a dollar sign (a
/// price in a title) can read as a marker: the counts say how many, never which.
pub(crate) fn marker_kind(text: &str) -> Option<Marker> {
    let rest = text.strip_prefix('$')?;
    if rest.is_empty() {
        return None;
    }
    if rest == "undefined" {
        return Some(Marker::Undefined);
    }
    if rest.starts_with('$') {
        return Some(Marker::EscapedDollar);
    }
    if let Some(after) = rest.strip_prefix('D') {
        if after.bytes().next().is_some_and(|b| b.is_ascii_digit()) {
            return Some(Marker::Date);
        }
    }
    if is_hex(rest) {
        return Some(Marker::RowRef);
    }
    if let Some((head, tail)) = rest.split_once(':') {
        if is_hex(head) && !tail.is_empty() {
            return Some(Marker::PathRef);
        }
    }
    Some(Marker::Other)
}

fn count_markers(value: &JsValue, counts: &mut [usize; 6]) {
    match value {
        JsValue::String(s) => {
            if let Some(kind) = marker_kind(s) {
                if let Some(slot) = MARKERS.iter().position(|(k, _)| *k == kind) {
                    counts[slot] += 1;
                }
            }
        }
        JsValue::Array(items) => items.iter().for_each(|v| count_markers(v, counts)),
        JsValue::Object(entries) => entries.iter().for_each(|(_, v)| count_markers(v, counts)),
        _ => {}
    }
}

/// A key name that is safe to log: a plain identifier of at most 32 characters with at most three digits
/// (an id used as a key has more).
fn safe_key_name(name: &str) -> bool {
    let mut chars = name.chars();
    let first_ok = chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
    first_ok
        && name.len() <= 32
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && name.chars().filter(char::is_ascii_digit).count() <= 3
}

/// Union of the key names of every object in `samples`, in first-seen order.
fn union_keys<'a>(samples: impl Iterator<Item = &'a JsValue>) -> (Vec<String>, usize) {
    let mut names: Vec<String> = Vec::new();
    let mut n = 0usize;
    for sample in samples {
        if !matches!(sample, JsValue::Object(_)) {
            continue;
        }
        n += 1;
        for key in sample.keys() {
            if !names.contains(&key) {
                names.push(key);
            }
        }
    }
    (names, n)
}

/// `level(n=<samples>)+[extra names]-[missing names]`; names the log cannot show are counted as `?N`.
fn compare_level(level: &str, seen: &(Vec<String>, usize), recorded: &[&str]) -> String {
    let (names, n) = seen;
    let mut hidden = 0usize;
    let mut extra: Vec<&str> = Vec::new();
    for name in names {
        if recorded.contains(&name.as_str()) {
            continue;
        }
        if safe_key_name(name) {
            if extra.len() < MAX_NAMES {
                extra.push(name);
            }
        } else {
            hidden += 1;
        }
    }
    let missing: Vec<&str> = if *n == 0 {
        Vec::new()
    } else {
        recorded
            .iter()
            .copied()
            .filter(|r| !names.iter().any(|name| name == r))
            .collect()
    };
    let mut shown: Vec<String> = extra.iter().map(|s| (*s).to_string()).collect();
    if hidden > 0 {
        shown.push(format!("?{hidden}"));
    }
    format!(
        "{level}(n={n})+[{}]-[{}]",
        shown.join(","),
        missing.join(",")
    )
}

/// What kind a flight row's text is, by its first character after `<id>:`.
fn row_kind(rest: &str) -> &'static str {
    match rest.chars().next() {
        Some('{') => "object",
        Some('[') => "array",
        Some('"') => "string",
        Some('T') => "text",
        _ => "other",
    }
}

/// The `Humble probe: shape` line for one flight body. Counts, kinds and key names only.
pub(crate) fn shape_line(page: u32, body: &str) -> String {
    let mut rows: Vec<String> = Vec::new();
    let mut result_row: Option<JsValue> = None;
    let mut line_count = 0usize;
    for line in body.split('\n') {
        if line.is_empty() {
            continue;
        }
        line_count += 1;
        let (id, kind, json) = match line.split_once(':') {
            Some((id, rest)) if is_hex(id) => (id, row_kind(rest), Some(rest)),
            _ => ("?", "other", None),
        };
        if rows.len() < MAX_ROWS {
            rows.push(format!("{id}={kind}"));
        }
        if result_row.is_none() && kind == "object" {
            if let Some(json) = json.filter(|j| j.contains("\"results\"")) {
                result_row = serde_json::from_str::<JsValue>(json).ok();
            }
        }
    }
    let mut line = format!(
        "Humble probe: shape page={page} bytes={} lines={line_count} rows=[{}]",
        js_length(body),
        rows.join(",")
    );
    let Some(row) = result_row else {
        line.push_str(" result-row=none");
        return line;
    };
    let mut counts = [0usize; 6];
    count_markers(&row, &mut counts);
    let marker_text: Vec<String> = MARKERS
        .iter()
        .zip(counts)
        .map(|((_, name), count)| format!("{name}:{count}"))
        .collect();
    line.push_str(&format!(" markers={}", marker_text.join(",")));

    let items: Vec<&JsValue> = match row.get("results") {
        Some(JsValue::Array(items)) => items.iter().collect(),
        _ => Vec::new(),
    };
    let entitlement_list = |name: &'static str| -> Vec<&JsValue> {
        items
            .iter()
            .filter_map(|item| item.get("entitlements")?.get(name))
            .flat_map(|list| match list {
                JsValue::Array(entries) => entries.iter().collect::<Vec<_>>(),
                _ => Vec::new(),
            })
            .collect()
    };
    let keys = entitlement_list("keys");
    let downloads = entitlement_list("downloads");
    let top = union_keys(std::iter::once(&row));
    let pagination = union_keys(row.get("pagination").into_iter());
    let item = union_keys(items.iter().copied());
    let key = union_keys(keys.iter().copied());
    let download = union_keys(downloads.iter().copied());
    line.push_str(&format!(
        " keys: {} {} {} {} {}",
        compare_level("top", &top, RECORDED_TOP),
        compare_level("pagination", &pagination, RECORDED_PAGINATION),
        compare_level("item", &item, RECORDED_ITEM),
        compare_level("key", &key, RECORDED_KEY),
        compare_level("download", &download, RECORDED_DOWNLOAD),
    ));
    line
}

/// Logs the shape line for page 1's answered body, when the probe is on.
pub(crate) fn observe(ctx: &HumbleCtx, page: u32, body: &str) {
    if page == 1 && enabled() {
        ctx.info(&shape_line(page, body));
    }
}

// ------------------------------------------------------------------------------------------------
// The probe posts
// ------------------------------------------------------------------------------------------------

/// `state` with its `results` emptied.
fn without_results(state: &JsValue) -> JsValue {
    match state {
        JsValue::Object(entries) => JsValue::Object(
            entries
                .iter()
                .map(|(k, v)| {
                    if k == "results" {
                        (k.clone(), JsValue::Array(Vec::new()))
                    } else {
                        (k.clone(), v.clone())
                    }
                })
                .collect(),
        ),
        other => other.clone(),
    }
}

/// One probe variant: the page to post and the previous state to post it with; `raw` posts the state
/// exactly as the server wrote it (the `$undefined` markers kept) instead of as `mirror_prev_state`.
struct Variant {
    name: &'static str,
    page: u32,
    state: JsValue,
    raw: bool,
}

/// The four variants for a failed `page`: the client's initial state, the page before's state with its
/// results emptied, the page before's state with its markers kept, and the next page with the initial state.
fn variants(page: u32, prev_state: &JsValue) -> Vec<Variant> {
    vec![
        Variant {
            name: "initial-state",
            page,
            state: initial_library_state(),
            raw: false,
        },
        Variant {
            name: "emptied-results",
            page,
            state: without_results(prev_state),
            raw: false,
        },
        Variant {
            name: "markers-kept",
            page,
            state: prev_state.clone(),
            raw: true,
        },
        Variant {
            name: "next-page-initial",
            page: page + 1,
            state: initial_library_state(),
            raw: false,
        },
    ]
}

/// The `variant=` line for one answer. Status, byte count and the page the server reported only.
pub(crate) fn variant_line(
    name: &str,
    page: u32,
    status: &str,
    bytes: usize,
    reported: Option<f64>,
) -> String {
    format!(
        "Humble probe: variant={name} page={page} status={status} bytes={bytes} reported-page={}",
        reported.map_or_else(|| "none".to_string(), js_number_to_string)
    )
}

/// After a page from 2 on answered 5xx: at most four read-only library posts in the same session, each
/// after the normal gap, to see which previous state the server accepts. The caller returns the original
/// error unchanged; a shutdown stops the probe at once.
pub(crate) async fn after_failure(
    ctx: &HumbleCtx,
    session: &ActionSessionGuard,
    action_id: &str,
    failed_page: u32,
    prev_state: &JsValue,
) {
    if failed_page < 2 || !enabled() {
        return;
    }
    for variant in variants(failed_page, prev_state) {
        if gap(ctx, LIBRARY_PAGE_GAP_MS).await.is_err() {
            return;
        }
        let mut post = library_post(
            session.session_id(),
            action_id,
            variant.page,
            &variant.state,
        );
        if variant.raw {
            let root = to_json(&JsValue::Array(vec![
                variant.state.clone(),
                JsValue::String("$K1".to_string()),
            ]));
            if let ActionBody::Multipart(parts) = &mut post.body {
                for (name, value) in parts.iter_mut() {
                    if name == "0" {
                        *value = root.clone();
                    }
                }
            }
        }
        match post_in(ctx, session, post).await {
            Ok(reply) => {
                let reported = parse_library_flight(&reply.body).and_then(|p| p.page);
                ctx.info(&variant_line(
                    variant.name,
                    variant.page,
                    &reply.status.to_string(),
                    js_length(&reply.body),
                    reported,
                ));
            }
            Err(ActionError::Shutdown) => return,
            Err(error) => {
                let status = format!("err({})", action_error_word(&error));
                ctx.info(&variant_line(variant.name, variant.page, &status, 0, None));
            }
        }
    }
}

/// The adapter error a probe run follows: a 5xx of the library action.
pub(crate) fn is_server_failure(error: &AdapterError) -> bool {
    matches!(error, AdapterError::Server { status, .. } if *status >= 500)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Values the probe must never log.
    const SENTINELS: [&str; 4] = [
        "SENTINEL-TITLE-Zebra",
        "sentinel-id-0123456789abcdef",
        "SENTINEL-KEY-AAAAA-BBBBB",
        "sentinel-token-xyz",
    ];

    fn body() -> String {
        let item = format!(
            "{{\"id\":\"{id}\",\"title\":\"{title}\",\"itemType\":\"content-entitlement\",\"type\":\"steam\",\"releaseDate\":\"$undefined\",\"choiceDate\":\"$D2030-01-01T00:00:00.000Z\",\"collection\":\"$2\",\"brandNewItemKey\":\"{token}\",\"entitlements\":{{\"keys\":[{{\"id\":\"k1\",\"title\":\"{title}\",\"redemptionData\":{{\"keyFormatted\":\"{key}\"}},\"extraKeyField\":\"$1:results:0\",\"gameKey\":null,\"escaped\":\"$$5\"}}],\"downloads\":[{{\"id\":\"d1\",\"mysteryDownloadKey\":1}}]}}}}",
            id = SENTINELS[1],
            title = SENTINELS[0],
            key = SENTINELS[2],
            token = SENTINELS[3],
        );
        format!(
            "0:{{\"a\":\"$@1\",\"q\":\"?page=2\",\"i\":false,\"b\":\"{token}\"}}\n2:T5,hello\n3:[\"x\"]\nnot a row\n1:{{\"results\":[{item}],\"bundlesCount\":0,\"pagination\":{{\"page\":1,\"totalPages\":3,\"totalDocs\":12,\"fresh\":4}},\"success\":true,\"requestId\":\"1\",\"{idkey}\":1}}\n",
            token = SENTINELS[3],
            idkey = "0123456789abcdef0123456789abcdef"
        )
    }

    #[test]
    fn page_probe_markers_are_told_apart() {
        assert_eq!(marker_kind("$undefined"), Some(Marker::Undefined));
        assert_eq!(marker_kind("$D2030-01-01"), Some(Marker::Date));
        assert_eq!(marker_kind("$2"), Some(Marker::RowRef));
        assert_eq!(marker_kind("$1a"), Some(Marker::RowRef));
        assert_eq!(marker_kind("$1:results:0"), Some(Marker::PathRef));
        assert_eq!(marker_kind("$$5"), Some(Marker::EscapedDollar));
        assert_eq!(marker_kind("$@1"), Some(Marker::Other));
        assert_eq!(marker_kind("$K1"), Some(Marker::Other));
        assert_eq!(marker_kind("plain"), None);
        assert_eq!(marker_kind("$"), None);
    }

    #[test]
    fn page_probe_shape_line_names_kinds_and_counts_and_no_value() {
        let line = shape_line(1, &body());
        assert!(line.starts_with("Humble probe: shape page=1 "), "{line}");
        assert!(
            line.contains("rows=[0=object,2=text,3=array,?=other,1=object]"),
            "{line}"
        );
        assert!(
            line.contains(
                "markers=undefined:1,date:1,row-ref:1,path-ref:1,escaped-dollar:1,other:0"
            ),
            "{line}"
        );
        // Extra and missing key names, by level.
        assert!(line.contains("item(n=1)+[brandNewItemKey]"), "{line}");
        assert!(line.contains("key(n=1)+[extraKeyField,escaped]"), "{line}");
        assert!(
            line.contains("download(n=1)+[mysteryDownloadKey]"),
            "{line}"
        );
        assert!(line.contains("pagination(n=1)+[fresh]-[]"), "{line}");
        // A key that is an id is counted, never named.
        assert!(line.contains("top(n=1)+[?1]"), "{line}");
        assert!(!line.contains("0123456789abcdef"), "{line}");
        // The item lacks most recorded names: they are listed as missing.
        assert!(line.contains("-[subTitle,userId"), "{line}");
        for sentinel in SENTINELS {
            assert!(!line.contains(sentinel), "{line} carries {sentinel}");
        }
    }

    #[test]
    fn page_probe_shape_of_a_body_with_no_result_row_says_so() {
        let line = shape_line(1, "0:{\"a\":\"$@1\"}\n");
        assert!(line.ends_with("result-row=none"), "{line}");
    }

    #[test]
    fn page_probe_shape_of_the_recorded_keys_has_nothing_extra_or_missing_at_top() {
        let body = "1:{\"results\":[],\"bundlesCount\":0,\"pagination\":{\"page\":1,\"totalPages\":1,\"totalDocs\":0},\"success\":true,\"requestId\":\"1\"}\n";
        let line = shape_line(1, body);
        assert!(line.contains("top(n=1)+[]-[]"), "{line}");
        assert!(line.contains("pagination(n=1)+[]-[]"), "{line}");
        // No sampled item, key or download: nothing is called missing.
        assert!(line.contains("item(n=0)+[]-[]"), "{line}");
    }

    #[test]
    fn page_probe_key_names_that_look_like_data_are_not_safe() {
        assert!(safe_key_name("keyFormatted"));
        assert!(safe_key_name("_1_page"));
        assert!(!safe_key_name("0123456789abcdef"));
        assert!(!safe_key_name("a b"));
        assert!(!safe_key_name(&"a".repeat(33)));
        assert!(!safe_key_name(""));
    }

    #[test]
    fn page_probe_variants_are_four_and_the_last_is_the_next_page() {
        let prev = JsValue::object_of(vec![
            (
                "results",
                JsValue::Array(vec![JsValue::String("x".to_string())]),
            ),
            ("requestId", JsValue::String("1".to_string())),
        ]);
        let all = variants(2, &prev);
        let names: Vec<(&str, u32, bool)> = all.iter().map(|v| (v.name, v.page, v.raw)).collect();
        assert_eq!(
            names,
            vec![
                ("initial-state", 2, false),
                ("emptied-results", 2, false),
                ("markers-kept", 2, true),
                ("next-page-initial", 3, false),
            ]
        );
        assert_eq!(
            to_json(&all[1].state),
            "{\"results\":[],\"requestId\":\"1\"}"
        );
    }

    #[test]
    fn page_probe_variant_line_is_status_counts_and_page_only() {
        assert_eq!(
            variant_line("initial-state", 2, "200", 7558, Some(2.0)),
            "Humble probe: variant=initial-state page=2 status=200 bytes=7558 reported-page=2"
        );
        assert_eq!(
            variant_line("x", 3, "500", 93, None),
            "Humble probe: variant=x page=3 status=500 bytes=93 reported-page=none"
        );
    }
}
