//! Error words and their mapping (90.1-11): the Rust port of `depotErrors.ts` (`classifyDepotError`,
//! `isNonRetryableDepotError`), `depotDecodeErrors.ts`, `depotRust/errorMap.ts`, the failure helpers in
//! `depot/outcome.ts` and `describeDepotFailure` (`depot/planModel.ts`).
//!
//! The classifier is signature and property based, as the TS was: it reads the error's text and its
//! `eresult`, `code`, `isStall` and `msSinceProgress` properties, never its type. A failure therefore
//! travels as a [`Thrown`], the shape of the JavaScript value the TS classified (an `Error` with
//! properties, a bare string, a plain object, a scalar or `undefined`). Branch order is the TS order
//! and the first match wins.
//!
//! Copy (Headline 7, Pitfall 6): every message is rendered through [`Catalog::t`] with the same key and
//! the same inline default as the TS `i18next.t` call, so no locale key is added. An empty catalog
//! answers the default. `ClassifiedError::message` is the rendered copy, plus the raw failure text in
//! brackets for the two depot branches only, exactly as the TS composed it (T-90.1-27: no other branch
//! shows the raw text).

use gamelib_depot::outcome::{DeltaReport, ErrorKind, Failure, FailureScope, Outcome, Status};
use gamelib_i18n::Catalog;
use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::progress::js_number;

/// `DECODE_STAGE_ERROR_CODES`: the five decode-stage codes, each fixed by (ciphertext, key), so no
/// retry on another host can fix one.
pub const DECODE_STAGE_ERROR_CODES: [&str; 5] = [
    "bad_footer_magic",
    "unknown_container",
    "sha1_mismatch",
    "size_mismatch",
    "decode_failed",
];

/// `NON_RETRYABLE_ERESULTS`: EResults for which retrying the same depot request never succeeds.
pub const NON_RETRYABLE_ERESULTS: [f64; 7] = [8.0, 9.0, 15.0, 17.0, 40.0, 42.0, 43.0];

/// The `eresult` that gets the dedicated depot-blocked copy.
const ERESULT_BLOCKED: f64 = 40.0;

/// What `selectPrimaryDepotFailure` throws for an empty list.
pub const NO_FAILURES: &str = "selectPrimaryDepotFailure: failures must be non-empty";

/// The JavaScript value a TS classifier was handed.
#[derive(Debug, Clone, PartialEq)]
pub enum Thrown {
    /// `new Error(message)` with own properties (`code`, `eresult`, `status`, `isStall`, ...).
    Error {
        message: String,
        props: Map<String, Value>,
    },
    /// A bare string.
    Text(String),
    /// A plain object that is not an `Error`.
    Object(Map<String, Value>),
    /// A JSON scalar (`null`, a number, a boolean) or an array.
    Value(Value),
    /// `undefined`.
    Undefined,
}

impl Thrown {
    /// An `Error` with no properties.
    pub fn error(message: impl Into<String>) -> Thrown {
        Thrown::Error {
            message: message.into(),
            props: Map::new(),
        }
    }

    /// An own property, as `(err as { name?: unknown }).name` reads it; `None` is `undefined`.
    pub fn prop(&self, name: &str) -> Option<&Value> {
        match self {
            Thrown::Error { props, .. } => props.get(name),
            Thrown::Object(map) => map.get(name),
            _ => None,
        }
    }

    /// `typeof err === 'object' && err !== null`.
    fn is_object(&self) -> bool {
        match self {
            Thrown::Error { .. } | Thrown::Object(_) => true,
            Thrown::Value(v) => v.is_array() || v.is_object(),
            Thrown::Text(_) | Thrown::Undefined => false,
        }
    }

    /// Whether the thrown value carries a message a user can read: an `Error` with a non-empty message, or a
    /// non-empty string. Only the depot branch's appended detail asks (90.3-06, todo 17); [`Thrown::text`] is
    /// untouched because the classifier also matches signatures against it.
    fn has_real_message(&self) -> bool {
        match self {
            Thrown::Text(s) => !s.is_empty(),
            Thrown::Error { message, .. } => !message.is_empty(),
            Thrown::Object(_) | Thrown::Value(_) | Thrown::Undefined => false,
        }
    }

