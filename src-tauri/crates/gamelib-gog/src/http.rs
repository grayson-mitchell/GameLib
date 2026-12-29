//! The one HTTP seam GOG's requests go through (Phase 92): `gamelib-info`'s `Http`, re-exported so the crate has no
//! HTTP client of its own, and one request builder per request site of the TypeScript GOG managers
//! (`gog/{user,library,games,presence,redist}.ts`, 14 in all). A builder returns a [`Request`] that is byte for byte
//! what the TS site sent (URL, header set, body, in the recorded order); [`send`] runs it over the context's `http`
//! slot and answers a [`GogHttpError`].
//!
//! A request carries its own URL and an error never does: `HttpError` holds no URL, and [`GogHttpError`] is a fixed
//! category (or a bare status code), so a token in a header, a branch password in a query or a body never reaches a
//! log or an error text. `Request`'s `Debug` writes the method and the URL without its query and nothing else.
//! `Replay`, the recorded-case `Http` of the golden tests, is exported under `testing`.
//!
//! **Which timeout.** The TS sites that go through `axiosClient` (`utils.ts`) get its 10 s timeout and its
//! `User-Agent` (`GameLib/<version> (+<repository>)`); the sites that call bare `axios` have neither, and the TS had
//! no timeout there at all, so a wedged GOG endpoint hung the caller forever. Here they get [`BARE_AXIOS_TIMEOUT`] (the
//! delta `gog-http-bare-axios-bounded`) and no `User-Agent`, which keeps the recorded header set.
//!
//! **Which error.** A request the TS site rejected on a non-2xx status (axios's default `validateStatus`) is
//! [`Accept::Axios2xx`]; `getMetaResponse` accepts 200 and 304 ([`Accept::OkOrNotModified`]). A recorded status of 0 is
//! a request that produced no response, a [`GogHttpError::Network`].

use std::fmt::Write as _;
use std::time::Duration;

use serde::Serialize;

use crate::ctx::GogCtx;

pub use gamelib_info::http::{Http, HttpError, HttpFuture, Method, Request, Response};

#[cfg(feature = "testing")]
pub use gamelib_info::http::Replay;

/// The TS `axiosClient`'s `timeout: 10 * 1000`.
pub const AXIOS_CLIENT_TIMEOUT: Duration = Duration::from_secs(10);

/// The bound on a request the TS made with bare `axios` and so with no timeout (delta `gog-http-bare-axios-bounded`):
/// the user's own sign-in lookup, the library page fetch and the playtime sessions. Long enough for any GOG answer,
/// short enough that a wedged endpoint ends the caller.
pub const BARE_AXIOS_TIMEOUT: Duration = Duration::from_secs(30);

/// The most response bytes a manifest download reads (`responseType: 'arraybuffer'` had no cap in the TS).
pub const META_MAX_BODY: usize = 64 * 1024 * 1024;

const REPOSITORY: &str = "(+https://github.com/grayson-mitchell/GameLib)";

/// Which statuses a request treats as an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accept {
    /// Any 2xx (axios's default `validateStatus`).
    Axios2xx,
    /// 200 or 304 (`getMetaResponse`'s `validateStatus`).
    OkOrNotModified,
}

impl Accept {
    fn accepts(self, status: u16) -> bool {
        match self {
            Accept::Axios2xx => (200..300).contains(&status),
            Accept::OkOrNotModified => status == 200 || status == 304,
        }
    }
}

/// Why a request produced no usable answer. A fixed category or a bare status code: never a URL, a header, a body or
/// a transport message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GogHttpError {
    Timeout,
    /// No response (a refused or dropped connection, a TLS failure, DNS).
    Network,
    TooLarge,
    Cancelled,
    /// A response whose status the request did not accept.
    Status(u16),
}

impl std::fmt::Display for GogHttpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GogHttpError::Timeout => f.write_str("timeout"),
            GogHttpError::Network => f.write_str("network error"),
            GogHttpError::TooLarge => f.write_str("response too large"),
            GogHttpError::Cancelled => f.write_str("cancelled"),
            GogHttpError::Status(code) => write!(f, "status {code}"),
        }
    }
}

impl std::error::Error for GogHttpError {}

