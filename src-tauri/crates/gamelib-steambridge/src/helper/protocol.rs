//! The helper's binary wire frame, ported from `src/backend/storeManagers/steam/bridge/protocol.ts`.
//!
//! The real wire code lives in C on both ends (`bridge_transact()` in the generated shim and the read loop in
//! `bridge_helper.c`); this module is the Rust side's single source of truth for the layout. Every field is
//! little-endian, and both request and response frames lead with a 4-byte length that EXCLUDES ITSELF:
//!
//! - request: `[u32 total_len][u32 request_id][u16 ordinal][u16 slot][arg blob]`
//! - response: `[u32 total_len][u32 request_id][u8 status][ret blob]`
//!
//! The CONTROL ordinal ([`CONTROL_ORDINAL`]) reuses the request shape for the readiness probe's HEALTH, WHOAMI
//! and HELLO frames. HELLO carries the per-spawn secret (64 lowercase hex) in its arg blob, optionally
//! followed by one role byte ([`HELLO_ROLE_PROBE`]).
//!
//! The declared length is checked against [`MAX_FRAME_BYTES`] right after the 4-byte prefix is read, before
//! any slice or allocation of the body (T-24-03, carried as T-96-03). Nothing here is gated by OS: it is pure.
//!
//! No error holds payload bytes, so a frame error is safe to log (T-28-04).

/// Hard cap on a frame's DECLARED length (the `total_len` field), enforced before the body is touched.
pub const MAX_FRAME_BYTES: usize = 65536;

/// Ordinal of the flat `SteamAPI_*` exports.
pub const INTERFACE_ORDINAL_FLAT: u16 = 0;
/// Ordinal of `ISteamUser` (SteamUser023).
pub const INTERFACE_ORDINAL_USER: u16 = 1;
/// Ordinal of `ISteamFriends` (SteamFriends018).
pub const INTERFACE_ORDINAL_FRIENDS: u16 = 2;

/// Reserved ordinal of the CONTROL frame, never a real Steamworks interface.
pub const CONTROL_ORDINAL: u16 = 0xffff;

/// Env var carrying the per-spawn secret from the backend to the helper (never argv).
pub const BRIDGE_SECRET_ENV: &str = "GAMELIB_BRIDGE_SECRET";

/// The secret's length in ASCII hex characters (32 random bytes).
pub const BRIDGE_SECRET_HEX_LEN: usize = 64;

/// The one optional role byte after HELLO's secret: the backend readiness probe. It authenticates the
/// connection but suppresses the helper's `HELLO  shim attached` line.
pub const HELLO_ROLE_PROBE: u8 = 0x01;

/// Response status: ok.
pub const STATUS_OK: u8 = 0;
/// Response status: generic error (or, on a CONTROL WHOAMI, not yet inited against a live session).
pub const STATUS_ERR: u8 = 1;

/// A one-byte WHOAMI error blob: InitFlat succeeded but the SteamUser accessor could not be resolved.
pub const WHOAMI_ERR_REASON_ACCESSOR_MISSING: u8 = 0x02;
/// A one-byte WHOAMI error blob: Mac Steam is parked at its sign-in screen.
pub const WHOAMI_ERR_REASON_NOT_SIGNED_IN: u8 = 0x03;
/// A one-byte WHOAMI error blob: Steam holds the account but is not logged on.
pub const WHOAMI_ERR_REASON_NOT_LOGGED_ON: u8 = 0x04;

const LENGTH_FIELD_BYTES: usize = 4;
/// request_id + ordinal + slot: what a request's `total_len` counts besides the arg blob.
const REQUEST_HEADER_BYTES: usize = 8;
/// request_id + status: what a response's `total_len` counts besides the return blob.
const RESPONSE_HEADER_BYTES: usize = 5;

