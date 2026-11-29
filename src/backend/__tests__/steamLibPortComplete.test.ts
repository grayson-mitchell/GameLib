/**
 * Phase 89 delete gate (89-15, SC2, SC4, D-27): the Steam library's state events are applied in Rust, in process, by
 * `StateSink for Owner`, and the sidecar reads the library as a mirror of the owner. The Phase 80 `steamPollStateEvent`
 * handler, its registration, its ack and its outbox are gone for good. Fails if a deleted file comes back or an
 * identifier of the old event path returns in code.
 *
 * Later Phase 89 plans (89-16 to 89-19, 89-20; 89-18 adds the session oracle and the native in-flight push) extend DELETED and FORBIDDEN as each converts or deletes its TS. 89-16
 * adds the resume oracle and the install-start breadcrumb self-heal (now the owner's boot reconcile), and the
 * per-file rule below: a converted module never writes the library store or the mirror's transitional writers. The
 * event path's fixtures stay: `golden/poll_events` and the poll timelines are replayed by Rust, and the TS oracle that
 * recorded them is deleted with the handler it drove.
 */
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync } from 'fs'
import { tmpdir } from 'os'
import { join, relative } from 'path'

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
  'src/backend/__tests__/oracle/steamLibSession.oracle.test.ts'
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
  'steampoll_native_in_flight'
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
    }
  ]

/**
 * The modules whose writers became shims over the owner (89-16, 89-17): none writes the library store or the mirror's
 * transitional `set`, `delete` or `clear` any more. 89-19 adds the Mac arch modules; 89-20 removes the transitional
 * writers themselves.
 */
const CONVERTED_FILES = [
  'src/backend/storeManagers/steam/library/resumeBreadcrumbs.ts',
  'src/backend/storeManagers/steam/library/resume.ts',
  'src/backend/storeManagers/steam/library/uninstallPolling.ts',
  'src/backend/storeManagers/steam/bridgeInstallState.ts',
  'src/backend/storeManagers/steam/gameInstallDepot.ts',
  'src/backend/storeManagers/steam/gameInstallBridge.ts',
  'src/backend/storeManagers/steam/gameUninstall.ts',
  'src/backend/storeManagers/steam/gameInstall.ts',
  'src/backend/storeManagers/steam/removeAllCopies.ts',
  'src/backend/storeManagers/steam/cancelDelete.ts',
  'src/backend/storeManagers/steam/queueHeadRevalidation.ts',
  'src/backend/storeManagers/steam/mirror/libraryShims.ts',
  // 89-17: the Refresh apply, the enrichment, the focus and boot reconcile, restore-local and the map fill.
  'src/backend/storeManagers/steam/library/rustRefresh.ts',
  'src/backend/storeManagers/steam/library/refresh.ts',
  'src/backend/storeManagers/steam/library/installReconcile.ts',
  'src/backend/storeManagers/steam/library/index.ts',
  'src/backend/storeManagers/steam/gameMetadata.ts',
  'src/backend/storeManagers/steam/games.ts',
  'src/backend/storeManagers/steam/moveNative.ts',
  'src/backend/sidecar/steamFlowRegistration.ts'
]

/** A write to the persisted library store, or to the library mirror through its transitional `set`, `delete`, `clear`. */
const DIRECT_LIBRARY_WRITE =
  /\bsteamLibraryStore\s*\.\s*set\b|\blibrary\s*\.\s*(?:set|delete|clear)\s*\(/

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
  'src-tauri/crates/gamelib-steamlib/tests/golden_reconcile.rs'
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
