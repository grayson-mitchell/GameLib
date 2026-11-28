//! `createSystemInfoCache` (`utils/systeminfo/index.ts`, debug/gog-spawn-reduction fix 3): the value cache
//! and the in-flight read of one context. Concurrent `cache=true` callers share one fetch; a later
//! `cache=true` caller gets the value with no probe; `cache=false` always fetches (and refreshes the
//! value). There is no time limit on the value, as in the TS.
//!
//! One departure from the TS: a read whose GPU naming was cut short by a resolver failure is answered
//! (to its caller and every waiter) but not kept, so the next `cache=true` read retries. The TS kept every
//! read. No golden case scripts a resolver failure, so there is no `deltas.json` entry.

use std::future::Future;
use std::sync::{Arc, Mutex};

use tokio::sync::watch;

use super::{ProbeError, SystemInformation};

type Outcome = Result<Arc<SystemInformation>, ProbeError>;

struct InFlight {
    id: u64,
    result: watch::Receiver<Option<Outcome>>,
}

#[derive(Default)]
struct State {
    cached: Option<Arc<SystemInformation>>,
    in_flight: Option<InFlight>,
    next_id: u64,
}

/// One cache per [`crate::ctx::InfoCtx`]; two caches share nothing.
#[derive(Default)]
pub struct SystemInfoCache {
    state: Mutex<State>,
}

/// Clears the read's in-flight slot when the leader finishes or is dropped (the TS `finally`), but only
/// when the slot still holds this read.
struct ClearOnDrop<'a> {
    cache: &'a SystemInfoCache,
    id: u64,
}

impl Drop for ClearOnDrop<'_> {
    fn drop(&mut self) {
        let mut state = self.cache.lock();
        if state.in_flight.as_ref().is_some_and(|f| f.id == self.id) {
            state.in_flight = None;
        }
    }
}

impl SystemInfoCache {
    pub fn new() -> SystemInfoCache {
        SystemInfoCache::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        // A panic while the lock is held cannot leave the state half written (each step is one
        // assignment), so a poisoned lock is still usable.
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// What a call does under the lock: answer from the value, wait for the read in flight, or lead a read.
    fn decide(&self, cache: bool) -> Decision {
        let mut state = self.lock();
        if cache {
            if let Some(value) = &state.cached {
                return Decision::Cached(Arc::clone(value));
            }
            if let Some(flight) = &state.in_flight {
                return Decision::Wait(flight.result.clone());
            }
        }
        state.next_id += 1;
        let id = state.next_id;
        let (sender, receiver) = watch::channel(None);
        if cache {
            state.in_flight = Some(InFlight {
                id,
                result: receiver,
            });
        }
        Decision::Lead(sender, id)
    }

    /// `getSystemInfo(deps, cache)`: `fetch` runs only when this call has to read. Every read is kept.
    pub async fn get(
        &self,
        cache: bool,
        fetch: impl Future<Output = Result<SystemInformation, ProbeError>>,
    ) -> Outcome {
        self.get_keeping(cache, async { fetch.await.map(|info| (info, true)) })
            .await
    }

    /// [`get`](SystemInfoCache::get) where `fetch` also says whether the read may be kept. A read it says
    /// not to keep is answered to its caller and to every waiter on it, but `cached` is left as it was
    /// (so a later `cache=true` read fetches again, and a `cache=false` read never replaces a kept value
    /// with a lesser one).
    pub async fn get_keeping(
        &self,
        cache: bool,
        fetch: impl Future<Output = Result<(SystemInformation, bool), ProbeError>>,
    ) -> Outcome {
        let (sender, id) = match self.decide(cache) {
            Decision::Cached(value) => return Ok(value),
            Decision::Wait(mut receiver) => {
                return match receiver.wait_for(Option::is_some).await {
                    Ok(done) => done.clone().unwrap_or(Err(ProbeError::Cancelled)),
                    Err(_) => Err(ProbeError::Cancelled),
                };
            }
            Decision::Lead(sender, id) => (sender, id),
        };
        let _clear = ClearOnDrop { cache: self, id };
        let fetched = fetch.await.map(|(info, keep)| (Arc::new(info), keep));
        if let Ok((value, true)) = &fetched {
            self.lock().cached = Some(Arc::clone(value));
        }
        let outcome: Outcome = fetched.map(|(value, _)| value);
        // The waiters read it; a receiver that is gone is not an error.
        let _ = sender.send(Some(outcome.clone()));
        outcome
    }
}

enum Decision {
    Cached(Arc<SystemInformation>),
    Wait(watch::Receiver<Option<Outcome>>),
    Lead(watch::Sender<Option<Outcome>>, u64),
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::super::deck::SteamDeckInfo;
    use super::super::memory::MemoryInfo;
    use super::super::versions::SoftwareVersions;
    use super::super::SystemProbe;
    use super::*;

    fn info(cpu: &str) -> SystemInformation {
        SystemInformation {
            probe: SystemProbe {
                cpu_model: cpu.to_string(),
                cores: 2,
                memory: MemoryInfo {
                    total: 2048,
                    used: 1024,
                },
                gpus: Vec::new(),
                os_platform: "linux",
                os_name: "Test".to_string(),
                os_version: "1".to_string(),
                steam_deck: SteamDeckInfo::NotDeck,
                is_flatpak: false,
                is_app_image: false,
            },
            total_formatted: "2 KiB".to_string(),
            used_formatted: "1 KiB".to_string(),
            software: SoftwareVersions {
                heroic_version: "1.0.0".to_string(),
                legendary_version: "invalid".to_string(),
                gogdl_version: "invalid".to_string(),
                comet_version: "invalid".to_string(),
                nile_version: "invalid".to_string(),
            },
        }
    }

    fn cpu(outcome: Outcome) -> String {
        outcome.expect("a read").probe.cpu_model.clone()
    }

    #[tokio::test]
    async fn a_read_that_is_not_kept_is_answered_and_the_next_read_fetches_again() {
        let cache = SystemInfoCache::new();
        let fetches = AtomicUsize::new(0);
        let first = cache
            .get_keeping(true, async {
                fetches.fetch_add(1, Ordering::SeqCst);
                Ok((info("a"), false))
            })
            .await;
        assert_eq!(cpu(first), "a");
        let second = cache
            .get(true, async {
                fetches.fetch_add(1, Ordering::SeqCst);
                Ok(info("b"))
            })
            .await;
        assert_eq!(cpu(second), "b");
        assert_eq!(fetches.load(Ordering::SeqCst), 2);
        let third = cache
            .get(true, async {
                fetches.fetch_add(1, Ordering::SeqCst);
                Ok(info("c"))
            })
            .await;
        assert_eq!(cpu(third), "b");
        assert_eq!(fetches.load(Ordering::SeqCst), 2);
    }
}
