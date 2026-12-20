/**
 * 98-13 (T-98-38, T-98-39): the rustInvoke orphan census. Every `RUST_*` channel constant exported by
 * `sidecarTransport.ts` is a way for the sidecar to reach a Rust arm, so one with no TypeScript caller left is attack
 * surface and dead wire (the `RUST_INFO_RECENT_ADD` / `RUST_INFO_UMU_GET` shape the 98 cutover found).
 *
 * A constant is live when non-test TypeScript under `src` outside the files that only declare it
 * (`common/types/sidecarTransport.ts`, `common/types/ipc/rustInvoke.ts`, `backend/sidecar/sidecarRpc.ts`,
 * `backend/storeManagers/steam/pollRust/steamPollTypes.ts`) names it, or names its wire string (the steam
 * poll and scan clients type their ops by the literal). Test files, `testUtils` and comments do not count. A constant
 * with no such reference is an orphan and must either be retired or listed in `ORPHANS_OWNED_LATER` with the sub-phase
 * whose TypeScript still has to go before the channel can, and why. A listed entry whose constant has a caller again, or
 * no longer exists, fails too, so the list cannot go stale.
 */
import { readdirSync, readFileSync } from 'fs'
import { join, relative } from 'path'

const SRC = join(__dirname, '..', '..')
const TRANSPORT = join(SRC, 'common', 'types', 'sidecarTransport.ts')

/**
 * The files that only declare the constants: the transport, the zod arg schemas, and the sidecar RPC, which names a
 * channel only in its `UNBOUNDED_RUST_CHANNELS` and `LONG_RUST_CHANNELS` timeout lists. A reference there is not a caller.
 * 98.3-12: `steamPollTypes.ts` joins them. Its `STEAMPOLL_OPS` mirrors the Rust op list wire string by wire string, so it
 * kept every `steampoll_*` channel looking called, sender or not.
 */
const DECLARING_FILES = new Set([
  'common/types/sidecarTransport.ts',
  'common/types/ipc/rustInvoke.ts',
  'backend/sidecar/sidecarRpc.ts',
  'backend/storeManagers/steam/pollRust/steamPollTypes.ts'
])

type Owner = '98.3' | '98.4' | '98.5'

const owned = (
  owner: Owner,
  why: string,
  names: readonly string[]
): Record<string, { owner: Owner; why: string }> =>
  Object.fromEntries(names.map((n) => [n, { owner, why }]))

/**
 * Orphaned channels a later sub-phase retires with the TypeScript it still has to delete. Each names the sub-phase and why
 * the channel outlives 98. Every one had no TypeScript sender before 98-13 ran (the Phase 98 plans' own orphans, and the three
 * `RUST_INFO_*` of the folded todo, were retired there), so none is a way for the sidecar to reach Rust that it uses; the arms
 * stay until the owner deletes the family's remaining TypeScript or, at the latest, 98.5 removes the sidecar and with it every
 * `rustInvoke` channel.
 */
