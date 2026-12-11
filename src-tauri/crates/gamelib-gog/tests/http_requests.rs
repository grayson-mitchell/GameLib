//! The 14 GOG request builders against their recordings (92-14, D-05, D-10, T-92-67).
//!
//! Every request a golden case recorded (`.http[]` of every `golden/*` family) and every exchange of the real
//! `recorded/real/library-refresh` case is classified by method, host and path template into exactly one builder,
//! rebuilt by that builder from the values the recording holds, sent through [`send`] over a `Replay` of just that
//! exchange, and the replay's `finish()` must pass: method, host, path, the query pairs in order, the body and every
//! pinned header agree with the TS request. A recorded request no builder claims fails naming its method, host and
//! path template only (never a query, header or id). Each builder is either recorded here or named in `UNRECORDED`.
//!
//! The TS source is scanned too (comments stripped): every GOG request URL in `storeManagers/gog/*.ts` starts with
//! one builder's prefix, every prefix is found, and the count of `axios`/`axiosClient` call sites is the one the
//! builders cover.
//!
//! `GogHttpError` and a builder's `Debug` hold no URL, token, header or body, whatever the transport said.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use common::Rig;
use gamelib_gog::ctx::GogCtx;
use gamelib_gog::http::{
    achievements_request, builds_request, galaxy_releases_request, games_v2_request,
    gamesdb_request, meta_request, presence_delete_request, presence_post_request, product_request,
    redist_repository_request, remote_config_request, send, sessions_get_request,
    sessions_post_request, users_request, Accept, GogHttpError, Http, HttpError, HttpFuture,
    PresencePayload, Replay, Request, Response, BARE_AXIOS_TIMEOUT,
};
use gamelib_gog::testing::{assert_floor, fixtures_root, golden_cases};
use serde_json::Value;

/// Every recorded request (golden `.http[]` and the real library-refresh exchanges), measured.
const HTTP_SWEEP_FLOOR: usize = 237;
/// Builders no recording exercises. Each must really have none.
const UNRECORDED: &[&str] = &[];

// ---------------------------------------------------------------------------------------------------------
// A recorded URL, read by hand (this crate has no `url` dependency of its own)
// ---------------------------------------------------------------------------------------------------------

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' && at + 2 < bytes.len() {
            if let Ok(byte) = u8::from_str_radix(&text[at + 1..at + 3], 16) {
                out.push(byte);
                at += 3;
                continue;
            }
        }
        out.push(if bytes[at] == b'+' { b' ' } else { bytes[at] });
        at += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A recorded request, read for classification and for the values a builder is given.
struct Recorded {
    method: String,
    url: String,
    host: String,
    /// The path segments, percent-decoded.
    segs: Vec<String>,
    query: Vec<(String, String)>,
    headers: BTreeMap<String, String>,
    body: Option<String>,
}

