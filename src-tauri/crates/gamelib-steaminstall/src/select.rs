//! Depot selection (90.1-09): the Rust port of `steam/depot/select.ts`.
//!
//! Ownership decides selection. A depot is owned when an owned package's `depotids` lists it, or when
//! its `dlcappid` names an owned app (spike 001); neither channel alone is enough. On top of that the
//! per-depot config filters apply (`oslist`, `osarch`, `language`, `realm`, `steamdeck`,
//! `optionaldlc`), and a `sharedinstall` depot is a shared redistributable that is never selected.
//!
//! Order (Pitfall 2, T-90.1-22). PICS appinfo arrives as JSON, and this workspace's `serde_json` keeps
//! object keys in a `BTreeMap` (`preserve_order` stays off, see `gamelib-store`), so map iteration is
//! byte order: `123, 45, 7`. The TypeScript enumerated the same object with `Object.entries`, which puts
//! integer-like keys first in ascending numeric order: `7, 45, 123`. Every enumeration here goes through
//! [`js::entries`], which sorts array-index keys numerically and never trusts map order for them. The raw
//! VDF order (the steamcm result's `depotOrder`) is a separate fact the TypeScript only recorded
//! (`appinfoOrder.ts`); [`AppinfoOrder`] holds it, and selection does not use it, as the TypeScript did not.
//!
//! The values PICS carries are loosely typed (a flag is `"1"`, `1` or `true`; `sharedinstall: "0"` is
//! truthy), and the TypeScript read them with JavaScript coercion. [`js`] reproduces the coercions the
//! recorded rules depend on, so each rule here reads the same way the TypeScript line it ports reads.
//!
//! Every depot GID stays a string end to end (T-21-04). Log lines name app and depot ids, gids, sizes
//! and the filter strings only, never a path, key or token (T-21-16-01, T-90.1-23).

