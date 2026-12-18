//! The game page's renderer channels, answered by the Rust native router (Phase 98, 98-10): `getGameInfo` for every runner and, from
//! the second task, `setGameMetadataOverride`.
//!
//! The decisions are `gamelib_app::game` (pure, pinned to goldens recorded from the real TypeScript dispatch over the five production
//! library managers); this file is the courier `src/backend/gamedetails/dispatch.ts` was. Each runner's library is read through the
//! [`RunnerReads`] seam: production reads the four runner crates' in-memory libraries and the Steam library owner, and the metadata
//! overrides are attached in process through the `info_overrides_attach` op (the body behind `rpc_info_overrides_attach`), so a test
//! runs the whole flow over a fake and no app.
//!
//! D-07: the Rust positional args type is the schema authority for a native channel. Its shape is described, and its accept/reject
//! vectors are pinned, in `src/common/types/ipc/nativeChannels.json`.
//!
//! **Rust shutdown contract.** A read that may touch a file runs on the blocking pool holding a `gamelib_core::shutdown::global()`
//! `Registrant` for exactly that long. The Steam enrichment a page view may start runs on its own spawned task, never delaying the
//! answer; the task holds a registrant only while the enrichment is in flight and drops it the moment exit begins (the op itself is
//! tracked by the launch op registry, which the exit reaches). Nothing here spawns a child process.
//!
//! T-98-28: the manifest admits only the five runner words and the handler matches a closed list. T-98-31: a refusal is a fixed
//! category, never the renderer's text; the log lines are the TypeScript's own (an app id, never a path or a credential).

use crate::native_router::{invalid_args, on_plain_thread, NativeCtx, NativeFuture};
use gamelib_app::game::{
    finish_game_info, info_or_stub, stage_game_info, steam_enrich_failed_line,
    steam_needs_enrichment, GameLog, InfoRead, LogLevel, Next, RUNNERS,
};
use gamelib_log::{Level, Prefix};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, OnceLock};

/// The longest app name a game channel takes, in UTF-16 code units (the sidecar's zod `nonEmptyString()` default).
const APP_NAME_MAX_UTF16: usize = 4096;

/// How many Steam app ids the once-per-app-id miss warning remembers. A renderer that sends more distinct names than this gets the
/// answer without the warning, so the set cannot grow without bound.
const STEAM_MISS_MEMORY: usize = 10_000;

/// A fixed, category-only answer for a read that cannot start yet (the runner's library is not installed).
const NOT_READY: &str = "getGameInfo: not ready";

type ReadFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// What the `getGameInfo` flow reads and does outside the pure shaping. Production is [`ProdReads`]; a test hands a fake.
pub(crate) trait RunnerReads: Send + Sync {
    /// Epic only: whether the account holds the title.
    fn has_game(&self, app_name: &str) -> ReadFuture<Result<bool, String>>;
    /// The runner's own library entry for the title, `None` for one it lacks.
    fn library_entry(
        &self,
        runner: &'static str,
        app_name: &str,
    ) -> ReadFuture<Result<Option<Value>, String>>;
    /// The Steam metadata cache's entry for the app (the depot signal).
    fn steam_metadata(&self, app_id: &str) -> Option<Value>;
    /// Starts the background metadata enrichment for a Steam app; never blocks and never fails the answer.
    fn start_enrichment(&self, app_id: &str);
    /// Whether this is the first Steam library miss for the app id in this process.
    fn first_steam_miss(&self, app_id: &str) -> bool;
    /// The metadata overrides attached to `info`, in process.
    fn attach_overrides(&self, info: Value) -> ReadFuture<Result<Value, String>>;
    /// Writes the lines the flow produced.
    fn log(&self, lines: &[GameLog]);
}

