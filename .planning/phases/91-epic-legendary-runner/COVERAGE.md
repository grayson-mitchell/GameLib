# API Coverage — Epic Games via the bundled legendary 0.21.0 binary, and the Epic HTTP endpoints GameLib calls

> Full coverage by default. Opt-outs are explicit, reasoned decisions.

Scope: STO-01 is a parity port ("work as before"). The surface below is every `legendary` subcommand the
bundled binary offers (`legendary --help`, run against an empty scratch config and a fake HOME on
2026-11-28) plus every HTTP endpoint the legendary TypeScript calls. A row is INTEGRATE when the TypeScript
being ported uses it; the reason column names the plan that ports it (91-NN) and, for a capability whose
renderer channel or launch hook is cut over later, the sub-phase (91.1, D-21). An OPT-OUT is a capability the
TypeScript never used: adding it would be a behaviour change inside a parity port (D-15) and, for the Epic
protocol itself, is forbidden by REQUIREMENTS-v0.11 Out of Scope.

Flag detail (kept out of the table cells): `install` is ported with `-y --platform --base-path --skip-dlcs
--skip-sdl --install-tag --max-workers --no-https --max-shared-memory`; `update` and `repair` with `-y
--skip-sdl --max-workers --no-https`; `sync-saves` with `--save-path -y --skip-upload --skip-download
--force-upload --force-download --accept-path`; `egl-sync` with `-y --enable-sync --unlink --egl-wine-prefix`;
`launch` (91.1) with `--dry-run --json --no-wine --wine --wine-prefix --origin --override-exe --offline
--skip-version-check --language --wrapper`. Unused install flags are `--update-only --repair-and-update
--disable-delta-manifests --reset-sdl --preferred-cdn --dlm-debug --no-install --game-folder --download-only`.

| capability | decision | reason |
|---|---|---|
| auth --code | INTEGRATE | 91.1 sign-in (D-11); the live transcript is owed (91-HUMAN-UAT item 4) |
| auth --delete | INTEGRATE | 91.1 sign-out wipe (D-10); real transcript captured on a throwaway scratch config copy in 91-03 |
| auth --import, --disable-webview, --sid | OPT-OUT | not used by the TypeScript being ported: GameLib signs in through its own login window and --code (D-11) |
| list --third-party | INTEGRATE | 91-13 (library refresh and update check); real transcript 91-03 |
| list --json stdout | OPT-OUT | not needed: the TypeScript reads the files list writes (metadata, assets.json) and the goldens pin those inputs |
| list-installed | OPT-OUT | not needed: installed.json is read from disk as the TypeScript does (91-12) |
| list-files | OPT-OUT | not used by the TypeScript being ported |
| info --json (install info, --platform, --offline) | INTEGRATE | 91-13 (retry, store cache, offline flag); real transcript 91-03 |
| install (the flags listed above) | INTEGRATE | 91-14 (MemoryError retry, progress); the download manager reaches it through the D-12 shim (91-20) |
| install flags the TypeScript never passes | OPT-OUT | not used by the TypeScript being ported (D-15 parity); listed above the table |
| update | INTEGRATE | 91-14; D-12 shim (91-20) |
| repair | INTEGRATE | 91-15 |
| verify | OPT-OUT | not used: repair, which verifies, is the only check the TypeScript runs |
| uninstall -y | INTEGRATE | 91-15 |
| uninstall -y --keep-files (force uninstall) | INTEGRATE | 91-15 (op); the error-handler hook routes to it in 91.1 (D-16) |
| move --skip-move (re-point after GameLib moves the files) | INTEGRATE | 91-15 (change_install_path) and 91-16 (move_install, D-30 safety delete) |
| move without --skip-move | OPT-OUT | not used: GameLib moves files itself with rsync or robocopy and only re-points legendary |
| import --with-dlcs --platform | INTEGRATE | 91-15 |
| import --disable-check | OPT-OUT | not used by the TypeScript being ported |
| launch (game run, the flags listed above) | INTEGRATE | 91.1 launch hooks (D-16); argv encoding pinned in 91-06, dry-run transcript captured in 91-04 |
| sync-saves (the flags listed above) | INTEGRATE | 91-15 (op); the save-path discovery shim from save_sync.ts is 91.1 (RESEARCH Pitfall 7) |
| list-saves, download-saves, clean-saves | OPT-OUT | not used by the TypeScript being ported |
| status --json (session probe, EOS info refresh) | INTEGRATE | 91-06 golden (classify markers); probe op 91.1 with sign-in; EOS info refresh 91-17 |
| egl-sync (the flags listed above) | INTEGRATE | 91-15 (op); the native egsSync channel is 91.1 (D-22, D-31) |
| egl-sync --one-shot, --import-only, --export-only, --migrate | OPT-OUT | not used by the TypeScript being ported |
| cleanup | INTEGRATE | 91.1 sign-out sequence (D-10); real transcript captured on a throwaway scratch copy in 91-03 |
| cleanup --keep-manifests | OPT-OUT | not used by the TypeScript being ported |
| eos-overlay install --path (size probe, then -y) | INTEGRATE | 91-17; size probe captured real in 91-04, the -y install synthetic (never run on the real system) |
| eos-overlay update | OPT-OUT | not used: the TypeScript updates by re-running install (status updating), which 91-17 copies |
| eos-overlay remove -y | INTEGRATE | 91-17 (literal confirmed === true gate); never run on the real system or in CI (D-28) |
| eos-overlay enable, disable (--prefix) | INTEGRATE | 91-17 (Linux prefix only, D-07); stub-binary goldens only (D-28) |
| eos-overlay info (--prefix, is-enabled probe) | INTEGRATE | 91-17; real info transcript captured read-only in 91-03 |
| eos-overlay --app | OPT-OUT | not used by the TypeScript being ported |
| crossover | OPT-OUT | not used: GameLib's engine layer owns CrossOver (Phase 87) |
| activate (--uplay, --origin) | OPT-OUT | not used: EA and Ubisoft titles go through GameLib's installer download and third-party-installed.json (91-14) |
| alias | OPT-OUT | not used by the TypeScript being ported |
| achievements | OPT-OUT | not used by the TypeScript being ported |
| --version | OPT-OUT | explicitly out of scope: getLegendaryVersion lives in utils/helperBinaries and stays out of 91 (D-31) |
| --debug, --pretty-json, --api-timeout | OPT-OUT | not used by any TypeScript caller; golden/argv still pins how the builder encodes them (91-06) |
| GET store-content.ak.epicgames.com products API | INTEGRATE | 91-18 (extra info: about, requirements, release date) |
| POST launcher.store.epicgames.com/graphql | INTEGRATE | 91-18 (product slug and sandbox configuration) |
| GET heroic.legendary.gl/v1/version.json (game overrides) | INTEGRATE | 91-18 (7-day store cache) |
| GET heroic.legendary.gl/v1/sdl/<app>.json | INTEGRATE | 91-18 (selective download list) |
| GET status.epicgames.com components.json | INTEGRATE | already Rust (gamelib-launch prepare/epic.rs); 91-05 adds the major_outage rule (D-27) |
| GET EA and Ubisoft installer downloads | INTEGRATE | 91-14 (Windows runs the installer; every OS records the title in third-party-installed.json) |
| Epic protocol without the binary | OPT-OUT | explicitly out of scope: REQUIREMENTS-v0.11 Out of Scope (no protocol reimplementation); legendary keeps it |
