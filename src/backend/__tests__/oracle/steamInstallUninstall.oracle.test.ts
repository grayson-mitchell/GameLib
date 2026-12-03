/**
 * The Steam native-uninstall oracle (Phase 90.1, D-14): the golden/uninstall family, recorded from the
 * TypeScript before the Rust `uninstall.rs` / `delete.rs` port (90.1-13).
 *
 * Drives the real `uninstall()` (`gameUninstall.ts`) on a real `SteamGame` whose install sits in the
 * profile's one native Steam library, and records the native-root half only (user ruling 1: the bridge,
 * bottle and adoption-dependent halves stay TS in the route shell). `input = { appId, mode }`, the shape
 * the Rust `steaminstall_uninstall_native` op takes:
 *  - `gamelib`: "Delete Steam games directly in GameLib" ON (`uninstallNativeInGameLib`): the running
 *    refusal (`steampoll_read_running_app_id`, the `/bin/ps` folder check as a recorded spawn),
 *    `decideSteamNativeDelete` over the InstallApp `--steam-uninstallapp` helper run, then either the
 *    hand-off to Steam (the uninstall poll) or the guarded direct removal;
 *  - `direct`: the guarded direct removal (`removeNativeInstallDirectly`) the route shell calls for an
 *    install the running Steam never adopted. The shell's pending-adoption decision is answered by spies
 *    and none of its calls are recorded;
 *  - `delegate`: the setting OFF and no pending-adoption record: `steam://uninstall/<id>` (`opens`) and
 *    the uninstall poll start.
 *
 * The guarded removal is `removeSteamInstallCopy`: the ACF read (`steampoll_acf_read_state`), the
 * removal check (`safety_check_removal`), then Rust's own `steampoll_acf_remove_copy`, then the
 * completion tick (`steamlib_uninstall_observe`). Those Rust ops are scripted with the semantics of
 * `gamelib-steampoll` `acf_copies.rs` (`read_acf_state`, `remove_copy` and its install-root guard) and
 * the owner's `uninstall_observe` (the badge flips only when no manifest is left), so a reply is what
 * the real op would answer and `files.removed` is what it would delete. A refusal leaves the disk
 * untouched (`files.removed: []`).
 *
 * The route shell's own calls are kept out of the golden (they stay TS): `ensurePlatformsCaptured`'s
 * known-fix seed (`steamlib_mac_arch`) on every case and, for `direct`, the pending-adoption reads.
 * The host is pinned to darwin (`process.platform` and the harness platform), so the InstallApp
 * helper and the folder check run on every CI host.
 *
 * Tags (D-03/D-12): the uninstall terminals are `refresh-during-install` (D-12 item 1's uninstall); the
 * removed-outside and refusal cases are `crash-boot-reconcile` (item 3).
 * `GAMELIB_WRITE_STEAMINSTALL_GOLDEN=1` records, the default compares.
 */
import { existsSync, lstatSync, readFileSync, rmSync } from 'fs'
import { join } from 'path'
import SteamGame from 'backend/storeManagers/steam/games'
import type { ManagerDeps } from 'backend/services/types'
import type { RemoveArgs } from 'common/types/game_manager'
import type { SafetyRequest } from 'common/types/safety'
import { uninstall } from 'backend/storeManagers/steam/gameUninstall'
import * as eligibility from 'backend/storeManagers/steam/gameEligibility'
import * as acfState from 'backend/storeManagers/steam/library/acfState'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  retiredCases,
  steamInstallGoldenMode,
  syncManifest,
  withSteamInstallOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenSeed,
  type GoldenStep,
  type SteamInstallOracleProfile
} from 'backend/testUtils/steamInstallOracle/harness'
import {
  abs,
  acfText,
  HELPER,
  libraryEntry,
  STEAMAPPS,
  updateWorld,
  type AcfSpec,
  type UpdateWorld
} from './steamInstallUpdateWorld'

const FAMILY = 'uninstall'
const MODE = steamInstallGoldenMode()

/** The floor the test itself carries (82 D-05); the recorded count is the floor. */
export const UNINSTALL_FLOOR = 1