/// One validated `getGameInfo` call: the app name and one of the five runner words.
pub(crate) type GameInfoArgs = (String, &'static str);

/// A refused renderer argument: the zod path and code the sidecar's tuple answered, never the value.
type Rejection = (&'static str, &'static str);

/// Decodes `[appName, runner]`: a non-empty app name of at most 4096 UTF-16 units and one of the five runner words.
pub(crate) fn parse_get_game_info(args: &[Value]) -> Result<GameInfoArgs, Rejection> {
    if args.len() > 2 {
        return Err(("(args)", "too_big"));
    }
    let app_name = app_name_arg(args.first())?;
    let runner = match args.get(1) {
        Some(Value::String(word)) => RUNNERS
            .iter()
            .find(|runner| **runner == word)
            .copied()
            .ok_or(("1", "invalid_value"))?,
        _ => return Err(("1", "invalid_type")),
    };
    Ok((app_name, runner))
}

/// The one app name argument: a string of 1 to 4096 UTF-16 units.
fn app_name_arg(arg: Option<&Value>) -> Result<String, Rejection> {
    let Some(Value::String(name)) = arg else {
        return Err(("0", "invalid_type"));
    };
    let units = name.encode_utf16().count();
    if units == 0 {
        return Err(("0", "too_small"));
    }
    if units > APP_NAME_MAX_UTF16 {
        return Err(("0", "too_big"));
    }
    Ok(name.clone())
}

/// The whole `getGameInfo` flow over `reads`: the Epic fast path, the runner's read (with the Steam enrichment and the once-per-id miss
/// warning), the empty check and the override attach.
pub(crate) async fn get_game_info_with(
    reads: &dyn RunnerReads,
    runner: &'static str,
    app_name: &str,
) -> Result<Value, String> {
    let has_game = if runner == "legendary" {
        reads.has_game(app_name).await?
    } else {
        true
    };
    let stage = if has_game {
        let found = reads.library_entry(runner, app_name).await?;
        if runner == "steam" {
            if let Some(entry) = &found {
                if steam_needs_enrichment(entry, reads.steam_metadata(app_name).as_ref()) {
                    reads.start_enrichment(app_name);
                }
            }
        }
        let first_miss = runner == "steam" && found.is_none() && reads.first_steam_miss(app_name);
        stage_game_info(true, || info_or_stub(runner, app_name, found, first_miss))
    } else {
        stage_game_info(false, || InfoRead {
            info: json!({}),
            logs: vec![],
        })
    };
    reads.log(&stage.logs);
    match stage.next {
        Next::Null => Ok(Value::Null),
        Next::Attach(info) => {
            let attached = reads.attach_overrides(info.clone()).await;
            let shaped = finish_game_info(vec![], info, attached);
            reads.log(&shaped.logs);
            Ok(shaped.reply)
        }
    }
}

/// `getGameInfo` (invoke, slice `app-shell`): a game's info for any runner, with its metadata overrides attached, or `null` for a title
/// the library does not hold.
pub(crate) fn get_game_info(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        let (app_name, runner) = parse_get_game_info(&args)
            .map_err(|(path, code)| invalid_args("getGameInfo", &[path], &[code]))?;
        get_game_info_with(&ProdReads, runner, &app_name).await
    })
}

// ---------------------------------------------------------------------------------------------
// Production reads
// ---------------------------------------------------------------------------------------------

/// Which app ids have already had their Steam library miss logged.
fn steam_misses() -> &'static Mutex<HashSet<String>> {
    static MISSES: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    MISSES.get_or_init(|| Mutex::new(HashSet::new()))
}

/// Records a Steam miss for `app_id` in `set` and says whether it was the first. A full set answers `false` (no warning) and grows no more.
fn note_first_miss(set: &Mutex<HashSet<String>>, app_id: &str) -> bool {
    let mut seen = set.lock().unwrap_or_else(|e| e.into_inner());
    if seen.contains(app_id) || seen.len() >= STEAM_MISS_MEMORY {
        return false;
    }
    seen.insert(app_id.to_string());
    true
}

fn prefix_of(word: &str) -> Prefix {
    match word {
        "Legendary" => Prefix::Legendary,
        "Gog" => Prefix::Gog,
        "Nile" => Prefix::Nile,
        "Steam" => Prefix::Steam,
        "Sideload" => Prefix::Sideload,
        _ => Prefix::Backend,
    }
}

fn level_of(level: LogLevel) -> Level {
    match level {
        LogLevel::Info => Level::Info,
        LogLevel::Warning => Level::Warning,
        LogLevel::Error => Level::Error,
    }
}

/// Writes `lines` to `gamelib.log` under the prefixes the TypeScript wrote them under. Best-effort: with no writer yet, nothing is
/// written.
fn write_lines(lines: &[GameLog]) {
    let Some(logger) = gamelib_log::global() else {
        return;
    };
    for line in lines {
        logger.log(prefix_of(line.prefix), level_of(line.level), &line.text);
    }
}

/// Runs `work` on the blocking pool holding a shutdown registrant for exactly as long as it runs.
async fn blocking<T: Send + 'static>(
    name: &'static str,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    let registrant = gamelib_core::shutdown::global().register(name);
    let answer = tauri::async_runtime::spawn_blocking(work).await;
    drop(registrant);
    answer.map_err(|_| "getGameInfo: the read did not finish".to_string())
}

/// The real libraries.
pub(crate) struct ProdReads;