    /// `errorText`: the string, the `Error`'s message, or `String(err)`.
    pub fn text(&self) -> String {
        match self {
            Thrown::Text(s) => s.clone(),
            Thrown::Error { message, .. } => message.clone(),
            Thrown::Object(_) => "[object Object]".to_string(),
            Thrown::Value(v) => js_string(v),
            Thrown::Undefined => "undefined".to_string(),
        }
    }
}

/// `String(value)` for a JSON value.
fn js_string(value: &Value) -> String {
    match value {
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => match n.as_f64().map(js_number) {
            Some(Value::Number(n)) => n.to_string(),
            _ => n.to_string(),
        },
        Value::String(s) => s.clone(),
        Value::Array(items) => items
            .iter()
            .map(|v| {
                if v.is_null() {
                    String::new()
                } else {
                    js_string(v)
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_string(),
    }
}

/// `pattern.test(text)` for an ASCII pattern with the `i` flag (non-unicode JS regexes fold ASCII only).
fn contains_ci(text: &str, pattern: &str) -> bool {
    let (hay, needle) = (text.as_bytes(), pattern.as_bytes());
    needle.is_empty()
        || hay
            .windows(needle.len())
            .any(|w| w.eq_ignore_ascii_case(needle))
}

/// `/CDN \d/` (with `ignore_case` for the `i` flag).
fn has_cdn_status(text: &str, ignore_case: bool) -> bool {
    let bytes = text.as_bytes();
    bytes.windows(5).any(|w| {
        let head = &w[..4];
        let matched = if ignore_case {
            head.eq_ignore_ascii_case(b"CDN ")
        } else {
            head == b"CDN "
        };
        matched && w[4].is_ascii_digit()
    })
}

/// `NETWORK_SIGNATURE`: `/CDN \d|ECONNRESET|ETIMEDOUT|ENOTFOUND|EAI_AGAIN|fetch failed|no content servers/i`.
fn has_network_signature(text: &str) -> bool {
    has_cdn_status(text, true)
        || [
            "ECONNRESET",
            "ETIMEDOUT",
            "ENOTFOUND",
            "EAI_AGAIN",
            "fetch failed",
            "no content servers",
        ]
        .iter()
        .any(|p| contains_ci(text, p))
}

/// `isNonRetryableDepotError`: a numeric `eresult` in [`NON_RETRYABLE_ERESULTS`].
pub fn is_non_retryable_depot_error(err: &Thrown) -> bool {
    err.is_object()
        && err
            .prop("eresult")
            .and_then(Value::as_f64)
            .is_some_and(|e| NON_RETRYABLE_ERESULTS.contains(&e))
}

/// `isDecodeStageError`: a string `code` in [`DECODE_STAGE_ERROR_CODES`].
pub fn is_decode_stage_error(err: &Thrown) -> bool {
    err.prop("code")
        .and_then(Value::as_str)
        .is_some_and(|c| DECODE_STAGE_ERROR_CODES.contains(&c))
}

/// `isStallError`: an object whose `isStall` is exactly `true`.
pub fn is_stall_error(err: &Thrown) -> bool {
    err.is_object() && err.prop("isStall") == Some(&Value::Bool(true))
}

/// The stall marker: an `Error` carrying `isStall: true` and `msSinceProgress`, the shape the run-scoped
/// give-up and the DownloadManager's watchdog both stamp.
pub fn stall_error(message: impl Into<String>, ms_since_progress: u64) -> Thrown {
    let mut props = Map::new();
    props.insert("isStall".into(), Value::Bool(true));
    props.insert("msSinceProgress".into(), json!(ms_since_progress));
    Thrown::Error {
        message: message.into(),
        props,
    }
}

/// The affordance a classified failure carries (`InstallErrorAction`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ErrorAction {
    /// The generic error and Retry UI is right.
    #[serde(rename = "retry")]
    Retry,
    /// The failure needs "Sign in to Steam"; a retry can only fail again.
    #[serde(rename = "signIn")]
    SignIn,
    /// Neither applies: the user must act outside the dialog.
    #[serde(rename = "none")]
    None,
}

impl ErrorAction {
    /// The wire word.
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorAction::Retry => "retry",
            ErrorAction::SignIn => "signIn",
            ErrorAction::None => "none",
        }
    }
}

