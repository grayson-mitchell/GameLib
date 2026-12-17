//! The wineservers a quit has to end because it cut short the wine work that started them (97.3 gate G2).
//!
//! A wine client that finds no wineserver for its prefix forks one and then connects to it. The server is a daemon (own
//! session, parent launchd), so no kill of the client or of its process group reaches it, and it arms its idle-exit timer
//! only when its last client leaves. **A client killed between the fork and the connect therefore leaves a wineserver
//! that never had a client and never exits** (measured on CrossOver 26.3 with `wine --demo-status` killed in about its
//! first 200 ms; a probe left to finish has its server gone about 4 s later). A quit kills exactly such clients: it drops
//! a bridged Play's preparation and ends the game page's licence probe. The quit's other `wineserver -k`
//! (`gamelib-steambridge`, `session::stop::exit_stop`) reaches only bottles with a recorded session, which neither has.
//!
//! So the context keeps, per bottle, the CrossOver probes and launch preparations running in it, and whether one was cut
//! short. The exit drain asks [`CutShortWine::quit_kills`] what that leaves to end. Two rules bound the answer:
//!
//! - only a per-game bridge bottle (`GameLibSteamBridge-<appId>`) is ever tracked: no other bottle's wineserver is named;
//! - only a wineserver that was **not** already serving the bottle when the work began is named, so a game an earlier
//!   GameLib left running is not ended because this one looked at its page.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::bottles::lifecycle::dirname;
use crate::bottles::paths::bottle_dir;
use crate::bottles::remove_bridge::BRIDGE_BOTTLE_PREFIX;
use crate::jsutil::path_join;

/// The pid of the wineserver serving a prefix directory, `None` when none is.
pub type ServerLookup = Arc<dyn Fn(&Path) -> Option<u32> + Send + Sync>;

/// How often [`CutShortWine::quit_kills`] looks again while it waits.
const POLL: Duration = Duration::from_millis(25);

/// One `wineserver -k` a quit owes. It runs with `env` and with `WINEPREFIX` set to `prefix`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuitKill {
    /// CrossOver's wineserver binary, absolute.
    pub wineserver: String,
    pub env: Vec<(String, String)>,
    /// The bottle's directory.
    pub prefix: PathBuf,
}

#[derive(Default)]
struct Bottle {
    prefix: PathBuf,
    /// The CrossOver bin directory of the newest probe; `None` until one has run, and nothing can be owed before.
    bin_dir: Option<String>,
    /// The probes running now.
    probes: usize,
    /// The launches preparing now.
    launches: usize,
    /// Who served the bottle when the newest probe or launch began.
    before: Option<u32>,
    /// `Some`: work was cut short and no probe has answered since. The value is who served the bottle before that work.
    owed: Option<Option<u32>>,
}

/// The cut-short wine work of one engine context. In memory only.
pub struct CutShortWine {
    lookup: ServerLookup,
    bottles: Mutex<HashMap<String, Bottle>>,
}

impl Default for CutShortWine {
    fn default() -> CutShortWine {
        CutShortWine::with_lookup(Arc::new(gamelib_proc::probe::wineserver_pid))
    }
}

/// `GameLibSteamBridge-<appId>`, the app id in ASCII digits, and nothing else.
fn is_per_game_bridge_bottle(name: &str) -> bool {
    name.strip_prefix(BRIDGE_BOTTLE_PREFIX)
        .is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
}

