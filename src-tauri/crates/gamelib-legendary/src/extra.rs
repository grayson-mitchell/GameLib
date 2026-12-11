//! The Epic extra-info, game-override and selective-download fetches of `legendary/games.ts` and
//! `legendary/library.ts`, as crate ops over the engine's one `Fetch` seam (Phase 91, D-13): `getExtraInfo`,
//! `getGameOverride` and `getGameSdl`, each equal to the TS for every recorded `golden/extra` case.
//!
//! Every request goes through `ctx.launch.engine.fetch`, so a test replays the recorded exchanges and a socket is
//! never opened (the `Replay` rejects an unrecorded request). The wire is the TS's: the GraphQL requests carry the
//! `EpicGamesLauncher` User-Agent and `Content-Type: application/json`; the store-content GET carries only axios's
//! `Accept` (the TS set no User-Agent, and the recording has none, so none is sent); the two `heroic.legendary.gl`
//! GETs (`axiosClient`) carry the GameLib User-Agent.
//!
//! Prohibition 1: no URL, query or response body enters a log line. Where the TS logged an error object, the line
//! keeps its prefix text and a fixed category in place of the error: the engine's own fetch category (`network`,
//! `status(404)`, ...) or `unexpected-shape` for JSON the code could not read (the TS `TypeError`). The differences
//! are named in `golden/extra/deltas.json` (`legendary-log-fixed-text`).
//!
//! Quirks copied as the TS has them (todos in `.planning/todos/pending`): the namespace and the slug are
//! interpolated into the GraphQL query text as they are (D-15). Two are fixed (91.1-21,
//! `legendary-sdl-content-type-is-compared-exactly-and-an-empty-language-leaves-a-blank-url-segment`): a `language` that
//! is not in the config store is `en-US` rather than an empty path segment, and the SDL content type is compared as a
//! media type, so a `; charset=utf-8` after `application/json` is still JSON.

use gamelib_engine::fetch::{FetchError, FetchRequest, FetchResponse};
use gamelib_log::Level;
use gamelib_store::json::{self, Json, Obj};
use gamelib_store::table::row_for_key;

use crate::ctx::LegendaryCtx;
use crate::disk::{is_str, is_truthy, member, Thrown};
use crate::library::ReadBounds;
use crate::{library, stores};

/// The `Accept` header axios sends when the caller sets none.
const ACCEPT: &str = "application/json, text/plain, */*";
/// The GraphQL endpoint and the User-Agent the TS gave it (Epic refuses an anonymous agent).
const GRAPHQL_URL: &str = "https://launcher.store.epicgames.com/graphql";
const EPIC_LAUNCHER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) EpicGamesLauncher";

/// The overrides document (`axiosClient`, so the GameLib User-Agent).
const OVERRIDE_URL: &str = "https://heroic.legendary.gl/v1/version.json";

/// The slug query's text, as `(indent, line)` pairs: the TS template literal's own spaces. Where the TS pasted the namespace
/// into the text (`catalogNs(namespace: "<ns>")`), the namespace is the variable `$ns` of the operation line and travels in the
/// request's `variables`, so a namespace holding a quote or a brace is a value of the query, never part of it
/// (`legendary-extra-info-graphql-query-interpolates-the-namespace-as-text`, 91.1-23).
const SLUG_QUERY: [(usize, &str); 10] = [
    (0, "query ($ns: String!) {"),
    (10, "Catalog {"),
    (12, "catalogNs(namespace: $ns) {"),
    (14, "mappings (pageType: \"productHome\") {"),
    (16, "pageSlug"),
    (16, "pageType"),
    (14, "}"),
    (12, "}"),
    (10, "}"),
    (6, "}"),
];

/// The sandbox query's text, with the namespace as the variable `$ns` as [`SLUG_QUERY`] has it.
const SANDBOX_QUERY: [(usize, &str); 25] = [
    (0, "query ($ns: String!) {"),
    (8, "Product {"),
    (10, "sandbox(sandboxId: $ns) {"),
    (12, "configuration {"),
    (14, "... on StoreConfiguration {"),
    (16, "configs {"),
    (18, "shortDescription"),
    (18, "technicalRequirements {"),
    (20, "macos {"),
    (22, "minimum"),
    (22, "recommended"),
    (22, "title"),
    (20, "}"),
    (20, "windows {"),
    (22, "minimum"),
    (22, "recommended"),
    (22, "title"),
    (20, "}"),
    (18, "}"),
    (16, "}"),
    (14, "}"),
    (12, "}"),
    (10, "}"),
    (8, "}"),
    (6, "}"),
];

