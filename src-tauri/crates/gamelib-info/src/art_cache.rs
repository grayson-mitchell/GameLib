//! A cache-first store of library art, keyed by the art URL (quick 261204-pn0), so a cover that loaded
//! once while online still shows when GameLib next starts with no network.
//!
//! The renderer asks for an https art URL through the shell's `gamelib-art` URI scheme; [`serve`]
//! answers from the stored entry when there is one and otherwise fetches the URL, stores a 200
//! `image/*` answer and serves it. The cache is store-agnostic: a GOG, Epic, Amazon or Steam cover is
//! just a URL here.
//!
//! The third plain-file exception to D-18 (after `areweanticheatyet.json` and the override image
//! files): art bytes are not StoreHost JSON. The entries live under `<app_folder>/art-cache/`, one
//! file per URL, named by the lower-case hex SHA-256 of the URL, so no request text ever reaches a
//! file path. Phase 86 D-22 deleted the dead Electron image cache; this module is new code, not a
//! port of it.
//!
//! An entry is served with no request while it is under [`ART_FRESH_MS`] old; after that it is
//! refetched, and the stored copy is served whenever the refetch fails (stale-if-error). The cache is
//! bounded: [`DEFAULT_MAX_BODY`] per entry, [`ART_CACHE_MAX_BYTES`] in total (oldest entries evicted
//! first), [`ART_MAX_CONCURRENT`] fetches at once, and every fetch has a timeout.
//!
//! Nothing this module logs or answers carries a URL (the [`crate::http`] rule): there are no
//! per-request log lines and an [`ArtReply`] holds only a status, a content type and bytes.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;
use url::{Host, Url};

use crate::ctx::InfoCtx;
use crate::http::{HttpError, Request, Response, DEFAULT_MAX_BODY};

/// The cache directory, under `ctx.paths.app_folder`.
pub const ART_DIR: &str = "art-cache";
/// The bound on a fetch when no stored copy exists.
pub const ART_FETCH_TIMEOUT: Duration = Duration::from_secs(20);
/// The first word of an entry's header line.
const ENTRY_MAGIC: &str = "GLART1";
/// The header line must end within this many bytes, or the entry is not one of ours.
const MAX_HEADER: usize = 512;
/// How long a stored entry is served with no request: 7 days, by `ctx.clock` against its header.
pub const ART_FRESH_MS: u64 = 7 * 24 * 60 * 60 * 1000;
/// The bound on a refetch of a stale entry: a stored copy answers if it runs out.
pub const ART_REVALIDATE_TIMEOUT: Duration = Duration::from_secs(5);
/// The most art fetches in flight at once (a permit is held only around the network send).
pub const ART_MAX_CONCURRENT: usize = 8;
/// The most bytes the cache holds on disk before it evicts its oldest entries.
pub const ART_CACHE_MAX_BYTES: u64 = 512 * 1024 * 1024;
/// A temp file older than this was left by a write that never finished, and eviction removes it.
const STALE_TEMP_AGE: Duration = Duration::from_secs(60 * 60);
/// What marks a temp sibling's name (`<hex>.tmp-<pid>-<n>`).
const TEMP_MARK: &str = ".tmp-";

/// The art cache's fetch permits and byte account, per context (so one per process in the shell).
pub struct ArtCacheState {
    permits: Semaphore,
    /// The bytes the entries hold on disk: `None` until the first store scans the directory once.
    total: Mutex<Option<u64>>,
    max_bytes: u64,
}

impl ArtCacheState {
    pub fn new() -> ArtCacheState {
        ArtCacheState::with_max_bytes(ART_CACHE_MAX_BYTES)
    }

    /// A state with its own byte cap (the eviction tests use a small one).
    pub fn with_max_bytes(max_bytes: u64) -> ArtCacheState {
        ArtCacheState {
            permits: Semaphore::new(ART_MAX_CONCURRENT),
            total: Mutex::new(None),
            max_bytes,
        }
    }
}

impl Default for ArtCacheState {
    fn default() -> Self {
        ArtCacheState::new()
    }
}

/// What the scheme answers: a status, the content type when there is a body to type, and the body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtReply {
    pub status: u16,
    pub content_type: Option<String>,
    pub body: Vec<u8>,
}

impl ArtReply {
    /// A bodiless answer.
    pub fn status_only(status: u16) -> ArtReply {
        ArtReply {
            status,
            content_type: None,
            body: Vec::new(),
        }
    }

