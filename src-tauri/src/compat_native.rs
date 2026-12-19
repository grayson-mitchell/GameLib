//! The compatibility-mark channels (Phase 98.1, 98.1-10): the "Runs for me" record (`getRunsForMeMap`,
//! `setRunsForMe`) and the CrossOver rating badges (`getCrossoverIndex`).
//!
//! The replies are pinned by goldens recorded from the TypeScript handlers
//! (`crates/gamelib-app/tests/fixtures/golden/compat/`). The record itself (its store, its three states and the
//! `runsForMeChanged` push) is `gamelib-launch`'s `funnel::playtime`, which the game launch writes too.
//!
//! **Rust shutdown contract.** Nothing here spawns a process or starts a timer. A channel's work runs on a plain
//! thread ([`on_plain_thread`]) holding a `gamelib_core::shutdown::global()` `Registrant` for exactly that long.

use crate::native_router::{invalid_args, on_plain_thread, NativeCtx, NativeFuture};
use crate::safety_dispatch::{with_installed_stores, CensusStores};
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::funnel::playtime::{
    runs_for_me_map, set_runs_for_me_by_user, CtxRunsForMe, RunsForMeIo, RunsForMeState,
};
use gamelib_launch::runner::RunnerName;
use gamelib_log::{Level, Prefix};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The renderer reply shape of the record: `{ <appName>_<runner>: state }`.
fn map_reply(map: &BTreeMap<String, RunsForMeState>) -> Value {
    let mut out = Map::new();
    for (key, state) in map {
        out.insert(key.clone(), Value::from(state.as_str()));
    }
    Value::Object(out)
}

/// `getRunsForMeMap`: the persisted map with every value outside the three states dropped.
fn runs_for_me_reply(io: &dyn RunsForMeIo) -> Result<Value, String> {
    let games = io
        .read_games()
        .map_err(|why| format!("getRunsForMeMap: {why}"))?;
    Ok(map_reply(&runs_for_me_map(&games)))
}

/// The installed launch context, which owns the record's store and the renderer emitter.
fn launch_context(channel: &str) -> Result<Arc<LaunchCtx>, String> {
    crate::launch_dispatch::launch_ctx()
        .cloned()
        .ok_or_else(|| format!("{channel}:not-ready"))
}

/// Runs `work` on a plain thread, holding a shutdown registrant for exactly as long as it runs.
pub(crate) async fn held<T: Send + 'static>(
    name: &'static str,
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let registrant = gamelib_core::shutdown::global().register(name);
    let answer = on_plain_thread(name, work).await;
    drop(registrant);
    answer?
}

/// The refusal of a channel that takes no argument and got one.
fn no_args(channel: &str, args: &[Value]) -> Result<(), String> {
    if args.is_empty() {
        Ok(())
    } else {
        Err(invalid_args(channel, &["(args)"], &["too_big"]))
    }
}

/// `getRunsForMeMap` (invoke): the "Runs for me" marks.
pub(crate) fn get_runs_for_me_map(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        no_args("getRunsForMeMap", &args)?;
        let launch = launch_context("getRunsForMeMap")?;
        held("compat-runs-for-me-read", move || {
            runs_for_me_reply(&CtxRunsForMe::new(&launch))
        })
        .await
    })
}

/// The longest app name a toggle may name, in UTF-16 units (the retired schema's bound).
const APP_NAME_MAX: usize = 256;

/// The one line a refused payload leaves: fixed text, so no app name or title reaches the log (T-98.1-22).
const REJECTED_LINE: &str = "setRunsForMe: rejected malformed payload (appName/runner/on)";

/// `setRunsForMe`'s payload.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Toggle {
    app_name: String,
    runner: RunnerName,
    on: bool,
}

/// The strict decode of a toggle (T-98.1-21): an object of exactly `appName` (1 to [`APP_NAME_MAX`] units),
/// `runner` (one of the five) and a boolean `on`.
fn parse_toggle(payload: &Value) -> Option<Toggle> {
    // Serde would also read a struct from an array, in field order.
    if !payload.is_object() {
        return None;
    }
    let toggle = Toggle::deserialize(payload).ok()?;
    let units = toggle.app_name.encode_utf16().count();
    (1..=APP_NAME_MAX).contains(&units).then_some(toggle)
}

