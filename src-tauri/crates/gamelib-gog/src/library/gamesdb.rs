//! The reads a refresh pass makes of GOG: the galaxy library listing, one gamesdb answer per game (through the pass's in-memory
//! batch of the api-info cache), the unified game entry built from it, and the cloud-save lookup of an installed game.
//!
//! **No response body is ever logged.** The TS logged `error.response?.data` of a failed gamesdb request, which is the server's body
//! (`[object Object]` for a JSON one, so no information, and a stranger's text for another). Rust writes the prefix and
//! axios's category text (`GogHttpError::axios_message`), and no URL, header or body (T-92-90, delta
//! `gog-library-log-no-response-body`).

use std::sync::Arc;
use std::time::Duration;

use gamelib_info::cache_view::{js_date_string, parse_js_date};
use gamelib_log::format::is_js_space;
use gamelib_log::{Level, Prefix};
use gamelib_store::host::{Origin, Store};
use gamelib_store::json::{self, Json, Obj};
use gamelib_store::ops::Op;
use indexmap::IndexMap;

use super::info_file::{is_truthy, read_info_file};
use super::overlay::object;
use super::{log, LibraryEvent};
use crate::ctx::GogCtx;
use crate::http::{galaxy_releases_request, gamesdb_request, remote_config_request, send, Accept};

/// `gog_api_info`'s lifespan (`new CacheStore('gog_api_info', undefined)`): the default 360 minutes.
const API_INFO_LIFESPAN_MIN: f64 = 360.0;

/// The store name of the api-info cache (`store_cache/gog_api_info.json`).
const API_INFO_STORE: &str = "gog_api_info";

// ---------------------------------------------------------------------------------------------------------
// The galaxy library listing
// ---------------------------------------------------------------------------------------------------------

/// What one page of the listing said.
struct Page {
    items: Vec<Json>,
    next_page_token: Option<String>,
}

/// One request of the listing. A failure is one logged line (the status text, not the body) and an empty answer, as the TS
/// `.catch(() => null)`.
async fn fetch_page(
    ctx: &GogCtx,
    user_id: &str,
    access_token: &str,
    page_token: Option<&str>,
) -> Page {
    let request = galaxy_releases_request(user_id, access_token, page_token);
    let data = match send(ctx, request, Accept::Axios2xx).await {
        Ok(response) => json::parse(&response.body).ok(),
        Err(error) => {
            log(
                ctx,
                Prefix::Gog,
                Level::Error,
                &format!(
                    "There was an error getting games library data {}",
                    error.axios_message()
                ),
            );
            None
        }
    };
    let items = match data.as_ref().and_then(|d| d.get("items")) {
        Some(Json::Arr(items)) => items.clone(),
        _ => Vec::new(),
    };
    let next_page_token = data
        .as_ref()
        .and_then(|d| d.get("next_page_token"))
        .filter(|t| is_truthy(t))
        .and_then(|t| t.as_str().map(str::to_string));
    Page {
        items,
        next_page_token,
    }
}

/// `getGalaxyLibrary(credentials)`: every page of `GET users/<id>/releases`, in order. As the TS recursion, a page that has a
/// next page and whose own remainder came back empty empties the whole list (quirk (b) of 92-09, kept: an empty answer is
/// indistinguishable from a truncated listing, and writing page one alone would drop the games of page two).
pub async fn get_galaxy_library(ctx: &GogCtx, user_id: &str, access_token: &str) -> Vec<Json> {
    let mut pages: Vec<Page> = Vec::new();
    let mut token: Option<String> = None;
    loop {
        let page = fetch_page(ctx, user_id, access_token, token.as_deref()).await;
        token = page.next_page_token.clone();
        pages.push(page);
        if token.is_none() {
            break;
        }
    }
    // The recursion's unwinding: the remainder of page k is its items and the remainder of page k + 1, or nothing at all when
    // that remainder is empty.
    let mut rest: Vec<Json> = Vec::new();
    for page in pages.into_iter().rev() {
        let has_next = page.next_page_token.is_some();
        let mut own = page.items;
        if has_next {
            if rest.is_empty() {
                own = Vec::new();
            } else {
                own.append(&mut rest);
            }
        }
        rest = own;
    }
    rest
}