impl RunnerReads for ProdReads {
    fn has_game(&self, app_name: &str) -> ReadFuture<Result<bool, String>> {
        let app_name = app_name.to_string();
        Box::pin(async move {
            let ctx = crate::legendary_dispatch::legendary_ctx()
                .cloned()
                .ok_or_else(|| NOT_READY.to_string())?;
            blocking("game-info-has-game", move || {
                ctx.library().all_games.contains(&app_name)
            })
            .await
        })
    }

    fn library_entry(
        &self,
        runner: &'static str,
        app_name: &str,
    ) -> ReadFuture<Result<Option<Value>, String>> {
        let app_name = app_name.to_string();
        Box::pin(async move {
            match runner {
                "legendary" => {
                    let ctx = crate::legendary_dispatch::legendary_ctx()
                        .cloned()
                        .ok_or_else(|| NOT_READY.to_string())?;
                    blocking("game-info-legendary", move || {
                        // A metadata file the crate could not read is a title with no loaded entry: the TypeScript mirror had none either.
                        gamelib_legendary::library::game_info(&ctx, &app_name, false)
                            .ok()
                            .flatten()
                            .map(|entry| entry.to_value())
                    })
                    .await
                }
                "gog" => {
                    let ctx = crate::gog_dispatch::gog_ctx()
                        .cloned()
                        .ok_or_else(|| NOT_READY.to_string())?;
                    blocking("game-info-gog", move || {
                        gamelib_gog::library::overlay::game_info(&ctx, &app_name)
                            .map(|entry| entry.to_value())
                    })
                    .await
                }
                "nile" => {
                    let ctx = crate::nile_dispatch::nile_ctx()
                        .cloned()
                        .ok_or_else(|| NOT_READY.to_string())?;
                    // The in-memory library only, as the TypeScript mirror read it: the crate's own `get_game_info` reloads from disk on a miss.
                    blocking("game-info-nile", move || {
                        ctx.library()
                            .lock()
                            .library
                            .get(&app_name)
                            .map(|entry| entry.to_value())
                    })
                    .await
                }
                "sideload" => {
                    let ctx = crate::sideload_dispatch::sideload_ctx()
                        .cloned()
                        .ok_or_else(|| NOT_READY.to_string())?;
                    blocking("game-info-sideload", move || {
                        let info = gamelib_sideload::library::game_info(&ctx, &app_name);
                        info.as_object()
                            .is_some_and(|map| !map.is_empty())
                            .then_some(info)
                    })
                    .await
                }
                _ => {
                    let owner = gamelib_steamlib::dispatch::facade::current()
                        .ok_or_else(|| NOT_READY.to_string())?;
                    Ok(owner.get(&app_name).map(|entry| entry.to_value()))
                }
            }
        })
    }

    fn steam_metadata(&self, app_id: &str) -> Option<Value> {
        let owner = gamelib_steamlib::dispatch::facade::current()?;
        owner.metadata_entry(app_id).map(|entry| entry.to_value())
    }

    fn start_enrichment(&self, app_id: &str) {
        let app_id = app_id.to_string();
        let shutdown = gamelib_core::shutdown::global();
        let registrant = shutdown.register("game-info-enrich");
        let token = shutdown.token();
        tauri::async_runtime::spawn(async move {
            let started = app_id.clone();
            let work = on_plain_thread("steamlaunch_enrich", move || {
                crate::steamlaunch_dispatch::rpc_steamlaunch_enrich(&[json!({ "appId": started })])
            });
            let outcome = tokio::select! {
                _ = token.cancelled() => None,
                outcome = work => Some(outcome),
            };
            // The registrant is held only while the enrichment is in flight; exit never waits on it.
            drop(registrant);
            if let Some(failure) = match outcome {
                Some(Ok(Err(error))) | Some(Err(error)) => Some(error),
                _ => None,
            } {
                write_lines(&[steam_enrich_failed_line(&app_id, &failure)]);
            }
        });
    }

    fn first_steam_miss(&self, app_id: &str) -> bool {
        note_first_miss(steam_misses(), app_id)
    }

    fn attach_overrides(&self, info: Value) -> ReadFuture<Result<Value, String>> {
        Box::pin(async move {
            let args = vec![json!({ "gameInfo": info })];
            // The same shape check the rustInvoke arm made, then the crate (which validates again).
            crate::ipc_contract::InfoOverridesAttachArgs::from_args(&args)?;
            let ctx = crate::info_dispatch::info_ctx().ok_or_else(|| NOT_READY.to_string())?;
            crate::info_dispatch::run_info_op(
                Arc::clone(ctx),
                "info_overrides_attach",
                args,
                "getGameInfo: the override attach did not finish",
            )
            .await
        })
    }