    fn image(content_type: String, body: Vec<u8>) -> ArtReply {
        ArtReply {
            status: 200,
            content_type: Some(content_type),
            body,
        }
    }
}

/// The art URL a scheme request path carries: one leading `/`, then the URL as
/// `encodeURIComponent` wrote it (what `convertFileSrc` applies). Decoding is strict, the exact
/// inverse: a bad or truncated escape, text that is not UTF-8 once decoded, or an empty path is
/// `None`.
pub fn url_from_request_path(path: &str) -> Option<String> {
    let encoded = path.strip_prefix('/')?;
    if encoded.is_empty() {
        return None;
    }
    let bytes = encoded.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let high = hex_value(*bytes.get(i + 1)?)?;
            let low = hex_value(*bytes.get(i + 2)?)?;
            out.push((high << 4) | low);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Whether the cache may fetch `url`: https, on a DNS host name that is not `localhost` or
/// `*.localhost` (no IP literal), with no userinfo and port 443 or none. Checked before any I/O.
fn is_fetchable(url: &str) -> bool {
    let Ok(parsed) = Url::parse(url) else {
        return false;
    };
    if parsed.scheme() != "https" {
        return false;
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return false;
    }
    if !matches!(parsed.port(), None | Some(443)) {
        return false;
    }
    match parsed.host() {
        Some(Host::Domain(domain)) => {
            let domain = domain.trim_end_matches('.').to_ascii_lowercase();
            !domain.is_empty() && domain != "localhost" && !domain.ends_with(".localhost")
        }
        _ => false,
    }
}

/// The media type of an image answer, or `None`: the part before any `;` parameters, trimmed, which
/// must start with `image/` (ASCII-case-insensitive), name a subtype, and hold no whitespace or
/// control character (it is written into the entry's header line and served back as a header).
fn image_type(value: &str) -> Option<String> {
    let essence = value.split(';').next().unwrap_or_default().trim();
    let is_image = essence.len() > "image/".len()
        && essence.as_bytes()[.."image/".len()].eq_ignore_ascii_case(b"image/");
    let clean = essence
        .chars()
        .all(|c| !c.is_whitespace() && !c.is_control());
    (is_image && clean).then(|| essence.to_string())
}

fn header_value<'a>(response: &'a Response, name: &str) -> Option<&'a str> {
    response
        .headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

/// The entry file for `url`: the lower-case hex SHA-256 of the URL string.
fn entry_path(ctx: &InfoCtx, url: &str) -> PathBuf {
    let digest = Sha256::digest(url.as_bytes());
    let mut name = String::with_capacity(64);
    for byte in digest {
        name.push_str(&format!("{byte:02x}"));
    }
    ctx.paths.app_folder.join(ART_DIR).join(name)
}

/// A stored entry, read back and validated.
struct Entry {
    fetched_at_ms: u64,
    content_type: String,
    body: Vec<u8>,
}

impl Entry {
    fn reply(self) -> ArtReply {
        ArtReply::image(self.content_type, self.body)
    }
}

/// Reads the entry at `path`. Anything that is not a well-formed entry (no file, garbage, a wrong
/// magic, no header line within [`MAX_HEADER`] bytes, a bad timestamp or type, an empty body) is
/// `None`, a miss.
fn read_entry(path: &Path) -> Option<Entry> {
    let bytes = std::fs::read(path).ok()?;
    let window = &bytes[..bytes.len().min(MAX_HEADER)];
    let newline = window.iter().position(|b| *b == b'\n')?;
    let header = std::str::from_utf8(&bytes[..newline]).ok()?;
    let mut fields = header.splitn(3, ' ');
    if fields.next()? != ENTRY_MAGIC {
        return None;
    }
    let fetched_at_ms = fields.next()?.parse::<u64>().ok()?;
    let content_type = image_type(fields.next()?)?;
    let body = bytes[newline + 1..].to_vec();
    if body.is_empty() {
        return None;
    }
    Some(Entry {
        fetched_at_ms,
        content_type,
        body,
    })
}

