/**
 * The poll-event oracle (89-01, D-17, D-25): how the TypeScript state-event handler applies each
 * `steamPollStateEvent`, recorded before any Rust owner code exists.
 *
 * The handler under test is the real one: `registerSteamPollEventFlows` installs the
 * `steamPollStateEvent` handle on a capturing `ipc.handle`, and a case calls that handle with the
 * event, exactly as the sidecar's inbound dispatch does. What a step records is everything the
 * handler leaves behind (D-17, 80 IN-05):
 *   - `entryAfter`   the library entry for the event's app after the event (or `null`),
 *   - `emits`        the ordered `sendFrontendMessage` calls (and the `promptI386Recovery` dialog,
 *                    recorded as an event, never shown),
 *   - `reply`        the handler reply's `title`, `macArchCheck` and `bridgeAuthoritative`; the
 *                    `applied` flag is never asserted (80 IN-05),
 *   - `rust`         the scripted Rust requests the handler made, with their replies,
 *   - `files`        `store_cache/steam_library.json`, `steam_sync.json` and `steam_metadata.json`
 *                    after the step (parsed), and `fileSha256` (the digest of the exact bytes).
 *
 * The case list is data: write mode builds it from the Phase 80 corpus (the `state` records of the
 * 31 expected-ts streams, deduplicated, and the 13 edge events of `state-events.json`) plus the
 * hand-named variants below, and materialises it into `golden/poll_events/cases.json`. Compare mode
 * reads `cases.json` and never the corpus, so 89-14 and 89-15 can delete corpus files without
 * changing this slice.
 *
 * `GAMELIB_WRITE_STEAMLIB_GOLDEN=1` writes the goldens (TS only, never from Rust); the default
 * compares. A wrong-looking recorded behaviour is recorded as it is and listed as a D-20 candidate
 * in the plan's SUMMARY; it is never fixed inside a golden diff.
 */
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from 'fs'
import { join } from 'path'
import type { AppSettings } from 'common/types'
import type { SteamGameInfo } from 'common/types/steam'
import type { SteamPollStateEvent } from 'common/types/ipc/sidecarInternal'
import {
  RUST_KNOWNFIX_REPORT_DETECTED,
  RUST_STEAMPOLL_ADOPTION_UNWATCH
} from 'common/types/sidecarTransport'
import type { ManagerDeps } from 'backend/services/types'
import type { SteamMetadataCacheEntry } from 'backend/storeManagers/steam/stores'
import {
  registerSteamPollEventFlows,
  type PollAckReply
} from 'backend/sidecar/steamPollEventRegistration'
import {
  GATE_TAGS,
  GOLDEN_ROOT,
  PINNED_NOW_MS,
  assertManifest,
  expectEmptyCasesToFail,
  normalisePaths,
  plain,
  recordFiles,
  seedSteamLibraryState,
  steamLibGoldenMode,
  syncManifest,
  withSteamLibOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type OraclePlatform,
  type SteamLibSeed
} from 'backend/testUtils/steamLibOracle/harness'

const SLICE = 'poll_events'

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
export const POLL_EVENTS_FLOOR = 62

const EIGHT_KINDS = [
  'adoptionState',
  'bridgeUninstalled',
  'forcedWindowsViaBottleCleared',
  'installIncomplete',
  'installed',
  'macArchVerdict',
  'uninstalled',
  'updateDone'
] as const

/** One case: a seed, the Rust replies it scripts, and the events it applies in order. */
interface PollCase {
  id: string
  /** The 90-CONTEXT D-12 gate item the case localises, or `none` (D-14). */
  tag: GateTag
  seed: SteamLibSeed
  platform?: OraclePlatform
  /** Global settings the case runs with (`shareDetectedFixes`, which gates the known-fix report). */
  settings?: Partial<AppSettings>
  /** Scripted Rust replies by channel; the two the handler can reach are always scripted. */
  rust?: Record<string, unknown>
  events: SteamPollStateEvent[]
}

