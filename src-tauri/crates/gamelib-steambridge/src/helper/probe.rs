//! The production readiness probe (`probeHealthAndWhoami` twin, D-02, SC1): one short-lived loopback
//! connection to the helper's own port, then HEALTH, HELLO and WHOAMI over it.
//!
//! T-51-01, T-96-15: the probe connects to `127.0.0.1` and nowhere else. The address is built from
//! [`Ipv4Addr::LOCALHOST`] and a port; there is no host argument to hand it a routable interface. The port
//! comes from the own child's appId-matched LISTEN line (the spawn's line handler), never from a caller.
//!
//! The HELLO carries the probe role byte ([`HELLO_ROLE_PROBE`]), so the helper does not log `shim attached`:
//! the census's HELLO line must come from the game's shim, never from GameLib.
//!
//! The stage timers are the TS ones. One 250 ms deadline runs from the connect through the HEALTH and HELLO
//! answers; when HELLO is answered a fresh 1,500 ms deadline starts for WHOAMI (the helper pumps callbacks for
//! at least 150 ms before it answers, and a sign-in's callback burst stretches that). A frame over
//! [`MAX_FRAME_BYTES`](super::protocol::MAX_FRAME_BYTES), a wrong request id or a socket error ends the probe
//! as not ok; a truncated frame waits for more bytes until the deadline. A socket closed by the helper is the
//! same as a silent one, only sooner. A refused HELLO is `auth_ok: false`, never read as not-inited (WR-03,
//! T-96-16). The probe logs nothing and never sees a path; the secret never leaves the HELLO frame (T-28-04).

use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use super::ports::{HelperProbe, ProbeResult};
use super::protocol::{
    decode_response, encode_control, encode_hello, ControlSlot, DecodedResponse, FrameError,
    HELLO_ROLE_PROBE, STATUS_ERR, STATUS_OK, WHOAMI_ERR_REASON_ACCESSOR_MISSING,
    WHOAMI_ERR_REASON_NOT_LOGGED_ON, WHOAMI_ERR_REASON_NOT_SIGNED_IN,
};

/// The fixed request id: each probe opens its own connection, so one request is ever outstanding.
const PROBE_REQUEST_ID: u32 = 1;

/// From the connect through the HEALTH and HELLO answers (`PROBE_TIMEOUT_MS`).
const PROBE_TIMEOUT: Duration = Duration::from_millis(250);

/// From the HELLO answer to the WHOAMI answer (`WHOAMI_TIMEOUT_MS`).
const WHOAMI_TIMEOUT: Duration = Duration::from_millis(1_500);

/// The probe over a real loopback socket.
#[derive(Debug, Clone, Copy, Default)]
pub struct TcpHelperProbe;

impl HelperProbe for TcpHelperProbe {
    fn probe(&self, port: u16, secret: &str) -> ProbeResult {
        run_probe(port, secret)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Health,
    Hello,
    Whoami,
}

/// The result when the stage's answer never came. Only a silent WHOAMI is a timeout: an answered "not inited"
/// and an unanswered WHOAMI are different facts, and the caller polls again on the second.
fn unanswered(stage: Stage, seen: ProbeResult) -> ProbeResult {
    if stage == Stage::Whoami {
        ProbeResult {
            whoami_timed_out: true,
            ..seen
        }
    } else {
        seen
    }
}

fn whoami_result(frame: &DecodedResponse) -> ProbeResult {
    let reason = if frame.status == STATUS_ERR && frame.ret_blob.len() == 1 {
        Some(frame.ret_blob[0])
    } else {
        None
    };
    ProbeResult {
        health_ok: true,
        auth_ok: true,
        whoami_ok: frame.status == STATUS_OK,
        accessor_missing: reason == Some(WHOAMI_ERR_REASON_ACCESSOR_MISSING),
        not_signed_in: reason == Some(WHOAMI_ERR_REASON_NOT_SIGNED_IN),
        not_logged_on: reason == Some(WHOAMI_ERR_REASON_NOT_LOGGED_ON),
        whoami_timed_out: false,
    }
}

fn run_probe(port: u16, secret: &str) -> ProbeResult {
    let mut deadline = Instant::now() + PROBE_TIMEOUT;
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, PROBE_TIMEOUT) else {
        return ProbeResult::default();
    };
    // A frame is a few bytes: send each one at once.
    let _ = stream.set_nodelay(true);
    let _ = stream.set_write_timeout(Some(PROBE_TIMEOUT));

    let mut seen = ProbeResult::default();
    let mut stage = Stage::Health;
    let mut pending: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];

    match encode_control(PROBE_REQUEST_ID, ControlSlot::Health) {
        Ok(frame) if stream.write_all(&frame).is_ok() => {}
        _ => return seen,
    }

    let result = loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break unanswered(stage, seen);
        }
        let _ = stream.set_read_timeout(Some(remaining));
        match stream.read(&mut chunk) {
            // The helper closed the socket: no answer is coming.
            Ok(0) => break unanswered(stage, seen),
            Ok(n) => pending.extend_from_slice(&chunk[..n]),
            // The deadline check above decides whether the wait is over.
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                ) =>
            {
                continue
            }
            Err(_) => break seen,
        }

        let frame = match decode_response(&pending) {
            Ok(frame) => frame,
            Err(FrameError::TooLarge { .. }) | Err(FrameError::Range) => break seen,
            // Truncated: wait for more bytes, up to the deadline.
            Err(FrameError::Truncated { .. }) => continue,
        };
        if frame.request_id != PROBE_REQUEST_ID {
            break seen;
        }
        // One request is outstanding, so nothing may follow its answer.
        pending.clear();

        match stage {
            Stage::Health => {
                if frame.status != STATUS_OK {
                    break ProbeResult::default();
                }
                seen.health_ok = true;
                // WR-03: WHOAMI is auth-only, so authenticate first.
                let hello = encode_hello(PROBE_REQUEST_ID, secret, Some(HELLO_ROLE_PROBE));
                match hello {
                    Ok(bytes) if stream.write_all(&bytes).is_ok() => stage = Stage::Hello,
                    _ => break seen,
                }
            }
            Stage::Hello => {
                if frame.status != STATUS_OK {
                    break ProbeResult {
                        health_ok: true,
                        ..ProbeResult::default()
                    };
                }
                seen.auth_ok = true;
                deadline = Instant::now() + WHOAMI_TIMEOUT;
                match encode_control(PROBE_REQUEST_ID, ControlSlot::Whoami) {
                    Ok(bytes) if stream.write_all(&bytes).is_ok() => stage = Stage::Whoami,
                    _ => break seen,
                }
            }
            Stage::Whoami => break whoami_result(&frame),
        }
    };
    // Every exit path closes the socket (the drop does; the shutdown tells the peer first).
    let _ = stream.shutdown(Shutdown::Both);
    result
}