use std::collections::{BTreeSet, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// GameLib is always a global-realm desktop client; steamchina depots are not ours.
pub const CLIENT_REALM: &str = "steamglobal";

/// The JavaScript coercions the selection rules were written against. Each function names the
/// expression it reproduces.
pub(crate) mod js {
    use serde::{Deserialize, Deserializer, Serializer};
    use serde_json::{Map, Value};

    /// `obj?.[key]`: a property of an object, `None` (undefined) for anything else.
    pub fn prop<'a>(value: Option<&'a Value>, key: &str) -> Option<&'a Value> {
        value?.as_object()?.get(key)
    }

    /// `a ?? b` for an object property: `None` when the value is undefined or null.
    pub fn defined(value: Option<&Value>) -> Option<&Value> {
        value.filter(|v| !v.is_null())
    }

    /// `!!value`: undefined, null, false, `0`, `NaN` and `""` are falsy; everything else is truthy.
    pub fn truthy(value: Option<&Value>) -> bool {
        match value {
            None | Some(Value::Null) => false,
            Some(Value::Bool(b)) => *b,
            Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
            Some(Value::String(s)) => !s.is_empty(),
            Some(Value::Array(_)) | Some(Value::Object(_)) => true,
        }
    }

    /// `/^\d+$/.test(s)` (JavaScript `\d` is ASCII only).
    pub fn is_digits(s: &str) -> bool {
        !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
    }

    /// An array-index property key: the canonical decimal spelling of an integer in `0..2^32-1`.
    /// `Object.entries` lists these first, in ascending numeric order.
    pub fn is_array_index(s: &str) -> bool {
        if s == "0" {
            return true;
        }
        is_digits(s)
            && !s.starts_with('0')
            && s.len() <= 10
            && s.parse::<u64>().is_ok_and(|n| n <= 4_294_967_294)
    }

    /// `Object.entries(value ?? {})`: array-index keys in ascending numeric order, then every other
    /// key. A JavaScript object lists the other keys in insertion order, which a `serde_json` map no
    /// longer holds; they follow in the map's own order. An array enumerates its indices; anything
    /// else has no entries.
    pub fn entries(value: Option<&Value>) -> Vec<(String, &Value)> {
        match value {
            Some(Value::Object(map)) => object_entries(map),
            Some(Value::Array(items)) => items
                .iter()
                .enumerate()
                .map(|(i, v)| (i.to_string(), v))
                .collect(),
            _ => Vec::new(),
        }
    }

    fn object_entries(map: &Map<String, Value>) -> Vec<(String, &Value)> {
        let mut index: Vec<(u64, &String, &Value)> = Vec::new();
        let mut other: Vec<(String, &Value)> = Vec::new();
        for (key, value) in map {
            if is_array_index(key) {
                index.push((key.parse().unwrap_or(0), key, value));
            } else {
                other.push((key.clone(), value));
            }
        }
        index.sort_by_key(|(n, _, _)| *n);
        index
            .into_iter()
            .map(|(_, key, value)| (key.clone(), value))
            .chain(other)
            .collect()
    }

    /// The whitespace `Number()` and `String.prototype.trim` strip.
    fn is_js_space(c: char) -> bool {
        matches!(
            c,
            '\u{0009}'
                | '\u{000A}'
                | '\u{000B}'
                | '\u{000C}'
                | '\u{000D}'
                | '\u{0020}'
                | '\u{00A0}'
                | '\u{1680}'
                | '\u{2000}'
                ..='\u{200A}'
                    | '\u{2028}'
                    | '\u{2029}'
                    | '\u{202F}'
                    | '\u{205F}'
                    | '\u{3000}'
                    | '\u{FEFF}'
        )
    }

    /// `s.trim()`.
    pub fn trim(s: &str) -> &str {
        s.trim_matches(is_js_space)
    }

    /// `Number(s)` for a string: blank is `0`; a decimal literal, `Infinity`, or a `0x`/`0o`/`0b`
    /// integer is its value; anything else is `NaN`.
    pub fn string_to_number(s: &str) -> f64 {
        let t = trim(s);
        if t.is_empty() {
            return 0.0;
        }
        for (prefix, radix) in [
            ("0x", 16),
            ("0X", 16),
            ("0o", 8),
            ("0O", 8),
            ("0b", 2),
            ("0B", 2),
        ] {
            if let Some(digits) = t.strip_prefix(prefix) {
                if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
                    return f64::NAN;
                }
                return digits.chars().fold(0.0, |acc, c| {
                    acc * f64::from(radix) + f64::from(c.to_digit(radix).unwrap_or(0))
                });
            }
        }
        let (sign, body) = match t.as_bytes()[0] {
            b'+' => (1.0, &t[1..]),
            b'-' => (-1.0, &t[1..]),
            _ => (1.0, t),
        };
        if body == "Infinity" {
            return sign * f64::INFINITY;
        }
        if !is_decimal_literal(body) {
            return f64::NAN;
        }
        body.parse::<f64>().map_or(f64::NAN, |v| sign * v)
    }

    /// `StrUnsignedDecimalLiteral`: `1`, `1.`, `.5`, `1.5e-3`; never `inf`, `nan` or a bare `.`.
    fn is_decimal_literal(s: &str) -> bool {
        let (mantissa, exponent) = match s.find(['e', 'E']) {
            Some(at) => (&s[..at], Some(&s[at + 1..])),
            None => (s, None),
        };
        let (int, frac) = match mantissa.find('.') {
            Some(at) => (&mantissa[..at], Some(&mantissa[at + 1..])),
            None => (mantissa, None),
        };
        let all_digits = |p: &str| p.bytes().all(|b| b.is_ascii_digit());
        let mantissa_ok = all_digits(int)
            && frac.is_none_or(all_digits)
            && (!int.is_empty() || frac.is_some_and(|f| !f.is_empty()));
        let exponent_ok = exponent.is_none_or(|e| {
            let e = e.strip_prefix(['+', '-']).unwrap_or(e);
            !e.is_empty() && all_digits(e)
        });
        mantissa_ok && exponent_ok
    }

    /// `Number(value)`.
    pub fn to_number(value: Option<&Value>) -> f64 {
        match value {
            None => f64::NAN,
            Some(Value::Null) => 0.0,
            Some(Value::Bool(b)) => f64::from(u8::from(*b)),
            Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
            Some(Value::String(s)) => string_to_number(s),
            Some(array @ Value::Array(_)) => string_to_number(&to_string(Some(array))),
            Some(Value::Object(_)) => f64::NAN,
        }
    }

    /// `String(n)` for a number.
    pub fn number_to_string(n: f64) -> String {
        if n.is_nan() {
            return "NaN".to_string();
        }
        if n.is_infinite() {
            return if n > 0.0 { "Infinity" } else { "-Infinity" }.to_string();
        }
        if n == 0.0 {
            return "0".to_string();
        }
        let magnitude = n.abs();
        if (1e-6..1e21).contains(&magnitude) {
            if n.fract() == 0.0 {
                return format!("{}", n as i128);
            }
            return format!("{n}");
        }
        // Exponent form: Rust writes `1e21` and `1e-7`; JavaScript writes `1e+21` and `1e-7`.
        let text = format!("{n:e}");
        match text.split_once('e') {
            Some((mantissa, exp)) if !exp.starts_with('-') => format!("{mantissa}e+{exp}"),
            _ => text,
        }
    }

    /// `String(value)`: undefined is `"undefined"`, an array joins its elements with `,` (a null or
    /// undefined element as empty), an object is `"[object Object]"`.
    pub fn to_string(value: Option<&Value>) -> String {
        match value {
            None => "undefined".to_string(),
            Some(Value::Null) => "null".to_string(),
            Some(Value::Bool(b)) => b.to_string(),
            Some(Value::Number(n)) => match (n.as_u64(), n.as_i64()) {
                (Some(u), _) => u.to_string(),
                (None, Some(i)) => i.to_string(),
                _ => number_to_string(n.as_f64().unwrap_or(f64::NAN)),
            },
            Some(Value::String(s)) => s.clone(),
            Some(Value::Array(items)) => items
                .iter()
                .map(|item| match item {
                    Value::Null => String::new(),
                    other => to_string(Some(other)),
                })
                .collect::<Vec<_>>()
                .join(","),
            Some(Value::Object(_)) => "[object Object]".to_string(),
        }
    }

    /// How `JSON.stringify` writes a number: a non-finite one is `null`, an integral one is an integer.
    pub fn number_value(n: f64) -> Value {
        if !n.is_finite() {
            return Value::Null;
        }
        if n.fract() == 0.0 && n.abs() < 9.007_199_254_740_992e15 {
            return if n >= 0.0 {
                Value::from(n as u64)
            } else {
                Value::from(n as i64)
            };
        }
        Value::from(n)
    }

    /// Serialises an `f64` the way `JSON.stringify` writes a number (see [`number_value`]).
    pub fn ser_number<S: Serializer>(n: &f64, s: S) -> Result<S::Ok, S::Error> {
        serde::Serialize::serialize(&number_value(*n), s)
    }

    /// Reads a JSON number back; `null` (a recorded `NaN`) is `NaN`.
    pub fn de_number<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
        Ok(Option::<f64>::deserialize(d)?.unwrap_or(f64::NAN))
    }
}