// ---------------------------------------------------------------------------------------------
// The case list
// ---------------------------------------------------------------------------------------------

type PollEvent = SteamPollStateEvent
type Source = 'native' | 'bottle' | 'bridge'

const APP = '1000'
/** An app on the bridge allowlist, so `isBridgeAuthoritativeForInstallState` can answer true. */
const BRIDGE_APP = '206060'

const INSTALL_PATH: Record<Source, string> = {
  native: '/fake/steam/steamapps/common/TestGame',
  bottle: '/fake/bottle/steamapps/common/TestGame',
  bridge: '/fake/bridge/steamapps/common/TestGame'
}

/** A library entry as the Steam library holds it before the event: owned, not installed. */
function owned(
  appId: string,
  overrides: Partial<SteamGameInfo> = {}
): SteamGameInfo {
  return {
    runner: 'steam',
    app_name: appId,
    title: `Test Game ${appId}`,
    art_cover: '',
    art_square: '',
    is_installed: false,
    install: {},
    canRunOffline: false,
    ...overrides
  }
}

/** An installed entry whose install came from `source`. */
function installed(appId: string, source: Source = 'native'): SteamGameInfo {
  return owned(appId, {
    is_installed: true,
    install: {
      install_path: INSTALL_PATH[source],
      install_size: '1 MiB',
      platform: source === 'native' ? 'Mac' : 'Windows',
      version: '100'
    }
  })
}

function meta(
  extra: Partial<SteamMetadataCacheEntry> = {}
): SteamMetadataCacheEntry {
  return { art_cover: '', art_square: '', extra: { reqs: [] }, ...extra }
}

function seedWith(
  entry: SteamGameInfo | null,
  extra: Partial<SteamLibSeed> = {}
): SteamLibSeed {
  return {
    library: entry ? [entry] : [],
    syncedAt: PINNED_NOW_MS,
    ...extra
  }
}

/** A pending Mac Steam adoption record, as `PendingAdoptionRecord` holds one. */
const PENDING_ADOPTION = {
  steamPid: 4242,
  manifestPath: '/fake/steam/steamapps/appmanifest_1000.acf',
  baseline: { mtimeMs: 1, content: 'baseline' },
  recordedAt: 1
}

const ev = <E extends PollEvent>(event: E): E => event

const INSTALLED_NATIVE = ev({
  kind: 'installed',
  appId: APP,
  seq: 1,
  source: 'native',
  installPath: INSTALL_PATH.native,
  sizeOnDisk: '1048576',
  buildid: '100'
} as const)

/** The D-12 gate item a kind localises (D-14); `none` where no gate item reaches it. */
function tagFor(event: PollEvent): GateTag {
  switch (event.kind) {
    case 'installed':
    case 'uninstalled':
      return 'refresh-during-install'
    case 'installIncomplete':
      return 'crash-boot-reconcile'
    case 'updateDone':
      return 'update-badge'
    case 'adoptionState':
      return 'mac-steam-managed'
    case 'bridgeUninstalled':
    case 'forcedWindowsViaBottleCleared':
    case 'macArchVerdict':
      return 'none'
  }
}

/** The seed a corpus event of that kind is replayed over: the state its handler acts on. */
function seedFor(event: PollEvent): SteamLibSeed {
  const id = event.appId
  switch (event.kind) {
    case 'installed':
    case 'macArchVerdict':
      return seedWith(owned(id))
    case 'uninstalled':
      return seedWith(installed(id, event.source))
    case 'installIncomplete':
    case 'updateDone':
    case 'bridgeUninstalled':
      return seedWith(installed(id))
    case 'forcedWindowsViaBottleCleared':
      return seedWith(installed(id), {
        metadata: { [id]: meta({ forcedWindowsViaBottle: true }) }
      })
    case 'adoptionState':
      return seedWith(installed(id), {
        pendingAdoption: { [id]: PENDING_ADOPTION }
      })
  }
}

