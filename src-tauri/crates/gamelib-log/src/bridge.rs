//! Crate diagnostics into the native writer (Phase 84, D-16, D-17, D-19).
//!
//! Two bridges feed one writer. [`LogLayer`] is a `tracing_subscriber::Layer` for crates that emit
//! `tracing` events (steam-vent, gamelib-steamcm, gamelib-depot); [`LogBridge`] is a `log::Log` for
//! crates that emit through the `log` facade (reqwest, via its own dependencies). Both map the
//! event's target onto the closed [`Prefix`] set by [`target_prefix`] and write through the global
//! logger, so a steam-vent heartbeat failure reads as `[WARNING]: [Steam]: ...` in `gamelib.log`.
//!
//! Level policy (D-16, amended by D-19): WARN and above by default; only the shell reading
//! `GAMELIB_LOG_LEVEL=debug` raises it to DEBUG (this crate reads no env: the caller passes the
//! [`CrateLevel`] in). TRACE never enters. One default-level exception (90.2-40, D-18): INFO from
//! the ported Steam services ([`DOMAIN_INFO_TARGETS`]) is admitted, as their TypeScript `logInfo`
//! lines were, minus the modules in [`DOMAIN_INFO_EXCLUDED_MODULES`].
//!
//! No feedback loop: an event raised on the writer thread is dropped, so the writer can never be
//! the cause of its own next entry. [`install_bridges`] is first-call-wins and never panics.

use std::fmt::Write as _;
use std::sync::Arc;

use tracing::field::{Field, Visit};
use tracing::level_filters::LevelFilter;
use tracing::{Event, Metadata, Subscriber};
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};
use tracing_subscriber::registry::LookupSpan;
use tracing_subscriber::Registry;

use crate::prefix::{Level, Prefix};
use crate::sanitize::escape_line_breaks;
use crate::writer::on_writer_thread;

/// How much of a crate's output enters the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrateLevel {
    /// ERROR and WARN (the default).
    Warn,
    /// Adds INFO and DEBUG. TRACE still never enters.
    Debug,
}

/// `Debug` only for a case-insensitive `debug`; anything else, including no value, is `Warn`.
pub fn crate_level_from_env(value: Option<&str>) -> CrateLevel {
    match value {
        Some(v) if v.eq_ignore_ascii_case("debug") => CrateLevel::Debug,
        _ => CrateLevel::Warn,
    }
}

/// Crates whose events are Steam session or depot events. `gamelib_steambridge` (Phase 96) is here too: the TS
/// bridge, including the native helper's relay (`bridge helper [<appId>]: ...`), logged under `LogPrefix.Steam`, and
/// the Rust port keeps that, so `pnpm bridge-census` reads the same `[Steam]` lines.
const STEAM_TARGETS: [&str; 4] = [
    "steam_vent",
    "gamelib_steamcm",
    "gamelib_depot",
    "gamelib_steambridge",
];
/// Crates whose events are the shell's own.
const SHELL_TARGETS: [&str; 1] = ["gamelib_shell"];

/// The ported Steam services whose INFO lines were in `gamelib.log` while they were TypeScript
/// (`logInfo`, D-18 parity). Under [`CrateLevel::Warn`] their INFO records are admitted; every
/// other crate stays at WARN (the D-17 crate map: steam-vent, steamcm, reqwest and the rest). `gamelib_steambridge` joined at Phase 96: the TS
/// bridge, including the native helper's relay, logged its one-shot lines at INFO (`logInfo(.., LogPrefix.Steam)`),
/// and the Rust port keeps that.
const DOMAIN_INFO_TARGETS: [&str; 3] = [
    "gamelib_steamlaunch",
    "gamelib_steaminstall",
    "gamelib_steambridge",
];

/// Modules (full module paths, matched on a module boundary) under [`DOMAIN_INFO_TARGETS`] whose
/// INFO lines stay out of the log under the default level. Each entry is a module with a line that
/// fires per tick, chunk or progress event, or that carries a secret, until the line itself is
/// demoted or redacted and the entry removed. Never list the launch and watch modules
/// (`gamelib_steamlaunch::{watch, direct, play, ctx}`): those lines are what G-90.2-4-WATCH needs.
///
/// Empty at 90.2-40 (INFO census, 90.2-40-SUMMARY): every `log::info!` in both crates outside
/// 90.2-34's four files is a one-shot line with no secret.
///
/// Still empty at Phase 96-06 (INFO census of `gamelib_steambridge`, 46 `log::info!` sites in 13 files): every
/// one is a one-shot or per-op line (the launch-exe resolve, the shim place and originals, the install flow and
/// finish, the redist run's per-depot lines, the maintenance verify, update, uninstall and follow-ups lines, and
/// the helper's spawn, stop and relay lines), none per tick, per chunk or per file, and none carries a secret,
/// the helper path or the pinned dylib path (the helper spawn line drops both, T-28-04). The one line that
/// repeats is the relay of a helper's stdout, at INFO as the TS logged it, and the helper writes nothing to
/// stdout. So 46 lines are kept and no module is excluded or demoted.
const DOMAIN_INFO_EXCLUDED_MODULES: &[&str] = &[];