/// A GraphQL query text: the lines joined by newlines, each indented as the TS template literal indents it. The text holds no
/// namespace: that is a variable of the request.
fn query_text(lines: &[(usize, &str)]) -> String {
    let mut out = String::new();
    for (n, (indent, text)) in lines.iter().enumerate() {
        if n > 0 {
            out.push('\n');
        }
        out.push_str(&" ".repeat(*indent));
        out.push_str(text);
    }
    out
}

/// Why a fetch-and-read step did not produce what the TS read from it.
enum Fail {
    /// The request failed or answered a status outside 2xx (axios throws on it).
    Fetch(FetchError),
    /// The answer was not the shape the TS read (a `TypeError` there).
    Shape,
    /// The cache store refused the write (the TS `store.set` threw).
    Store,
    /// One request ran past the per-request bound (D-51): the op answers [`ExtraInfoError::Timeout`] instead of
    /// going on to the next fetch.
    Timeout,
}

/// Why `extra_info` has no answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtraInfoError {
    /// What the TS let escape (a title whose metadata the TS threw on, a title that is not text, a store that refused
    /// the write); the op answers `<op>:failed`.
    Thrown,
    /// A request ran past its bound, or the fetches together ran past the overall one (D-51, IN-04 of the 91.1 review);
    /// the op answers `<op>:timeout`.
    Timeout,
}

impl ExtraInfoError {
    /// The fixed text the op answers: `<op>:failed` or `<op>:timeout`.
    pub fn answer(self, op: &str) -> String {
        match self {
            ExtraInfoError::Thrown => format!("{op}:failed"),
            ExtraInfoError::Timeout => format!("{op}:timeout"),
        }
    }
}

impl From<Thrown> for ExtraInfoError {
    fn from(_: Thrown) -> ExtraInfoError {
        ExtraInfoError::Thrown
    }
}

impl From<Thrown> for Fail {
    fn from(_: Thrown) -> Fail {
        Fail::Shape
    }
}

impl Fail {
    /// The fixed category that stands in for the error text in a log line.
    fn category(&self) -> String {
        match self {
            Fail::Fetch(error) => error.to_string(),
            Fail::Shape => "unexpected-shape".to_string(),
            Fail::Store => "store-unavailable".to_string(),
            Fail::Timeout => "timeout".to_string(),
        }
    }
}

/// One request through the engine's `Fetch`, a non-2xx status being an error as it is in axios.
async fn send(ctx: &LegendaryCtx, request: FetchRequest) -> Result<FetchResponse, Fail> {
    ctx.launch
        .engine
        .fetch
        .get(request)
        .await
        .and_then(FetchResponse::error_for_status)
        .map_err(Fail::Fetch)
}

/// How much longer than the per-request bound the fetch seam's own timeout is, so the bound here is what ends a request
/// and the answer is always [`Fail::Timeout`], never the seam's `network`.
const SEAM_TIMEOUT_GRACE: std::time::Duration = std::time::Duration::from_secs(2);

/// [`send`] for the `extra_info` fetches: the request is ended after `bounds.request` and answers [`Fail::Timeout`]. The
/// seam's own request timeout (the production seam is reqwest, whose `FetchRequest::timeout` is the client's) is set a
/// little above it.
async fn send_bounded(
    ctx: &LegendaryCtx,
    request: FetchRequest,
    bounds: &ReadBounds,
) -> Result<FetchResponse, Fail> {
    let request = request.timeout(bounds.request + SEAM_TIMEOUT_GRACE);
    match tokio::time::timeout(bounds.request, send(ctx, request)).await {
        Ok(answer) => answer,
        Err(_) => Err(Fail::Timeout),
    }
}

/// What axios hands the caller as `response.data`: the body parsed as JSON, or the text itself when it is not JSON
/// (axios parses silently and keeps the string), so a later property read on it fails as the TS's does.
fn axios_data(body: &[u8]) -> Json {
    json::parse(body).unwrap_or_else(|_| Json::Str(String::from_utf8_lossy(body).into_owned()))
}

/// A GraphQL POST: the TS body (`{"query": ...}`) with the namespace as the variable `ns` beside it.
fn graphql_request(query: &str, namespace: &str) -> FetchRequest {
    let body = serde_json::to_string(
        &serde_json::json!({ "query": query, "variables": { "ns": namespace } }),
    )
    .unwrap_or_default();
    FetchRequest::post(GRAPHQL_URL, body.into_bytes())
        .header("Accept", ACCEPT)
        .header("Content-Type", "application/json")
        .header("User-Agent", EPIC_LAUNCHER_AGENT)
}