impl Recorded {
    fn of(request: &Value) -> Recorded {
        let method = request["method"].as_str().unwrap_or_default().to_string();
        let url = request["url"].as_str().unwrap_or_default().to_string();
        let rest = url.strip_prefix("https://").unwrap_or(&url);
        let (before_query, query_text) = rest.split_once('?').unwrap_or((rest, ""));
        let (host, path) = before_query.split_once('/').unwrap_or((before_query, ""));
        Recorded {
            method,
            host: host.to_string(),
            segs: path.split('/').map(percent_decode).collect(),
            query: query_text
                .split('&')
                .filter(|p| !p.is_empty())
                .map(|pair| {
                    let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
                    (percent_decode(k), percent_decode(v))
                })
                .collect(),
            headers: request["headers"]
                .as_object()
                .map(|h| {
                    h.iter()
                        .map(|(k, v)| {
                            (
                                k.to_ascii_lowercase(),
                                v.as_str().unwrap_or_default().to_string(),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default(),
            body: request["body"].as_str().map(str::to_string),
            url,
        }
    }

    fn seg(&self, at: usize) -> &str {
        self.segs.get(at).map_or("", String::as_str)
    }

    fn param(&self, name: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }

    /// `GET host/segment/<ID>/segment`: the words of the path kept, anything with a digit or a bracket an `<ID>`.
    fn template(&self) -> String {
        let path: Vec<String> = self
            .segs
            .iter()
            .map(|s| {
                if s.chars()
                    .all(|c| c.is_ascii_lowercase() || c == '_' || c == '-')
                {
                    s.clone()
                } else {
                    "<ID>".to_string()
                }
            })
            .collect();
        format!("{} {}/{}", self.method, self.host, path.join("/"))
    }

    /// The path shape: `[a, *, b]`, a `*` standing for any one segment.
    fn path_is(&self, shape: &[&str]) -> bool {
        self.segs.len() == shape.len()
            && shape
                .iter()
                .zip(&self.segs)
                .all(|(want, got)| *want == "*" || want == got)
    }
}

// ---------------------------------------------------------------------------------------------------------
// The builder table
// ---------------------------------------------------------------------------------------------------------

const TOKEN: &str = "tok-REPLAYED-1";

struct Site {
    name: &'static str,
    /// The URL prefix the TS template starts with (the scan below checks it is in the TS source).
    prefix: &'static str,
    matches: fn(&Recorded) -> bool,
    build: fn(&GogCtx, &Recorded) -> Request,
}

fn is(r: &Recorded, method: &str, host: &str, shape: &[&str]) -> bool {
    r.method == method && r.host == host && r.path_is(shape)
}

fn token_if_pinned(r: &Recorded) -> Option<&'static str> {
    r.header("authorization").map(|_| TOKEN)
}

const CDN_HOSTS: [&str; 3] = [
    "gog-cdn.gcdn.co",
    "gog-cdn-fastly.gog.com",
    "cdn.gog.invalid",
];

fn sites() -> Vec<Site> {
    vec![
        Site {
            name: "users",
            prefix: "https://users.gog.com/users/",
            matches: |r| is(r, "GET", "users.gog.com", &["users", "*"]),
            build: |_, r| {
                let version = r
                    .header("user-agent")
                    .and_then(|ua| ua.strip_prefix("HeroicGamesLauncher/"))
                    .unwrap_or("0.0.0");
                users_request(r.seg(1), TOKEN, version)
            },
        },
        Site {
            name: "galaxy_releases",
            prefix: "https://galaxy-library.gog.com/users/",
            matches: |r| {
                is(
                    r,
                    "GET",
                    "galaxy-library.gog.com",
                    &["users", "*", "releases"],
                )
            },
            build: |_, r| galaxy_releases_request(r.seg(1), TOKEN, r.param("page_token")),
        },
        Site {
            name: "gamesdb",
            prefix: "https://gamesdb.gog.com/platforms/",
            matches: |r| {
                is(
                    r,
                    "GET",
                    "gamesdb.gog.com",
                    &["platforms", "*", "external_releases", "*"],
                )
            },
            build: |ctx, r| {
                gamesdb_request(
                    ctx,
                    r.seg(1),
                    r.seg(3),
                    None,
                    r.header("x-gog-library-cert"),
                    token_if_pinned(r),
                )
            },
        },
        Site {
            name: "remote_config",
            prefix: "https://remote-config.gog.com/components/galaxy_client/clients/",
            matches: |r| {
                is(
                    r,
                    "GET",
                    "remote-config.gog.com",
                    &["components", "galaxy_client", "clients", "*"],
                )
            },
            build: |ctx, r| remote_config_request(ctx, r.seg(3)),
        },
        Site {
            name: "builds",
            prefix: "https://content-system.gog.com/products/",
            matches: |r| {
                is(
                    r,
                    "GET",
                    "content-system.gog.com",
                    &["products", "*", "os", "*", "builds"],
                )
            },
            build: |ctx, r| {
                builds_request(
                    ctx,
                    r.seg(1),
                    r.seg(3),
                    r.param("password").map(|_| "pw-REPLAYED-2"),
                    token_if_pinned(r),
                )
            },
        },
        Site {
            name: "meta",
            prefix: "",
            matches: |r| r.method == "GET" && CDN_HOSTS.contains(&r.host.as_str()),
            build: |ctx, r| meta_request(ctx, &r.url, None),
        },
        Site {
            name: "products",
            prefix: "https://api.gog.com/products/",
            matches: |r| is(r, "GET", "api.gog.com", &["products", "*"]),
            build: |ctx, r| {
                let expand: Vec<&str> = r
                    .param("expand")
                    .map(|e| e.split(',').collect())
                    .unwrap_or_default();
                product_request(
                    ctx,
                    r.seg(1),
                    r.param("locale").unwrap_or("en"),
                    &expand,
                    token_if_pinned(r),
                )
            },
        },
        Site {
            name: "games_v2",
            prefix: "https://api.gog.com/v2/games/",
            matches: |r| is(r, "GET", "api.gog.com", &["v2", "games", "*"]),
            build: |ctx, r| games_v2_request(ctx, r.seg(2), r.param("locale")),
        },
        Site {
            name: "redist_repository",
            prefix: "https://content-system.gog.com/dependencies/repository",
            matches: |r| {
                is(
                    r,
                    "GET",
                    "content-system.gog.com",
                    &["dependencies", "repository"],
                )
            },
            build: |ctx, _| redist_repository_request(ctx),
        },
        Site {
            name: "achievements",
            prefix: "https://gameplay.gog.com/clients/",
            matches: |r| {
                is(
                    r,
                    "GET",
                    "gameplay.gog.com",
                    &["clients", "*", "users", "*", "achievements"],
                )
            },
            build: |ctx, r| achievements_request(ctx, r.seg(1), r.seg(3), TOKEN, "en-US"),
        },
        Site {
            name: "sessions_get",
            prefix: "https://gameplay.gog.com/games/",
            matches: |r| {
                is(
                    r,
                    "GET",
                    "gameplay.gog.com",
                    &["games", "*", "users", "*", "sessions"],
                )
            },
            build: |_, r| sessions_get_request(r.seg(1), r.seg(3), TOKEN),
        },
        Site {
            name: "sessions_post",
            prefix: "https://gameplay.gog.com/games/",
            matches: |r| {
                is(
                    r,
                    "POST",
                    "gameplay.gog.com",
                    &["games", "*", "users", "*", "sessions"],
                )
            },
            build: |_, r| {
                let body: Value = serde_json::from_str(r.body.as_deref().unwrap_or("{}")).unwrap();
                let number = |key: &str| match &body[key] {
                    Value::Number(n) => n.clone(),
                    other => panic!("{key} is {other}"),
                };
                sessions_post_request(
                    r.seg(1),
                    r.seg(3),
                    TOKEN,
                    &number("session_date"),
                    &number("time"),
                )
            },
        },
        Site {
            name: "presence_post",
            prefix: "https://presence.gog.com/users/",
            matches: |r| is(r, "POST", "presence.gog.com", &["users", "*", "status"]),
            build: |ctx, r| {
                let body: Value = serde_json::from_str(r.body.as_deref().unwrap_or("{}")).unwrap();
                let payload = PresencePayload::online(
                    body["version"].as_str().unwrap_or_default(),
                    body["game_id"].as_str(),
                );
                presence_post_request(ctx, r.seg(1), TOKEN, &payload)
            },
        },
        Site {
            name: "presence_delete",
            prefix: "https://presence.gog.com/users/",
            matches: |r| is(r, "DELETE", "presence.gog.com", &["users", "*", "status"]),
            build: |ctx, r| presence_delete_request(ctx, r.seg(1), TOKEN),
        },
    ]
}

/// The builder that claims `recorded`: exactly one, else an error naming method, host and path template.
fn claim<'a>(sites: &'a [Site], recorded: &Recorded) -> Result<&'a Site, String> {
    let claimed: Vec<&Site> = sites.iter().filter(|s| (s.matches)(recorded)).collect();
    match claimed.as_slice() {
        [one] => Ok(one),
        [] => Err(format!("no builder claims {}", recorded.template())),
        many => Err(format!(
            "{} builders claim {}: {}",
            many.len(),
            recorded.template(),
            many.iter().map(|s| s.name).collect::<Vec<_>>().join(", ")
        )),
    }
}

// ---------------------------------------------------------------------------------------------------------
// The sweep
// ---------------------------------------------------------------------------------------------------------

/// Every recorded request as `(origin, request JSON, the exchange JSON it came in)`.
fn golden_requests() -> Vec<(String, Value)> {
    let mut slices: Vec<String> = std::fs::read_dir(fixtures_root().join("golden"))
        .expect("golden lists")
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    slices.sort();
    let mut out = Vec::new();
    for slice in slices {
        for (name, case) in golden_cases(&slice) {
            for exchange in case["http"].as_array().into_iter().flatten() {
                out.push((format!("{slice}/{name}"), exchange.clone()));
            }
        }
    }
    out
}

/// One exchange, replayed alone through `send`; `Ok(site name)` when the recorded twin matched.
async fn replay_one(
    ctx: &GogCtx,
    sites: &[Site],
    origin: &str,
    exchange: &Value,
    dir: &Path,
) -> Result<&'static str, String> {
    let recorded = Recorded::of(&exchange["request"]);
    let site = claim(sites, &recorded).map_err(|e| format!("{origin}: {e}"))?;
    let mut alone = exchange.clone();
    if let Some(response) = alone["response"].as_object_mut() {
        response.remove("bodyFile");
    }
    std::fs::write(
        dir.join("exchanges.json"),
        serde_json::to_vec(&Value::Array(vec![alone])).unwrap(),
    )
    .map_err(|e| e.to_string())?;
    let replay = Arc::new(Replay::from_case(dir)?);
    let ctx = ctx.clone().with_http(replay.clone());
    let request = (site.build)(&ctx, &recorded);
    let _ = send(&ctx, request, Accept::Axios2xx).await;
    replay
        .finish()
        .map_err(|e| format!("{origin}: {} ({}): {e}", recorded.template(), site.name))?;
    Ok(site.name)
}

/// The real `recorded/real/library-refresh` case, replayed whole through one `Replay` in recorded order.
///
/// The case was captured by `meta/captureGogTranscripts.ts` with its own `fetch`, so it records the headers that script
/// sent (the token and the library certificate) and no `User-Agent`; the app's `axiosClient` sends one, and the golden
/// family pins it. The copy this replays gets the builder's own agent written in for the `axiosClient` sites, so the
/// real recording still pins the method, host, path, query, token and certificate, and the real response bodies come
/// back through `send`.
async fn replay_real_library_refresh(
    ctx: &GogCtx,
    sites: &[Site],
) -> Result<Vec<&'static str>, String> {
    let dir = fixtures_root()
        .join("recorded")
        .join("real")
        .join("library-refresh");
    let mut exchanges: Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join("exchanges.json")).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    // Fill in the agent the capture script did not send, where the builder sends one.
    for exchange in exchanges
        .as_array_mut()
        .ok_or("exchanges.json is not a list")?
    {
        let recorded = Recorded::of(&exchange["request"]);
        let site = claim(sites, &recorded).map_err(|e| format!("library-refresh: {e}"))?;
        let built = (site.build)(ctx, &recorded);
        if let Some((_, agent)) = built
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
        {
            exchange["request"]["headers"]["user-agent"] = agent.clone().into();
        }
    }
    let copy = tempfile::tempdir().map_err(|e| e.to_string())?;
    for entry in std::fs::read_dir(&dir).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        std::fs::copy(&path, copy.path().join(path.file_name().unwrap()))
            .map_err(|e| e.to_string())?;
    }
    std::fs::write(
        copy.path().join("exchanges.json"),
        serde_json::to_vec(&exchanges).unwrap(),
    )
    .map_err(|e| e.to_string())?;
    let replay = Arc::new(Replay::from_case(copy.path())?);
    let ctx = ctx.clone().with_http(replay.clone());
    let mut names = Vec::new();
    for exchange in exchanges.as_array().into_iter().flatten() {
        let recorded = Recorded::of(&exchange["request"]);
        let site = claim(sites, &recorded).map_err(|e| format!("library-refresh: {e}"))?;
        let request = (site.build)(&ctx, &recorded);
        let answer = send(&ctx, request, Accept::Axios2xx)
            .await
            .map_err(|e| format!("library-refresh: {} answered {e}", recorded.template()))?;
        if answer.status != 200 || answer.body.is_empty() {
            return Err(format!(
                "library-refresh: {} had no body",
                recorded.template()
            ));
        }
        names.push(site.name);
    }
    replay
        .finish()
        .map_err(|e| format!("library-refresh: {e}"))?;
    Ok(names)
}