// ---------------------------------------------------------------------------------------------------------
// The api-info cache, batched in memory
// ---------------------------------------------------------------------------------------------------------

/// `apiInfoCache` in `use_in_memory()` mode: the working copy of the stored entries and the entries this pass set, committed to
/// the file once or dropped. The working map is the TS one: the stored entries keep their nested `__timestamp` object, and an
/// entry set in the pass has a LITERAL `__timestamp.<key>` key, so a lookup of a stored entry's timestamp finds none and the
/// entry misses (quirk (g) of 92-09, kept: every pass asks GOG again, so the library is never older than the refresh), while an
/// entry set earlier in the same pass hits. Committing writes the literal timestamps into the nested object, the layout every
/// other reader of the file uses.
pub struct Batch {
    store: Option<Arc<Store>>,
    entries: IndexMap<String, Json>,
}

impl Batch {
    /// `apiInfoCache.use_in_memory()`: copies the stored entries (not the version envelope). A cache the host cannot open (a file
    /// that is not a JSON object is never overwritten) gives an empty batch that cannot be committed.
    pub fn open(ctx: &GogCtx) -> Batch {
        let engine = &ctx.launch.engine;
        let store = engine
            .host
            .open_cache(&engine.paths.user_data.join("store_cache"), API_INFO_STORE)
            .ok();
        let entries = store
            .as_ref()
            .map(|store| store.snapshot().into_iter().collect())
            .unwrap_or_default();
        ctx.library().emit(LibraryEvent::BatchOpen);
        Batch { store, entries }
    }

    /// `CacheStore.get(key)` over the working map.
    fn get(&mut self, ctx: &GogCtx, key: &str) -> Option<Json> {
        let value = self.entries.get(key)?.clone();
        let stamp_key = format!("__timestamp.{key}");
        let stamp = match self.entries.get(&stamp_key) {
            Some(Json::Str(text)) if !text.is_empty() => text.clone(),
            // Absent (every stored entry's: they are nested), or falsy.
            _ => return None,
        };
        let updated = parse_js_date(&stamp);
        // `new Date(garbage).getTime()` is NaN and `NaN > lifespan` is false: the value is served.
        let expired = updated.is_some_and(|ms| {
            (ctx.clock().now_ms() as f64 - ms as f64) / 1000.0 / 60.0 > API_INFO_LIFESPAN_MIN
        });
        if expired {
            self.entries.shift_remove(key);
            self.entries.shift_remove(&stamp_key);
            return None;
        }
        Some(value)
    }

    /// `CacheStore.set(key, value)` over the working map: the value and its literal timestamp key.
    fn set(&mut self, ctx: &GogCtx, key: &str, value: Json) {
        let stamp = Json::Str(js_date_string(ctx.clock().now_ms() as i64));
        self.entries.insert(key.to_string(), value);
        self.entries.insert(format!("__timestamp.{key}"), stamp);
        ctx.library().emit(LibraryEvent::BatchSet(key.to_string()));
    }

    /// `apiInfoCache.discard()`: the file stays exactly as it was.
    pub fn discard(self, ctx: &GogCtx) {
        ctx.library().emit(LibraryEvent::BatchDiscard);
    }

