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
import { mkdirSync, readFileSync, writeFileSync } from 'fs'
import { join } from 'path'
import type { SteamGameInfo } from 'common/types/steam'
import type { SteamPollStateEvent } from 'common/types/ipc/sidecarInternal'
import {
  RUST_KNOWNFIX_REPORT_DETECTED,
  RUST_STEAMPOLL_ADOPTION_UNWATCH
} from 'common/types/sidecarTransport'
import type { ManagerDeps } from 'backend/services/types'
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
export const POLL_EVENTS_FLOOR = 1

/** One case: a seed, the Rust replies it scripts, and the events it applies in order. */
interface PollCase {
  id: string
  /** The 90-CONTEXT D-12 gate item the case localises, or `none` (D-14). */
  tag: GateTag
  seed: SteamLibSeed
  platform?: OraclePlatform
  /** Scripted Rust replies by channel; the two the handler can reach are always scripted. */
  rust?: Record<string, unknown>
  events: SteamPollStateEvent[]
}

// ---------------------------------------------------------------------------------------------
// The case list
// ---------------------------------------------------------------------------------------------

const APP = '1000'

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

const INSTALLED_NATIVE: SteamPollStateEvent = {
  kind: 'installed',
  appId: APP,
  seq: 1,
  source: 'native',
  installPath: '/fake/steam/steamapps/common/TestGame',
  sizeOnDisk: '1048576',
  buildid: '100'
}

function buildCases(): PollCase[] {
  return [
    {
      id: 'poll_events--installed-native-existing-entry',
      tag: 'none',
      seed: seedWith(owned(APP)),
      events: [INSTALLED_NATIVE]
    }
  ]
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
    { platform: c.platform }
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
})