#[tokio::test]
async fn every_recorded_request_is_a_builders_request() {
    let rig = Rig::new();
    let sites = sites();
    let dir = tempfile::tempdir().unwrap();
    let mut per_site: BTreeMap<&str, usize> = sites.iter().map(|s| (s.name, 0)).collect();
    let mut compared = 0;
    for (origin, exchange) in golden_requests() {
        let name = replay_one(&rig.ctx, &sites, &origin, &exchange, dir.path())
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        *per_site.get_mut(name).unwrap() += 1;
        compared += 1;
    }
    for name in replay_real_library_refresh(&rig.ctx, &sites)
        .await
        .unwrap_or_else(|e| panic!("{e}"))
    {
        *per_site.get_mut(name).unwrap() += 1;
        compared += 1;
    }
    assert_floor("http requests", compared, HTTP_SWEEP_FLOOR);
    assert_eq!(
        compared, HTTP_SWEEP_FLOOR,
        "the floor is the measured count"
    );

    for (name, count) in &per_site {
        let unrecorded = UNRECORDED.contains(name);
        assert!(
            (*count > 0) != unrecorded,
            "{name}: {count} recordings, listed unrecorded: {unrecorded}"
        );
    }
    assert!(UNRECORDED.iter().all(|n| per_site.contains_key(n)));
}

