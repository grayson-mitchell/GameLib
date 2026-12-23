//! The production probe against a real loopback helper stand-in (96-07 tracer, SC1).
//!
//! One `std::net::TcpListener` on `127.0.0.1:0` per case, on its own thread, scripted per request frame: answer,
//! answer with a wrong id, declare an oversize frame, stay silent, or close. The timing cases assert "at least
//! the stage timeout, at most three times it", so a slow CI host does not flake. Nothing here spawns a process
//! or reads the real HOME.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use gamelib_steambridge::helper::ports::{HelperProbe, ProbeResult};
use gamelib_steambridge::helper::probe::TcpHelperProbe;
use gamelib_steambridge::helper::protocol::{
    decode_request, encode_response, ControlSlot, DecodedRequest, FrameError, HELLO_ROLE_PROBE,
    MAX_FRAME_BYTES, STATUS_ERR, STATUS_OK, WHOAMI_ERR_REASON_ACCESSOR_MISSING,
    WHOAMI_ERR_REASON_NOT_LOGGED_ON, WHOAMI_ERR_REASON_NOT_SIGNED_IN,
};

const SECRET: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const STAGE: Duration = Duration::from_millis(250);
const WHOAMI_STAGE: Duration = Duration::from_millis(1_500);
/// The size of the probe's read buffer: an answer larger than this cannot arrive in one read.
const PROBE_READ_BYTES: usize = 4096;

/// What the stand-in does with the next request frame it reads.
enum Step {
    /// Answers with `status` and the return blob, echoing the request id.
    Answer(u8, Vec<u8>),
    /// Answers with a request id that is not the request's.
    WrongId,
    /// Sends a length prefix declaring more than the frame cap.
    Oversize,
    /// Reads until the client closes, answering nothing.
    Silent,
    /// Closes the connection.
    Close,
}

fn ok() -> Step {
    Step::Answer(STATUS_OK, Vec::new())
}

/// Serves one connection per the steps and answers the requests it read.
fn serve(steps: Vec<Step>) -> (u16, JoinHandle<Vec<DecodedRequest>>) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind loopback");
    let port = listener.local_addr().expect("local addr").port();
    let handle = std::thread::spawn(move || {
        let mut seen = Vec::new();
        let Ok((mut conn, _)) = listener.accept() else {
            return seen;
        };
        conn.set_read_timeout(Some(Duration::from_secs(10))).ok();
        let mut buf: Vec<u8> = Vec::new();
        for step in steps {
            let request = loop {
                match decode_request(&buf) {
                    Ok(request) => break request,
                    Err(FrameError::Truncated { .. }) => {}
                    Err(_) => return seen,
                }
                let mut chunk = [0u8; 512];
                match conn.read(&mut chunk) {
                    Ok(0) | Err(_) => return seen,
                    Ok(n) => buf.extend_from_slice(&chunk[..n]),
                }
            };
            buf.drain(..request.consumed);
            let id = request.request_id;
            seen.push(request);
            match step {
                Step::Answer(status, blob) => {
                    let frame = encode_response(id, status, &blob).expect("response frame");
                    conn.write_all(&frame).expect("write answer");
                }
                Step::WrongId => {
                    let frame = encode_response(id + 1, STATUS_OK, &[]).expect("response frame");
                    conn.write_all(&frame).expect("write answer");
                }
                Step::Oversize => {
                    let declared = 70_000u32;
                    assert!(declared as usize > MAX_FRAME_BYTES);
                    conn.write_all(&declared.to_le_bytes())
                        .expect("write prefix");
                }
                Step::Silent => {
                    let mut chunk = [0u8; 64];
                    while matches!(conn.read(&mut chunk), Ok(n) if n > 0) {}
                    return seen;
                }
                Step::Close => return seen,
            }
        }
        // Keep the socket open until the client is done with it, so a quick answer is never read as a close.
        let mut chunk = [0u8; 64];
        while matches!(conn.read(&mut chunk), Ok(n) if n > 0) {}
        seen
    });
    (port, handle)
}