/** `getSteamLibraries` reads this unconditionally; a host that has it would record its own Steam. */
const HOST_SYSTEM_STEAM = '/usr/share/steam'

const APP = '730'
const INSTALLDIR = 'Oracle Game'
const COMMON = `${STEAMAPPS}/common`
const MANIFEST = `${STEAMAPPS}/appmanifest_${APP}.acf`
/** The install's files, `<HOME>`-relative. */
const GAME_FILES = (installdir = INSTALLDIR): Record<string, string> => ({
  [`${COMMON}/${installdir}/Oracle Game.app/Contents/MacOS/Oracle Game`]:
    '#!/bin/sh\n',
  [`${COMMON}/${installdir}/data/level1.pak`]: 'PAK'
})

type UninstallMode = 'gamelib' | 'direct' | 'delegate'

// ---------------------------------------------------------------------------------------------
// The scripted Rust ops, with the semantics of acf_copies.rs and the owner's uninstall_observe
// ---------------------------------------------------------------------------------------------

/** The flat `"Key" "Value"` pairs of an appmanifest (a test double, never a parser). */
function acfFields(path: string): Map<string, string> | null {
  if (!existsSync(path)) return null
  const out = new Map<string, string>()
  for (const line of readFileSync(path, 'utf8').split(/\r?\n/)) {
    const m = /^\s*"([^"]+)"\s+"([^"]*)"\s*$/.exec(line)
    if (m && !out.has(m[1]!.toLowerCase())) out.set(m[1]!.toLowerCase(), m[2]!)
  }
  return out
}

interface Located {
  steamappsDir: string
  fields: Map<string, string>
}

/** The native root's one library: `<steamRoot>/steamapps` (libraryfolders.vdf names only it). */
function locate(roots: { steamRoot: string }, appId: string): Located | null {
  const steamappsDir = join(roots.steamRoot, 'steamapps')
  const fields = acfFields(join(steamappsDir, `appmanifest_${appId}.acf`))
  return fields ? { steamappsDir, fields } : null
}

/** `read_acf_state`: bit 4 of StateFlags is fully installed; `installPath` is `common/<installdir>`. */
function readState(roots: { steamRoot: string }, appId: string): unknown {
  const at = locate(roots, appId)
  if (!at) return { state: 'absent' }
  const flags = Number(at.fields.get('stateflags') ?? 'NaN')
  if (!Number.isFinite(flags)) return { state: 'unknown' }
  if ((flags & 4) === 0) {
    const n = (k: string) => Number(at.fields.get(k) ?? 0) || 0
    return {
      state: 'downloading',
      stateFlags: flags,
      bytesDownloaded: n('bytesdownloaded'),
      bytesToDownload: n('bytestodownload'),
      bytesStaged: n('bytesstaged'),
      bytesToStage: n('bytestostage')
    }
  }
  return {
    state: 'installed',
    stateFlags: flags,
    installPath: join(
      at.steamappsDir,
      'common',
      at.fields.get('installdir') ?? ''
    ),
    sizeOnDisk: at.fields.get('sizeondisk') ?? '0',
    buildid: at.fields.get('buildid') ?? null
  }
}

/** `installdir_shape`: one plain folder, nested, or escaping (absolute, `.`/`..`, empty). */
function shapeOf(installdir: string): 'single' | 'nested' | 'escaping' {
  if (/^([A-Za-z]:)?[\\/]/.test(installdir)) return 'escaping'
  const segs = installdir.split(/[\\/]/).filter((s) => s !== '')
  if (segs.some((s) => s === '.' || s === '..')) return 'escaping'
  if (segs.length === 0) return 'escaping'
  return segs.length === 1 ? 'single' : 'nested'
}

const isLink = (p: string): boolean => {
  try {
    return lstatSync(p).isSymbolicLink()
  } catch {
    return false
  }
}