/// 82 D-05: the comparison is proved able to fail. A recorded request no builder claims is named by method, host and
/// path template only; a builder whose request differs from the recording fails the replay.
#[tokio::test]
async fn an_unclaimed_or_drifted_request_fails_naming_no_secret() {
    let rig = Rig::new();
    let sites = sites();
    let dir = tempfile::tempdir().unwrap();

    let unknown = serde_json::json!({
        "id": "ex-1",
        "request": { "method": "GET", "url": "https://gameplay.gog.com/clients/1000000001/users/777777777/leaderboards?token=SECRET-QUERY",
                     "headers": { "authorization": "REDACTED" } },
        "response": { "status": 200, "headers": {} }
    });
    let err = replay_one(&rig.ctx, &sites, "case", &unknown, dir.path())
        .await
        .unwrap_err();
    assert!(
        err.contains("GET gameplay.gog.com/clients/<ID>/users/<ID>/leaderboards"),
        "{err}"
    );
    assert!(
        !err.contains("SECRET") && !err.contains("777777777"),
        "{err}"
    );

    // Drift: the recording says the sessions POST had another body than the builder writes.
    let drifted = serde_json::json!({
        "id": "ex-1",
        "request": { "method": "POST", "url": "https://gameplay.gog.com/games/1000000001/users/777777777/sessions",
                     "headers": { "authorization": "REDACTED", "content-type": "application/json" },
                     "body": "{\"session_date\":1,\"time\":2}" },
        "response": { "status": 200, "headers": {} }
    });
    replay_one(&rig.ctx, &sites, "case", &drifted, dir.path())
        .await
        .expect("the unedited request replays");
    let mut edited = drifted.clone();
    edited["request"]["headers"]["user-agent"] = "GameLib/9.9.9 (+x)".into();
    let err = replay_one(&rig.ctx, &sites, "case", &edited, dir.path())
        .await
        .unwrap_err();
    assert!(
        err.contains("user-agent") && err.contains("sessions_post"),
        "{err}"
    );
}

