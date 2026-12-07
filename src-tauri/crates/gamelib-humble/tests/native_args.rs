//! The argument decode of every remaining Humble renderer channel (Phase 94, 94-28, D-16: the Rust decode is
//! the schema). 94-28 proved it against what the zod schemas accepted and rejected; 94-29 deleted those schemas
//! with the TypeScript registrations, so the manifest `src/common/types/ipc/nativeChannels.json` is the
//! cross-check now: every channel is in it, in the `humble` slice, of the right kind, and its valid and invalid
//! vectors decode the way the manifest says.
//!
//! The renderer's value never reaches a rejection (T-94-55): a rejection is a fixed path and code.

use gamelib_humble::{
    renderer_channel, ArgRejection, KeyArgs, MachineArgs, RendererArgs, ID_MAX_UNITS, OPS,
    RENDERER_CHANNELS,
};
use serde_json::{json, Value};

const MANIFEST: &str = include_str!("../../../../src/common/types/ipc/nativeChannels.json");

/// What one shape accepts: the renderer's list and the op's list it decodes to.
fn accepted(shape: RendererArgs) -> Vec<(Vec<Value>, Vec<Value>)> {
    let long = "x".repeat(ID_MAX_UNITS);
    match shape {
        RendererArgs::None => vec![(vec![], vec![])],
        RendererArgs::MachineName => vec![
            (
                vec![json!("cactus_steam")],
                vec![json!({ "machineName": "cactus_steam" })],
            ),
            // The longest accepted name, and a non-ASCII one (counted in UTF-16 units).
            (vec![json!(long)], vec![json!({ "machineName": long })]),
            (
                vec![json!("caf\u{e9}_game")],
                vec![json!({ "machineName": "caf\u{e9}_game" })],
            ),
        ],
        RendererArgs::KeyIdentity => vec![
            (
                vec![json!({ "gamekey": "GK1", "machineName": "cactus_steam" })],
                vec![json!({ "gamekey": "GK1", "machineName": "cactus_steam" })],
            ),
            // Key order is the renderer's business, not the schema's.
            (
                vec![json!({ "machineName": "m", "gamekey": long })],
                vec![json!({ "gamekey": long, "machineName": "m" })],
            ),
        ],
    }
}

/// What one shape rejects, with the fixed path and code it answers. Empty, extra, wrong-type and
/// over-length arguments are all here.
fn rejected(shape: RendererArgs) -> Vec<(Vec<Value>, ArgRejection)> {
    let too_long = "x".repeat(ID_MAX_UNITS + 1);
    // 129 astral characters are 258 UTF-16 units but only 129 chars: zod counts units.
    let too_long_units = "\u{1F600}".repeat(ID_MAX_UNITS / 2 + 1);
    match shape {
        RendererArgs::None => vec![
            (vec![json!(1)], ("(args)", "too_big")),
            (vec![json!("x")], ("(args)", "too_big")),
            (vec![json!(null)], ("(args)", "too_big")),
            (vec![json!({}), json!({})], ("(args)", "too_big")),
        ],
        RendererArgs::MachineName => vec![
            (vec![], ("(args)", "too_small")),
            (vec![json!("a"), json!("b")], ("(args)", "too_big")),
            (vec![json!("")], ("0", "too_small")),
            (vec![json!(too_long)], ("0", "too_big")),
            (vec![json!(too_long_units)], ("0", "too_big")),
            (vec![json!(1)], ("0", "invalid_type")),
            (vec![json!(null)], ("0", "invalid_type")),
            (vec![json!({ "machineName": "m" })], ("0", "invalid_type")),
            (vec![json!(["m"])], ("0", "invalid_type")),
        ],
        RendererArgs::KeyIdentity => vec![
            (vec![], ("(args)", "too_small")),
            (
                vec![json!({ "gamekey": "g", "machineName": "m" }), json!(1)],
                ("(args)", "too_big"),
            ),
            (vec![json!("g")], ("0", "invalid_type")),
            (vec![json!(null)], ("0", "invalid_type")),
            (vec![json!(["g", "m"])], ("0", "invalid_type")),
            (
                vec![json!({ "gamekey": "g", "machineName": "m", "extra": 1 })],
                ("0", "unrecognized_keys"),
            ),
            (
                vec![json!({ "gamekey": "g" })],
                ("0.machineName", "invalid_type"),
            ),
            (
                vec![json!({ "machineName": "m" })],
                ("0.gamekey", "invalid_type"),
            ),
            (
                vec![json!({ "gamekey": 1, "machineName": "m" })],
                ("0.gamekey", "invalid_type"),
            ),
            (
                vec![json!({ "gamekey": "g", "machineName": null })],
                ("0.machineName", "invalid_type"),
            ),
            (
                vec![json!({ "gamekey": "", "machineName": "m" })],
                ("0.gamekey", "too_small"),
            ),
            (
                vec![json!({ "gamekey": "g", "machineName": "" })],
                ("0.machineName", "too_small"),
            ),
            (
                vec![json!({ "gamekey": too_long, "machineName": "m" })],
                ("0.gamekey", "too_big"),
            ),
            (
                vec![json!({ "gamekey": "g", "machineName": too_long })],
                ("0.machineName", "too_big"),
            ),
        ],
    }
}

