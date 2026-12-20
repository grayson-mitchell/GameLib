//! The library's small reads (library.ts `getProductApi`, `getLinuxInstallersLanguages`, `getGamesData`, `createReqsArray`,
//! `getExecutable`, `getLaunchOptions`; games.ts `isNative`, `getExtraInfo`).
//!
//! Every read here answers a copy; none writes a store. The two `api.gog.com` reads go through [`crate::http`]'s builders and
//! [`crate::http::send`], so a failure is a category (`axios_message`) and never a URL or a header. A token is a parameter
//! (Decision 3), never an op argument.

use gamelib_launch::runner::call_runner::join_path;
use gamelib_log::{Level, Prefix};
use gamelib_store::json::{Json, Num};

use super::branches::body_json;
use super::info_file::{is_truthy, read_info_file};
use super::overlay::{game_info, object};
use super::{is_online, log};
use crate::command::Secret;
use crate::ctx::{GogCtx, Platform};
use crate::http::{games_v2_request, product_request, send, Accept};

/// A JavaScript number as the JSON a store or an answer holds: an integer when it is one (so `310` is `310`, not `310.0`).
pub(crate) fn num_json(n: f64) -> Json {
    if n.is_finite() && n.fract() == 0.0 && n.abs() < 9_007_199_254_740_992.0 {
        if n >= 0.0 {
            Json::Num(Num::U(n as u64))
        } else {
            Json::Num(Num::I(n as i64))
        }
    } else {
        Json::Num(Num::F(n))
    }
}

/// `value ?? undefined` of a member as a JavaScript number, for `x || 0` sums: a number that is not 0 or NaN, else 0.
pub(crate) fn number_or_zero(value: Option<&Json>) -> f64 {
    match value {
        Some(Json::Num(_)) => value
            .and_then(Json::as_f64)
            .filter(|n| !n.is_nan())
            .unwrap_or(0.0),
        _ => 0.0,
    }
}

/// An object from `(key, value)` pairs where an absent value is a key the JS object would not carry (`undefined` is dropped by
/// every JSON writer).
pub(crate) fn object_of(pairs: Vec<(&str, Option<Json>)>) -> Json {
    object(
        pairs
            .into_iter()
            .filter_map(|(key, value)| value.map(|value| (key, value)))
            .collect(),
    )
}

/// `GOGGame.getGameInfo()`: the manager's entry for the app, else the empty stand-in the TS returned with one error line.
pub(crate) fn game_info_or_stub(ctx: &GogCtx, app_name: &str) -> Json {
    if let Some(info) = game_info(ctx, app_name) {
        return info;
    }
    log(
        ctx,
        Prefix::Gog,
        Level::Error,
        &format!(
            "Could not get game info for {app_name}, returning empty object. Something is probably gonna go wrong soon"
        ),
    );
    object(vec![
        ("app_name", Json::Str(String::new())),
        ("runner", Json::Str("gog".to_string())),
        ("art_cover", Json::Str(String::new())),
        ("art_square", Json::Str(String::new())),
        ("install", object(Vec::new())),
        ("is_installed", Json::Bool(false)),
        ("title", Json::Str(String::new())),
        ("canRunOffline", Json::Bool(false)),
    ])
}

/// What an app name may be where it becomes a path segment of a URL, an argv word or a key: ASCII letters and digits, `-` and
/// `_`, up to 128, starting with a letter or digit (so never a flag). GOG's ids are numbers and the redistributables entry is
/// `gog-redist`; anything else is the op's `bad-args`.
pub fn is_plain_app_name(name: &str) -> bool {
    name.chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric())
        && name.len() <= 128
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

// ---------------------------------------------------------------------------------------------------------
// Native, launch options, executable
// ---------------------------------------------------------------------------------------------------------

