//! The connect's retry against local fakes only: a TLS server on 127.0.0.1 with an expired
//! certificate and an in-memory Steam server. Nothing here leaves the machine.

use std::io::Write as _;
use std::net::{SocketAddr, TcpListener};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::Duration;

use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine as _;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::{CertificateError, ServerConfig, ServerConnection};
use steam_vent::{NetMessageHeader, RawNetMessage};
use steam_vent_proto::steammessages_clientserver::cmsg_client_license_list::License;
use steam_vent_proto::steammessages_clientserver_login::{
    CMsgClientLogon, CMsgClientLogonResponse,
};
use steam_vent_proto::RpcMessageWithKind;
use tokio::sync::mpsc;

use super::*;
use crate::connect::rustls_error;
use crate::error::test_capture;

/// A certificate for 127.0.0.1 and api.steampowered.com that expired on 2020-02-01, and its key.
/// The key is a throwaway made for this test and protects nothing.
const EXPIRED_CERT: &str = "MIIBgDCCASagAwIBAgIUNTAN7GFqBJ8ZKhbqjGxZG1YmSTkwCgYIKoZIzj0EAwIwFDESMBAGA1UEAwwJMTI3LjAuMC4xMB4XDTIwMDEwMTAwMDAwMFoXDTIwMDIwMTAwMDAwMFowFDESMBAGA1UEAwwJMTI3LjAuMC4xMFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEpIxo4C553FZ+iAtIfdhdzFmJb47BHIbdTkXL2OjRryzNrLRgIAHryEWRTLtCbYs+5zcqzu0H+ApFjz0bIfBxU6NWMFQwHQYDVR0OBBYEFJfVwIWC+bwlasZ0/86YZo/NO3qOMCUGA1UdEQQeMByHBH8AAAGCFGFwaS5zdGVhbXBvd2VyZWQuY29tMAwGA1UdEwEB/wQCMAAwCgYIKoZIzj0EAwIDSAAwRQIhAO2JUDPEkMiU0kYTmy4Cb+vkg5x/55Yx2H9kXw5vqq5bAiArhR4Gi+rQpl7e4rg9nvtRVABNcMDj4tKjVJoqZIwUaQ==";
const EXPIRED_KEY: &str = "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgekG3XFZkTz4yj6wz7v2vN60S67XTWUV147NLLrdrD0ChRANCAASkjGjgLnncVn6IC0h92F3MWYlvjsEcht1ORcvY6NGvLM2stGAgAevIRZFMu0Jtiz7nNyrO7Qf4CkWPPRsh8HFT";

const LICENSED_PACKAGE: u32 = 4321;
const STEAM_ID: u64 = 76_561_198_000_000_001;

/// A token steam-vent can parse. Not a real one.
fn test_token() -> RefreshTokenSecret {
    let payload = URL_SAFE_NO_PAD.encode(format!(
        r#"{{"iss":"steam","sub":"{STEAM_ID}","exp":4102444800}}"#
    ));
    RefreshTokenSecret::new(format!("test.{payload}.signature"))
}

/// No captured line holds the token, the steam id or a server address.
fn assert_log_is_clean(lines: &[String]) {
    let token = test_token();
    let payload = token.expose().split('.').nth(1).unwrap().to_string();
    for line in lines {
        for secret in [
            token.expose(),
            payload.as_str(),
            &STEAM_ID.to_string(),
            "127.0.0.1",
            "cm.fake",
            "cm.one",
            "api.steampowered.com",
        ] {
            assert!(!line.contains(secret), "{line}");
        }
    }
}

fn three_servers() -> Vec<String> {
    ["cm.one:443", "cm.two:443", "cm.three:443"]
        .map(String::from)
        .to_vec()
}

/// A TLS server with the expired certificate. The receiver gets one value per connection: whether
/// the handshake finished.
fn expired_server() -> (SocketAddr, Receiver<bool>) {
    let cert = CertificateDer::from(STANDARD.decode(EXPIRED_CERT).unwrap());
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(
        STANDARD.decode(EXPIRED_KEY).unwrap(),
    ));
    let config = Arc::new(
        ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![cert], key)
            .unwrap(),
    );
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
            let mut tls = ServerConnection::new(config.clone()).unwrap();
            while tls.is_handshaking() {
                if tls.complete_io(&mut stream).is_err() {
                    break;
                }
            }
            let _ = stream.flush();
            if tx.send(!tls.is_handshaking()).is_err() {
                break;
            }
        }
    });
    (addr, rx)
}

