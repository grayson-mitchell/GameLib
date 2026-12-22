# Phase 99: Sidecar deletion - Pattern Map

**Mapped:** 2026-12-23
**Scope:** new files and non-trivial edits. Pure moves and deletions are listed in 99-RESEARCH.md (Inventory, Test fate table) and need no analog.
**Decided since research:** update check ships in 0.16.0; auto-update proven 0.16.0 to 0.16.1 (D-09, D-01, D-02).
**Line numbers:** as read 2026-12-23 at `109d6e60b3`.

## File Classification

| New/Modified File | Role | Data Flow | Closest Analog | Match |
|---|---|---|---|---|
| `src-tauri/src/app_update_native.rs` (new; name free) | service | event-driven (boot) | `boot_native.rs`, `quit_native.rs`, `updates_native.rs` | role |
| `src-tauri/crates/gamelib-app/src/app_update.rs` (optional: pure prompt and decision) | utility | transform | `gamelib-app/src/quit.rs` | exact |
| `src-tauri/src/main.rs` (wire-up, teardown reuse) | config | event-driven | itself (`handle_exit`, `run_setup`) | exact |
| `meta/noNodeInPackage.cjs` | utility | file-I/O | `meta/releaseNeedles.cjs` | exact |
| `meta/__tests__/noNodeInPackage.test.ts` | test | file-I/O | `meta/__tests__/releaseNeedles.test.ts` | exact |
| `meta/__tests__/nodeRetired.test.ts` | test | batch | `meta/__tests__/sidecarBackendAbsent.test.ts` + `releaseNeedlesWorkflow.test.ts` | exact |
| `meta/__tests__/rustSourceRules.test.ts` | test | batch | `src/backend/__tests__/steamBridgeInstallPortComplete.test.ts` l.938-1090 | exact |
| `.github/workflows/release-tauri.yml` (inspection, codesign; remove SEA) | config | batch | its own l.783-801 step | exact |
| `meta/testUtils/*` (moved helpers) | utility | transform | `src/backend/testUtils/*` (move as is) | exact |

No renderer file is required if the prompt is a native dialog (recommended). `capabilities/default.json` gets no `updater:` permission.

## Pattern Assignments

### Update check (Rust): trigger

**Analog:** `src-tauri/src/boot_native.rs` l.105-169, 419-432. Boot jobs that need the network go through the connectivity owner, which makes the thread and holds the shutdown registrant.

```rust
fn start_releases(host: &Arc<dyn BootHost>) {
    let ReleasesPlan::Fetch { url, timeout_ms } = boot_jobs::releases_plan(host.platform()) else {
        return;
    };
    let job_host = Arc::clone(host);
    host.run_once_when_online(
        JOB_RELEASES,            // const JOB_RELEASES: &str = "boot-releases";
        ONLINE_WAIT_BOUND,
        Box::new(move || releases_job(&job_host, url, Duration::from_millis(timeout_ms))),
    );
}
```

Bound the network call and end it when the app exits (`boot_native.rs` l.159-169, 440-445):

```rust
let token = gamelib_core::shutdown::global().token();
tauri::async_runtime::block_on(unless_exiting(&token, get_release_data(url, timeout)))
// unless_exiting: tokio::select! { biased; _ = token.cancelled() => Err(..), done = work => done }
```

Apply the same `select!` to `check()` and `download()`. Test through a port trait with a fake, as `BootHost` does ("no network, no sidecar, no engine and no dialog").

### Update check: the existing setting

**Analog:** `updates_native.rs` l.68-73.

```rust
let engine = engine_dispatch::engine_ctx().ok_or("not-ready")?;
let settings = global_settings_merged(engine, &boot_facts());
Ok(settings.get("autoUpdateGames").is_some_and(js_truthy))   // read "checkForUpdatesOnStartup"
```

The default is already `!is_flatpak` (`gamelib-engine/src/config.rs` l.289). The toggle (`Settings/components/CheckUpdatesOnStartup.tsx`) and `showUpdateSetting` (`settings_native.rs` l.429-440) exist; no settings work is needed.