#[test]
fn the_table_names_exactly_the_seventeen_remaining_channels() {
    let invokes: Vec<&str> = RENDERER_CHANNELS
        .iter()
        .filter(|c| !c.send)
        .map(|c| c.channel)
        .collect();
    let sends: Vec<&str> = RENDERER_CHANNELS
        .iter()
        .filter(|c| c.send)
        .map(|c| c.channel)
        .collect();
    assert_eq!(RENDERER_CHANNELS.len(), 17);
    assert_eq!(invokes.len(), 15);
    assert_eq!(sends, ["humbleDisconnect", "humbleStopLogin"]);
    // Sorted and unique, like OPS.
    assert!(RENDERER_CHANNELS
        .windows(2)
        .all(|w| w[0].channel < w[1].channel));
    // The two 94-13 channels are native already and are not here.
    assert!(renderer_channel("humbleGetGiftedAt").is_none());
    assert!(renderer_channel("humbleGetOwnershipOverrides").is_none());
    assert!(renderer_channel("humbleRunValidation").is_none());
    assert!(renderer_channel("").is_none());
}

#[test]
fn every_channel_is_in_the_manifest_and_runs_a_real_op() {
    let manifest: Value = serde_json::from_str(MANIFEST).expect("the manifest parses");
    let channels = manifest["channels"].as_object().expect("channels object");
    for c in RENDERER_CHANNELS {
        let spec = channels
            .get(c.channel)
            .unwrap_or_else(|| panic!("{} is not in the manifest", c.channel));
        assert_eq!(spec["slice"], "humble", "{}", c.channel);
        assert_eq!(
            spec["kind"],
            if c.send { "send" } else { "invoke" },
            "{}: the manifest kind and the table disagree",
            c.channel
        );
        assert!(
            OPS.contains(&c.op),
            "{} runs no known op: {}",
            c.channel,
            c.op
        );
    }
}

/// The manifest's own valid and invalid vectors against the decode: a valid vector decodes, an invalid one is
/// rejected, so the manifest the router tests and the decode the handlers run cannot disagree.
#[test]
fn the_manifest_vectors_decode_the_way_the_manifest_says() {
    let manifest: Value = serde_json::from_str(MANIFEST).expect("the manifest parses");
    let channels = manifest["channels"].as_object().expect("channels object");
    for c in RENDERER_CHANNELS {
        let spec = &channels[c.channel];
        let vectors = |key: &str| -> Vec<Vec<Value>> {
            spec[key]
                .as_array()
                .unwrap_or_else(|| panic!("{} has no {key} vectors", c.channel))
                .iter()
                .map(|v| v.as_array().expect("a vector is an argument list").clone())
                .collect()
        };
        for valid in vectors("valid") {
            assert!(
                c.args.decode(&valid).is_ok(),
                "{}: the decode rejects the manifest's valid vector {valid:?}",
                c.channel
            );
        }
        let invalid = vectors("invalid");
        assert!(!invalid.is_empty(), "{} has no invalid vector", c.channel);
        for bad in invalid {
            assert!(
                c.args.decode(&bad).is_err(),
                "{}: the decode accepts the manifest's invalid vector {bad:?}",
                c.channel
            );
        }
    }
}