/// A GET with axios's `Accept` and the GameLib User-Agent: the `axiosClient` GETs, and the store-content GET (D-54).
fn axios_client_get(ctx: &LegendaryCtx, url: &str) -> FetchRequest {
    FetchRequest::get(url)
        .header("Accept", ACCEPT)
        .gamelib_agent(&ctx.launch.engine.app_version)
}

/// `String(value)`: the text JavaScript interpolates into a template literal.
fn js_text(value: &Json) -> String {
    match value {
        Json::Null => "null".to_string(),
        Json::Bool(b) => b.to_string(),
        Json::Num(n) => n.to_js_text(),
        Json::Str(s) => s.clone(),
        Json::Arr(items) => items
            .iter()
            .map(|item| match item {
                Json::Null => String::new(),
                other => js_text(other),
            })
            .collect::<Vec<_>>()
            .join(","),
        Json::Obj(_) => "[object Object]".to_string(),
    }
}

/// `value[0]`: an exception when `value` is `undefined` or `null`, `undefined` (`None`) for what has no first
/// member. A string's first member is its first character.
fn first_of(value: Option<&Json>) -> Result<Option<Json>, Thrown> {
    match value {
        None | Some(Json::Null) => Err(Thrown),
        Some(Json::Arr(items)) => Ok(items.first().cloned()),
        Some(Json::Str(text)) => Ok(text.chars().next().map(|c| Json::Str(c.to_string()))),
        Some(_) => Ok(None),
    }
}

/// `text.substring(0, 19)`, counted in UTF-16 code units like JavaScript.
fn substring_19(text: &str) -> String {
    let units: Vec<u16> = text.encode_utf16().take(19).collect();
    String::from_utf16_lossy(&units)
}

/// `title.toLowerCase().replace(/[^a-z ]/g, '').replaceAll(' ', '-')`.
fn slug_from_title(title: &str) -> String {
    title
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_lowercase() || *c == ' ')
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

/// The language the store-content URL carries when the config store holds none (or an empty one): the TS used
/// `configStore.get('language', '')` and so put an empty segment in the path (`.../api//content/...`).
const DEFAULT_LANGUAGE: &str = "en-US";

/// `configStore.get('language', '')` with the three renames `getExtraFromAPI` applies, and [`DEFAULT_LANGUAGE`] for a
/// profile that stored no language.
fn language(ctx: &LegendaryCtx) -> String {
    let engine = &ctx.launch.engine;
    let stored = row_for_key("store/config")
        .and_then(|row| {
            engine
                .host
                .open_row(
                    row,
                    engine.paths.user_data.join("store").join("config.json"),
                )
                .ok()
        })
        .and_then(|store| store.get("language"));
    let lang = stored.as_ref().map(js_text).unwrap_or_default();
    renamed_language(lang)
}

/// The renames `getExtraFromAPI` applies to a stored language, and [`DEFAULT_LANGUAGE`] for an empty one.
fn renamed_language(lang: String) -> String {
    match lang.as_str() {
        "" => DEFAULT_LANGUAGE.to_string(),
        "pt" => "pt-BR".to_string(),
        "zh_Hans" => "zh-CN".to_string(),
        "es" => "es-ES".to_string(),
        _ => lang,
    }
}

/// `emptyExtraInfo`: what a title with no namespace, an offline app or a failed fetch answers.
pub fn empty_extra_info() -> Json {
    let mut about = Obj::new();
    about.insert_js("description", Json::Str(String::new()));
    about.insert_js("shortDescription", Json::Str(String::new()));
    let mut out = Obj::new();
    out.insert_js("about", Json::Obj(about));
    out.insert_js("reqs", Json::Arr(Vec::new()));
    out.insert_js("storeUrl", Json::Str(String::new()));
    Json::Obj(out)
}

/// What the slug query's first `productHome` mapping gave.
enum Mapping {
    /// The namespace has no such mapping.
    Absent,
    /// Its `pageSlug`, a JSON string.
    Slug(String),
    /// Its `pageSlug` is not a JSON string (a number, object, array, bool, null, or missing): the TS printed its
    /// JavaScript text into the store-content URL (D-52a); it counts as no slug.
    NotText,
}