/// Every connection the server saw so far, and at least one: none finished its handshake.
fn assert_refused(outcomes: &Receiver<bool>) {
    assert_eq!(outcomes.recv_timeout(Duration::from_secs(10)), Ok(false));
    loop {
        match outcomes.recv_timeout(Duration::from_millis(100)) {
            Ok(finished) => assert!(!finished),
            Err(RecvTimeoutError::Timeout) => break,
            Err(RecvTimeoutError::Disconnected) => panic!("the fake server died"),
        }
    }
}

/// An in-memory Steam server. Counts logons and answers each with `eresult`, or not at all.
async fn fake_steam(
    eresult: Option<i32>,
    logons: Arc<AtomicUsize>,
) -> Result<UnAuthenticatedConnection, ConnectionError> {
    // The frame type is steam-vent's `BytesMut`, inferred: this crate does not name `bytes`.
    let (out_tx, mut out_rx) = mpsc::unbounded_channel();
    let (in_tx, in_rx) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Some(frame) = out_rx.recv().await {
            if RawNetMessage::read(frame).unwrap().kind != CMsgClientLogon::KIND {
                continue;
            }
            logons.fetch_add(1, Ordering::SeqCst);
            let Some(eresult) = eresult else { continue };
            let mut response = CMsgClientLogonResponse::default();
            response.set_eresult(eresult);
            // Zero would make the client send heartbeats without a pause.
            response.set_heartbeat_seconds(60);
            let reply = RawNetMessage::from_message(NetMessageHeader::default(), response).unwrap();
            let _ = in_tx.send(Ok::<_, NetworkError>(reply.into_bytes()));
            if eresult == 1 {
                let mut license = License::default();
                license.set_package_id(LICENSED_PACKAGE);
                let list = CMsgClientLicenseList {
                    licenses: vec![license],
                    ..Default::default()
                };
                let list = RawNetMessage::from_message(NetMessageHeader::default(), list).unwrap();
                let _ = in_tx.send(Ok(list.into_bytes()));
            }
        }
    });
    let sender =
        futures_util::sink::unfold(out_tx, |tx: mpsc::UnboundedSender<_>, msg| async move {
            tx.send(msg).map_err(|_| NetworkError::EOF)?;
            Ok::<_, NetworkError>(tx)
        });
    let receiver =
        futures_util::stream::unfold(
            in_rx,
            |mut rx| async move { rx.recv().await.map(|v| (v, rx)) },
        );
    UnAuthenticatedConnection::from_sender_receiver(Box::pin(sender), receiver.boxed()).await
}

/// The dial the tests drive: the first `bad_lists` list tries fail, the rest give `servers`. A
/// local address is opened by the real `SteamDial`; any other is the in-memory server.
struct ScriptedDial {
    bad_lists: usize,
    servers: Vec<String>,
    eresult: Option<i32>,
    lists: AtomicUsize,
    opens: AtomicUsize,
    logons: Arc<AtomicUsize>,
}

impl ScriptedDial {
    fn new(servers: &[String], eresult: Option<i32>) -> Self {
        crate::install_crypto_provider();
        Self {
            bad_lists: 0,
            servers: servers.to_vec(),
            eresult,
            lists: AtomicUsize::new(0),
            opens: AtomicUsize::new(0),
            logons: Arc::default(),
        }
    }

    fn counts(&self) -> (usize, usize, usize) {
        (
            self.lists.load(Ordering::SeqCst),
            self.opens.load(Ordering::SeqCst),
            self.logons.load(Ordering::SeqCst),
        )
    }
}

fn one_server(addr: &str) -> ServerList {
    ServerList::new(vec!["127.0.0.1:1".parse().unwrap()], vec![addr.to_string()]).unwrap()
}

impl Dial for ScriptedDial {
    async fn directory(&self, attempt: usize) -> Result<ServerList, Failed> {
        self.lists.fetch_add(1, Ordering::SeqCst);
        if attempt < self.bad_lists {
            return Err(list_failed("certificate"));
        }
        Ok(ServerList::new(vec!["127.0.0.1:1".parse().unwrap()], self.servers.clone()).unwrap())
    }

    async fn open(&self, servers: &ServerList) -> Result<UnAuthenticatedConnection, Failed> {
        self.opens.fetch_add(1, Ordering::SeqCst);
        let url = servers.pick_ws();
        if url.starts_with("wss://127.0.0.1:") {
            let addr = url
                .trim_start_matches("wss://")
                .trim_end_matches("/cmsocket/");
            return SteamDial.open(&one_server(addr)).await;
        }
        fake_steam(self.eresult, self.logons.clone())
            .await
            .map_err(|_| Failed {
                error: CmError::Closed,
                cause: "network",
            })
    }
}

