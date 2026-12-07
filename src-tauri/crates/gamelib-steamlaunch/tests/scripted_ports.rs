//! The scripted ports cover every recording (90.2-05): each step of every case of every family is fed
//! back through the `LaunchCtx` ports the way the Rust ops will call them (each recorded channel to its
//! port, each spawn, kill, open, emit and bus event), and the step must finish clean with every port
//! answering what the TS was answered. Then the refusals: an unscripted call, a call with other
//! arguments, a recorded call never made, a spawn or a kill that differs.

mod common;

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{
    build_ctx, golden_root, load_family_in, report, FakeHome, GoldenCase, GoldenStep, Scripted,
    BASE_MS,
};
use gamelib_steamlaunch::ports::{
    FlightBegin, GameSpawn, LaunchCtx, LaunchStoreName, Signal, SpawnRequest,
};
use serde_json::{json, Value};

/// The one argument object of a recorded call (`Null` for `[]`).
fn one_arg(home: &FakeHome, args: &[Value]) -> Value {
    assert!(
        args.len() <= 1,
        "a recorded call carries at most one argument"
    );
    args.first().map(|a| home.expand(a)).unwrap_or(Value::Null)
}

fn str_of<'a>(args: &'a Value, key: &str) -> &'a str {
    args.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// Drives one recorded `rust` call through the port it maps to and answers what that port answered,
/// in the wire's spelling.
fn call_port(
    ctx: &LaunchCtx,
    home: &FakeHome,
    channel: &str,
    args: &[Value],
) -> Result<Value, String> {
    let arg = one_arg(home, args);
    let unit = |r: Result<(), String>| r.map(|()| Value::Null);
    match channel {
        c if c.starts_with("steamlib_") => ctx.owner.op(c, arg),
        c if c.starts_with("steampoll_") => ctx.poll.op(c, arg),
        c if c.starts_with("steaminstall_") => ctx.install.op(c, arg),
        c if c.starts_with("engine_") => ctx.engine.op(c, arg),
        "steamcm_store_enrich" => ctx.enrich.enrich(arg, Duration::from_secs(15)),
        "steamsvc_note_auth_trigger" => unit(ctx.auth.note(str_of(&arg, "trigger"))),
        "launch_flight_begin" => ctx
            .flights
            .begin(str_of(&arg, "runner"), str_of(&arg, "appName"))
            .map(|begin| match begin {
                FlightBegin::Lead(id) => json!({ "lead": id }),
                FlightBegin::Join(id) => json!({ "join": id }),
            }),
        "launch_flight_wait" => ctx.flights.wait(str_of(&arg, "joinId")),
        "launch_flight_end" => Ok(json!(ctx
            .flights
            .end(str_of(&arg, "flightId"), arg["result"].clone()))),
        "info_recent_add" => unit(ctx.recent.add(arg)),
        "notification_show" => ctx
            .notifier
            .show(str_of(&arg, "title"), str_of(&arg, "body")),
        "steam_window_raise" => ctx.steam_window.raise(),
        other => panic!("no port answers the recorded channel {other}"),
    }
}

/// Feeds `step` back through `ctx`'s ports and asserts each port answered what the recording holds.
fn replay_step(case: &GoldenCase, step: &GoldenStep, ctx: &LaunchCtx, home: &FakeHome) {
    let at = format!("{} step {}", case.case, step.op);
    assert_eq!(ctx.clock.now_ms(), BASE_MS + step.at_ms, "{at}: the clock");
    for call in &step.rust {
        let got = call_port(ctx, home, &call.channel, &call.args);
        let want = call.answer().map(|v| home.expand(&v));
        // A port whose answer is `()` answers `null` here; the recorded reply then carries nothing
        // the Rust can see.
        let comparable = !matches!(
            call.channel.as_str(),
            "steamsvc_note_auth_trigger" | "info_recent_add"
        );
        if comparable || want.is_err() {
            assert_eq!(got, want, "{at}: {}", call.channel);
        }
    }
    for spawn in &step.spawns {
        let argv: Vec<String> = spawn.argv.iter().map(|a| home.expand_text(a)).collect();
        if spawn.class == "game" {
            let got = ctx.spawner.spawn_game(
                GameSpawn {
                    argv,
                    cwd: None,
                    env: Vec::new(),
                    capture: home.path().join("game.log"),
                },
                Box::new(|_| {}),
            );
            assert_eq!(
                got.is_ok(),
                spawn.reply["spawn"] == json!("ok"),
                "{at}: game spawn"
            );
        } else {
            let req = match spawn.timeout_ms {
                Some(ms) => SpawnRequest::helper_output("test", argv, Duration::from_millis(ms)),
                None => SpawnRequest::helper_detached("test", argv),
            };
            let out = ctx.spawner.spawn(req);
            assert_eq!(
                out.code,
                spawn
                    .reply
                    .get("code")
                    .and_then(Value::as_i64)
                    .map(|c| c as i32),
                "{at}: spawn code"
            );
            assert_eq!(
                out.stdout,
                home.expand_text(
                    spawn
                        .reply
                        .get("stdout")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                ),
                "{at}: spawn stdout"
            );
        }
    }
    for kill in &step.kills {
        let sig = match kill.signal.as_str() {
            "SIGTERM" => Signal::Term,
            "SIGKILL" => Signal::Kill,
            other => panic!("{at}: a recorded signal {other}"),
        };
        assert!(
            ctx.kill.signal(kill.pid, kill.stamp, sig).is_ok(),
            "{at}: kill"
        );
    }
    for url in &step.opens {
        ctx.opener.open(&home.expand_text(url)).expect("open");
    }
    for emit in &step.emits {
        ctx.frontend.emit(&emit.channel, home.expand(&emit.args));
    }
    for event in &step.bus {
        ctx.frontend.bus(&event.event, home.expand(&event.payload));
    }
}

