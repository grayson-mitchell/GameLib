---
phase: quick-261225-ras
plan: 01
type: execute
wave: 1
depends_on: []
autonomous: true
requirements: [QUICK-261225-ras]
files_modified:
  - src-tauri/crates/gamelib-store/src/atomic.rs
  - src-tauri/crates/gamelib-gog/src/auth/login.rs
  - src-tauri/crates/gamelib-gog/src/bin/gogdl_stub.rs
  - src-tauri/crates/gamelib-gog/tests/login_stub.rs
  - .planning/todos/pending/2026-12-25-first-gog-sign-in-fails-because-gog-store-is-missing.md

estimate:
  # T1 tracer 32k (one visibility change, one call, one stub key, two tests, one assertion) + T2 8k (read-only check, todo).
  tokens: 40000
  raw_tokens: 40000
  tasks: 2
  confidence: low

must_haves:
  truths:
    - "A first GOG sign-in on a profile without gog_store completes: status done, auth.json written, user signed in"
    - "On macOS and Linux the folder made for that sign-in has mode 0700"
    - "If the folder cannot be made, the sign-in answers status error, gogdl is not started, and one fixed log line says so without a path, code or token"
    - "An empty or non-string code is still refused before anything is created on disk"
    - "The answer for the first Epic and Amazon sign-in is recorded with what was measured and what was not"
  artifacts:
    - path: src-tauri/crates/gamelib-gog/src/auth/login.rs
      provides: "Creates store_dir privately before the gogdl run"
      contains: "create_dir_private"
    - path: src-tauri/crates/gamelib-store/src/atomic.rs
      provides: "The one private-folder helper, now callable from other crates"
      contains: "pub fn create_dir_private"
    - path: src-tauri/crates/gamelib-gog/src/bin/gogdl_stub.rs
      provides: "Opt-in per case: writes the auth file as the real gogdl does"
      contains: "authFile"
    - path: src-tauri/crates/gamelib-gog/tests/login_stub.rs
      provides: "First sign-in without gog_store, and a folder that cannot be made"
  key_links:
    - from: src-tauri/crates/gamelib-gog/src/auth/login.rs
      to: gamelib_store::atomic::create_dir_private
      via: "called on ctx.paths.store_dir after the code check and before run_gogdl"
      pattern: "create_dir_private\\(&ctx\\.paths\\.store_dir\\)"
    - from: src-tauri/crates/gamelib-gog/tests/login_stub.rs
      to: src-tauri/crates/gamelib-gog/src/bin/gogdl_stub.rs
      via: "authFile in the case's meta.json, written to the --auth-config-path argument"
      pattern: "authFile"
---

<objective>
Make the first GOG sign-in work on a new profile. gogdl writes `<user data>/gog_store/auth.json` with a plain open and does not
create the folder; nothing in GameLib creates it before the sign-in either, so gogdl exits 1 with no output.

Purpose: this is a release blocker for 0.16.0. Every new user on every system is expected to hit it.
Output: the folder is created privately before gogdl runs, a test that fails without the fix, a recorded answer for Epic and
Amazon, and an updated todo that stays open for the live check.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@CLAUDE.md
@.planning/todos/pending/2026-12-25-first-gog-sign-in-fails-because-gog-store-is-missing.md
@src-tauri/crates/gamelib-gog/src/auth/login.rs
@src-tauri/crates/gamelib-gog/src/bin/gogdl_stub.rs
@src-tauri/crates/gamelib-gog/tests/login_stub.rs

## Facts found while planning

- The runner always passes `--auth-config-path <ctx.paths.auth_json>` as the first two arguments (`call_args` in
  `gamelib-gog/src/runner.rs`). `auth_json` is `store_dir/auth.json`.
- `create_dir_private` (`gamelib-store/src/atomic.rs`, about line 61) already does what is wanted: missing ancestors too, new
  folders 0700 on unix, an existing folder left alone. Its behaviour is tested there. gamelib-gog already depends on gamelib-store.
- `gog_store/config` is not a token-bearing row in `storeTable.json`, so opening it does not tighten the folder's mode. A 0700
  assertion after a login therefore really tests how the folder was created.
- `common::scripted_case` writes `chunks.json` and a `meta.json` holding only `exit`. The nile stub's `installed` key
  (`gamelib-nile/src/bin/nile_stub.rs`) is the existing pattern for a stub that writes a file when its case asks for it.