fn probe(port: u16) -> ProbeResult {
    TcpHelperProbe.probe(port, SECRET)
}

fn timed(port: u16) -> (ProbeResult, Duration) {
    let started = Instant::now();
    let result = probe(port);
    (result, started.elapsed())
}

#[test]
fn a_healthy_helper_answers_health_hello_and_whoami() {
    let (port, server) = serve(vec![ok(), ok(), Step::Answer(STATUS_OK, vec![7; 8])]);
    let result = probe(port);
    assert_eq!(
        result,
        ProbeResult {
            health_ok: true,
            auth_ok: true,
            whoami_ok: true,
            ..ProbeResult::default()
        }
    );
    let requests = server.join().expect("stand-in");
    let slots: Vec<u16> = requests.iter().map(|r| r.slot).collect();
    assert_eq!(
        slots,
        [
            ControlSlot::Health.number(),
            ControlSlot::Hello.number(),
            ControlSlot::Whoami.number()
        ]
    );
    assert!(requests.iter().all(|r| r.request_id == 1));
}

#[test]
fn the_hello_frame_carries_the_secret_and_the_probe_role_byte() {
    let (port, server) = serve(vec![ok(), ok(), ok()]);
    probe(port);
    let requests = server.join().expect("stand-in");
    let hello = &requests[1];
    assert_eq!(hello.slot, ControlSlot::Hello.number());
    assert_eq!(hello.arg.len(), 65, "64 hex characters and one role byte");
    assert_eq!(&hello.arg[..64], SECRET.as_bytes());
    assert_eq!(hello.arg[64], HELLO_ROLE_PROBE);
}

#[test]
fn a_refused_hello_is_not_authenticated_and_asks_nothing_more() {
    let (port, server) = serve(vec![ok(), Step::Answer(STATUS_ERR, Vec::new())]);
    let result = probe(port);
    assert_eq!(
        result,
        ProbeResult {
            health_ok: true,
            auth_ok: false,
            whoami_ok: false,
            ..ProbeResult::default()
        }
    );
    assert_eq!(server.join().expect("stand-in").len(), 2, "no WHOAMI sent");
}

#[test]
fn a_whoami_refusal_with_one_reason_byte_sets_the_matching_flag() {
    let cases = [
        (WHOAMI_ERR_REASON_ACCESSOR_MISSING, "accessor_missing"),
        (WHOAMI_ERR_REASON_NOT_SIGNED_IN, "not_signed_in"),
        (WHOAMI_ERR_REASON_NOT_LOGGED_ON, "not_logged_on"),
    ];
    for (byte, which) in cases {
        let (port, server) = serve(vec![ok(), ok(), Step::Answer(STATUS_ERR, vec![byte])]);
        let r = probe(port);
        server.join().expect("stand-in");
        assert!(r.health_ok && r.auth_ok && !r.whoami_ok && !r.whoami_timed_out);
        let flags = (r.accessor_missing, r.not_signed_in, r.not_logged_on);
        let expected = match which {
            "accessor_missing" => (true, false, false),
            "not_signed_in" => (false, true, false),
            _ => (false, false, true),
        };
        assert_eq!(flags, expected, "{which}");
    }
}

#[test]
fn a_whoami_refusal_with_no_reason_or_an_unknown_one_sets_no_flag() {
    for blob in [Vec::new(), vec![0x09], vec![0x02, 0x03]] {
        let (port, server) = serve(vec![ok(), ok(), Step::Answer(STATUS_ERR, blob)]);
        let r = probe(port);
        server.join().expect("stand-in");
        assert_eq!(
            r,
            ProbeResult {
                health_ok: true,
                auth_ok: true,
                ..ProbeResult::default()
            }
        );
    }
}

#[test]
fn an_unanswered_whoami_times_out_after_about_a_second_and_a_half() {
    let (port, server) = serve(vec![ok(), ok(), Step::Silent]);
    let (r, took) = timed(port);
    server.join().expect("stand-in");
    assert_eq!(
        r,
        ProbeResult {
            health_ok: true,
            auth_ok: true,
            whoami_timed_out: true,
            ..ProbeResult::default()
        }
    );
    assert!(took >= WHOAMI_STAGE, "waited the whole bound: {took:?}");
    assert!(took <= WHOAMI_STAGE * 3, "and not much more: {took:?}");
}