/// `GOGGame.isNative`: a Windows host runs everything natively; a macOS or Linux host only a game installed for it.
pub fn is_native(ctx: &GogCtx, app_name: &str) -> bool {
    let info = game_info_or_stub(ctx, app_name);
    if ctx.platform == Platform::Windows {
        return true;
    }
    let installed_for = info
        .get("install")
        .and_then(|install| install.get("platform"))
        .and_then(Json::as_str);
    match ctx.platform {
        Platform::Mac => installed_for == Some("osx"),
        Platform::Linux => installed_for == Some("linux"),
        Platform::Windows => false,
    }
}

/// `getLaunchOptions(appName)`: one option per visible file task of the game's `goggame-<id>.info`, `--prefer-task <index>`
/// each; fewer than two options is none (nothing to choose from).
pub fn launch_options(ctx: &GogCtx, app_name: &str) -> Vec<Json> {
    let Some(info) = read_info_file(ctx, app_name, None) else {
        return Vec::new();
    };
    let game_name = info.get("name");
    let mut options = Vec::new();
    for (index, task) in info
        .get("playTasks")
        .and_then(Json::as_array)
        .unwrap_or(&[])
        .iter()
        .enumerate()
    {
        let is_file_task = task.get("type").and_then(Json::as_str) == Some("FileTask");
        let hidden = task.get("isHidden").is_some_and(is_truthy);
        let is_document = task.get("category").and_then(Json::as_str) == Some("document");
        if !is_file_task || hidden || is_document {
            continue;
        }
        let name = task
            .get("name")
            .filter(|n| is_truthy(n))
            .or_else(|| game_name.filter(|n| is_truthy(n)))
            .cloned()
            .unwrap_or_else(|| Json::Str(String::new()));
        options.push(object(vec![
            ("name", name),
            ("parameters", Json::Str(format!("--prefer-task {index}"))),
        ]));
    }
    if options.len() < 2 {
        return Vec::new();
    }
    options
}

/// `getExecutable(appName)`: the path of the primary play task, under its working directory when it has one. The `Err` is the
/// text the TS threw.
pub fn executable(ctx: &GogCtx, app_name: &str) -> Result<String, String> {
    let info = read_info_file(ctx, app_name, None)
        .ok_or_else(|| "No game metadata, cannot get executable".to_string())?;
    let tasks = info
        .get("playTasks")
        .and_then(Json::as_array)
        .unwrap_or(&[]);
    let primary = tasks
        .iter()
        .find(|task| task.get("isPrimary").is_some_and(is_truthy))
        .or_else(|| tasks.first())
        .ok_or_else(|| "No play tasks in game metadata".to_string())?;
    if primary.get("type").and_then(Json::as_str) == Some("URLTask") {
        return Err("Primary play task is an URL task, not sure what to do here".to_string());
    }
    let path = primary
        .get("path")
        .and_then(Json::as_str)
        .ok_or_else(|| "Primary play task has no path".to_string())?;
    match primary.get("workingDir").filter(|d| is_truthy(d)) {
        Some(Json::Str(dir)) => Ok(join_path(ctx.platform == Platform::Windows, dir, path)),
        _ => Ok(path.to_string()),
    }
}

// ---------------------------------------------------------------------------------------------------------
// api.gog.com
// ---------------------------------------------------------------------------------------------------------

/// What `getProductApi` answers (the parts of the axios response its callers read).
#[derive(Debug, Clone, PartialEq)]
pub struct ProductResponse {
    pub status: u16,
    pub data: Json,
}

impl ProductResponse {
    /// `{ status, data }`, the answer of `gog_product_api`.
    pub fn to_json(&self) -> Json {
        object(vec![
            ("status", Json::Num(Num::U(u64::from(self.status)))),
            ("data", self.data.clone()),
        ])
    }
}

