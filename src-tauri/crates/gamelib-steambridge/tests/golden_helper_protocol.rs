//! The `helper_protocol` family (96-01) replayed through `gamelib_steambridge::helper::protocol` (96-04): the
//! native helper's wire codec, recorded from the TypeScript `protocol.ts`. Each step's bytes and decoded
//! fields must equal the recording, and each recorded throw must map to the matching [`FrameError`] kind.
//!
//! Two differences between the recording and the Rust codec are structural, not behavioural:
//!
//! - The recorded `threw` names a TypeScript class. One table ([`kind_of_threw`]) maps `FrameTooLargeError`
//!   to [`FrameError::TooLarge`], `FrameTruncatedError` to [`FrameError::Truncated`] and `RangeError` to
//!   [`FrameError::Range`]. The recorded `message` text is TypeScript-internal (it names the TS class's own
//!   wording) and is not compared: the kind is the contract.
//! - The TypeScript codec takes `number`s and refuses an out-of-range uint with a `RangeError`. The Rust
//!   codec takes `u32`, `u16` and `u8`, so an out-of-range input is unrepresentable. The replay narrows each
//!   recorded integer with `try_from` and treats a failed narrowing as the [`FrameError::Range`] the Rust
//!   type system already answered at the call boundary.
//!
//! The family is a pure-vector one: no seed, no port, no clock. Every op must be one this file knows: an
//! unknown op fails the replay rather than being skipped.

mod common;

use common::{load_family, load_family_in, report, Case, Step};
use gamelib_steambridge::helper::protocol::{
    decode_request, decode_response, encode_control, encode_hello, encode_request, encode_response,
    ControlSlot, FrameError, BRIDGE_SECRET_ENV, BRIDGE_SECRET_HEX_LEN, CONTROL_ORDINAL,
    HELLO_ROLE_PROBE, INTERFACE_ORDINAL_FLAT, INTERFACE_ORDINAL_FRIENDS, INTERFACE_ORDINAL_USER,
    MAX_FRAME_BYTES, STATUS_ERR, STATUS_OK, WHOAMI_ERR_REASON_ACCESSOR_MISSING,
    WHOAMI_ERR_REASON_NOT_LOGGED_ON, WHOAMI_ERR_REASON_NOT_SIGNED_IN,
};
use serde_json::{json, Value};

/// The floor this test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it.
const PROTOCOL_FLOOR: usize = 19;

/// Every control slot by its recorded name, in the recording's order.
const SLOTS: [(&str, ControlSlot); 13] = [
    ("health", ControlSlot::Health),
    ("whoami", ControlSlot::Whoami),
    ("hello", ControlSlot::Hello),
    ("reportVersion", ControlSlot::ReportVersion),
    ("reportInit", ControlSlot::ReportInit),
    ("drainCallbacks", ControlSlot::DrainCallbacks),
    ("reportNullSret", ControlSlot::ReportNullSret),
    ("reportStubCall", ControlSlot::ReportStubCall),
    ("requestCurrentStats", ControlSlot::RequestCurrentStats),
    ("reportCbDispatch", ControlSlot::ReportCbDispatch),
    ("drainCallResults", ControlSlot::DrainCallResults),
    ("drainServerEvents", ControlSlot::DrainServerEvents),
    ("reportCbRegister", ControlSlot::ReportCbRegister),
];

/// The retired slots: no variant answers them.
const RETIRED_SLOTS: [u16; 3] = [3, 13, 14];

/// The one table mapping a recorded TypeScript throw to the Rust error kind. `None` for a class this file
/// does not know, which fails the replay.
fn kind_of_threw(threw: &str) -> Option<&'static str> {
    match threw {
        "FrameTooLargeError" => Some("TooLarge"),
        "FrameTruncatedError" => Some("Truncated"),
        "RangeError" => Some("Range"),
        _ => None,
    }
}

fn kind_of_error(e: FrameError) -> &'static str {
    match e {
        FrameError::TooLarge { .. } => "TooLarge",
        FrameError::Truncated { .. } => "Truncated",
        FrameError::Range => "Range",
    }
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn unhex(text: &str) -> Result<Vec<u8>, String> {
    if !text.len().is_multiple_of(2) {
        return Err(format!("odd-length hex `{text}`"));
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).map_err(|_| format!("not hex: `{text}`")))
        .collect()
}

/// A recorded integer narrowed to the Rust parameter type. A value the type cannot hold is the
/// [`FrameError::Range`] the TypeScript codec threw for it.
fn narrow<T: TryFrom<i64>>(v: &Value, key: &str) -> Result<T, FrameError> {
    v.get(key)
        .and_then(Value::as_i64)
        .and_then(|n| T::try_from(n).ok())
        .ok_or(FrameError::Range)
}