/// One copy the classifier can show: its semantic key, the `i18next.t` lookup key and the inline
/// default, verbatim from `depotErrors.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Copy {
    /// The classifier's own name for the failure (`ClassifiedDepotError.key`).
    pub classified_key: &'static str,
    /// The key `t` is asked for (namespaced or a V2 key where the TS uses one).
    pub key: &'static str,
    /// The inline default (the plural form, for [`STALLED`]).
    pub default: &'static str,
    pub action: ErrorAction,
}

pub const DEPOT_BLOCKED: Copy = Copy {
    classified_key: "steam.download.error.depotBlocked",
    key: "steam.download.error.depotBlocked",
    default: "This depot appears to be blocked for your account or region right now. The game may still be installable directly through the Steam client.",
    action: ErrorAction::None,
};
pub const DEPOT_UNAVAILABLE: Copy = Copy {
    classified_key: "steam.download.error.depotUnavailable",
    key: "steam.download.error.depotUnavailable",
    default: "This game's content isn't available to download right now.",
    action: ErrorAction::None,
};
pub const NOT_SIGNED_IN: Copy = Copy {
    classified_key: "steam.download.error.notSignedIn",
    key: "gamelib:steam.download.error.notSignedIn",
    default: "You are not signed in to Steam, so this download could not start.",
    action: ErrorAction::SignIn,
};
pub const DISK_FULL: Copy = Copy {
    classified_key: "steam.download.error.diskFull",
    key: "steam.download.error.diskFull",
    default: "Out of disk space.",
    action: ErrorAction::None,
};
pub const UNSAFE_PATH: Copy = Copy {
    classified_key: "steam.download.error.unsafePath",
    key: "steam.download.error.unsafePath",
    default: "The download contained an unsafe file path and was stopped.",
    action: ErrorAction::None,
};
pub const VERIFY_FAILED: Copy = Copy {
    classified_key: "steam.download.error.verifyFailed",
    key: "steam.download.error.verifyFailed",
    default: "A downloaded file failed verification.",
    action: ErrorAction::Retry,
};
pub const DECODE_FAILED: Copy = Copy {
    classified_key: "steam.download.error.decodeFailed",
    key: "gamelib:steam.download.error.decodeFailed",
    default: "Downloaded game data could not be unpacked. This is not a network problem.",
    action: ErrorAction::Retry,
};
/// Reuses the DownloadManager watchdog's key, which is filled in every locale (no new key).
pub const STALLED: Copy = Copy {
    classified_key: "steam.download.error.stalled",
    key: "gamelib:box.error.install.stalled",
    default: "No download progress for {{count}} minutes \u{2014} the install was stopped",
    action: ErrorAction::Retry,
};
/// The singular default the stall call passes as `defaultValue_one`.
pub const STALLED_DEFAULT_ONE: &str =
    "No download progress for {{count}} minute \u{2014} the install was stopped";
pub const CONNECTION_DROPPED: Copy = Copy {
    classified_key: "steam.download.error.connectionDropped",
    key: "gamelib:steam.download.error.connectionDroppedV2",
    default: "Steam servers dropped the connection.",
    action: ErrorAction::Retry,
};
pub const GENERIC: Copy = Copy {
    classified_key: "steam.download.error.generic",
    key: "gamelib:steam.download.error.genericV2",
    default: "The Steam download failed.",
    action: ErrorAction::Retry,
};

/// D-01 (90.3-06): an install with no registered Steam library. Never classified from a thrown value, so it
/// is not in [`COPIES`]; [`classify_copy`] renders it. Modelled on `consoleMode.steamInstallLibraryMissing`.
pub const NO_STEAM_LIBRARY: Copy = Copy {
    classified_key: "steam.download.error.noLibrary",
    key: "gamelib:steam.download.error.noLibrary",
    default: "Your Steam library folder couldn't be found. Check that Steam is installed and has been opened at least once, and that the library's drive is connected.",
    action: ErrorAction::None,
};

/// Every copy the classifier can show, in branch order.
pub const COPIES: [Copy; 10] = [
    DEPOT_BLOCKED,
    DEPOT_UNAVAILABLE,
    NOT_SIGNED_IN,
    DISK_FULL,
    UNSAFE_PATH,
    VERIFY_FAILED,
    DECODE_FAILED,
    STALLED,
    CONNECTION_DROPPED,
    GENERIC,
];