/// The UI language as GOG spells a locale: the shipped catalog name with a hyphen (`pt_BR` is `pt-BR`, `zh_Hans` is
/// `zh-Hans`, `nb_NO` is `nb-NO`), `en` unchanged.
pub(crate) fn gog_locale(ctx: &GogCtx) -> String {
    ctx.launch.engine.i18n.language().replace('_', "-")
}

/// `getProductApi(appName, expand, accessToken)`: `api.gog.com/products/<id>` in the UI language (as [`gog_locale`] spells
/// it), `None` for any failure.
pub async fn product_api(
    ctx: &GogCtx,
    app_name: &str,
    expand: &[&str],
    token: Option<&Secret>,
) -> Option<ProductResponse> {
    let locale = gog_locale(ctx);
    let request = product_request(ctx, app_name, &locale, expand, token.map(Secret::expose));
    let response = send(ctx, request, Accept::Axios2xx).await.ok()?;
    Some(ProductResponse {
        status: response.status,
        data: body_json(&response.body),
    })
}

/// The installers `downloads.installers` of a product answer, `[]` when it has none.
pub(crate) fn installers_of(response: &ProductResponse) -> &[Json] {
    response
        .data
        .get("downloads")
        .and_then(|downloads| downloads.get("installers"))
        .and_then(Json::as_array)
        .unwrap_or(&[])
}

/// `getLinuxInstallersLanguages(appName)`: the language of each Linux installer, `["en-US"]` when the product answer failed.
pub async fn linux_installer_languages(ctx: &GogCtx, app_name: &str) -> Vec<Json> {
    match product_api(ctx, app_name, &["downloads"], None).await {
        Some(response) => installers_of(&response)
            .iter()
            .filter(|installer| installer.get("os").and_then(Json::as_str) == Some("linux"))
            .map(|installer| installer.get("language").cloned().unwrap_or(Json::Null))
            .collect(),
        None => vec![Json::Str("en-US".to_string())],
    }
}

/// `getGamesData(appName, lang)`: `api.gog.com/v2/games/<id>`, `None` for any failure.
pub async fn games_data(ctx: &GogCtx, app_name: &str, lang: Option<&str>) -> Option<Json> {
    let response = send(ctx, games_v2_request(ctx, app_name, lang), Accept::Axios2xx)
        .await
        .ok()?;
    Some(body_json(&response.body))
}

/// `createReqsArray(appName, os)`: the minimum and recommended requirements GOG lists for `os`; empty offline or when the
/// answer has none.
pub async fn reqs_array(ctx: &GogCtx, app_name: &str, os: &str) -> Vec<Json> {
    if !is_online(ctx) {
        return Vec::new();
    }
    let Some(api_data) = games_data(ctx, app_name, None).await else {
        return Vec::new();
    };
    let operating_systems = api_data
        .get("_embedded")
        .and_then(|embedded| embedded.get("supportedOperatingSystems"))
        .and_then(Json::as_array)
        .unwrap_or(&[]);
    let Some(requirements) = operating_systems
        .iter()
        .find(|entry| {
            entry
                .get("operatingSystem")
                .and_then(|system| system.get("name"))
                .and_then(Json::as_str)
                == Some(os)
        })
        .and_then(|entry| entry.get("systemRequirements"))
        .and_then(Json::as_array)
    else {
        return Vec::new();
    };
    let Some(minimum) = requirements.first() else {
        return Vec::new();
    };
    let recommended = requirements.get(1);
    let empty: &[Json] = &[];
    let minimum_list = minimum
        .get("requirements")
        .and_then(Json::as_array)
        .unwrap_or(empty);
    let mut out = Vec::new();
    for (i, requirement) in minimum_list.iter().enumerate() {
        let description = requirement.get("description").filter(|d| is_truthy(d));
        let Some(description) = description else {
            continue;
        };
        let title = requirement
            .get("name")
            .and_then(Json::as_str)
            .map(|name| name.replacen(':', "", 1))
            .map(Json::Str);
        // `recommended && recommended.requirements[i]?.description`: null when there is no recommended entry.
        let recommended_description = match recommended {
            None => Some(Json::Null),
            Some(entry) => entry
                .get("requirements")
                .and_then(Json::as_array)
                .and_then(|list| list.get(i))
                .and_then(|item| item.get("description"))
                .cloned(),
        };
        out.push(object_of(vec![
            ("title", title),
            ("minimum", Some(description.clone())),
            ("recommended", recommended_description),
        ]));
    }
    out
}