const ORPHANS_OWNED_LATER: Record<string, { owner: Owner; why: string }> = {
  // The hand-off deletion and its 14 channels of the folded todo `2026-12-17-phase-93-download-queue-live-checks` (no TS
  // sender after 93-22), plus the steaminstall ops the native install path replaced.
  ...owned(
    '98.3',
    'bridge hand-off and install channels (93-22 left no sender): retired with the hand-off code 98.3 deletes',
    [
      'RUST_STEAMINSTALL_UPDATE_PROMPT_PLAN',
      'RUST_STEAMINSTALL_UPDATE_PROMPT_ANSWER',
      'RUST_STEAMLAUNCH_ROUTE',
      'RUST_GOG_REDIST_QUEUE_ELEMENT',
      'RUST_STEAMINSTALL_DELETE_CANCELLED',
      'RUST_STEAMINSTALL_QUEUE_HEAD_INSTALLED',
      'RUST_KNOWNFIX_FETCH_REMOTE',
      'RUST_GOG_INSTALL',
      'RUST_GOG_UPDATE',
      'RUST_GOG_APPLY_MAC_ARCH',
      'RUST_LEGENDARY_INSTALL',
      'RUST_LEGENDARY_UPDATE',
      'RUST_NILE_INSTALL',
      'RUST_NILE_UPDATE',
      'RUST_STEAMINSTALL_HANDOFF',
      'RUST_STEAMINSTALL_PRESCREEN',
      'RUST_STEAMINSTALL_READ_ACF_INSTALLDIR',
      'RUST_STEAMINSTALL_RESUME',
      'RUST_STEAMINSTALL_UNINSTALL_NATIVE',
      'RUST_STEAMINSTALL_UPDATE_NATIVE'
    ]
  ),
  // 98.3-03 (2026-12-21): the pre-install size and the remove-all-copies sweep are native channels that call both in
  // process, so neither wire has a TypeScript sender left.
  ...owned(
    '98.3',
    'the Steam install-size and remove-all-copies channels went native (98.3-03): retired by 98.3-15',
    ['RUST_STEAMBRIDGE_REMOVE_ALL_COPIES', 'RUST_STEAMCM_STORE_APPDETAILS']
  ),
  // 98.3-08 (2026-12-21): Verify is the native `repair` channel, answered in process by `game_control_native`, so the TS
  // repair surface and the maintenance driver are deleted and none of these five wires has a TypeScript sender.
  ...owned(
    '98.3',
    'TS verify deleted 98.3-08; the native `repair` channel runs it in process',
    [
      'RUST_STEAMINSTALL_VALIDATE',
      'RUST_STEAMBRIDGE_VERIFY',
      'RUST_LEGENDARY_REPAIR',
      'RUST_GOG_REPAIR',
      'RUST_NILE_REPAIR'
    ]
  ),
  // 98.3-07 (2026-12-21): the download queue runs bridge updates in the shell (`orchestrate::run_update`), so the
  // router's update member, its route shim and the update driver are deleted and neither wire has a TypeScript sender.
  ...owned(
    '98.3',
    'the queue runs Steam updates in the shell (98.3-07): retired by 98.3-15',
    ['RUST_STEAMBRIDGE_UPDATE', 'RUST_STEAMLAUNCH_UPDATE']
  ),
  // 98.3-10 (2026-12-21): Stop is the native `kill` channel, run in process by `game_control_native`, so the routers' stop(),
  // the Stop shims and the TS wine shutdown are deleted and none of these eight wires has a TypeScript sender.
  ...owned(
    '98.3',
    'TS Stop deleted 98.3-10; the native `kill` channel runs it in process: retired by 98.3-15',
    [
      'RUST_STEAMLAUNCH_STOP',
      'RUST_STEAMBRIDGE_SESSION_STOP',
      'RUST_ENGINE_BOTTLE_KILL_WINESERVER',
      'RUST_ENGINE_LAUNCH_SETTINGS_GET',
      'RUST_LAUNCH_TRACKED_KILL',
      'RUST_NILE_STOP',
      'RUST_NILE_STOP_GAME',
      'RUST_SIDELOAD_STOP'
    ]
  ),
  // 98.3-12 (2026-12-21): the TS 32-bit recovery is deleted (the offer is the shell's). It was the last sender of the
  // recovery uninstall (retired here too), of the Mach-O probe and, with the TS known-fix seed, of the library owner's
  // Mac arch wire.
  ...owned(
    '98.3',
    'TS 32-bit recovery deleted 98.3-12; the shell runs the offer: retired by 98.3-15',
    ['RUST_STEAMPOLL_MAC_ARCH_VERDICT', 'RUST_STEAMLIB_MAC_ARCH']
  ),
  // 98.3-13 (2026-12-21): the TS bridge install route is deleted (the router's install and forceUninstall, the install
  // route, the bridge driver, the flight and what only they reached), so none of these seventeen wires has a TypeScript
  // sender.
  ...owned(
    '98.3',
    'TS bridge install route deleted 98.3-13; the shell orchestrates the run in process: retired by 98.3-15',
    [
      'RUST_STEAMLAUNCH_INSTALL',
      'RUST_STEAMINSTALL_CANCEL',
      'RUST_STEAMBRIDGE_INSTALL',
      'RUST_STEAMBRIDGE_INSTALL_FINISH',
      'RUST_STEAMBRIDGE_BOTTLE_PROVISION',
      'RUST_STEAMBRIDGE_BOTTLE_PROVISION_CANCEL',
      'RUST_STEAMBRIDGE_BOTTLE_DISCARD',
      'RUST_STEAMBRIDGE_DRM_PREFETCH',
      'RUST_STEAMBRIDGE_SESSION_PHASE',
      'RUST_STEAMBRIDGE_BRIDGE_BOTTLE_SETTINGS',
      'RUST_ENGINE_BOTTLE_PREPARE',
      'RUST_ENGINE_DECIDE_LAUNCH',
      'RUST_ENGINE_DECIDE_CREATION',
      'RUST_ENGINE_FALLBACK_ENSURE',
      'RUST_ENGINE_CANCEL',
      'RUST_STEAMLIB_INSTALL_CLEAR',
      'RUST_STEAMLIB_UNINSTALL_OBSERVE'
    ]
  ),
  // 98.3-14 (2026-12-21): the lease side of the session shim is deleted (`acquireAuthenticated` had no caller after 98.3-13), and
  // with it `leaseClient.ts` (the sender of the six lease-bound CM ops, which the `steamCmTypes.ts` type mirror had hidden) and
  // the `steamsvcSessionAcquire` shim, so none of these seven wires has a TypeScript sender.
  ...owned(
    '98.3',
    'TS Steam session lease deleted 98.3-14; no TypeScript takes a lease: retired by 98.3-15',
    [
      'RUST_STEAMSVC_SESSION_ACQUIRE',
      'RUST_STEAMCM_PRODUCT_INFO',
      'RUST_STEAMCM_DEPOT_KEY',
      'RUST_STEAMCM_MANIFEST_REQUEST_CODE',
      'RUST_STEAMCM_CONTENT_SERVERS',
      'RUST_STEAMCM_SESSION_RELEASE',
      'RUST_STEAMCM_STORE_ENRICH'
    ]
  ),
  // No sender before Phase 98 and no owner's TypeScript left to wait for: 98.5 removes the sidecar, which ends the wire.
  ...owned(
    '98.5',
    'no sender before Phase 98: nothing waits on it, and removing the sidecar (98.5) ends the rustInvoke wire',
    [
      'RUST_HUMBLE_ACTION_OPEN',
      'RUST_HUMBLE_ACTION_POST',
      'RUST_HUMBLE_ACTION_CLOSE',
      'RUST_INFO_WIKI_GET',
      'RUST_STEAMLIB_APPLY_ENRICHMENT',
      'RUST_STEAMLIB_INSTALL_SET',
      'RUST_STEAM_WINDOW_RAISE'
    ]
  ),
  // 98.3-12 (2026-12-21): the poll ops that had no sender before Phase 98 either, unseen until `steamPollTypes.ts`
  // stopped counting as a caller.
  ...owned(
    '98.5',
    'no sender before Phase 98, hidden by the STEAMPOLL_OPS mirror: removing the sidecar (98.5) ends the rustInvoke wire',
    [
      'RUST_STEAMPOLL_BREADCRUMB_INSTALLED_ON_DISK',
      'RUST_STEAMPOLL_ADOPTION_READ',
      'RUST_STEAMPOLL_ADOPTION_UNWATCH',
      'RUST_STEAMPOLL_ADOPTION_WATCH',
      'RUST_STEAMPOLL_BRIDGE_FINALIZED',
      'RUST_STEAMPOLL_HOLD_DISCARD',
      'RUST_STEAMPOLL_HOLD_DRAIN',
      'RUST_STEAMPOLL_INSTALL_CANCEL_DELEGATED',
      'RUST_STEAMPOLL_INSTALL_START',
      'RUST_STEAMPOLL_RUNNING_HOLD',
      'RUST_STEAMPOLL_RUNNING_LAST_APP_ID',
      'RUST_STEAMPOLL_RUNNING_RELEASE',
      'RUST_STEAMPOLL_RUNNING_START',
      'RUST_STEAMPOLL_RUNNING_STOP',
      'RUST_STEAMPOLL_STATUS',
      'RUST_STEAMPOLL_UNINSTALL_START',
      'RUST_STEAMPOLL_UNINSTALL_STOP'
    ]
  )
}