/// A classified failure: the `t` call the TS made (`key`, `default`, `params`), what the catalog
/// rendered for it, the message the UI gets and the affordance.
#[derive(Debug, Clone, PartialEq)]
pub struct ClassifiedError {
    pub classified_key: &'static str,
    pub key: &'static str,
    pub default: &'static str,
    /// The `t` options (`count` and `defaultValue_one` for the stall); `None` for a two-argument call.
    pub params: Option<Map<String, Value>>,
    /// What the catalog answered for the lookup.
    pub rendered: String,
    pub message: String,
    pub action: ErrorAction,
    /// The failure was a bounded read that never answered (the TS `isTimeoutError`). The copy does not say so,
    /// so the flag is set by the caller that still holds the thrown value and read by the download manager.
    pub timed_out: bool,
}

/// `t(key, default, params)`; a numeric `count` in `params` makes it i18next's plural lookup in the
/// catalog's language ([`Catalog::t_count`]), with `defaultValue_one` read from `params`.
fn render(copy: &Copy, params: Option<&Map<String, Value>>, catalog: &Catalog) -> String {
    let empty = Map::new();
    let params = params.unwrap_or(&empty);
    let count = params.get("count").and_then(Value::as_f64);
    match count {
        Some(count) if count >= 0.0 && count.fract() == 0.0 => {
            catalog.t_count(copy.key, copy.default, count as u64, params)
        }
        _ => catalog.t(copy.key, copy.default, params),
    }
}

fn classified(
    copy: Copy,
    params: Option<Map<String, Value>>,
    catalog: &Catalog,
) -> ClassifiedError {
    let rendered = render(&copy, params.as_ref(), catalog);
    ClassifiedError {
        classified_key: copy.classified_key,
        key: copy.key,
        default: copy.default,
        params,
        message: rendered.clone(),
        rendered,
        action: copy.action,
        timed_out: false,
    }
}

/// One copy classified on its own, with no params: for a caller that already knows which failure it has
/// (a lease refusal word, a missing library) and so has no thrown value to classify.
pub fn classify_copy(copy: Copy, catalog: &Catalog) -> ClassifiedError {
    classified(copy, None, catalog)
}

/// `classifyDepotError`: the failure as keyed copy and an action. The TS branch order; the first
/// match wins.
pub fn classify_depot_error(err: &Thrown, catalog: &Catalog) -> ClassifiedError {
    let text = err.text();

    // A terminal EResult (the property, never the text) is never a connection drop.
    if is_non_retryable_depot_error(err) {
        let copy = if err.prop("eresult").and_then(Value::as_f64) == Some(ERESULT_BLOCKED) {
            DEPOT_BLOCKED
        } else {
            DEPOT_UNAVAILABLE
        };
        let mut out = classified(copy, None, catalog);
        // Composed outside `t`, as the TS did, so the depot context survives any catalog. 90.3-06 (todo 17):
        // only a thrown value that carries a real message adds its detail; a plain object, a non-string value
        // and `undefined` have none, and their text is `[object Object]` or `undefined`, not a message.
        out.message = if err.has_real_message() {
            format!("{} ({text})", out.rendered)
        } else {
            out.rendered.clone()
        };
        return out;
    }
    if contains_ci(&text, "no authenticated Steam CM connection") {
        return classified(NOT_SIGNED_IN, None, catalog);
    }
    if contains_ci(&text, "ENOSPC") {
        return classified(DISK_FULL, None, catalog);
    }
    if contains_ci(&text, "traversal") {
        return classified(UNSAFE_PATH, None, catalog);
    }
    if contains_ci(&text, "sha1 mismatch") {
        return classified(VERIFY_FAILED, None, catalog);
    }
    if is_decode_stage_error(err) {
        return classified(DECODE_FAILED, None, catalog);
    }
    if is_stall_error(err) {
        // `Math.max(1, Math.round(msSinceProgress / 60000))`. 90.3-06 (todo 20): a missing duration is the
        // one-minute floor, not the TS's NaN (which rendered as an empty number).
        let minutes = err
            .prop("msSinceProgress")
            .and_then(Value::as_f64)
            .map_or(1.0, |ms| js_round(ms / 60_000.0).max(1.0));
        let mut params = Map::new();
        params.insert("count".into(), js_number(minutes));
        params.insert("defaultValue_one".into(), json!(STALLED_DEFAULT_ONE));
        return classified(STALLED, Some(params), catalog);
    }
    if has_network_signature(&text) {
        return classified(CONNECTION_DROPPED, None, catalog);
    }
    classified(GENERIC, None, catalog)
}

