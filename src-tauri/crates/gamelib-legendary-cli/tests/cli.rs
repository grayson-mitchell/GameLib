use std::process::Command;

use gamelib_testutil::FakeHome;

fn cli() -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_gamelib-legendary-cli"));
    c.env_clear();
    c
}

/// Copy the golden `init-two-games` seed (`installed.json` and `metadata/`) into legendary's config folder under
/// `user_data`, where the CLI's context reads it.
fn seed_two_games(user_data: &std::path::Path) {
    let seed = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../gamelib-legendary/tests/fixtures/golden/library/seed/init-two-games");
    let config = user_data.join("legendaryConfig").join("legendary");
    std::fs::create_dir_all(config.join("metadata")).unwrap();
    std::fs::copy(seed.join("installed.json"), config.join("installed.json")).unwrap();
    for entry in std::fs::read_dir(seed.join("metadata")).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(
            entry.path(),
            config.join("metadata").join(entry.file_name()),
        )
        .unwrap();
    }
}

#[test]
fn game_info_finds_a_title_of_the_seeded_library() {
    let home = FakeHome::new("legendary-cli-");
    let user_data = home.root().join("userData");
    seed_two_games(&user_data);
    let run = |app: &str| {
        let out = cli()
            .args(["op", "legendary_game_info"])
            .arg(format!(r#"[{{"appName":"{app}"}}]"#))
            .arg("--user-data")
            .arg(&user_data)
            .arg("--offline")
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        assert_eq!(out.status.code(), Some(0), "{stderr}");
        assert!(!stderr.contains("was not found in library"), "{stderr}");
        let stdout = String::from_utf8(out.stdout).unwrap();
        serde_json::from_str::<serde_json::Value>(stdout.trim()).unwrap()
    };
    let one = run("OracleOne");
    assert_eq!(one["title"], "Oracle One", "{one}");
    assert_eq!(one["is_installed"], true, "{one}");
    assert_eq!(
        one["install"]["install_path"], "/Games/Oracle/OracleOne",
        "{one}"
    );
    let two = run("OracleTwo");
    assert_eq!(two["is_installed"], false, "{two}");
}

#[test]
fn an_eos_op_is_handed_the_runner_host() {
    let home = FakeHome::new("legendary-cli-");
    // A refused removal (`confirmed: false`) answers `false` and never runs legendary, but only once the op
    // got its trailing runner host: without it the op answers `legendary_eos_remove:bad-args`.
    let out = cli()
        .args(["op", "legendary_eos_remove", r#"[{"confirmed":false}]"#])
        .arg("--user-data")
        .arg(home.root().join("userData"))
        .arg("--offline")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(stdout.trim()).unwrap(),
        serde_json::json!(false)
    );
}

#[test]
fn ops_lists_every_op_one_name_per_line() {
    let out = cli().arg("ops").output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    let printed = String::from_utf8(out.stdout).unwrap();
    let names: Vec<&str> = printed.lines().collect();
    let want: Vec<&str> = gamelib_legendary::OPS
        .iter()
        .chain(gamelib_legendary::CLI_ONLY_OPS)
        .copied()
        .collect();
    assert_eq!(names, want);
    assert!(names.contains(&"legendary_is_logged_in"));
}

#[test]
fn is_logged_in_follows_user_json_under_the_given_user_data() {
    let home = FakeHome::new("legendary-cli-");
    let user_data = home.root().join("userData");
    let run = || {
        let out = cli()
            .args(["op", "legendary_is_logged_in", "[]", "--user-data"])
            .arg(&user_data)
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    };
    assert_eq!(run(), "false");
    let config = user_data.join("legendaryConfig").join("legendary");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(config.join("user.json"), "{}").unwrap();
    assert_eq!(run(), "true");
}

#[test]
fn a_bad_argument_exits_two_with_the_fixed_literal() {
    let home = FakeHome::new("legendary-cli-");
    let out = cli()
        .args([
            "op",
            "legendary_is_logged_in",
            r#"["/Users/someone/secret"]"#,
            "--user-data",
        ])
        .arg(home.root().join("userData"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(stderr.trim(), "legendary_is_logged_in:bad-args");
    assert!(!stderr.contains("secret"));
}

#[test]
fn json_args_that_are_not_an_array_exit_two() {
    let home = FakeHome::new("legendary-cli-");
    let out = cli()
        .args(["op", "legendary_is_logged_in", "{}", "--user-data"])
        .arg(home.root())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn an_unknown_op_exits_two_and_names_it() {
    let home = FakeHome::new("legendary-cli-");
    let out = cli()
        .args(["op", "legendary_nope", "[]", "--user-data"])
        .arg(home.root())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr).trim(),
        "unknown op: legendary_nope"
    );
}

#[test]
fn usage_errors_exit_64() {
    for args in [
        vec![],
        vec!["nonsense"],
        vec!["ops", "extra"],
        vec!["op", "legendary_is_logged_in", "[]"],
        vec!["op", "legendary_is_logged_in", "[]", "--offline"],
        vec!["op"],
    ] {
        let out = cli().args(&args).output().unwrap();
        assert_eq!(out.status.code(), Some(64), "{args:?}");
    }
}

#[test]
fn the_offline_flag_is_accepted_before_or_after_user_data() {
    let home = FakeHome::new("legendary-cli-");
    let user_data = home.root().join("userData");
    for before_user_data in [false, true] {
        let mut c = cli();
        c.args(["op", "legendary_is_logged_in", "[]"]);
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
        assert_eq!(String::from_utf8(out.stdout).unwrap().trim(), "false");
    }
}

#[test]
fn an_offline_refresh_says_why_it_skipped_on_stderr_and_keeps_stdout_json() {
    let home = FakeHome::new("legendary-cli-");
    let user_data = home.root().join("userData");
    let config = user_data.join("legendaryConfig").join("legendary");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(config.join("user.json"), "{}").unwrap();
    let out = cli()
        .args(["op", "legendary_refresh", "[]", "--user-data"])
        .arg(&user_data)
        .arg("--offline")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert!(
        stderr.contains("Epic is Offline right now, cannot update game list!"),
        "{stderr}"
    );
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(!stdout.contains("Epic is Offline"), "{stdout}");
    let value: serde_json::Value = serde_json::from_str(stdout.trim()).unwrap();
    assert_eq!(value, serde_json::json!({"stderr": "", "stdout": ""}));
}