- Baseline today, all green: `cargo test -p gamelib-gog` (76 s), clippy with `-D warnings` on both crates (15 s), `cargo fmt`,
  the shell's four `auth_gog` tests (65 s), 12/12 planning gates. This machine's umask is 002.

## Epic and Amazon, measured while planning (Linux x64, bundled binaries, throwaway fake profile)

GameLib only hands both programs a folder in the environment and creates nothing: `LEGENDARY_CONFIG_PATH`
(`gamelib-legendary/src/runner.rs` `call_args`; under snap not even that) and `NILE_CONFIG_PATH` (`gamelib-nile/src/runner.rs`
`call_args`). With both folders missing, these two offline runs exited normally and made them, parents included:

- `legendary status --offline --json` made `legendaryConfig/legendary` (with `config.ini`, `manifests`, `metadata`, `tmp`)
- `nile auth --login --non-interactive` (the first run of an Amazon sign-in) made `nile_config/nile`

The folders had mode 0775 and the files 0664, which is umask 002: these programs do not set private modes themselves.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: Create gog_store privately before gogdl runs a sign-in</name>
  <files>src-tauri/crates/gamelib-gog/src/bin/gogdl_stub.rs, src-tauri/crates/gamelib-gog/tests/login_stub.rs, src-tauri/crates/gamelib-store/src/atomic.rs, src-tauri/crates/gamelib-gog/src/auth/login.rs</files>
  <behavior>
    - First sign-in: a fresh profile with no `gog_store`, and a stub case with `authFile`. The answer's status is `done`, the stub ran once, `auth_json` exists with the text the case asked for, `is_logged_in` is true, and on unix the folder's mode (`& 0o777`) is 0700.
    - Folder that cannot be made: the user-data folder is a regular file. The answer is exactly `{"status": "error"}`, no stub run, no frame, not signed in, and the recorded log is exactly two lines: `INFO [Gog] Logging using GOG credentials` and `ERROR [Gog] GOG login: the sign-in folder could not be created`. No line holds the code or the profile's root path.
    - Refused code (existing test `an_empty_or_non_string_code_answers_error_with_no_runner_call`): additionally, `store_dir` does not exist after the call.
  </behavior>
  <action>
Work in this order. The failing run comes before the fix.

1. Stub. In `gogdl_stub.rs` add an optional `authFile` key to `meta.json`, read in `main` after the spawn and record files are written and before the replay (the real gogdl writes the file before it prints). When the key is present, take the value after `--auth-config-path` from the arguments and write the JSON value's text there with a plain `std::fs::write`, creating no folder. When that write fails, print one line on stderr and exit 1 with nothing on stdout, as the real gogdl does. Do not use the stub's `fail` helper for that: it exits 70 and leaves a failure file. A case that has the key but was given no `--auth-config-path` is a broken test and may use `fail`. Describe the key in the file's header beside `hold`. Cases without the key must behave exactly as before.

2. Tests. In `login_stub.rs` add a small local helper that builds on `scripted_case` and rewrites the case's `meta.json` with `authFile` and exit code 0 (keep it out of `common/mod.rs`; only this file needs it). Add the two new tests from the behaviour list. The first one must assert before the login that `store_dir` does not exist, and must not call `set_config` or anything else that opens a store for writing first: that is how the existing happy-path test hides the fault. For the second, write a regular file into the fake profile and replace `rig.ctx.paths` with `GogPaths::derive` using that file as the user-data folder (the engine keeps the real root, so the stub binary still resolves); this works on every system, unlike a permission bit. Use a planted code and check it is in no log line and not in the answer. Add the new assertion to the refused-code test directly after its dispatch call. Put the mode check behind `#[cfg(unix)]`.

3. Run the file's tests now, without the fix. Both new tests must fail: the first with status `error` after one stub run (the live fault: exit 1, stdout length 0), the second because the stub was started. Copy the two failure messages into the SUMMARY. If either passes, the test does not see the fault; correct the test before going on.

4. Fix. In `atomic.rs` make `create_dir_private` `pub` and extend its doc comment by one sentence: an existing folder is left as it is, mode included. Do not change its body. In `login.rs`, after the "Logging using GOG credentials" line and before the command is built, call it on `ctx.paths.store_dir`. On an error, log one line at Error level with prefix Gog, text `GOG login: the sign-in folder could not be created`, and return `LoginOutcome::error()`. Do not add the io error, its kind or the path to that line. Do not put the call in `run_gogdl`: every other gogdl run needs a signed-in profile, where the folder exists.