function caseOf(
  id: string,
  events: PollEvent[],
  seed: SteamLibSeed,
  extra: Partial<Pick<PollCase, 'tag' | 'platform' | 'rust' | 'settings'>> = {}
): PollCase {
  return {
    id: `poll_events--${id}`,
    tag: extra.tag ?? tagFor(events[0] as PollEvent),
    seed,
    ...(extra.platform ? { platform: extra.platform } : {}),
    ...(extra.rust ? { rust: extra.rust } : {}),
    ...(extra.settings ? { settings: extra.settings } : {}),
    events
  }
}

// ── the Phase 80 corpus (write mode only) ────────────────────────────────────────────────────

const CORPUS_DIR = join(
  __dirname,
  '..',
  '..',
  '..',
  '..',
  'src-tauri',
  'crates',
  'gamelib-steampoll',
  'tests',
  'fixtures'
)

function corpusSlug(event: PollEvent): string {
  switch (event.kind) {
    case 'installed':
      return `installed-${event.source}-corpus`
    case 'uninstalled':
      return `uninstalled-${event.source}-${
        event.survivor ? `survivor-${event.survivor.source}` : 'no-survivor'
      }-corpus`
    case 'updateDone':
      return `updateDone-${event.completed ? 'completed' : 'not-completed'}-corpus`
    case 'macArchVerdict':
      return `macArchVerdict-${event.verdict}-corpus`
    case 'adoptionState':
      return `adoptionState-${event.adopted ? 'adopted' : 'not-adopted'}-corpus`
    default:
      return `${event.kind}-corpus`
  }
}

/** Every distinct `state` record of the 31 expected-ts streams, `seq` set to 1, in file order. */
function corpusEvents(): PollEvent[] {
  const dir = join(CORPUS_DIR, 'expected-ts')
  const seen = new Map<string, PollEvent>()
  for (const name of readdirSync(dir).sort()) {
    const records = JSON.parse(readFileSync(join(dir, name), 'utf8')) as {
      state?: PollEvent
    }[]
    for (const record of records) {
      if (!record.state) continue
      const { seq: _seq, ...rest } = record.state as PollEvent & {
        seq?: number
      }
      const key = JSON.stringify(rest)
      if (!seen.has(key)) seen.set(key, { ...rest, seq: 1 } as PollEvent)
    }
  }
  return [...seen.values()]
}

/** The names of the 13 edge events of `state-events.json`, in file order. */
const EDGE_NAMES = [
  'installed-max-appid-max-seq',
  'installed-4200-char-path-empty-size-null-buildid',
  'installed-non-numeric-size-64-char-buildid',
  'installIncomplete',
  'updateDone-completed',
  'uninstalled-native-no-survivor',
  'uninstalled-native-survivor-4200-char-path',
  'bridgeUninstalled',
  'forcedWindowsViaBottleCleared',
  'macArchVerdict-32',
  'macArchVerdict-64',
  'adoptionState-adopted',
  'adoptionState-not-adopted-signed-in-unknown'
] as const

function edgeCases(): PollCase[] {
  const events = JSON.parse(
    readFileSync(join(CORPUS_DIR, 'state-events.json'), 'utf8')
  ) as PollEvent[]
  if (events.length !== EDGE_NAMES.length) {
    throw new Error(
      `state-events.json holds ${events.length} events, this oracle names ${EDGE_NAMES.length}`
    )
  }
  return events.map((event, i) =>
    caseOf(
      `edge-${String(i + 1).padStart(2, '0')}-${EDGE_NAMES[i]}`,
      [event],
      seedFor(event)
    )
  )
}

// ── the hand-named variants ──────────────────────────────────────────────────────────────────

