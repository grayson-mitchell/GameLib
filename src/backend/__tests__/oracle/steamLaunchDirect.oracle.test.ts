/**
 * The Steam direct-launch oracle (Phase 90.2, D-14, ruling 6): the golden/direct_launch family, recorded
 * from the TypeScript before the Rust port of the Mac-native direct launch (90.2-12).
 *
 * Only the Mac-native arm is pinned. The verdict runs through the production wire,
 * `getSteamDirectLaunchVerdict(game)`, on a real `SteamGame` over an isolated fake HOME. That covers where
 * the install lives, the ACF buildid (`steampoll_acf_read_update`), the curated known-fix CEG read, the
 * anonymous PICS launch entry and the offline check. It also covers the Mach-O probes over binaries seeded in
 * the profile (runnable here, links steam_api, the bounded `findMacSteamApiFiles` walk with its depth and
 * entry caps) and the v4 verdict cache in `steamDirectLaunchVerdictStore`.
 * The launch runs `launchWithoutSteam(game)`. The Mac-native spawn is recorded as a `game` spawn (it must
 * outlive GameLib) with its options in `result.run` (cwd, the `steam-direct` track, no timeout, resolve on
 * exit), then its `playing` and `done` frames, and the early-exit notice when the binary exits inside
 * `DIRECT_LAUNCH_EARLY_EXIT_MS`.
 *
 * Ruling 6: the bridge arm moves unchanged to 97, so none of its internals are recorded. A bridge install
 * reaches `getDirectLaunchVerdict` with `kind: "bridge"`. There it is stubbed and recorded only as the
 * `bridge-verdict` hand-off with the input it was given. The bridge launch is the `bridge-launch` hand-off,
 * and the normal Steam launch a direct launch falls back to is the `steam-launch` hand-off.
 *
 * Host facts are the case's, never the machine's: `process.platform` and `process.arch` are replaced per
 * case (the verdict's host and `machORunnableHere`'s default arch), and the install-tree walk's `readdir`
 * answers in name order, so the entry cap lands on the same entry on every filesystem. The Mach-O
 * binaries are built in the profile from the recipe in `seed.bridge.binaries` (their bytes are recorded
 * there as hex as well); no third-party binary is committed (T-90.2-07). The PICS read is an
 * `anonymousClient` fake whose calls are the `anon-pics` hand-off.
 *
 * Ops:
 *  - `verdict`: `getSteamDirectLaunchVerdict(game)`; `result` is `{ verdict, view, terminals, cached }`,
 *    `cached` being the store's verdict record for the app after the call;
 *  - `launch`: `launchWithoutSteam(game)`; `result` is `{ answer, terminals, run }`;
 *  - `exit`: the clock moves `input.afterMs`, then the spawned binary exits with `input.result`; `result`
 *    is `{ terminals }`. Frames and notices land in `emits` / `bus` / `rust` of the step that caused them.
 *
 * Tag `none` throughout. `GAMELIB_WRITE_STEAMLAUNCH_GOLDEN=1` records, the default compares. Quirks are
 * recorded as the TS behaves (D-18) and listed in 90.2-03-SUMMARY.md.
 */
import { mkdirSync, writeFileSync } from 'fs'
import { join } from 'path'
import SteamGame from 'backend/storeManagers/steam/games'
import { getSteamDirectLaunchVerdict } from 'backend/storeManagers/steam/directLaunch/directLaunchProbes'
import * as verdictModule from 'backend/storeManagers/steam/directLaunch/directLaunchVerdict'
import {
  toView,
  type DirectLaunchInput,
  type DirectLaunchVerdict
} from 'backend/storeManagers/steam/directLaunch/directLaunchVerdict'
import { launchWithoutSteam } from 'backend/storeManagers/steam/directLaunch/launchWithoutSteam'
import * as bridgeLaunchGate from 'backend/storeManagers/steam/gameBridgeLaunchGate'
import { derivePaths } from 'backend/process/appPaths'
import type { ManagerDeps } from 'backend/services/types'
import { createTestSteamSession } from 'backend/testUtils/testSteamSession'
import { createTestSteamLibraryState } from 'backend/testUtils/steamLibrarySeed'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  seedFiles,
  steamLaunchGoldenMode,
  syncManifest,
  withSteamLaunchOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenSeed,
  type GoldenStep,
  type SteamLaunchOracleOptions,
  type SteamLaunchOracleProfile
} from 'backend/testUtils/steamLaunchOracle/harness'

const FAMILY = 'direct_launch'
const MODE = steamLaunchGoldenMode()

/** The floor the test itself carries (82 D-05); the recorded count is the floor. */
const DIRECT_FLOOR = 43

