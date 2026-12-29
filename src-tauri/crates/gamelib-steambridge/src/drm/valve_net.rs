//! The production Valve network (`defaultFetchText` and `defaultFetchToFile` of `valveClient.ts`, Phase 97.1-06, D-09).
//!
//! [`ProdValveNet`] fills [`ValveNet`] with one `reqwest` client and the TypeScript's trust model: HTTPS is the caller's
//! allowlist (it only ever hands over an `is_allowed_valve_url` address), **no redirect is followed** (a redirect could leave
//! the host allowlist, so a 3xx is a [`NetCode::Status`] and its target is never requested), the status is exactly 200, and
//! the body is capped as it arrives, per chunk, never trusting a `Content-Length` alone. A body one byte over the cap is
//! [`NetCode::Oversize`] and leaves no file.
//!
//! **Bounds.** A manifest request takes at most 30 s; a package at most 600 s (`VALVE_PACKAGE_TIMEOUT_MS`); connecting at
//! most 10 s. The package streams to a `create_new` file with a running byte count and sha256.
//!
//! **Quit.** A call holds a `gamelib_core::shutdown::global()` `Registrant` named `steambridge-drm` for exactly as long as it
//! is in flight, and races the shutdown token: a quit ends the call as [`NetCode::Cancelled`] (the client then tries no
//! other base), removes the partial file, and releases the registrant, so the one exit budget never waits on a download.
//!
//! **Hygiene (T-28-04, T-97.1-22).** Every failure is a fixed [`NetCode`] word. Nothing here formats an address, a path or a
//! response into a message or a log line.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::{global, Shutdown};
use sha2::{Digest, Sha256};

use super::valve_client::{
    Downloaded, NetCode, ValveNet, VALVE_MANIFEST_TIMEOUT_MS, VALVE_PACKAGE_TIMEOUT_MS,
};
use crate::clone::fs::hex;

/// The name this module's in-flight work is registered under with the shutdown registry.
const REGISTRANT: &str = "steambridge-drm";

/// One client per process. No redirects: a redirect could leave the host allowlist, so none is followed.
fn client() -> Option<&'static reqwest::Client> {
    static CLIENT: OnceLock<Option<reqwest::Client>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            gamelib_engine::fetch::install_crypto_provider();
            reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(Duration::from_secs(10))
                .user_agent("GameLib")
                .build()
                .ok()
        })
        .as_ref()
}

/// A `reqwest` failure as a fixed word.
fn request_code(error: &reqwest::Error) -> NetCode {
    if error.is_timeout() {
        NetCode::Timeout
    } else if error.is_connect() {
        NetCode::Connect
    } else {
        NetCode::Request
    }
}

/// The production [`ValveNet`].
#[derive(Clone)]
pub struct ProdValveNet {
    shutdown: Shutdown,
    request_bound: Duration,
    package_bound: Duration,
}

impl Default for ProdValveNet {
    fn default() -> Self {
        ProdValveNet::new()
    }
}

impl ProdValveNet {
    /// The app's network: the process-wide shutdown registry, 30 s per manifest request and 600 s for the package.
    pub fn new() -> ProdValveNet {
        ProdValveNet::with_shutdown(global().clone())
    }

    /// The same bounds over `shutdown` (a test's own registry, which it can drain without touching the process's).
    pub fn with_shutdown(shutdown: Shutdown) -> ProdValveNet {
        ProdValveNet::with_bounds(
            shutdown,
            Duration::from_millis(VALVE_MANIFEST_TIMEOUT_MS),
            Duration::from_millis(VALVE_PACKAGE_TIMEOUT_MS),
        )
    }

    /// Explicit time bounds, for a test that must see a timeout in milliseconds.
    pub fn with_bounds(
        shutdown: Shutdown,
        request_bound: Duration,
        package_bound: Duration,
    ) -> ProdValveNet {
        ProdValveNet {
            shutdown,
            request_bound,
            package_bound,
        }
    }
}