// ---------------------------------------------------------------------------------------------------------
// The builders' own contracts
// ---------------------------------------------------------------------------------------------------------

fn header<'a>(request: &'a Request, name: &str) -> Option<&'a str> {
    request
        .headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

#[test]
fn axios_client_sites_carry_the_agent_and_ten_seconds_and_bare_axios_sites_neither() {
    let rig = Rig::new();
    let ctx = &rig.ctx;
    let agent = "GameLib/0.11.0 (+https://github.com/grayson-mitchell/GameLib)";
    let client = [
        gamesdb_request(ctx, "gog", "1", None, None, None),
        remote_config_request(ctx, "1"),
        builds_request(ctx, "1", "windows", None, None),
        meta_request(ctx, "https://cdn.gog.invalid/x", None),
        product_request(ctx, "1", "en", &[], None),
        games_v2_request(ctx, "1", None),
        redist_repository_request(ctx),
        achievements_request(ctx, "1", "2", "t", "en-US"),
        presence_post_request(ctx, "1", "t", &PresencePayload::online("1", None)),
        presence_delete_request(ctx, "1", "t"),
    ];
    for request in &client {
        assert_eq!(header(request, "user-agent"), Some(agent), "{request:?}");
        assert_eq!(
            request.timeout,
            std::time::Duration::from_secs(10),
            "{request:?}"
        );
    }
    let bare = [
        galaxy_releases_request("1", "t", None),
        sessions_get_request("1", "2", "t"),
        sessions_post_request("1", "2", "t", &1.into(), &2.into()),
    ];
    for request in &bare {
        assert_eq!(header(request, "user-agent"), None, "{request:?}");
        assert_eq!(request.timeout, BARE_AXIOS_TIMEOUT, "{request:?}");
    }
    // The user lookup is bare axios with the agent its site writes by hand.
    let users = users_request("1", "t", "9.9.9");
    assert_eq!(
        header(&users, "user-agent"),
        Some("HeroicGamesLauncher/9.9.9")
    );
    assert_eq!(users.timeout, BARE_AXIOS_TIMEOUT);
}

