//! Which way the installed MangoHud can start a program. `prepare_launch` asks before it wraps a game.
//!
//! GameLib prefers `mangohud --dlsym <game>`, as the TypeScript did: that mode also catches games that look up
//! their OpenGL functions themselves. On Ubuntu 22.04 and Pop!_OS 22.04 the packaged MangoHud 0.6.5 ends every
//! program started that way (`can't get libdl.so`, exit 1), so the game died at once with no message
//! (99-UAT item 74). The mode is therefore tried on `true` first.

use std::time::Duration;

use gamelib_core::process::{ProcSpec, SpecRunner};

const PROBE_LABEL: &str = "mangohud-probe";
/// The bound of one probe; there are at most two.
pub const PROBE_TIMEOUT: Duration = Duration::from_millis(5_000);

/// How a game can be started with MangoHud.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MangoHudMode {
    /// `mangohud --dlsym <game>`.
    Dlsym,
    /// `mangohud <game>`: the `--dlsym` mode does not work here.
    Plain,
    /// MangoHud ends whatever it starts; the game must run without it.
    Broken,
}

/// Starts `true` through the MangoHud at `bin`, with `--dlsym` and, when that fails, without it. A probe that
/// does not exit 0 (another code, a signal, a timeout, a spawn failure) is a mode that does not work.
pub async fn probe_mangohud(proc: &dyn SpecRunner, bin: &str) -> MangoHudMode {
    for (argv, mode) in [
        (&["--dlsym", "true"][..], MangoHudMode::Dlsym),
        (&["true"][..], MangoHudMode::Plain),
    ] {
        let mut spec = ProcSpec::new(PROBE_LABEL, bin);
        spec.argv = argv.iter().map(|word| (*word).to_string()).collect();
        spec.timeout = Some(PROBE_TIMEOUT);
        let out = proc.run(spec, None).await;
        if out.code == Some(0) && !out.timed_out && !out.cancelled {
            return mode;
        }
    }
    MangoHudMode::Broken
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_core::process::SpecOutput;
    use gamelib_engine::testing::ScriptedSpecRunner;

    const BIN: &str = "/usr/bin/mangohud";

    fn exits(code: Option<i32>) -> SpecOutput {
        SpecOutput {
            code,
            ..SpecOutput::default()
        }
    }

    fn probe(dlsym: SpecOutput, plain: SpecOutput) -> (MangoHudMode, Vec<Vec<String>>) {
        let runner = ScriptedSpecRunner::new(Vec::new())
            .on(BIN, &["--dlsym", "true"], dlsym)
            .on(BIN, &["true"], plain);
        let mode = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(probe_mangohud(&runner, BIN));
        let spawns = runner.spawns();
        assert!(spawns.iter().all(|s| s.timeout == Some(PROBE_TIMEOUT)));
        (mode, spawns.into_iter().map(|s| s.argv).collect())
    }

    #[test]
    fn a_working_dlsym_mode_is_used_after_one_probe() {
        let (mode, argv) = probe(exits(Some(0)), exits(Some(1)));
        assert_eq!(mode, MangoHudMode::Dlsym);
        assert_eq!(argv, [["--dlsym", "true"]]);
    }

    #[test]
    fn a_broken_dlsym_mode_falls_back_to_plain_and_then_to_none() {
        let timed_out = SpecOutput {
            timed_out: true,
            ..SpecOutput::default()
        };
        for failure in [exits(Some(1)), exits(None), timed_out] {
            assert_eq!(
                probe(failure.clone(), exits(Some(0))).0,
                MangoHudMode::Plain
            );
            assert_eq!(probe(failure.clone(), failure).0, MangoHudMode::Broken);
        }
    }
}
