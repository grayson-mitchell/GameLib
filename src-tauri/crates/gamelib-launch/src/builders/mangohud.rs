//! Which way the installed MangoHud can be used. `prepare_launch` asks before it wraps a game.
//!
//! GameLib runs `mangohud --dlsym <game>`, as the TypeScript did: a script that preloads MangoHud's libraries,
//! which is how it draws over OpenGL. The MangoHud 0.6.5 that Ubuntu 22.04 and Pop!_OS 22.04 package cannot do
//! that beside their glibc (2.35, which has no separate libdl): with `--dlsym` it ends every program
//! (`can't get libdl.so`), and without it every program that uses OpenGL (`can't get dlopen()`), so the game
//! died at once (99-UAT item 74). Plain `mangohud` is therefore no fallback, and a probe of it that starts
//! `true` proves nothing. Over Vulkan MangoHud draws as a layer, which only needs `MANGOHUD=1` and no preload.

use std::time::Duration;

use gamelib_core::process::{ProcSpec, SpecRunner};

const PROBE_LABEL: &str = "mangohud-probe";
/// The bound of the probe.
pub const PROBE_TIMEOUT: Duration = Duration::from_millis(5_000);

/// How a game can be started with MangoHud.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MangoHudMode {
    /// `mangohud --dlsym <game>`: OpenGL and Vulkan.
    Dlsym,
    /// Its libraries cannot be preloaded here: only the Vulkan layer.
    VulkanOnly,
}

impl MangoHudMode {
    /// The words that go before the game's own command, for the MangoHud at `bin`.
    pub fn command(self, bin: String) -> Vec<String> {
        match self {
            MangoHudMode::Dlsym => vec![bin, "--dlsym".to_string()],
            MangoHudMode::VulkanOnly => {
                vec!["/usr/bin/env".to_string(), "MANGOHUD=1".to_string()]
            }
        }
    }
}

/// Starts `true` through `mangohud --dlsym`. Anything but exit 0 (another code, a signal, a timeout, a spawn
/// failure) means the libraries cannot be preloaded.
pub async fn probe_mangohud(proc: &dyn SpecRunner, bin: &str) -> MangoHudMode {
    let mut spec = ProcSpec::new(PROBE_LABEL, bin);
    spec.argv = vec!["--dlsym".to_string(), "true".to_string()];
    spec.timeout = Some(PROBE_TIMEOUT);
    let out = proc.run(spec, None).await;
    if out.code == Some(0) && !out.timed_out && !out.cancelled {
        MangoHudMode::Dlsym
    } else {
        MangoHudMode::VulkanOnly
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_core::process::SpecOutput;
    use gamelib_engine::testing::ScriptedSpecRunner;

    const BIN: &str = "/usr/bin/mangohud";

    #[test]
    fn only_a_clean_exit_of_the_one_bounded_probe_allows_the_preload() {
        let exits = |code| SpecOutput {
            code,
            ..SpecOutput::default()
        };
        let timed_out = SpecOutput {
            timed_out: true,
            ..SpecOutput::default()
        };
        for (output, expected) in [
            (exits(Some(0)), MangoHudMode::Dlsym),
            (exits(Some(1)), MangoHudMode::VulkanOnly),
            (exits(None), MangoHudMode::VulkanOnly),
            (timed_out, MangoHudMode::VulkanOnly),
        ] {
            let runner = ScriptedSpecRunner::new(Vec::new()).on(BIN, &["--dlsym", "true"], output);
            let mode = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(probe_mangohud(&runner, BIN));
            assert_eq!(mode, expected);
            let [spawn] = &runner.spawns()[..] else {
                panic!("one probe expected")
            };
            assert_eq!(spawn.argv, ["--dlsym", "true"]);
            assert_eq!(spawn.timeout, Some(PROBE_TIMEOUT));
        }
    }

    #[test]
    fn the_vulkan_only_command_does_not_run_the_preloading_script() {
        assert_eq!(MangoHudMode::Dlsym.command(BIN.into()), [BIN, "--dlsym"]);
        assert_eq!(
            MangoHudMode::VulkanOnly.command(BIN.into()),
            ["/usr/bin/env", "MANGOHUD=1"]
        );
    }
}