function variantCases(): PollCase[] {
  const installedEvent = (patch: Record<string, unknown> = {}): PollEvent =>
    ({ ...INSTALLED_NATIVE, ...patch }) as PollEvent
  const uninstalledEvent = (
    appId: string,
    source: Source,
    survivor: Source | null
  ): PollEvent =>
    ({
      kind: 'uninstalled',
      appId,
      seq: 1,
      source,
      survivor: survivor
        ? {
            source: survivor,
            installPath: INSTALL_PATH[survivor],
            sizeOnDisk: '2097152',
            buildid: '200'
          }
        : null
    }) as PollEvent
  const verdict = (v: '32' | '64', appId = APP): PollEvent => ({
    kind: 'macArchVerdict',
    appId,
    seq: 1,
    verdict: v
  })
  const adoption = (adopted: boolean, signedIn: boolean | null): PollEvent => ({
    kind: 'adoptionState',
    appId: APP,
    seq: 1,
    adopted,
    signedIn
  })
  const bare = (
    kind:
      | 'bridgeUninstalled'
      | 'forcedWindowsViaBottleCleared'
      | 'installIncomplete'
  ) => ({ kind, appId: APP, seq: 1 }) as PollEvent
  const update = (completed: boolean): PollEvent => ({
    kind: 'updateDone',
    appId: APP,
    seq: 1,
    completed
  })
  const bridgeAuthoritative = {
    metadata: {
      [BRIDGE_APP]: meta({ platformsCaptured: true, is_mac_native: false })
    }
  }

  return [
    // The tracer: an owned entry becomes installed and is pushed.
    caseOf(
      'installed-native-existing-entry',
      [INSTALLED_NATIVE],
      seedWith(owned(APP)),
      { tag: 'none' }
    ),
    // installed: no entry (never fabricate), an install over an install, buildid forms, hosts.
    caseOf('installed-native-no-entry', [installedEvent()], seedWith(null)),
    caseOf(
      'installed-native-over-installed-entry',
      [installedEvent({ buildid: '300', sizeOnDisk: '5368709120' })],
      seedWith(installed(APP, 'bottle'))
    ),
    caseOf(
      'installed-native-buildid-zero',
      [installedEvent({ buildid: '0' })],
      seedWith(owned(APP))
    ),
    caseOf(
      'installed-native-buildid-absent',
      [
        {
          kind: 'installed',
          appId: APP,
          seq: 1,
          source: 'native',
          installPath: INSTALL_PATH.native,
          sizeOnDisk: '1048576'
        }
      ],
      seedWith(owned(APP))
    ),
    caseOf(
      'installed-native-mac-arch-verified',
      [installedEvent()],
      seedWith(owned(APP), {
        metadata: {
          [APP]: meta({
            mac_arch: '64',
            mac_arch_source: 'macho',
            mac_arch_verified: true
          })
        }
      })
    ),
    caseOf(
      'installed-native-mac-arch-known-fix-32',
      [installedEvent()],
      seedWith(owned(APP), {
        metadata: {
          [APP]: meta({ mac_arch: '32', mac_arch_source: 'known-fix' })
        }
      })
    ),
    caseOf(
      'installed-native-mac-arch-macho-32',
      [installedEvent()],
      seedWith(owned(APP), {
        metadata: { [APP]: meta({ mac_arch: '32', mac_arch_source: 'macho' }) }
      })
    ),
    caseOf(
      'installed-native-linux-host',
      [installedEvent()],
      seedWith(owned(APP)),
      { platform: 'linux' }
    ),
    // Idempotency (STM-01 probe "runs twice"): the same event, applied twice, a second push.
    caseOf(
      'installed-applied-twice',
      [installedEvent({ seq: 1 }), installedEvent({ seq: 2 })],
      seedWith(owned(APP))
    ),
    // The seq guard: an older event after a newer one is consumed without a state change.
    caseOf(
      'installed-stale-seq',
      [
        installedEvent({ seq: 5 }),
        installedEvent({
          seq: 3,
          installPath: '/fake/other/steamapps/common/Other'
        })
      ],
      seedWith(owned(APP))
    ),
    caseOf(
      'lifecycle-installed-incomplete-installed-uninstalled',
      [
        installedEvent({ seq: 1 }),
        { ...bare('installIncomplete'), seq: 2 } as PollEvent,
        installedEvent({ seq: 3, sizeOnDisk: '2097152' }),
        { ...uninstalledEvent(APP, 'native', null), seq: 4 } as PollEvent
      ],
      seedWith(owned(APP)),
      { tag: 'refresh-during-install' }
    ),
    // uninstalled: no entry; each source with and without a surviving copy; bridge authoritative.
    caseOf(
      'uninstalled-native-no-entry',
      [uninstalledEvent(APP, 'native', null)],
      seedWith(null)
    ),
    caseOf(
      'uninstalled-bridge-no-survivor',
      [uninstalledEvent(APP, 'bridge', null)],
      seedWith(installed(APP, 'bridge'))
    ),
    caseOf(
      'uninstalled-bridge-survivor-native',
      [uninstalledEvent(APP, 'bridge', 'native')],
      seedWith(installed(APP, 'bridge'))
    ),
    caseOf(
      'uninstalled-bottle-survivor-native',
      [uninstalledEvent(APP, 'bottle', 'native')],
      seedWith(installed(APP, 'bottle'))
    ),
    caseOf(
      'uninstalled-native-survivor-bridge-no-entry',
      [uninstalledEvent(APP, 'native', 'bridge')],
      seedWith(null)
    ),
    caseOf(
      'uninstalled-bridge-authoritative',
      [uninstalledEvent(BRIDGE_APP, 'bridge', null)],
      seedWith(installed(BRIDGE_APP, 'bridge'), bridgeAuthoritative),
      { tag: 'mac-steam-managed' }
    ),
    // installIncomplete: no entry, an entry that was never installed.
    caseOf(
      'installIncomplete-no-entry',
      [bare('installIncomplete')],
      seedWith(null)
    ),
    caseOf(
      'installIncomplete-not-installed-entry',
      [bare('installIncomplete')],
      seedWith(owned(APP))
    ),
    // updateDone: no entry.
    caseOf('updateDone-completed-no-entry', [update(true)], seedWith(null)),
    // bridgeUninstalled: no entry (the status update still goes out).
    caseOf(
      'bridgeUninstalled-no-entry',
      [bare('bridgeUninstalled')],
      seedWith(null)
    ),
    // forcedWindowsViaBottleCleared: the flag false, no metadata entry, a bridge-authoritative app.
    caseOf(
      'forcedWindowsViaBottleCleared-flag-false',
      [bare('forcedWindowsViaBottleCleared')],
      seedWith(installed(APP), {
        metadata: { [APP]: meta({ forcedWindowsViaBottle: false }) }
      })
    ),
    caseOf(
      'forcedWindowsViaBottleCleared-no-metadata-entry',
      [bare('forcedWindowsViaBottleCleared')],
      seedWith(installed(APP))
    ),
    caseOf(
      'forcedWindowsViaBottleCleared-bridge-authoritative',
      [
        {
          ...bare('forcedWindowsViaBottleCleared'),
          appId: BRIDGE_APP
        } as PollEvent
      ],
      seedWith(installed(BRIDGE_APP), {
        metadata: {
          [BRIDGE_APP]: meta({
            platformsCaptured: true,
            is_mac_native: false,
            forcedWindowsViaBottle: true
          })
        }
      }),
      { tag: 'mac-steam-managed' }
    ),
    // macArchVerdict: 32 and 64 with no metadata entry, a known-fix 32 entry, a verified entry,
    // no library entry, and with the known-fix report enabled.
    caseOf(
      'macArchVerdict-64-no-metadata-entry',
      [verdict('64')],
      seedWith(owned(APP))
    ),
    caseOf(
      'macArchVerdict-64-contradicts-known-fix-32',
      [verdict('64')],
      seedWith(installed(APP), {
        metadata: {
          [APP]: meta({ mac_arch: '32', mac_arch_source: 'known-fix' })
        }
      })
    ),
    caseOf(
      'macArchVerdict-32-over-known-fix-32',
      [verdict('32')],
      seedWith(installed(APP), {
        metadata: {
          [APP]: meta({ mac_arch: '32', mac_arch_source: 'known-fix' })
        }
      })
    ),
    caseOf(
      'macArchVerdict-32-already-verified',
      [verdict('32')],
      seedWith(installed(APP), {
        metadata: {
          [APP]: meta({
            mac_arch: '64',
            mac_arch_source: 'macho',
            mac_arch_verified: true
          })
        }
      })
    ),
    caseOf(
      'macArchVerdict-32-no-library-entry',
      [verdict('32')],
      seedWith(null)
    ),
    caseOf(
      'macArchVerdict-32-report-enabled',
      [verdict('32')],
      seedWith(installed(APP)),
      { settings: { shareDetectedFixes: true } }
    ),
    caseOf(
      'macArchVerdict-64-contradiction-report-enabled',
      [verdict('64')],
      seedWith(installed(APP), {
        metadata: {
          [APP]: meta({ mac_arch: '32', mac_arch_source: 'known-fix' })
        }
      }),
      { settings: { shareDetectedFixes: true } }
    ),
    // adoptionState: adopted, and not adopted with each signed-in reading, with and without a record.
    caseOf(
      'adoptionState-adopted-no-pending-record',
      [adoption(true, true)],
      seedWith(installed(APP))
    ),
    caseOf(
      'adoptionState-not-adopted-signed-in-true',
      [adoption(false, true)],
      seedWith(installed(APP), { pendingAdoption: { [APP]: PENDING_ADOPTION } })
    ),
    caseOf(
      'adoptionState-not-adopted-signed-in-false',
      [adoption(false, false)],
      seedWith(installed(APP), { pendingAdoption: { [APP]: PENDING_ADOPTION } })
    ),
    caseOf(
      'adoptionState-not-adopted-signed-in-null',
      [adoption(false, null)],
      seedWith(installed(APP), { pendingAdoption: { [APP]: PENDING_ADOPTION } })
    ),
    caseOf(
      'adoptionState-not-adopted-no-pending-record',
      [adoption(false, true)],
      seedWith(installed(APP))
    )
  ]
}