fn fill_byte(input: &Value) -> Result<u8, String> {
    let fill = unhex(input["bodyFill"].as_str().ok_or("no bodyFill")?)?;
    match fill.as_slice() {
        [b] => Ok(*b),
        _ => Err("bodyFill is not one byte".to_string()),
    }
}

fn len_of(input: &Value, key: &str) -> Result<usize, String> {
    input[key]
        .as_u64()
        .map(|n| n as usize)
        .ok_or_else(|| format!("no {key}"))
}

/// The frame the declared-length decode cases describe: a 4-byte prefix declaring `declaredLength`, then
/// the header fields, then a fill body, `declaredLength` bytes after the prefix.
fn declared_frame(declared: usize, head: &[u8], fill: u8) -> Vec<u8> {
    let mut frame = Vec::with_capacity(4 + declared);
    frame.extend_from_slice(&(declared as u32).to_le_bytes());
    frame.extend_from_slice(head);
    frame.resize(4 + declared, fill);
    frame
}

/// What one step answered: a value to compare to `result`, or an error kind to compare to `threw`.
enum Answer {
    Value(Value),
    Threw(&'static str),
}

fn answer_of(step: &Step) -> Result<Answer, String> {
    let input = step.input();
    let op = step.op();
    let out = match op {
        "constants" => Ok(Answer::Value(constants())),
        "encodeControl" => {
            let name = input["slot"].as_str().ok_or("no slot")?;
            let slot = SLOTS
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, s)| *s)
                .ok_or_else(|| format!("an unknown control slot `{name}`"))?;
            let id: u32 = narrow(input, "requestId").map_err(|_| "requestId".to_string())?;
            framed(encode_control(id, slot))
        }
        "encodeHello" => {
            let role = input.get("role").map(|r| {
                r.as_u64()
                    .and_then(|n| u8::try_from(n).ok())
                    .ok_or("role".to_string())
            });
            let role = match role {
                None => None,
                Some(r) => Some(r?),
            };
            let id: u32 = narrow(input, "requestId").map_err(|_| "requestId".to_string())?;
            framed(encode_hello(
                id,
                input["secretHex"].as_str().ok_or("no secretHex")?,
                role,
            ))
        }
        "encodeRequest" => {
            let arg = match input.get("argBlob") {
                Some(blob) => unhex(blob.as_str().ok_or("argBlob")?)?,
                None => vec![fill_byte(input)?; len_of(input, "argBlobLength")?],
            };
            match (
                narrow::<u32>(input, "requestId"),
                narrow::<u16>(input, "ordinal"),
                narrow::<u16>(input, "slot"),
            ) {
                (Ok(id), Ok(ordinal), Ok(slot)) => {
                    sized(encode_request(id, ordinal, slot, &arg), input)
                }
                _ => Ok(Answer::Threw(kind_of_error(FrameError::Range))),
            }
        }
        "encodeResponse" => {
            let ret = match input.get("retBlob") {
                Some(blob) => unhex(blob.as_str().ok_or("retBlob")?)?,
                None => vec![fill_byte(input)?; len_of(input, "retBlobLength")?],
            };
            match (
                narrow::<u32>(input, "requestId"),
                narrow::<u8>(input, "status"),
            ) {
                (Ok(id), Ok(status)) => sized(encode_response(id, status, &ret), input),
                _ => Ok(Answer::Threw(kind_of_error(FrameError::Range))),
            }
        }
        "decodeRequest" => {
            let frame = decode_input(input, |id, a, b| {
                let mut head = id.to_le_bytes().to_vec();
                head.extend_from_slice(&a.to_le_bytes());
                head.extend_from_slice(&b.to_le_bytes());
                head
            })?;
            Ok(match decode_request(&frame) {
                Err(e) => Answer::Threw(kind_of_error(e)),
                Ok(d) => {
                    let mut v = json!({
                        "requestId": d.request_id, "ordinal": d.ordinal, "slot": d.slot,
                    });
                    blob_fields(&mut v, input, "argBlob", &d.arg)?;
                    Answer::Value(v)
                }
            })
        }
        "decodeResponse" => {
            let frame = decode_input(input, |id, a, _| {
                let mut head = id.to_le_bytes().to_vec();
                head.push(a as u8);
                head
            })?;
            Ok(match decode_response(&frame) {
                Err(e) => Answer::Threw(kind_of_error(e)),
                Ok(d) => {
                    let mut v = json!({ "requestId": d.request_id, "status": d.status });
                    blob_fields(&mut v, input, "retBlob", &d.ret_blob)?;
                    Answer::Value(v)
                }
            })
        }
        other => Err(format!(
            "a helper_protocol op this replay does not know: {other}"
        )),
    };
    out
}