### Update check: prompt and confirm before install

**Dialog analog:** `quit_native.rs` `ask`, plus the index mapping. Buttons put the safe answer first, so a dismissal means "not now".

```rust
let options = json!({
    "title": self.render(&catalog, &prompt.title),
    "message": message,
    "buttons": [ self.render(&catalog, &prompt.buttons[0]),
                 self.render(&catalog, &prompt.buttons[1]) ],
});
let answer = self.host.app_call(AppOp::DialogMessage, vec![options])?;
// answer.as_u64() == Some(1) is the only "go"
```

`catalog` is `crate::quit_native::production_catalog()`. Text values are `gamelib_app::links::Text { key, default, params }`; a `gamelib:box.*` key follows `gamelib-app/src/quit.rs` l.176-200, with the string added to `public/locales/en/gamelib.json` (the i18n gates then apply).

**Do not hold a registrant while the box is open** (`quit_native.rs` header): "the question is asked on a thread of its own ... that holds no shutdown registrant, so a person who has not answered never holds an OS logout's exit open". So: check and download under a registrant, ask without one.

**Busy state:** reuse the quit path rather than a second "is something running" check. `quit_native::request_quit` runs `gamelib_app::quit::run(&shell)` over `QuitPorts`: it asks when downloads or games are running, marks quitting, stops games, kills tracked helpers, then calls `exit()`. An update-specific `QuitPorts` (or a parameterised `exit()`) that installs instead of `AppOp::ExitApp` keeps one teardown. Its `QuitFlight`/`FlightGuard` (l.178-215) also stops a quit and an install racing; share `quit_native::flight()`. When nothing is running, `run` exits without asking, so the "Install now?" box stays separate.

### Update check: teardown before install

**Analog:** `main.rs` `handle_exit(single_instance_socket_path)` l.738 onward (drains, children, finish inside `ExitBudget::DEFAULT`), called only from `RunEvent::Exit` l.2026.

- macOS and Linux: `install()` then `app.restart()` from a worker thread goes through `RunEvent::Exit` (`app_lifecycle.rs` l.116-121 comment), so `handle_exit` runs.
- Windows: `install()` calls `on_before_exit` then `process::exit(0)` (research, plugin source). The hook must run `handle_exit` itself, then `app.cleanup_before_exit()`. `handle_exit` is private to `main.rs`; a `pub(crate)` entry is needed. Check that it runs once per process on each OS.
- Code sketch for `updater_builder().on_before_exit(..)` is in 99-RESEARCH.md l.338-353; no analog exists in the repo.
- The plugin spawns the Windows installer itself; it must outlive the app, so it is not a `gamelib-proc` Helper.

Registrant idiom (`compat_native.rs` l.48-55): `let r = gamelib_core::shutdown::global().register(name); ... drop(r);`

Logging: `shell_log(..)` and `shell_log_detail(label, &error)` (see `quit_native.rs`).

### `meta/noNodeInPackage.cjs` and its test

**Analog:** `meta/releaseNeedles.cjs` (124 lines; copy the whole shape).

```js
// Joined from parts so this script's own text never matches when it is itself scanned
const NEEDLES = [ ['GAMELIB', 'DEV', 'SECRET', 'VAULT'].join('_'), /* ... */ ]
```
```js
if (bytes.length === 0) { console.error(`the ${role} file ${file} is empty`); return null }
// a hit in release => 1 even if other things went wrong; unreadable => 2
const missing = control.filter(({ count }) => count === 0)
if (missing.length > 0) { /* "control proves nothing" */ return 2 }
return 0
...
process.exitCode = main(process.argv.slice(2))
```

Differences: walks an extracted directory (add a minimum file count), adds forbidden file names, control is `process.execPath`. Output stays counts and paths only.

**Test analog:** `releaseNeedles.test.ts` l.1-60: needles spelled out in the test (not imported), planted files in `mkdtempSync`, `spawnSync(process.execPath, [SCRIPT, ...args], { env: profile.childEnv() })` with `createFakeHomeProfile()`, disposed in `afterEach`.

### `release-tauri.yml` steps

