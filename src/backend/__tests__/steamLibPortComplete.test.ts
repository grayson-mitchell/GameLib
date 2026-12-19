/**
 * Phase 89 delete gate (89-15, SC2, SC4, D-27): the Steam library's state events are applied in Rust, in process, by
 * `StateSink for Owner`, and the sidecar reads the library as a mirror of the owner. The Phase 80 `steamPollStateEvent`
 * handler, its registration, its ack and its outbox are gone for good. Fails if a deleted file comes back or an
 * identifier of the old event path returns in code.
 *
 * Later Phase 89 plans (89-16 to 89-19, 89-20; 89-18 adds the session oracle and the native in-flight push; 89-19 the last
 * three oracles, the update cache and the repo-wide write rule) extend DELETED and FORBIDDEN as each converts or deletes its TS. 89-16
 * adds the resume oracle and the install-start breadcrumb self-heal (now the owner's boot reconcile), and the
 * per-file rule below: a converted module never writes the library store or the mirror's transitional writers. The
 * event path's fixtures stay: `golden/poll_events` and the poll timelines are replayed by Rust, and the TS oracle that
 * recorded them is deleted with the handler it drove.
 */
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync } from 'fs'
import { tmpdir } from 'os'
import { join, relative } from 'path'
import * as ts from 'typescript'

const ROOT = join(__dirname, '..', '..', '..')

const DELETED = [
  'src/backend/sidecar/steamPollEventRegistration.ts',
  'src/backend/sidecar/__tests__/steamPollEventRegistration.test.ts',
  'src/backend/sidecar/__tests__/steamPollStateEventParity.test.ts',
  'src/backend/__tests__/oracle/steamLibPollEvents.oracle.test.ts',
  'src-tauri/crates/gamelib-steampoll/tests/fixtures/state-events.json',
  // 89-16: every case of it drove a shim over the owner now; golden/resume stays for the Rust replay.
  'src/backend/__tests__/oracle/steamLibResume.oracle.test.ts',
  // 89-17: the local-library restore is the owner's `restoreLocal` reconcile; its suite and the three oracles whose every
  // remaining case drove the converted TS go with it. golden/refresh, golden/reconcile and golden/persist stay for the
  // Rust replays.
  'src/backend/storeManagers/steam/library/localLibrary.ts',
  'src/backend/storeManagers/steam/__tests__/library.localLibrary.test.ts',
  'src/backend/__tests__/oracle/steamLibRefresh.oracle.test.ts',
  'src/backend/__tests__/oracle/steamLibReconcile.oracle.test.ts',
  'src/backend/__tests__/oracle/steamLibPersist.oracle.test.ts',
  // 89-18: every case drove the replaced in-flight table or the bridge-failed Set; golden/session stays for the Rust
  // replay (the 89-10 permutation replay).
  'src/backend/__tests__/oracle/steamLibSession.oracle.test.ts',
  // 89-19: the update cache, the Mac arch group and the remaining write sites are the owner's (shims behind them); every
  // case of these three drove the converted TS. golden/updates, golden/mac_arch and golden/write_sites stay for the Rust
  // replays.
  'src/backend/__tests__/oracle/steamLibUpdates.oracle.test.ts',
  'src/backend/__tests__/oracle/steamLibMacArch.oracle.test.ts',
  'src/backend/__tests__/oracle/steamLibWriteSites.oracle.test.ts',
  // 98.2-22: the update-state mirror read and its suite, unused once the TS auto-update marker was deleted.
  'src/backend/storeManagers/steam/mirror/updateShims.ts',
  'src/backend/storeManagers/steam/mirror/__tests__/updateShims.test.ts'
]

/** The event path's names, matched as whole words: `DIALOG_ACK_TIMEOUT_MS` and `DisplayAckReply` are not these. */
const FORBIDDEN = [
  'steamPollStateEvent',
  'registerSteamPollEventFlows',
  'PollAckReply',
  'AckReply',
  'Outbox',
  'ACK_TIMEOUT_MS',
  'STATE_EVENT_INVOKE_BOUND',
  // 89-16: the startup self-heal of a breadcrumb whose manifest is fully installed is the owner's boot reconcile.
  'breadcrumbAppIsFullyInstalledOnDisk',
  // 89-17: the Refresh's TS overlay of live install state (the owner merges by field group, D-10), the local-library
  // restore (the owner's `restoreLocal` reconcile) and the art-URL migration (the owner's open).
  'overlayLiveInstallState',
  'installFieldsFor',
  'breadcrumbsOf',
  'restoreLocalSteamLibrary',
  'migrateStaleArtUrls',
  // 89-18: the Phase 80 native in-flight push (the owner holds the flag, read by the install poll through the sink) and
  // the table that sent it down one promise chain.
  'MirroredInFlightMap',
  'RUST_STEAMPOLL_NATIVE_IN_FLIGHT',
  'steampoll_native_in_flight',
  // 89-19: the TS Mac arch gate and verdict write (the owner's `mac_arch_check_needed` and `apply_mac_arch_verdict`, behind
  // `steamlibMacArch`) and the per-boot update-state cache factory (the owner's, behind the update shims).
  'macArchCheckNeeded',
  'applyMacArchVerdict',
  'createSteamUpdateStateCache'
]

/**
 * Names the sidecar's code must not use, by place. The `steampoll_breadcrumb_installed_on_disk` channel still exists:
 * the owner's reconcile reads the same predicate in Rust, so its constant, schema and Rust arm stay, but no sidecar
 * code outside a test calls it any more (89-16).
 */
