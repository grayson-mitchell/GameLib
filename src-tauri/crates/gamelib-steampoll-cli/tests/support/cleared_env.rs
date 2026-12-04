//! The environment the steampoll-cli tests give the CLI they spawn.
//!
//! The tests clear the child's environment, so the operator's profile never reaches the CLI
//! under test. On Windows the temp-dir lookup reads `TMP`, then `TEMP`, then `USERPROFILE`, and
//! falls back to the Windows directory. With all three cleared, the replay's tempdir went to
//! `C:\Windows`; a non-elevated user cannot write there, so it failed with Access is denied.
//! GitHub's windows-latest runner is elevated, which is why CI stayed green.
//!
//! So the Windows temp basics are passed back after the clear, and no profile variable is.
//! Quick 261204-l6u, closing the todo
//! `2026-12-04-steampoll-frozen-parity-red-on-windows-without-temp`.

use std::process::Command;

/// What crosses the clear, on Windows only. `TEMP` and `TMP` give the child its temp dir.
/// `SystemRoot` was measured as not needed by the replay; it is kept because it is the one
/// system variable many Win32 components read and an empty-environment child commonly trips
/// on, and it is not a profile variable.
pub const WINDOWS_KEPT: [&str; 3] = ["TEMP", "TMP", "SystemRoot"];

/// Clears every variable on `cmd`, then, on Windows only, passes back exactly `WINDOWS_KEPT`
/// from this process (each one this process has; absent ones are skipped). Never a profile
/// variable. On Linux and macOS it sets nothing, so the child's environment is empty.
pub fn clear(cmd: &mut Command) -> &mut Command {
    cmd.env_clear();
    if cfg!(windows) {
        for key in WINDOWS_KEPT {
            if let Some(value) = std::env::var_os(key) {
                cmd.env(key, value);
            }
        }
    }
    cmd
}