/// The ownership channels (`OwnedSets`): owned app ids, and the depot ids an owned package's
/// `depotids` grants. Ids are the CM's integers.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnedSets {
    #[serde(default)]
    pub apps: BTreeSet<u64>,
    #[serde(default)]
    pub depots: BTreeSet<u64>,
}

/// `set.has(Number(value))` over a set of integer ids: a value that is not a non-negative integer is
/// never a member.
fn has_number(set: &BTreeSet<u64>, n: f64) -> bool {
    n.is_finite()
        && n >= 0.0
        && n.fract() == 0.0
        && n <= u64::MAX as f64
        && set.contains(&(n as u64))
}

impl OwnedSets {
    /// `owned.depots.has(Number(id))`.
    pub fn owns_depot(&self, n: f64) -> bool {
        has_number(&self.depots, n)
    }
    /// `owned.apps.has(Number(id))`.
    pub fn owns_app(&self, n: f64) -> bool {
        has_number(&self.apps, n)
    }
}

/// `DepotSelectOpts`. `os` is required and never defaulted; the rest default as the TypeScript
/// destructuring does (`arch` `64`, `language` `english`, `branch` `public`, no opt-in DLC enabled).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectOpts {
    pub os: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// DLC app ids the user enabled; their `config.optionaldlc` depots are selected again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled_opt_in_dlc: Option<BTreeSet<String>>,
}