#[tokio::test]
async fn the_real_dial_refuses_an_expired_certificate() {
    crate::install_crypto_provider();
    let (addr, outcomes) = expired_server();
    let servers = one_server(&addr.to_string());

    let failed = match SteamDial.open(&servers).await {
        Ok(_) => panic!("an expired certificate was accepted"),
        Err(f) => f,
    };
    assert_eq!(failed.cause, "certificate");
    assert_eq!(failed.error, CmError::Closed);

    let error = match UnAuthenticatedConnection::connect(&servers).await {
        Ok(_) => panic!("an expired certificate was accepted"),
        Err(e) => e,
    };
    assert!(
        matches!(
            rustls_error(&error),
            Some(rustls::Error::InvalidCertificate(
                CertificateError::Expired | CertificateError::ExpiredContext { .. }
            ))
        ),
        "{:?}",
        rustls_error(&error)
    );
    assert_refused(&outcomes);
}

#[tokio::test]
async fn an_anonymous_connect_gets_past_a_bad_list_answer_and_an_expired_server() {
    let (addr, outcomes) = expired_server();
    let mut dial = ScriptedDial::new(&[addr.to_string(), "cm.fake:443".into()], Some(1));
    dial.bad_lists = 1;
    test_capture::take();

    let conn = anon_over(&dial).await.expect("the second server logs on");

    assert!(conn.conn().is_ok());
    assert_eq!(dial.counts(), (2, 2, 1));
    assert_refused(&outcomes);
    let lines = test_capture::take();
    assert_log_is_clean(&lines);
    assert_eq!(
        lines,
        vec![
            "CM connect step=server-list tries=2 causes=certificate result=ok",
            "CM connect step=server tries=2 causes=certificate result=ok",
        ]
    );
}

#[tokio::test]
async fn a_signed_in_connect_gets_past_an_expired_server() {
    let (addr, outcomes) = expired_server();
    let dial = ScriptedDial::new(&[addr.to_string(), "cm.fake:443".into()], Some(1));
    test_capture::take();

    let authed = authed_over(&dial, &test_token(), 7)
        .await
        .expect("the second server logs on");

    assert_eq!(authed.steam_id, STEAM_ID);
    assert_eq!(
        authed
            .licenses
            .iter()
            .map(|l| l.package_id)
            .collect::<Vec<_>>(),
        vec![LICENSED_PACKAGE]
    );
    assert_eq!(dial.counts(), (1, 2, 1));
    assert_refused(&outcomes);
    assert_log_is_clean(&test_capture::take());
}

#[tokio::test]
async fn a_refused_logon_is_sent_once_on_one_server() {
    test_capture::take();

    let dial = ScriptedDial::new(&three_servers(), Some(5));
    let refused = authed_over(&dial, &test_token(), 7).await.err();
    assert_eq!(refused, Some(CmError::EResult(5)));
    assert_eq!(dial.counts(), (1, 1, 1));

    let dial = ScriptedDial::new(&three_servers(), Some(84));
    let refused = authed_over(&dial, &test_token(), 7).await.err();
    assert_eq!(refused, Some(CmError::Protocol("RateLimited".into())));
    assert_eq!(dial.counts(), (1, 1, 1));

    // "Try another server" is not followed either.
    let dial = ScriptedDial::new(&three_servers(), Some(48));
    let refused = anon_over(&dial).await.err();
    assert_eq!(refused, Some(CmError::EResult(48)));
    assert_eq!(dial.counts(), (1, 1, 1));

    assert_log_is_clean(&test_capture::take());
}

#[tokio::test(start_paused = true)]
async fn an_unanswered_logon_is_sent_once_and_left_to_the_callers_timeout() {
    test_capture::take();
    let bound = Duration::from_secs(15);

    let dial = ScriptedDial::new(&three_servers(), None);
    assert!(tokio::time::timeout(bound, anon_over(&dial)).await.is_err());
    assert_eq!(dial.counts(), (1, 1, 1));

    let dial = ScriptedDial::new(&three_servers(), None);
    let token = test_token();
    assert!(tokio::time::timeout(bound, authed_over(&dial, &token, 7))
        .await
        .is_err());
    assert_eq!(dial.counts(), (1, 1, 1));

    assert_log_is_clean(&test_capture::take());
}

/// Not on Windows: the system checker there may go online to look up an unknown root, and these
/// tests must not use the network. The socket test above covers Windows.
#[cfg(not(windows))]
#[tokio::test]
async fn the_list_request_refuses_an_expired_certificate() {
    crate::install_crypto_provider();
    let (addr, outcomes) = expired_server();
    test_capture::take();

    let failed = match list_request(list_client(&[addr]).no_proxy()).await {
        Ok(_) => panic!("an expired certificate was accepted"),
        Err(f) => f,
    };

    assert_eq!(failed.cause, "certificate");
    assert_eq!(failed.error, CmError::Discovery);
    assert_refused(&outcomes);
    assert_log_is_clean(&test_capture::take());
}