/// A built frame as `{ frame: <hex> }`, or the error kind it threw.
fn framed(built: Result<Vec<u8>, FrameError>) -> Result<Answer, String> {
    Ok(match built {
        Ok(frame) => Answer::Value(json!({ "frame": hex(&frame) })),
        Err(e) => Answer::Threw(kind_of_error(e)),
    })
}

/// A built frame as `{ frame }` when the recording holds the bytes, or as `{ declaredLength, frameLength }`
/// when the recording holds only the sizes (a 64 KiB frame is not stored as hex).
fn sized(built: Result<Vec<u8>, FrameError>, input: &Value) -> Result<Answer, String> {
    let sizes_only = input.get("argBlobLength").is_some() || input.get("retBlobLength").is_some();
    if !sizes_only {
        return framed(built);
    }
    Ok(match built {
        Err(e) => Answer::Threw(kind_of_error(e)),
        Ok(frame) => Answer::Value(json!({
            "declaredLength": u32::from_le_bytes([frame[0], frame[1], frame[2], frame[3]]),
            "frameLength": frame.len(),
        })),
    })
}

/// The bytes a decode step feeds the codec: the recorded hex `frame`, or the declared-length frame the
/// recorded `declaredLength` describes. `head_of` builds the header after the prefix from the request id
/// and the two header fields (the request's ordinal and slot, the response's status).
fn decode_input(
    input: &Value,
    head_of: impl Fn(u32, u16, u16) -> Vec<u8>,
) -> Result<Vec<u8>, String> {
    if let Some(frame) = input.get("frame") {
        return unhex(frame.as_str().ok_or("frame")?);
    }
    let declared = len_of(input, "declaredLength")?;
    let id: u32 = narrow(input, "requestId").map_err(|_| "requestId".to_string())?;
    let a = input
        .get("ordinal")
        .or_else(|| input.get("status"))
        .and_then(Value::as_u64)
        .ok_or("ordinal or status")? as u16;
    let b = input.get("slot").and_then(Value::as_u64).unwrap_or(0) as u16;
    Ok(declared_frame(
        declared,
        &head_of(id, a, b),
        fill_byte(input)?,
    ))
}

/// The decoded blob as the recording holds it: hex, or (for the 64 KiB cases) its length and whether every
/// byte is the fill.
fn blob_fields(out: &mut Value, input: &Value, name: &str, blob: &[u8]) -> Result<(), String> {
    if input.get("declaredLength").is_some() {
        let fill = fill_byte(input)?;
        out[format!("{name}Length")] = json!(blob.len());
        out[format!("{name}AllFill")] = json!(blob.iter().all(|b| *b == fill));
    } else {
        out[name] = json!(hex(blob));
    }
    Ok(())
}

/// The `constants` result, built from the Rust constants in the recording's shape.
fn constants() -> Value {
    let mut slots = serde_json::Map::new();
    for (name, slot) in SLOTS {
        slots.insert(name.to_string(), json!(slot.number()));
    }
    json!({
        "MAX_FRAME_BYTES": MAX_FRAME_BYTES,
        "CONTROL_ORDINAL": CONTROL_ORDINAL,
        "INTERFACE_ORDINAL": {
            "flat": INTERFACE_ORDINAL_FLAT,
            "user": INTERFACE_ORDINAL_USER,
            "friends": INTERFACE_ORDINAL_FRIENDS,
        },
        "CONTROL_SLOT": Value::Object(slots),
        "retiredSlots": RETIRED_SLOTS,
        "BRIDGE_SECRET_ENV": BRIDGE_SECRET_ENV,
        "BRIDGE_SECRET_HEX_LEN": BRIDGE_SECRET_HEX_LEN,
        "HELLO_ROLE_PROBE": HELLO_ROLE_PROBE,
        "STATUS_OK": STATUS_OK,
        "STATUS_ERR": STATUS_ERR,
        "WHOAMI_ERR_REASON_ACCESSOR_MISSING": WHOAMI_ERR_REASON_ACCESSOR_MISSING,
        "WHOAMI_ERR_REASON_NOT_SIGNED_IN": WHOAMI_ERR_REASON_NOT_SIGNED_IN,
        "WHOAMI_ERR_REASON_NOT_LOGGED_ON": WHOAMI_ERR_REASON_NOT_LOGGED_ON,
    })
}