/** The production verdict, captured before any case spies on it. */
const realVerdict = verdictModule.getDirectLaunchVerdict
/**
 * The real `fs/promises` module object (the one `machoSteamApi.ts` reads `readdir` from at call time); an
 * `import * as` namespace is frozen, so the walk's `readdir` is spied on the module itself.
 */
const fsPromises: typeof import('node:fs/promises') =
  jest.requireActual('node:fs/promises')
const realReaddir = fsPromises.readdir

// ---------------------------------------------------------------------------------------------
// Fixture vocabulary (synthetic appIds and names only, T-90.2-04)
// ---------------------------------------------------------------------------------------------

/** A synthetic appId on no list. */
const APP = '900500'
const INSTALLDIR = 'Oracle Game'
const STEAM_ROOT = 'Library/Application Support/Steam'
const STEAMAPPS = `${STEAM_ROOT}/steamapps`
/** The install folder, `<HOME>`-relative. */
const INSTALL = `${STEAMAPPS}/common/${INSTALLDIR}`
const BUNDLE = `${INSTALL}/${INSTALLDIR}.app`
const BINARY = `${BUNDLE}/Contents/MacOS/${INSTALLDIR}`
const BOTTLES = 'Library/Application Support/CrossOver/Bottles'
const LOCAL_FIXES = 'Library/Application Support/GameLib/fixes/local'

const MAC_NATIVE = {
  platformsCaptured: true,
  is_mac_native: true,
  is_windows_native: true
}
const WINDOWS_ONLY = {
  platformsCaptured: true,
  is_mac_native: false,
  is_windows_native: true
}

/** `libraryfolders.vdf` registering the profile's Steam root as the one library. */
const LIBRARY_FOLDERS = {
  [`${STEAMAPPS}/libraryfolders.vdf`]: `"libraryfolders"\n{\n\t"0"\n\t{\n\t\t"path"\t\t"<HOME>/${STEAM_ROOT}"\n\t\t"apps"\n\t\t{\n\t\t}\n\t}\n}\n`
}

/** A ready per-game bridge bottle holding the app's appmanifest. */
function bridgeBottleFiles(appId: string): Record<string, string> {
  const bottle = `${BOTTLES}/GameLibSteamBridge-${appId}`
  return {
    [`${bottle}/cxbottle.conf`]: '[Bottle]\n"Template" = "win10_64"\n',
    [`${bottle}/drive_c/Program Files (x86)/Steam/steamapps/appmanifest_${appId}.acf`]: `"AppState"\n{\n\t"appid"\t\t"${appId}"\n\t"StateFlags"\t\t"4"\n\t"installdir"\t\t"${INSTALLDIR}"\n}\n`
  }
}

// ---------------------------------------------------------------------------------------------
// Mach-O fixtures (the shapes the existing machoSteamApi tests build, with the cputype set)
// ---------------------------------------------------------------------------------------------

const LC_LOAD_DYLIB = 0xc
const CPU = { x86_64: 0x01000007, arm64: 0x0100000c, i386: 0x7 } as const
type Cpu = keyof typeof CPU

/** How a seeded binary is built: thin, fat (universal), or raw bytes that are not a Mach-O. */
type BinaryRecipe =
  | { kind: 'thin'; cpu: Cpu; dylibs: string[] }
  | { kind: 'fat'; slices: Array<{ cpu: Cpu; dylibs: string[] }> }
  | { kind: 'garbage' }

function dylibCmd(name: string): Buffer {
  const nameBytes = Buffer.from(name + '\0', 'utf8')
  const cmdsize = Math.ceil((24 + nameBytes.length) / 8) * 8
  const b = Buffer.alloc(cmdsize)
  b.writeUInt32LE(LC_LOAD_DYLIB, 0)
  b.writeUInt32LE(cmdsize, 4)
  b.writeUInt32LE(24, 8) // lc_str offset
  nameBytes.copy(b, 24)
  return b
}

/** A thin little-endian Mach-O: 64-bit unless the cpu is i386. */
function thin(cpu: Cpu, dylibs: string[]): Buffer {
  const is64 = cpu !== 'i386'
  const cmds = Buffer.concat(dylibs.map(dylibCmd))
  const header = Buffer.alloc(is64 ? 32 : 28)
  header.writeUInt32LE(is64 ? 0xfeedfacf : 0xfeedface, 0)
  header.writeUInt32LE(CPU[cpu], 4)
  header.writeUInt32LE(dylibs.length, 16)
  header.writeUInt32LE(cmds.length, 20)
  return Buffer.concat([header, cmds])
}

