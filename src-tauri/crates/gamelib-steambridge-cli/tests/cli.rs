use std::process::Command;

/// The built binary, with an empty environment: it reads none.
fn cli() -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_gamelib-steambridge-cli"));
    c.env_clear();
    c
}

#[test]
fn list_prints_the_ops_sorted() {
    let out = cli().arg("--list").output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        r#"["verdict_parse"]"#
    );
}

#[test]
fn verdict_parse_prints_a_valid_record_as_rust_reads_it() {
    let arg = serde_json::json!({
        "record": {
            "steamApi": "x64",
            "somethingNew": 1,
            "launchTarget": { "executable": "Bin\\g.exe", "installdir": "Game" }
        }
    })
    .to_string();
    let out = cli().args(["verdict_parse", &arg]).output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["steamApi"], "x64");
    assert_eq!(v["launchTarget"]["executable"], "Bin\\g.exe");
    // An unknown member is dropped, not refused (zod's non-strict object).
    assert!(v.get("somethingNew").is_none());
}

#[test]
fn verdict_parse_prints_null_for_a_record_that_fails_the_shape() {
    for record in [
        serde_json::json!({ "steamApi": "arm" }),
        serde_json::json!({ "userRoute": null }),
        serde_json::json!({ "launchTarget": { "executable": "", "installdir": "x" } }),
        serde_json::json!([]),
        serde_json::json!(null),
    ] {
        let arg = serde_json::json!({ "record": record }).to_string();
        let out = cli().args(["verdict_parse", &arg]).output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{record}");
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "null");
    }
}

#[test]
fn bad_args_exit_2_with_one_fixed_word_and_no_stdout() {
    for arg in ["{}", r#"{"record":{},"extra":1}"#, "[]", r#""x""#] {
        let out = cli().args(["verdict_parse", arg]).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{arg}");
        assert!(out.stdout.is_empty());
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(err.trim(), "verdict_parse:bad-args");
    }
    let out = cli().args(["nope", "{}"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr).trim(),
        "nope:unknown-op"
    );
}

#[test]
fn usage_errors_exit_64() {
    assert_eq!(cli().output().unwrap().status.code(), Some(64));
    let out = cli().args(["verdict_parse", "not json"]).output().unwrap();
    assert_eq!(out.status.code(), Some(64));
    assert_eq!(
        cli().arg("--bogus").output().unwrap().status.code(),
        Some(64)
    );
}