/// The body of `address` into `sink`, chunk by chunk: status exactly 200, the cap checked on the declared length and on every
/// chunk, the time bound on the whole request. `sink` is handed each chunk and may refuse it.
async fn stream(
    address: &str,
    max_bytes: u64,
    bound: Duration,
    mut sink: impl FnMut(&[u8]) -> Result<(), NetCode>,
) -> Result<u64, NetCode> {
    let client = client().ok_or(NetCode::Request)?;
    let mut response = client
        .get(address)
        .timeout(bound)
        .send()
        .await
        .map_err(|e| request_code(&e))?;
    if response.status().as_u16() != 200 {
        return Err(NetCode::Status);
    }
    if response.content_length().is_some_and(|n| n > max_bytes) {
        return Err(NetCode::Oversize);
    }
    let mut seen: u64 = 0;
    loop {
        match response.chunk().await {
            Ok(Some(chunk)) => {
                seen = seen.saturating_add(chunk.len() as u64);
                if seen > max_bytes {
                    return Err(NetCode::Oversize);
                }
                sink(&chunk)?;
            }
            Ok(None) => return Ok(seen),
            Err(e) => return Err(request_code(&e)),
        }
    }
}

impl ValveNet for ProdValveNet {
    fn get(&self, address: &str, max_bytes: u64) -> BoxFuture<Result<Vec<u8>, NetCode>> {
        let address = address.to_string();
        let shutdown = self.shutdown.clone();
        let bound = self.request_bound;
        Box::pin(async move {
            let _registrant = shutdown.register(REGISTRANT);
            let token = shutdown.token();
            if token.is_cancelled() {
                return Err(NetCode::Cancelled);
            }
            let mut body = Vec::new();
            let answer = {
                let work = stream(&address, max_bytes, bound, |chunk| {
                    body.extend_from_slice(chunk);
                    Ok(())
                });
                tokio::select! {
                    answer = work => answer,
                    () = token.cancelled() => Err(NetCode::Cancelled),
                }
            };
            answer.map(|_| body)
        })
    }

    fn download(
        &self,
        address: &str,
        dest: &Path,
        max_bytes: u64,
    ) -> BoxFuture<Result<Downloaded, NetCode>> {
        let address = address.to_string();
        let dest = dest.to_path_buf();
        let shutdown = self.shutdown.clone();
        let bound = self.package_bound;
        Box::pin(async move {
            let _registrant = shutdown.register(REGISTRANT);
            let token = shutdown.token();
            if token.is_cancelled() {
                return Err(NetCode::Cancelled);
            }
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = options.open(&dest).map_err(|_| NetCode::Io)?;
            let mut hash = Sha256::new();
            let answer = {
                let work = stream(&address, max_bytes, bound, |chunk| {
                    file.write_all(chunk).map_err(|_| NetCode::Io)?;
                    hash.update(chunk);
                    Ok(())
                });
                tokio::select! {
                    answer = work => answer,
                    () = token.cancelled() => Err(NetCode::Cancelled),
                }
            };
            drop(file);
            match answer {
                Ok(bytes) => Ok(Downloaded {
                    bytes,
                    sha256: hex(&hash.finalize()),
                }),
                Err(code) => {
                    // Whatever the cause, a partial package is never left behind.
                    let _ = std::fs::remove_file(&dest);
                    Err(code)
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    /// What a loopback test server answers for a path, and how many requests each path saw.
    struct Server {
        port: u16,
        seen: Arc<std::sync::Mutex<Vec<String>>>,
        accepted: Arc<AtomicUsize>,
    }

    impl Server {
        fn address(&self, path: &str) -> String {
            format!("http://127.0.0.1:{}{path}", self.port)
        }

        fn requests_for(&self, path: &str) -> usize {
            self.seen
                .lock()
                .expect("the log")
                .iter()
                .filter(|p| *p == path)
                .count()
        }
    }

    /// A plain-http server on 127.0.0.1 (the allowlist is enforced above this layer, so the streamer takes any address).
    async fn serve(body_len: usize) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let accepted = Arc::new(AtomicUsize::new(0));
        let (log, count) = (Arc::clone(&seen), Arc::clone(&accepted));
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    return;
                };
                count.fetch_add(1, Ordering::SeqCst);
                let log = Arc::clone(&log);
                tokio::spawn(async move {
                    let mut head = Vec::new();
                    let mut byte = [0u8; 1];
                    while !head.ends_with(b"\r\n\r\n") {
                        if socket.read(&mut byte).await.unwrap_or(0) == 0 {
                            return;
                        }
                        head.push(byte[0]);
                    }
                    let text = String::from_utf8_lossy(&head).into_owned();
                    let path = text
                        .split_whitespace()
                        .nth(1)
                        .unwrap_or_default()
                        .to_string();
                    log.lock().expect("the log").push(path.clone());
                    let body = vec![b'x'; body_len];
                    let reply: Vec<u8> = match path.as_str() {
                        "/ok" => [
                            format!("HTTP/1.1 200 OK\r\nContent-Length: {body_len}\r\nConnection: close\r\n\r\n")
                                .into_bytes(),
                            body,
                        ]
                        .concat(),
                        // No Content-Length: the cap has to hold on the chunks themselves.
                        "/chunked" => {
                            let mut out = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n".to_vec();
                            out.extend(format!("{body_len:x}\r\n").into_bytes());
                            out.extend(&body);
                            out.extend(b"\r\n0\r\n\r\n");
                            out
                        }
                        "/redirect" => b"HTTP/1.1 302 Found\r\nLocation: /target\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
                        "/missing" => b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
                        "/stall" => {
                            // Headers, then silence: the body never comes.
                            let _ = socket
                                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\n")
                                .await;
                            tokio::time::sleep(Duration::from_secs(30)).await;
                            return;
                        }
                        _ => b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
                    };
                    let _ = socket.write_all(&reply).await;
                    let _ = socket.shutdown().await;
                });
            }
        });
        Server {
            port,
            seen,
            accepted,
        }
    }