/** A 32-bit fat header over thin slices, each fat_arch carrying its cputype. */
function fat(slices: Array<{ cpu: Cpu; dylibs: string[] }>): Buffer {
  const bodies = slices.map((s) => thin(s.cpu, s.dylibs))
  const headLen = 8 + slices.length * 20
  const head = Buffer.alloc(headLen)
  head.writeUInt32BE(0xcafebabe, 0)
  head.writeUInt32BE(slices.length, 4)
  let off = Math.ceil(headLen / 16) * 16
  const parts: Buffer[] = [head, Buffer.alloc(off - headLen)]
  bodies.forEach((body, i) => {
    const o = 8 + i * 20
    head.writeUInt32BE(CPU[slices[i]!.cpu], o)
    head.writeUInt32BE(off, o + 8)
    head.writeUInt32BE(body.length, o + 12)
    parts.push(body)
    off += body.length
  })
  return Buffer.concat(parts)
}

function buildBinary(recipe: BinaryRecipe): Buffer {
  if (recipe.kind === 'thin') return thin(recipe.cpu, recipe.dylibs)
  if (recipe.kind === 'fat') return fat(recipe.slices)
  return Buffer.from('#!/bin/sh\necho not a mach-o\n', 'utf8')
}

const LIBSYSTEM = '/usr/lib/libSystem.B.dylib'
const STEAM_API = '@rpath/libsteam_api.dylib'
const ARM64_CLEAN: BinaryRecipe = {
  kind: 'thin',
  cpu: 'arm64',
  dylibs: [LIBSYSTEM]
}

// ---------------------------------------------------------------------------------------------
// The direct-launch world
// ---------------------------------------------------------------------------------------------

/** What the anonymous PICS read answers. */
type Pics =
  | { appinfo: Record<string, unknown> }
  | 'public-only'
  | 'rejects'
  | 'no-client'
  | 'no-entry'

interface DirectWorldOpts {
  /** Binaries to build, `<HOME>`-relative path to recipe (default: the arm64 clean game binary). */
  binaries?: Record<string, BinaryRecipe>
  /** Text files seeded in the profile, `<HOME>`-relative. */
  files?: Record<string, string>
  /** Directories created empty (a `.bundle` / `.framework` is a directory). */
  dirs?: string[]
  /** `count` empty files generated under `dir` (the walk's entry cap). */
  fill?: { dir: string; count: number }
  /** The library entry is installed at the install folder (default true). */
  installed?: boolean
  metadata?: Record<string, unknown>
  /** The ACF fields `steampoll_acf_read_update` answers (default buildid 100), or null. */
  acf?: Record<string, unknown> | null
  pics?: Pics
  offline?: boolean
  /** A v4 (or other) verdict cache record seeded in the store. */
  cached?: Record<string, unknown>
  /** What the bridge verdict hand-off answers. */
  bridgeVerdict?: DirectLaunchVerdict
  /** What the bridge launch hand-off answers, and whether it reports late Steam DRM. */
  bridgeLaunch?: { launched: boolean; needsSteam?: boolean }
  /** What the spawned binary does: starts, or fails before it starts. */
  spawn?: { spawn: 'ok' } | { spawn: 'error'; error: string }
  /** The host (`process.arch`): Apple silicon `arm64` by default. */
  arch?: 'arm64' | 'x64'
}

interface Terminal {
  name: string
  args: unknown
}

interface DirectWorld {
  game: SteamGame
  terminals: Terminal[]
  /** The options of the binary's run, once it was asked for. */
  runs: unknown[]
  /** Ends the running binary. */
  exit: ((res: { code: number; killedByUs?: boolean }) => void) | null
  seed: Partial<GoldenSeed>
  restore(): void
}

function profilePaths(p: SteamLaunchOracleProfile) {
  const appData = join(p.home, 'Library', 'Application Support')
  return derivePaths({
    appData,
    configRoot: appData,
    home: p.home,
    userHome: p.home,
    flatpakHome: p.home,
    appRoot: join(p.home, 'GameLib.app', 'Contents', 'Resources'),
    assetDir: 'build',
    arch: 'arm64',
    tempDir: join(p.home, 'tmp')
  })
}

/** `<HOME>` in a seeded value stands for the profile root. */
function homeIn<T>(value: T, home: string): T {
  return JSON.parse(JSON.stringify(value).split('<HOME>').join(home)) as T
}

const DEFAULT_ACF = {
  steamappsDir: `<HOME>/${STEAMAPPS}`,
  buildid: '100',
  targetBuildId: null,
  stateFlags: 4,
  bytesToDownload: 0,
  bytesDownloaded: 0,
  scheduledAutoUpdate: 0,
  betaKey: null
}