/** `remove_copy` for the native source, branch for branch; every refusal leaves the disk alone. */
function removeCopy(roots: { steamRoot: string }, appId: string): unknown {
  const refused = (reason: string) => ({
    status: 'refused',
    source: 'native',
    reason
  })
  if (!/^\d+$/.test(appId)) return refused('invalid appId')
  const state = readState(roots, appId) as { state: string }
  if (state.state === 'absent') return { status: 'absent', source: 'native' }
  if (state.state === 'unknown') return refused('install state unknown')
  if (state.state === 'downloading') return refused('install in progress')
  const at = locate(roots, appId)!
  const installdir = at.fields.get('installdir') ?? ''
  if (!installdir) return refused('no install path')
  const shape = shapeOf(installdir)
  if (shape === 'nested') return refused('installdir is not a single folder')
  if (shape === 'escaping') return refused('install path outside common/')
  const commonRoot = join(at.steamappsDir, 'common')
  const installRoot = join(commonRoot, installdir)
  if (isLink(installRoot) || isLink(commonRoot)) {
    return refused('install path outside common/')
  }
  rmSync(installRoot, { recursive: true, force: true })
  rmSync(join(at.steamappsDir, `appmanifest_${appId}.acf`), { force: true })
  return {
    status: 'removed',
    source: 'native',
    manifestOnly: false,
    bridgeBottle: null
  }
}

/**
 * A scripted `safety_check_removal`: one item per target with `verdict` and `reason`. `absent` and
 * `isLink` are the target's real state.
 */
function safetyReply(
  verdict: 'yes' | 'no' | 'unknown',
  reason: string,
  extra: { otherKey?: string } = {}
) {
  return (args: unknown[]) => {
    const req = args[0] as SafetyRequest
    return {
      overall: verdict,
      items: req.targets.map((t) => ({
        id: t.id,
        verdict,
        reason,
        ...(extra.otherKey ? { otherKey: extra.otherKey } : {}),
        isLink: isLink(t.path),
        absent: !existsSync(t.path)
      }))
    }
  }
}

// ---------------------------------------------------------------------------------------------
// The case world
// ---------------------------------------------------------------------------------------------

interface UninstallOpts {
  mode: UninstallMode
  appId?: string
  /** The library entry's install_path, `<HOME>`-relative (default: the install), or `null` for none. */
  installPath?: string | null
  /** The appmanifest (default: fully installed, buildid 100), or `null` for none. */
  acf?: Partial<AcfSpec> | null
  /** The install's files (default: two files under `common/Oracle Game`). */
  gameFiles?: Record<string, string>
  /** Seed the bridge helper binary (the InstallApp request needs it). */
  helper?: boolean
  /** Helper and `/bin/ps` replies, in spawn order. */
  spawns?: unknown[]
  /** The `steampoll_read_running_app_id` reply (a value, or a function that may throw). */
  runningAppId?: unknown
  /** The `safety_check_removal` reply. */
  safety?: unknown
  /** The `steampoll_acf_remove_copy` reply (default: `remove_copy`'s semantics). */
  removeCopy?: (args: unknown[]) => unknown
  /** The `steamlib_uninstall_observe` reply (default: the owner's semantics). */
  observe?: (args: unknown[]) => unknown
  /** The `steampoll_uninstall_start` reply. */
  pollStart?: unknown
  /** Runs after the seed and before the op (a symlinked install root). */
  arrange?(p: SteamInstallOracleProfile): Record<string, unknown>
}

/** A `/bin/ps -A -ww -o args=` reply: the process table, one argv per line. */
export const psReply = (lines: string[]) => ({
  stdout: `${['/sbin/launchd', ...lines].join('\n')}\n`,
  stderr: '',
  code: 0
})

/** A helper run's reply: one JSON result line. */
export const helperReply = (fields: Record<string, unknown>, code = 0) => ({
  stdout: `${JSON.stringify(fields)}\n`,
  stderr: '',
  code
})

/** The process table with no game running. */
export const PS_IDLE = psReply(['/usr/sbin/cfprefsd agent'])

/** Lets the fire-and-forget unwatch and pushes land in their step. */
const settleSends = (): Promise<void> => new Promise((r) => setImmediate(r))

/** Runs `fn` with `process.platform` reading darwin, whatever the host. */
async function asDarwin<T>(fn: () => Promise<T>): Promise<T> {
  const original = Object.getOwnPropertyDescriptor(process, 'platform')
  Object.defineProperty(process, 'platform', { value: 'darwin' })
  try {
    return await fn()
  } finally {
    if (original) Object.defineProperty(process, 'platform', original)
  }
}