#[test]
fn an_unanswered_health_gives_up_after_about_a_quarter_second_with_nothing_seen() {
    let (port, server) = serve(vec![Step::Silent]);
    let (r, took) = timed(port);
    server.join().expect("stand-in");
    assert_eq!(r, ProbeResult::default());
    assert!(took >= STAGE, "waited the whole bound: {took:?}");
    assert!(took <= STAGE * 3, "and not much more: {took:?}");
}

#[test]
fn an_unanswered_hello_gives_up_with_health_seen_and_no_auth() {
    let (port, server) = serve(vec![ok(), Step::Silent]);
    let (r, took) = timed(port);
    server.join().expect("stand-in");
    assert_eq!(
        r,
        ProbeResult {
            health_ok: true,
            ..ProbeResult::default()
        }
    );
    assert!(took >= STAGE && took <= STAGE * 3, "{took:?}");
}

#[test]
fn an_oversize_frame_a_wrong_id_and_a_closed_socket_end_the_probe_not_ok() {
    let (port, server) = serve(vec![Step::Oversize]);
    assert_eq!(probe(port), ProbeResult::default(), "oversize at HEALTH");
    server.join().expect("stand-in");

    let (port, server) = serve(vec![Step::WrongId]);
    assert_eq!(probe(port), ProbeResult::default(), "wrong id at HEALTH");
    server.join().expect("stand-in");

    let (port, server) = serve(vec![ok(), Step::WrongId]);
    let r = probe(port);
    server.join().expect("stand-in");
    assert_eq!(
        r,
        ProbeResult {
            health_ok: true,
            ..ProbeResult::default()
        },
        "wrong id at HELLO"
    );

    let (port, server) = serve(vec![ok(), ok(), Step::Oversize]);
    let r = probe(port);
    server.join().expect("stand-in");
    assert!(
        r.health_ok && r.auth_ok && !r.whoami_ok,
        "oversize at WHOAMI"
    );

    let (port, server) = serve(vec![Step::Close]);
    let (r, took) = timed(port);
    server.join().expect("stand-in");
    assert_eq!(r, ProbeResult::default(), "closed at HEALTH");
    assert!(
        took < STAGE,
        "a close is answered before the bound: {took:?}"
    );
}

#[test]
fn a_refused_connection_is_all_false() {
    let port = {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind loopback");
        listener.local_addr().expect("local addr").port()
    };
    assert_eq!(probe(port), ProbeResult::default());
}

#[test]
fn a_response_split_across_writes_is_reassembled() {
    // A hand-rolled stand-in: it answers HEALTH in pieces, then goes quiet. The split is made by size, not by timing:
    // the answer is three times what the probe reads at once, so it takes several reads however the writes arrive,
    // and the length prefix goes a byte at a time.
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind loopback");
    let port = listener.local_addr().expect("local addr").port();
    let server = std::thread::spawn(move || {
        let (mut conn, _) = listener.accept().expect("accept");
        conn.set_read_timeout(Some(Duration::from_secs(10))).ok();
        conn.set_nodelay(true).ok();
        let mut chunk = [0u8; 64];
        let n = conn.read(&mut chunk).expect("read HEALTH");
        let request = decode_request(&chunk[..n]).expect("HEALTH frame");
        let blob = vec![0xA5u8; 3 * PROBE_READ_BYTES];
        let frame = encode_response(request.request_id, STATUS_OK, &blob).expect("frame");
        let (prefix, body) = frame.split_at(4);
        for byte in prefix {
            conn.write_all(&[*byte]).expect("write byte");
        }
        conn.write_all(body).expect("write body");
        while matches!(conn.read(&mut chunk), Ok(n) if n > 0) {}
    });
    let r = probe(port);
    server.join().expect("stand-in");
    assert!(r.health_ok, "the truncated frame waited for the rest");
}