const DEFAULT_BRIDGE_VERDICT: DirectLaunchVerdict = {
  applies: true,
  kind: 'bridge',
  warning: 'none',
  launch: { args: [] }
}

const verdictStoreOf = (p: SteamLaunchOracleProfile) =>
  p.stores.steam.steamDirectLaunchVerdictStore as unknown as {
    get(key: string): unknown
    set(key: string, value: unknown): void
  }

const metadataStoreOf = (p: SteamLaunchOracleProfile) =>
  p.stores.steam.steamMetadataStore as unknown as {
    set(key: string, value: unknown): void
  }

/**
 * Replaces a read-only `process` property (`arch`, `platform`) for one case. `jest.replaceProperty`
 * cannot restore a non-writable property, so the original descriptor is put back by hand.
 */
function overrideProcess(
  key: 'arch' | 'platform',
  value: string
): { restore(): void } {
  const original = Object.getOwnPropertyDescriptor(process, key)
  Object.defineProperty(process, key, {
    value,
    configurable: true,
    enumerable: true,
    writable: false
  })
  return {
    restore: () => {
      if (original) Object.defineProperty(process, key, original)
    }
  }
}

function directWorld(
  p: SteamLaunchOracleProfile,
  o: DirectWorldOpts
): DirectWorld {
  const paths = profilePaths(p)
  const settings = {
    defaultSteamPath: join(p.home, ...STEAM_ROOT.split('/'))
  }
  const terminals: Terminal[] = []
  const runs: unknown[] = []
  const world: DirectWorld = {
    game: undefined as unknown as SteamGame,
    terminals,
    runs,
    exit: null,
    seed: {},
    restore: () => undefined
  }

  // The seed: binaries, generated files, directories, store entries, then the text files (whose
  // write sets the baseline the steps diff against).
  const binaries = o.binaries ?? { [BINARY]: ARM64_CLEAN }
  const binarySeed: Record<string, unknown> = {}
  for (const [rel, recipe] of Object.entries(binaries)) {
    const bytes = buildBinary(recipe)
    const file = join(p.home, ...rel.split('/'))
    mkdirSync(join(file, '..'), { recursive: true })
    writeFileSync(file, bytes)
    binarySeed[rel] = { recipe, hex: bytes.toString('hex') }
  }
  for (const rel of o.dirs ?? []) {
    mkdirSync(join(p.home, ...rel.split('/')), { recursive: true })
  }
  if (o.fill) {
    const dir = join(p.home, ...o.fill.dir.split('/'))
    mkdirSync(dir, { recursive: true })
    for (let i = 0; i < o.fill.count; i++) {
      writeFileSync(join(dir, `f${String(i).padStart(5, '0')}`), '')
    }
  }
  const metadata = o.metadata ?? MAC_NATIVE
  metadataStoreOf(p).set(APP, metadata)
  if (o.cached) verdictStoreOf(p).set(APP, homeIn(o.cached, p.home))
  const files = seedFiles(p, { ...LIBRARY_FOLDERS, ...(o.files ?? {}) })

  const library = {
    [APP]: {
      app_name: APP,
      art_cover: `https://oracle.invalid/${APP}/header.jpg`,
      art_square: '',
      install:
        (o.installed ?? true) ? { install_path: `<HOME>/${INSTALL}` } : {},
      is_installed: o.installed ?? true,
      title: `Oracle Game ${APP}`,
      canRunOffline: true,
      runner: 'steam'
    }
  }
  const libraryState = createTestSteamLibraryState(
    homeIn(Object.entries(library), p.home) as never
  )
  const pics = o.pics ?? 'no-entry'
  const appNum = Number(APP)
  const anonymousClient = {
    get: (reason: string) => {
      terminals.push({ name: 'anon-pics', args: { op: 'get', reason } })
      if (pics === 'no-client') return Promise.resolve(null)
      return Promise.resolve({
        getProductInfo: (
          apps: number[],
          packages: number[],
          tokens: boolean
        ) => {
          terminals.push({
            name: 'anon-pics',
            args: { op: 'getProductInfo', apps, packages, tokens }
          })
          if (pics === 'rejects') {
            return Promise.reject(new Error('oracle: PICS unreachable'))
          }
          if (pics === 'no-entry') return Promise.resolve({ apps: {} })
          if (pics === 'public-only') {
            return Promise.resolve({
              apps: { [appNum]: { appinfo: { public_only: '1' } } }
            })
          }
          return Promise.resolve({
            apps: { [appNum]: { appinfo: pics.appinfo } }
          })
        }
      })
    }
  }

  const spawn = o.spawn ?? { spawn: 'ok' }
  const deps = {
    requestRustInvoke: p.requestRustInvoke,
    stores: p.stores,
    paths,
    config: { getSettings: () => settings },
    steamSession: { ...createTestSteamSession(p.rustDeps), libraryState },
    steamInstallRuntime: { noticeSeq: { last: 0 } },
    // The bridge install's ACF roots resolve its bottle (the stock per-game bridge bottle, no DRM runner).
    steamBottle: {
      isBottleReady: () => true,
      isCrossoverInstalled: () => Promise.resolve(true),
      getSteamBottleSettings: () => ({ wineCrossoverBottle: 'GameLibSteam' }),
      resolveCrossoverWine: () => undefined,
      persistedWineBins: () => []
    },
    steamLaunchRuntime: {
      drmRunners: { getDrmBridgeRunner: () => undefined }
    },
    onlineMonitor: {
      getConnectivityStatus: () => (o.offline ? 'offline' : 'online')
    },
    anonymousClient,
    runner: {
      run: (
        file: string,
        args: string[],
        opts: {
          cwd?: string
          track?: unknown
          timeout?: unknown
          resolveOn?: string
          onSpawn?: () => void
        }
      ) =>
        p.runHelper([file, ...args], undefined, 'game').then((reply) => {
          const r = reply as { spawn: string; error?: string }
          runs.push({
            cwd: opts.cwd ?? null,
            track: opts.track ?? null,
            timeout: opts.timeout ?? null,
            resolveOn: opts.resolveOn ?? null
          })
          if (r.spawn === 'error') throw new Error(r.error)
          opts.onSpawn?.()
          return new Promise((resolve) => {
            world.exit = resolve
          })
        })
    },
    sendFrontendMessage: (channel: string, ...args: unknown[]) =>
      p.sendFrontendMessage(channel, ...args),
    appRuntime: { events: p.events }
  } as unknown as ManagerDeps
  world.game = new SteamGame(APP, deps)

  p.scriptRust('steampoll_acf_read_update', () =>
    o.acf === null ? null : homeIn(o.acf ?? DEFAULT_ACF, p.home)
  )
  p.scriptRust('steampoll_next_notice_seq', 1)
  p.scriptSpawn(spawn)

  const bridgeVerdict = o.bridgeVerdict ?? DEFAULT_BRIDGE_VERDICT
  const bridgeLaunch = o.bridgeLaunch ?? { launched: true }
  const sorted = ((...args: Parameters<typeof realReaddir>) =>
    (realReaddir as (...a: unknown[]) => Promise<unknown>)(...args).then(
      (entries) =>
        Array.isArray(entries)
          ? [...(entries as Array<string | { name: string }>)].sort((a, b) => {
              const x = typeof a === 'string' ? a : a.name
              const y = typeof b === 'string' ? b : b.name
              return x < y ? -1 : x > y ? 1 : 0
            })
          : entries
    )) as typeof realReaddir
  const spies = [
    overrideProcess('arch', o.arch ?? 'arm64'),
    overrideProcess('platform', p.platform),
    jest.spyOn(fsPromises, 'readdir').mockImplementation(sorted),
    jest
      .spyOn(verdictModule, 'getDirectLaunchVerdict')
      .mockImplementation((d, input: DirectLaunchInput) => {
        if (input.kind !== 'bridge') return realVerdict(d, input)
        terminals.push({ name: 'bridge-verdict', args: input })
        return Promise.resolve(bridgeVerdict)
      }),
    jest
      .spyOn(bridgeLaunchGate, 'launchBridgeGame')
      .mockImplementation((g, opts) => {
        terminals.push({
          name: 'bridge-launch',
          args: {
            appId: g.appId,
            withoutSteam: { args: opts?.withoutSteam?.args ?? null }
          }
        })
        if (bridgeLaunch.needsSteam) opts?.withoutSteam?.onNeedsSteam?.()
        return Promise.resolve(bridgeLaunch.launched)
      }),
    jest.spyOn(SteamGame.prototype, 'launch').mockImplementation(function (
      this: SteamGame
    ) {
      terminals.push({ name: 'steam-launch', args: { appId: this.appId } })
      return Promise.resolve(true)
    })
  ]
  world.restore = () => {
    for (const s of spies) {
      if ('mockRestore' in s) s.mockRestore()
      else s.restore()
    }
  }
  world.seed = {
    config: {
      settings,
      arch: o.arch ?? 'arm64',
      offline: o.offline ?? false,
      paths: { localFixesPath: paths.localFixesPath }
    },
    library,
    metadata: { [APP]: metadata },
    stores: o.cached
      ? { steamDirectLaunchVerdictStore: { [APP]: o.cached } }
      : {},
    files,
    bridge: {
      binaries: binarySeed,
      dirs: o.dirs ?? [],
      fill: o.fill ?? null,
      acf: o.acf === undefined ? DEFAULT_ACF : o.acf,
      pics,
      spawn,
      bridgeVerdict,
      bridgeLaunch
    }
  }
  return world
}