/// A record's severity, common to the `tracing` and `log` level types.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Severity {
    ErrorOrWarn,
    Info,
    Debug,
    Trace,
}

/// The one admission rule both bridges call. `excluded` is the module exclusion list.
fn admits(level: CrateLevel, severity: Severity, target: &str, excluded: &[&str]) -> bool {
    match (level, severity) {
        (_, Severity::ErrorOrWarn) => true,
        (_, Severity::Trace) => false,
        (CrateLevel::Debug, Severity::Info | Severity::Debug) => true,
        (CrateLevel::Warn, Severity::Debug) => false,
        (CrateLevel::Warn, Severity::Info) => {
            DOMAIN_INFO_TARGETS.iter().any(|n| is_under(target, n))
                && !excluded.iter().any(|m| is_under(target, m))
        }
    }
}

/// True when `target` is `name` or a module path under it (`name::...`).
fn is_under(target: &str, name: &str) -> bool {
    target == name
        || target
            .strip_prefix(name)
            .is_some_and(|rest| rest.starts_with("::"))
}

/// The D-17 map: `steam_vent`, `gamelib_steamcm` and `gamelib_depot` are Steam, `gamelib_shell` is
/// Shell, everything else (gamelib_proc, gamelib_core, hyper, reqwest, rustls, h2, keyring) is
/// Backend. The match is on a module boundary, so `steam_ventilator` is Backend.
pub fn target_prefix(target: &str) -> Prefix {
    if STEAM_TARGETS.iter().any(|n| is_under(target, n)) {
        Prefix::Steam
    } else if SHELL_TARGETS.iter().any(|n| is_under(target, n)) {
        Prefix::Shell
    } else {
        Prefix::Backend
    }
}

/// Where a bridged line goes: the global logger in production, a recorder in tests.
pub type Sink = Arc<dyn Fn(Prefix, Level, &str) + Send + Sync>;

fn global_sink() -> Sink {
    Arc::new(crate::log)
}

fn tracing_level_enabled(
    level: CrateLevel,
    l: &tracing::Level,
    target: &str,
    excluded: &[&str],
) -> bool {
    let severity = if *l <= tracing::Level::WARN {
        Severity::ErrorOrWarn
    } else if *l == tracing::Level::INFO {
        Severity::Info
    } else if *l == tracing::Level::DEBUG {
        Severity::Debug
    } else {
        Severity::Trace
    };
    admits(level, severity, target, excluded)
}

fn map_tracing_level(l: &tracing::Level) -> Level {
    if *l == tracing::Level::ERROR {
        Level::Error
    } else if *l == tracing::Level::WARN {
        Level::Warning
    } else if *l == tracing::Level::INFO {
        Level::Info
    } else {
        Level::Debug
    }
}

/// Renders an event's fields: the `message` field, then ` name=value` for every other field.
#[derive(Default)]
struct FieldRenderer {
    message: String,
    fields: String,
}

impl FieldRenderer {
    fn render(self) -> String {
        if self.message.is_empty() {
            self.fields.trim_start().to_string()
        } else {
            self.message + &self.fields
        }
    }
}

impl Visit for FieldRenderer {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.message = value.to_string();
        } else {
            let _ = write!(self.fields, " {}={}", field.name(), value);
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            self.message = format!("{value:?}");
        } else {
            let _ = write!(self.fields, " {}={:?}", field.name(), value);
        }
    }
}

/// A `tracing` layer that writes events at or above its level to the log as prefixed lines.
pub struct LogLayer {
    level: CrateLevel,
    sink: Sink,
    excluded: &'static [&'static str],
}

impl LogLayer {
    /// Writes to the global logger.
    pub fn new(level: CrateLevel) -> Self {
        LogLayer {
            level,
            sink: global_sink(),
            excluded: DOMAIN_INFO_EXCLUDED_MODULES,
        }
    }

    /// Writes to `sink` (tests).
    pub fn with_sink(level: CrateLevel, sink: Sink) -> Self {
        LogLayer {
            level,
            sink,
            excluded: DOMAIN_INFO_EXCLUDED_MODULES,
        }
    }

