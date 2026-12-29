# Phase 92: GOG runner (Rust side) - API Coverage

**Written:** 2026-12-11 by the plan-phase orchestrator from the plan:pre API-coverage checkpoint, assembled from the `API coverage` notes of plans 92-08 to 92-24.
**Owner at close:** 92-25 verifies this file lists every request builder in `gamelib-gog/src/http.rs` (92-14) and every endpoint host in the goldens. `92-coverage-gate.py` (run by `pnpm planning-gates`) holds that: it fails when a builder or a fixture host is missing here (builder floor 14); a host that is only data (store page, artwork, user-agent link) is exempt in the gate with its reason.
**Decision (92-08, D-13 shape):** from 92-14 the Rust `Http` port calls GOG endpoints directly, so "no external API" would be untrue. Every endpoint the GOG TypeScript calls is listed, the plan that records it from the TS, and the plan that replays it in Rust. No live GOG call is made by any plan except the 92-05/92-07 capture arm (the named real-profile arm, D-05).

## Opt-outs (REQUIREMENTS-v0.11.md Out of Scope: protocols we do not reimplement)

| Surface | Why out |
|---|---|
| gogdl internals: the token endpoint (`auth.gog.com`), CDN manifests and chunk downloads, builds and depot fetches done by gogdl itself | gogdl is a bundled binary; Rust drives it through `run_gogdl` and never reimplements the protocol |
| comet internals (Galaxy comms, achievements sync done by comet) | comet is a bundled binary run as a Helper; proven by goldens only (D-07) |
| the GOG login page and OAuth redirect | handled by the login webview; Rust only receives the `auth --code` code |

## Endpoints Rust calls itself

| Endpoint | Recorded from TS by | Replayed in Rust by | Source of the reply | Builder in `http.rs` (92-14) |
|---|---|---|---|---|
| `GET https://users.gog.com/users/{id}` | 92-08 (`golden/auth`) | 92-15 (`auth/user.rs`) | scripted (TS-recorded `.http[]`) | `users_request` |
| `GET https://galaxy-library.gog.com/users/{id}/releases` (+ `page_token`) | 92-09 (`golden/library`) | 92-18 (`library/refresh.rs`) | real (92-05 `recorded/real/library-refresh`) plus synthetic error and pagination cases | `galaxy_releases_request` |
| `GET https://gamesdb.gog.com/platforms/{store}/external_releases/{id}` (If-None-Match, X-GOG-Library-Cert, Authorization) | 92-09 | 92-18 (`library/gamesdb.rs`) | real (92-05) plus synthetic 404, 5xx, etag | `gamesdb_request` |
| `GET https://remote-config.gog.com/components/galaxy_client/clients/{clientId}?component_version=2.0.45` | 92-09, 92-12 (`golden/saves`) | 92-18 (`gamesdb::get_save_sync_location`), 92-22 (`saves/`) | real if 92-05's set includes it, else synthetic | `remote_config_request` |
| `GET https://content-system.gog.com/products/{id}/os/{os}/builds?generation=2&_version=2[&password=]` | 92-09 | 92-19 (`library/branches.rs`, `updates.rs`) | synthetic (the branch password is the one secret here, never logged) | `builds_request` |
| `GET` the build meta URL from builds `urls[]` (If-None-Match; generation 1 and 2 deflated); the host is whatever the builds reply names (`gog-cdn.gcdn.co`, `gog-cdn-fastly.gog.com`; the cases' synthetic `cdn.gog.invalid`) | 92-09 | 92-19 (`library/manifest.rs`, `offline_installer.rs`) | synthetic | `meta_request` |
| `GET https://api.gog.com/products/{id}?locale=...[&expand=downloads|changelog]` | 92-09 | 92-19 (`library/reads.rs`) | synthetic | `product_request` |
| `GET https://embed.gog.com/user/data/games` | none (added 2026-12-29, no TS call) | `game/linux_update_check.rs`, before a native Linux update | none (faked in `tests/install_stub.rs`) | `owned_products_request` |
| `GET https://api.gog.com/v2/games/{id}?locale=en-US` | 92-09 | 92-19 (`library/reads.rs`) | synthetic | `games_v2_request` |
| `GET https://content-system.gog.com/dependencies/repository?generation=2` (redist check) | 92-09 | 92-20 (`boot/init.rs`, via `redist::*`) | synthetic | `redist_repository_request` |
| `POST` and `DELETE https://presence.gog.com/users/{userId}/status` | 92-12 (`golden/presence_playtime`) | 92-20 (`presence.rs`) | scripted | `presence_post_request`, `presence_delete_request` |
| `POST` and `GET https://gameplay.gog.com/games/{appName}/users/{galaxyUserId}/sessions` (playtime; `time_sum`) | 92-12 | 92-20 (`playtime.rs`) | scripted | `sessions_post_request`, `sessions_get_request` |
| `GET https://gameplay.gog.com/clients/{appName}/users/{userId}/achievements` (`X-Gog-Lc`) | 92-12 | 92-20 (`achievements.rs`) | scripted | `achievements_request` |

Every endpoint above has a request builder in `gamelib-gog/src/http.rs` (92-14, 14 builders); a 92-14 source-scan test fails if a GOG URL in `src/backend/storeManagers/gog/*.ts` has no builder. Builders no golden records are listed in 92-14's SUMMARY `UNRECORDED`.

## Endpoints reached only through a bundled binary (recorded as runner transcripts, not HTTP)

| gogdl subcommand | Recorded by | Replayed by |
|---|---|---|
| `auth`, `auth --code` | 92-05, 92-08 | 92-15, 92-17 |
| `info`, `import` | 92-05, 92-09 | 92-19, 92-23 |
| `download` (install, update, repair, resume) | 92-07, 92-11 | 92-21, 92-23 |
| `save-sync` | 92-07, 92-12 | 92-22 |
| `launch` | 92-06, 92-10 | 92-24 |

## Known gaps carried to later phases

- Synthetic launch, comet and save-sync cases (when the operator declined a live launch or named no cloud-save title in 92-07) are owed live to `92.2-HUMAN-UAT.md` (gate items 2 and 4).
- Real Windows and Linux gogdl output, and the live UAC check, are Phase 99 (D-15).