5. Module docs in `login.rs`: add the folder to the described order, and add to "Where Rust is stricter than the TS" that a sign-in folder that cannot be made is a logged `{status: "error"}` with no run. Say why in one sentence: gogdl does not create it.

6. Check that the mode assertion works: replace the call in `login.rs` temporarily with `std::fs::create_dir_all`, see the first new test fail on the mode, and put the call back. Record the result in the SUMMARY.

Commit only the four files, named explicitly in `git add`. Check `git diff --cached --name-only` before committing: the working tree has unrelated changes (`.planning/STATE.md`, `.planning/spikes/**`, `src-tauri/binaries/`, `src/backend/`) that must not be in it.
  </action>
  <verify>
    <automated>cd /home/graysonmitchell/GameLib/src-tauri && set -o pipefail && cargo test -p gamelib-gog --locked --test login_stub 2>&1 | grep -E '^test |^test result|panicked|^error'</automated>
    <automated>cd /home/graysonmitchell/GameLib/src-tauri && set -o pipefail && cargo test -p gamelib-store -p gamelib-gog --locked --no-fail-fast 2>&1 | grep -E '^test result: F|FAILED|panicked|^error|^test result: ok' | sort | uniq -c | sort -rn | head -40</automated>
    <automated>cd /home/graysonmitchell/GameLib/src-tauri && set -o pipefail && cargo test -p gamelib-shell --locked auth_gog 2>&1 | grep -E '^test |FAILED|panicked|^error'</automated>
    <automated>cd /home/graysonmitchell/GameLib/src-tauri && set -o pipefail && cargo fmt -p gamelib-gog -p gamelib-store -- --check 2>&1 | tail -20 && cargo clippy -p gamelib-gog -p gamelib-store --all-targets --locked -- -D warnings 2>&1 | tail -20</automated>
    No prettier check: prettier has no parser for the `.rs` files this task writes (`--file-info` reports `inferredParser: null`), so `cargo fmt` is their formatter check.
  </verify>
  <done>Both new tests were seen failing before the fix and pass after it; the whole gamelib-gog and gamelib-store suites, the shell's GOG sign-in tests, fmt and clippy are clean; one commit holds exactly the four files.</done>
</task>

<task type="auto">
  <name>Task 2: Record the Epic and Amazon answer and update the todo</name>
  <files>.planning/todos/pending/2026-12-25-first-gog-sign-in-fails-because-gog-store-is-missing.md</files>
  <action>
Confirm the "Epic and Amazon" section above by reading `login()` and `call_args` for both stores (`gamelib-legendary/src/auth/login.rs` and `runner.rs`, `gamelib-nile/src/auth/login.rs` and `runner.rs`). The question is only this: does either sign-in depend on a folder that neither GameLib nor the program creates? For Amazon also check that `register` runs only after the `auth --login` run that makes the folder.

If you repeat the measurement, use the bundled binaries in `public/bin/x64/linux` with a new `mktemp -d` folder in the scratchpad, start them with `env -i`, point all eight home and config variables (`FAKE_HOME_ENV_KEYS` in `meta/testUtils/fakeHomeProfile.ts`) and the program's own config variable into it, send nile's output to /dev/null (it holds sign-in material), run only the two offline commands listed above, and delete the folder afterwards. Never run them against the real `~/.config/GameLib`.

Expected result: no gap, no code change. If a real gap does show up, stop and report it with the evidence; do not add code for it under this plan.

Then edit the todo. Add a section "Fixed in code (quick 261225-ras)" that says, in a few short sentences:
- what changed: GameLib creates `gog_store` with mode 0700 before gogdl signs in; if it cannot, the sign-in fails with a fixed log line and gogdl is not started; the test covers a profile without the folder with a stub that writes the auth file like the real gogdl, and failed before the fix;
- the answer for Epic and Amazon: GameLib creates nothing for them either, but legendary and nile make their own folders. Say how this is known: offline runs of the bundled Linux x64 binaries on an empty fake profile, plus first sign-ins on a new profile that worked live on Linux. Say what is not measured: the macOS and Windows binaries, and legendary was measured with `status`, not with `auth --code`;
- what is still to check live, on the third draft. Linux: a first GOG sign-in with `~/.config/GameLib/gog_store` moved away, never deleted because it holds the sign-in; it must complete, and the new folder must be `drwx------` and hold `auth.json`. macOS and Windows: a first GOG sign-in on an empty profile.