    fn net() -> (ProdValveNet, Shutdown) {
        let shutdown = Shutdown::new();
        (
            ProdValveNet::with_bounds(
                shutdown.clone(),
                Duration::from_millis(400),
                Duration::from_millis(400),
            ),
            shutdown,
        )
    }

    fn temp_dest() -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().expect("a temp dir");
        let dest = dir.path().join("package.zip");
        (dir, dest)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_body_under_the_cap_downloads_with_its_sha256() {
        let server = serve(1000).await;
        let (net, _) = net();
        let (_dir, dest) = temp_dest();
        let done = net
            .download(&server.address("/ok"), &dest, 1000)
            .await
            .expect("served");
        assert_eq!(done.bytes, 1000);
        let bytes = std::fs::read(&dest).expect("the file");
        assert_eq!(bytes.len(), 1000);
        assert_eq!(done.sha256, hex(&Sha256::digest(&bytes)));
        let body = net
            .get(&server.address("/ok"), 1000)
            .await
            .expect("served as text");
        assert_eq!(body.len(), 1000);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_body_one_byte_over_the_cap_is_oversize_and_leaves_no_file() {
        let server = serve(1001).await;
        let (net, _) = net();
        for path in ["/ok", "/chunked"] {
            let (_dir, dest) = temp_dest();
            let answer = net.download(&server.address(path), &dest, 1000).await;
            assert_eq!(answer, Err(NetCode::Oversize), "{path}");
            assert!(!dest.exists(), "{path} left a file");
            let text = net.get(&server.address(path), 1000).await;
            assert_eq!(text, Err(NetCode::Oversize), "{path}");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_redirect_is_a_failed_status_and_its_target_is_never_requested() {
        let server = serve(10).await;
        let (net, _) = net();
        let (_dir, dest) = temp_dest();
        assert_eq!(
            net.download(&server.address("/redirect"), &dest, 1000)
                .await,
            Err(NetCode::Status)
        );
        assert_eq!(
            net.get(&server.address("/redirect"), 1000).await,
            Err(NetCode::Status)
        );
        assert_eq!(
            net.get(&server.address("/missing"), 1000).await,
            Err(NetCode::Status)
        );
        assert_eq!(server.requests_for("/target"), 0);
        assert!(!dest.exists());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_stalled_server_is_a_timeout_within_the_bound() {
        let server = serve(10).await;
        let (net, _) = net();
        let (_dir, dest) = temp_dest();
        // The process's one client is built on first use (a TLS trust store read), which is not what is timed here.
        assert!(client().is_some(), "the client builds");
        let started = std::time::Instant::now();
        let answer = net.download(&server.address("/stall"), &dest, 1000).await;
        assert_eq!(answer, Err(NetCode::Timeout));
        assert!(started.elapsed() < Duration::from_secs(5), "bounded");
        assert!(!dest.exists(), "a timed-out download leaves no file");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_refused_connection_is_a_connect_failure() {
        // Bind to learn a free port, then close the listener: nothing answers there.
        let port = {
            let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
            listener.local_addr().expect("addr").port()
        };
        // Not `net()`: Windows retries a refused connection for about 2 s, past its 400 ms bound, and answers `Timeout`
        // there. The bound here sits above the client's 10 s connect timeout, so only the refusal can end the request.
        let bound = Duration::from_secs(20);
        let net = ProdValveNet::with_bounds(Shutdown::new(), bound, bound);
        let answer = net.get(&format!("http://127.0.0.1:{port}/ok"), 1000).await;
        assert_eq!(answer, Err(NetCode::Connect));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_quit_cancels_the_download_removes_the_file_and_releases_the_registrant() {
        let server = serve(10).await;
        let shutdown = Shutdown::new();
        let net = ProdValveNet::with_bounds(
            shutdown.clone(),
            Duration::from_secs(20),
            Duration::from_secs(20),
        );
        let (_dir, dest) = temp_dest();
        let address = server.address("/stall");
        let running = {
            let (net, dest) = (net.clone(), dest.clone());
            tokio::spawn(async move { net.download(&address, &dest, 1000).await })
        };
        while server.accepted.load(Ordering::SeqCst) == 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        // The registry names the download while it runs: the server stalls, so only the cancel ends it.
        assert_eq!(shutdown.held(), ["steambridge-drm"]);
        // Draining cancels the token as a quit does. Its answer is not read: the download may let go of its name
        // between the cancel and the drain's own look at the registry.
        let _ = shutdown.drain(Duration::ZERO);
        assert_eq!(
            running.await.expect("joined"),
            Err(NetCode::Cancelled),
            "a quit ends the download"
        );
        assert!(!dest.exists(), "a cancelled download leaves no file");
        assert!(
            shutdown.drain(Duration::ZERO).is_empty(),
            "no registrant remains once the call ended"
        );
        // A call made after the quit does nothing at all.
        let (_dir2, dest2) = temp_dest();
        assert_eq!(
            net.download(&server.address("/ok"), &dest2, 1000).await,
            Err(NetCode::Cancelled)
        );
        assert!(!dest2.exists());
        assert_eq!(server.requests_for("/ok"), 0);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn no_registrant_remains_after_any_arm() {
        let server = serve(10).await;
        let (net, shutdown) = net();
        let (_dir, dest) = temp_dest();
        let _ = net.download(&server.address("/ok"), &dest, 5).await;
        let _ = net.get(&server.address("/redirect"), 5).await;
        let _ = net.get(&server.address("/stall"), 5).await;
        assert!(shutdown.drain(Duration::ZERO).is_empty());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_existing_destination_is_never_overwritten() {
        let server = serve(10).await;
        let (net, _) = net();
        let (_dir, dest) = temp_dest();
        std::fs::write(&dest, b"kept").expect("a file");
        let answer = net.download(&server.address("/ok"), &dest, 100).await;
        assert_eq!(answer, Err(NetCode::Io));
        assert_eq!(std::fs::read(&dest).expect("still there"), b"kept");
    }

    #[test]
    fn the_codes_name_no_address_path_or_response() {
        for code in [
            NetCode::Timeout,
            NetCode::Connect,
            NetCode::Request,
            NetCode::Status,
            NetCode::Oversize,
            NetCode::Io,
            NetCode::Cancelled,
        ] {
            let word = code.as_str();
            assert!(word.bytes().all(|b| b.is_ascii_lowercase()), "{word}");
        }
    }
}