impl SelectOpts {
    pub fn arch(&self) -> &str {
        self.arch.as_deref().unwrap_or("64")
    }
    pub fn language(&self) -> &str {
        self.language.as_deref().unwrap_or("english")
    }
    pub fn branch(&self) -> &str {
        self.branch.as_deref().unwrap_or("public")
    }
}

/// `DepotDescriptor`: one selected depot. `manifest` is the 64-bit gid as a string (T-21-04);
/// `owner_app_id` is the app whose PICS entry declared the depot, the one its key and manifest
/// requests go out under (D-UAT-08).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectedDepot {
    pub id: String,
    pub manifest: String,
    /// `Number(size)`: written as `JSON.stringify` writes it (`null` for `NaN`).
    #[serde(serialize_with = "js::ser_number", deserialize_with = "js::de_number")]
    pub size: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dlcappid: Option<String>,
    pub owner_app_id: String,
}

/// `gidOfEntry`: a manifest entry is the gid string itself or an object carrying `gid`.
fn gid_of_entry(entry: Option<&Value>) -> Option<&Value> {
    match entry? {
        string @ Value::String(_) => Some(string),
        other => js::prop(Some(other), "gid"),
    }
}

/// `branchManifestGid`: the manifest gid `depot` has on `branch`; a beta branch without one falls back
/// to the depot's public manifest (quick 261110-up7). The raw recorded value, which may be falsy:
/// callers test it with [`js::truthy`] and take [`js::to_string`] of it.
pub fn branch_manifest_gid<'a>(depot: Option<&'a Value>, branch: &str) -> Option<&'a Value> {
    let manifests = js::prop(depot, "manifests");
    let gid = gid_of_entry(js::prop(manifests, branch));
    if !js::truthy(gid) && branch != "public" {
        return gid_of_entry(js::prop(manifests, "public"));
    }
    gid
}

/// The manifest entry whose `size` a selected depot reports: the branch's when it carries a gid,
/// otherwise the public one.
fn manifest_entry<'a>(depot: &'a Value, branch: &str) -> Option<&'a Value> {
    let manifests = js::prop(Some(depot), "manifests");
    let on_branch = js::prop(manifests, branch);
    if js::truthy(gid_of_entry(on_branch)) {
        on_branch
    } else {
        js::prop(manifests, "public")
    }
}

/// `Number(typeof m === 'object' ? (m.size ?? 0) : 0)`.
fn entry_size(entry: Option<&Value>) -> f64 {
    match entry {
        Some(object @ Value::Object(_)) => match js::defined(js::prop(Some(object), "size")) {
            Some(size) => js::to_number(Some(size)),
            None => 0.0,
        },
        _ => 0.0,
    }
}

/// `String(cfg).split(',').includes(want)`.
fn list_includes(value: Option<&Value>, want: &str) -> bool {
    js::to_string(value).split(',').any(|part| part == want)
}