interface Channel {
  name: string
  wire: string
}

/** The one `RUST_` export that names no channel: the `kind` tag of a sidecar frame. */
const NOT_A_CHANNEL = new Set(['RUST_INVOKE_KIND'])

/** The channel constants (`export const RUST_X = 'wire' as const`, on one line or two) in the transport's text. */
function channelConstants(transportText: string): Channel[] {
  return [
    ...transportText.matchAll(
      /^export const (RUST_[A-Z0-9_]+) =\s*'([^']+)' as const/gm
    )
  ]
    .map((m) => ({ name: m[1] as string, wire: m[2] as string }))
    .filter((c) => !NOT_A_CHANNEL.has(c.name))
}

/** Text with block comments, whole-line comments and trailing `//` comments blanked (line count kept). */
function withoutComments(text: string): string {
  return text
    .replace(/\/\*[\s\S]*?\*\//g, (m) => m.replace(/[^\n]/g, ' '))
    .split('\n')
    .map((line) =>
      line.trimStart().startsWith('//')
        ? ''
        : line.replace(/\s\/\/[^'"`]*$/, '')
    )
    .join('\n')
}

/** The channels no text in `sources` names (by constant or by wire string). */
function findOrphans(
  channels: readonly Channel[],
  sources: readonly string[]
): string[] {
  return channels
    .filter(
      ({ name, wire }) =>
        !sources.some(
          (text) =>
            new RegExp(`\\b${name}\\b`).test(text) ||
            text.includes(`'${wire}'`) ||
            text.includes(`"${wire}"`)
        )
    )
    .map((c) => c.name)
}

/** The orphans with no `owned` entry: what the census fails on. */
function ownerless(
  orphans: readonly string[],
  owned: Readonly<Record<string, unknown>>
): string[] {
  return orphans.filter((n) => !(n in owned))
}

/** The `owned` entries that name no channel, or a channel that has a caller again: a stale allow-list. */
function staleEntries(
  owned: Readonly<Record<string, unknown>>,
  channels: readonly Channel[],
  orphans: readonly string[]
): string[] {
  const names = new Set(channels.map((c) => c.name))
  return Object.keys(owned).filter((n) => !names.has(n) || !orphans.includes(n))
}

function productionSources(): string[] {
  const out: string[] = []
  const walk = (dir: string) => {
    for (const e of readdirSync(dir, { withFileTypes: true })) {
      const p = join(dir, e.name)
      const rel = relative(SRC, p).split('\\').join('/')
      if (e.isDirectory()) {
        if (e.name !== 'node_modules' && e.name !== '__tests__') walk(p)
      } else if (
        /\.(ts|tsx|cts|mts|js|cjs|mjs)$/.test(e.name) &&
        !/\.(test|spec)\./.test(e.name) &&
        !rel.startsWith('backend/testUtils/') &&
        !DECLARING_FILES.has(rel)
      ) {
        out.push(withoutComments(readFileSync(p, 'utf8')))
      }
    }
  }
  walk(SRC)
  return out
}

describe('rustInvoke orphan census (98-13)', () => {
  const channels = channelConstants(readFileSync(TRANSPORT, 'utf8'))
  const sources = productionSources()
  const orphans = findOrphans(channels, sources)

  it('anti-vacuity: the transport declares channels and the source walk reads files', () => {
    // 98.1-15 (2026-12-19): 250 -> 247, three shortcut channels retired; the census reads 248.
    // 98.1-16 (2026-12-19): 247 -> 245, `wine_valid` and `wine_discover_crossover` retired; the census reads 246.
    // 98.2-02 (2026-12-19): 245 -> 233, twelve launch-path channels retired; the census reads 234.
    // 98.2-02 (2026-12-19): 233 -> 226, seven more retired (library, known-fix, runner call); the census reads 227.
    // 98.2-04 (2026-12-19): 226 -> 223, three Steam game-page action channels retired; the census reads 224.
    // 98.2-04: 223 -> 222, the GOG achievement clear retired; the census reads 223.
    // 98.2-10 (2026-12-19): 222 -> 223, app_uninstall added; the census reads 224.
    // 98.2-11 (2026-12-19): 223 -> 210, the twelve uninstall channels and the notice-sequence
    // channel retired; the census reads 211.
    // 98.2-13 (2026-12-19): 210 -> 202, the eight channels the TS import left unsent retired; the census reads 203.
    // 98.2-16 (2026-12-20): 202 -> 196, the six refresh channels retired; the census reads 197.
    // 98.2-20 (2026-12-20): 196 -> 190, the move, Steam helper and Steam reconcile channels retired; the census reads 191.
    // 98.2-22 (2026-12-20): 190 -> 186, the four update-list channels retired; the census reads 187.
    // 98.2-23 (2026-12-20): 186 -> 182, the four clear-cache channels retired; the census reads 183.
    // 98.3-07 (2026-12-21): 182 -> 181, downloads_run_settled retired; the census reads 182.
    // 98.3-12 (2026-12-21): 181 -> 180, app_uninstall retired; the census reads 181.
    expect(channels.length).toBeGreaterThan(180)
    expect(sources.length).toBeGreaterThan(500)
  })

  it('every channel constant has a non-test caller or an ORPHANS_OWNED_LATER entry', () => {
    // An orphan with no owner: retire the channel (constant, schema, unbounded entry, shell arm) or list it with its sub-phase.
    expect({
      ownerless: ownerless(orphans, ORPHANS_OWNED_LATER)
    }).toEqual({ ownerless: [] })
  })

  it('no ORPHANS_OWNED_LATER entry is stale: each names an existing constant that still has no caller', () => {
    const stale = staleEntries(ORPHANS_OWNED_LATER, channels, orphans)
    expect(stale).toEqual([])
  })

  it('every entry names its sub-phase and a reason', () => {
    for (const [name, { owner, why }] of Object.entries(ORPHANS_OWNED_LATER)) {
      expect({ name, owner: /^98\.[3-5]$/.test(owner) }).toEqual({
        name,
        owner: true
      })
      expect({ name, why: why.trim().length > 10 }).toEqual({
        name,
        why: true
      })
    }
  })

  describe('self-tests', () => {
    const planted: Channel[] = [
      { name: 'RUST_PLANTED_ORPHAN', wire: 'planted_orphan' },
      { name: 'RUST_PLANTED_LIVE', wire: 'planted_live' },
      { name: 'RUST_PLANTED_BY_WIRE', wire: 'planted_by_wire' }
    ]

    it('reads one-line and two-line declarations', () => {
      expect(
        channelConstants(
          "export const RUST_A = 'a_b' as const\nexport const RUST_LONG_NAME =\n  'long_name' as const\nexport const RUST_ARR = [\n  RUST_A\n] as const\n"
        )
      ).toEqual([
        { name: 'RUST_A', wire: 'a_b' },
        { name: 'RUST_LONG_NAME', wire: 'long_name' }
      ])
    })

    it('a planted constant with no caller is an orphan; a name or a wire-string caller keeps it live', () => {
      expect(findOrphans(planted, ['const x = RUST_PLANTED_LIVE'])).toEqual([
        'RUST_PLANTED_ORPHAN',
        'RUST_PLANTED_BY_WIRE'
      ])
      expect(
        findOrphans(planted, [
          "call('planted_by_wire')",
          'const x = RUST_PLANTED_LIVE'
        ])
      ).toEqual(['RUST_PLANTED_ORPHAN'])
    })

    it('a longer name does not keep a shorter one live, and comments do not count', () => {
      expect(
        findOrphans(
          [{ name: 'RUST_PLANTED_ORPHAN', wire: 'planted_orphan' }],
          [withoutComments('const x = RUST_PLANTED_ORPHAN_MORE')]
        )
      ).toEqual(['RUST_PLANTED_ORPHAN'])
      expect(
        findOrphans(planted.slice(0, 1), [
          withoutComments(
            '// RUST_PLANTED_ORPHAN\n/* RUST_PLANTED_ORPHAN */\nconst y = 1 // RUST_PLANTED_ORPHAN\n'
          )
        ])
      ).toEqual(['RUST_PLANTED_ORPHAN'])
    })

    it('a planted orphan with no entry fails the census', () => {
      expect(
        ownerless(['RUST_PLANTED_ORPHAN', 'RUST_PLANTED_OWNED'], {
          RUST_PLANTED_OWNED: 1
        })
      ).toEqual(['RUST_PLANTED_ORPHAN'])
    })

    it('a planted entry whose constant has a caller, or no longer exists, is stale', () => {
      const orphansNow = findOrphans(planted, ['RUST_PLANTED_LIVE'])
      expect(
        staleEntries(
          { RUST_PLANTED_LIVE: 1, RUST_GONE: 1, RUST_PLANTED_ORPHAN: 1 },
          planted,
          orphansNow
        )
      ).toEqual(['RUST_PLANTED_LIVE', 'RUST_GONE'])
    })
  })
})