/// `setRunsForMe`: a toggle writes the record, pushes `runsForMeChanged` once and answers the new map; anything
/// else logs [`REJECTED_LINE`] and answers the current map, writing and pushing nothing.
fn set_runs_for_me_reply(
    io: &dyn RunsForMeIo,
    payload: &Value,
    warn: &dyn Fn(&str),
) -> Result<Value, String> {
    let Some(toggle) = parse_toggle(payload) else {
        warn(REJECTED_LINE);
        return runs_for_me_reply(io);
    };
    let map = set_runs_for_me_by_user(io, &toggle.app_name, toggle.runner, toggle.on)
        .map_err(|why| format!("setRunsForMe: {why}"))?;
    Ok(map_reply(&map))
}

/// The one argument of `setRunsForMe`; any other count is refused.
fn one_payload(args: Vec<Value>) -> Result<Value, String> {
    let code = if args.is_empty() {
        "too_small"
    } else {
        "too_big"
    };
    let [payload]: [Value; 1] = args
        .try_into()
        .map_err(|_| invalid_args("setRunsForMe", &["(args)"], &[code]))?;
    Ok(payload)
}

fn warn_line(line: &str) {
    if let Some(logger) = gamelib_log::global() {
        logger.log(Prefix::Backend, Level::Warning, line);
    }
}

/// `setRunsForMe` (invoke): the user's "Runs for me" toggle.
pub(crate) fn set_runs_for_me(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        let payload = one_payload(args)?;
        let launch = launch_context("setRunsForMe")?;
        held("compat-runs-for-me-write", move || {
            set_runs_for_me_reply(&CtxRunsForMe::new(&launch), &payload, &warn_line)
        })
        .await
    })
}

/// The libraries in the order the retired TypeScript gathered them; a later game with an app name already seen
/// overwrites the earlier rating.
const LIBRARY_ORDER: [RunnerName; 5] = [
    RunnerName::Sideload,
    RunnerName::Gog,
    RunnerName::Legendary,
    RunnerName::Nile,
    RunnerName::Steam,
];

/// The five libraries the rating map is asked about.
pub(crate) trait LibraryLists {
    /// The entries of `runner`'s library as its crate holds them, or `None` while that runner is not ready.
    fn entries(&self, runner: RunnerName) -> Option<Vec<Value>>;
}

/// The libraries of a set of store contexts, the same ones the removal census reads.
impl LibraryLists for CensusStores<'_> {
    fn entries(&self, runner: RunnerName) -> Option<Vec<Value>> {
        match runner {
            RunnerName::Legendary => self.legendary.map(|ctx| {
                gamelib_legendary::library::games_list(ctx)
                    .iter()
                    .map(|entry| entry.to_value())
                    .collect()
            }),
            RunnerName::Gog => self.gog.map(|ctx| {
                gamelib_gog::library::overlay::games_list(ctx)
                    .iter()
                    .map(|entry| entry.to_value())
                    .collect()
            }),
            RunnerName::Nile => self.nile.map(|ctx| {
                ctx.library()
                    .lock()
                    .library
                    .values()
                    .map(|entry| entry.to_value())
                    .collect()
            }),
            RunnerName::Sideload => self
                .sideload
                .and_then(|ctx| gamelib_sideload::library::list_of_games(ctx).ok()),
            RunnerName::Steam => self.steam.map(|owner| {
                owner
                    .entries()
                    .iter()
                    .map(|entry| entry.to_value())
                    .collect()
            }),
        }
    }
}

/// The real libraries, each read off its installed context.
struct ProdLists;

impl LibraryLists for ProdLists {
    fn entries(&self, runner: RunnerName) -> Option<Vec<Value>> {
        with_installed_stores(|stores| stores.entries(runner))
    }
}