/// JS `Math.round` for a finite value: half rounds toward +infinity.
fn js_round(x: f64) -> f64 {
    let floor = x.floor();
    if x - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    }
}

/// `ensure`: the message when it already matches, else `<prefix>: <message>`.
fn ensure(message: &str, matches: bool, prefix: &str) -> String {
    if matches {
        message.to_string()
    } else {
        format!("{prefix}: {message}")
    }
}

/// `rustFailureToError`: the depot crate's failure record as the signal the classifier reads.
pub fn rust_failure_to_error(f: &Failure) -> Thrown {
    let m = f.message.as_str();
    let mut props = Map::new();
    let message = match f.kind {
        ErrorKind::DiskFull => ensure(m, contains_ci(m, "ENOSPC"), "ENOSPC"),
        ErrorKind::PathTraversal => ensure(m, contains_ci(m, "traversal"), "path traversal"),
        ErrorKind::Sha1Mismatch => ensure(m, contains_ci(m, "sha1 mismatch"), "sha1 mismatch"),
        ErrorKind::NotSignedIn => ensure(
            m,
            contains_ci(m, "no authenticated Steam CM connection"),
            "no authenticated Steam CM connection",
        ),
        ErrorKind::NoContentServers => ensure(
            m,
            contains_ci(m, "no content servers"),
            "no content servers",
        ),
        ErrorKind::Network => ensure(m, has_network_signature(m), "fetch failed"),
        ErrorKind::CdnHttp => {
            if let Some(status) = f.http_status {
                props.insert("status".into(), json!(status));
            }
            if has_cdn_status(m, false) {
                m.to_string()
            } else {
                format!("CDN {}: {m}", f.http_status.unwrap_or(0))
            }
        }
        ErrorKind::DecodeFailed | ErrorKind::SizeMismatch => {
            let kind = if f.kind == ErrorKind::DecodeFailed {
                "decode_failed"
            } else {
                "size_mismatch"
            };
            // A code outside the decode set would reclassify as generic, so the kind stands in.
            let code = f.code.as_deref().unwrap_or(kind);
            let code = if DECODE_STAGE_ERROR_CODES.contains(&code) {
                code
            } else {
                kind
            };
            props.insert("code".into(), json!(code));
            m.to_string()
        }
        ErrorKind::ManifestUnavailable => {
            if let Some(eresult) = f.eresult {
                props.insert("eresult".into(), json!(eresult));
            }
            m.to_string()
        }
        ErrorKind::Stall => {
            return stall_error(m, f.ms_since_progress.unwrap_or(0));
        }
        ErrorKind::ManifestDecode
        | ErrorKind::Io
        | ErrorKind::SymlinkFailed
        | ErrorKind::PathCollision
        | ErrorKind::DeltaUnsupported => m.to_string(),
    };
    Thrown::Error { message, props }
}

/// `classifyDepotError(rustFailureToError(f))`.
pub fn classify_rust_failure(f: &Failure, catalog: &Catalog) -> ClassifiedError {
    classify_depot_error(&rust_failure_to_error(f), catalog)
}

/// One failed file, or with `run_scoped` the whole run (`DepotDownloadFailure`).
#[derive(Debug, Clone, PartialEq)]
pub struct DepotDownloadFailure {
    pub file: String,
    pub error: String,
    /// The original thrown value, so the classifier reads its properties, not the flattened text.
    pub cause: Option<Thrown>,
    /// `scope: 'run'`: the run-level give-up (the stall bound).
    pub run_scoped: bool,
}

/// `rustFailuresToDepotFailures`.
pub fn rust_failures_to_depot_failures(failures: &[Failure]) -> Vec<DepotDownloadFailure> {
    failures
        .iter()
        .map(|f| {
            let cause = rust_failure_to_error(f);
            DepotDownloadFailure {
                file: f.file.clone().unwrap_or_default(),
                error: cause.text(),
                cause: Some(cause),
                run_scoped: f.scope == Some(FailureScope::Run),
            }
        })
        .collect()
}