/// A CONTROL slot. Slots 3, 13 and 14 have no variant: they are retired, and an old shim could still send
/// them, so never reuse them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlSlot {
    /// Answerable at process start, before `SteamAPI_InitFlat` completes.
    Health,
    /// Answerable ok plus the SteamID64 only after a successful init.
    Whoami,
    /// The shim's once-per-connection proof it talks to a per-appId GameLib helper (D-51-01).
    Hello,
    /// The shim reports a flat API version it could not serve (D-53-07).
    ReportVersion,
    /// The shim reports the game's own `SteamAPI_Init` result (D-53-15).
    ReportInit,
    /// The shim drains queued Steam callbacks (Phase 55).
    DrainCallbacks,
    /// The shim reports the first call of a per-version x64 sret null-object slot.
    ReportNullSret,
    /// The shim reports the first call of a locally-answered method.
    ReportStubCall,
    /// The shim's `RequestCurrentStats` fallback.
    RequestCurrentStats,
    /// The shim reports a relayed callback it dispatched or held.
    ReportCbDispatch,
    /// The shim pops one completed call result (Phase 58).
    DrainCallResults,
    /// The shim pops one server-browser event (Phase 58).
    DrainServerEvents,
    /// The shim reports a game's registration of an unlisted callback id.
    ReportCbRegister,
}

impl ControlSlot {
    /// The slot's wire number.
    pub fn number(self) -> u16 {
        match self {
            ControlSlot::Health => 0,
            ControlSlot::Whoami => 1,
            ControlSlot::Hello => 2,
            ControlSlot::ReportVersion => 4,
            ControlSlot::ReportInit => 5,
            ControlSlot::DrainCallbacks => 6,
            ControlSlot::ReportNullSret => 7,
            ControlSlot::ReportStubCall => 8,
            ControlSlot::RequestCurrentStats => 9,
            ControlSlot::ReportCbDispatch => 10,
            ControlSlot::DrainCallResults => 11,
            ControlSlot::DrainServerEvents => 12,
            ControlSlot::ReportCbRegister => 15,
        }
    }
}

/// Why a frame was refused. No field holds payload bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameError {
    /// The declared (or built) length is above [`MAX_FRAME_BYTES`].
    TooLarge {
        /// The length the frame declared.
        declared: usize,
    },
    /// The buffer holds fewer bytes than the frame needs.
    Truncated {
        /// The bytes the frame needs.
        need: usize,
        /// The bytes available.
        have: usize,
    },
    /// A field is out of range (a secret that is not 64 lowercase hex characters).
    Range,
}

/// A decoded request frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedRequest {
    /// Correlates the response on the persistent connection.
    pub request_id: u32,
    /// The interface ordinal, or [`CONTROL_ORDINAL`].
    pub ordinal: u16,
    /// The method or control slot.
    pub slot: u16,
    /// The raw little-endian arg blob.
    pub arg: Vec<u8>,
    /// Bytes this frame took from the buffer (length prefix included).
    pub consumed: usize,
}

/// A decoded response frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedResponse {
    /// Echoes the request.
    pub request_id: u32,
    /// [`STATUS_OK`] or [`STATUS_ERR`] (the byte as sent).
    pub status: u8,
    /// The return blob.
    pub ret_blob: Vec<u8>,
    /// Bytes this frame took from the buffer (length prefix included).
    pub consumed: usize,
}

fn read_u32(buf: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([buf[at], buf[at + 1], buf[at + 2], buf[at + 3]])
}

fn read_u16(buf: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([buf[at], buf[at + 1]])
}