impl GogHttpError {
    /// The text axios's error carried (`error.message`), as far as the TS logged or compared it. Fixed categories only.
    pub fn axios_message(&self) -> String {
        match self {
            GogHttpError::Timeout => {
                format!("timeout of {}ms exceeded", AXIOS_CLIENT_TIMEOUT.as_millis())
            }
            GogHttpError::Network => "Network Error".to_string(),
            GogHttpError::TooLarge => format!(
                "maxContentLength size of {} exceeded",
                gamelib_info::http::DEFAULT_MAX_BODY
            ),
            GogHttpError::Cancelled => "canceled".to_string(),
            GogHttpError::Status(code) => format!("Request failed with status code {code}"),
        }
    }

    /// The HTTP status the answer had, when there was one (`error.response?.status`).
    pub fn status(&self) -> Option<u16> {
        match self {
            GogHttpError::Status(code) => Some(*code),
            _ => None,
        }
    }
}

impl From<HttpError> for GogHttpError {
    fn from(error: HttpError) -> GogHttpError {
        match error {
            HttpError::Timeout => GogHttpError::Timeout,
            HttpError::Network(_) => GogHttpError::Network,
            HttpError::TooLarge => GogHttpError::TooLarge,
            HttpError::Cancelled => GogHttpError::Cancelled,
        }
    }
}

/// Runs `request` over the context's `http` slot. The caller's op holds the shutdown registrant (`guarded`) and races
/// its token, so a request in flight when the app exits is dropped with the op. A status the request does not
/// [`Accept`] is [`GogHttpError::Status`]; a status of 0 (a recorded request that got no response) is
/// [`GogHttpError::Network`].
pub async fn send(
    ctx: &GogCtx,
    request: Request,
    accept: Accept,
) -> Result<Response, GogHttpError> {
    let response = ctx.http().send(request).await?;
    if response.status == 0 {
        return Err(GogHttpError::Network);
    }
    if accept.accepts(response.status) {
        Ok(response)
    } else {
        Err(GogHttpError::Status(response.status))
    }
}

// ---------------------------------------------------------------------------------------------------------
// Encoding
// ---------------------------------------------------------------------------------------------------------

/// JavaScript's `encodeURIComponent`: everything but `A-Z a-z 0-9 - _ . ! ~ * ' ( )` is `%XX` over its UTF-8 bytes.
pub fn encode_uri_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => out.push(char::from(byte)),
            _ => {
                let _ = write!(out, "%{byte:02X}");
            }
        }
    }
    out
}