#[test]
fn every_recorded_step_of_every_family_replays_through_the_scripted_ports() {
    let root = golden_root();
    let mut families: Vec<String> = fs::read_dir(&root)
        .expect("the golden root lists")
        .filter_map(|e| {
            let e = e.ok()?;
            e.path()
                .is_dir()
                .then(|| e.file_name().into_string().ok())?
        })
        .collect();
    families.sort();
    assert!(families.len() >= 7, "{families:?}");
    let mut total = 0;
    for family in &families {
        let (cases, manifest) = load_family_in(&root, family);
        for case in &cases {
            let home = FakeHome::for_case(case);
            let scripted = Scripted::new(case, &home);
            let ctx = build_ctx(case, &scripted, &home);
            for step in &case.steps {
                scripted.begin(step);
                replay_step(case, step, &ctx, &home);
                if let Err(problems) = scripted.finish() {
                    panic!("{} step {}: {problems:#?}", case.case, step.op);
                }
            }
        }
        report(family, cases.len(), manifest.floor);
        total += cases.len();
    }
    assert!(total >= 320, "{total} cases replayed");
}

/// The first case of `family`, its scripted ports and a ctx over them.
fn fixture(family: &str) -> (GoldenCase, FakeHome, Arc<Scripted>, LaunchCtx) {
    let (cases, _) = load_family_in(&golden_root(), family);
    let case = cases
        .into_iter()
        .find(|c| c.steps.iter().any(|s| !s.rust.is_empty()))
        .expect("a case with a recorded call");
    let home = FakeHome::for_case(&case);
    let scripted = Scripted::new(&case, &home);
    let ctx = build_ctx(&case, &scripted, &home);
    (case, home, scripted, ctx)
}

#[test]
fn an_unscripted_call_or_one_with_other_arguments_is_a_problem() {
    let (case, _home, scripted, ctx) = fixture("launch");
    let step = case
        .steps
        .iter()
        .find(|s| !s.rust.is_empty())
        .expect("a step");

    // A call when nothing is loaded.
    let err = ctx
        .poll
        .op("steampoll_status", Value::Null)
        .expect_err("unrecorded");
    assert_eq!(err, "scripted:steampoll_status:unrecorded");
    let problems = scripted.finish().expect_err("a problem");
    assert!(
        problems[0].contains("holds no further call"),
        "{problems:?}"
    );

    // The first recorded call made with other arguments.
    scripted.begin(step);
    let first = &step.rust[0];
    let err = ctx
        .owner
        .op(&first.channel, json!({ "not": "recorded" }))
        .expect_err("mismatch");
    assert!(err.ends_with(":mismatch"), "{err}");
    let problems = scripted.finish().expect_err("problems");
    assert!(
        problems
            .iter()
            .any(|p| p.contains("the next recorded call is")),
        "{problems:?}"
    );
    // Every recorded call after it was never made.
    assert!(
        problems
            .iter()
            .any(|p| p.contains("the Rust never made it"))
            || step.rust.len() == 1,
        "{problems:?}"
    );
}

