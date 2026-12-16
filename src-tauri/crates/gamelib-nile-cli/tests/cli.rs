//! The headless front end end to end: the tracer op `nile_test_echo` through the CLI, `dispatch_sync`, `dispatch`
//! and `guarded` to JSON on stdout. The dev-dependency on `gamelib-nile` with `testing` is what puts the echo op in
//! the binary these tests spawn.

use std::process::Command;

use gamelib_testutil::FakeHome;

fn cli() -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_gamelib-nile-cli"));
    c.env_clear();
    c
}

#[test]
fn the_echo_op_prints_its_number_on_stdout() {
    let home = FakeHome::new("nile-cli-");
    let out = cli()
        .args(["op", "nile_test_echo", r#"[{"n":7}]"#, "--user-data"])
        .arg(home.root().join("userData"))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert_eq!(String::from_utf8(out.stdout).unwrap().trim(), "7");
}

#[test]
fn a_bad_argument_exits_two_with_the_fixed_literal_and_no_echo() {
    let home = FakeHome::new("nile-cli-");
    let out = cli()
        .args([
            "op",
            "nile_test_echo",
            r#"[{"n":"/Users/someone/secret"}]"#,
            "--user-data",
        ])
        .arg(home.root().join("userData"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(stderr.trim(), "nile_test_echo:bad-args");
    assert!(!stderr.contains("secret"));
    assert!(out.stdout.is_empty());
}

#[test]
fn json_args_that_are_not_an_array_exit_two() {
    let home = FakeHome::new("nile-cli-");
    let out = cli()
        .args(["op", "nile_test_echo", "{}", "--user-data"])
        .arg(home.root())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
}

#[test]
fn an_unknown_op_exits_two_and_names_it() {
    let home = FakeHome::new("nile-cli-");
    let out = cli()
        .args(["op", "nile_nope", "[]", "--user-data"])
        .arg(home.root())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr).trim(),
        "unknown op: nile_nope"
    );
}

#[test]
fn usage_errors_exit_64() {
    for args in [
        vec![],
        vec!["nonsense"],
        vec!["ops", "extra"],
        vec!["op", "nile_test_echo", "[]"],
        vec!["op", "nile_test_echo", "[]", "--offline"],
        vec!["op"],
    ] {
        let out = cli().args(&args).output().unwrap();
        assert_eq!(out.status.code(), Some(64), "{args:?}");
    }
}

#[test]
fn ops_lists_the_release_ops_one_name_per_line() {
    let out = cli().arg("ops").output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    let printed = String::from_utf8(out.stdout).unwrap();
    let names: Vec<&str> = printed.lines().collect();
    let want: Vec<String> = gamelib_nile::ops()
        .into_iter()
        .chain(gamelib_nile::cli_only_ops())
        .map(str::to_string)
        .collect();
    assert_eq!(names, want);
    // The test ops are never in a release listing.
    assert!(!names.iter().any(|n| n.starts_with("nile_test_")));
}

#[test]
fn the_offline_flag_is_accepted_before_or_after_user_data() {
    let home = FakeHome::new("nile-cli-");
    let user_data = home.root().join("userData");
    for before_user_data in [false, true] {
        let mut c = cli();
        c.args(["op", "nile_test_echo", r#"[{"n":3}]"#]);
        if before_user_data {
            c.arg("--offline").arg("--user-data").arg(&user_data);
        } else {
            c.arg("--user-data").arg(&user_data).arg("--offline");
        }
        let out = c.output().unwrap();
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(String::from_utf8(out.stdout).unwrap().trim(), "3");
    }
}

/// The path of `gamelib-nile-stub`, the stand-in the nile crate builds behind its `harness` feature. A bin of another
/// package has no `CARGO_BIN_EXE_` variable here, so it is found beside this package's own binary, and built there when
/// it is not (`cargo test -p gamelib-nile --features harness` builds it, and so does this).
fn stub_path() -> std::path::PathBuf {
    let cli = std::path::Path::new(env!("CARGO_BIN_EXE_gamelib-nile-cli"));
    let dir = cli.parent().expect("the cli binary has a directory");
    let name = format!("gamelib-nile-stub{}", std::env::consts::EXE_SUFFIX);
    let stub = dir.join(&name);
    if !stub.exists() {
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let target = dir
            .parent()
            .expect("the cli binary sits in a profile directory");
        let status = Command::new(cargo)
            .args(["build", "-p", "gamelib-nile", "--features", "harness"])
            .args(["--bin", "gamelib-nile-stub", "--target-dir"])
            .arg(target)
            .status()
            .expect("cargo could not be started");
        assert!(status.success(), "building gamelib-nile-stub failed");
    }
    assert!(stub.exists(), "no {name} beside the cli binary");
    stub
}

/// `nile_probe_session` end to end from the CLI: the stub is the user's alternative nile, it prints the refresh-failure
/// line a dead token prints, and the op answers `expired` with the epoch the run began under.
#[test]
fn nile_probe_session_answers_expired_for_a_refresh_failure() {
    let home = FakeHome::new("nile-cli-");
    let user_data = home.root().join("userData");
    std::fs::create_dir_all(&user_data).unwrap();
    let stub = stub_path();
    std::fs::write(
        user_data.join("config.json"),
        serde_json::json!({ "version": "v0", "defaultSettings": { "altNileBin": stub } })
            .to_string(),
    )
    .unwrap();
    let script = home.root().join("script.json");
    std::fs::write(
        &script,
        serde_json::json!({
            "stderr": "WARNING [AUTH]:\tFailed to refresh the token <Response [401]>\n",
            "code": 0
        })
        .to_string(),
    )
    .unwrap();

    let mut command = cli();
    command
        .args(["op", "nile_probe_session", "[]", "--user-data"])
        .arg(&user_data)
        .env("NILE_STUB_SCRIPT", &script);
    for key in ["PATH", "SystemRoot"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    let out = command.output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    let answer: serde_json::Value =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {stderr}"));
    assert_eq!(
        answer,
        serde_json::json!({ "outcome": "expired", "epoch": 0 })
    );
}
