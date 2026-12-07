---
created: 2026-11-25T04:30:00.000Z
title: "Version-change cache clear races the startup GOG refresh and empties gog_api_info.json"
area: gog-library
files:
  - src/backend/sidecar/shellFilesFlowRegistration.ts (clearCache handler, version-change branch ~line 268)
  - src/backend/storeManagers/gog/library.ts (init() -> refresh(), ~line 104)
  - src/frontend/components/UI/NavShell/components/HeroicVersion/index.tsx (clearCache(false, true), ~line 71)
severity: minor
platform: any
ready: code
---

## Problem

Found in the live check of `.planning/debug/resolved/gog-offline-empties-cache.md` (2026-11-25), online
version-change launch:

- 17:24:46 `Connectivity: online`, then the sidecar's startup GOG refresh logs `Getting GOG library`
- 17:24:47 renderer `Updated to a new version, cleaaning up the cache.` -> clearCache runs at once (online)
- 17:24:47 `Saved games data`

The startup refresh begins before the renderer's version check, so the clear runs mid-refresh or after it.
End state: `gog_library.json` intact (13,756 B, written last) but `gog_api_info.json` emptied to 66 B.
No `No cache found, getting data from gog` follows, so nothing refills api_info until the next refresh.

Not caused by the offline fix (92d9c391a): when online the clear still runs immediately, as it did before.
Impact is small: api_info is a details cache and the next GOG refresh refetches it.

## Fix direction

Order the two: either the version-change clear happens before the startup library refreshes start (e.g.
the backend decides "version changed" at boot instead of waiting on the renderer), or clearCache cancels
and re-runs an in-flight GOG refresh, or the refreshLibrary push after the clear always refetches GOG
when api_info is empty.

## Done when

An online launch after a version change ends with both GOG cache files populated, and a jest case covers
"clear during an in-flight refresh still leaves api_info filled".

## Resolution (quick 261129-cn7, 2026-11-29)

**Cause:** `GOGLibraryManager.refresh()` batches gog_api_info in memory from `use_in_memory()` to `commit()`. A
`CacheStore.clear()` in that window emptied only the batch (the stored data was not touched and nothing was announced).
`commit()` then wrote the emptied batch (the 66 B file), and `libraryStore.set` wrote the library assembled before the
clear (13,756 B). The renderer's empty-cache guard saw a full library and never refetched.

**Decision:** the todo's second direction: a pass a clear lands in drops its batch, writes nothing and runs again.
It is the only direction that also covers the user's Clear Cache and a GOG sign-out landing mid-refresh, it needs no
renderer change, and it leaves the offline deferral (`runOnceWhenOnline` in `shellFilesFlowRegistration.ts`) as it is.
Deciding "version changed" in the backend at boot would move the check out of `HeroicVersion` and reopen that deferral.
Refetching after the push when api_info is empty would leave the interrupted pass writing data from before the clear.

**Change:**
- `CacheStore.clearGeneration` (read-only counter, bumped by every clear that does anything) and a `clear()` that, while
  the store batches in memory, also empties the stored data and announces the invalidation, so a later `discard()` cannot
  bring the old entries back.
- The GOG refresh is a loop of at most 3 passes (bounded boot work: `init()` runs it). A pass snapshots the combined
  generation of `apiInfoCache` and `libraryStore` before `use_in_memory()`, stops at the top of the next game once it
  moves, and at the end drops its batch (`discard()`) instead of committing. Three cleared passes end in a logged error
  with both caches left as the clear left them.
- One pass runs at a time: `refresh()` returns the in-flight promise (restart loop included), so a caller arriving
  mid-pass waits for the post-clear pass and no second `use_in_memory()` replaces a live batch. Quick 261129-cn6 landed no
  such guard (it removed the renderer's second backend request and touched no backend file), so the slot was added here.
  cn6 also removed the renderer re-request this plan first assumed would trigger the second refresh; the overlap that
  remains is the startup `init()` refresh against the sidecar's `refreshLibrary` handler and the `getInstallInfo`
  fallback, and that is what the shared pass covers.

**Also fixed:** a GOG sign-out landing mid-refresh no longer writes the signed-out account's library back (the re-run
sees `isLoggedIn` false and writes nothing).

**Verified (this Windows machine only):**
- RED (commits bddda2548 and 3f55b570e against the unfixed source): the race case failed on the stored
  gog_api_info (`storedApiInfo.get('gog_1')` was `undefined`, the todo's emptied file); the mid-batch clear case saw the
  stored `foo` still present; `clearGeneration` was `undefined`; the early-stop case requested `["1","2","3","1","2","3"]`
  instead of `["1","1","2","3"]`; the joined-refresh case logged 3 `Getting GOG library` lines, not 2. The sign-out, cap
  and "commit() after a mid-batch clear" cases passed at once, so they are pins.
- GREEN (1518f03c0, 93c62d3d3): `cache.test.ts` + `library.test.ts` 48 passed, 1 skipped (the pre-existing Windows-only
  NON-VACUITY test, left out with `-t`). prettier clean, eslint 0 errors, `pnpm codecheck` clean.
- Backend jest project, before vs after: 52 failed suites / 235 failed tests both times, 14501 -> 14509 passed, zero new
  failures (the comparison lists each failed test or suite in "after" and not in "before").

**Owed:** (1) The live check the todo's done-when names. On any OS, signed in to GOG and online, make the renderer see a
new version: set renderer localStorage `last_version` to an older value in devtools, then relaunch. Confirm
`store_cache/gog_api_info.json` under the user-data dir holds `gog_<id>` entries (not 66 B) and `gog_library.json` holds
the games. `gamelib.log` shows either one `Getting GOG library` pass, or the restart line followed by a second pass.
(2) The ubuntu `test.yml` jest run on the next push, which also runs the NON-VACUITY test left out locally. Neither was
observed here.