// ---------------------------------------------------------------------------------------------
// The ops
// ---------------------------------------------------------------------------------------------

/** Lets every microtask chain the current work started land (scripted replies are promise-resolved). */
const settle = async (): Promise<void> => {
  for (let i = 0; i < 3; i++) await new Promise((r) => setImmediate(r))
}

type StepFn = (
  p: SteamLaunchOracleProfile,
  w: DirectWorld
) => Promise<GoldenStep>

/** `verdict`: `getSteamDirectLaunchVerdict(game)`; `cached` is the store's record for the app after it. */
const verdict = (): StepFn => async (p, w) => {
  const v = await getSteamDirectLaunchVerdict(w.game)
  await settle()
  return recordStep(
    p,
    'verdict',
    { appId: APP },
    {
      verdict: v,
      view: toView(v),
      terminals: w.terminals.splice(0),
      cached: verdictStoreOf(p).get(APP) ?? null
    }
  )
}

/** `launch`: `launchWithoutSteam(game)`. */
const launch = (): StepFn => async (p, w) => {
  const answer = await launchWithoutSteam(w.game)
  await settle()
  return recordStep(
    p,
    'launch',
    { appId: APP },
    { answer, terminals: w.terminals.splice(0), run: w.runs.splice(0) }
  )
}