#[test]
fn conditional_and_optional_headers_follow_the_ts_spread() {
    let rig = Rig::new();
    let ctx = &rig.ctx;
    let full = gamesdb_request(ctx, "gog", "1", Some("W/\"e\""), Some("cert"), Some("tok"));
    assert_eq!(header(&full, "If-None-Match"), Some("W/\"e\""));
    assert_eq!(header(&full, "X-GOG-Library-Cert"), Some("cert"));
    assert_eq!(header(&full, "Authorization"), Some("Bearer tok"));
    let bare = gamesdb_request(ctx, "gog", "1", None, Some(""), Some(""));
    assert_eq!(header(&bare, "If-None-Match"), None);
    assert_eq!(header(&bare, "X-GOG-Library-Cert"), None);
    assert_eq!(header(&bare, "Authorization"), None);

    let meta = meta_request(ctx, "https://cdn.gog.invalid/m", Some("etag-1"));
    assert_eq!(header(&meta, "If-None-Match"), Some("etag-1"));
    let build = builds_request(ctx, "7", "osx", Some("pass word"), Some("tok"));
    assert!(
        build
            .url
            .ends_with("builds?generation=2&_version=2&password=pass+word"),
        "{}",
        build.url
    );
    assert_eq!(header(&build, "Authorization"), Some("Bearer tok"));
    let page = galaxy_releases_request("9", "tok", Some("a b/c"));
    assert!(
        page.url.ends_with("/users/9/releases?page_token=a+b%2Fc"),
        "{}",
        page.url
    );
    let product = product_request(ctx, "5", "en", &["downloads", "changelog"], None);
    assert!(
        product
            .url
            .ends_with("/products/5?locale=en&expand=downloads%2Cchangelog"),
        "{}",
        product.url
    );
    assert_eq!(
        games_v2_request(ctx, "5", None).url,
        "https://api.gog.com/v2/games/5?locale=en-US"
    );
    let lang = achievements_request(ctx, "1", "2", "t", "de-DE");
    assert_eq!(header(&lang, "X-Gog-Lc"), Some("de-DE"));
}

// ---------------------------------------------------------------------------------------------------------
// Errors and Debug hold no secret
// ---------------------------------------------------------------------------------------------------------

/// A transport that fails (or answers) with text full of secrets.
struct Hostile {
    error: Option<HttpError>,
    status: u16,
}

impl Http for Hostile {
    fn send(&self, _request: Request) -> HttpFuture<'_> {
        let answer = match &self.error {
            Some(error) => Err(error.clone()),
            None => Ok(Response {
                status: self.status,
                headers: vec![(
                    "set-cookie".to_string(),
                    "session=SECRET-COOKIE".to_string(),
                )],
                body: b"{\"token\":\"SECRET-BODY\"}".to_vec(),
            }),
        };
        Box::pin(async move { answer })
    }
}