function buildCases(): PollCase[] {
  const corpus = corpusEvents().map((event) =>
    caseOf(corpusSlug(event), [event], seedFor(event))
  )
  const all = [...corpus, ...edgeCases(), ...variantCases()]
  const ids = all.map((c) => c.id)
  if (new Set(ids).size !== ids.length) {
    const dupes = ids.filter((id, i) => ids.indexOf(id) !== i)
    throw new Error(`duplicate case ids: ${dupes.join(', ')}`)
  }
  return all.sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0))
}

// ---------------------------------------------------------------------------------------------
// The case list on disk
// ---------------------------------------------------------------------------------------------

const SLICE_DIR = join(GOLDEN_ROOT, SLICE)
const CASES_FILE = join(SLICE_DIR, 'cases.json')

const json = (value: unknown): string => `${JSON.stringify(value, null, 2)}\n`

function readCases(): PollCase[] {
  return JSON.parse(readFileSync(CASES_FILE, 'utf8')) as PollCase[]
}

const MODE = steamLibGoldenMode()
const CASES: PollCase[] = MODE === 'write' ? buildCases() : readCases()

// ---------------------------------------------------------------------------------------------
// Running a case
// ---------------------------------------------------------------------------------------------

type Handle = (ev: SteamPollStateEvent) => Promise<PollAckReply>

