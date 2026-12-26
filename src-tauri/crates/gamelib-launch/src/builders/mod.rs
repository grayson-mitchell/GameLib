//! The launch builders (88.1-06, D-01): the pure functions the launcher assembles a game's command and
//! environment from, ported from `launcher.ts` and `gamescopeCommand.ts` and replayed against the goldens
//! 88.1-01 recorded from the TypeScript (`tests/golden_builders.rs`).
//!
//! - [`wine_flags`]: `getWineFlags` and `getWineFlagsArray`, the `--wine` / `--no-wine` / `--wrapper` flags a store
//!   runner is handed (91.1-08); the umu helpers are `gamelib-wine`'s, not copied.
//! - [`wrappers`]: `setupWrapperEnvVars`, `setupWrappers` and the npm-shlex `split` / `join` they use.
//! - [`gamescope`]: `buildGameScopeCommand` and the bounded `gamescope --help` probe.
//! - [`known_fix_env`]: the tier-1 `envVariables` of a game, as an object of string values.
//! - [`env`]: `setupEnvVars`, `setupWineEnvVars` and `isMacSonomaOrHigher` over the 87 wine core, called
//!   in place (87 D-22), never re-ported.
//!
//! Every function takes what the TS read from `process.env` or the OS as an argument; the crate reads
//! neither.

pub mod env;
pub mod gamescope;
pub mod known_fix_env;
pub mod mangohud;
pub mod wine_flags;
pub mod wrappers;