/// `selectDepots`: the depots of one app's PICS entry that are owned, carry a manifest on the branch,
/// are not a shared redistributable and pass every config filter. `owner_app_id` is the app `appinfo`
/// belongs to (the base game or a DLC); `disabled_opt_in_dlc` names the opt-in DLC whose depots are
/// skipped.
pub fn select_depots(
    appinfo: &Value,
    owned: &OwnedSets,
    opts: &SelectOpts,
    owner_app_id: &str,
    disabled_opt_in_dlc: &BTreeSet<String>,
) -> Vec<SelectedDepot> {
    let (os, arch, language, branch) = (
        opts.os.as_str(),
        opts.arch(),
        opts.language(),
        opts.branch(),
    );
    let mut out = Vec::new();
    for (id, depot) in js::entries(js::prop(Some(appinfo), "depots")) {
        if !js::is_digits(&id) {
            continue;
        }
        let owned_directly = owned.owns_depot(js::string_to_number(&id));
        let dlcappid = js::prop(Some(depot), "dlcappid");
        let owned_via_dlc = js::truthy(dlcappid) && owned.owns_app(js::to_number(dlcappid));
        if !owned_directly && !owned_via_dlc {
            continue;
        }

        if js::truthy(js::prop(Some(depot), "sharedinstall")) {
            log::info!("Steam depot selection: skipped depot {id} (sharedinstall: shared redistributable, mounted from its parent app)");
            continue;
        }

        let Some(gid) = branch_manifest_gid(Some(depot), branch).filter(|g| js::truthy(Some(g)))
        else {
            continue;
        };

        let config = js::defined(js::prop(Some(depot), "config"));
        let cfg = |key: &str| js::prop(config, key);

        let oslist = cfg("oslist");
        if js::truthy(oslist) && !list_includes(oslist, os) {
            log::info!("Steam depot selection: skipped depot {id} (oslist != {os})");
            continue;
        }
        let osarch = cfg("osarch");
        if js::truthy(osarch) && js::to_string(osarch) != arch {
            log::info!("Steam depot selection: skipped depot {id} (osarch != {arch})");
            continue;
        }
        let depot_language = cfg("language");
        if js::truthy(depot_language) && js::to_string(depot_language) != language {
            log::info!("Steam depot selection: skipped depot {id} (language != {language})");
            continue;
        }
        let realm = cfg("realm");
        if js::truthy(realm) && !list_includes(realm, CLIENT_REALM) {
            log::info!("Steam depot selection: skipped depot {id} (realm != {CLIENT_REALM})");
            continue;
        }
        if js::to_string(cfg("steamdeck")) == "1" {
            log::info!(
                "Steam depot selection: skipped depot {id} (steamdeck, not a Steam Deck install)"
            );
            continue;
        }
        let opt_in = cfg("optionaldlc");
        if js::truthy(opt_in) && disabled_opt_in_dlc.contains(&js::to_string(opt_in)) {
            log::info!(
                "Steam depot selection: skipped depot {id} (optionaldlc: opt-in DLC not enabled)"
            );
            continue;
        }

        out.push(SelectedDepot {
            manifest: js::to_string(Some(gid)),
            size: entry_size(manifest_entry(depot, branch)),
            dlcappid: js::truthy(dlcappid).then(|| js::to_string(dlcappid)),
            owner_app_id: owner_app_id.to_string(),
            id,
        });
    }
    log::info!(
        "Steam depot selection: os={os} arch={arch} language={language} branch={branch} -> {} depot(s)",
        out.len()
    );
    out
}

/// `optInDlcNotEnabled`: the DLC app ids whose own appinfo says `extended.optionaldlc` is `"1"`, minus
/// the ones the caller enabled. A DLC absent from `dlc_infos` is never in the set.
fn opt_in_dlc_not_enabled(
    dlc_infos: Option<&Value>,
    enabled: Option<&BTreeSet<String>>,
) -> BTreeSet<String> {
    js::entries(dlc_infos)
        .into_iter()
        .filter(|(dlc_app_id, dlc)| {
            js::to_string(js::prop(js::prop(Some(dlc), "extended"), "optionaldlc")) == "1"
                && !enabled.is_some_and(|set| set.contains(dlc_app_id))
        })
        .map(|(dlc_app_id, _)| dlc_app_id)
        .collect()
}