impl CutShortWine {
    /// A tracker that asks `lookup` who serves a bottle. Production asks the kernel ([`Default`]); a test scripts it.
    pub fn with_lookup(lookup: ServerLookup) -> CutShortWine {
        CutShortWine {
            lookup,
            bottles: Mutex::new(HashMap::new()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, Bottle>> {
        self.bottles.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Called before a CrossOver probe of `bottle` starts its wine from `bin_dir`. The answer lives as long as the run:
    /// dropped without [`Probe::exited`] (the run was cancelled, timed out, killed or dropped), the probe was cut short.
    /// `None` for a bottle that is not tracked.
    pub(crate) fn probe(&self, home: &Path, bin_dir: &str, bottle: &str) -> Option<Probe<'_>> {
        if !is_per_game_bridge_bottle(bottle) {
            return None;
        }
        let prefix = PathBuf::from(bottle_dir(home, bottle));
        let before = (self.lookup)(&prefix);
        let mut bottles = self.lock();
        let entry = bottles.entry(bottle.to_string()).or_default();
        entry.prefix = prefix;
        entry.bin_dir = Some(bin_dir.to_string());
        entry.before = before;
        entry.probes += 1;
        Some(Probe {
            tracker: self,
            bottle: bottle.to_string(),
            before,
            code: None,
        })
    }

    /// A launch begins preparing in `bottle`. Answers what [`CutShortWine::launch_ended`] needs back.
    pub(crate) fn launch_began(&self, home: &Path, bottle: &str) -> Option<u32> {
        if !is_per_game_bridge_bottle(bottle) {
            return None;
        }
        let prefix = PathBuf::from(bottle_dir(home, bottle));
        let before = (self.lookup)(&prefix);
        let mut bottles = self.lock();
        let entry = bottles.entry(bottle.to_string()).or_default();
        entry.prefix = prefix;
        entry.before = before;
        entry.launches += 1;
        before
    }

    /// The preparation is over. `quitting`: the quit ended it, so whatever wine it was running was cut short.
    pub(crate) fn launch_ended(&self, bottle: &str, before: Option<u32>, quitting: bool) {
        let mut bottles = self.lock();
        let Some(entry) = bottles.get_mut(bottle) else {
            return;
        };
        entry.launches = entry.launches.saturating_sub(1);
        if quitting && entry.owed.is_none() {
            entry.owed = Some(before);
        }
    }

    /// The `wineserver -k`s the quit owes, for the exit drain. Blocks the calling thread for at most `settle`, and not at
    /// all when nothing was running or cut short: the wine clients are still being killed when a drain starts, and a
    /// wineserver one of them had just forked takes a moment to take its lock. A bottle is named only while a wineserver
    /// other than the one that served it before the work is serving it.
    pub fn quit_kills(&self, settle: Duration) -> Vec<QuitKill> {
        let deadline = Instant::now() + settle;
        loop {
            let mut busy = false;
            let candidates: Vec<(QuitKill, Option<u32>)> = self
                .lock()
                .values()
                .filter_map(|bottle| {
                    let bin_dir = bottle.bin_dir.as_deref()?;
                    let running = bottle.probes > 0 || bottle.launches > 0;
                    if !running && bottle.owed.is_none() {
                        return None;
                    }
                    busy |= running;
                    let kill = QuitKill {
                        wineserver: path_join(&[bin_dir, "wineserver"]),
                        env: vec![("CX_ROOT".to_string(), dirname(bin_dir))],
                        prefix: bottle.prefix.clone(),
                    };
                    Some((kill, bottle.owed.unwrap_or(bottle.before)))
                })
                .collect();
            let asked = candidates.len();
            let kills: Vec<QuitKill> = candidates
                .into_iter()
                .filter(|(kill, before)| {
                    let serving = (self.lookup)(&kill.prefix);
                    serving.is_some() && serving != *before
                })
                .map(|(kill, _)| kill)
                .collect();
            if (!busy && kills.len() == asked) || Instant::now() >= deadline {
                return kills;
            }
            std::thread::sleep(POLL);
        }
    }
}

/// One tracked probe run. See [`CutShortWine::probe`].
pub(crate) struct Probe<'a> {
    tracker: &'a CutShortWine,
    bottle: String,
    before: Option<u32>,
    code: Option<i32>,
}

impl Probe<'_> {
    /// The wine exited by itself with `code`.
    pub(crate) fn exited(mut self, code: i32) {
        self.code = Some(code);
    }
}

impl Drop for Probe<'_> {
    fn drop(&mut self) {
        let mut bottles = self.tracker.lock();
        let Some(entry) = bottles.get_mut(&self.bottle) else {
            return;
        };
        entry.probes = entry.probes.saturating_sub(1);
        match self.code {
            // It had its answer from a wineserver it was connected to, so that server now exits by itself.
            Some(0) => entry.owed = None,
            Some(_) => {}
            None => {
                if entry.owed.is_none() {
                    entry.owed = Some(self.before);
                }
            }
        }
    }
}