const SCOPED_FORBIDDEN: { word: string; applies: (path: string) => boolean }[] =
  [
    {
      word: 'RUST_STEAMPOLL_BREADCRUMB_INSTALLED_ON_DISK',
      applies: (path) =>
        path.startsWith('src/backend/') && !path.includes('/__tests__/')
    },
    // 89-20 (D-28, T-89-35): the two TS store mirrors are deleted, so no sidecar code outside a test names them again.
    // Scoped to `src/backend`: the renderer's own `steamLibraryStore` (`src/frontend/helpers/stores.ts`) is a different,
    // renderer-side store (D-18) and is outside it.
    {
      word: 'steamLibraryStore',
      applies: (path) =>
        path.startsWith('src/backend/') && !path.includes('/__tests__/')
    },
    {
      word: 'steamSyncStore',
      applies: (path) =>
        path.startsWith('src/backend/') && !path.includes('/__tests__/')
    }
  ]

/**
 * The modules whose writers became shims over the owner (89-16, 89-17): none writes the library store or the mirror's
 * transitional `set`, `delete` or `clear` any more. 89-19 adds the Mac arch and update modules, and the repo-wide rule
 * below covers the rest; 89-20 removed the transitional writers themselves (the mirror type has none, pinned by a
 * `@ts-expect-error` in its test).
 */
const CONVERTED_FILES = [
  // 90.1-26 (2026-12-04): library/resumeBreadcrumbs.ts, cancelDelete.ts, queueHeadRevalidation.ts and updateDetection.ts
  // are deleted (D-08; the resume breadcrumb, the cancel-delete, the queue-head check and the detection pass are Rust's).
  // 90.1-22 (2026-12-03): library/resume.ts, gameInstallDepot.ts and gameInstall.ts are deleted (the install terminal and
  // the resume are Rust's); their survivors, installRouteShell.ts and installFlight.ts, write no library either.
  // 90.2-25 (2026-12-05): installRouteShell.ts, uninstallRouteShell.ts, gameMetadata.ts and games.ts are deleted (the
  // install and uninstall routes, the enrichment and the Steam Game are Rust's and the router's).
  'src/backend/storeManagers/steam/installFlight.ts',
  'src/backend/storeManagers/steam/library/uninstallPolling.ts',
  'src/backend/storeManagers/steam/bridgeInstallDriver.ts',
  // 90.1-24 (2026-12-04): gameUninstall.ts and removeAllCopies.ts are deleted (the native uninstall terminals are Rust's);
  // their survivors, the route shell and the bridge and bottle halves (the remove-all sweep is in the bottle half), write
  // no library either.
  // 95.3-15 (2026-12-10): uninstallBridge.ts is deleted; the bridge uninstall is bridgeMaintenanceDriver.ts over Rust's
  // `steambridge_uninstall` (which observes and settles the tile), and it writes no library either.
  'src/backend/storeManagers/steam/bridgeMaintenanceDriver.ts',
  // 96.3-17: uninstallBottle.ts is deleted (the bottled uninstall and the remove-all sweep are Rust's).
  'src/backend/storeManagers/steam/mirror/libraryShims.ts',
  // 89-17: the enrichment, the focus and boot reconcile, restore-local and the map fill (the Refresh apply left in 90-18).
  'src/backend/storeManagers/steam/library/index.ts',
  'src/backend/storeManagers/steam/router/steamRouter.ts',
  // 98.2-20 (2026-12-20): library/installReconcile.ts and moveNative.ts are deleted (the reconcile and the move are Rust's).
  // 98.2-17 (2026-12-20): sidecar/steamFlowRegistration.ts is deleted (the window-focus reconcile is the shell's).
  // 89-19: the Mac arch writers and the update-state cache's readers and writers are shims over the owner.
  'src/backend/storeManagers/steam/library/macArch.ts',
  'src/backend/storeManagers/steam/macArchKnownFix.ts'
  // 95.3-17 (2026-12-10): updateBridge.ts is deleted; the bridge update is bridgeMaintenanceDriver.ts (above) over Rust's op.
  // 90.1-22 (2026-12-03): updateNative.ts is deleted (the native update hand-off is steaminstall_update_native).
  // 90.1-26 (2026-12-04): depotRust/updateEstimate.ts is deleted with depotRust/ (the estimate is Rust's).
  // 98.2-22 (2026-12-20): mirror/updateShims.ts is deleted; its one mirror read served the TS auto-update marker.
]

