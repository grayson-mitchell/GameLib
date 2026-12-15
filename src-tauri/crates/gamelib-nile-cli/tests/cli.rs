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