#[test]
fn every_channel_decodes_its_accepted_examples_to_the_op_arguments() {
    for c in RENDERER_CHANNELS {
        let examples = accepted(c.args);
        assert!(
            !examples.is_empty(),
            "{} has no accepted example",
            c.channel
        );
        for (renderer, op_args) in examples {
            assert_eq!(
                c.args.decode(&renderer),
                Ok(op_args.clone()),
                "{} rejected an accepted example",
                c.channel
            );
            // The op's own strict decode takes what the channel hands it.
            match (c.args, op_args.as_slice()) {
                (RendererArgs::None, []) => {}
                (RendererArgs::MachineName, [one]) => {
                    serde_json::from_value::<MachineArgs>(one.clone())
                        .unwrap_or_else(|_| panic!("{}: the op cannot decode", c.channel));
                }
                (RendererArgs::KeyIdentity, [one]) => {
                    serde_json::from_value::<KeyArgs>(one.clone())
                        .unwrap_or_else(|_| panic!("{}: the op cannot decode", c.channel));
                }
                other => panic!("{}: unexpected op arguments {other:?}", c.channel),
            }
        }
    }
}

#[test]
fn every_channel_rejects_at_least_two_bad_examples_with_a_fixed_path_and_code() {
    for c in RENDERER_CHANNELS {
        let examples = rejected(c.args);
        assert!(
            examples.len() >= 2,
            "{} has fewer than two rejected examples",
            c.channel
        );
        for (renderer, expected) in examples {
            let got = c.args.decode(&renderer);
            assert_eq!(
                got,
                Err(expected),
                "{}: wrong answer for {renderer:?}",
                c.channel
            );
        }
    }
}

#[test]
fn a_rejection_never_carries_the_renderers_value() {
    // The rejection type is two `&'static str`, so a value cannot be in it; this pins the literals.
    let secret = "SECRET-GAMEKEY-VALUE";
    let attempts = [
        (
            RendererArgs::KeyIdentity,
            vec![json!({ "gamekey": secret })],
        ),
        (
            RendererArgs::KeyIdentity,
            vec![json!({ "gamekey": secret, "machineName": "m", secret: 1 })],
        ),
        (
            RendererArgs::MachineName,
            vec![json!(secret), json!(secret)],
        ),
        (RendererArgs::None, vec![json!(secret)]),
    ];
    for (shape, args) in attempts {
        let (path, code) = shape.decode(&args).unwrap_err();
        assert!(!path.contains("SECRET") && !code.contains("SECRET"));
        assert!(path.len() <= 32 && code.len() <= 32);
    }
}

#[test]
fn the_op_arguments_of_a_decoded_machine_name_are_the_wrapped_object() {
    // 94-26: the override and gift-link ops take `{ machineName }`, not the renderer's bare string.
    for name in [
        "humbleSetOwnershipOverride",
        "humbleClearOwnershipOverride",
        "humbleRecordGiftLinkOpened",
    ] {
        let c = renderer_channel(name).expect("a machine-name channel");
        assert_eq!(c.args, RendererArgs::MachineName);
        assert_eq!(
            c.args.decode(&[json!("cactus_steam")]),
            Ok(vec![json!({ "machineName": "cactus_steam" })])
        );
    }
    for name in [
        "humbleMarkRedeemed",
        "humbleUndoRedeemed",
        "humbleGetRevealedKeyValue",
        "humbleRevealKey",
    ] {
        let c = renderer_channel(name).expect("a key-identity channel");
        assert_eq!(c.args, RendererArgs::KeyIdentity);
    }
}