/** A write to the persisted library store, or to the library mirror through its transitional `set`, `delete`, `clear`. */
const DIRECT_LIBRARY_WRITE =
  /\bsteamLibraryStore\s*\.\s*set\b|\blibrary\s*\.\s*(?:set|delete|clear)\s*\(/

/**
 * The repo-wide rule (89-19, D-03): after the last TS writer is converted, NO non-test file under `src/` writes the Steam
 * library, `steamLibraryStore` or `steamSyncStore`, whether or not the file is on the list above. Three patterns:
 * a write to either store; the mirror's transitional writers through `steamSession.libraryState.library`; and, inside
 * the Steam manager directory, the same writers through a local `library` alias. A `legendary` or `gog` map named
 * `library` is another runner's own and outside the third. `stores.ts` constructs the two stores and writes neither, so
 * it needs no exception; 89-20 deleted the construction and the transitional writers, and the scoped rule above now forbids
 * both store names in `src/backend` outright. `src/backend/testUtils/` is test
 * infrastructure (the golden recorder seeds the stores on purpose) and is outside the rule, as every test is.
 */
const STEAM_STORE_WRITE =
  /\bsteam(?:Library|Sync)Store\s*\.\s*(?:set|delete|clear)\b/
const MIRROR_WRITE_VIA_SESSION =
  /\bsteamSession\s*\.\s*libraryState\s*\.\s*library\s*\.\s*(?:set|delete|clear)\s*\(/
const MIRROR_WRITE_VIA_ALIAS = /\blibrary\s*\.\s*(?:set|delete|clear)\s*\(/
const STEAM_DIR = 'src/backend/storeManagers/steam/'

/** True for a non-test file the repo-wide rule covers. */
const inRepoWriteScope = (path: string): boolean =>
  path.startsWith('src/') &&
  !path.startsWith('src/backend/testUtils/') &&
  !path.includes('/__tests__/') &&
  !/\.test\.tsx?$/.test(path) &&
  /\.tsx?$/.test(path)

/** The patterns of the repo-wide rule that `code` (comments stripped) trips, for the file at `path`. */
function repoWriteHits(path: string, code: string): string[] {
  const hits: string[] = []
  if (STEAM_STORE_WRITE.test(code)) hits.push('a Steam store write')
  if (MIRROR_WRITE_VIA_SESSION.test(code)) hits.push('a mirror write')
  if (path.startsWith(STEAM_DIR) && MIRROR_WRITE_VIA_ALIAS.test(code)) {
    hits.push('a mirror write through an alias')
  }
  return hits
}

/** What must survive the deletions: the Rust replay's fixtures and the two frame listeners. */
const KEPT = [
  'src-tauri/crates/gamelib-steamlib/tests/golden_poll_events.rs',
  'src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/poll_events',
  'src-tauri/crates/gamelib-steampoll/tests/fixtures/timelines',
  'src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/resume',
  'src/backend/storeManagers/steam/mirror/SteamLibraryMirror.ts',
  'src/backend/storeManagers/steam/mirror/oneWayFrames.ts'
]

/**
 * Files that name the forbidden identifiers by design, each with its reason. This file and the Phase 80 gate list
 * them to forbid them; `tauriShellSource.test.ts` pins the shell's absence of the same names (89-14, T-89-22) as
 * strings it searches the shell source for, and the Rust replay of golden/reconcile matches an op id the golden recorded.
 */
const EXEMPT = [
  'src/backend/__tests__/steamLibPortComplete.test.ts',
  'src/backend/__tests__/steamPollsPortComplete.test.ts',
  'src/backend/__tests__/tauriShellSource.test.ts',
  // The Rust replay of golden/reconcile matches the recorded op id `restoreLocalSteamLibrary` (89-17): the name of the
  // TS function the golden was recorded from, kept as the fixture's own key.
  'src-tauri/crates/gamelib-steamlib/tests/golden_reconcile.rs',
  // The Rust replay of golden/mac_arch matches the recorded op ids `macArchCheckNeeded` and `applyMacArchVerdict` (89-19):
  // the names of the TS functions the golden was recorded from, kept as the fixture's own keys.
  'src-tauri/crates/gamelib-steamlib/tests/golden_mac_arch.rs'
]

/**
 * Floor on files scanned (D-05). The walk read 3131 files at 89-15 (after the deletions below); the floor sits under
 * that so the TS the later Phase 89 plans delete cannot trip it, and a mis-rooted walk (which reads none) still does.
 * Never lower.
 */
const SCANNED_FILES_FLOOR = 3000

const SCAN_DIRS = ['src', 'meta', 'src-tauri/src', 'src-tauri/crates']

const SKIPPED_DIRS = new Set(['node_modules', 'target', '.git'])

function walk(dir: string, out: string[]): void {
  if (!existsSync(dir)) return
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    if (SKIPPED_DIRS.has(e.name)) continue
    // meta/__tests__/runTsSignals.test.ts writes meta/runTs.__probe__.cjs for a moment; a scan that
    // lists the file and then reads it after the unlink died with ENOENT under full-suite load.
    if (e.name.includes('.__probe__.')) continue
    const full = join(dir, e.name)
    if (e.isDirectory()) walk(full, out)
    else if (/\.(ts|tsx|rs)$/.test(e.name)) out.push(full)
  }
}

/**
 * Drops `//` line comments (`///`, `//!` too) and block comments. A string literal is copied through, so a quoted
 * identifier still counts and a URL in a string does not start a comment. Good enough for `.ts`, `.tsx` and `.rs`
 * for a whole-word scan; a lifetime or a char literal that holds a quote is handled for Rust.
 */
function stripComments(src: string): string {
  const out: string[] = []
  const n = src.length
  let i = 0
  while (i < n) {
    const c = src.charAt(i)
    const next = src.charAt(i + 1)
    if (c === '/' && next === '/') {
      while (i < n && src.charAt(i) !== '\n') i++
      continue
    }
    if (c === '/' && next === '*') {
      i += 2
      while (i < n && !(src.charAt(i) === '*' && src.charAt(i + 1) === '/')) i++
      i += 2
      continue
    }
    if (c === '"' || c === '`') {
      let j = i + 1
      while (j < n && src.charAt(j) !== c) j += src.charAt(j) === '\\' ? 2 : 1
      out.push(src.slice(i, j + 1))
      i = j + 1
      continue
    }
    if (c === "'") {
      // A TS string, a Rust char literal or a lifetime: a literal closes on the same line, a lifetime does not.
      const lit = /^'(?:\\.[^'\n]*|[^\\'\n]*)'/.exec(src.slice(i, i + 4096))
      if (lit) {
        out.push(lit[0])
        i += lit[0].length
        continue
      }
    }
    out.push(c)
    i++
  }
  return out.join('')
}

const wholeWord = (word: string): RegExp => new RegExp(`\\b${word}\\b`)

describe('steam library port complete (Phase 89 delete gate)', () => {
  const files: string[] = []
  for (const d of SCAN_DIRS) walk(join(ROOT, d), files)
  const rel = (f: string): string => relative(ROOT, f).split('\\').join('/')
  const scanned = files.filter((f) => !EXEMPT.includes(rel(f)))

  it.each(DELETED)('%s stays deleted', (p) => {
    expect(existsSync(join(ROOT, p))).toBe(false)
  })

  it('no identifier of the deleted event path remains in code (comments stripped)', () => {
    const hits: string[] = []
    for (const f of scanned) {
      const code = stripComments(readFileSync(f, 'utf8'))
      for (const word of FORBIDDEN) {
        if (wholeWord(word).test(code)) hits.push(`${rel(f)}: ${word}`)
      }
    }
    expect(hits).toEqual([])
  })

  it('no sidecar code outside a test calls a scoped-forbidden name (comments stripped)', () => {
    const hits: string[] = []
    for (const f of scanned) {
      const path = rel(f)
      const code = stripComments(readFileSync(f, 'utf8'))
      for (const { word, applies } of SCOPED_FORBIDDEN) {
        if (applies(path) && wholeWord(word).test(code)) {
          hits.push(`${path}: ${word}`)
        }
      }
    }
    expect(hits).toEqual([])
  })

  it('no converted module writes the library store or the mirror directly (89-16)', () => {
    const hits: string[] = []
    for (const p of CONVERTED_FILES) {
      expect(existsSync(join(ROOT, p))).toBe(true)
      const code = stripComments(readFileSync(join(ROOT, p), 'utf8'))
      if (DIRECT_LIBRARY_WRITE.test(code)) hits.push(p)
    }
    expect(hits).toEqual([])
  })

  it('no non-test file under src/ writes the Steam library, steamLibraryStore or steamSyncStore (89-19)', () => {
    const hits: string[] = []
    for (const f of scanned) {
      const path = rel(f)
      if (!inRepoWriteScope(path)) continue
      for (const hit of repoWriteHits(
        path,
        stripComments(readFileSync(f, 'utf8'))
      )) {
        hits.push(`${path}: ${hit}`)
      }
    }
    expect(hits).toEqual([])
  })

  it('the repo-wide rule can fail: each write is caught, and a read, a comment, a test, another runner and the recorder are not', () => {
    const steamFile = `${STEAM_DIR}library/x.ts`
    for (const [path, write, expected] of [
      [steamFile, "deps.stores.steam.steamLibraryStore.set('games', [])", 1],
      [steamFile, "steamSyncStore.set('syncedAt', 1)", 1],
      [
        'src/backend/other.ts',
        'deps.steamSession.libraryState.library.clear()',
        1
      ],
      [steamFile, 'library.delete(appId)', 1],
      [steamFile, 'const { steamLibraryStore } = deps.stores.steam', 0],
      [steamFile, "steamLibraryStore.get('games', [])", 0],
      [steamFile, 'deps.steamSession.libraryState.library.get(appId)', 0],
      // another runner's own map named `library` is outside the alias pattern
      ['src/backend/storeManagers/gog/library.ts', 'library.set(a, b)', 0]
    ] as const) {
      expect({
        path,
        write,
        hits: repoWriteHits(path, stripComments(write)).length
      }).toEqual({ path, write, hits: expected })
    }
    expect(
      repoWriteHits(
        steamFile,
        stripComments('// steamLibraryStore.set("games", [])\nconst x = 1')
      )
    ).toEqual([])
    expect(inRepoWriteScope(`${STEAM_DIR}__tests__/x.test.ts`)).toBe(false)
    expect(
      inRepoWriteScope('src/backend/testUtils/steamLibOracle/harness.ts')
    ).toBe(false)
    expect(inRepoWriteScope(`${STEAM_DIR}library/x.ts`)).toBe(true)
    expect(inRepoWriteScope('src-tauri/src/steamlib_dispatch.rs')).toBe(false)
  })

  it('the per-file rule can fail: a store write and a mirror write are caught, a read and a comment are not', () => {
    for (const writes of [
      "deps.stores.steam.steamLibraryStore.set('games', [])",
      'deps.steamSession.libraryState.library.set(appId, entry)',
      'library.delete(appId)',
      'this.deps.steamSession.libraryState.library\n  .clear()'
    ]) {
      expect(DIRECT_LIBRARY_WRITE.test(stripComments(writes))).toBe(true)
    }
    for (const fine of [
      "deps.stores.steam.steamLibraryStore.get('games', [])",
      'deps.steamSession.libraryState.library.get(appId)',
      '// library.set(appId, entry) was the old writer\nconst x = 1',
      'steamlibResume(deps, appId, { op: "clear" })'
    ]) {
      expect(DIRECT_LIBRARY_WRITE.test(stripComments(fine))).toBe(false)
    }
  })

  it('the scoped rule applies to sidecar code only: a test, the common types and Rust are outside it', () => {
    const applies = (path: string): boolean =>
      SCOPED_FORBIDDEN.every((r) => r.applies(path))
    expect(applies('src/backend/storeManagers/steam/library/x.ts')).toBe(true)
    expect(applies('src/backend/storeManagers/steam/__tests__/x.test.ts')).toBe(
      false
    )
    expect(applies('src/common/types/sidecarTransport.ts')).toBe(false)
    expect(applies('src-tauri/crates/gamelib-steamlib/src/reconcile.rs')).toBe(
      false
    )
  })

  it('the two deleted store names are forbidden in src/backend and nowhere else: the renderer store and a test are outside it (89-20)', () => {
    const rules = SCOPED_FORBIDDEN.filter(
      (r) => r.word === 'steamLibraryStore' || r.word === 'steamSyncStore'
    )
    expect(rules.map((r) => r.word)).toEqual([
      'steamLibraryStore',
      'steamSyncStore'
    ])
    for (const rule of rules) {
      expect(rule.applies('src/backend/storeManagers/steam/games.ts')).toBe(
        true
      )
      expect(rule.applies('src/frontend/helpers/stores.ts')).toBe(false)
      expect(
        rule.applies('src/backend/storeManagers/steam/__tests__/x.test.ts')
      ).toBe(false)
    }
    expect(
      wholeWord('steamLibraryStore').test(
        stripComments("deps.stores.steam.steamLibraryStore.get('games', [])")
      )
    ).toBe(true)
    expect(
      wholeWord('steamLibraryStore').test(
        stripComments('// steamLibraryStore was deleted\nconst x = 1')
      )
    ).toBe(false)
  })

  it('every exemption exists, so a rename cannot hide a file from the scan', () => {
    for (const p of EXEMPT) expect(existsSync(join(ROOT, p))).toBe(true)
  })

  it.each(KEPT)('%s is kept', (p) => {
    expect(existsSync(join(ROOT, p))).toBe(true)
  })

  it('the scan can fail: an identifier in code is caught, in a comment is not, in a string is', () => {
    const code = 'const f = registerSteamPollEventFlows\nlet o: Outbox'
    const comment =
      '// steamPollStateEvent was removed in 89-15\n/* PollAckReply */\n//! AckReply'
    const quoted = "ipc.handle('steamPollStateEvent', h)"
    for (const word of ['registerSteamPollEventFlows', 'Outbox']) {
      expect(wholeWord(word).test(stripComments(code))).toBe(true)
    }
    for (const word of ['steamPollStateEvent', 'PollAckReply', 'AckReply']) {
      expect(wholeWord(word).test(stripComments(comment))).toBe(false)
    }
    expect(wholeWord('steamPollStateEvent').test(stripComments(quoted))).toBe(
      true
    )
  })

  it('whole words only: the dialog ack and a longer name are not the old event path', () => {
    for (const lookalike of [
      'DIALOG_ACK_TIMEOUT_MS',
      'DisplayAckReply',
      'OutboxRow',
      'PollAckReplyKind',
      'MAX_STATE_EVENT_INVOKE_BOUND'
    ]) {
      expect(FORBIDDEN.some((w) => wholeWord(w).test(lookalike))).toBe(false)
    }
  })

  it('anti-vacuity: the walk scanned a real tree', () => {
    assertAtOrAboveFloor(
      'steamLibPortComplete files',
      scanned.length,
      SCANNED_FILES_FLOOR
    )
    expect(scanned.length).toBeGreaterThanOrEqual(SCANNED_FILES_FLOOR)
    for (const d of SCAN_DIRS) {
      expect(scanned.some((f) => rel(f).startsWith(`${d}/`))).toBe(true)
    }
  })

  it('empty-input (D-05): an empty directory walks no files and fails the scan floor', () => {
    const dir = mkdtempSync(join(tmpdir(), 'steamlib-port-complete-'))
    try {
      const found: string[] = []
      walk(dir, found)
      expect(found).toHaveLength(0)
      expect(() =>
        assertAtOrAboveFloor(
          'steamLibPortComplete files',
          found.length,
          SCANNED_FILES_FLOOR
        )
      ).toThrow(/steamLibPortComplete files/)
    } finally {
      rmSync(dir, { recursive: true, force: true })
    }
  })
})

/**
 * The D-25 census (89-21): CONTEXT's "Modules that move" list, one disposition per file. The last Phase 89 plan leaves no
 * TS state owner for a ported module, and this table is what proves it. It fails when a listed file comes back after
 * being deleted, goes missing without being marked deleted, changes disposition, or a new file appears beside them,
 * without this table changing in the same commit.
 *
 * - `deleted`: the file is gone for good (SC2, SC4, D-30).
 * - `survivor`: a poll control or session join table that stays only because a Phase 90 TS caller needs it (D-30). Each
 *   names its row(s) in `steamLibShimSchedule.test.ts`'s SCHEDULE, which carry the phase that deletes it; the poll
 *   controls are deleted by the phase of their last TS caller (90.2, 95, 98, 101; D-07, re-checked by 90.2-14).
 * - `phase90-helper`: a non-state helper kept for Phase 90's Steam services, with its reason. It must not hold a
 *   module-level `Map`, `Set` or `WeakMap` (a state owner in disguise).
 */
type CensusDisposition =
  | { disposition: 'deleted' }
  | { disposition: 'survivor'; rows: readonly string[] }
  | { disposition: 'phase90-helper'; reason: string }

const LIB = 'src/backend/storeManagers/steam/library'
const STEAM = 'src/backend/storeManagers/steam'

const CENSUS: Readonly<Record<string, CensusDisposition>> = {
  // Deleted: the event path and the local-library restore (the owner's `restoreLocal` reconcile, 89-17).
  [`${LIB}/localLibrary.ts`]: { disposition: 'deleted' },
  'src/backend/sidecar/steamPollEventRegistration.ts': {
    disposition: 'deleted'
  },
  // Deleted in 90-18: the Refresh is Rust's (`gamelib-steamsvc`), so its TS orchestration and the Mac Steam path flag go.
  [`${LIB}/rustRefresh.ts`]: { disposition: 'deleted' },
  [`${LIB}/refresh.ts`]: { disposition: 'deleted' },
  // D-30 poll controls: the polls run in Rust; these start, stop and read them for Phase 90 TS callers.
  // 90.2-14 (H7): `isDelegatedInstallPolling` is split out of this file's `startInstallPolling` row into its own row
  // (gamedetails/dispatch.ts kill(), 98). 90.2-25: `startInstallPolling` is deleted with its last caller, the install
  // route shell, so the file carries one row.
  [`${LIB}/installPolling.ts`]: {
    disposition: 'survivor',
    rows: ['isDelegatedInstallPolling']
  },
  // 90.1-24 (2026-12-04): `startUninstallPolling` is deleted with its last caller (`gameUninstall.ts`); what is left is
  // `pollUninstallOnce`, one tick through the owner's `steamlibUninstallObserve` shim (its row, 96, is the shim's).
  [`${LIB}/uninstallPolling.ts`]: {
    disposition: 'phase90-helper',
    reason:
      "pollUninstallOnce: one uninstall tick through the owner's steamlib_uninstall_observe shim; no TS poll state"
  },
  // 98.2-20 (2026-12-20): `readRunningAppId` is deleted with moveNative.ts, its last caller.
  [`${LIB}/runningPoll.ts`]: {
    disposition: 'phase90-helper',
    reason:
      "the on-demand running-app reads over Rust's probe, for the router's uninstall guards; no TS poll state"
  },
  [`${STEAM}/pollRust/rustSteamPoll.ts`]: {
    disposition: 'survivor',
    rows: ['invokeSteamPoll']
  },
  // D-26 join tables: which installs and launches are in flight in this process.
  [`${STEAM}/gameSessionState.ts`]: {
    disposition: 'survivor',
    rows: ['nativeInstallsInFlight']
  },
  // Non-state helpers kept for Phase 90's Steam services. None holds a module-level collection.
  [`${LIB}/acfState.ts`]: {
    disposition: 'phase90-helper',
    reason:
      'reads ACF state and enumerates or removes install copies for the Phase 90 install and uninstall services; no library state'
  },
  [`${LIB}/index.ts`]: {
    disposition: 'phase90-helper',
    reason:
      'SteamLibraryManager, the LibraryManager facade the Phase 90 Steam services replace; every write goes through a shim'
  },
  // Deleted in 90.1-22: the resume is Rust's (`steaminstall_resume`, gamelib-steaminstall resume.rs).
  [`${LIB}/resume.ts`]: { disposition: 'deleted' },
  [`${LIB}/installRoot.ts`]: {
    disposition: 'phase90-helper',
    reason:
      'install-root and bottle-root path helpers for the Phase 90 install services'
  },
  [`${LIB}/macArch.ts`]: {
    disposition: 'phase90-helper',
    reason:
      'the i386 prompt and the ground-truth probe, which call the owner through steamlibMacArch; the prompt is Phase 90 TS'
  },
  [`${LIB}/installedMap.ts`]: {
    disposition: 'phase90-helper',
    reason:
      'pure builders of installed maps from ACF reads, called by the Phase 90 services'
  },
  // Deleted in 90.1-26: the resume breadcrumb is Rust's (gamelib-steaminstall resume.rs and cancel_delete.rs).
  [`${LIB}/resumeBreadcrumbs.ts`]: { disposition: 'deleted' },
  [`${LIB}/acfUpdateState.ts`]: {
    disposition: 'phase90-helper',
    reason: 'pure ACF update-field readers for the Phase 90 update service'
  },
  [`${LIB}/manifestFlags.ts`]: {
    disposition: 'phase90-helper',
    reason: 'pure manifest StateFlags readers for the Phase 90 install services'
  },
  // Deleted in 90.1-26: the detection pass is Rust's (`steaminstall_detect_updates`, gamelib-steaminstall).
  [`${STEAM}/updateDetection.ts`]: { disposition: 'deleted' },
  [`${STEAM}/state.ts`]: {
    disposition: 'phase90-helper',
    reason:
      "holds the read-only library mirror and the metadata fetch limiter (D-05); the library itself is the owner's"
  },
  [`${STEAM}/pollRust/steamPollTypes.ts`]: {
    disposition: 'phase90-helper',
    reason: 'types of the poll channels the surviving poll controls send'
  }
}

/**
 * Files beside the census in the two directories it walks that CONTEXT's list does not name. A file in either directory
 * is a census row or one of these, so a new file cannot appear unclassified.
 */
const ADJACENT: Readonly<Record<string, string>> = {
  [`${LIB}/installStop.ts`]: 'stops an install; no library state'
}

/** The directories whose every non-test `.ts` file is a census row or `ADJACENT`. */
const CENSUS_DIRS = [LIB, `${STEAM}/pollRust`]

/**
 * The poll controls D-30 keeps for TS callers: schedule row -> its file and the phase that deletes it. D-30 named
 * Phase 90; Phase 90's D-07 re-scheduled each row to the phase of its last TS caller (90-03, P-12).
 * `startUninstallPolling` (90.1) is deleted with its last caller (90.1-24, 2026-12-04). 90.2-14's census (D-07)
 * re-checked the rest: `startInstallPolling` stays 90.2 (its one caller, installRouteShell.ts, dies in 90.2; 90.2-25
 * deleted both); `isDelegatedInstallPolling` is split into its own row at 98 (gamedetails/dispatch.ts kill()); `readRunningAppId`
 * moved to 101 (moveNative.ts, ruling 7) and is deleted with it (98.2-20); `invokeSteamPoll` moves to 101 (95-04, D-06: runningPoll.ts, never retired early).
 */
const D30_POLL_CONTROLS: Readonly<
  Record<string, { file: string; deletedBy: number }>
> = {
  // 98-03 (2026-12-18): 98 -> 98.3, `gamedetails/dispatch.ts` kill() is the Steam Stop channel (D-13).
  isDelegatedInstallPolling: {
    file: `${LIB}/installPolling.ts`,
    deletedBy: 98.3
  },
  invokeSteamPoll: {
    file: `${STEAM}/pollRust/rustSteamPoll.ts`,
    deletedBy: 101
  }
}

const SCHEDULE_TEST = 'src/backend/__tests__/steamLibShimSchedule.test.ts'

interface ScheduleRowFact {
  name: string
  file: string
  deletedBy: number | undefined
}

/**
 * The (name, file, deletedBy) of every row of `SCHEDULE` in the schedule test's source, read with the TypeScript parser:
 * the test file cannot be imported (importing it would run its suites), and its rows name files through top-level string
 * constants and template literals, which this resolves.
 */
function scheduleRowFacts(source: string): ScheduleRowFact[] {
  const sf = ts.createSourceFile(
    'schedule.ts',
    source,
    ts.ScriptTarget.Latest,
    true
  )
  const consts = new Map<string, string>()
  const evalString = (node: ts.Node | undefined): string | undefined => {
    if (!node) return undefined
    if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) {
      return node.text
    }
    if (ts.isIdentifier(node)) return consts.get(node.text)
    if (ts.isTemplateExpression(node)) {
      let out = node.head.text
      for (const span of node.templateSpans) {
        const v = evalString(span.expression)
        if (v === undefined) return undefined
        out += v + span.literal.text
      }
      return out
    }
    return undefined
  }
  let rows: ts.ArrayLiteralExpression | undefined
  for (const stmt of sf.statements) {
    if (!ts.isVariableStatement(stmt)) continue
    for (const decl of stmt.declarationList.declarations) {
      if (!ts.isIdentifier(decl.name) || !decl.initializer) continue
      if (decl.name.text === 'SCHEDULE') {
        if (ts.isArrayLiteralExpression(decl.initializer)) {
          rows = decl.initializer
        }
        continue
      }
      const v = evalString(decl.initializer)
      if (v !== undefined) consts.set(decl.name.text, v)
    }
  }
  if (!rows) return []
  const facts: ScheduleRowFact[] = []
  for (const el of rows.elements) {
    if (!ts.isObjectLiteralExpression(el)) continue
    const fact: ScheduleRowFact = {
      name: '',
      file: '',
      deletedBy: undefined
    }
    for (const prop of el.properties) {
      if (!ts.isPropertyAssignment(prop) || !ts.isIdentifier(prop.name)) {
        continue
      }
      if (prop.name.text === 'name')
        fact.name = evalString(prop.initializer) ?? ''
      if (prop.name.text === 'file')
        fact.file = evalString(prop.initializer) ?? ''
      if (
        prop.name.text === 'deletedBy' &&
        ts.isNumericLiteral(prop.initializer)
      ) {
        fact.deletedBy = Number(prop.initializer.text)
      }
    }
    facts.push(fact)
  }
  return facts
}

const STATE_CONSTRUCTORS = new Set(['Map', 'Set', 'WeakMap', 'WeakSet'])

/** The names of module-level `Map`, `Set`, `WeakMap` or `WeakSet` bindings in `source` (a state owner in disguise). */
function moduleLevelCollections(source: string): string[] {
  const sf = ts.createSourceFile('m.ts', source, ts.ScriptTarget.Latest, true)
  const hits: string[] = []
  for (const stmt of sf.statements) {
    if (!ts.isVariableStatement(stmt)) continue
    for (const decl of stmt.declarationList.declarations) {
      let init: ts.Expression | undefined = decl.initializer
      while (
        init &&
        (ts.isParenthesizedExpression(init) ||
          ts.isAsExpression(init) ||
          ts.isNonNullExpression(init))
      ) {
        init = init.expression
      }
      if (
        init &&
        ts.isNewExpression(init) &&
        ts.isIdentifier(init.expression) &&
        STATE_CONSTRUCTORS.has(init.expression.text)
      ) {
        hits.push(decl.name.getText(sf))
      }
    }
  }
  return hits
}

/** The member names of `interface <name>` in `source`, in order. */
function interfaceMembers(source: string, name: string): string[] {
  const sf = ts.createSourceFile('i.ts', source, ts.ScriptTarget.Latest, true)
  for (const stmt of sf.statements) {
    if (ts.isInterfaceDeclaration(stmt) && stmt.name.text === name) {
      return stmt.members.map((m) => m.name?.getText(sf) ?? '')
    }
  }
  return []
}

describe('D-25 census (89-21): no TS state owner is left for a ported module', () => {
  const read = (p: string): string => readFileSync(join(ROOT, p), 'utf8')
  const facts = scheduleRowFacts(read(SCHEDULE_TEST))

  it.each(Object.entries(CENSUS))('%s: its disposition holds', (path, spec) => {
    const exists = existsSync(join(ROOT, path))
    if (spec.disposition === 'deleted') {
      expect({ path, exists }).toEqual({ path, exists: false })
      return
    }
    expect({ path, exists }).toEqual({ path, exists: true })
    if (spec.disposition === 'survivor') {
      expect(spec.rows.length).toBeGreaterThan(0)
      for (const name of spec.rows) {
        expect({
          name,
          scheduled: facts.some((f) => f.name === name && f.file === path)
        }).toEqual({ name, scheduled: true })
      }
    } else {
      expect(spec.reason.length).toBeGreaterThan(0)
      expect({ path, collections: moduleLevelCollections(read(path)) }).toEqual(
        {
          path,
          collections: []
        }
      )
    }
  })

  it("the census has one row per module in CONTEXT's list (21), and each is a known disposition", () => {
    expect(Object.keys(CENSUS)).toHaveLength(21)
    for (const spec of Object.values(CENSUS)) {
      expect(['deleted', 'survivor', 'phase90-helper']).toContain(
        spec.disposition
      )
    }
  })

  it('every non-test file in the two census directories is a census row or adjacent, and every adjacent file exists', () => {
    const found: string[] = []
    for (const dir of CENSUS_DIRS) {
      for (const e of readdirSync(join(ROOT, dir), { withFileTypes: true })) {
        if (e.isFile() && /\.tsx?$/.test(e.name)) found.push(`${dir}/${e.name}`)
      }
    }
    const known = new Set([...Object.keys(CENSUS), ...Object.keys(ADJACENT)])
    expect(found.filter((f) => !known.has(f))).toEqual([])
    for (const f of Object.keys(ADJACENT)) {
      expect({ f, exists: existsSync(join(ROOT, f)) }).toEqual({
        f,
        exists: true
      })
      expect({ f, collections: moduleLevelCollections(read(f)) }).toEqual({
        f,
        collections: []
      })
    }
  })

  it("D-30: each of the two surviving poll controls (two files) is a survivor whose schedule row is deleted by the phase of its last TS caller (Phase 90's D-07, re-checked 90.2-14)", () => {
    // 90.2-25: 4 -> 3, startInstallPolling deleted with the install route shell.
    // 98.2-20 (2026-12-20): 3 -> 2, `readRunningAppId` is deleted with moveNative.ts.
    expect(Object.keys(D30_POLL_CONTROLS)).toHaveLength(2)
    const files = new Set(Object.values(D30_POLL_CONTROLS).map((c) => c.file))
    expect(files.size).toBe(2)
    for (const [name, { file, deletedBy }] of Object.entries(
      D30_POLL_CONTROLS
    )) {
      expect({ file, disposition: CENSUS[file]?.disposition }).toEqual({
        file,
        disposition: 'survivor'
      })
      const row = facts.find((f) => f.name === name && f.file === file)
      expect({ file, name, deletedBy: row?.deletedBy }).toEqual({
        file,
        name,
        deletedBy
      })
    }
    // Every row a poll-control file carries is a pinned poll control, so a row added beside one cannot go unpinned.
    for (const file of files) {
      const spec = CENSUS[file]
      const rows = spec?.disposition === 'survivor' ? spec.rows : []
      expect({
        file,
        rows: [...rows].sort()
      }).toEqual({
        file,
        rows: Object.entries(D30_POLL_CONTROLS)
          .filter(([, c]) => c.file === file)
          .map(([n]) => n)
          .sort()
      })
    }
  })

  it('every schedule row in a census survivor file is named by its census row, so a survivor cannot hide an unlisted row', () => {
    for (const [path, spec] of Object.entries(CENSUS)) {
      if (spec.disposition !== 'survivor') continue
      const scheduled = facts.filter((f) => f.file === path).map((f) => f.name)
      expect({ path, scheduled: [...scheduled].sort() }).toEqual({
        path,
        scheduled: [...spec.rows].sort()
      })
    }
  })

  it('D-05: SteamLibraryState has exactly the library mirror, the dedup set and the two slot methods', () => {
    expect(
      interfaceMembers(read(`${STEAM}/state.ts`), 'SteamLibraryState')
    ).toEqual([
      'library',
      'pendingFetches',
      'acquireMetadataSlot',
      'releaseMetadataSlot'
    ])
  })

  it('the schedule reader can fail: it resolves a constant and a template file, and reads deletedBy', () => {
    const rows = scheduleRowFacts(
      [
        "const DIR = 'a/b'",
        'const F = `${DIR}/c.ts`',
        'const SCHEDULE = [',
        "  { name: 'x', file: F, deletedBy: 90 },",
        "  { name: 'y', file: `${DIR}/d.ts`, deletedBy: 96 },",
        "  { name: 'z', file: 'e.ts' }",
        ']'
      ].join('\n')
    )
    expect(rows).toEqual([
      { name: 'x', file: 'a/b/c.ts', deletedBy: 90 },
      { name: 'y', file: 'a/b/d.ts', deletedBy: 96 },
      { name: 'z', file: 'e.ts', deletedBy: undefined }
    ])
    // anti-vacuity: the reader found the real schedule (26 rows at 89-21; 25 since 90-18 deleted the `steamlibApplyRefresh`
    // row with its one caller). Never lower except by deleting a row with its last caller. 25 -> 21 at 90.1-26
    // (2026-12-04): steamlibResume, steamlibUpdateNeedsPics, steamlibUpdateObserve and steamlibUpdateSetEstimate left with
    // their last callers (library/resumeBreadcrumbs.ts, updateDetection.ts). 21 -> 20 at 95-20 (2026-12-08):
    // steamlibBridgeUninstalled left with its last caller (uninstallBridge.ts's retired shared-bottle branch, G-95-3).
    // 20 -> 19 at 95.2-16 (2026-12-09): steamlibBridgeInstalled left with its last caller (markBridgeGameInstalled, deleted
    // with the install cutover). 19 -> 18 at 95.3-18 (2026-12-10): steamlibUpdateInvalidate left with its last caller
    // (updateBridge.ts, deleted in 95.3-17). 18 -> 17 at 96.2-22 (2026-12-11): the `bridgeLaunchBottles` member left with its
    // last reader and writer (the Rust session registry replaced it).
    // 17 -> 16 at 97.3-13 (2026-12-15): the `bottleSettles` member left with the launch gate's early cancel.
    // 16 -> 14 at 97.3-17 (2026-12-15): steamlibBridgeRunningSet and steamlibBridgeRunningClear left with their channel.
    // 14 -> 13 at the 97.3 review (CR-61): the `bridgeLaunchesInFlight` member left with its last reader.
    // 13 -> 11 at 98.2-20 (2026-12-20): the `steamlibReconcile` and `readRunningAppId` rows left with the TS move.
    // 11 -> 10 at 98.2-22 (2026-12-20): the `getLastKnownSteamUpdateState` row left with the TS auto-update marker.
    expect(facts.length).toBeGreaterThanOrEqual(10)
  })

  it('the state-owner detector can fail: a module-level Map or Set is caught, a closure one and a type are not', () => {
    expect(
      moduleLevelCollections(
        'const a = new Map<string, number>()\nexport let b: Set<string> = new Set()\nconst c = new WeakMap() as WeakMap<object, number>'
      )
    ).toEqual(['a', 'b', 'c'])
    expect(
      moduleLevelCollections(
        'export function f() { const m = new Map(); return m }\ntype T = Map<string, number>\nconst d = [1]'
      )
    ).toEqual([])
  })
})