/// `url.hostname = 'af.gog.com'; url.searchParams.set('as', '1838482841')` over a store link, written by hand (Decision 6: the
/// crate takes no direct `url` dependency). `None` for a link that is not `scheme://host/...`.
pub(crate) fn affiliate_store_url(href: &str) -> Option<String> {
    let (scheme, rest) = href.split_once("://")?;
    if scheme.is_empty()
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    {
        return None;
    }
    let (rest, fragment) = match rest.split_once('#') {
        Some((before, after)) => (before, Some(after)),
        None => (rest, None),
    };
    let (rest, query) = match rest.split_once('?') {
        Some((before, after)) => (before, Some(after)),
        None => (rest, None),
    };
    let (authority, path) = match rest.find('/') {
        Some(at) => (&rest[..at], &rest[at..]),
        None => (rest, "/"),
    };
    if authority.is_empty() {
        return None;
    }
    let (userinfo, hostport) = match authority.rsplit_once('@') {
        Some((userinfo, hostport)) => (Some(userinfo), hostport),
        None => (None, authority),
    };
    let port = hostport
        .rsplit_once(':')
        .map(|(_, port)| port)
        .filter(|port| !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()));
    let mut pairs: Vec<(String, String)> = query
        .unwrap_or("")
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| match pair.split_once('=') {
            Some((key, value)) => (form_decode(key), form_decode(value)),
            None => (form_decode(pair), String::new()),
        })
        .collect();
    match pairs.iter().position(|(key, _)| key == "as") {
        Some(first) => {
            pairs[first].1 = "1838482841".to_string();
            let mut seen = false;
            pairs.retain(|(key, _)| {
                if key != "as" {
                    return true;
                }
                let keep = !seen;
                seen = true;
                keep
            });
        }
        None => pairs.push(("as".to_string(), "1838482841".to_string())),
    }
    let query_text = pairs
        .iter()
        .map(|(key, value)| format!("{}={}", form_encode(key), form_encode(value)))
        .collect::<Vec<_>>()
        .join("&");
    let mut out = format!("{scheme}://");
    if let Some(userinfo) = userinfo {
        out.push_str(userinfo);
        out.push('@');
    }
    out.push_str("af.gog.com");
    if let Some(port) = port {
        out.push(':');
        out.push_str(port);
    }
    out.push_str(path);
    out.push('?');
    out.push_str(&query_text);
    if let Some(fragment) = fragment {
        out.push('#');
        out.push_str(fragment);
    }
    Some(out)
}

/// `application/x-www-form-urlencoded` decoding of one component: `+` is a space, `%XX` a byte.
fn form_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len()
                && bytes[i + 1].is_ascii_hexdigit()
                && bytes[i + 2].is_ascii_hexdigit() =>
            {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("00");
                out.push(u8::from_str_radix(hex, 16).unwrap_or(b'%'));
                i += 2;
            }
            other => out.push(other),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The `URLSearchParams` serializer: everything but `A-Z a-z 0-9 * - . _` is `%XX`, a space is `+`.
fn form_encode(text: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                out.push(char::from(byte));
            }
            b' ' => out.push('+'),
            _ => {
                let _ = write!(out, "%{byte:02X}");
            }
        }
    }
    out
}