const PLANTED: [&str; 6] = [
    "SECRET-URL",
    "SECRET-TOKEN",
    "SECRET-BODY",
    "SECRET-COOKIE",
    "gog.com",
    "Bearer",
];

fn assert_clean(what: &str, text: &str) {
    for planted in PLANTED {
        assert!(!text.contains(planted), "{what}: {planted} in {text:?}");
    }
    assert!(!text.contains("http"), "{what}: {text:?}");
}

#[tokio::test]
async fn gog_http_errors_are_fixed_categories_and_hold_no_url_header_or_body() {
    let rig = Rig::new();
    let transports = [
        Hostile {
            error: Some(HttpError::Network(
                "error sending request for https://api.gog.com/x?token=SECRET-URL: Bearer SECRET-TOKEN".to_string(),
            )),
            status: 0,
        },
        Hostile { error: Some(HttpError::Timeout), status: 0 },
        Hostile { error: Some(HttpError::TooLarge), status: 0 },
        Hostile { error: Some(HttpError::Cancelled), status: 0 },
        Hostile { error: None, status: 500 },
        Hostile { error: None, status: 404 },
        Hostile { error: None, status: 0 },
    ];
    let mut seen = Vec::new();
    for transport in transports {
        let ctx = rig.ctx.clone().with_http(Arc::new(transport));
        let request = builds_request(&ctx, "1", "osx", Some("SECRET-URL"), Some("SECRET-TOKEN"));
        let error = send(&ctx, request, Accept::Axios2xx).await.unwrap_err();
        assert_clean("Display", &error.to_string());
        assert_clean("Debug", &format!("{error:?}"));
        assert_clean("axios_message", &error.axios_message());
        seen.push(error);
    }
    assert_eq!(
        seen,
        vec![
            GogHttpError::Network,
            GogHttpError::Timeout,
            GogHttpError::TooLarge,
            GogHttpError::Cancelled,
            GogHttpError::Status(500),
            GogHttpError::Status(404),
            GogHttpError::Network,
        ]
    );
    assert_eq!(
        seen[4].axios_message(),
        "Request failed with status code 500"
    );
    assert_eq!(seen[4].status(), Some(500));
    assert_eq!(seen[1].axios_message(), "timeout of 10000ms exceeded");
}

#[tokio::test]
async fn the_meta_request_accepts_304_and_the_default_does_not() {
    let rig = Rig::new();
    let ctx = rig.ctx.clone().with_http(Arc::new(Hostile {
        error: None,
        status: 304,
    }));
    let request = meta_request(&ctx, "https://cdn.gog.invalid/m", Some("e"));
    assert_eq!(
        send(&ctx, request.clone(), Accept::OkOrNotModified)
            .await
            .map(|r| r.status),
        Ok(304)
    );
    assert_eq!(
        send(&ctx, request, Accept::Axios2xx)
            .await
            .map(|r| r.status),
        Err(GogHttpError::Status(304))
    );
}

#[test]
fn a_builders_debug_holds_no_query_token_or_body() {
    let rig = Rig::new();
    let ctx = &rig.ctx;
    let requests = [
        builds_request(ctx, "1", "osx", Some("SECRET-URL"), Some("SECRET-TOKEN")),
        galaxy_releases_request("1", "SECRET-TOKEN", Some("SECRET-URL")),
        sessions_post_request("1", "2", "SECRET-TOKEN", &7.into(), &8.into()),
        presence_post_request(
            ctx,
            "1",
            "SECRET-TOKEN",
            &PresencePayload::online("SECRET-BODY", None),
        ),
        users_request("1", "SECRET-TOKEN", "1"),
    ];
    for request in requests {
        let shown = format!("{request:?}");
        for planted in [
            "SECRET-URL",
            "SECRET-TOKEN",
            "SECRET-BODY",
            "Bearer",
            "password",
        ] {
            assert!(!shown.contains(planted), "{planted} in {shown}");
        }
    }
}

// ---------------------------------------------------------------------------------------------------------
// The TS source: no GOG request URL outside the builders
// ---------------------------------------------------------------------------------------------------------