interface UninstallRun {
  seed: Partial<GoldenSeed>
  steps: GoldenStep[]
}

async function runUninstall(
  p: SteamInstallOracleProfile,
  opts: UninstallOpts
): Promise<UninstallRun> {
  const appId = opts.appId ?? APP
  const installPath =
    opts.installPath === undefined
      ? abs(p, `${COMMON}/${INSTALLDIR}`)
      : opts.installPath === null
        ? undefined
        : abs(p, opts.installPath)
  const entry = libraryEntry(
    appId,
    installPath === undefined
      ? {}
      : { install_path: installPath, platform: 'Mac' }
  )
  const files: Record<string, string> = {
    ...(opts.acf === null
      ? {}
      : {
          [`${STEAMAPPS}/appmanifest_${appId}.acf`]: acfText({
            appId,
            buildid: '100',
            installdir: INSTALLDIR,
            ...(opts.acf ?? {})
          })
        }),
    ...(opts.gameFiles ?? GAME_FILES()),
    ...(opts.helper ? { [HELPER]: '#!/bin/sh\n' } : {})
  }
  const w: UpdateWorld = updateWorld(p, {
    library: [[appId, entry]],
    files,
    settings: { enableSteamNativeDelete: opts.mode === 'gamelib' }
  })
  const arranged = opts.arrange?.(p)

  // The Rust ops of the native half, recorded; the route shell's are answered here, unrecorded.
  let rev = 2000
  const library = (
    w.deps.steamSession as {
      libraryState: { library: { get(id: string): unknown } }
    }
  ).libraryState.library
  const shell: string[] = []
  let shellOpen = true
  const recorded = p.requestRustInvoke
  const answerShell = (channel: string, args: unknown[]): unknown => {
    shell.push(channel)
    if (channel === 'steamlib_mac_arch') {
      return { rev: rev++, entry: library.get(appId) ?? null }
    }
    if (channel === 'steampoll_acf_read_state') {
      const a = args[0] as { roots: { steamRoot: string }; appId: string }
      return readState(a.roots, a.appId)
    }
    throw new Error(`unscripted route-shell channel: ${channel}`)
  }
  w.deps.requestRustInvoke = ((channel: string, args: unknown[]) => {
    if (shellOpen && !channel.startsWith('steamfiles_')) {
      return new Promise((resolve) => resolve(answerShell(channel, args)))
    }
    return recorded(channel as never, args as never)
  }) as never
  w.deps.libraryManagers = {
    steam: {
      getListOfGames: () => [
        ...(
          w.deps.steamSession as {
            libraryState: { library: { values(): Iterable<unknown> } }
          }
        ).libraryState.library.values()
      ],
      getGame: (id: string) => ({
        getGameInfo: () => library.get(id) ?? { title: '' }
      })
    }
  }

  p.scriptRust('steampoll_read_running_app_id', opts.runningAppId ?? 0)
  p.scriptRust('steampoll_next_notice_seq', 41)
  p.scriptRust('steampoll_acf_read_state', (args: unknown[]) => {
    const a = args[0] as { roots: { steamRoot: string }; appId: string }
    return readState(a.roots, a.appId)
  })
  p.scriptRust('safety_check_removal', opts.safety ?? safetyReply('yes', 'ok'))
  p.scriptRust(
    'steampoll_acf_remove_copy',
    opts.removeCopy ??
      ((args: unknown[]) => {
        const a = args[0] as { roots: { steamRoot: string }; appId: string }
        return removeCopy(a.roots, a.appId)
      })
  )
  p.scriptRust('steampoll_adoption_unwatch', null)
  p.scriptRust(
    'steampoll_uninstall_start',
    opts.pollStart === undefined ? true : opts.pollStart
  )
  p.scriptRust(
    'steamlib_uninstall_observe',
    opts.observe ??
      ((args: unknown[]) => {
        const a = args[0] as { roots: { steamRoot: string }; appId: string }
        const current = library.get(a.appId) as
          | Record<string, unknown>
          | undefined
        rev++
        if (!current) return { rev, entry: null }
        if (locate(a.roots, a.appId)) return { rev, entry: current }
        return { rev, entry: { ...current, is_installed: false, install: {} } }
      })
  )
  for (const reply of opts.spawns ?? []) p.scriptSpawn(reply)

  // The gate: the native half starts once the route shell has routed to it.
  const realEnsure = eligibility.ensurePlatformsCaptured
  const ensure = jest
    .spyOn(eligibility, 'ensurePlatformsCaptured')
    .mockImplementation(async (g) => {
      await realEnsure(g)
      if (opts.mode !== 'direct') shellOpen = false
    })
  const realRemove = acfState.removeSteamInstallCopy
  const remove = jest
    .spyOn(acfState, 'removeSteamInstallCopy')
    .mockImplementation((d, id, source) => {
      shellOpen = false
      return realRemove(d, id, source)
    })
  try {
    const game = new SteamGame(appId, w.deps as unknown as ManagerDeps)
    const result = await asDarwin(() =>
      uninstall(game, { appName: appId, runner: 'steam' } as RemoveArgs)
    )
    await settleSends()
    // The shell is only ever the known-fix seed, plus the pending-adoption ACF read for `direct`.
    expect(
      shell.filter(
        (c) =>
          c !== 'steamlib_mac_arch' &&
          !(opts.mode === 'direct' && c === 'steampoll_acf_read_state')
      )
    ).toEqual([])
    const step = recordStep(
      p,
      'uninstallNative',
      { appId, mode: opts.mode },
      { result, entry: library.get(appId) ?? null }
    )
    return {
      seed: {
        ...w.seed,
        ...(arranged ? { stores: { ...w.seed.stores, ...arranged } } : {})
      },
      steps: [step]
    }
  } finally {
    ensure.mockRestore()
    remove.mockRestore()
  }
}

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