/// One `URLSearchParams` value as `searchParams.set` writes it (the `application/x-www-form-urlencoded` serializer):
/// everything but `A-Z a-z 0-9 * - . _` is `%XX`, and a space is `+`.
fn search_param(text: &str) -> String {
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

/// `GameLib/<version> (+<repository>)`: the `User-Agent` of every `axiosClient` request.
pub fn gamelib_user_agent(ctx: &GogCtx) -> String {
    format!("GameLib/{} {REPOSITORY}", ctx.launch.info.app_version)
}

/// A GET through `axiosClient`: its `User-Agent` and 10 s timeout.
fn client_get(ctx: &GogCtx, url: String) -> Request {
    Request::get(url, AXIOS_CLIENT_TIMEOUT).header("User-Agent", &gamelib_user_agent(ctx))
}

/// A GET through bare `axios`: no `User-Agent`, the bound of [`BARE_AXIOS_TIMEOUT`].
fn bare_get(url: String) -> Request {
    Request::get(url, BARE_AXIOS_TIMEOUT)
}

fn bearer(token: &str) -> String {
    format!("Bearer {token}")
}

// ---------------------------------------------------------------------------------------------------------
// The 14 request sites
// ---------------------------------------------------------------------------------------------------------

/// `GOGUser.getUserDetails` (user.ts 267): `GET users.gog.com/users/<encoded id>`, bare `axios`, with the
/// `HeroicGamesLauncher/<app version>` agent the site writes by hand.
pub fn users_request(user_id: &str, access_token: &str, app_version: &str) -> Request {
    bare_get(format!(
        "https://users.gog.com/users/{}",
        encode_uri_component(user_id)
    ))
    .header("Authorization", &bearer(access_token))
    .header("User-Agent", &format!("HeroicGamesLauncher/{app_version}"))
}

/// `getGalaxyLibrary` (library.ts 426): one page of `GET galaxy-library.gog.com/users/<id>/releases`, bare `axios`.
pub fn galaxy_releases_request(
    user_id: &str,
    access_token: &str,
    page_token: Option<&str>,
) -> Request {
    let mut url = format!(
        "https://galaxy-library.gog.com/users/{}/releases",
        encode_uri_component(user_id)
    );
    if let Some(token) = page_token {
        url.push_str("?page_token=");
        url.push_str(&search_param(token));
    }
    bare_get(url).header("Authorization", &bearer(access_token))
}

/// `getGamesData`'s sibling `getGamesdbData` (library.ts 1614): `GET gamesdb.gog.com/platforms/<store>/
/// external_releases/<id>` with the cached etag, the library certificate and the token, in the order the TS spreads
/// them. `axiosClient`.
pub fn gamesdb_request(
    ctx: &GogCtx,
    store: &str,
    game_id: &str,
    etag: Option<&str>,
    certificate: Option<&str>,
    access_token: Option<&str>,
) -> Request {
    let mut request = client_get(
        ctx,
        format!(
            "https://gamesdb.gog.com/platforms/{}/external_releases/{}",
            encode_uri_component(store),
            encode_uri_component(game_id)
        ),
    );
    if let Some(etag) = etag.filter(|e| !e.is_empty()) {
        request = request.header("If-None-Match", etag);
    }
    if let Some(certificate) = certificate.filter(|c| !c.is_empty()) {
        request = request.header("X-GOG-Library-Cert", certificate);
    }
    if let Some(token) = access_token.filter(|t| !t.is_empty()) {
        request = request.header("Authorization", &bearer(token));
    }
    request
}

/// `getSaveSyncLocation` (library.ts 387): `GET remote-config.gog.com/components/galaxy_client/clients/<id>?
/// component_version=2.0.45`. `axiosClient`.
pub fn remote_config_request(ctx: &GogCtx, client_id: &str) -> Request {
    client_get(
        ctx,
        format!(
            "https://remote-config.gog.com/components/galaxy_client/clients/{}?component_version=2.0.45",
            encode_uri_component(client_id)
        ),
    )
}

/// `getBuilds` (library.ts 1257): `GET content-system.gog.com/products/<id>/os/<platform>/builds?generation=2&
/// _version=2`, plus `&password=` for a private branch, with the token when there is one. `axiosClient`.
pub fn builds_request(
    ctx: &GogCtx,
    app_name: &str,
    platform: &str,
    password: Option<&str>,
    access_token: Option<&str>,
) -> Request {
    let mut url = format!(
        "https://content-system.gog.com/products/{}/os/{}/builds?generation=2&_version=2",
        encode_uri_component(app_name),
        encode_uri_component(platform)
    );
    if let Some(password) = password.filter(|p| !p.is_empty()) {
        url.push_str("&password=");
        url.push_str(&search_param(password));
    }
    let mut request = client_get(ctx, url);
    if let Some(token) = access_token.filter(|t| !t.is_empty()) {
        request = request.header("Authorization", &bearer(token));
    }
    request
}

/// The manifest request of `getMetaResponse` (library.ts 1292) and of the import path (library.ts 205): `GET` of the
/// URL a build lists, with `If-None-Match` when the caller has an etag. `axiosClient`; the body is a manifest, so the
/// cap is [`META_MAX_BODY`].
pub fn meta_request(ctx: &GogCtx, url: &str, etag: Option<&str>) -> Request {
    let mut request = client_get(ctx, url.to_string()).max_body(META_MAX_BODY);
    if let Some(etag) = etag.filter(|e| !e.is_empty()) {
        request = request.header("If-None-Match", etag);
    }
    request
}

/// `getProductApi` (library.ts 1665): `GET api.gog.com/products/<id>?locale=<language>[&expand=<a,b>]`, with the token
/// when there is one. `axiosClient`.
pub fn product_request(
    ctx: &GogCtx,
    app_name: &str,
    locale: &str,
    expand: &[&str],
    access_token: Option<&str>,
) -> Request {
    let mut url = format!(
        "https://api.gog.com/products/{}?locale={}",
        encode_uri_component(app_name),
        search_param(locale)
    );
    if !expand.is_empty() {
        url.push_str("&expand=");
        url.push_str(&search_param(&expand.join(",")));
    }
    let mut request = client_get(ctx, url);
    if let Some(token) = access_token.filter(|t| !t.is_empty()) {
        request = request.header("Authorization", &bearer(token));
    }
    request
}

/// The products the signed-in user owns: `GET embed.gog.com/user/data/games`, the request gogdl's `does_user_own` makes.
pub fn owned_products_request(ctx: &GogCtx, access_token: Option<&str>) -> Request {
    let mut request = client_get(ctx, "https://embed.gog.com/user/data/games".to_string());
    if let Some(token) = access_token.filter(|t| !t.is_empty()) {
        request = request.header("Authorization", &bearer(token));
    }
    request
}

/// `getGamesData` (library.ts 1401): `GET api.gog.com/v2/games/<id>?locale=<lang or en-US>`. The locale is encoded as
/// a search-param value. `axiosClient`.
pub fn games_v2_request(ctx: &GogCtx, app_name: &str, lang: Option<&str>) -> Request {
    let lang = lang.filter(|l| !l.is_empty()).unwrap_or("en-US");
    client_get(
        ctx,
        format!(
            "https://api.gog.com/v2/games/{}?locale={}",
            encode_uri_component(app_name),
            search_param(lang)
        ),
    )
}

/// The redist repository check (redist.ts 78): `GET content-system.gog.com/dependencies/repository?generation=2`.
/// `axiosClient`.
pub fn redist_repository_request(ctx: &GogCtx) -> Request {
    client_get(
        ctx,
        "https://content-system.gog.com/dependencies/repository?generation=2".to_string(),
    )
}

/// `getAchievements` (games.ts 215): `GET gameplay.gog.com/clients/<id>/users/<id>/achievements` with the token and
/// the `X-Gog-Lc` language. `axiosClient`.
pub fn achievements_request(
    ctx: &GogCtx,
    app_id: &str,
    user_id: &str,
    access_token: &str,
    lang: &str,
) -> Request {
    client_get(
        ctx,
        format!(
            "https://gameplay.gog.com/clients/{}/users/{}/achievements",
            encode_uri_component(app_id),
            encode_uri_component(user_id)
        ),
    )
    .header("Authorization", &bearer(access_token))
    .header("X-Gog-Lc", lang)
}

/// `getGOGPlaytime` (games.ts 1852): `GET gameplay.gog.com/games/<id>/users/<galaxy id>/sessions`, bare `axios`.
pub fn sessions_get_request(app_id: &str, galaxy_user_id: &str, access_token: &str) -> Request {
    bare_get(format!(
        "https://gameplay.gog.com/games/{}/users/{}/sessions",
        encode_uri_component(app_id),
        encode_uri_component(galaxy_user_id)
    ))
    .header("Authorization", &bearer(access_token))
}

/// `postPlaytimeSession` (library.ts 317): `POST gameplay.gog.com/games/<id>/users/<galaxy id>/sessions` with the JSON
/// body `{"session_date":..,"time":..}`, bare `axios`. The two numbers are written as the caller has them.
pub fn sessions_post_request(
    app_id: &str,
    galaxy_user_id: &str,
    access_token: &str,
    session_date: &serde_json::Number,
    time: &serde_json::Number,
) -> Request {
    Request::new(
        Method::Post,
        format!(
            "https://gameplay.gog.com/games/{}/users/{}/sessions",
            encode_uri_component(app_id),
            encode_uri_component(galaxy_user_id)
        ),
        BARE_AXIOS_TIMEOUT,
    )
    .header("Authorization", &bearer(access_token))
    .header("Content-Type", "application/json")
    .body(format!("{{\"session_date\":{session_date},\"time\":{time}}}").into_bytes())
}

/// The presence payload (presence.ts 72), keys in the TS object's order. `game_id` is left out when no game runs.
#[derive(Debug, Clone, Serialize)]
pub struct PresencePayload<'a> {
    pub application_type: &'a str,
    pub force_update: bool,
    pub presence: &'a str,
    pub version: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game_id: Option<&'a str>,
}