/// The source with its comments removed, string and template literals left alone (a `//` inside `https://` is not a
/// comment).
fn strip_comments(source: &str) -> String {
    let chars: Vec<char> = source.chars().collect();
    let mut out = String::with_capacity(source.len());
    let mut at = 0;
    let mut quote: Option<char> = None;
    while at < chars.len() {
        let c = chars[at];
        if let Some(q) = quote {
            out.push(c);
            if c == '\\' && at + 1 < chars.len() {
                out.push(chars[at + 1]);
                at += 2;
                continue;
            }
            if c == q {
                quote = None;
            }
            at += 1;
            continue;
        }
        match (c, chars.get(at + 1)) {
            ('/', Some('/')) => {
                while at < chars.len() && chars[at] != '\n' {
                    at += 1;
                }
            }
            ('/', Some('*')) => {
                at += 2;
                while at + 1 < chars.len() && !(chars[at] == '*' && chars[at + 1] == '/') {
                    at += 1;
                }
                at += 2;
            }
            ('\'' | '"' | '`', _) => {
                quote = Some(c);
                out.push(c);
                at += 1;
            }
            _ => {
                out.push(c);
                at += 1;
            }
        }
    }
    out
}

/// What is read from the TS and why it is not a builder's request.
const NOT_A_REQUEST: &[(&str, &str)] = &[(
    "https://images.gog-statics.com/",
    "a default image URL in a game record, not fetched by this crate's requests",
)];

fn gog_ts_sources() -> Vec<(String, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../src/backend/storeManagers/gog");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("cannot list {}: {e}", dir.display()))
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "ts"))
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|p| {
            let text = std::fs::read_to_string(&p).unwrap();
            (
                p.file_name().unwrap().to_string_lossy().into_owned(),
                strip_comments(&text),
            )
        })
        .collect()
}

#[test]
fn the_ts_source_makes_no_gog_request_outside_the_builders() {
    let sources = gog_ts_sources();
    assert!(sources.len() >= 10, "{} TS files were read", sources.len());
    let mut prefixes: Vec<&str> = sites()
        .iter()
        .map(|s| s.prefix)
        .filter(|p| !p.is_empty())
        .collect();
    prefixes.sort_unstable();
    prefixes.dedup();
    let mut found = vec![false; prefixes.len()];
    for (file, text) in &sources {
        let mut rest = text.as_str();
        while let Some(at) = rest.find("https://") {
            let tail = &rest[at..];
            let end = tail
                .find(['\'', '"', '`', ' ', ')', '\n', '?'])
                .unwrap_or(tail.len());
            let url = &tail[..end];
            rest = &tail[8..];
            let host = url["https://".len()..]
                .split('/')
                .next()
                .unwrap_or_default();
            if !host.contains("gog") {
                continue;
            }
            if NOT_A_REQUEST
                .iter()
                .any(|(prefix, _)| url.starts_with(prefix))
            {
                continue;
            }
            let Some(site) = prefixes.iter().position(|p| url.starts_with(p)) else {
                panic!("{file}: a GOG URL no builder covers: {host}/...");
            };
            found[site] = true;
        }
    }
    for (prefix, seen) in prefixes.iter().zip(found) {
        assert!(seen, "no TS source has a request starting {prefix}");
    }
}

/// The request call sites of the TS: `axios`/`axiosClient` `.get/.post/.delete/.put/.head(` with any generic and any
/// whitespace. Fifteen sites, covered by the fourteen builders (the import path and `getMetaResponse` share the meta
/// builder).
#[test]
fn the_ts_request_call_sites_are_the_ones_the_builders_cover() {
    let mut count = 0;
    for (file, text) in gog_ts_sources() {
        let squeezed: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        let mut rest = squeezed.as_str();
        while let Some(at) = rest.find("axios") {
            let tail = &rest[at + "axios".len()..];
            rest = tail;
            let tail = tail.strip_prefix("Client").unwrap_or(tail);
            if let Some(call) = tail.strip_prefix('.') {
                let method = call
                    .split(|c: char| !c.is_ascii_alphabetic())
                    .next()
                    .unwrap_or_default();
                if ["get", "post", "put", "delete", "head", "patch"].contains(&method) {
                    count += 1;
                    let _ = &file;
                }
            }
        }
    }
    assert_eq!(
        count, 15,
        "the request call sites of storeManagers/gog/*.ts"
    );
}
