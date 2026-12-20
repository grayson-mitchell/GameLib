---
phase: quick-261220-gst
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-legendary/src/game/install.rs
  - src-tauri/crates/gamelib-legendary/src/game/mod.rs
  - src-tauri/crates/gamelib-legendary/src/game/signature.rs
  - src-tauri/crates/gamelib-legendary/src/ctx.rs
  - src-tauri/crates/gamelib-legendary/src/testing.rs
  - src-tauri/crates/gamelib-legendary/Cargo.toml
  - src-tauri/Cargo.lock
  - src-tauri/crates/gamelib-legendary/tests/golden_flows_install.rs
  - src-tauri/crates/gamelib-legendary/tests/golden_flows_other.rs
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/flows/deltas.json
autonomous: true
requirements: [todo-2026-12-02-legendary-third-party-installer-is-downloaded-and-run-unchecked]

must_haves:
  truths:
    - "Every EA or Ubisoft install removes the launcher's installer file in <toolsPath>/redist/legendary and downloads it fresh, on every platform: an installer already on disk is never run (D-54 b)"
    - "An installer file that cannot be removed fails the install with 'Could not remove the previous installer': nothing is downloaded, run or recorded"
    - "On Windows the downloaded installer runs only when its Authenticode signature verifies (WinVerifyTrust) and its signer is on the launcher's list: EA 'Electronic Arts, Inc.', Ubisoft 'UBISOFT ENTERTAINMENT INC.', compared ASCII case-insensitively (D-54 a)"
    - "An installer that fails the check answers { status: error, error: 'Installer signature check failed (<category>)' } with category unsigned, unchecked or wrong-signer, logs one Error line, runs nothing, records nothing in third-party-installed.json and is removed"
    - "macOS and Linux installs ask for no signature check and still record the title, as before"
    - "The change is recorded as the delta legendary-third-party-installer-is-checked-before-it-runs in golden/flows/deltas.json, and the goldens themselves are not edited"
  artifacts:
    - path: "src-tauri/crates/gamelib-legendary/src/game/install.rs"
      provides: "install_launcher: remove, download, signer check on Windows, run; Launcher.signers; signer_is_allowed"
      contains: "signer_is_allowed"
    - path: "src-tauri/crates/gamelib-legendary/src/game/signature.rs"
      provides: "Windows-only authenticode_signer over WinVerifyTrust, returning the leaf signer's simple display name"
      contains: "WinVerifyTrust"
    - path: "src-tauri/crates/gamelib-legendary/src/ctx.rs"
      provides: "ThirdPartyInstaller::signer seam; LaunchInstaller answers it over signature.rs on Windows and unchecked elsewhere"
      contains: "fn signer"
    - path: "src-tauri/crates/gamelib-legendary/src/testing.rs"
      provides: "ScriptedInstaller::signed_by, failing_signature, signature_checks"
      contains: "signature_checks"
    - path: "src-tauri/crates/gamelib-legendary/tests/fixtures/golden/flows/deltas.json"
      provides: "the delta record"
      contains: "legendary-third-party-installer-is-checked-before-it-runs"
  key_links:
    - from: "src-tauri/crates/gamelib-legendary/src/game/install.rs"
      to: "src-tauri/crates/gamelib-legendary/src/ctx.rs"
      via: "install_launcher calls ctx.installer().signer(&installer) before ctx.installer().run on Platform::Windows"
      pattern: "installer\\(\\)\\.signer"
    - from: "src-tauri/crates/gamelib-legendary/src/ctx.rs"
      to: "src-tauri/crates/gamelib-legendary/src/game/signature.rs"
      via: "LaunchInstaller::signer's cfg(windows) arm runs authenticode_signer under tokio::task::spawn_blocking"
      pattern: "authenticode_signer"
    - from: "src-tauri/crates/gamelib-legendary/tests/fixtures/golden/flows/deltas.json"
      to: "src-tauri/crates/gamelib-legendary/tests/golden_flows_other.rs"
      via: "deltas_names_the_post_steps_and_the_replay_differences asserts the exact, sorted key list"
      pattern: "legendary-third-party-installer-is-checked-before-it-runs"