In the frontmatter change `ready: code` to `ready: live-gate`, because only the live check is left. Leave `severity` and `platform` as they are, keep all keys bare and in the same order, and add `src-tauri/crates/gamelib-store/src/atomic.rs` to `files`. The todo stays in `pending/`. Keep the existing Problem and Solution text.

In the SUMMARY also note, as an observation outside this task, that legendary and nile create their own folders and files with the umask's modes (0775 and 0664 measured here) and that these hold sign-in tokens. Whether the parent folder `~/.config/GameLib` keeps other local users out was not checked. Do not change anything for it and do not open a todo; the user decides.

Commit only the todo file, named explicitly in `git add`. Last, run `graphify update .` (its output is gitignored).
  </action>
  <verify>
    <automated>cd /home/graysonmitchell/GameLib && set -o pipefail && pnpm planning-gates 2>&1 | tail -6 && grep -nE '^(severity: major|platform: any|ready: live-gate)$' .planning/todos/pending/2026-12-25-first-gog-sign-in-fails-because-gog-store-is-missing.md && grep -c 'Fixed in code (quick 261225-ras)' .planning/todos/pending/2026-12-25-first-gog-sign-in-fails-because-gog-store-is-missing.md</automated>
    No prettier check: `.planning` is ignored by prettier, so a check over the todo would prove nothing.
  </verify>
  <done>The todo is still in `pending/` with valid frontmatter, says what was fixed, what is known about Epic and Amazon and how, and what the third draft must show; the planning gates pass.</done>
</task>

</tasks>

<threat_model>
ASVS level 1, block on high.

## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| sign-in window to `login()` | the authorization code is untrusted input and a credential |
| other local users to the profile | `gog_store/auth.json` holds the GOG access and refresh tokens |
| GameLib to the log file | logs are shared in bug reports |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-ras-01 | Information disclosure | new `gog_store` folder | high | mitigate | Created through `create_dir_private` (0700 at creation, no later chmod); gogdl writes `auth.json` with the umask's mode, so the folder is what protects it. The test asserts 0700, and Task 1 step 6 shows the assertion can fail |
| T-ras-02 | Information disclosure | log line for a folder that cannot be made | medium | mitigate | One fixed text without the io error, path, code or token; the test compares the whole log and looks for the planted code and the root path |
| T-ras-03 | Tampering | code check before disk work | low | mitigate | The non-empty-string check stays first; the refused-code test asserts nothing was created |
| T-ras-04 | Information disclosure | an existing `gog_store` with a wider mode | low | accept | Left as it is, as before this change. A folder made by the Rust store writer is already 0700; one made by an older version may be wider (not checked) |
| T-ras-05 | Information disclosure | test and measurement runs | medium | mitigate | Tests use `FakeHome`; any manual run uses a throwaway profile and discards nile's output; the real profile is not touched |

No package is installed or updated, so there is no supply-chain entry; `--locked` proves the lockfile is unchanged.
</threat_model>

<verification>
- All `<verify>` commands pass.
- `git log -2 --stat` shows two commits with only this plan's paths. `git status` still lists the unrelated files as before.
- Not proved here: the real gogdl in a real build, and macOS and Windows. CI runs the tests there after a push, which is not part of this task; the live sign-in belongs to the third draft.
</verification>

<success_criteria>
- A GOG sign-in on a profile without `gog_store` completes in the test, and that test failed before the fix.
- The folder is private, and a folder that cannot be made ends in one fixed log line without a gogdl run.
- Epic and Amazon are answered with the evidence and its limits.
- The todo is updated and still open. Nothing pushed, tagged or released; the real `~/.config/GameLib` untouched.
</success_criteria>

<output>
Create `.planning/quick/261225-ras-fix-the-first-gog-sign-in-on-a-new-profi/261225-ras-SUMMARY.md` when done. Include the two failure
messages from before the fix, the result of the mode check, the Epic and Amazon answer with its limits, and the live checks still owed.
</output>