**Analog:** l.794-801.

```yaml
      - name: Prove the dev secret vault is not in the release binary
        if: matrix.platform == 'ubuntu-22.04'
        timeout-minutes: 45
        shell: bash
        run: |
          set -euo pipefail
          (cd src-tauri && cargo build --bin gamelib-shell)
          node meta/releaseNeedles.cjs --release ... --control ...
```

New steps go after `tauri-apps/tauri-action@v1` (l.725), with `timeout-minutes`, no `continue-on-error`, no upload-artifact, and keep `ITAD_API_KEY` on the action step. macOS signing gate: follow the `env.APPLE_SIGNING_IDENTITY != ''` condition used at l.664.

### `meta/__tests__/nodeRetired.test.ts`

**Analog:** `sidecarBackendAbsent.test.ts`. Keep its three-part layout: constant lists, pure detector functions, then `describe('the detectors')` with planted inputs and `describe('the live tree')`.

```ts
function gitLsFiles(root: string): string[] {
  return execFileSync('git', ['ls-files', root], { cwd: REPO_ROOT, encoding: 'utf8' })
    .split('\n').filter(Boolean)
}
test.each(DELETED_FILES)('%s does not exist', (file) => {
  expect(existsSync(path.join(REPO_ROOT, file))).toBe(false)
})
```

Keep `DELETED_FILES` / `DELETED_MODULE_NAMES`; drop `SURVIVORS` and the stub test. Its import of `../../src/backend/testUtils/stripSourceComments` must point to the new helper home.

For "every release leg inspects its package", copy `releaseNeedlesWorkflow.test.ts`: `js-yaml` `load`, `doc.jobs.release.steps`, compare by step index (not raw text), assert exact `if`, no `continue-on-error`, numeric `timeout-minutes`.

### `meta/__tests__/rustSourceRules.test.ts`

**Analog:** `steamBridgeInstallPortComplete.test.ts` l.938-1090. Each rule block has three tests: the rule (comments stripped), anti-vacuity (the walk read the real files, with a floor via `assertAtOrAboveFloor`), and "the scan can fail" (planted token fires in code, not in a comment). Its `ROOT = join(__dirname, '..', '..', '..')` becomes `'..', '..'` under `meta/__tests__`.

## Shared Patterns

- **Shutdown contract** (all new Rust): registrant for in-flight work, bounded boot work, one 5 s exit budget, no hand-rolled kill. Source: `Skill("gamelib-conventions")`, `quit_native.rs` header. Write a "**Shutdown contract.**" module doc like `quit_native.rs` l.5-9.
- **Fake HOME** (all spawning tests): `createFakeHomeProfile()` from its new home.
- **Source gates:** `stripSourceComments`, scan floor, planted self-test.
- **Version surfaces for 0.16.0/0.16.1:** `package.json`, `src-tauri/Cargo.toml` and lock, `tauri.conf.json`, `public/changelog.json` (gated by `appVersionParity.test.ts`, `changelogVersionGate.test.ts`).

## Do not reuse

- `getLatestReleases` / `HeroicVersion` update notice: `latest_releases()` returns an empty list by design (D-08 of 98.4) and is golden-tested. It is not the updater; leave it.
- `dialogs.rs`/`in_app_dialog.rs` renderer frame: its button actions are renderer-side; the install confirm needs a Rust answer, so use `AppOp::DialogMessage`.

## No Analog Found

| Item | Reason | Use |
|---|---|---|
| `tauri_plugin_updater::UpdaterExt` calls, `on_before_exit` | plugin is registered (`main.rs` l.1982) and never called | 99-RESEARCH.md l.338-357 |
| Per-OS package extraction (`hdiutil`, `--appimage-extract`, `7z x`) | none in repo | 99-RESEARCH.md Pattern 2 |

## Notes for the planner

- Inference, not tested: whether `restart()` after `install()` keeps the single-instance socket handover clean; put it in the live update UAT.
- The update check cannot be exercised end to end before 0.16.0 is published, so a defect in it is only found at 0.16.1. Unit-test the decision and ordering (ask, teardown, install) through a port trait.