/// Writes the entry for `path` through a temp sibling and a rename, then accounts its bytes against
/// the cap (see [`account`]). A failure removes the temp file and is otherwise ignored: the caller
/// serves the fetched bytes anyway, and the entry is simply not updated this time (on Windows a
/// concurrent reader can refuse the replace).
fn store(state: &ArtCacheState, path: &Path, fetched_at_ms: u64, content_type: &str, body: &[u8]) {
    // A counter as well as the process id: two fetches of one URL at once must not share a temp file.
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let Some(dir) = path.parent() else {
        return;
    };
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return;
    };
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let temp = dir.join(format!(
        "{name}{TEMP_MARK}{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut bytes = format!("{ENTRY_MAGIC} {fetched_at_ms} {content_type}\n").into_bytes();
    bytes.extend_from_slice(body);
    let replaced = std::fs::metadata(path).map_or(0, |m| m.len());
    let result = std::fs::write(&temp, &bytes).and_then(|()| std::fs::rename(&temp, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
        return;
    }
    account(state, dir, replaced, bytes.len() as u64);
}

/// One file in the cache directory.
struct Listed {
    path: PathBuf,
    len: u64,
    modified: SystemTime,
}

/// The entries and the temp files in `dir` (an unreadable directory or file is skipped).
fn list(dir: &Path) -> (Vec<Listed>, Vec<Listed>) {
    let mut entries = Vec::new();
    let mut temps = Vec::new();
    let Ok(read) = std::fs::read_dir(dir) else {
        return (entries, temps);
    };
    for item in read.flatten() {
        let Ok(meta) = item.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let listed = Listed {
            path: item.path(),
            len: meta.len(),
            modified: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
        };
        if item.file_name().to_string_lossy().contains(TEMP_MARK) {
            temps.push(listed);
        } else {
            entries.push(listed);
        }
    }
    (entries, temps)
}

fn total_of(entries: &[Listed]) -> u64 {
    entries.iter().map(|e| e.len).sum()
}

/// Adds a written entry to the byte account (scanning the directory once, on the first store), and
/// runs the eviction pass when the total passes the cap. Synchronous and bounded by the directory's
/// size; it is not boot work and starts no task.
fn account(state: &ArtCacheState, dir: &Path, replaced: u64, written: u64) {
    let mut total = state.total.lock().unwrap_or_else(PoisonError::into_inner);
    let mut current = match *total {
        Some(known) => known.saturating_sub(replaced).saturating_add(written),
        None => total_of(&list(dir).0),
    };
    if current > state.max_bytes {
        current = evict(dir, state.max_bytes);
    }
    *total = Some(current);
}

/// Removes temp files older than [`STALE_TEMP_AGE`], then the oldest entries by mtime until the total
/// is at or below 3/4 of `max_bytes`, always keeping the newest entry. A file that cannot be deleted
/// is skipped; the total returned is recomputed from what is left.
fn evict(dir: &Path, max_bytes: u64) -> u64 {
    let (mut entries, temps) = list(dir);
    let now = SystemTime::now();
    for temp in temps {
        let stale = now
            .duration_since(temp.modified)
            .is_ok_and(|age| age > STALE_TEMP_AGE);
        if stale {
            let _ = std::fs::remove_file(&temp.path);
        }
    }
    entries.sort_by_key(|e| e.modified);
    let target = max_bytes - max_bytes / 4;
    let mut total = total_of(&entries);
    let keep_newest = entries.len().saturating_sub(1);
    for entry in &entries[..keep_newest] {
        if total <= target {
            break;
        }
        if std::fs::remove_file(&entry.path).is_ok() {
            total = total.saturating_sub(entry.len);
        }
    }
    total_of(&list(dir).0)
}

/// The status a failed miss answers.
fn failure_status(error: &HttpError) -> u16 {
    match error {
        HttpError::Timeout => 504,
        HttpError::Cancelled => 503,
        HttpError::Network(_) | HttpError::TooLarge => 502,
    }
}

/// The status a non-storable upstream answer becomes: a 4xx passes through (a 404 stays a 404),
/// anything else (a 5xx, a redirect left over, a 200 that is not an image) is a 502.
fn upstream_status(status: u16) -> u16 {
    if (400..500).contains(&status) {
        status
    } else {
        502
    }
}

/// Answers one art request for `url`. Not https on a DNS host (see [`is_fetchable`]) is a 400 before
/// any I/O. A stored entry under [`ART_FRESH_MS`] old is served with no request. Otherwise the URL is
/// fetched ([`ART_REVALIDATE_TIMEOUT`] when a stored copy exists, [`ART_FETCH_TIMEOUT`] when not,
/// holding one of [`ART_MAX_CONCURRENT`] permits around the send only); a 200 `image/*` answer with a
/// body is stored and served. Anything else serves the stored copy when there is one
/// (stale-if-error), and otherwise answers a bodiless error status and stores nothing.
pub async fn serve(ctx: &InfoCtx, url: &str) -> ArtReply {
    if !is_fetchable(url) {
        return ArtReply::status_only(400);
    }
    let path = entry_path(ctx, url);
    let stored = match read_entry(&path) {
        Some(entry) if ctx.clock.now_ms().saturating_sub(entry.fetched_at_ms) < ART_FRESH_MS => {
            return entry.reply();
        }
        other => other,
    };
    let timeout = if stored.is_some() {
        ART_REVALIDATE_TIMEOUT
    } else {
        ART_FETCH_TIMEOUT
    };
    let request = Request::get(url, timeout)
        .max_body(DEFAULT_MAX_BODY)
        .header("User-Agent", &crate::steamgrid::user_agent(ctx));
    let result = match ctx.art_cache.permits.acquire().await {
        Ok(_permit) => ctx.http.send(request).await,
        // The semaphore is never closed; answer as a cancelled fetch if it ever is.
        Err(_) => Err(HttpError::Cancelled),
    };
    let failed = match result {
        Ok(response) => {
            let storable = (response.status == 200 && !response.body.is_empty())
                .then(|| header_value(&response, "content-type").and_then(image_type))
                .flatten();
            match storable {
                Some(content_type) => {
                    store(
                        &ctx.art_cache,
                        &path,
                        ctx.clock.now_ms(),
                        &content_type,
                        &response.body,
                    );
                    return ArtReply::image(content_type, response.body);
                }
                None => upstream_status(response.status),
            }
        }
        Err(error) => failure_status(&error),
    };
    match stored {
        Some(entry) => entry.reply(),
        None => ArtReply::status_only(failed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ctx::{InfoPaths, Platform};
    use crate::http::{Http, HttpFuture, Method};
    use gamelib_core::clock::Clock;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_store::host::StoreHost;
    use gamelib_testutil::FakeHome;
    use std::sync::mpsc;
    use std::sync::{Arc, Mutex};

    const URL: &str = "https://cdn.example/a.jpg?h=400&w=300";
    const JPEG: &[u8] = b"\xff\xd8\xff\xe0 jpeg bytes";

    /// A clock the test moves.
    struct TestClock(AtomicU64);

    impl Clock for TestClock {
        fn now_ms(&self) -> u64 {
            self.0.load(Ordering::SeqCst)
        }
    }

    /// Answers every request with one canned result and remembers the requests.
    struct Stub {
        answer: Result<Response, HttpError>,
        seen: Mutex<Vec<Request>>,
    }

    impl Stub {
        fn image(content_type: &str, body: &[u8]) -> Arc<Stub> {
            Stub::answering(Ok(Response {
                status: 200,
                headers: vec![("Content-Type".to_string(), content_type.to_string())],
                body: body.to_vec(),
            }))
        }

        fn status(status: u16, content_type: &str, body: &[u8]) -> Arc<Stub> {
            Stub::answering(Ok(Response {
                status,
                headers: vec![("content-type".to_string(), content_type.to_string())],
                body: body.to_vec(),
            }))
        }

        fn answering(answer: Result<Response, HttpError>) -> Arc<Stub> {
            Arc::new(Stub {
                answer,
                seen: Mutex::new(Vec::new()),
            })
        }

        fn count(&self) -> usize {
            self.seen.lock().unwrap().len()
        }
    }

    impl Http for Stub {
        fn send(&self, request: Request) -> HttpFuture<'_> {
            self.seen.lock().unwrap().push(request);
            let answer = self.answer.clone();
            Box::pin(async move { answer })
        }
    }

    /// A never-answering `Http` that counts the requests it was sent.
    #[derive(Default)]
    struct Hang {
        seen: Mutex<usize>,
    }

    impl Http for Hang {
        fn send(&self, _request: Request) -> HttpFuture<'_> {
            *self.seen.lock().unwrap() += 1;
            Box::pin(std::future::pending())
        }
    }

    fn ctx(home: &FakeHome, http: Arc<dyn Http>, clock: Arc<TestClock>) -> InfoCtx {
        ctx_with(home, http, clock, Shutdown::new())
    }

    fn ctx_with(
        home: &FakeHome,
        http: Arc<dyn Http>,
        clock: Arc<TestClock>,
        shutdown: Shutdown,
    ) -> InfoCtx {
        let dir = home.root().join("userData");
        std::fs::create_dir_all(&dir).unwrap();
        InfoCtx::new(
            Arc::new(StoreHost::new()),
            clock,
            Platform::Linux,
            InfoPaths {
                app_folder: dir.clone(),
                user_data: dir,
                temp: home.root().join("temp"),
                public_dir: None,
            },
            "9.8.7".to_string(),
            shutdown,
            http,
        )
    }

    fn clock(now: u64) -> Arc<TestClock> {
        Arc::new(TestClock(AtomicU64::new(now)))
    }

    fn art_dir(ctx: &InfoCtx) -> PathBuf {
        ctx.paths.app_folder.join(ART_DIR)
    }

    /// The file names in the art directory (an absent directory is empty).
    fn entries(ctx: &InfoCtx) -> Vec<String> {
        let Ok(read) = std::fs::read_dir(art_dir(ctx)) else {
            return Vec::new();
        };
        let mut names: Vec<String> = read
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(future)
    }

    fn image_reply(content_type: &str, body: &[u8]) -> ArtReply {
        ArtReply::image(content_type.to_string(), body.to_vec())
    }

    #[test]
    fn url_from_request_path_is_the_inverse_of_encode_uri_component() {
        assert_eq!(
            url_from_request_path("/https%3A%2F%2Fcdn.example%2Fa.jpg%3Fh%3D400%26w%3D300")
                .as_deref(),
            Some(URL)
        );
        // Unreserved text passes through; lower-case escapes decode too.
        assert_eq!(
            url_from_request_path("/https%3a%2f%2fx.example%2Fa-b_c.d!~*'()").as_deref(),
            Some("https://x.example/a-b_c.d!~*'()")
        );
        for bad in [
            "https%3A%2F%2Fcdn.example%2Fa.jpg",
            "/https%G1",
            "/https%3",
            "/https%",
            "/%FF%FE",
            "/",
            "",
        ] {
            assert_eq!(url_from_request_path(bad), None, "{bad}");
        }
    }

    #[test]
    fn serve_refuses_what_is_not_https_on_a_dns_host_before_any_request() {
        let home = FakeHome::new("art-cache-");
        let http = Stub::image("image/jpeg", JPEG);
        let ctx = ctx(&home, http.clone(), clock(1));
        for bad in [
            "http://cdn.example/a.jpg",
            "file:///etc/passwd",
            "data:image/png;base64,AAAA",
            "https://127.0.0.1/a.jpg",
            "https://[::1]/a.jpg",
            "https://0x7f.1/a.jpg",
            "https://localhost/a.jpg",
            "https://LOCALHOST./a.jpg",
            "https://x.localhost/a.jpg",
            "https://user:pw@cdn.example/a.jpg",
            "https://user@cdn.example/a.jpg",
            "https://cdn.example:8443/a.jpg",
            "not a url",
            "",
        ] {
            assert_eq!(
                block_on(serve(&ctx, bad)),
                ArtReply::status_only(400),
                "{bad}"
            );
        }
        // An explicit default port is the same URL.
        assert_eq!(
            block_on(serve(&ctx, "https://cdn.example:443/a.jpg")).status,
            200
        );
        assert_eq!(http.count(), 1);
    }

    #[test]
    fn serve_fetches_a_miss_stores_it_under_its_hash_and_serves_it() {
        let home = FakeHome::new("art-cache-");
        let http = Stub::image("image/jpeg", JPEG);
        let ctx = ctx(&home, http.clone(), clock(1_000));
        assert_eq!(block_on(serve(&ctx, URL)), image_reply("image/jpeg", JPEG));
        let names = entries(&ctx);
        assert_eq!(names.len(), 1, "{names:?}");
        assert_eq!(names[0].len(), 64);
        assert!(names[0]
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)));
        let stored = std::fs::read(art_dir(&ctx).join(&names[0])).unwrap();
        let newline = stored.iter().position(|b| *b == b'\n').unwrap();
        assert_eq!(&stored[..newline], b"GLART1 1000 image/jpeg");
        assert_eq!(&stored[newline + 1..], JPEG);
        let seen = http.seen.lock().unwrap();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].method, Method::Get);
        assert_eq!(seen[0].url, URL);
        assert_eq!(seen[0].timeout, Duration::from_secs(20));
        assert_eq!(seen[0].max_body, DEFAULT_MAX_BODY);
        assert!(seen[0]
            .headers
            .iter()
            .any(|(name, value)| name == "User-Agent" && value.contains("9.8.7")));
    }

    #[test]
    fn serve_stores_the_media_type_without_its_parameters() {
        let home = FakeHome::new("art-cache-");
        let ctx = ctx(&home, Stub::image("Image/WebP; q=1", JPEG), clock(1));
        assert_eq!(block_on(serve(&ctx, URL)), image_reply("Image/WebP", JPEG));
    }

    /// The todo's proof: art stored while online is served byte-identical with the network down, and
    /// the failing network is never asked.
    #[test]
    fn art_stored_online_is_served_offline_with_no_request() {
        let home = FakeHome::new("art-cache-");
        let online = ctx(&home, Stub::image("image/jpeg", JPEG), clock(1_000));
        assert_eq!(block_on(serve(&online, URL)).status, 200);
        let down = Stub::answering(Err(HttpError::Network("offline".to_string())));
        let offline = ctx(&home, down.clone(), clock(2_000));
        assert_eq!(
            block_on(serve(&offline, URL)),
            image_reply("image/jpeg", JPEG)
        );
        assert_eq!(down.count(), 0);
    }

    #[test]
    fn a_failed_miss_answers_an_error_status_and_stores_nothing() {
        for (answer, status) in [
            (Err(HttpError::Network("refused".to_string())), 502),
            (Err(HttpError::TooLarge), 502),
            (Err(HttpError::Timeout), 504),
            (Err(HttpError::Cancelled), 503),
            (
                Ok(Response {
                    status: 200,
                    headers: vec![("Content-Type".to_string(), "text/html".to_string())],
                    body: b"<html>captive portal</html>".to_vec(),
                }),
                502,
            ),
            (
                Ok(Response {
                    status: 200,
                    headers: Vec::new(),
                    body: JPEG.to_vec(),
                }),
                502,
            ),
            (
                Ok(Response {
                    status: 200,
                    headers: vec![("Content-Type".to_string(), "image/jpeg".to_string())],
                    body: Vec::new(),
                }),
                502,
            ),
        ] {
            let home = FakeHome::new("art-cache-");
            let ctx = ctx(&home, Stub::answering(answer.clone()), clock(1));
            assert_eq!(
                block_on(serve(&ctx, URL)),
                ArtReply::status_only(status),
                "{answer:?}"
            );
            assert!(entries(&ctx).is_empty(), "{answer:?}");
        }
        // An upstream 4xx passes through; a 5xx is a bad gateway.
        for (upstream, status) in [(404, 404), (403, 403), (500, 502), (503, 502)] {
            let home = FakeHome::new("art-cache-");
            let ctx = ctx(&home, Stub::status(upstream, "image/jpeg", b"x"), clock(1));
            assert_eq!(block_on(serve(&ctx, URL)), ArtReply::status_only(status));
            assert!(entries(&ctx).is_empty());
        }
    }

    #[test]
    fn a_corrupt_entry_is_a_miss_and_is_overwritten() {
        let long_header = vec![b'a'; MAX_HEADER + 10];
        for corrupt in [
            b"garbage".to_vec(),
            b"NOTART 1 image/jpeg\nbytes".to_vec(),
            b"GLART1 x image/jpeg\nbytes".to_vec(),
            b"GLART1 1 text/html\nbytes".to_vec(),
            b"GLART1 1 image/jpeg\n".to_vec(),
            long_header,
        ] {
            let home = FakeHome::new("art-cache-");
            let http = Stub::image("image/png", JPEG);
            let ctx = ctx(&home, http.clone(), clock(5));
            let path = entry_path(&ctx, URL);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, &corrupt).unwrap();
            assert_eq!(block_on(serve(&ctx, URL)), image_reply("image/png", JPEG));
            assert_eq!(http.count(), 1);
            let mut expected = b"GLART1 5 image/png\n".to_vec();
            expected.extend_from_slice(JPEG);
            assert_eq!(std::fs::read(&path).unwrap(), expected);
            // No temp file is left beside the entry.
            assert_eq!(entries(&ctx).len(), 1);
        }
    }

    const DAY_MS: u64 = 24 * 60 * 60 * 1000;

    /// The stored entry file's bytes for `url`.
    fn stored_bytes(ctx: &InfoCtx, url: &str) -> Vec<u8> {
        std::fs::read(entry_path(ctx, url)).unwrap()
    }

    #[test]
    fn a_fresh_entry_is_served_with_no_request() {
        let home = FakeHome::new("art-cache-");
        let t0 = 10 * DAY_MS;
        let online = ctx(&home, Stub::image("image/jpeg", JPEG), clock(t0));
        block_on(serve(&online, URL));
        let newer = Stub::image("image/jpeg", b"newer art");
        let later = ctx(&home, newer.clone(), clock(t0 + ART_FRESH_MS - 1));
        assert_eq!(
            block_on(serve(&later, URL)),
            image_reply("image/jpeg", JPEG)
        );
        assert_eq!(newer.count(), 0);
    }

    #[test]
    fn an_entry_past_seven_days_is_refetched_and_replaced() {
        let home = FakeHome::new("art-cache-");
        let t0 = 10 * DAY_MS;
        let online = ctx(&home, Stub::image("image/jpeg", JPEG), clock(t0));
        block_on(serve(&online, URL));
        let newer = Stub::image("image/png", b"newer art");
        let now = t0 + ART_FRESH_MS;
        let later = ctx(&home, newer.clone(), clock(now));
        assert_eq!(
            block_on(serve(&later, URL)),
            image_reply("image/png", b"newer art")
        );
        let seen = newer.seen.lock().unwrap();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].timeout, Duration::from_secs(5));
        let mut expected = format!("GLART1 {now} image/png\n").into_bytes();
        expected.extend_from_slice(b"newer art");
        assert_eq!(stored_bytes(&later, URL), expected);
    }

    #[test]
    fn a_stale_entry_is_served_when_its_refresh_fails() {
        for answer in [
            Err(HttpError::Network("offline".to_string())),
            Err(HttpError::Timeout),
            Ok(Response {
                status: 500,
                headers: vec![("Content-Type".to_string(), "image/jpeg".to_string())],
                body: b"oops".to_vec(),
            }),
            Ok(Response {
                status: 200,
                headers: vec![("Content-Type".to_string(), "text/html".to_string())],
                body: b"<html>captive portal</html>".to_vec(),
            }),
        ] {
            let home = FakeHome::new("art-cache-");
            let t0 = 10 * DAY_MS;
            let online = ctx(&home, Stub::image("image/jpeg", JPEG), clock(t0));
            block_on(serve(&online, URL));
            let before = stored_bytes(&online, URL);
            let failing = Stub::answering(answer.clone());
            let later = ctx(&home, failing.clone(), clock(t0 + 30 * DAY_MS));
            assert_eq!(
                block_on(serve(&later, URL)),
                image_reply("image/jpeg", JPEG),
                "{answer:?}"
            );
            let seen = failing.seen.lock().unwrap();
            assert_eq!(seen.len(), 1, "{answer:?}");
            assert_eq!(seen[0].timeout, Duration::from_secs(5), "{answer:?}");
            assert_eq!(stored_bytes(&later, URL), before, "{answer:?}");
        }
    }

    fn set_mtime(path: &Path, at: std::time::SystemTime) {
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(at)
            .unwrap();
    }

    #[test]
    fn the_cache_evicts_its_oldest_entries_to_three_quarters_of_the_cap() {
        let home = FakeHome::new("art-cache-");
        let body = vec![7u8; 200];
        let mut ctx = ctx(&home, Stub::image("image/jpeg", &body), clock(5));
        // Each entry is the 20-byte header `GLART1 5 image/jpeg\n` plus 200 bytes: 220.
        ctx.art_cache = ArtCacheState::with_max_bytes(1000);
        let url = |i: u32| format!("https://cdn.example/{i}.jpg");
        let now = std::time::SystemTime::now();
        for i in 1..=4u32 {
            assert_eq!(block_on(serve(&ctx, &url(i))).status, 200);
            let age = Duration::from_secs(u64::from(100 - i));
            set_mtime(&entry_path(&ctx, &url(i)), now - age);
        }
        assert_eq!(entries(&ctx).len(), 4);
        let dir = art_dir(&ctx);
        let old_temp = dir.join("abc.tmp-1-1");
        let new_temp = dir.join("abc.tmp-1-2");
        std::fs::write(&old_temp, b"left over").unwrap();
        std::fs::write(&new_temp, b"in flight").unwrap();
        set_mtime(&old_temp, now - Duration::from_secs(2 * 60 * 60));
        // The fifth entry takes the total to 1100 > 1000: entries 1 and 2 go (660 <= 750).
        assert_eq!(block_on(serve(&ctx, &url(5))).status, 200);
        for i in [1, 2] {
            assert!(!entry_path(&ctx, &url(i)).exists(), "entry {i} kept");
        }
        for i in [3, 4, 5] {
            assert!(entry_path(&ctx, &url(i)).exists(), "entry {i} evicted");
        }
        assert!(!old_temp.exists());
        assert!(new_temp.exists());
        // The account carries on from what is left: a sixth entry (880) evicts nothing.
        assert_eq!(block_on(serve(&ctx, &url(6))).status, 200);
        assert_eq!(entries(&ctx).len(), 5, "{:?}", entries(&ctx));
    }

    #[test]
    fn the_newest_entry_is_kept_even_over_the_cap() {
        let home = FakeHome::new("art-cache-");
        let mut ctx = ctx(&home, Stub::image("image/jpeg", &[1u8; 300]), clock(5));
        ctx.art_cache = ArtCacheState::with_max_bytes(100);
        assert_eq!(block_on(serve(&ctx, URL)).status, 200);
        assert!(entry_path(&ctx, URL).exists());
    }

    #[test]
    fn spawn_art_serve_holds_at_most_eight_fetches_in_flight_and_answers_503_at_exit() {
        let home = FakeHome::new("art-cache-");
        let hang = Arc::new(Hang::default());
        let shutdown = Shutdown::new();
        let ctx = Arc::new(ctx_with(&home, hang.clone(), clock(1), shutdown.clone()));
        let replies: Vec<_> = (0..10)
            .map(|i| spawned_reply(Arc::clone(&ctx), &format!("https://cdn.example/{i}.jpg")))
            .collect();
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while *hang.seen.lock().unwrap() < ART_MAX_CONCURRENT {
            assert!(
                std::time::Instant::now() < deadline,
                "the permits were not taken"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(*hang.seen.lock().unwrap(), 8);
        shutdown.token().cancel();
        for rx in &replies {
            assert_eq!(exactly_one(rx), ArtReply::status_only(503));
        }
        assert_eq!(*hang.seen.lock().unwrap(), 8);
        assert!(shutdown.drain(Duration::from_millis(500)).is_empty());
    }

    /// Runs `spawn_art_serve` and returns its one reply, asserting no second reply follows.
    fn spawned_reply(ctx: Arc<InfoCtx>, url: &str) -> mpsc::Receiver<ArtReply> {
        let (tx, rx) = mpsc::channel();
        crate::spawn_art_serve(ctx, url.to_string(), move |reply| {
            tx.send(reply).unwrap();
        });
        rx
    }

    fn exactly_one(rx: &mpsc::Receiver<ArtReply>) -> ArtReply {
        let reply = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(rx.recv_timeout(Duration::from_millis(100)).is_err());
        reply
    }

    #[test]
    fn spawn_art_serve_replies_once_with_the_served_art() {
        let home = FakeHome::new("art-cache-");
        let ctx = Arc::new(ctx(&home, Stub::image("image/jpeg", JPEG), clock(1)));
        let rx = spawned_reply(Arc::clone(&ctx), URL);
        assert_eq!(exactly_one(&rx), image_reply("image/jpeg", JPEG));
        let rx = spawned_reply(ctx, "http://cdn.example/a.jpg");
        assert_eq!(exactly_one(&rx), ArtReply::status_only(400));
    }

    #[test]
    fn spawn_art_serve_after_shutdown_answers_503_without_a_request() {
        let home = FakeHome::new("art-cache-");
        let http = Stub::image("image/jpeg", JPEG);
        let shutdown = Shutdown::new();
        let ctx = Arc::new(ctx_with(&home, http.clone(), clock(1), shutdown.clone()));
        shutdown.token().cancel();
        let rx = spawned_reply(ctx, URL);
        assert_eq!(exactly_one(&rx), ArtReply::status_only(503));
        assert_eq!(http.count(), 0);
    }

    #[test]
    fn spawn_art_serve_in_flight_at_shutdown_answers_503_and_releases_its_registrant() {
        let home = FakeHome::new("art-cache-");
        let hang = Arc::new(Hang::default());
        let shutdown = Shutdown::new();
        let ctx = Arc::new(ctx_with(&home, hang.clone(), clock(1), shutdown.clone()));
        let rx = spawned_reply(ctx, URL);
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while *hang.seen.lock().unwrap() == 0 {
            assert!(std::time::Instant::now() < deadline, "no request was sent");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(rx.recv_timeout(Duration::from_millis(50)).is_err());
        shutdown.token().cancel();
        assert_eq!(exactly_one(&rx), ArtReply::status_only(503));
        assert!(shutdown.drain(Duration::from_millis(500)).is_empty());
    }
}