---

<objective>
Close todo `2026-12-02-legendary-third-party-installer-is-downloaded-and-run-unchecked` by implementing the operator's
decision 91.2 D-54 (recorded in the todo's `## Decision`): (a) on Windows, check the downloaded EA or Ubisoft installer's
Authenticode signature before it runs, requiring the signer to be Electronic Arts or Ubisoft; (b) delete any stale
installer in `<toolsPath>/redist/legendary` before downloading. Record it as a delta in `golden/flows/deltas.json`.

The problem still exists at HEAD (checked 2026-12-20): `install_launcher` in `src/game/install.rs` (lines 285-336)
downloads only when the file is absent (line 298) and on Windows runs whatever file is there (line 314), and the module
doc (line 21) lists this as a copied quirk. `ThirdPartyInstaller` (`src/ctx.rs` 116-128) has only `download` and `run`.

Purpose: a file another program left in the redist folder, or a swapped download, is never run as a launcher installer.
Output: the stale delete and the signer check in the install op, the seam method with its Windows production
implementation, scripted-seam support, golden replay deltas, new tests, and the delta record.

Signer names were read from the installers the two vendor URLs serve (HTTP range fetch of the PE security directory,
`openssl pkcs7 -print_certs`, 2026-12-20): EA's leaf certificate is `CN=Electronic Arts, Inc., O=Electronic Arts, Inc.`
(DigiCert Trusted G4 Code Signing CA); Ubisoft's is `CN=UBISOFT ENTERTAINMENT INC., O=UBISOFT ENTERTAINMENT INC.`
(Microsoft ID Verified CS EOC CA 03, a Microsoft Trusted Signing chain).

Merge risk with Phase 98 (`.claude/worktrees/phase-98`, read only): its branch changes neither `install.rs`, `ctx.rs`,
`testing.rs`, `game/mod.rs`, the two golden flow tests nor `flows/deltas.json`. It does change `src/lib.rs` (this plan
deliberately adds no module there: the new module hangs off `game/mod.rs`) and `src-tauri/Cargo.lock` (other hunks:
`gamelib-app` and the shell's dependency list); this plan's lockfile change is one line in `gamelib-legendary`'s own
dependency list, so a clean merge is expected.

Sibling 261220-gsq also edits `install.rs` (the cancel-with-delete path in `install_claimed`, not `install_launcher`); the
batch's file-overlap partitioning sequences the two, and the edits do not touch the same function.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@CLAUDE.md
@.planning/todos/pending/2026-12-02-legendary-third-party-installer-is-downloaded-and-run-unchecked.md
@src-tauri/crates/gamelib-legendary/src/game/install.rs
@src-tauri/crates/gamelib-legendary/src/ctx.rs

Read only the named ranges of these (they are large):
- `src-tauri/crates/gamelib-legendary/src/testing.rs` 742-839 (`ScriptedInstaller`).
- `src-tauri/crates/gamelib-legendary/tests/golden_flows_install.rs` 1-20 (module doc), 240-330 (`rig`), 540-620
  (`FAILING_INSTALLERS`, `with_installer_exit_deltas`, `replay_case` head), 670-760 (installer facet comparison),
  1335-1360 (`deltas_names_the_post_steps_the_error_text_and_the_bus`), 1600-1710 (the two production-installer tests),
  1767-1790 (`an_installer_with_no_exit_code_records_nothing_and_exit_0_records`).
- `src-tauri/crates/gamelib-legendary/tests/golden_flows_other.rs` 2227-2265 (the exact delta key list).
- `src-tauri/crates/gamelib-legendary/tests/fixtures/golden/flows/deltas.json` key
  `legendary-third-party-install-reads-the-exit-code` (line 19) as the prose model for the new entry.
- `src-tauri/crates/gamelib-legendary/src/library.rs` 314-317 (how the crate records "no Registrant, on purpose").
- windows-sys 0.61.2 source (already in `~/.cargo/registry/src/*/windows-sys-0.61.2/`):
  `src/Windows/Win32/Security/WinTrust/mod.rs` for the exact struct and constant names.

The 12 EA/Ubisoft install goldens in `tests/fixtures/golden/flows/` (`flows--install--ea-*`,
`flows--install--ubisoft-*`): 9 seed the installer stand-in through `input.setupFiles` and record no `requests` key (no
download); the two `*-installer-download-failing-is-an-error` cases record `requests: [{method: "head", url}]` and the
result error `Error: Failed to get headers`; `third-party-app-that-is-neither-ea-nor-ubisoft` downloads nothing.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: Tracer: remove-then-download and the signer gate in install_launcher, end to end over the scripted seam</name>
  <files>src-tauri/crates/gamelib-legendary/src/ctx.rs, src-tauri/crates/gamelib-legendary/src/game/install.rs, src-tauri/crates/gamelib-legendary/src/testing.rs, src-tauri/crates/gamelib-legendary/tests/golden_flows_install.rs</files>
  <behavior>
    - Unit (install.rs `mod tests`): `signer_is_allowed(EA.signers, "Electronic Arts, Inc.")` is true and so is
      `"ELECTRONIC ARTS, INC."`; `"Electronic Arts"`, `"Electronic Arts, Inc. Ltd"`, `""` and
      `"UBISOFT ENTERTAINMENT INC."` are false for EA; `"UBISOFT ENTERTAINMENT INC."` and
      `"Ubisoft Entertainment Inc."` are true for UBISOFT.
    - Golden replay: all flows goldens still replay. The 9 EA/Ubisoft cases that seed the installer now also expect one
      download of their launcher URL (a replay delta; goldens unedited); the two download-failure cases still fail the
      download as recorded; every Windows case that runs the installer asked for exactly one signer check first, and
      the mac cases asked for none.
    - `a_stale_installer_is_removed_and_downloaded_again`: the EA Windows runs-the-installer case with the seeded file
      holding different bytes ends `done`, with one download of the EA URL, the file holding the scripted stand-in
      bytes, one signer check on that path, then the one run.
    - `an_installer_with_another_signer_runs_nothing_and_records_nothing`: seam `signed_by("Somebody Else Ltd")` on the
      EA Windows case answers `{ status: error, error: "Installer signature check failed (wrong-signer)" }`, no run,
      `third-party-installed.json` absent, the installer file gone, one Error log line
      `Failed to install <APP>: Installer signature check failed (wrong-signer)`.
    - Same for `failing_signature("unsigned")` and `failing_signature("unchecked")`, with that category in the text.
    - `an_installer_that_cannot_be_removed_fails_the_install`: the installer path is a non-empty directory; the answer
      is `{ status: error, error: "Could not remove the previous installer" }`, no download, no signer check, no run,
      nothing recorded.
    - `#[cfg(not(windows))]` `the_production_signer_check_is_unchecked_off_windows`: `LaunchInstaller::signer` on any
      path answers `Err("unchecked")`.
  </behavior>
  <action>
Write the tests above first and see them fail, then implement.

ctx.rs (D-54 a, the seam): add a third method to `ThirdPartyInstaller`,
`fn signer<'a>(&'a self, program: &'a Path) -> SeamFuture<'a, Result<String, String>>`, documented as: the Authenticode
signer of `program` once Windows has verified its signature and chain, as the leaf certificate's simple display name;
`Err` is a fixed category, `unsigned` (no signature, a broken one, or a chain Windows does not trust) or `unchecked`
(the check could not run, which is every host but Windows). Update the trait's doc comment to say installing needs
fetching, checking and running the installer. In `impl ThirdPartyInstaller for LaunchInstaller`, add `signer` answering
`Err("unchecked".to_string())` on every host for this task; Task 2 gives it its `cfg(windows)` arm. Failing closed means
no installer ever runs unverified between the two tasks.

install.rs:
- Give `Launcher` a field `signers: &'static [&'static str]`, documented as the Authenticode signer names its
  installer may carry (the leaf certificate's simple display name, compared ASCII case-insensitively; read from the
  installers the vendor URLs served on 2026-12-20; per D-54 a). EA: `["Electronic Arts, Inc."]`. UBISOFT:
  `["UBISOFT ENTERTAINMENT INC."]`.
- Add a private `fn signer_is_allowed(signers: &[&str], name: &str) -> bool` that is true when any entry equals `name`
  under `eq_ignore_ascii_case`. Exact, not a prefix (see Decision for user).
- In `install_launcher`, after the redist folder exists and before the download (D-54 b): remove the launcher's
  installer file with `std::fs::remove_file`. `NotFound` is fine. Any other error logs one Error line
  `Failed to install <app>: Could not remove the previous installer` and returns
  `Ok(Status::error(Some("Could not remove the previous installer".to_string())))`. Then download every time: drop the
  existence guard that wraps the download today, and keep the download-failure branch exactly as it is.
- In the `Platform::Windows` branch, before `ctx.installer().run(...)` (D-54 a): ask `ctx.installer().signer(&installer)`.
  `Ok(name)` with `signer_is_allowed(launcher.signers, &name)` goes on to the run. Otherwise the category is
  `wrong-signer` for an `Ok` name not on the list, or the seam's `Err` text. Remove the installer file (best effort:
  ignore a failure), build the error `Installer signature check failed (<category>)`, log it as one Error line
  `Failed to install <app>: <error>` (the same shape as the exit-code branch), and return `Ok(Status::error(Some(error)))`.
  Never put the signer name, a path or an OS text in the status or the log; the crate's failures are fixed categories.
- macOS and Linux keep running no installer and recording the title. They ask for no signer check.

testing.rs `ScriptedInstaller`: add `signer_answer: Result<String, String>` defaulting to `Err("unscripted")` (an
unscripted check fails loud, as an unscripted run does), builders `signed_by(name)` and `failing_signature(category)`,
a recorded `signature_checks: Mutex<Vec<PathBuf>>` with accessor `signature_checks()`, and implement `signer` to record
the path and answer `signer_answer`. Its `download` already overwrites the destination with the stand-in text.

golden_flows_install.rs:
- In `rig`, script the signer per case: a case id containing `ubisoft` gets `signed_by("UBISOFT ENTERTAINMENT INC.")`,
  every other case `signed_by("Electronic Arts, Inc.")`.
- In `rig`, stop keying the failing download on `top["requests"].is_array()`. The replay delta below adds `requests` to
  cases whose download succeeds, and that key would then fail them. Key it on the recorded download failure instead:
  the case's `calls[0].result.error` is `Error: Failed to get headers`, or the recorded request's `method` is `head`.
- Add `with_stale_installer_deltas(id, top)`: for an EA/Ubisoft install case whose `input.setupFiles` holds
  `<TOOLS>/redist/legendary/EAappInstaller.exe` or `.../UbisoftConnectInstaller.exe`, set `top["requests"]` to one entry
  `{ "url": <that launcher's URL> }`. The comparison reads only `requests[].url`, and the URLs are the two in
  `install.rs`. Chain it into `replay_case` with the other `with_*_deltas`, and comment it with the delta key
  `legendary-third-party-installer-is-checked-before-it-runs`.
- In `replay_case`, after the installer-runs check, check that `rig.installer.signature_checks().len()` equals the
  number of `spawnCalls` (each Windows run was checked first; a mac case checked nothing).
- Add the new tests from `<behavior>` beside the existing production-installer tests. Build each from the golden named
  there via `golden_of` and `rig`, and drive it with `parse_label` and `run_call` as
  `an_installer_with_no_exit_code_records_nothing_and_exit_0_records` does. Read the file with `ctx_file`. For the
  stale test, change the case's `input.setupFiles` text before `rig` writes it. For the non-removable test, after `rig`
  has seeded the case, replace the seeded installer file with a directory of the same name that holds one file.
- `the_production_installer_downloads_through_the_engine_fetch_and_records_the_title` (Mac, no seeded file) must stay
  green unchanged.
  </action>
  <verify>
    <automated>cd /Users/graysonmitchell/Projects/GameLib/src-tauri && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test -p gamelib-legendary --lib game::install 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -20 && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test -p gamelib-legendary --test golden_flows_install 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -40 && test "$(grep -c 'installer.exists()' crates/gamelib-legendary/src/game/install.rs)" = 0  # [HEAD=1 EXPECT=0]; prettier omitted: every path written is .rs, which prettier has no parser for (--file-info: inferredParser null)</automated>
  </verify>
  <done>Both test runs end `test result: ok` with the new tests listed. The install op removes and re-downloads the
installer on every platform. On Windows it runs the installer only after an allowed signer, and every refusal answers
the fixed `Installer signature check failed (<category>)` error with nothing run or recorded. The production seam
answers `unchecked` on every host. Commit: `fix(quick-261220-gst): remove and re-download the EA/Ubisoft installer and
check its signer before it runs`.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: The Windows production signer check over WinVerifyTrust</name>
  <files>src-tauri/crates/gamelib-legendary/src/game/signature.rs, src-tauri/crates/gamelib-legendary/src/game/mod.rs, src-tauri/crates/gamelib-legendary/src/ctx.rs, src-tauri/crates/gamelib-legendary/Cargo.toml, src-tauri/Cargo.lock, src-tauri/crates/gamelib-legendary/tests/golden_flows_install.rs</files>
  <behavior>
    - `#[cfg(windows)]` `the_production_signer_check_refuses_an_unsigned_file`: a file holding `MZ not a signed
      program` written under the rig root as `unsigned-installer.exe` answers `Err("unsigned")` from
      `LaunchInstaller::signer`. This one runs on the Windows leg of `rust-test.yml`, which runs `cargo test -p
      gamelib-legendary`.
    - `#[cfg(windows)]` `#[ignore = "Windows host only: run with --ignored in Phase 99"]`
      `the_production_signer_check_reads_a_signed_program`: when `C:\Program Files\PowerShell\7\pwsh.exe` exists, its
      signer is `Ok("Microsoft Corporation")`. It is ignored because nobody can confirm from this macOS host that the
      CI image's copy is embedded-signed.
  </behavior>
  <action>
Cargo.toml (D-54 a): add a `[target.'cfg(windows)'.dependencies]` section with `windows-sys = { version = "0.61",
features = ["Win32_Foundation", "Win32_Security", "Win32_Security_Cryptography", "Win32_Security_Cryptography_Catalog",
"Win32_Security_Cryptography_Sip", "Win32_Security_WinTrust"] }`. Comment it in the crate's style: windows-sys 0.61.2 is
already locked (gamelib-proc, gamelib-steampoll, gamelib-depot), so no new crate enters the tree. The Catalog and Sip
features are needed because windows-sys 0.61.2 gates `CRYPT_PROVIDER_DATA`, `WTHelperProvDataFromStateData` and
`WTHelperGetProvSignerFromChain` on both. Let cargo update `src-tauri/Cargo.lock` (one added line in `gamelib-legendary`'s
dependency list). Run with `--offline` so nothing new is resolved.

game/mod.rs: declare `#[cfg(windows)] pub(crate) mod signature;`. Do not touch `src/lib.rs`, which Phase 98 edits.

game/signature.rs (new, Windows only): a module doc saying what it checks and why (D-54 a, the todo), and
`pub(crate) fn authenticode_signer(path: &Path) -> Result<String, &'static str>`. It follows Microsoft's "Verifying the
Signature of a PE File" sample:
- Make a NUL-terminated UTF-16 path (`OsStrExt::encode_wide`).
- Fill `WINTRUST_FILE_INFO` (`cbStruct`, `pcwszFilePath`, null `hFile` and `pgKnownSubject`) and `WINTRUST_DATA`
  (zeroed, `cbStruct`, `dwUIChoice = WTD_UI_NONE`, `fdwRevocationChecks = WTD_REVOKE_NONE`,
  `dwUnionChoice = WTD_CHOICE_FILE`, the file info in the union, `dwStateAction = WTD_STATEACTION_VERIFY`,
  `dwProvFlags = WTD_SAFER_FLAG`).
- Call `WinVerifyTrust` with no window (`INVALID_HANDLE_VALUE` as the HWND, the documented "no interactive user") and
  a local mutable copy of `WINTRUST_ACTION_GENERIC_VERIFY_V2`. Any non-zero result is `Err("unsigned")`.
- On 0, read the signer: `WTHelperProvDataFromStateData(data.hWVTStateData)`, then
  `WTHelperGetProvSignerFromChain(prov, 0, 0, 0)`, then the first `CRYPT_PROVIDER_CERT` of `pasCertChain` (require
  `csCertChain >= 1`), then its `pCert`. Call `CertGetNameStringW(cert, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, null, ...)`
  twice, once for the length and once into a buffer, and decode it without the trailing NUL. A null pointer at any step,
  a length of 1 or less, or invalid UTF-16 is `Err("unchecked")`.
- Always close the state afterwards, success or not, and only after the name is read: set `dwStateAction` to
  `WTD_STATEACTION_CLOSE` and call `WinVerifyTrust` again. A small drop guard is fine.
- Give every `unsafe` block a `// SAFETY:` line.

Revocation is not checked (`WTD_REVOKE_NONE`, as Microsoft's sample does). Chain building may still fetch a missing
root over Windows' own bounded URL retrieval; Ubisoft's Microsoft Trusted Signing root can need that on a fresh machine,
so do NOT set `WTD_CACHE_ONLY_URL_RETRIEVAL`.

ctx.rs `LaunchInstaller::signer`: on `cfg(windows)`, run `crate::game::signature::authenticode_signer` on an owned
`PathBuf` under `tokio::task::spawn_blocking` (it hashes the whole file, and Ubisoft's is about 263 MB) and await it. A
`JoinError` is `Err("unchecked")`, and a `&'static str` category becomes `String`. Comment the absent `Registrant` the
way `library.rs` 314-317 does: this is bounded work that the op awaits, with no child process (Rust shutdown contract,
rule 2). On `cfg(not(windows))`, keep `Err("unchecked")`.

golden_flows_install.rs: add the two `#[cfg(windows)]` tests from `<behavior>` next to
`the_production_signer_check_is_unchecked_off_windows`.

The Windows-target clippy in `<verify>` is scoped to `--lib` and the two test targets this plan edits, not
`--all-targets`. At HEAD (measured 2026-12-20), `--all-targets --target x86_64-pc-windows-gnu` already fails on
`tests/third_party.rs`: `names_in_config_dir` is never used, because its only callers are unix-only tests. That defect
is out of scope here. Do not fix it; note it in the SUMMARY.

This macOS host cannot run the Windows arm. It is proved by cross-target clippy here and by the unsigned-file test on
the Windows CI leg. The live check (a real EA and Ubisoft install on Windows, and the ignored test with `--ignored`)
stays with Phase 99, as D-54 scheduled. Write that into the SUMMARY's hand-off section.
  </action>
  <verify>
    <automated>cd /Users/graysonmitchell/Projects/GameLib/src-tauri && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo clippy --offline -p gamelib-legendary --lib --test golden_flows_install --test golden_flows_other --target x86_64-pc-windows-gnu -- -D warnings 2>&1 | grep -E "^(error|warning)|Finished" | tail -30 && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo clippy --offline -p gamelib-legendary --all-targets -- -D warnings 2>&1 | grep -E "^(error|warning)|Finished" | tail -20 && cargo fmt -p gamelib-legendary --check && grep -q "WTD_STATEACTION_CLOSE" crates/gamelib-legendary/src/game/signature.rs && test "$(grep -c 'Win32_Security_WinTrust' crates/gamelib-legendary/Cargo.toml)" = 1  # [HEAD=0 EXPECT=1]; signature.rs absent at HEAD; prettier omitted: .rs/.toml/.lock have no prettier parser (--file-info: inferredParser null)</automated>
  </verify>
  <done>Windows-target clippy and host clippy both finish with no warning. `cargo fmt --check` is clean. `signature.rs`
verifies through WinVerifyTrust and always closes the state. `LaunchInstaller::signer` answers the signer name on Windows
and `unchecked` elsewhere. `Cargo.lock` gains only the `windows-sys` edge for `gamelib-legendary`. Commit:
`feat(quick-261220-gst): verify the EA/Ubisoft installer's Authenticode signer on Windows`.</done>
</task>

<task type="auto">
  <name>Task 3: Record the delta and retire the copied-quirk notes</name>
  <files>src-tauri/crates/gamelib-legendary/tests/fixtures/golden/flows/deltas.json, src-tauri/crates/gamelib-legendary/tests/golden_flows_other.rs, src-tauri/crates/gamelib-legendary/tests/golden_flows_install.rs, src-tauri/crates/gamelib-legendary/src/game/install.rs</files>
  <action>
deltas.json (D-54: the delta record the todo's Decision asks for): add the key
`legendary-third-party-installer-is-checked-before-it-runs` directly after `legendary-third-party-install-reads-the-exit-code`.
The file's keys are in sorted order, and `golden_flows_other.rs` asserts that order. Its prose, in the style of the
neighbouring entry, says:
- what the TS did: it downloaded the installer only when absent, and on Windows ran whatever file was in
  `<toolsPath>/redist/legendary`, with no signature or hash check;
- what the Rust `install_launcher` does now: it removes the launcher's installer and downloads it every time, on every
  platform, and a file that cannot be removed answers `Could not remove the previous installer`; on Windows, before
  the run, it checks the Authenticode signature (WinVerifyTrust, revocation not checked) and requires the leaf
  signer's name to be on the launcher's list (`Electronic Arts, Inc.`; `UBISOFT ENTERTAINMENT INC.`; ASCII
  case-insensitive); a refusal answers `Installer signature check failed (unsigned|unchecked|wrong-signer)` with one
  Error line, no run, nothing recorded, and the file removed;
- the replay: the 9 goldens that seed the installer replay with one download of their launcher URL added, and the
  goldens are not edited; macOS and Linux run no installer at install time and ask for no check;
- the todo name `legendary-third-party-installer-is-downloaded-and-run-unchecked`, `D-54 (91.2)` and `quick 261220-gst`.

In the same file, change the last sentence of `legendary-third-party-install-reads-the-exit-code`, the one that hands
the Authenticode check and the stale delete to a later phase, so it names the new delta key instead.

golden_flows_other.rs: add the new key to the expected key list in
`deltas_names_the_post_steps_and_the_replay_differences`, at the same sorted position.

golden_flows_install.rs: add the new key to the key list in `deltas_names_the_post_steps_the_error_text_and_the_bus`,
and add a bullet for it to the module doc's list of deltas (lines 13-22).

install.rs module doc: rewrite lines 14-18 so they say the installer is removed and downloaded fresh every time, and on
Windows checked for an allowed Authenticode signer before it runs. Delete the "Quirks copied as the TypeScript has
them" heading and its one bullet (lines 20-21), since that list is now empty. Add the new delta to the "Fixed under
D-15" paragraph with its key in backticks, as the paragraph names the others.

deltas.json is prettier-ignored (`--file-info`: ignored true), so match the file's existing one-line-per-key JSON form by
hand. After the edit, `python3 -I -m json.tool` must parse it.
  </action>
  <verify>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && python3 -I -c "import json,sys; d=json.load(open('src-tauri/crates/gamelib-legendary/tests/fixtures/golden/flows/deltas.json')); k=list(d); sys.exit(0 if 'legendary-third-party-installer-is-checked-before-it-runs' in d and k==sorted(k) and 'stale-installer delete are Phase 99' not in d['legendary-third-party-install-reads-the-exit-code'] else 1)" && test "$(grep -c 'run unchecked' src-tauri/crates/gamelib-legendary/src/game/install.rs)" = 0 && cd src-tauri && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test -p gamelib-legendary 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -60  # key present [HEAD=absent EXPECT=present]; 'run unchecked' in install.rs [HEAD=1 EXPECT=0]; prettier omitted: deltas.json is prettier-ignored and the .rs files have no parser</automated>
  </verify>
  <done>`deltas.json` parses, holds the new key in sorted position, and the exit-code entry no longer defers the check.
Both delta-key tests pass. The install.rs module doc describes the new behaviour and lists no copied quirk. The whole
`gamelib-legendary` test run ends with every `test result: ok`. Commit: `docs(quick-261220-gst): record the
third-party installer check as a flows delta`.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| vendor CDN to `<toolsPath>/redist/legendary` | an executable fetched over HTTPS from a moving URL with no published hash |
| redist folder to a process GameLib starts on Windows | any program with write access to the tools folder could place or swap the file |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-gst-01 | Tampering | `install_launcher`: a stale or planted installer in the redist folder | medium | mitigate | the launcher's file is removed before every download (D-54 b); a removal failure fails the install with nothing run |
| T-gst-02 | Spoofing | the Windows installer run: a swapped or MITM'd download | medium | mitigate | WinVerifyTrust plus a leaf-signer allowlist per launcher before `run` (D-54 a); any refusal removes the file, runs nothing and records nothing |
| T-gst-03 | Elevation of Privilege | the window between the signer check and the spawn | low | accept | the check and the run are consecutive awaits in one op on a file GameLib just wrote; a local attacker able to race that write already has the user's privileges |
| T-gst-04 | Tampering | macOS/Linux: the launch setup step later runs the installer in the Wine prefix, unchecked | low | accept | Authenticode is a Windows API; the file is always fresh from the vendor's HTTPS URL (T-gst-01) and runs inside the game's prefix; recorded under Decision for user |
| T-gst-05 | Repudiation/Info | log and status text | low | mitigate | only fixed categories reach the status and the log; no signer name, path or OS text |
| T-gst-SC | Tampering | package installs | high | mitigate | none here: windows-sys 0.61.2 is already locked; `--offline` builds prove no new crate is resolved |
</threat_model>

<verification>
- Task 1, 2 and 3 verify blocks all pass.
- `git diff <commit before Task 1>..HEAD -- src-tauri/Cargo.lock` shows only `gamelib-legendary`'s dependency list
  gaining `windows-sys 0.61.2` (one added line).
- Stage only the files in `files_modified`. Never `git add -A`. The unrelated `92.3-HUMAN-UAT.md`, `.planning/debug/*`,
  `.planning/quick-batches/*` and the `.dmg` stay unstaged.
- Run `graphify update .` after the code commits.
</verification>

<success_criteria>
An EA or Ubisoft install never runs an installer it did not just download. On Windows it runs only an installer whose
Authenticode signature verifies and whose signer is Electronic Arts, Inc. or UBISOFT ENTERTAINMENT INC. Every refusal
is a fixed, visible error with nothing run or recorded. The behaviour is recorded as a flows delta. The goldens replay
through deltas and are not edited.
</success_criteria>

## Decision for user

The todo and D-54 settle what to do. Four details they leave open were decided conservatively here:

1. **Exact signer names, not a prefix.** The allowlist holds the two names the served installers carry today. If a
   vendor re-signs under another legal entity (for example a Ubisoft regional company), Windows installs of that
   launcher fail with `Installer signature check failed (wrong-signer)` until the list is updated. The alternative is a
   word-boundary prefix match on "Electronic Arts" / "Ubisoft".
2. **Windows only for (a).** On macOS and Linux, the launch setup step runs the installer in the Wine prefix with no
   signature check. (b) applies on every platform, so that file is always a fresh vendor download.
3. **Revocation is not checked** (`WTD_REVOKE_NONE`, as Microsoft's sample does), so an unreachable CRL server cannot
   fail an install.
4. **Built on macOS, ahead of D-54's Phase 99 schedule.** The Windows code is proved by cross-target clippy and by a
   Windows-CI negative test. The live positive check stays with Phase 99. The other option is to leave this whole item
   to Phase 99.

<output>
Create `.planning/quick/261220-gst-the-ea-and-ubisoft-installers-are-downloaded-from-a-fixed-ur/261220-gst-SUMMARY.md`
when done. Include a "Phase 99 hand-off" line: run the ignored test with `--ignored` and do one live EA and one live
Ubisoft install on a Windows host.
</output>