/// Replays one case; the problems it found, each naming the case and step.
fn replay(case: &Case) -> Vec<String> {
    let mut problems = Vec::new();
    for (i, step) in case.steps().iter().enumerate() {
        let at = format!("{} step {} ({})", case.id, i + 1, step.op());
        let recorded = step.result();
        match answer_of(step) {
            Err(e) => problems.push(format!("{at}: {e}")),
            Ok(Answer::Value(actual)) => {
                if recorded.get("threw").is_some() {
                    problems.push(format!(
                        "{at}: the recording threw {} and the Rust answered {actual}",
                        recorded["threw"]
                    ));
                } else if &actual != recorded {
                    problems.push(format!(
                        "{at}: the Rust answered {actual}, the recording holds {recorded}"
                    ));
                }
            }
            Ok(Answer::Threw(kind)) => match recorded["threw"].as_str() {
                None => problems.push(format!(
                    "{at}: the Rust threw {kind} and the recording holds {recorded}"
                )),
                Some(threw) => match kind_of_threw(threw) {
                    None => problems.push(format!("{at}: an unknown recorded throw `{threw}`")),
                    Some(want) if want != kind => problems.push(format!(
                        "{at}: the recording threw {threw} ({want}) and the Rust threw {kind}"
                    )),
                    Some(_) => {}
                },
            },
        }
    }
    problems
}

#[test]
fn every_helper_protocol_case_replays_through_the_rust_codec() {
    let (cases, manifest) =
        load_family("helper_protocol").expect("the helper_protocol family loads");
    assert!(
        manifest.floor >= PROTOCOL_FLOOR && cases.len() >= PROTOCOL_FLOOR,
        "the family is {} cases, floor {}; this test carries its own floor {PROTOCOL_FLOOR}",
        cases.len(),
        manifest.floor
    );
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in &cases {
        problems.extend(replay(case));
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    report("helper_protocol", compared, manifest.floor);
    assert_eq!(
        compared, manifest.floor,
        "compared count equals the manifest floor"
    );
}

#[test]
fn no_control_slot_answers_a_retired_number() {
    for (name, slot) in SLOTS {
        assert!(
            !RETIRED_SLOTS.contains(&slot.number()),
            "{name} answers a retired slot number {}",
            slot.number()
        );
    }
    for retired in RETIRED_SLOTS {
        assert!(
            SLOTS.iter().all(|(_, s)| s.number() != retired),
            "a variant answers {retired}"
        );
    }
}

#[test]
fn an_unknown_op_fails_rather_than_skips() {
    let value = json!({
        "family": "helper_protocol", "case": "planted", "tag": "none", "platform": "darwin",
        "seed": { "config": null, "library": null, "stores": {}, "files": {} },
        "steps": [{
            "op": "someNewOracleOp", "input": {}, "result": {},
            "rust": [], "emits": [], "bus": [], "opens": [], "spawns": [],
            "files": { "created": [], "removed": [] }, "atMs": 0
        }]
    });
    let case = Case {
        id: "planted".to_string(),
        text: value.to_string(),
        value,
    };
    let problems = replay(&case);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("does not know"), "{problems:?}");
}

/// The empty-family guard and the planted byte: a mutated hex digit in one recorded result fails the replay,
/// on a temp copy so the recording itself is never touched.
#[test]
fn a_mutated_recorded_byte_fails_the_replay() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(common::GOLDEN_ROOT)
        .join("helper_protocol")
        .join("helper_protocol--control-health-frame.json");
    let text = std::fs::read_to_string(&source).expect("the recorded case reads");
    // The recorded health frame is 0800000001000000ffff0000; flip its last digit in the encode result.
    let recorded = "\"frame\": \"0800000001000000ffff0000\"";
    assert!(
        text.contains(recorded),
        "the recorded frame is where this test expects"
    );
    let planted = text.replacen(recorded, "\"frame\": \"0800000001000000ffff0001\"", 1);

    let root = tempfile::tempdir().expect("temp root");
    let dir = root.path().join("helper_protocol");
    std::fs::create_dir_all(&dir).expect("temp family dir");
    std::fs::write(dir.join("MANIFEST.json"), r#"{ "count": 1, "floor": 1 }"#).expect("manifest");
    std::fs::write(
        dir.join("helper_protocol--control-health-frame.json"),
        planted,
    )
    .expect("planted case");
    let (cases, _) = load_family_in(root.path(), "helper_protocol").expect("the temp family loads");
    assert_eq!(cases.len(), 1);
    // The first step is the encode: the mutated recording no longer matches the Rust bytes. (The second
    // step's decode input is the same frame, so it fails too: either is enough.)
    let problems = replay(&cases[0]);
    assert!(
        !problems.is_empty(),
        "a mutated recorded byte must fail the replay"
    );
    assert!(problems[0].contains("encodeControl"), "{problems:?}");
}

#[test]
fn an_empty_family_fails_the_loader() {
    let root = tempfile::tempdir().expect("temp root");
    let dir = root.path().join("helper_protocol");
    std::fs::create_dir_all(&dir).expect("temp family dir");
    std::fs::write(dir.join("MANIFEST.json"), r#"{ "count": 0, "floor": 1 }"#).expect("manifest");
    let err = load_family_in(root.path(), "helper_protocol")
        .expect_err("a family below its floor does not load");
    assert!(err.contains("below the manifest floor"), "{err}");
}