/// `GOGGame.getExtraInfo`: the about text of the library entry, the requirements for the platform this host would run it on, the
/// release date and affiliate store link GOG lists, and the changelog.
pub async fn extra_info(ctx: &GogCtx, app_name: &str) -> Json {
    let info = game_info_or_stub(ctx, app_name);
    let flag = |key: &str| info.get(key).is_some_and(is_truthy);
    let target = if ctx.platform == Platform::Mac && flag("is_mac_native") {
        "osx"
    } else if ctx.platform == Platform::Linux && flag("is_linux_native") {
        "linux"
    } else {
        "windows"
    };
    let reqs = reqs_array(ctx, app_name, target).await;
    let product = product_api(ctx, app_name, &["changelog"], None).await;
    let games_data = games_data(ctx, app_name, None).await;
    let store_url = games_data
        .as_ref()
        .and_then(|data| data.get("_links"))
        .and_then(|links| links.get("store"))
        .and_then(|store| store.get("href"))
        .and_then(Json::as_str)
        .filter(|href| !href.is_empty())
        .and_then(affiliate_store_url)
        .map(Json::Str);
    let release_date = games_data
        .as_ref()
        .and_then(|data| data.get("_embedded"))
        .and_then(|embedded| embedded.get("product"))
        .and_then(|product| product.get("globalReleaseDate"))
        .and_then(Json::as_str)
        .map(|date| String::from_utf16_lossy(&date.encode_utf16().take(19).collect::<Vec<u16>>()))
        .map(Json::Str);
    object_of(vec![
        (
            "about",
            info.get("extra")
                .and_then(|extra| extra.get("about"))
                .cloned(),
        ),
        ("reqs", Some(Json::Arr(reqs))),
        ("releaseDate", release_date),
        ("storeUrl", store_url),
        (
            "changelog",
            product.and_then(|product| product.data.get("changelog").cloned()),
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_store_link_gets_the_affiliate_host_and_one_as_parameter() {
        assert_eq!(
            affiliate_store_url("https://www.gog.com/en/game/oracle_alpha").as_deref(),
            Some("https://af.gog.com/en/game/oracle_alpha?as=1838482841")
        );
        // An `as` already there is replaced in place and a repeat is dropped; the other parameters are re-serialized.
        assert_eq!(
            affiliate_store_url("https://www.gog.com/game/x?a=1&as=7&b=two words&as=9#top")
                .as_deref(),
            Some("https://af.gog.com/game/x?a=1&as=1838482841&b=two+words#top")
        );
        // The port and the credentials of the authority are kept, the host is not.
        assert_eq!(
            affiliate_store_url("http://u:p@www.gog.com:8080/g").as_deref(),
            Some("http://u:p@af.gog.com:8080/g?as=1838482841")
        );
        assert_eq!(affiliate_store_url("not a link"), None);
        assert_eq!(affiliate_store_url("https:///path"), None);
    }

    #[test]
    fn a_plain_app_name_is_a_letter_or_digit_then_letters_digits_dash_underscore() {
        for name in ["1000000001", "gog-redist", "a_b-1", "gamelibunknownapp"] {
            assert!(is_plain_app_name(name), "{name}");
        }
        for name in [
            "",
            "-flag",
            "_x",
            "a/b",
            "a\\b",
            "..",
            "a.b",
            "a b",
            "a?b=c",
            &"1".repeat(129),
        ] {
            assert!(!is_plain_app_name(name), "{name}");
        }
    }

    #[test]
    fn a_javascript_number_is_an_integer_when_it_is_one() {
        assert_eq!(num_json(310.0), Json::Num(Num::U(310)));
        assert_eq!(num_json(-4.0), Json::Num(Num::I(-4)));
        assert_eq!(num_json(0.5), Json::Num(Num::F(0.5)));
        assert_eq!(number_or_zero(Some(&Json::Str("12".to_string()))), 0.0);
        assert_eq!(number_or_zero(Some(&Json::Num(Num::U(12)))), 12.0);
        assert_eq!(number_or_zero(None), 0.0);
    }
}