#[test]
fn a_recorded_call_spawn_or_emit_the_rust_never_made_is_a_problem() {
    let (_, _, scripted, _) = fixture("launch_watch");
    let (cases, _) = load_family_in(&golden_root(), "launch_watch");
    let step = cases
        .iter()
        .flat_map(|c| c.steps.iter())
        .find(|s| !s.spawns.is_empty())
        .expect("a step with a spawn");
    scripted.begin(step);
    let problems = scripted.finish().expect_err("nothing was done");
    assert!(
        problems.iter().any(|p| p.contains("never ran it")),
        "{problems:?}"
    );
}

#[test]
fn a_spawn_or_kill_that_differs_is_a_problem() {
    let (cases, _) = load_family_in(&golden_root(), "stop");
    let case = cases
        .iter()
        .find(|c| {
            c.steps
                .iter()
                .any(|s| !s.kills.is_empty() && !s.spawns.is_empty())
        })
        .expect("a stop case that spawns and kills");
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    let ctx = build_ctx(case, &scripted, &home);
    let step = case
        .steps
        .iter()
        .find(|s| !s.kills.is_empty())
        .expect("a kill step");
    scripted.begin(step);

    let out = ctx.spawner.spawn(SpawnRequest::helper_output(
        "test",
        vec!["/bin/not-recorded".into()],
        Duration::from_secs(1),
    ));
    assert_eq!(out.stderr, "scripted:spawn:unrecorded");
    let kill = &step.kills[0];
    let err = ctx
        .kill
        .signal(kill.pid, kill.stamp + 1, Signal::Term)
        .err();
    assert_eq!(err.as_deref(), Some("scripted:kill:mismatch"));
    let problems = scripted.finish().expect_err("problems");
    assert!(
        problems
            .iter()
            .any(|p| p.contains("the next recorded spawn is")),
        "{problems:?}"
    );
    assert!(
        problems
            .iter()
            .any(|p| p.contains("the next recorded kill is")),
        "{problems:?}"
    );
}

#[test]
fn the_scripted_store_clock_and_game_exit_answer_from_the_seed() {
    let (cases, _) = load_family_in(&golden_root(), "adoption");
    let case = cases
        .iter()
        .find(|c| {
            c.seed.stores["steamPendingAdoption"]
                .as_object()
                .is_some_and(|m| !m.is_empty())
        })
        .expect("a case with a pending adoption");
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    let ctx = build_ctx(case, &scripted, &home);

    let app_id = ctx
        .store
        .keys(LaunchStoreName::PendingAdoption)
        .into_iter()
        .next()
        .expect("a seeded record");
    assert!(ctx.store.pending_adoption(&app_id).is_some());
    assert!(ctx.store.clear_pending_adoption(&app_id).expect("clear"));
    assert!(ctx.store.pending_adoption(&app_id).is_none());
    assert!(scripted.store(LaunchStoreName::PendingAdoption).is_empty());

    scripted.begin(&case.steps[0]);
    let before = ctx.clock.now_ms();
    assert!(ctx.clock.sleep(Duration::from_millis(250)));
    assert_eq!(ctx.clock.now_ms(), before + 250);
    scripted.cancel();
    assert!(!ctx.clock.sleep(Duration::from_millis(250)));

    let exits = Arc::new(Mutex::new(Vec::new()));
    let (dl, _) = load_family_in(&golden_root(), "direct_launch");
    let game_case = dl
        .iter()
        .find(|c| {
            c.steps
                .iter()
                .any(|s| s.spawns.iter().any(|sp| sp.class == "game"))
        })
        .expect("a game spawn");
    let game_home = FakeHome::for_case(game_case);
    let game_scripted = Scripted::new(game_case, &game_home);
    let game_ctx = build_ctx(game_case, &game_scripted, &game_home);
    let step = game_case
        .steps
        .iter()
        .find(|s| s.spawns.iter().any(|sp| sp.class == "game"))
        .expect("the step");
    game_scripted.begin(step);
    let spawn = step
        .spawns
        .iter()
        .find(|sp| sp.class == "game")
        .expect("game");
    let seen = exits.clone();
    let started = game_ctx.spawner.spawn_game(
        GameSpawn {
            argv: spawn
                .argv
                .iter()
                .map(|a| game_home.expand_text(a))
                .collect(),
            cwd: None,
            env: Vec::new(),
            capture: PathBuf::from("game.log"),
        },
        Box::new(move |exit| seen.lock().expect("exits").push(exit.code)),
    );
    if spawn.reply["spawn"] == json!("ok") {
        assert!(started.is_ok());
        assert!(game_scripted.exit_game(Some(0)));
        assert_eq!(*exits.lock().expect("exits"), vec![Some(0)]);
    }
    assert!(!game_scripted.exit_game(None), "no game is left running");
}