/** Installs the real handler on a capturing registry and returns the function it registered. */
function captureHandle(deps: ManagerDeps): Handle {
  let captured:
    | ((event: unknown, ...args: unknown[]) => Promise<PollAckReply>)
    | undefined
  registerSteamPollEventFlows({
    ipc: {
      handle: ((channel: string, fn: typeof captured) => {
        if (channel !== 'steamPollStateEvent') {
          throw new Error(`unexpected channel registered: ${channel}`)
        }
        captured = fn
      }) as never
    },
    manager: () => deps
  })
  if (!captured) throw new Error('steamPollStateEvent was never registered')
  const handle = captured
  return (ev) => handle(null, ev)
}

/** Lets the handler's fire-and-forget work (a known-fix report, a dialog) run to its first await. */
async function settle(): Promise<void> {
  for (let i = 0; i < 5; i++) {
    await new Promise<void>((resolve) => setImmediate(resolve))
  }
}

async function runCase(c: PollCase): Promise<unknown> {
  return withSteamLibOracleProfile(
    async (p) => {
      seedSteamLibraryState(p.deps, c.seed)
      p.scriptRust(RUST_KNOWNFIX_REPORT_DETECTED, null)
      p.scriptRust(RUST_STEAMPOLL_ADOPTION_UNWATCH, null)
      for (const [channel, reply] of Object.entries(c.rust ?? {})) {
        p.scriptRust(channel, reply)
      }
      p.takeRecorded()
      const handle = captureHandle(p.deps)
      const steps: unknown[] = []
      for (const ev of c.events) {
        const reply = await handle(ev)
        await settle()
        const { emits, rust } = p.takeRecorded()
        steps.push({
          input: ev,
          entryAfter:
            plain(p.deps.steamSession.libraryState.library.get(ev.appId)) ??
            null,
          emits,
          reply: plain({
            title: reply.title,
            macArchCheck: reply.macArchCheck,
            bridgeAuthoritative: reply.bridgeAuthoritative
          }),
          rust,
          ...recordFiles(p.userData)
        })
      }
      return normalisePaths({ tag: c.tag, seed: c.seed, steps }, p.home)
    },
    { platform: c.platform, settings: c.settings }
  )
}