    /// `apiInfoCache.commit()`: replaces the file's document with the working map, one write. A read-only cache loses the batch
    /// silently (nothing is written), as the TS did; a write the host refuses for another reason is one fixed warning.
    pub fn commit(self, ctx: &GogCtx) {
        ctx.library().emit(LibraryEvent::BatchCommit);
        let Some(store) = self.store else {
            return;
        };
        let mut doc = Obj::new();
        let mut stamps: Vec<(String, Json)> = Vec::new();
        for (key, value) in self.entries {
            match key.strip_prefix("__timestamp.") {
                Some(inner) => stamps.push((inner.to_string(), value)),
                None => {
                    doc.insert_js(key, value);
                }
            }
        }
        if !stamps.is_empty() {
            let mut nested = match doc.remove("__timestamp") {
                Some(Json::Obj(nested)) => nested,
                _ => Obj::new(),
            };
            for (inner, value) in stamps {
                nested.insert_js(inner, value);
            }
            doc.insert_js("__timestamp", Json::Obj(nested));
        }
        if let Err(error) = store.apply(Op::Replace(doc), Origin::Rust) {
            if !matches!(error, gamelib_store::host::ApplyError::ReadOnly(_)) {
                super::write_failed(ctx, "the api info cache");
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------
// gamesdb
// ---------------------------------------------------------------------------------------------------------

/// What `getGamesdbData` answered.
#[derive(Debug, Clone, PartialEq)]
pub enum GamesdbAnswer {
    /// The cached entry (it has an id) or the answer of GOG, with its `etag`.
    Data(Json),
    /// GOG answered 404: the TS answered `{ isUpdated: false }` with no data.
    NotFound,
}

/// `getGamesdbData` failed: a connection error, a status other than 404, or a body that is not an object. The reason was logged
/// (`Was not able to get GamesDB data ...`) where there was one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GamesdbFailed;

/// `getGamesdbData(store, game_id, false, certificate, accessToken)` over the pass's batch. The one caller is the refresh pass,
/// which is why the cache is the batch and never the file.
pub async fn get_gamesdb_data(
    ctx: &GogCtx,
    batch: &mut Batch,
    store_name: &str,
    game_id: &str,
    certificate: Option<&str>,
    access_token: Option<&str>,
) -> Result<GamesdbAnswer, GamesdbFailed> {
    let piece_id = format!("{store_name}_{game_id}");
    let cached = batch.get(ctx, &piece_id);
    if let Some(entry) = &cached {
        if entry.get("id").is_some_and(is_truthy) {
            return Ok(GamesdbAnswer::Data(entry.clone()));
        }
    }
    let etag = cached
        .as_ref()
        .and_then(|entry| entry.get("etag"))
        .and_then(Json::as_str);
    let request = gamesdb_request(ctx, store_name, game_id, etag, certificate, access_token);
    let response = match send(ctx, request, Accept::Axios2xx).await {
        Ok(response) => response,
        Err(error) => {
            log(
                ctx,
                Prefix::ExtraGameInfo,
                Level::Error,
                &format!(
                    "Was not able to get GamesDB data for {game_id} {}",
                    error.axios_message()
                ),
            );
            return if error.status() == Some(404) {
                Ok(GamesdbAnswer::NotFound)
            } else {
                Err(GamesdbFailed)
            };
        }
    };
    let etag = response
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("etag"))
        .map(|(_, value)| value.clone());
    let Ok(Json::Obj(mut data)) = json::parse(&response.body) else {
        return Err(GamesdbFailed);
    };
    match etag {
        Some(etag) => {
            data.insert_js("etag", Json::Str(etag));
        }
        None => {
            data.remove("etag");
        }
    }
    let data = Json::Obj(data);
    batch.set(ctx, &piece_id, data.clone());
    Ok(GamesdbAnswer::Data(data))
}

// ---------------------------------------------------------------------------------------------------------
// The unified entry
// ---------------------------------------------------------------------------------------------------------

/// `url.replace('{formatter}', '').replace('{ext}', <ext>)`: the first occurrence of each only.
fn art_url(url_format: &str, ext: &str) -> String {
    url_format
        .replacen("{formatter}", "", 1)
        .replacen("{ext}", ext, 1)
}

fn text_at<'a>(value: &'a Json, path: &[&str]) -> Option<&'a str> {
    let mut at = value;
    for key in path {
        at = at.get(key)?;
    }
    at.as_str()
}

/// The text of a JSON value as a template string writes it, for the values an id can be.
fn js_text(value: &Json) -> Option<String> {
    match value {
        Json::Str(text) => Some(text.clone()),
        Json::Num(number) => Some(number.to_js_text()),
        _ => None,
    }
}

/// `gogToUnifiedInfo(info)`: the library entry of a gamesdb answer, or `None` for what the TS answered `{}` (not a `game` or
/// `mod`, not visible in the library) and for an answer without the fields the entry is built from (the TS threw there; one
/// malformed answer must not end the refresh). `mac_arch` is the recorded verdict of the game, which the caller carries: this
/// crate never reads `macArchStore`.
pub fn gog_to_unified_info(info: &Json, mac_arch: Option<&str>) -> Option<Json> {
    let kind = info.get("type")?.as_str()?;
    if !["game", "mod"].contains(&kind) {
        return None;
    }
    let game = info.get("game")?;
    if !game.get("visible_in_library").is_some_and(is_truthy) {
        return None;
    }
    let background = text_at(game, &["background", "url_format"]).map(|f| art_url(f, "webp"));
    let art_cover = text_at(game, &["logo", "url_format"])
        .map(|f| art_url(f, "jpg"))
        .or_else(|| background.clone());
    let icon = [
        text_at(game, &["square_icon", "url_format"]),
        text_at(game, &["icon", "url_format"]),
    ]
    .into_iter()
    .flatten()
    .find(|f| !f.is_empty())
    .map(|f| art_url(f, "jpg"));
    let developers = game
        .get("developers")?
        .as_array()?
        .iter()
        .map(|dev| dev.get("name").and_then(Json::as_str).unwrap_or(""))
        .collect::<Vec<_>>()
        .join(", ");
    let app_name = js_text(info.get("external_id")?)?;
    if app_name.is_empty() {
        return None;
    }
    let art_square = text_at(game, &["vertical_cover", "url_format"])
        .map(|f| art_url(f, "jpg"))
        .filter(|u| !u.is_empty())
        .or_else(|| art_cover.clone());
    let genres: Vec<Json> = game
        .get("genres")?
        .as_array()?
        .iter()
        .map(|genre| {
            text_at(genre, &["name", "*"]).map_or(Json::Null, |g| Json::Str(g.to_string()))
        })
        .collect();
    let title = text_at(info, &["title", "*"])
        .filter(|t| !t.is_empty())
        .or_else(|| text_at(game, &["title", "*"]))
        .unwrap_or("")
        .trim_matches(is_js_space)
        .to_string();
    let supports = |slug: &str| {
        info.get("supported_operating_systems")
            .and_then(Json::as_array)
            .is_some_and(|systems| {
                systems
                    .iter()
                    .any(|os| os.get("slug").and_then(Json::as_str) == Some(slug))
            })
    };
    let mut about = vec![];
    if let Some(description) = text_at(info, &["summary", "*"]) {
        about.push(("description", Json::Str(description.to_string())));
    }
    about.push(("shortDescription", Json::Str(String::new())));

    let text = |value: Option<String>| value.map(Json::Str);
    let mut pairs: Vec<(&str, Json)> = vec![
        ("runner", Json::Str("gog".to_string())),
        ("developer", Json::Str(developers)),
        ("app_name", Json::Str(app_name)),
    ];
    for (key, value) in [
        ("art_cover", art_cover),
        ("art_square", art_square),
        ("art_background", background),
    ] {
        if let Some(value) = text(value) {
            pairs.push((key, value));
        }
    }
    pairs.push(("cloud_save_enabled", Json::Bool(false)));
    if let Some(icon) = icon {
        pairs.push(("art_icon", Json::Str(icon)));
    }
    pairs.push((
        "extra",
        object(vec![
            ("about", object(about)),
            ("reqs", Json::Arr(Vec::new())),
            ("genres", Json::Arr(genres)),
        ]),
    ));
    pairs.push(("folder_name", Json::Str(String::new())));
    pairs.push(("install", object(vec![("is_dlc", Json::Bool(false))])));
    pairs.push(("is_installed", Json::Bool(false)));
    pairs.push(("save_folder", Json::Str(String::new())));
    pairs.push(("title", Json::Str(title)));
    pairs.push(("canRunOffline", Json::Bool(true)));
    pairs.push(("is_mac_native", Json::Bool(supports("osx"))));
    pairs.push(("is_linux_native", Json::Bool(supports("linux"))));
    if let Some(arch) = mac_arch {
        pairs.push(("mac_arch", Json::Str(arch.to_string())));
    }
    Some(object(pairs))
}

// ---------------------------------------------------------------------------------------------------------
// Cloud saves
// ---------------------------------------------------------------------------------------------------------

/// GOG's remote config could not be read: the request failed, or its body is not JSON. What it lists is not known, which is not
/// the same as listing nothing. The line naming the title is already logged when this is returned.
#[derive(Debug)]
pub struct RemoteConfigUnread;

/// `getSaveSyncLocation(appName, install)`: the save locations GOG's remote config lists for the install's platform, when its
/// cloud storage is enabled. The client id comes from the gogdl manifest (a version 2 one), else from `goggame-<id>.info`.
/// `Ok(None)` is an answer of no locations (no client id, no cloud storage entry, cloud storage off); `Err` is that nobody could
/// find out (WR-14).
pub async fn get_save_sync_location(
    ctx: &GogCtx,
    app_name: &str,
    install: &Json,
) -> Result<Option<Json>, RemoteConfigUnread> {
    let platform = install.get("platform").and_then(Json::as_str);
    let sync_platform = match platform {
        Some("osx") => "MacOS",
        _ => "Windows",
    };
    let install_path = install.get("install_path").and_then(Json::as_str);
    let manifest_path = ctx.paths.manifests_dir.join(app_name);
    let client_id = if manifest_path.exists() {
        let parsed = std::fs::read(&manifest_path)
            .ok()
            .and_then(|bytes| json::parse(&bytes).ok());
        match parsed {
            Some(data) => (data.get("version").and_then(Json::as_f64) == Some(2.0))
                .then(|| data.get("clientId").cloned())
                .flatten(),
            None => {
                log(
                    ctx,
                    Prefix::Gog,
                    Level::Warning,
                    "Was not able to read clientId from manifest, falling back to info file",
                );
                read_info_file(ctx, app_name, install_path).and_then(|i| i.get("clientId").cloned())
            }
        }
    } else {
        read_info_file(ctx, app_name, install_path).and_then(|i| i.get("clientId").cloned())
    };
    let client_id = client_id.filter(is_truthy).and_then(|id| js_text(&id));
    let Some(client_id) = client_id else {
        log(
            ctx,
            Prefix::General,
            Level::Warning,
            &format!("No clientId in goggame-{app_name}.info file. Cannot resolve save path"),
        );
        return Ok(None);
    };
    let response = match send(
        ctx,
        remote_config_request(ctx, &client_id),
        Accept::Axios2xx,
    )
    .await
    {
        Ok(response) => response,
        Err(error) => {
            log(
                ctx,
                Prefix::Gog,
                Level::Error,
                &format!(
                    "Failed to get remote config information for {app_name} : AxiosError: {}",
                    error.axios_message()
                ),
            );
            return Err(RemoteConfigUnread);
        }
    };
    let Ok(data) = json::parse(&response.body) else {
        log(
            ctx,
            Prefix::Gog,
            Level::Error,
            &format!(
                "Failed to get remote config information for {app_name} : the answer is not JSON"
            ),
        );
        return Err(RemoteConfigUnread);
    };
    let storage = data
        .get("content")
        .and_then(|content| content.get(sync_platform))
        .and_then(|platform| platform.get("cloudStorage"))
        .filter(|storage| storage.get("enabled").is_some_and(is_truthy));
    Ok(storage.and_then(|storage| storage.get("locations").cloned()))
}

/// The pause between two tries of one game's gamesdb answer.
pub const RETRY_SLEEP: Duration = Duration::from_millis(2000);
