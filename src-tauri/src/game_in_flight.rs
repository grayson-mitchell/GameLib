//! The shell's one per-game set of destructive operations in flight (98.2 review IN-01), shared by the move and the
//! uninstall.
//!
//! The key is the runner plus the app name. A second claim of a held game is refused, so a second move or uninstall of
//! a game that already has one running does nothing. A [`GameClaim`] releases its game when it is dropped, on every
//! path: an answer, an error, an unwind, a thread that never started, a future dropped before its thread started. There
//! is no thread, timer or exit work here, and the lock is held only for one insert or remove.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use gamelib_app::uninstall::Runner;

/// The key of one game: the runner's name and the app name. `Runner` is not `Hash`, so its name stands in.
type GameKey = (&'static str, String);

/// The games with a move or uninstall running. A clone shares the set.
#[derive(Clone, Default)]
pub(crate) struct GamesInFlight(Arc<Mutex<HashSet<GameKey>>>);

impl GamesInFlight {
    /// The one process-wide set. The running app's move and uninstall use it, and tests never do.
    pub(crate) fn global() -> GamesInFlight {
        static GLOBAL: OnceLock<GamesInFlight> = OnceLock::new();
        GLOBAL.get_or_init(GamesInFlight::default).clone()
    }

    /// Claims the game: `Some` when no operation held it, `None` when one does.
    #[must_use]
    pub(crate) fn claim(&self, runner: Runner, app_name: &str) -> Option<GameClaim> {
        let key: GameKey = (runner.as_str(), app_name.to_string());
        let fresh = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key.clone());
        fresh.then(|| GameClaim {
            set: self.clone(),
            key,
        })
    }

    /// Whether the game is held right now.
    #[cfg(test)]
    pub(crate) fn is_held(&self, runner: Runner, app_name: &str) -> bool {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(&(runner.as_str(), app_name.to_string()))
    }
}

/// One game's claim. Dropping it frees the game.
#[must_use]
pub(crate) struct GameClaim {
    set: GamesInFlight,
    key: GameKey,
}

impl Drop for GameClaim {
    fn drop(&mut self) {
        self.set
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_in_flight_a_claimed_game_refuses_a_second_claim_until_the_first_drops() {
        let set = GamesInFlight::default();
        let first = set.claim(Runner::Gog, "g1").expect("a free game");
        assert!(set.is_held(Runner::Gog, "g1"));
        assert!(set.claim(Runner::Gog, "g1").is_none());
        assert!(set.clone().claim(Runner::Gog, "g1").is_none());

        drop(first);
        assert!(!set.is_held(Runner::Gog, "g1"));
        assert!(set.claim(Runner::Gog, "g1").is_some());
    }

    #[test]
    fn game_in_flight_another_runner_or_another_app_name_is_claimable_alongside() {
        let set = GamesInFlight::default();
        let _held = set.claim(Runner::Gog, "g1").expect("a free game");
        let other_runner = set.claim(Runner::Nile, "g1");
        let other_name = set.claim(Runner::Gog, "g2");
        assert!(other_runner.is_some());
        assert!(other_name.is_some());
    }

    #[test]
    fn game_in_flight_a_claim_dropped_by_an_unwind_frees_the_game() {
        let set = GamesInFlight::default();
        let inside = set.clone();
        let unwound = std::panic::catch_unwind(move || {
            let _claim = inside.claim(Runner::Legendary, "l1").expect("a free game");
            panic!("the body unwinds");
        });
        assert!(unwound.is_err());
        assert!(!set.is_held(Runner::Legendary, "l1"));
        assert!(set.claim(Runner::Legendary, "l1").is_some());
    }

    #[test]
    fn game_in_flight_global_is_one_set() {
        let name = "game-in-flight-global-probe";
        let held = GamesInFlight::global()
            .claim(Runner::Sideload, name)
            .expect("a free game");
        assert!(GamesInFlight::global()
            .claim(Runner::Sideload, name)
            .is_none());
        drop(held);
        assert!(GamesInFlight::global()
            .claim(Runner::Sideload, name)
            .is_some());
    }
}