/// Reads the length prefix and applies the cap and the header floor, before the body is sliced (T-96-03).
/// Returns the frame's end offset.
fn checked_frame_end(buf: &[u8], header_bytes: usize) -> Result<usize, FrameError> {
    if buf.len() < LENGTH_FIELD_BYTES {
        return Err(FrameError::Truncated {
            need: LENGTH_FIELD_BYTES,
            have: buf.len(),
        });
    }
    let total_len = read_u32(buf, 0) as usize;
    if total_len > MAX_FRAME_BYTES {
        return Err(FrameError::TooLarge {
            declared: total_len,
        });
    }
    if total_len < header_bytes {
        return Err(FrameError::Truncated {
            need: header_bytes,
            have: total_len,
        });
    }
    let frame_end = LENGTH_FIELD_BYTES + total_len;
    if buf.len() < frame_end {
        return Err(FrameError::Truncated {
            need: frame_end,
            have: buf.len(),
        });
    }
    Ok(frame_end)
}

/// Encodes a request frame.
pub fn encode_request(
    request_id: u32,
    ordinal: u16,
    slot: u16,
    arg: &[u8],
) -> Result<Vec<u8>, FrameError> {
    let total_len = REQUEST_HEADER_BYTES + arg.len();
    if total_len > MAX_FRAME_BYTES {
        return Err(FrameError::TooLarge {
            declared: total_len,
        });
    }
    let mut out = Vec::with_capacity(LENGTH_FIELD_BYTES + total_len);
    out.extend_from_slice(&(total_len as u32).to_le_bytes());
    out.extend_from_slice(&request_id.to_le_bytes());
    out.extend_from_slice(&ordinal.to_le_bytes());
    out.extend_from_slice(&slot.to_le_bytes());
    out.extend_from_slice(arg);
    Ok(out)
}

/// Decodes a request frame from the head of `buf`. The declared length is checked against
/// [`MAX_FRAME_BYTES`] before the arg blob is sliced.
pub fn decode_request(buf: &[u8]) -> Result<DecodedRequest, FrameError> {
    let frame_end = checked_frame_end(buf, REQUEST_HEADER_BYTES)?;
    Ok(DecodedRequest {
        request_id: read_u32(buf, 4),
        ordinal: read_u16(buf, 8),
        slot: read_u16(buf, 10),
        arg: buf[12..frame_end].to_vec(),
        consumed: frame_end,
    })
}

/// Encodes a response frame.
pub fn encode_response(
    request_id: u32,
    status: u8,
    ret_blob: &[u8],
) -> Result<Vec<u8>, FrameError> {
    let total_len = RESPONSE_HEADER_BYTES + ret_blob.len();
    if total_len > MAX_FRAME_BYTES {
        return Err(FrameError::TooLarge {
            declared: total_len,
        });
    }
    let mut out = Vec::with_capacity(LENGTH_FIELD_BYTES + total_len);
    out.extend_from_slice(&(total_len as u32).to_le_bytes());
    out.extend_from_slice(&request_id.to_le_bytes());
    out.push(status);
    out.extend_from_slice(ret_blob);
    Ok(out)
}

/// Decodes a response frame from the head of `buf`, with the same T-96-03 ordering as [`decode_request`].
pub fn decode_response(buf: &[u8]) -> Result<DecodedResponse, FrameError> {
    let frame_end = checked_frame_end(buf, RESPONSE_HEADER_BYTES)?;
    Ok(DecodedResponse {
        request_id: read_u32(buf, 4),
        status: buf[8],
        ret_blob: buf[9..frame_end].to_vec(),
        consumed: frame_end,
    })
}

/// Builds a CONTROL request frame (reserved [`CONTROL_ORDINAL`]) with an empty arg blob.
pub fn encode_control(request_id: u32, slot: ControlSlot) -> Result<Vec<u8>, FrameError> {
    encode_request(request_id, CONTROL_ORDINAL, slot.number(), &[])
}