/// The slug query's answer: the first `productHome` mapping's `pageSlug`, when that is text.
async fn fetch_slug(
    ctx: &LegendaryCtx,
    namespace: &str,
    bounds: &ReadBounds,
) -> Result<Mapping, Fail> {
    let query = query_text(&SLUG_QUERY);
    let response = send_bounded(ctx, graphql_request(&query, namespace), bounds).await?;
    let data = axios_data(&response.body);
    // `result.data.data.Catalog`, then `res.catalogNs.mappings.find(...)`.
    let inner = member(Some(&data), "data")?;
    let catalog = member(inner, "Catalog")?;
    let ns = member(catalog, "catalogNs")?;
    let mappings = member(ns, "mappings")?;
    let Some(Json::Arr(items)) = mappings else {
        // `undefined.find` and `null.find` and a value with no `find` are all a `TypeError`.
        return Err(Fail::Shape);
    };
    for item in items {
        if is_str(member(Some(item), "pageType")?, "productHome") {
            return Ok(match member(Some(item), "pageSlug")? {
                Some(Json::Str(slug)) => Mapping::Slug(slug.clone()),
                _ => Mapping::NotText,
            });
        }
    }
    Ok(Mapping::Absent)
}

/// The slug `getProductSlug` settled on, and whether the store-content API may be asked for it.
struct ProductSlug {
    slug: String,
    /// `false` when the mapping's `pageSlug` was not text: the store-content request is not made (D-52a).
    api: bool,
}

/// `getProductSlug`: the slug the namespace maps to, else the title's own. A failed query logs its category and
/// uses the title; a title that is not a string is the TS's `toLowerCase` of `undefined`, an exception. A `pageSlug`
/// that is not text logs once and uses the title, with no store-content request (D-52a).
async fn product_slug(
    ctx: &LegendaryCtx,
    namespace: &str,
    title: Option<&Json>,
    bounds: &ReadBounds,
) -> Result<ProductSlug, ExtraInfoError> {
    let from_title = |title: Option<&Json>| match title {
        Some(Json::Str(text)) => Ok(slug_from_title(text)),
        _ => Err(ExtraInfoError::Thrown),
    };
    let titled = |api: bool| -> Result<ProductSlug, ExtraInfoError> {
        from_title(title).map(|slug| ProductSlug { slug, api })
    };
    match fetch_slug(ctx, namespace, bounds).await {
        Ok(Mapping::Slug(slug)) => Ok(ProductSlug { slug, api: true }),
        Ok(Mapping::Absent) => match titled(true) {
            Ok(slug) => Ok(slug),
            // The TS's `slugFromTitle` threw inside its `try`, so the error was logged and the call repeated in
            // the `catch`, where it threw again.
            Err(fail) => {
                ctx.log(Level::Error, &Fail::Shape.category());
                Err(fail)
            }
        },
        Ok(Mapping::NotText) => {
            ctx.log(Level::Error, &Fail::Shape.category());
            titled(false)
        }
        Err(Fail::Timeout) => {
            ctx.log(Level::Error, &Fail::Timeout.category());
            Err(ExtraInfoError::Timeout)
        }
        Err(fail) => {
            ctx.log(Level::Error, &fail.category());
            titled(true)
        }
    }
}

/// The product page answer read as the TS reads it: `Ok(None)` when it has no `productHome` page, an error for a
/// page the TS threw on.
fn read_product_page(data: &Json, slug: &str) -> Result<Option<Json>, Fail> {
    // `data?.pages?.find(...)`.
    let pages = match data {
        Json::Obj(fields) => fields.get("pages"),
        _ => None,
    };
    let about = match pages {
        None | Some(Json::Null) => None,
        Some(Json::Arr(items)) => {
            let mut found = None;
            for item in items {
                if is_str(member(Some(item), "type")?, "productHome") {
                    found = Some(item);
                    break;
                }
            }
            found
        }
        // A value with no `find` method.
        Some(_) => return Err(Fail::Shape),
    };
    let Some(about) = about else {
        return Ok(None);
    };
    let page = member(Some(about), "data")?;
    let about_field = member(page, "about")?;
    let systems = member(member(page, "requirements")?, "systems")?;
    let first_system = first_of(systems)?;
    let reqs = member(first_system.as_ref(), "details")?;
    // `meta.releaseDate?.substring(0, 19)`: a value that is not text has no `substring`.
    let release_date = match member(member(page, "meta")?, "releaseDate")? {
        None | Some(Json::Null) => None,
        Some(Json::Str(text)) => Some(Json::Str(substring_19(text))),
        Some(_) => return Err(Fail::Shape),
    };
    // `undefined` fields are absent from the object `JSON.stringify` writes.
    let mut out = Obj::new();
    if let Some(value) = about_field {
        out.insert_js("about", value.clone());
    }
    if let Some(value) = reqs {
        out.insert_js("reqs", value.clone());
    }
    if let Some(value) = release_date {
        out.insert_js("releaseDate", value);
    }
    out.insert_js(
        "storeUrl",
        Json::Str(format!("https://www.epicgames.com/store/product/{slug}")),
    );
    Ok(Some(Json::Obj(out)))
}