    fn log(&self, lines: &[GameLog]) {
        write_lines(lines);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_app::game::miss_stub;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A scripted set of reads that records what the flow asked of it.
    struct FakeReads {
        account: Vec<&'static str>,
        entries: Vec<(&'static str, Value)>,
        metadata: Option<Value>,
        attach: Result<Value, String>,
        entry_reads: AtomicUsize,
        enrichments: Mutex<Vec<String>>,
        attached: Mutex<Vec<Value>>,
        logged: Mutex<Vec<GameLog>>,
        misses: Mutex<HashSet<String>>,
    }

    impl FakeReads {
        fn new() -> FakeReads {
            FakeReads {
                account: Vec::new(),
                entries: Vec::new(),
                metadata: None,
                attach: Ok(json!({ "title": "attached" })),
                entry_reads: AtomicUsize::new(0),
                enrichments: Mutex::new(Vec::new()),
                attached: Mutex::new(Vec::new()),
                logged: Mutex::new(Vec::new()),
                misses: Mutex::new(HashSet::new()),
            }
        }
    }

    impl RunnerReads for FakeReads {
        fn has_game(&self, app_name: &str) -> ReadFuture<Result<bool, String>> {
            let held = self.account.contains(&app_name);
            Box::pin(async move { Ok(held) })
        }

        fn library_entry(
            &self,
            _runner: &'static str,
            app_name: &str,
        ) -> ReadFuture<Result<Option<Value>, String>> {
            self.entry_reads.fetch_add(1, Ordering::SeqCst);
            let found = self
                .entries
                .iter()
                .find(|(name, _)| *name == app_name)
                .map(|(_, entry)| entry.clone());
            Box::pin(async move { Ok(found) })
        }

        fn steam_metadata(&self, _app_id: &str) -> Option<Value> {
            self.metadata.clone()
        }

        fn start_enrichment(&self, app_id: &str) {
            self.enrichments.lock().unwrap().push(app_id.to_string());
        }

        fn first_steam_miss(&self, app_id: &str) -> bool {
            note_first_miss(&self.misses, app_id)
        }

        fn attach_overrides(&self, info: Value) -> ReadFuture<Result<Value, String>> {
            self.attached.lock().unwrap().push(info);
            let answer = self.attach.clone();
            Box::pin(async move { answer })
        }

        fn log(&self, lines: &[GameLog]) {
            self.logged.lock().unwrap().extend_from_slice(lines);
        }
    }

    fn run(reads: &FakeReads, runner: &'static str, app: &str) -> Result<Value, String> {
        tauri::async_runtime::block_on(get_game_info_with(reads, runner, app))
    }

    #[test]
    fn an_epic_title_the_account_lacks_answers_null_and_reads_no_entry() {
        let reads = FakeReads::new();
        assert_eq!(run(&reads, "legendary", "Missing"), Ok(Value::Null));
        assert_eq!(reads.entry_reads.load(Ordering::SeqCst), 0);
        assert!(reads.attached.lock().unwrap().is_empty());
    }

    #[test]
    fn a_held_epic_title_is_read_and_answers_its_attached_info() {
        let mut reads = FakeReads::new();
        reads.account = vec!["Held"];
        reads.entries = vec![("Held", json!({ "app_name": "Held", "title": "t" }))];
        assert_eq!(
            run(&reads, "legendary", "Held"),
            Ok(json!({ "title": "attached" }))
        );
        assert_eq!(
            reads.attached.lock().unwrap().as_slice(),
            [json!({ "app_name": "Held", "title": "t" })]
        );
    }

    #[test]
    fn an_epic_title_held_but_not_loaded_attaches_the_miss_stub_and_logs_one_error() {
        let mut reads = FakeReads::new();
        reads.account = vec!["Held"];
        assert_eq!(
            run(&reads, "legendary", "Held"),
            Ok(json!({ "title": "attached" }))
        );
        assert_eq!(
            reads.attached.lock().unwrap().as_slice(),
            [miss_stub("legendary")]
        );
        let logged = reads.logged.lock().unwrap();
        assert_eq!(logged.len(), 1);
        assert_eq!(logged[0].level, LogLevel::Error);
    }

    #[test]
    fn a_failed_attach_answers_the_bare_info_with_one_warning() {
        let mut reads = FakeReads::new();
        reads.entries = vec![("1", json!({ "app_name": "1", "title": "t" }))];
        reads.attach = Err("info_overrides_attach:failed".to_string());
        assert_eq!(
            run(&reads, "gog", "1"),
            Ok(json!({ "app_name": "1", "title": "t" }))
        );
        let logged = reads.logged.lock().unwrap();
        assert_eq!(logged.len(), 1);
        assert_eq!(logged[0].level, LogLevel::Warning);
        assert!(logged[0].text.starts_with("attachOverrides failed"));
    }

    #[test]
    fn an_empty_sideload_entry_answers_null_without_attaching() {
        let reads = FakeReads::new();
        assert_eq!(run(&reads, "sideload", "Missing"), Ok(Value::Null));
        assert!(reads.attached.lock().unwrap().is_empty());
        assert!(reads.logged.lock().unwrap().is_empty());
    }

    #[test]
    fn a_steam_entry_without_art_answers_at_once_and_starts_one_enrichment() {
        let mut reads = FakeReads::new();
        reads.entries = vec![("220", json!({ "app_name": "220", "art_cover": "" }))];
        assert_eq!(
            run(&reads, "steam", "220"),
            Ok(json!({ "title": "attached" }))
        );
        assert_eq!(reads.enrichments.lock().unwrap().as_slice(), ["220"]);
    }

    #[test]
    fn a_complete_steam_entry_starts_no_enrichment() {
        let mut reads = FakeReads::new();
        reads.entries = vec![(
            "220",
            json!({ "app_name": "220", "art_cover": "https://x.invalid/c.png" }),
        )];
        reads.metadata = Some(json!({ "platformsCaptured": true, "is_windows_native": true }));
        run(&reads, "steam", "220").unwrap();
        assert!(reads.enrichments.lock().unwrap().is_empty());
    }

    #[test]
    fn a_delisted_steam_entry_starts_no_enrichment() {
        let mut reads = FakeReads::new();
        reads.entries = vec![(
            "220",
            json!({ "app_name": "220", "art_cover": "", "is_delisted": true }),
        )];
        run(&reads, "steam", "220").unwrap();
        assert!(reads.enrichments.lock().unwrap().is_empty());
    }

    #[test]
    fn a_second_steam_miss_for_one_app_id_logs_no_second_warning() {
        let reads = FakeReads::new();
        assert_eq!(run(&reads, "steam", "220"), Ok(Value::Null));
        assert_eq!(run(&reads, "steam", "220"), Ok(Value::Null));
        assert_eq!(run(&reads, "steam", "221"), Ok(Value::Null));
        let logged = reads.logged.lock().unwrap();
        assert_eq!(logged.len(), 2, "one warning per app id, not per call");
        assert!(logged.iter().all(|line| line.prefix == "Steam"));
    }

    #[test]
    fn the_miss_memory_is_bounded() {
        let set = Mutex::new(HashSet::new());
        for n in 0..STEAM_MISS_MEMORY {
            assert!(note_first_miss(&set, &n.to_string()));
        }
        assert!(!note_first_miss(&set, "one-more"));
        assert_eq!(set.lock().unwrap().len(), STEAM_MISS_MEMORY);
    }

    #[test]
    fn the_validator_takes_a_name_and_one_of_the_five_runner_words() {
        for runner in RUNNERS {
            assert_eq!(
                parse_get_game_info(&[json!("abc"), json!(runner)]),
                Ok(("abc".to_string(), runner))
            );
        }
        assert_eq!(parse_get_game_info(&[]), Err(("0", "invalid_type")));
        assert_eq!(
            parse_get_game_info(&[json!("abc")]),
            Err(("1", "invalid_type"))
        );
        assert_eq!(
            parse_get_game_info(&[json!(""), json!("gog")]),
            Err(("0", "too_small"))
        );
        assert_eq!(
            parse_get_game_info(&[json!(1), json!("gog")]),
            Err(("0", "invalid_type"))
        );
        assert_eq!(
            parse_get_game_info(&[json!("abc"), json!("epic")]),
            Err(("1", "invalid_value"))
        );
        assert_eq!(
            parse_get_game_info(&[json!("abc"), json!("gog"), json!("x")]),
            Err(("(args)", "too_big"))
        );
        assert!(parse_get_game_info(&[json!("x".repeat(4096)), json!("gog")]).is_ok());
        assert_eq!(
            parse_get_game_info(&[json!("x".repeat(4097)), json!("gog")]),
            Err(("0", "too_big"))
        );
    }

    #[test]
    fn the_enrichment_failure_line_names_the_app_id_and_the_fixed_text() {
        let line = steam_enrich_failed_line("220", "steamlaunch_enrich:failed");
        assert_eq!(line.prefix, "Steam");
        assert!(line.text.contains("appId 220"));
    }
}