/// `selectPrimaryDepotFailure`: a run-level record beats any file-level one; otherwise the first.
/// `Err(NO_FAILURES)` for an empty list (the TS throws).
pub fn select_primary_depot_failure(
    failures: &[DepotDownloadFailure],
) -> Result<&DepotDownloadFailure, &'static str> {
    failures
        .iter()
        .find(|f| f.run_scoped)
        .or_else(|| failures.first())
        .ok_or(NO_FAILURES)
}

/// `describeDepotFailure`: a log description of any thrown value (message, `code=`, `eresult=`).
pub fn describe_depot_failure(err: &Thrown) -> String {
    if !err.is_object() {
        return err.text();
    }
    let scalar = |v: Option<&Value>| match v {
        Some(v @ (Value::String(_) | Value::Number(_))) => Some(js_string(v)),
        _ => None,
    };
    let mut parts = Vec::new();
    match (err.prop("message"), err) {
        (_, Thrown::Error { message, .. }) if !message.is_empty() => parts.push(message.clone()),
        // `new Error('')`: no message, but the name still identifies the class.
        (_, Thrown::Error { .. }) => parts.push("Error".to_string()),
        (Some(Value::String(message)), _) if !message.is_empty() => parts.push(message.clone()),
        _ => {}
    }
    if let Some(code) = scalar(err.prop("code")) {
        parts.push(format!("code={code}"));
    }
    if let Some(eresult) = scalar(err.prop("eresult")) {
        parts.push(format!("eresult={eresult}"));
    }
    if parts.is_empty() {
        "[non-Error value thrown]".to_string()
    } else {
        parts.join(" ")
    }
}

/// `formatDownloadFailureSummary`: the aggregate download-failed log line. Counts file-level failures
/// only and reports a run-level give-up as its own trailing fragment. `Err(NO_FAILURES)` for an empty
/// list.
pub fn format_download_failure_summary(
    app_id: &str,
    failures: &[DepotDownloadFailure],
    classification_key: &str,
) -> Result<String, &'static str> {
    let first = select_primary_depot_failure(failures)?;
    let file_failures = failures.iter().filter(|f| !f.run_scoped).count();
    // D-18 (copied): with only the run failure, the same text reads twice (`first:` and `run:`).
    let run_fragment = failures
        .iter()
        .find(|f| f.run_scoped)
        .map(|f| format!("; run: {}", f.error))
        .unwrap_or_default();
    let described = match &first.cause {
        Some(cause) => describe_depot_failure(cause),
        None => first.error.clone(),
    };
    Ok(format!(
        "downloadSteamDepots: appId={app_id} download failed \u{2014} {file_failures} file failure(s), \
         classified as {classification_key}; first: file=\"{}\" {described}{run_fragment}",
        first.file
    ))
}

/// The UI-facing outcome status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DepotStatus {
    Done,
    Error,
    Cancelled,
}

/// The UI-facing outcome (`DepotDownloadOutcome`). An absent field is left out of the JSON, as the TS
/// spread left it out.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DepotOutcome {
    pub status: DepotStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_action: Option<ErrorAction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skipped_depots: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delta: Option<DeltaReport>,
    /// Set only by the bridge verify (95.3-02, owner decision 2): `true` when the verify job fetched any
    /// chunk or byte (it repaired something), `false` when every file already matched. Absent on every
    /// other op and on a verify that ended `error` or `cancelled`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repaired: Option<bool>,
    /// The classification behind `error` (its key is what the download-failed log line names).
    #[serde(skip)]
    pub classified: Option<ClassifiedError>,
    /// The run already wrote the library entry's `markIncomplete` (an abort that raced a finished
    /// job, 90.4-05), so the caller that marks a cancelled install incomplete does not write it again.
    #[serde(skip)]
    pub marked_incomplete: bool,
}