    /// Replaces the module exclusion list (tests).
    #[cfg(test)]
    fn with_excluded(mut self, excluded: &'static [&'static str]) -> Self {
        self.excluded = excluded;
        self
    }
}

impl<S> Layer<S> for LogLayer
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    fn enabled(&self, metadata: &Metadata<'_>, _ctx: Context<'_, S>) -> bool {
        tracing_level_enabled(
            self.level,
            metadata.level(),
            metadata.target(),
            self.excluded,
        )
    }

    fn max_level_hint(&self) -> Option<LevelFilter> {
        Some(match self.level {
            // INFO so the domain crates' INFO events reach `enabled`, which filters by target.
            CrateLevel::Warn => LevelFilter::INFO,
            CrateLevel::Debug => LevelFilter::DEBUG,
        })
    }

    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        if on_writer_thread() {
            return;
        }
        let meta = event.metadata();
        let mut fields = FieldRenderer::default();
        event.record(&mut fields);
        (self.sink)(
            target_prefix(meta.target()),
            map_tracing_level(meta.level()),
            &escape_line_breaks(&fields.render()),
        );
    }
}

/// The `log` facade's counterpart of [`LogLayer`], for crates that emit `log` records.
pub struct LogBridge {
    level: CrateLevel,
    sink: Sink,
    excluded: &'static [&'static str],
}

impl LogBridge {
    /// Writes to the global logger.
    pub fn new(level: CrateLevel) -> Self {
        LogBridge {
            level,
            sink: global_sink(),
            excluded: DOMAIN_INFO_EXCLUDED_MODULES,
        }
    }

    /// Writes to `sink` (tests).
    pub fn with_sink(level: CrateLevel, sink: Sink) -> Self {
        LogBridge {
            level,
            sink,
            excluded: DOMAIN_INFO_EXCLUDED_MODULES,
        }
    }

    /// Replaces the module exclusion list (tests).
    #[cfg(test)]
    fn with_excluded(mut self, excluded: &'static [&'static str]) -> Self {
        self.excluded = excluded;
        self
    }
}

fn log_level_enabled(level: CrateLevel, l: log::Level, target: &str, excluded: &[&str]) -> bool {
    let severity = match l {
        log::Level::Error | log::Level::Warn => Severity::ErrorOrWarn,
        log::Level::Info => Severity::Info,
        log::Level::Debug => Severity::Debug,
        log::Level::Trace => Severity::Trace,
    };
    admits(level, severity, target, excluded)
}

fn map_log_level(l: log::Level) -> Level {
    match l {
        log::Level::Error => Level::Error,
        log::Level::Warn => Level::Warning,
        log::Level::Info => Level::Info,
        log::Level::Debug | log::Level::Trace => Level::Debug,
    }
}

impl log::Log for LogBridge {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        log_level_enabled(
            self.level,
            metadata.level(),
            metadata.target(),
            self.excluded,
        )
    }

    fn log(&self, record: &log::Record<'_>) {
        if !self.enabled(record.metadata()) || on_writer_thread() {
            return;
        }
        (self.sink)(
            target_prefix(record.target()),
            map_log_level(record.level()),
            &escape_line_breaks(&record.args().to_string()),
        );
    }

    fn flush(&self) {}
}

/// Which of the two process-wide bridges [`install_bridges`] put in place (IN-08): a global the
/// process already had (another subscriber, another `log` logger) leaves only that one missing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BridgesInstalled {
    /// The `tracing` layer (steam-vent, gamelib-steamcm).
    pub tracing: bool,
    /// The `log` facade bridge (reqwest and the other `log` crates).
    pub log: bool,
}

impl BridgesInstalled {
    /// Both bridges are in place.
    pub fn all(self) -> bool {
        self.tracing && self.log
    }
}