// ---------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------

describe('steam poll events oracle', () => {
  beforeAll(() => {
    if (MODE !== 'write') return
    mkdirSync(SLICE_DIR, { recursive: true })
    writeFileSync(CASES_FILE, json(CASES))
  })

  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    writeOrCompareGolden(SLICE, c.id, await runCase(c), MODE)
  })

  it('has a case list at or above the floor, one golden per case, and a manifest that agrees', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(SLICE, ids, POLL_EVENTS_FLOOR, MODE)
    assertManifest(SLICE, ids, POLL_EVENTS_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(SLICE, POLL_EVENTS_FLOOR)
  })

  it('tags every case with a D-12 gate item or none', () => {
    for (const c of CASES) expect(GATE_TAGS).toContain(c.tag)
  })

  it('covers the eight event kinds', () => {
    const kinds = new Set(CASES.flatMap((c) => c.events.map((e) => e.kind)))
    expect([...kinds].sort()).toEqual([...EIGHT_KINDS])
  })

  it('applies the same installed event twice to byte-identical files, with a second push', async () => {
    const c = CASES.find((x) => x.id === 'poll_events--installed-applied-twice')
    expect(c).toBeDefined()
    const recorded = (await runCase(c as PollCase)) as {
      steps: {
        entryAfter: unknown
        emits: { channel: string }[]
        fileSha256: unknown
        files: { steam_library: unknown }
      }[]
    }
    expect(recorded.steps).toHaveLength(2)
    const [first, second] = recorded.steps as [
      (typeof recorded.steps)[number],
      (typeof recorded.steps)[number]
    ]
    expect(second.entryAfter).toEqual(first.entryAfter)
    expect(second.fileSha256).toEqual(first.fileSha256)
    expect(second.files.steam_library).toEqual(first.files.steam_library)
    for (const step of recorded.steps) {
      expect(step.emits.map((e) => e.channel)).toEqual(['pushGameToLibrary'])
    }
  })
})