interface OracleCase {
  id: string
  tag: GateTag
  run(p: SteamInstallOracleProfile): Promise<UninstallRun>
}

const uninstallCase = (
  id: string,
  tag: GateTag,
  opts: UninstallOpts
): OracleCase => ({ id, tag, run: (p) => runUninstall(p, opts) })

const CASES: readonly OracleCase[] = [
  // Setting ON, Steam not running: the helper says so, decideSteamNativeDelete falls back, and the
  // guarded removal deletes the install folder and its manifest.
  uninstallCase('uninstall--gamelib-delete-ok', 'refresh-during-install', {
    mode: 'gamelib',
    helper: true,
    spawns: [
      PS_IDLE,
      helperReply({ result: 'unavailable', reason: 'steam-not-running' })
    ]
  })
]

const CASE_IDS = CASES.map((c) => c.id)

describe(`steam install oracle: ${FAMILY}`, () => {
  const retired = retiredCases(FAMILY, [], MODE)

  beforeAll(() => {
    if (existsSync(HOST_SYSTEM_STEAM)) {
      throw new Error(
        `${HOST_SYSTEM_STEAM} exists on this host: getSteamLibraries would read the host's Steam, so this family cannot be recorded or compared here`
      )
    }
  })

  it.each(CASES.filter((c) => !retired.has(c.id)).map((c) => [c.id, c]))(
    '%s',
    async (_id, c) => {
      await withSteamInstallOracleProfile(async (p) => {
        const { seed, steps } = await c.run(p)
        const golden = goldenCase(p, {
          family: FAMILY,
          case: c.id,
          tag: c.tag,
          seed,
          steps
        })
        if (c.id === 'uninstall--gamelib-delete-ok') {
          const step = golden.steps[0]!
          expect(step.rust.map((r) => r.channel)).toContain(
            'safety_check_removal'
          )
          expect(step.files.removed).toEqual(
            expect.arrayContaining([
              `<HOME>/${MANIFEST}`,
              `<HOME>/${COMMON}/${INSTALLDIR}/data/level1.pak`
            ])
          )
        }
        writeOrCompareGolden(FAMILY, c.id, golden, MODE)
      })
    }
  )

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, UNINSTALL_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, UNINSTALL_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, UNINSTALL_FLOOR)
  })
})