/// Installs both bridges process-wide: a `tracing` `Registry` carrying a [`LogLayer`], and a
/// [`LogBridge`] as the `log` logger with `log::max_level` set to match. First call wins: a bridge
/// whose global was already set (including by a second call) is reported `false`; this never panics.
pub fn install_bridges(level: CrateLevel) -> BridgesInstalled {
    let tracing =
        tracing::subscriber::set_global_default(Registry::default().with(LogLayer::new(level)))
            .is_ok();
    let log = log::set_boxed_logger(Box::new(LogBridge::new(level))).is_ok();
    if log {
        log::set_max_level(match level {
            // INFO so the domain crates' `log::info!` reaches `enabled`, which filters by target.
            CrateLevel::Warn => log::LevelFilter::Info,
            CrateLevel::Debug => log::LevelFilter::Debug,
        });
    }
    BridgesInstalled { tracing, log }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writer::{mark_writer_thread, LogConfig, Logger, TzOffset};
    use gamelib_core::clock::Clock;
    use gamelib_core::paths::{join, Platform};
    use gamelib_testutil::FakeHome;
    use std::sync::Mutex;
    use std::time::Duration;

    type Seen = Arc<Mutex<Vec<(Prefix, Level, String)>>>;

    fn recorder() -> (Seen, Sink) {
        let seen: Seen = Arc::new(Mutex::new(Vec::new()));
        let writer = Arc::clone(&seen);
        let sink: Sink = Arc::new(move |p, l, m| {
            writer.lock().unwrap().push((p, l, m.to_string()));
        });
        (seen, sink)
    }

    fn with_layer<R>(level: CrateLevel, sink: Sink, f: impl FnOnce() -> R) -> R {
        let subscriber = Registry::default().with(LogLayer::with_sink(level, sink));
        tracing::subscriber::with_default(subscriber, f)
    }

    fn lines(seen: &Seen) -> Vec<(Prefix, Level, String)> {
        seen.lock().unwrap().clone()
    }

    fn record(target: &str, level: log::Level, msg: &str) -> (String, log::Level, String) {
        (target.to_string(), level, msg.to_string())
    }

    fn feed(bridge: &LogBridge, (target, level, msg): (String, log::Level, String)) {
        use log::Log;
        bridge.log(
            &log::Record::builder()
                .target(&target)
                .level(level)
                .args(format_args!("{msg}"))
                .build(),
        );
    }

    #[test]
    fn a_steam_vent_warning_keeps_its_message_and_renders_fields_after_it() {
        let (seen, sink) = recorder();
        with_layer(CrateLevel::Warn, sink, || {
            tracing::warn!(target: "steam_vent::connection", reason = "eof", "heartbeat failed");
        });
        assert_eq!(
            lines(&seen),
            vec![(
                Prefix::Steam,
                Level::Warning,
                "heartbeat failed reason=eof".to_string()
            )]
        );
    }

    #[test]
    fn non_string_fields_render_as_debug_after_the_message() {
        let (seen, sink) = recorder();
        with_layer(CrateLevel::Warn, sink, || {
            tracing::error!(target: "steam_vent::x", code = 5u32, retry = false, "logon refused");
        });
        assert_eq!(
            lines(&seen),
            vec![(
                Prefix::Steam,
                Level::Error,
                "logon refused code=5 retry=false".to_string()
            )]
        );
    }

    #[test]
    fn target_prefix_maps_the_closed_set_on_module_boundaries() {
        assert_eq!(target_prefix("steam_vent"), Prefix::Steam);
        assert_eq!(target_prefix("steam_vent::connection"), Prefix::Steam);
        assert_eq!(target_prefix("gamelib_steamcm::vent"), Prefix::Steam);
        assert_eq!(target_prefix("gamelib_depot::chunk"), Prefix::Steam);
        assert_eq!(target_prefix("gamelib_shell"), Prefix::Shell);
        assert_eq!(target_prefix("gamelib_shell::sidecar"), Prefix::Shell);
        assert_eq!(target_prefix("hyper_util::client"), Prefix::Backend);
        assert_eq!(target_prefix("reqwest::connect"), Prefix::Backend);
        assert_eq!(target_prefix("gamelib_proc::diag"), Prefix::Backend);
        assert_eq!(target_prefix("gamelib_core"), Prefix::Backend);
        assert_eq!(target_prefix("gamelib_steambridge"), Prefix::Steam);
        assert_eq!(
            target_prefix("gamelib_steambridge::helper::spawn"),
            Prefix::Steam
        );
        assert_eq!(target_prefix("gamelib_steambridgex"), Prefix::Backend);
        assert_eq!(target_prefix("steam_ventilator"), Prefix::Backend);
        assert_eq!(target_prefix("steam_vent_proto::x"), Prefix::Backend);
        assert_eq!(target_prefix(""), Prefix::Backend);
    }

    #[test]
    fn crate_level_is_debug_only_for_a_case_insensitive_debug() {
        assert_eq!(crate_level_from_env(None), CrateLevel::Warn);
        assert_eq!(crate_level_from_env(Some("")), CrateLevel::Warn);
        assert_eq!(crate_level_from_env(Some("warn")), CrateLevel::Warn);
        assert_eq!(crate_level_from_env(Some("trace")), CrateLevel::Warn);
        assert_eq!(crate_level_from_env(Some("debug")), CrateLevel::Debug);
        assert_eq!(crate_level_from_env(Some("DeBuG")), CrateLevel::Debug);
    }

    #[test]
    fn a_debug_event_is_dropped_at_warn_and_kept_at_debug() {
        let (seen, sink) = recorder();
        with_layer(CrateLevel::Warn, sink, || {
            tracing::debug!(target: "steam_vent::x", "chatty");
            tracing::info!(target: "steam_vent::x", "also chatty");
        });
        assert!(lines(&seen).is_empty());

        let (seen, sink) = recorder();
        with_layer(CrateLevel::Debug, sink, || {
            tracing::debug!(target: "steam_vent::x", "chatty");
            tracing::info!(target: "steam_vent::x", "also chatty");
        });
        assert_eq!(
            lines(&seen),
            vec![
                (Prefix::Steam, Level::Debug, "chatty".to_string()),
                (Prefix::Steam, Level::Info, "also chatty".to_string()),
            ]
        );
    }

    #[test]
    fn trace_never_enters_even_at_debug() {
        let (seen, sink) = recorder();
        with_layer(CrateLevel::Debug, sink, || {
            tracing::trace!(target: "steam_vent::x", "very chatty");
        });
        assert!(lines(&seen).is_empty());
    }

    #[test]
    fn an_event_inside_a_span_at_debug_is_delivered() {
        let (seen, sink) = recorder();
        with_layer(CrateLevel::Debug, sink, || {
            let span = tracing::debug_span!(target: "steam_vent::x", "logon", attempt = 2u32);
            let _entered = span.enter();
            tracing::warn!(target: "steam_vent::x", "inside the span");
        });
        assert_eq!(
            lines(&seen),
            vec![(Prefix::Steam, Level::Warning, "inside the span".to_string())]
        );
    }

    #[test]
    fn a_tracing_event_raised_on_the_writer_thread_is_dropped() {
        let (seen, sink) = recorder();
        let on_writer = Arc::clone(&seen);
        std::thread::spawn(move || {
            mark_writer_thread();
            let subscriber = Registry::default().with(LogLayer::with_sink(CrateLevel::Warn, sink));
            tracing::subscriber::with_default(subscriber, || {
                tracing::error!(target: "steam_vent::x", "raised while writing");
            });
        })
        .join()
        .unwrap();
        assert!(lines(&on_writer).is_empty());
    }

    #[test]
    fn a_reqwest_warning_lands_as_a_backend_warning() {
        let (seen, sink) = recorder();
        let bridge = LogBridge::with_sink(CrateLevel::Warn, sink);
        feed(
            &bridge,
            record("reqwest::connect", log::Level::Warn, "dns error: refused"),
        );
        assert_eq!(
            lines(&seen),
            vec![(
                Prefix::Backend,
                Level::Warning,
                "dns error: refused".to_string()
            )]
        );
    }

    #[test]
    fn a_log_debug_record_is_dropped_at_warn_and_kept_at_debug() {
        let (seen, sink) = recorder();
        let bridge = LogBridge::with_sink(CrateLevel::Warn, sink);
        feed(
            &bridge,
            record(
                "reqwest::connect",
                log::Level::Debug,
                "starting new connection",
            ),
        );
        assert!(lines(&seen).is_empty());

        let (seen, sink) = recorder();
        let bridge = LogBridge::with_sink(CrateLevel::Debug, sink);
        feed(
            &bridge,
            record(
                "reqwest::connect",
                log::Level::Debug,
                "starting new connection",
            ),
        );
        assert_eq!(
            lines(&seen),
            vec![(
                Prefix::Backend,
                Level::Debug,
                "starting new connection".to_string()
            )]
        );
    }

    #[test]
    fn a_log_trace_record_is_always_dropped() {
        for level in [CrateLevel::Warn, CrateLevel::Debug] {
            let (seen, sink) = recorder();
            let bridge = LogBridge::with_sink(level, sink);
            feed(
                &bridge,
                record("reqwest::connect", log::Level::Trace, "wire dump"),
            );
            assert!(lines(&seen).is_empty(), "{level:?}");
        }
    }

    #[test]
    fn log_enabled_agrees_with_the_level() {
        use log::Log;
        let meta = |l| log::Metadata::builder().level(l).target("reqwest").build();
        let warn = LogBridge::with_sink(CrateLevel::Warn, recorder().1);
        assert!(warn.enabled(&meta(log::Level::Error)));
        assert!(warn.enabled(&meta(log::Level::Warn)));
        assert!(!warn.enabled(&meta(log::Level::Info)));
        assert!(!warn.enabled(&meta(log::Level::Debug)));
        let debug = LogBridge::with_sink(CrateLevel::Debug, recorder().1);
        assert!(debug.enabled(&meta(log::Level::Info)));
        assert!(debug.enabled(&meta(log::Level::Debug)));
        assert!(!debug.enabled(&meta(log::Level::Trace)));
    }

    #[test]
    fn a_log_record_on_the_writer_thread_is_dropped() {
        let (seen, sink) = recorder();
        let on_writer = Arc::clone(&seen);
        std::thread::spawn(move || {
            mark_writer_thread();
            let bridge = LogBridge::with_sink(CrateLevel::Warn, sink);
            feed(
                &bridge,
                record(
                    "reqwest::connect",
                    log::Level::Error,
                    "raised while writing",
                ),
            );
        })
        .join()
        .unwrap();
        assert!(lines(&on_writer).is_empty());
    }

    #[test]
    fn a_bridged_message_with_line_breaks_is_written_on_one_line() {
        // WR-02 (writer half): text a crate echoes from a server can carry CR/LF, and a raw one
        // would start a forged second line in the file users upload.
        let (seen, sink) = recorder();
        with_layer(CrateLevel::Warn, sink, || {
            tracing::warn!(target: "steam_vent::x", k = "v\r\nw", "a\nb");
        });
        assert_eq!(
            lines(&seen),
            vec![(
                Prefix::Steam,
                Level::Warning,
                "a\\nb k=v\\r\\nw".to_string()
            )]
        );

        let (seen, sink) = recorder();
        let bridge = LogBridge::with_sink(CrateLevel::Warn, sink);
        feed(&bridge, record("reqwest::x", log::Level::Error, "x\r\ny"));
        assert_eq!(
            lines(&seen),
            vec![(Prefix::Backend, Level::Error, "x\\r\\ny".to_string())]
        );
    }

    #[test]
    fn domain_info_targets_reach_the_log_under_the_default_level() {
        let (seen, sink) = recorder();
        let bridge = LogBridge::with_sink(CrateLevel::Warn, sink);
        feed(
            &bridge,
            record(
                "gamelib_steamlaunch::watch",
                log::Level::Info,
                "watch started",
            ),
        );
        feed(
            &bridge,
            record("gamelib_steaminstall::delete", log::Level::Info, "deleted"),
        );
        feed(
            &bridge,
            record("gamelib_steamlaunch", log::Level::Info, "root"),
        );
        assert_eq!(
            lines(&seen),
            vec![
                (Prefix::Backend, Level::Info, "watch started".to_string()),
                (Prefix::Backend, Level::Info, "deleted".to_string()),
                (Prefix::Backend, Level::Info, "root".to_string()),
            ]
        );

        // The tracing layer applies the same rule.
        let (seen, sink) = recorder();
        with_layer(CrateLevel::Warn, sink, || {
            tracing::info!(target: "gamelib_steamlaunch::watch", "traced watch line");
        });
        assert_eq!(
            lines(&seen),
            vec![(
                Prefix::Backend,
                Level::Info,
                "traced watch line".to_string()
            )]
        );
    }

    #[test]
    fn other_crates_stay_at_warn_under_the_default_level() {
        let (seen, sink) = recorder();
        let bridge = LogBridge::with_sink(CrateLevel::Warn, sink);
        for target in [
            "gamelib_proc",
            "gamelib_proc::diag",
            "steam_vent::connection",
            "reqwest::connect",
            "gamelib_steamlaunchx",
            "gamelib_steamlaunchx::watch",
            "gamelib_steaminstall_extra",
        ] {
            feed(&bridge, record(target, log::Level::Info, "chatty"));
            feed(&bridge, record(target, log::Level::Debug, "chattier"));
        }
        assert!(lines(&seen).is_empty());

        // DEBUG from a domain crate stays out under the default level too: only INFO is admitted.
        feed(
            &bridge,
            record("gamelib_steamlaunch::watch", log::Level::Debug, "tick"),
        );
        assert!(lines(&seen).is_empty());

        let (seen, sink) = recorder();
        with_layer(CrateLevel::Warn, sink, || {
            tracing::info!(target: "steam_vent::x", "chatty");
            tracing::info!(target: "gamelib_steamlaunchx", "chatty");
            tracing::debug!(target: "gamelib_steamlaunch::watch", "tick");
        });
        assert!(lines(&seen).is_empty());
    }

    #[test]
    fn excluded_modules_stay_at_warn() {
        // The test passes its own list, so it holds whatever the shipped list holds.
        const EXCLUDED: &[&str] = &["gamelib_steaminstall::depot"];
        let (seen, sink) = recorder();
        let bridge = LogBridge::with_sink(CrateLevel::Warn, sink).with_excluded(EXCLUDED);
        feed(
            &bridge,
            record("gamelib_steaminstall::depot", log::Level::Info, "excluded"),
        );
        feed(
            &bridge,
            record(
                "gamelib_steaminstall::depot::chunk",
                log::Level::Info,
                "excluded submodule",
            ),
        );
        assert!(lines(&seen).is_empty());
        feed(
            &bridge,
            record("gamelib_steaminstall::select", log::Level::Info, "sibling"),
        );
        feed(
            &bridge,
            record("gamelib_steaminstall::depotx", log::Level::Info, "boundary"),
        );
        // WARN from an excluded module still enters: only INFO is kept out.
        feed(
            &bridge,
            record("gamelib_steaminstall::depot", log::Level::Warn, "warned"),
        );
        let got: Vec<String> = lines(&seen).into_iter().map(|(_, _, m)| m).collect();
        assert_eq!(got, vec!["sibling", "boundary", "warned"]);

        // The tracing layer applies the same list.
        let (seen, sink) = recorder();
        let subscriber = Registry::default()
            .with(LogLayer::with_sink(CrateLevel::Warn, sink).with_excluded(EXCLUDED));
        tracing::subscriber::with_default(subscriber, || {
            tracing::info!(target: "gamelib_steaminstall::depot::chunk", "excluded");
            tracing::info!(target: "gamelib_steaminstall::depotx", "boundary");
        });
        let got: Vec<String> = lines(&seen).into_iter().map(|(_, _, m)| m).collect();
        assert_eq!(got, vec!["boundary"]);

        // Under the debug level the list does not apply.
        let (seen, sink) = recorder();
        let bridge = LogBridge::with_sink(CrateLevel::Debug, sink).with_excluded(EXCLUDED);
        feed(
            &bridge,
            record("gamelib_steaminstall::depot", log::Level::Info, "debug"),
        );
        assert_eq!(lines(&seen).len(), 1);
    }

    #[test]
    fn launch_and_watch_modules_are_admitted() {
        // The shipped exclusion list: G-90.2-4-WATCH needs these lines, so none of them is listed.
        let (seen, sink) = recorder();
        let bridge = LogBridge::with_sink(CrateLevel::Warn, sink);
        for module in ["watch", "direct", "play", "ctx"] {
            feed(
                &bridge,
                record(
                    &format!("gamelib_steamlaunch::{module}"),
                    log::Level::Info,
                    module,
                ),
            );
        }
        let got: Vec<String> = lines(&seen).into_iter().map(|(_, _, m)| m).collect();
        assert_eq!(got, vec!["watch", "direct", "play", "ctx"]);
        for module in DOMAIN_INFO_EXCLUDED_MODULES {
            for launch in ["watch", "direct", "play", "ctx"] {
                assert!(
                    !is_under(&format!("gamelib_steamlaunch::{launch}"), module),
                    "{module} would hide gamelib_steamlaunch::{launch}"
                );
            }
        }
    }

    #[test]
    fn bridge_crate_lines_read_as_steam_and_their_info_is_admitted() {
        let (seen, sink) = recorder();
        let bridge = LogBridge::with_sink(CrateLevel::Warn, sink);
        feed(
            &bridge,
            record(
                "gamelib_steambridge::helper::spawn",
                log::Level::Info,
                "ensureHelperSpawned: spawning a bridge helper",
            ),
        );
        feed(
            &bridge,
            record(
                "gamelib_steambridge::helper::spawn",
                log::Level::Warn,
                "bridge helper [206060]: LISTEN",
            ),
        );
        // A module boundary: another crate that merely starts with the name stays out at INFO.
        feed(
            &bridge,
            record("gamelib_steambridgex", log::Level::Info, "chatty"),
        );
        feed(
            &bridge,
            record(
                "gamelib_steambridge::helper::spawn",
                log::Level::Debug,
                "tick",
            ),
        );
        assert_eq!(
            lines(&seen),
            vec![
                (
                    Prefix::Steam,
                    Level::Info,
                    "ensureHelperSpawned: spawning a bridge helper".to_string()
                ),
                (
                    Prefix::Steam,
                    Level::Warning,
                    "bridge helper [206060]: LISTEN".to_string()
                ),
            ]
        );
    }

    #[test]
    fn a_bridge_module_in_the_exclusion_list_stays_at_warn() {
        // The shipped list names no bridge module (the 96-06 census), so the test passes its own.
        const EXCLUDED: &[&str] = &["gamelib_steambridge::redist"];
        let (seen, sink) = recorder();
        let bridge = LogBridge::with_sink(CrateLevel::Warn, sink).with_excluded(EXCLUDED);
        feed(
            &bridge,
            record(
                "gamelib_steambridge::redist::run",
                log::Level::Info,
                "excluded",
            ),
        );
        feed(
            &bridge,
            record("gamelib_steambridge::place", log::Level::Info, "kept"),
        );
        let got: Vec<String> = lines(&seen).into_iter().map(|(_, _, m)| m).collect();
        assert_eq!(got, vec!["kept"]);
    }

    #[test]
    fn every_bridge_module_with_an_info_line_is_admitted_by_the_shipped_list() {
        // The modules the 96-06 census found INFO lines in: none may sit under an excluded module.
        for module in [
            "drm_stamp",
            "helper::registry",
            "helper::spawn",
            "install::finish",
            "install::flow",
            "launch_exe",
            "maintenance::followups",
            "maintenance::uninstall",
            "maintenance::update",
            "maintenance::verify",
            "originals",
            "place",
            "redist::run",
        ] {
            let target = format!("gamelib_steambridge::{module}");
            assert!(
                admits(
                    CrateLevel::Warn,
                    Severity::Info,
                    &target,
                    DOMAIN_INFO_EXCLUDED_MODULES
                ),
                "{target} is not admitted at INFO"
            );
        }
    }

    #[test]
    fn debug_level_is_unchanged_by_the_domain_rule() {
        let (seen, sink) = recorder();
        let bridge = LogBridge::with_sink(CrateLevel::Debug, sink);
        feed(&bridge, record("reqwest::x", log::Level::Info, "a"));
        feed(
            &bridge,
            record("gamelib_steamlaunch::watch", log::Level::Debug, "b"),
        );
        feed(&bridge, record("reqwest::x", log::Level::Trace, "c"));
        assert_eq!(
            lines(&seen),
            vec![
                (Prefix::Backend, Level::Info, "a".to_string()),
                (Prefix::Backend, Level::Debug, "b".to_string()),
            ]
        );
    }

    #[test]
    fn install_bridges_sets_the_log_ceiling_and_a_second_call_returns_false() {
        // The only test in this crate that touches the process-global subscriber and logger; every
        // other test scopes its subscriber with `with_default` or drives `LogBridge::log` directly.
        assert!(install_bridges(CrateLevel::Warn).all());
        // INFO is the ceiling under the default level so the ported Steam services' INFO macros
        // reach `enabled`, which admits only those targets.
        assert_eq!(log::max_level(), log::LevelFilter::Info);
        // Both globals are taken now: each bridge is reported missing, by name (IN-08).
        assert_eq!(
            install_bridges(CrateLevel::Debug),
            BridgesInstalled {
                tracing: false,
                log: false
            }
        );
        assert_eq!(log::max_level(), log::LevelFilter::Info);
    }

    struct FixedClock;
    impl Clock for FixedClock {
        fn now_ms(&self) -> u64 {
            // 2026-11-20 13:05:09 at UTC+13.
            1_795_133_109_000
        }
    }

    struct FixedTz;
    impl TzOffset for FixedTz {
        fn offset_minutes(&self, _epoch_ms: u64) -> i32 {
            780
        }
    }

    #[test]
    fn a_bridged_steam_vent_warning_reaches_gamelib_log_as_a_formatted_steam_line() {
        let home = FakeHome::new("gamelib-log-bridge-");
        let root = home.root().to_string_lossy().into_owned();
        let logger = Arc::new(Logger::start(LogConfig {
            platform: Platform::current(),
            user_data: join(Platform::current(), &root, &["userData"]),
            log_dir: root.clone(),
            clock: Arc::new(FixedClock),
            tz: Arc::new(FixedTz),
        }));
        let to_logger = Arc::clone(&logger);
        let sink: Sink = Arc::new(move |p, l, m| to_logger.log(p, l, m));
        with_layer(CrateLevel::Warn, sink, || {
            tracing::warn!(target: "steam_vent::connection", reason = "eof", "heartbeat failed");
        });
        assert!(logger.flush(Duration::from_secs(10)), "flush timed out");
        let written = std::fs::read_to_string(join(Platform::current(), &root, &["gamelib.log"]))
            .expect("gamelib.log was written");
        assert_eq!(
            written,
            "(13:05:09) [WARNING]: [Steam]:           heartbeat failed reason=eof\n"
        );
    }
}