/** `exit`: the clock moves `afterMs`, then the binary exits with `result`. */
const exit =
  (afterMs: number, result: { code: number; killedByUs?: boolean }): StepFn =>
  async (p, w) => {
    p.advance(afterMs)
    if (!w.exit) throw new Error('oracle: no binary is running')
    w.exit(result)
    await settle()
    return recordStep(
      p,
      'exit',
      { afterMs, result },
      { terminals: w.terminals.splice(0) }
    )
  }

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

interface OracleCase {
  id: string
  tag: GateTag
  options?: SteamLaunchOracleOptions
  run(p: SteamLaunchOracleProfile): Promise<{
    seed: Partial<GoldenSeed>
    steps: GoldenStep[]
  }>
}

const directCase = (
  id: string,
  o: DirectWorldOpts,
  steps: StepFn[],
  extra: { tag?: GateTag; options?: SteamLaunchOracleOptions } = {}
): OracleCase => ({
  id,
  tag: extra.tag ?? 'none',
  options: extra.options,
  run: async (p) => {
    const w = directWorld(p, o)
    try {
      const out: GoldenStep[] = []
      for (const s of steps) out.push(await s(p, w))
      return { seed: w.seed, steps: out }
    } finally {
      w.restore()
    }
  }
})

/** A PICS appinfo with the given `config.launch` entries. */
const picsLaunch = (
  ...entries: Array<Record<string, unknown>>
): { appinfo: Record<string, unknown> } => ({
  appinfo: {
    config: {
      launch: Object.fromEntries(entries.map((e, i) => [String(i), e]))
    }
  }
})

/** A v4 cache record for the default install, buildid 100. */
const cacheRecord = (
  verdictValue: Record<string, unknown>,
  over: Record<string, unknown> = {}
): Record<string, unknown> => ({
  v: 4,
  kind: 'mac-native',
  installPath: `<HOME>/${INSTALL}`,
  buildid: '100',
  verdict: verdictValue,
  computedAt: 1_795_900_000_000,
  ...over
})

const CACHED_NONE = cacheRecord({
  applies: true,
  kind: 'mac-native',
  warning: 'none',
  launch: { binaryPath: `<HOME>/${BINARY}`, args: ['-cached'] }
})

const INTEL: SteamLaunchOracleOptions = { appleSilicon: false }