impl<'a> PresencePayload<'a> {
    /// The online payload `setPresence` posts.
    pub fn online(version: &'a str, game_id: Option<&'a str>) -> PresencePayload<'a> {
        PresencePayload {
            application_type: "GameLib",
            force_update: false,
            presence: "online",
            version,
            game_id: game_id.filter(|g| !g.is_empty()),
        }
    }
}

/// `setPresence` (presence.ts 84): `POST presence.gog.com/users/<id>/status` with the JSON payload. `axiosClient`.
pub fn presence_post_request(
    ctx: &GogCtx,
    user_id: &str,
    access_token: &str,
    payload: &PresencePayload<'_>,
) -> Request {
    let body = serde_json::to_vec(payload).unwrap_or_default();
    Request::new(
        Method::Post,
        format!(
            "https://presence.gog.com/users/{}/status",
            encode_uri_component(user_id)
        ),
        AXIOS_CLIENT_TIMEOUT,
    )
    .header("User-Agent", &gamelib_user_agent(ctx))
    .header("Authorization", &bearer(access_token))
    .header("Content-Type", "application/json")
    .body(body)
}

/// `deletePresence` (presence.ts 163): `DELETE presence.gog.com/users/<id>/status`. `axiosClient`.
pub fn presence_delete_request(ctx: &GogCtx, user_id: &str, access_token: &str) -> Request {
    Request::new(
        Method::Delete,
        format!(
            "https://presence.gog.com/users/{}/status",
            encode_uri_component(user_id)
        ),
        AXIOS_CLIENT_TIMEOUT,
    )
    .header("User-Agent", &gamelib_user_agent(ctx))
    .header("Authorization", &bearer(access_token))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_uri_component_matches_javascript() {
        assert_eq!(
            encode_uri_component("abc-_.!~*'()XYZ019"),
            "abc-_.!~*'()XYZ019"
        );
        assert_eq!(encode_uri_component("a b/c?d=e&f"), "a%20b%2Fc%3Fd%3De%26f");
        assert_eq!(encode_uri_component("<USER_ID>"), "%3CUSER_ID%3E");
        assert_eq!(encode_uri_component("é"), "%C3%A9");
    }

    #[test]
    fn search_params_encode_as_url_search_params_does() {
        assert_eq!(search_param("a b"), "a+b");
        assert_eq!(search_param("a,b"), "a%2Cb");
        assert_eq!(search_param("x~y!'()"), "x%7Ey%21%27%28%29");
        assert_eq!(search_param("A-z_0.9*"), "A-z_0.9*");
    }

    #[test]
    fn accept_sets_name_their_statuses() {
        assert!(Accept::Axios2xx.accepts(200) && Accept::Axios2xx.accepts(204));
        assert!(!Accept::Axios2xx.accepts(304) && !Accept::Axios2xx.accepts(404));
        assert!(Accept::OkOrNotModified.accepts(200) && Accept::OkOrNotModified.accepts(304));
        assert!(!Accept::OkOrNotModified.accepts(204));
    }

    #[test]
    fn the_session_body_keeps_its_key_order_and_number_spelling() {
        let request = sessions_post_request(
            "1",
            "2",
            "t",
            &serde_json::Number::from(1796989800u64),
            &serde_json::Number::from(2u64),
        );
        assert_eq!(
            request.body.as_deref(),
            Some(&b"{\"session_date\":1796989800,\"time\":2}"[..])
        );
    }

    #[test]
    fn the_presence_payload_omits_an_empty_game_and_keeps_the_ts_key_order() {
        let none = serde_json::to_string(&PresencePayload::online("1.2.3", None)).unwrap();
        assert_eq!(
            none,
            "{\"application_type\":\"GameLib\",\"force_update\":false,\"presence\":\"online\",\"version\":\"1.2.3\"}"
        );
        let empty = serde_json::to_string(&PresencePayload::online("1.2.3", Some(""))).unwrap();
        assert_eq!(empty, none);
        let game = serde_json::to_string(&PresencePayload::online("1.2.3", Some("77"))).unwrap();
        assert!(
            game.ends_with("\"version\":\"1.2.3\",\"game_id\":\"77\"}"),
            "{game}"
        );
    }
}