/// `selectAllDepots`: the base app's selected depots, then each DLC app's (in ascending app id order)
/// that the base did not already select. A depot from a DLC entry is owned by that DLC's app id.
/// `dlc_infos` is the `dlcAppId -> PICS entry` object (`None` or a non-object is none).
pub fn select_all_depots(
    appinfo: &Value,
    dlc_infos: Option<&Value>,
    owned: &OwnedSets,
    opts: &SelectOpts,
    base_app_id: &str,
) -> Vec<SelectedDepot> {
    let not_enabled = opt_in_dlc_not_enabled(dlc_infos, opts.enabled_opt_in_dlc.as_ref());
    let mut all = select_depots(appinfo, owned, opts, base_app_id, &not_enabled);
    let mut seen: HashSet<String> = all.iter().map(|d| d.id.clone()).collect();
    for (dlc_app_id, dlc) in js::entries(dlc_infos) {
        for depot in select_depots(dlc, owned, opts, &dlc_app_id, &not_enabled) {
            if seen.insert(depot.id.clone()) {
                all.push(depot);
            }
        }
    }
    log::info!(
        "Steam depot selection: selectAllDepots union across base + DLC apps -> {} depot(s)",
        all.len()
    );
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn depot(gid: &str, size: u64) -> Value {
        json!({ "manifests": { "public": { "gid": gid, "size": size } } })
    }

    #[test]
    fn integer_depot_ids_select_in_numeric_order_not_map_order() {
        // Given as 123, 7, 45 with no depotOrder: the map holds them as 123, 45, 7 (byte order).
        let appinfo = json!({ "depots": {
            "123": depot("1230000000000000001", 3),
            "7": depot("7000000000000000001", 1),
            "45": depot("4500000000000000001", 2),
        }});
        let map_order: Vec<&String> = appinfo["depots"].as_object().unwrap().keys().collect();
        assert_eq!(map_order, ["123", "45", "7"], "the map is byte-ordered");
        let owned = OwnedSets {
            apps: BTreeSet::from([100]),
            depots: BTreeSet::from([7, 45, 123]),
        };
        let opts = SelectOpts {
            os: "windows".into(),
            ..SelectOpts::default()
        };
        let ids: Vec<String> = select_all_depots(&appinfo, None, &owned, &opts, "100")
            .into_iter()
            .map(|d| d.id)
            .collect();
        assert_eq!(ids, ["7", "45", "123"]);
    }

    #[test]
    fn entries_put_array_index_keys_first_numerically() {
        let v = json!({ "b": 1, "10": 2, "2": 3, "007": 4, "4294967295": 5, "a": 6 });
        let keys: Vec<String> = js::entries(Some(&v)).into_iter().map(|(k, _)| k).collect();
        assert_eq!(keys, ["2", "10", "007", "4294967295", "a", "b"]);
    }

    #[test]
    fn number_coercion_matches_javascript() {
        assert_eq!(js::string_to_number(" 30"), 30.0);
        assert_eq!(js::string_to_number(""), 0.0);
        assert_eq!(js::string_to_number("0x10"), 16.0);
        assert_eq!(js::string_to_number("1e3"), 1000.0);
        assert_eq!(js::string_to_number(".5"), 0.5);
        assert!(js::string_to_number("abc").is_nan());
        assert!(js::string_to_number("inf").is_nan());
        assert!(js::string_to_number("1.2.3").is_nan());
        assert_eq!(js::string_to_number("-Infinity"), f64::NEG_INFINITY);
        assert_eq!(js::number_to_string(1e21), "1e+21");
        assert_eq!(js::number_to_string(300.0), "300");
        assert_eq!(js::number_to_string(1.5), "1.5");
        assert_eq!(js::number_value(f64::NAN), Value::Null);
        assert_eq!(js::number_value(300.0), json!(300));
    }

    #[test]
    fn truthiness_matches_javascript() {
        assert!(js::truthy(Some(&json!("0"))));
        assert!(!js::truthy(Some(&json!(0))));
        assert!(!js::truthy(Some(&json!(""))));
        assert!(!js::truthy(None));
        assert!(js::truthy(Some(&json!({}))));
    }
}