/// `slug` as the path of the store-content URL: each `/`-separated segment percent-encoded outside RFC 3986 `pchar`,
/// the slashes kept (an edition slug such as `game/edition` still reaches its page). `None` for a slug with an empty,
/// `.` or `..` segment, which would change the URL's shape (D-52a).
fn encode_slug_path(slug: &str) -> Option<String> {
    let mut out = String::with_capacity(slug.len());
    for (index, segment) in slug.split('/').enumerate() {
        if matches!(segment, "" | "." | "..") {
            return None;
        }
        if index > 0 {
            out.push('/');
        }
        for &byte in segment.as_bytes() {
            // pchar: unreserved, sub-delims, ":" and "@" (a `%` is encoded: the slug is raw text, not yet encoded).
            let plain = byte.is_ascii_alphanumeric()
                || matches!(
                    byte,
                    b'-' | b'.'
                        | b'_'
                        | b'~'
                        | b'!'
                        | b'$'
                        | b'&'
                        | b'\''
                        | b'('
                        | b')'
                        | b'*'
                        | b'+'
                        | b','
                        | b';'
                        | b'='
                        | b':'
                        | b'@'
                );
            if plain {
                out.push(char::from(byte));
            } else {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    Some(out)
}

/// `getExtraFromAPI`: the store-content product page for the slug, in the configured language. A failure is
/// logged (its category) and answers none, as does a slug that cannot be a URL path or a `pageSlug` that was not
/// text (no request is made).
async fn extra_from_api(
    ctx: &LegendaryCtx,
    product: &ProductSlug,
    bounds: &ReadBounds,
) -> Result<Option<Json>, ExtraInfoError> {
    let slug = product.slug.as_str();
    if !product.api {
        return Ok(None);
    }
    let Some(path) = encode_slug_path(slug) else {
        ctx.log(
            Level::Error,
            &format!(
                "Failed to get info from Epic API: {}",
                Fail::Shape.category()
            ),
        );
        return Ok(None);
    };
    let url = format!(
        "https://store-content.ak.epicgames.com/api/{}/content/products/{path}",
        language(ctx)
    );
    let attempt = async {
        // The GameLib User-Agent too: the TS sent none here (D-54, `legendary-extra-store-content-sends-the-gamelib-agent`).
        let response = send_bounded(ctx, axios_client_get(ctx, &url), bounds).await?;
        ctx.log(Level::Info, "Getting Info from Epic API");
        read_product_page(&axios_data(&response.body), slug)
    };
    match attempt.await {
        Ok(found) => Ok(found),
        Err(fail) => {
            ctx.log(
                Level::Error,
                &format!("Failed to get info from Epic API: {}", fail.category()),
            );
            match fail {
                Fail::Timeout => Err(ExtraInfoError::Timeout),
                _ => Ok(None),
            }
        }
    }
}

/// The sandbox answer read as the TS reads it: none for a sandbox with no configuration or no Windows
/// requirements, an error for a shape the TS threw on.
fn read_sandbox(data: &Json, slug: &str) -> Result<Option<Json>, Fail> {
    let product = member(member(Some(data), "data")?, "Product")?;
    let sandbox = member(product, "sandbox")?;
    let configuration = first_of(member(sandbox, "configuration")?)?;
    // `if (!configuration) return null`.
    if !is_truthy(configuration.as_ref()) {
        return Ok(None);
    }
    let configs = member(configuration.as_ref(), "configs")?;
    let requirements = member(member(configs, "technicalRequirements")?, "windows")?;
    if !is_truthy(requirements) {
        return Ok(None);
    }
    let mut about = Obj::new();
    if let Some(description) = member(configs, "shortDescription")? {
        about.insert_js("description", description.clone());
    }
    about.insert_js("shortDescription", Json::Str(String::new()));
    let mut out = Obj::new();
    out.insert_js("about", Json::Obj(about));
    if let Some(reqs) = requirements {
        out.insert_js("reqs", reqs.clone());
    }
    out.insert_js(
        "storeUrl",
        Json::Str(format!("https://www.epicgames.com/store/product/{slug}")),
    );
    Ok(Some(Json::Obj(out)))
}

/// `getExtraFromGraphql`: the sandbox's configuration, the fallback when the product page gave nothing. A failure
/// is logged (its category) and answers none.
async fn extra_from_graphql(
    ctx: &LegendaryCtx,
    namespace: &str,
    slug: &str,
    bounds: &ReadBounds,
) -> Result<Option<Json>, ExtraInfoError> {
    let attempt = async {
        let query = query_text(&SANDBOX_QUERY);
        let response = send_bounded(ctx, graphql_request(&query, namespace), bounds).await?;
        read_sandbox(&axios_data(&response.body), slug)
    };
    match attempt.await {
        Ok(found) => Ok(found),
        Err(fail) => {
            ctx.log(Level::Error, &fail.category());
            match fail {
                Fail::Timeout => Err(ExtraInfoError::Timeout),
                _ => Ok(None),
            }
        }
    }
}

/// `LegendaryGame.getExtraInfo()`: the title's store-page text and requirements, from the `legendary_gameinfo` cache
/// by namespace, else the store-content API (the slug the namespace maps to, or the title's own), else the GraphQL
/// sandbox. An offline app answers the empty info; so does a title with no namespace. A fresh answer is stored.
/// `Err` is what the TS let escape (a title whose metadata the TS threw on, a title that is not text, a store that
/// refused the write).
pub async fn extra_info(ctx: &LegendaryCtx, app_name: &str) -> Result<Json, ExtraInfoError> {
    extra_info_bounded(ctx, app_name, &ReadBounds::DEFAULT).await
}

/// [`extra_info`] with the bounds given (D-51): each store request ends after `bounds.request` and the whole op after
/// `bounds.overall`, both answering [`ExtraInfoError::Timeout`]. The TS had no bound but the HTTP client's default.
pub async fn extra_info_bounded(
    ctx: &LegendaryCtx,
    app_name: &str,
    bounds: &ReadBounds,
) -> Result<Json, ExtraInfoError> {
    match tokio::time::timeout(bounds.overall, extra_info_inner(ctx, app_name, bounds)).await {
        Ok(answer) => answer,
        Err(_) => {
            ctx.log(Level::Error, &Fail::Timeout.category());
            Err(ExtraInfoError::Timeout)
        }
    }
}

async fn extra_info_inner(
    ctx: &LegendaryCtx,
    app_name: &str,
    bounds: &ReadBounds,
) -> Result<Json, ExtraInfoError> {
    // `this.getGameInfo()`: a title not in the account answers an empty object after an error line.
    let info = library::game_info(ctx, app_name, false)?;
    if info.is_none() {
        ctx.log(
            Level::Error,
            &format!(
                "Could not get game info for {app_name}, returning empty object. Something is probably gonna go wrong soon"
            ),
        );
    }
    let namespace = info.as_ref().and_then(|i| i.get("namespace"));
    let Some(namespace) = namespace else {
        return Ok(empty_extra_info());
    };
    let key = js_text(namespace);

    if let Some(cached) = stores::get_game_info(ctx, &key) {
        if is_truthy(Some(&cached)) {
            return Ok(cached);
        }
    }
    if !ctx.launch.engine.is_online() {
        return Ok(empty_extra_info());
    }

    let title = info.as_ref().and_then(|i| i.get("title"));
    let product = product_slug(ctx, &key, title, bounds).await?;

    // Try the API first, it works for most games.
    let mut extra = extra_from_api(ctx, &product, bounds).await?;
    // If the API doesn't work, try graphql.
    if extra.is_none() {
        extra = extra_from_graphql(ctx, &key, &product.slug, bounds).await?;
    }
    match extra {
        Some(data) => {
            stores::set_game_info(ctx, &key, data.clone()).map_err(|_| ExtraInfoError::Thrown)?;
            Ok(data)
        }
        None => {
            ctx.log(Level::Error, "Error Getting Info from Epic API");
            Ok(empty_extra_info())
        }
    }
}

/// `LegendaryLibraryManager.getGameOverride()`: the overrides document, from the `legendary_games_override` cache
/// (seven days) else `heroic.legendary.gl/v1/version.json`, whose `game_overrides` is stored when it is truthy and
/// answered whatever it is (`None` is the TS `undefined`). A failed fetch is a warning (its category) and then an
/// exception, `Err`, as the TS rethrows it.
pub async fn game_override(ctx: &LegendaryCtx) -> Result<Option<Json>, Thrown> {
    if let Some(cached) = stores::get_games_override(ctx) {
        if is_truthy(Some(&cached)) {
            return Ok(Some(cached));
        }
    }
    let attempt = async {
        let response = send(ctx, axios_client_get(ctx, OVERRIDE_URL)).await?;
        let data = axios_data(&response.body);
        // `response.data.game_overrides`: reading it off `null` is a `TypeError`.
        let overrides = member(Some(&data), "game_overrides")?.cloned();
        if let Some(value) = overrides.as_ref().filter(|v| is_truthy(Some(v))) {
            stores::set_games_override(ctx, value.clone()).map_err(|_| Fail::Store)?;
        }
        Ok::<_, Fail>(overrides)
    };
    match attempt.await {
        Ok(overrides) => Ok(overrides),
        Err(fail) => {
            ctx.log(
                Level::Warning,
                &format!("Error fetching Legendary API: {}", fail.category()),
            );
            Err(Thrown)
        }
    }
}

/// Whether `key` is a JavaScript array index (a canonical integer text below 2^32 - 1), which `Object.entries` lists
/// first and in ascending order.
fn array_index(key: &str) -> Option<u32> {
    let n: u32 = key.parse().ok()?;
    (n != u32::MAX && n.to_string() == key).then_some(n)
}

/// `Object.entries(data)` as the TS reads the SDL document: an object's own entries in the order JavaScript lists them,
/// an array's by index and a string's by UTF-16 unit; a number or boolean has none; `null` is a `TypeError`.
fn object_entries(data: &Json) -> Result<Vec<(String, Json)>, Fail> {
    match data {
        Json::Null => Err(Fail::Shape),
        Json::Bool(_) | Json::Num(_) => Ok(Vec::new()),
        Json::Str(text) => Ok(text
            .encode_utf16()
            .enumerate()
            .map(|(i, unit)| (i.to_string(), Json::Str(String::from_utf16_lossy(&[unit]))))
            .collect()),
        Json::Arr(items) => Ok(items
            .iter()
            .enumerate()
            .map(|(i, item)| (i.to_string(), item.clone()))
            .collect()),
        Json::Obj(fields) => {
            let mut indexed: Vec<(u32, String, Json)> = Vec::new();
            let mut named: Vec<(String, Json)> = Vec::new();
            for (key, value) in fields.iter() {
                match array_index(key) {
                    Some(n) => indexed.push((n, key.clone(), value.clone())),
                    None => named.push((key.clone(), value.clone())),
                }
            }
            indexed.sort_by_key(|(n, _, _)| *n);
            Ok(indexed
                .into_iter()
                .map(|(_, key, value)| (key, value))
                .chain(named)
                .collect())
        }
    }
}

/// The SDL list a document makes: `{ name, description, tags }` per entry, the `__required` entry first and marked
/// `required`. An entry that is `null` is a `TypeError` (the destructuring throws); a primitive has none of the three.
fn sdl_list(data: &Json) -> Result<Vec<Json>, Fail> {
    let mut list: Vec<Json> = Vec::new();
    for (key, entry) in object_entries(data)? {
        let fields = |name: &str| match &entry {
            Json::Obj(o) => o.get(name).cloned(),
            _ => None,
        };
        if matches!(entry, Json::Null) {
            return Err(Fail::Shape);
        }
        let mut item = Obj::new();
        for name in ["name", "description", "tags"] {
            if let Some(value) = fields(name) {
                item.insert_js(name, value);
            }
        }
        if key == "__required" {
            item.insert_js("required", Json::Bool(true));
            list.insert(0, Json::Obj(item));
        } else {
            list.push(Json::Obj(item));
        }
    }
    Ok(list)
}

/// Whether a `Content-Type` header is JSON: the media type `application/json` alone or followed by `;` and its
/// parameters (`; charset=utf-8`), whatever its case. The TS compared the whole header with `application/json`, so a
/// real JSON document that named its charset answered an empty list; a media type that merely starts with the text
/// (`application/jsonp`, `application/json-seq`) is not JSON here either.
fn is_json_content_type(content_type: Option<&str>) -> bool {
    content_type.is_some_and(|value| {
        value
            .split(';')
            .next()
            .is_some_and(|media| media.trim().eq_ignore_ascii_case("application/json"))
    })
}

/// `LegendaryLibraryManager.getGameSdl(appName)`: the title's selective-download list from
/// `heroic.legendary.gl/v1/sdl/<app>.json`. The document's content type must be `application/json` (parameters such as
/// a charset allowed), else the answer is empty (with an info line). A failure is a warning (its category) and the
/// answer is empty.
pub async fn game_sdl(ctx: &LegendaryCtx, app_name: &str) -> Vec<Json> {
    let url = format!("https://heroic.legendary.gl/v1/sdl/{app_name}.json");
    let attempt = async {
        let response = send(ctx, axios_client_get(ctx, &url)).await?;
        // axios lowercases header names; the media type is what is compared, so a `; charset=utf-8` is still JSON.
        let content_type = response
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
            .map(|(_, value)| value.as_str());
        if !is_json_content_type(content_type) {
            ctx.log(
                Level::Info,
                &format!("No Selective Download data found for {app_name}"),
            );
            return Ok(Vec::new());
        }
        sdl_list(&axios_data(&response.body))
    };
    match attempt.await {
        Ok(list) => list,
        Err(fail) => {
            ctx.log(
                Level::Warning,
                &format!(
                    "Error fetching Selective Download data for {app_name} {}",
                    fail.category()
                ),
            );
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    /// D-52a: the slug is percent-encoded per path segment outside RFC 3986 `pchar`, a `/` between segments is kept, and a
    /// slug whose segment is empty, `.` or `..` is no path at all.
    #[test]
    fn a_slug_is_encoded_per_segment_and_a_segment_that_changes_the_url_shape_is_refused() {
        let encoded = |slug: &str| encode_slug_path(slug);
        assert_eq!(encoded("oracle-quest"), Some("oracle-quest".to_string()));
        assert_eq!(encoded("my game"), Some("my%20game".to_string()));
        assert_eq!(encoded("game/edition"), Some("game/edition".to_string()));
        assert_eq!(encoded("a?b#c"), Some("a%3Fb%23c".to_string()));
        // A `%` is encoded: an already-encoded slug is encoded again (Epic's slugs are raw text).
        assert_eq!(encoded("a%20b"), Some("a%2520b".to_string()));
        // pchar stays as it is (sub-delims, `:` and `@`), a non-ASCII character is its UTF-8 bytes.
        assert_eq!(
            encoded("a:b@c!$&'()*+,;=~._"),
            Some("a:b@c!$&'()*+,;=~._".to_string())
        );
        assert_eq!(encoded("caf\u{e9}"), Some("caf%C3%A9".to_string()));
        assert_eq!(encoded("a\\b\"c<d>"), Some("a%5Cb%22c%3Cd%3E".to_string()));
        for refused in [
            "", "/", "a/", "/a", "a//b", ".", "..", "../x", "a/./b", "a/..",
        ] {
            assert_eq!(encoded(refused), None, "{refused:?}");
        }
        // `...` and `.hidden` are ordinary segments.
        assert_eq!(encoded("..."), Some("...".to_string()));
    }

    /// The namespace is a value of the request, never part of the query text: a namespace holding a quote, a brace or a
    /// GraphQL comment changes only `variables.ns`, and both queries are the same text whatever it is.
    #[test]
    fn the_namespace_is_a_graphql_variable_and_never_part_of_the_query_text() {
        let hostile = "a\"}) { Catalog } #\\";
        for lines in [&SLUG_QUERY[..], &SANDBOX_QUERY[..]] {
            let query = query_text(lines);
            assert!(query.starts_with("query ($ns: String!) {\n"));
            assert!(query.contains("$ns"));
            assert!(!query.contains("{NS}"));
            let plain = graphql_request(&query, "oracle-ns");
            let injected = graphql_request(&query, hostile);
            let body = |request: &FetchRequest| -> Value {
                serde_json::from_slice(request.body.as_deref().unwrap()).unwrap()
            };
            let (plain, injected) = (body(&plain), body(&injected));
            // The query text is identical, and the namespace is exactly the variable.
            assert_eq!(plain["query"], injected["query"]);
            assert_eq!(plain["query"], json!(query));
            assert_eq!(plain["variables"], json!({ "ns": "oracle-ns" }));
            assert_eq!(injected["variables"], json!({ "ns": hostile }));
            assert!(!injected["query"].as_str().unwrap().contains(hostile));
            assert_eq!(injected.as_object().unwrap().len(), 2);
        }
    }

    #[test]
    fn the_sdl_content_type_is_compared_as_a_media_type() {
        for json in [
            "application/json",
            "application/json; charset=utf-8",
            "application/json;charset=utf-8",
            "Application/JSON ; charset=UTF-8",
        ] {
            assert!(is_json_content_type(Some(json)), "{json}");
        }
        for other in [
            "",
            "text/html; charset=utf-8",
            "application/jsonp",
            "application/json-seq",
            "application/x-json",
            "text/plain; application/json",
        ] {
            assert!(!is_json_content_type(Some(other)), "{other}");
        }
        assert!(!is_json_content_type(None));
    }

    #[test]
    fn a_profile_with_no_language_asks_for_en_us_and_the_renames_still_apply() {
        assert_eq!(renamed_language(String::new()), "en-US");
        assert_eq!(renamed_language("pt".to_string()), "pt-BR");
        assert_eq!(renamed_language("zh_Hans".to_string()), "zh-CN");
        assert_eq!(renamed_language("es".to_string()), "es-ES");
        assert_eq!(renamed_language("fr".to_string()), "fr");
    }
}