/// Builds the CONTROL HELLO request carrying the launch secret: the 64 ASCII hex bytes, optionally followed
/// by ONE role byte. A secret that is not exactly 64 lowercase hex characters is [`FrameError::Range`].
pub fn encode_hello(
    request_id: u32,
    secret: &str,
    role: Option<u8>,
) -> Result<Vec<u8>, FrameError> {
    let bytes = secret.as_bytes();
    let valid = bytes.len() == BRIDGE_SECRET_HEX_LEN
        && bytes
            .iter()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b));
    if !valid {
        return Err(FrameError::Range);
    }
    let mut blob = bytes.to_vec();
    if let Some(r) = role {
        blob.push(r);
    }
    encode_request(
        request_id,
        CONTROL_ORDINAL,
        ControlSlot::Hello.number(),
        &blob,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn health_control_frame_is_byte_exact() {
        let frame = encode_control(1, ControlSlot::Health).unwrap();
        assert_eq!(frame, vec![0x08, 0, 0, 0, 0x01, 0, 0, 0, 0xff, 0xff, 0, 0]);
    }

    #[test]
    fn health_control_frame_decodes() {
        let frame = encode_control(1, ControlSlot::Health).unwrap();
        let d = decode_request(&frame).unwrap();
        assert_eq!(d.request_id, 1);
        assert_eq!(d.ordinal, 0xffff);
        assert_eq!(d.slot, 0);
        assert!(d.arg.is_empty());
        assert_eq!(d.consumed, 12);
    }

    #[test]
    fn oversized_declared_length_is_refused_before_the_body() {
        // A 4-byte prefix declaring 65537 and no body at all: the cap answers, not Truncated.
        let buf = (MAX_FRAME_BYTES as u32 + 1).to_le_bytes();
        assert_eq!(
            decode_request(&buf),
            Err(FrameError::TooLarge {
                declared: MAX_FRAME_BYTES + 1
            })
        );
        assert_eq!(
            decode_response(&buf),
            Err(FrameError::TooLarge {
                declared: MAX_FRAME_BYTES + 1
            })
        );
    }

    #[test]
    fn short_buffer_is_truncated() {
        assert_eq!(
            decode_request(&[1, 2, 3]),
            Err(FrameError::Truncated { need: 4, have: 3 })
        );
        // declares 8 but only 6 bytes follow the prefix
        let mut buf = vec![8, 0, 0, 0];
        buf.extend_from_slice(&[0; 6]);
        assert_eq!(
            decode_request(&buf),
            Err(FrameError::Truncated { need: 12, have: 10 })
        );
    }

    #[test]
    fn declared_length_below_header_is_truncated() {
        let buf = [2, 0, 0, 0, 9, 9];
        assert_eq!(
            decode_request(&buf),
            Err(FrameError::Truncated { need: 8, have: 2 })
        );
        assert_eq!(
            decode_response(&buf),
            Err(FrameError::Truncated { need: 5, have: 2 })
        );
    }

    #[test]
    fn request_round_trips_with_an_arg_blob() {
        let frame = encode_request(0xdead_beef, 1, 7, &[1, 2, 3]).unwrap();
        let d = decode_request(&frame).unwrap();
        assert_eq!(
            (d.request_id, d.ordinal, d.slot, d.arg.as_slice()),
            (0xdead_beef, 1, 7, &[1u8, 2, 3][..])
        );
        assert_eq!(d.consumed, frame.len());
    }

    #[test]
    fn response_round_trips_and_reports_consumed() {
        let mut frame = encode_response(9, STATUS_ERR, &[WHOAMI_ERR_REASON_NOT_SIGNED_IN]).unwrap();
        let first_len = frame.len();
        frame.extend_from_slice(&[0xaa, 0xbb]); // the next frame's first bytes
        let d = decode_response(&frame).unwrap();
        assert_eq!(d.request_id, 9);
        assert_eq!(d.status, STATUS_ERR);
        assert_eq!(d.ret_blob, vec![3]);
        assert_eq!(d.consumed, first_len);
    }

    #[test]
    fn encode_refuses_a_frame_above_the_cap() {
        let big = vec![0u8; MAX_FRAME_BYTES];
        assert_eq!(
            encode_request(1, 0, 0, &big),
            Err(FrameError::TooLarge {
                declared: MAX_FRAME_BYTES + REQUEST_HEADER_BYTES
            })
        );
        assert_eq!(
            encode_response(1, 0, &big),
            Err(FrameError::TooLarge {
                declared: MAX_FRAME_BYTES + RESPONSE_HEADER_BYTES
            })
        );
        // exactly at the cap is fine
        let fits = vec![0u8; MAX_FRAME_BYTES - REQUEST_HEADER_BYTES];
        assert!(encode_request(1, 0, 0, &fits).is_ok());
    }

    #[test]
    fn hello_carries_the_secret_and_an_optional_role() {
        let plain = encode_hello(3, SECRET, None).unwrap();
        let d = decode_request(&plain).unwrap();
        assert_eq!((d.ordinal, d.slot), (CONTROL_ORDINAL, 2));
        assert_eq!(d.arg, SECRET.as_bytes());

        let probe = encode_hello(3, SECRET, Some(HELLO_ROLE_PROBE)).unwrap();
        let d = decode_request(&probe).unwrap();
        assert_eq!(d.arg.len(), BRIDGE_SECRET_HEX_LEN + 1);
        assert_eq!(*d.arg.last().unwrap(), HELLO_ROLE_PROBE);
    }

    #[test]
    fn hello_refuses_a_secret_that_is_not_64_lowercase_hex() {
        assert_eq!(encode_hello(1, "", None), Err(FrameError::Range));
        assert_eq!(encode_hello(1, &SECRET[1..], None), Err(FrameError::Range));
        assert_eq!(
            encode_hello(1, &SECRET.to_uppercase(), None),
            Err(FrameError::Range)
        );
        let mut non_hex = SECRET.to_string();
        non_hex.replace_range(0..1, "g");
        assert_eq!(encode_hello(1, &non_hex, None), Err(FrameError::Range));
        let long = format!("{SECRET}0");
        assert_eq!(encode_hello(1, &long, None), Err(FrameError::Range));
    }

    #[test]
    fn every_control_slot_number_matches_protocol_ts() {
        let table = [
            (ControlSlot::Health, 0),
            (ControlSlot::Whoami, 1),
            (ControlSlot::Hello, 2),
            (ControlSlot::ReportVersion, 4),
            (ControlSlot::ReportInit, 5),
            (ControlSlot::DrainCallbacks, 6),
            (ControlSlot::ReportNullSret, 7),
            (ControlSlot::ReportStubCall, 8),
            (ControlSlot::RequestCurrentStats, 9),
            (ControlSlot::ReportCbDispatch, 10),
            (ControlSlot::DrainCallResults, 11),
            (ControlSlot::DrainServerEvents, 12),
            (ControlSlot::ReportCbRegister, 15),
        ];
        for (slot, n) in table {
            assert_eq!(slot.number(), n, "{slot:?}");
        }
        // 3, 13 and 14 are retired: no variant maps to them.
        let numbers: Vec<u16> = table.iter().map(|(s, _)| s.number()).collect();
        for retired in [3u16, 13, 14] {
            assert!(!numbers.contains(&retired));
        }
    }

    #[test]
    fn constants_match_protocol_ts() {
        assert_eq!(
            (
                INTERFACE_ORDINAL_FLAT,
                INTERFACE_ORDINAL_USER,
                INTERFACE_ORDINAL_FRIENDS
            ),
            (0, 1, 2)
        );
        assert_eq!(BRIDGE_SECRET_ENV, "GAMELIB_BRIDGE_SECRET");
        assert_eq!(
            (
                WHOAMI_ERR_REASON_ACCESSOR_MISSING,
                WHOAMI_ERR_REASON_NOT_SIGNED_IN,
                WHOAMI_ERR_REASON_NOT_LOGGED_ON
            ),
            (2, 3, 4)
        );
        assert_eq!((STATUS_OK, STATUS_ERR), (0, 1));
    }
}