/// `rustOutcomeToDepotOutcome`: the job outcome as the UI sees it. The primary failure is picked by
/// [`select_primary_depot_failure`] (a run-scoped one wins) and classified with the copy the TS used.
pub fn rust_outcome_to_depot_outcome(
    o: &Outcome,
    skipped_depots: Option<Vec<String>>,
    catalog: &Catalog,
) -> DepotOutcome {
    let mut out = DepotOutcome {
        status: DepotStatus::Done,
        error: None,
        error_action: None,
        skipped_depots,
        delta: o.delta.clone(),
        repaired: None,
        classified: None,
        marked_incomplete: false,
    };
    match o.status {
        Status::Cancelled => out.status = DepotStatus::Cancelled,
        Status::Completed => out.status = DepotStatus::Done,
        Status::Error => {
            let failures = rust_failures_to_depot_failures(&o.failures);
            let cause = match select_primary_depot_failure(&failures) {
                Ok(primary) => primary
                    .cause
                    .clone()
                    .unwrap_or_else(|| Thrown::Text(primary.error.clone())),
                Err(_) => Thrown::error("depot job failed"),
            };
            let classified = classify_depot_error(&cause, catalog);
            out.status = DepotStatus::Error;
            out.error = Some(classified.message.clone());
            out.error_action = Some(classified.action);
            out.classified = Some(classified);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_insensitive_match_folds_ascii_only() {
        assert!(contains_ci("read econnreset", "ECONNRESET"));
        assert!(!contains_ci("\u{017F}ha1 mismatch", "sha1 mismatch"));
        assert!(has_cdn_status("cdn 5", true));
        assert!(!has_cdn_status("cdn 5", false));
        assert!(!has_cdn_status("CDN  5", true));
    }

    #[test]
    fn the_stall_plural_follows_the_count() {
        let catalog = Catalog::default();
        let one = classify_depot_error(&stall_error("x", 60_000), &catalog);
        assert_eq!(
            one.message,
            "No download progress for 1 minute \u{2014} the install was stopped"
        );
        let eight = classify_depot_error(&stall_error("x", 480_000), &catalog);
        assert_eq!(
            eight.message,
            "No download progress for 8 minutes \u{2014} the install was stopped"
        );
    }

    /// Polish 8 is `many`; an English `_one`/`_other` choice would render `_other` ("8 minuty").
    #[test]
    fn the_stall_plural_is_the_catalog_language_s() {
        let locales =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../public/locales");
        let pl = Catalog::load(&locales, "pl");
        let eight = classify_depot_error(&stall_error("x", 480_000), &pl);
        assert_eq!(
            eight.message,
            "Brak post\u{119}pu pobierania od 8 minut \u{2014} instalacja zosta\u{142}a zatrzymana"
        );
    }

    /// A thrown value with a terminal EResult property and the given message (`None`: a plain object).
    fn depot_thrown(message: Option<&str>) -> Thrown {
        let mut props = Map::new();
        props.insert("eresult".into(), json!(9));
        match message {
            Some(m) => Thrown::Error {
                message: m.to_string(),
                props,
            },
            None => Thrown::Object(props),
        }
    }

    #[test]
    fn a_depot_error_with_no_real_message_shows_no_bracketed_detail() {
        let catalog = Catalog::default();
        for thrown in [depot_thrown(None), depot_thrown(Some(""))] {
            let out = classify_depot_error(&thrown, &catalog);
            assert_eq!(out.classified_key, DEPOT_UNAVAILABLE.classified_key);
            assert_eq!(out.message, out.rendered, "no suffix for {thrown:?}");
            assert!(!out.message.contains("[object Object]"));
        }
        assert!(!Thrown::Undefined.has_real_message());
        assert!(!Thrown::Value(json!(42)).has_real_message());
    }

    #[test]
    fn a_depot_error_with_a_real_message_still_appends_it() {
        let catalog = Catalog::default();
        let out = classify_depot_error(&depot_thrown(Some("PICS said no")), &catalog);
        assert_eq!(out.message, format!("{} (PICS said no)", out.rendered));
        assert!(Thrown::Text("boom".into()).has_real_message());
        // `text()` is the classifier's signature-matching view and keeps its `[object Object]` form.
        assert_eq!(depot_thrown(None).text(), "[object Object]");
    }

    #[test]
    fn a_stall_with_no_duration_reads_one_minute() {
        let mut props = Map::new();
        props.insert("isStall".into(), Value::Bool(true));
        let thrown = Thrown::Error {
            message: "stalled".into(),
            props,
        };
        let out = classify_depot_error(&thrown, &Catalog::default());
        assert_eq!(
            out.params.as_ref().and_then(|p| p.get("count")),
            Some(&json!(1))
        );
        assert_eq!(
            out.message,
            "No download progress for 1 minute \u{2014} the install was stopped"
        );
    }
}