const CASES: readonly OracleCase[] = [
  // ── where the install lives: host, route, installed ──
  directCase('dl--host-unsupported-linux', {}, [verdict()], {
    options: { platform: 'linux' }
  }),
  directCase('dl--route-unsupported-not-installed', { installed: false }, [
    verdict()
  ]),
  directCase(
    'dl--route-unsupported-bottle-eligible',
    { metadata: WINDOWS_ONLY },
    [verdict()]
  ),

  // ── runnable here (Apple silicon arm64, Intel x86_64) ──
  directCase('dl--arm64-clean-applies-and-is-cached', {}, [verdict()]),
  directCase(
    'dl--x86_64-thin-on-apple-silicon-runs',
    {
      binaries: {
        [BINARY]: { kind: 'thin', cpu: 'x86_64', dylibs: [LIBSYSTEM] }
      }
    },
    [verdict()]
  ),
  directCase(
    'dl--x86_64-on-intel-runs',
    {
      arch: 'x64',
      binaries: {
        [BINARY]: { kind: 'thin', cpu: 'x86_64', dylibs: [LIBSYSTEM] }
      }
    },
    [verdict()],
    { options: INTEL }
  ),
  directCase(
    'dl--arm64-only-on-intel-arch-unsupported',
    { arch: 'x64' },
    [verdict()],
    { options: INTEL }
  ),
  directCase(
    'dl--i386-only-arch-unsupported',
    {
      binaries: { [BINARY]: { kind: 'thin', cpu: 'i386', dylibs: [LIBSYSTEM] } }
    },
    [verdict()]
  ),

  // ── links steam_api / clean / unreadable, and the shipped-file walk ──
  directCase(
    'dl--fat-universal-links-steam-api',
    {
      binaries: {
        [BINARY]: {
          kind: 'fat',
          slices: [
            { cpu: 'x86_64', dylibs: [LIBSYSTEM, STEAM_API] },
            { cpu: 'arm64', dylibs: [LIBSYSTEM] }
          ]
        }
      }
    },
    [verdict()]
  ),
  directCase(
    'dl--shipped-libsteam-api-dylib',
    {
      files: {
        [`${BUNDLE}/Contents/Frameworks/libsteam_api.dylib`]: 'oracle dylib\n'
      }
    },
    [verdict()]
  ),
  directCase(
    'dl--shipped-unity-libsteam-api-bundle-dir',
    { dirs: [`${BUNDLE}/Contents/Resources/Data/Plugins/libsteam_api.bundle`] },
    [verdict()]
  ),
  directCase(
    'dl--walk-depth-8-found',
    {
      files: {
        [`${INSTALL}/d1/d2/d3/d4/d5/d6/d7/d8/libsteam_api.dylib`]:
          'oracle dylib\n'
      }
    },
    [verdict()]
  ),
  directCase(
    'dl--walk-depth-9-missed',
    {
      files: {
        [`${INSTALL}/d1/d2/d3/d4/d5/d6/d7/d8/d9/libsteam_api.dylib`]:
          'oracle dylib\n'
      }
    },
    [verdict()]
  ),
  directCase(
    'dl--walk-entry-cap-hides-a-later-dylib',
    {
      fill: { dir: `${INSTALL}/a-fill`, count: 20000 },
      files: { [`${INSTALL}/z-sdk/libsteam_api.dylib`]: 'oracle dylib\n' }
    },
    [verdict()]
  ),
  directCase(
    'dl--unreadable-binary-unknown-not-cached',
    { binaries: { [BINARY]: { kind: 'garbage' } } },
    [verdict()]
  ),
  directCase('dl--no-app-bundle-unknown-no-binary', { binaries: {} }, [
    verdict()
  ]),

  // ── the PICS launch entry: pick by OS, the untagged .app fallback, arguments split, offline ──
  directCase(
    'dl--pics-macos-entry-args-split-and-workingdir',
    {
      pics: picsLaunch(
        { executable: 'Game.exe', config: { oslist: 'windows' } },
        {
          executable: `${INSTALLDIR}.app`,
          arguments: '-windowed  "-name Oracle Player" -x',
          workingdir: `${INSTALLDIR}.app/Contents`,
          config: { oslist: 'macos' }
        }
      )
    },
    [verdict()]
  ),
  directCase(
    'dl--pics-untagged-app-fallback',
    {
      pics: picsLaunch(
        { executable: 'tools/editor' },
        { executable: `${INSTALLDIR}.app`, arguments: '-untagged' }
      )
    },
    [verdict()]
  ),
  directCase(
    'dl--pics-windows-only-entry-falls-to-bundle-scan',
    {
      pics: picsLaunch({
        executable: 'Game.exe',
        arguments: '-dx11',
        config: { oslist: 'windows' }
      })
    },
    [verdict()]
  ),
  directCase(
    'dl--pics-entry-escapes-install-rejected',
    {
      pics: picsLaunch({
        executable: '../Other Game/Other.app',
        config: { oslist: 'macos' }
      })
    },
    [verdict()]
  ),
  directCase(
    'dl--offline-skips-pics',
    {
      offline: true,
      pics: picsLaunch({
        executable: `${INSTALLDIR}.app`,
        arguments: '-never-read',
        config: { oslist: 'macos' }
      })
    },
    [verdict()]
  ),
  directCase('dl--pics-public-only-entry-ignored', { pics: 'public-only' }, [
    verdict()
  ]),
  directCase('dl--pics-read-rejects-logged', { pics: 'rejects' }, [verdict()]),
  directCase('dl--pics-no-anonymous-client', { pics: 'no-client' }, [
    verdict()
  ]),
  directCase(
    'dl--known-fix-ceg-steam-drm',
    {
      files: {
        [`${LOCAL_FIXES}/${APP}-steam.json`]: `${JSON.stringify({ drm: 'ceg' })}\n`
      }
    },
    [verdict()]
  ),

  // ── the v4 cache: hit, stale version, a different buildid, no buildid ──
  directCase('dl--cache-write-then-hit', {}, [verdict(), verdict()]),
  directCase('dl--cache-hit-seeded-v4', { cached: CACHED_NONE }, [verdict()]),
  directCase(
    'dl--cache-stale-v3-recomputed',
    { cached: { ...CACHED_NONE, v: 3 } },
    [verdict()]
  ),
  directCase(
    'dl--cache-other-buildid-recomputed',
    { cached: { ...CACHED_NONE, buildid: '99' } },
    [verdict()]
  ),
  directCase(
    'dl--cache-unknown-warning-record-ignored',
    {
      cached: cacheRecord({
        applies: true,
        kind: 'mac-native',
        warning: 'unknown',
        launch: { args: [] }
      })
    },
    [verdict()]
  ),
  directCase('dl--no-acf-buildid-empty-not-cached', { acf: null }, [verdict()]),

  // ── ruling 6: a bridge install is handed to the bridge arm (stubbed) ──
  directCase(
    'dl--bridge-install-handoff',
    { metadata: WINDOWS_ONLY, files: bridgeBottleFiles(APP) },
    [verdict()]
  ),

  // ── the Mac-native launch without Steam (a `game` spawn on the `steam-direct` track) ──
  directCase('dl--launch-exit-at-15001-ms-no-notice', {}, [
    launch(),
    exit(15_001, { code: 0 })
  ]),
  directCase('dl--launch-exit-at-15000-ms-no-notice', {}, [
    launch(),
    exit(15_000, { code: 0 })
  ]),
  directCase('dl--launch-exit-at-14999-ms-needs-steam-notice', {}, [
    launch(),
    exit(14_999, { code: 0 })
  ]),
  directCase('dl--launch-stopped-by-user-early-no-notice', {}, [
    launch(),
    exit(1000, { code: 0, killedByUs: true })
  ]),
  directCase(
    'dl--launch-pics-args-and-workingdir',
    {
      pics: picsLaunch({
        executable: `${INSTALLDIR}.app`,
        arguments: '-windowed "-name Oracle Player"',
        workingdir: `${INSTALLDIR}.app/Contents`,
        config: { oslist: 'macos' }
      })
    },
    [launch(), exit(60_000, { code: 0 })]
  ),
  directCase(
    'dl--launch-spawn-error-failed-notice',
    { spawn: { spawn: 'error', error: 'oracle: EACCES' } },
    [launch()]
  ),
  directCase(
    'dl--launch-cached-binary-missing-refused',
    {
      binaries: {},
      cached: cacheRecord({
        applies: true,
        kind: 'mac-native',
        warning: 'none',
        launch: { binaryPath: `<HOME>/${BINARY}`, args: [] }
      })
    },
    [launch()]
  ),
  directCase(
    'dl--launch-known-fix-ceg-falls-back-to-steam',
    {
      files: {
        [`${LOCAL_FIXES}/${APP}-steam.json`]: `${JSON.stringify({ drm: 'ceg' })}\n`
      }
    },
    [launch()]
  ),
  directCase(
    'dl--launch-arch-unsupported-falls-back-to-steam',
    {
      binaries: { [BINARY]: { kind: 'thin', cpu: 'i386', dylibs: [LIBSYSTEM] } }
    },
    [launch()]
  ),
  directCase('dl--launch-no-binary-falls-back-to-steam', { binaries: {} }, [
    launch()
  ]),
  directCase(
    'dl--launch-bridge-handoff',
    { metadata: WINDOWS_ONLY, files: bridgeBottleFiles(APP) },
    [launch()]
  )
]

const CASE_IDS = CASES.map((c) => c.id)

describe(`steam launch oracle: ${FAMILY}`, () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await withSteamLaunchOracleProfile(async (p) => {
      const run = await c.run(p)
      const golden = goldenCase(p, {
        family: FAMILY,
        case: c.id,
        tag: c.tag,
        seed: run.seed,
        steps: run.steps
      })
      writeOrCompareGolden(FAMILY, c.id, golden, MODE)
    }, c.options)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, DIRECT_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, DIRECT_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, DIRECT_FLOOR)
  })
})