/// `{ appName, title, runner }` for every game of every ready library. An entry with no app name or no title is
/// left out (the rating map refuses the whole list for one).
pub(crate) fn all_library_games(lists: &dyn LibraryLists) -> Vec<Value> {
    LIBRARY_ORDER
        .into_iter()
        .flat_map(|runner| {
            lists
                .entries(runner)
                .unwrap_or_default()
                .into_iter()
                .filter_map(move |entry| {
                    Some(json!({
                        "appName": entry.get("app_name")?.as_str()?,
                        "title": entry.get("title")?.as_str()?,
                        "runner": runner.as_str(),
                    }))
                })
        })
        .collect()
}

/// `getCrossoverIndex`: `rate` (the rating-map op) over [`all_library_games`].
fn crossover_index_reply(
    lists: &dyn LibraryLists,
    rate: impl FnOnce(&[Value]) -> Result<Value, String>,
) -> Result<Value, String> {
    rate(&[json!({ "games": all_library_games(lists) })])
}

/// `getCrossoverIndex` (invoke): the CrossOver rating badges, `{}` off macOS. The first call after a stale cache
/// fetches the index, under the crate's own request bound, so the channel has no bound of its own. The work runs
/// on a plain thread, which the op requires.
pub(crate) fn get_crossover_index(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        no_args("getCrossoverIndex", &args)?;
        held("compat-crossover-index", || {
            crossover_index_reply(
                &ProdLists,
                crate::info_dispatch::rpc_info_crossover_rating_map,
            )
        })
        .await
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::sync::Mutex;

    /// The fewest goldens of one channel the replay accepts, so an emptied folder cannot pass it.
    const GET_CASES: usize = 7;
    const SET_CASES: usize = 31;

    /// The store document and the renderer, in memory: `doc` is the file's content without its envelope.
    #[derive(Default)]
    struct FakeIo {
        doc: Mutex<Map<String, Value>>,
        pushes: Mutex<Vec<Value>>,
    }

    impl FakeIo {
        fn seeded(doc: &Value) -> FakeIo {
            FakeIo {
                doc: Mutex::new(doc.as_object().expect("the seed is a document").clone()),
                ..FakeIo::default()
            }
        }

        fn doc(&self) -> Value {
            Value::Object(self.doc.lock().unwrap().clone())
        }

        fn pushes(&self) -> Value {
            Value::Array(self.pushes.lock().unwrap().clone())
        }
    }

    impl RunsForMeIo for FakeIo {
        fn read_games(&self) -> Result<Value, &'static str> {
            Ok(self
                .doc
                .lock()
                .unwrap()
                .get("games")
                .cloned()
                .unwrap_or_else(|| json!({})))
        }

        fn write_games(&self, games: &Value) -> Result<(), &'static str> {
            self.doc
                .lock()
                .unwrap()
                .insert("games".to_string(), games.clone());
            Ok(())
        }

        fn push(&self, games: &Value) -> Result<(), &'static str> {
            self.pushes
                .lock()
                .unwrap()
                .push(json!(["runsForMeChanged", games]));
            Ok(())
        }
    }

    /// Every golden of `channel` as `(id, json)`.
    fn goldens(channel: &str) -> Vec<(String, Value)> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("crates/gamelib-app/tests/fixtures/golden/compat");
        let mut cases: Vec<(String, Value)> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
            .filter(|path| path.file_stem().is_some_and(|stem| stem != "MANIFEST"))
            .map(|path| {
                let id = path.file_stem().unwrap().to_string_lossy().into_owned();
                let golden: Value =
                    serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
                (id, golden)
            })
            .filter(|(_, golden)| golden["channel"] == channel)
            .collect();
        cases.sort_by(|a, b| a.0.cmp(&b.0));
        cases
    }

    #[test]
    fn compat_native_get_runs_for_me_map_replays_every_recorded_case() {
        let cases = goldens("getRunsForMeMap");
        assert!(cases.len() >= GET_CASES, "{} cases", cases.len());
        for (id, golden) in cases {
            let io = FakeIo::seeded(&golden["seed"]);
            assert_eq!(runs_for_me_reply(&io), Ok(golden["reply"].clone()), "{id}");
            assert_eq!(io.doc(), golden["after"], "{id}: the store");
            assert_eq!(io.pushes(), golden["pushes"], "{id}: the pushes");
        }
    }

    #[test]
    fn compat_native_a_stored_value_that_is_not_an_object_or_a_state_answers_nothing() {
        for games in [json!(["auto"]), json!("auto"), json!(7), json!(null)] {
            let io = FakeIo::seeded(&json!({ "games": games }));
            assert_eq!(runs_for_me_reply(&io), Ok(json!({})), "{games}");
        }
        let io = FakeIo::seeded(&json!({ "games": { "a_gog": "AUTO", "b_gog": "auto" } }));
        assert_eq!(runs_for_me_reply(&io), Ok(json!({ "b_gog": "auto" })));
    }

    /// The lines a reply logged.
    fn set_over(io: &FakeIo, payload: &Value) -> (Result<Value, String>, Vec<String>) {
        let lines = Mutex::new(Vec::new());
        let reply = set_runs_for_me_reply(io, payload, &|line| {
            lines.lock().unwrap().push(line.to_string())
        });
        let lines = lines.lock().unwrap().clone();
        (reply, lines)
    }

    const REJECTED: &str = "setRunsForMe: rejected malformed payload (appName/runner/on)";

    #[test]
    fn compat_native_set_runs_for_me_replays_every_recorded_case() {
        let cases = goldens("setRunsForMe");
        assert!(cases.len() >= SET_CASES, "{} cases", cases.len());
        for (id, golden) in cases {
            let io = FakeIo::seeded(&golden["seed"]);
            let (reply, lines) = set_over(&io, &golden["args"][0]);
            assert_eq!(reply, Ok(golden["reply"].clone()), "{id}");
            assert_eq!(io.doc(), golden["after"], "{id}: the store");
            assert_eq!(io.pushes(), golden["pushes"], "{id}: the pushes");
            // The case the sidecar's schema refused is the case that is refused here, with the one fixed line.
            let expected: &[&str] = if golden["wire"] == "refused" {
                &[REJECTED]
            } else {
                &[]
            };
            assert_eq!(lines, expected, "{id}: the log");
        }
    }

    #[test]
    fn compat_native_set_refuses_what_the_strict_schema_refused() {
        let longest = "a".repeat(256);
        for payload in [
            json!({ "appName": "a", "runner": "gog", "on": true, "extra": 1 }),
            json!({ "appName": format!("{longest}a"), "runner": "gog", "on": true }),
            // Two UTF-16 units each: 129 of them are 258 units.
            json!({ "appName": "\u{1f3ae}".repeat(129), "runner": "gog", "on": true }),
        ] {
            let io = FakeIo::default();
            let (reply, lines) = set_over(&io, &payload);
            assert_eq!(reply, Ok(json!({})), "{payload}");
            assert_eq!(io.doc(), json!({}), "{payload}");
            assert_eq!(io.pushes(), json!([]), "{payload}");
            assert_eq!(lines, [REJECTED], "{payload}");
        }
        let io = FakeIo::default();
        let (reply, _) = set_over(
            &io,
            &json!({ "appName": longest, "runner": "gog", "on": true }),
        );
        assert_eq!(reply, Ok(json!({ format!("{longest}_gog"): "user-on" })));
    }

    #[test]
    fn compat_native_set_takes_exactly_one_argument() {
        let payload = json!({ "appName": "a", "runner": "gog", "on": true });
        assert_eq!(one_payload(vec![payload.clone()]), Ok(payload.clone()));
        for args in [vec![], vec![payload.clone(), payload.clone()]] {
            let err = one_payload(args).unwrap_err();
            assert!(
                err.starts_with(crate::ipc_contract::IPC_INVALID_ARGS_MARKER),
                "{err}"
            );
        }
    }

    /// Lists for some runners; a runner with none is not ready.
    struct FakeLists(Vec<(RunnerName, Vec<Value>)>);

    impl LibraryLists for FakeLists {
        fn entries(&self, runner: RunnerName) -> Option<Vec<Value>> {
            self.0
                .iter()
                .find(|(of, _)| *of == runner)
                .map(|(_, entries)| entries.clone())
        }
    }

    fn entry(app_name: &str, title: &str) -> Value {
        json!({ "app_name": app_name, "title": title, "install": { "install_path": "/somewhere" } })
    }

    fn all_five() -> FakeLists {
        FakeLists(vec![
            (RunnerName::Steam, vec![entry("1245620", "Elden Ring")]),
            (RunnerName::Nile, vec![entry("n-1", "Amazon Game")]),
            (RunnerName::Legendary, vec![entry("l-1", "Epic Game")]),
            (RunnerName::Gog, vec![entry("g-1", "Chrono Trigger")]),
            (RunnerName::Sideload, vec![entry("s-1", "My Game")]),
        ])
    }

    fn row(app_name: &str, title: &str, runner: &str) -> Value {
        json!({ "appName": app_name, "title": title, "runner": runner })
    }

    #[test]
    fn compat_native_all_library_games_gathers_the_five_runners_in_the_managers_order() {
        assert_eq!(
            all_library_games(&all_five()),
            [
                row("s-1", "My Game", "sideload"),
                row("g-1", "Chrono Trigger", "gog"),
                row("l-1", "Epic Game", "legendary"),
                row("n-1", "Amazon Game", "nile"),
                row("1245620", "Elden Ring", "steam"),
            ]
        );
    }

    #[test]
    fn compat_native_all_library_games_skips_a_runner_that_is_not_ready_and_an_entry_with_no_name()
    {
        let lists = FakeLists(vec![(
            RunnerName::Gog,
            vec![
                json!({ "title": "No app name" }),
                json!({ "app_name": "no-title" }),
                entry("g-2", "Kept"),
            ],
        )]);
        assert_eq!(all_library_games(&lists), [row("g-2", "Kept", "gog")]);
        assert!(all_library_games(&FakeLists(Vec::new())).is_empty());
    }

    #[test]
    fn compat_native_crossover_index_asks_the_rating_map_about_that_list_and_answers_its_reply() {
        let asked = Mutex::new(Vec::new());
        let reply = crossover_index_reply(&all_five(), |args| {
            *asked.lock().unwrap() = args.to_vec();
            Ok(json!({ "1245620": 5, "g-1": null }))
        });
        assert_eq!(reply, Ok(json!({ "1245620": 5, "g-1": null })));
        assert_eq!(
            *asked.lock().unwrap(),
            [json!({ "games": all_library_games(&all_five()) })]
        );
        assert_eq!(
            crossover_index_reply(&all_five(), |_| Err("info:down".to_string())),
            Err("info:down".to_string())
        );
    }

    /// The production lists (98.2-10) over five real store contexts on a temporary profile, the sideload one read from its
    /// library file.
    #[test]
    fn compat_native_all_library_games_reads_the_five_real_libraries() {
        let home = gamelib_testutil::FakeHome::new("gamelib-compat-");
        let stores = crate::safety_dispatch::tests::five_stores(
            &home,
            "/games/gog/g1",
            "/games/side/s1/run.sh",
        );
        // GOG lists the persisted library, so it is written where the crate reads it.
        let cache = home.root().join("userData").join("store_cache");
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::write(
            cache.join("gog_library.json"),
            json!({ "games": [entry("g1", "GOG One")] }).to_string(),
        )
        .unwrap();
        assert_eq!(
            all_library_games(&stores.borrowed()),
            [
                row("s1", "Sideload One", "sideload"),
                row("g1", "GOG One", "gog"),
                row("l1", "Epic One", "legendary"),
                row("n1", "Amazon One", "nile"),
                row("440", "Steam One", "steam"),
            ]
        );
    }
}
