/**
 * The bridge arm of "Launch without Steam" oracle (Phase 97-02): the `direct_bridge_verdict` golden family the Rust
 * verdict port (97-07) is held to (record before port, 95 D-03). It drives the real `bridgeDirectLaunchVerdict` (the host
 * and install gates, the v4 cache record and `computeBridge` over the real probes) over a fake HOME that holds the app's
 * per-game bridge bottle and the game's exe.
 *
 * What a step records (T-97-03: nothing real runs; every rustInvoke is scripted and the harness rejects an unscripted
 * channel by name):
 * - `input`: the hand-off Rust gives the router, exactly as `BridgeHandoff::to_json` writes it (`appId`, `host`,
 *   `kind: 'bridge'`, `installPath`, `buildid`).
 * - `result.answer`: the verdict. `result.cache`: the `steam_direct_launch_verdict` record after the step (`null` when
 *   none is stored). `result.logs`: every `backend/logger` line, in call order.
 * - `rust`: every rustInvoke the verdict made, in call order (the exe resolve, the anonymous PICS read, the scan
 *   channels).
 * - `result.probes`: the answer of each probe module the verdict called (`detectLaunchDrmWrapper`, `detectExeSteamDrm`,
 *   `scanSteamApiImports`, `findRuntimeLoadedSteamApiDlls`), in call order, wrapped through the real modules.
 *
 * The exe is a synthetic PE from the in-repo builders. Its bytes are recorded as hex in `seed.config.binaries` (the
 * `direct_launch` golden's `bridge.binaries` shape: a `recipe` for a reader and the `hex` a replay writes), never in
 * `seed.files`, so the Rust replay runs its own probes over the same bytes. The scan channels the TypeScript cannot run
 * (the real PE parser is Rust's) are answered over the same bytes by the shared scan stub, and by a small stand-in for
 * the import scan that reads the `steam_api(64).dll` import name out of the bytes.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the default
 * run recomputes and compares byte for byte.
 */
import { readFileSync, readdirSync } from 'fs'
import { dirname, join, relative, sep } from 'path'
import { bridgeDirectLaunchVerdict } from 'backend/storeManagers/steam/bridge/directLaunchBridge'
import { createAnonymousPicsSource } from 'backend/storeManagers/steam/session/anonPics'
import { buildImportPe } from 'backend/storeManagers/steam/bridge/__tests__/fixtures/importPe'
import type { BridgeDirectLaunchInput } from 'backend/storeManagers/steam/bridge/directLaunchVerdictCore'
import { logError, logInfo, logWarning } from 'backend/logger'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  seedFiles as seedProfileFiles,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'
import { seedBridgeBottle } from 'backend/testUtils/steamBridgeOracle/fixtureTrees'
import {
  HEAD_APP,
  createHeadRig,
  headExePath,
  scriptHeadScans,
  seedKnownFix
} from 'backend/testUtils/steamBridgeOracle/headRig'

/**
 * What each probe module answered since the last take. The wrappers run the real function and note the answer; the
 * factories below are hoisted, so the list is `mock`-prefixed.
 */
const mockProbeCalls: Array<{
  probe: string
  args: Record<string, unknown>
  answer: unknown
}> = []

/**
 * A probe's answer as JSON holds it, with an `undefined` (a member, or the whole answer) kept visible as `<undefined>`:
 * the verdict tells "could not tell" (`undefined`) from "none" (`null`), and JSON would drop the first.
 */
function mockMarkUndefined(answer: unknown): unknown {
  return answer === undefined
    ? '<undefined>'
    : (JSON.parse(
        JSON.stringify(answer, (_key, value: unknown) =>
          value === undefined ? '<undefined>' : value
        )
      ) as unknown)
}

jest.mock('backend/storeManagers/steam/bridge/drm/drmScanExe', () => {
  const actual = jest.requireActual(
    'backend/storeManagers/steam/bridge/drm/drmScanExe'
  )
  return {
    ...actual,
    detectLaunchDrmWrapper: async (
      rust: unknown,
      bottleDir: string,
      exePath: string
    ) => {
      const answer = await actual.detectLaunchDrmWrapper(
        rust,
        bottleDir,
        exePath
      )
      mockProbeCalls.push({
        probe: 'detectLaunchDrmWrapper',
        args: { bottleDir, exePath },
        answer: mockMarkUndefined(answer)
      })
      return answer
    }
  }
})

jest.mock('backend/storeManagers/steam/bridge/shimDrmWrapper', () => {
  const actual = jest.requireActual(
    'backend/storeManagers/steam/bridge/shimDrmWrapper'
  )
  return {
    ...actual,
    detectExeSteamDrm: async (
      rust: unknown,
      appId: string,
      exePath: string
    ) => {
      const answer = await actual.detectExeSteamDrm(rust, appId, exePath)
      mockProbeCalls.push({
        probe: 'detectExeSteamDrm',
        args: { appId, exePath },
        answer: mockMarkUndefined(answer)
      })
      return answer
    }
  }
})

jest.mock('backend/storeManagers/steam/bridge/importScan', () => {
  const actual = jest.requireActual(
    'backend/storeManagers/steam/bridge/importScan'
  )
  return {
    ...actual,
    scanSteamApiImports: async (
      rust: unknown,
      appId: string,
      exePath: string,
      caller?: string
    ) => {
      const answer = await actual.scanSteamApiImports(
        rust,
        appId,
        exePath,
        caller
      )
      mockProbeCalls.push({
        probe: 'scanSteamApiImports',
        args: { appId, exePath },
        answer: mockMarkUndefined(answer)
      })
      return answer
    }
  }
})

jest.mock('backend/storeManagers/steam/bridge/bridgeScan', () => {
  const actual = jest.requireActual(
    'backend/storeManagers/steam/bridge/bridgeScan'
  )
  return {
    ...actual,
    findRuntimeLoadedSteamApiDlls: async (
      root: string,
      extraRoots: string[],
      scanDeps: unknown
    ) => {
      const answer = await actual.findRuntimeLoadedSteamApiDlls(
        root,
        extraRoots,
        scanDeps
      )
      mockProbeCalls.push({
        probe: 'findRuntimeLoadedSteamApiDlls',
        args: { root, extraRoots },
        answer: mockMarkUndefined(answer)
      })
      return answer
    }
  }
})

jest.mock('backend/logger', () => ({
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: new Proxy({}, { get: (_target, key) => String(key) })
}))

const FAMILY = 'direct_bridge_verdict'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the
 * floor.
 */
const DIRECT_BRIDGE_VERDICT_FLOOR = 31

const ID = (name: string): string => `direct_bridge_verdict--${name}`

/** The game's folder under `steamapps/common` and its exe, as the head rig names them. */
const INSTALLDIR = 'Launch Fixture Game'
const EXE_NAME = 'LaunchFixture.exe'

/** The `steam_direct_launch_verdict` record shape the cache writes. */
interface CacheRecord {
  v: number
  kind: string
  installPath: string
  buildid: string
  verdict: unknown
  computedAt: number
}

/** The PE a case writes, by what it holds. */
type ExeKind =
  | 'clean'
  | 'steam-api'
  | 'steam-api64'
  | 'bind'
  | 'ceg'
  | 'not-a-pe'

/** One synthetic PE: its bytes and the recipe a reader sees beside them. */
function buildExe(kind: ExeKind): {
  bytes: Buffer
  recipe: Record<string, unknown> | null
} {
  const KERNEL = 'kernel32.dll'
  switch (kind) {
    case 'clean':
      return {
        bytes: buildImportPe({ plus: false, dlls: [KERNEL] }),
        recipe: { kind: 'import', plus: false, dlls: [KERNEL] }
      }
    case 'steam-api':
      return {
        bytes: buildImportPe({ plus: false, dlls: [KERNEL, 'steam_api.dll'] }),
        recipe: { kind: 'import', plus: false, dlls: [KERNEL, 'steam_api.dll'] }
      }
    case 'steam-api64':
      return {
        bytes: buildImportPe({
          plus: true,
          dlls: [KERNEL, 'steam_api64.dll']
        }),
        recipe: {
          kind: 'import',
          plus: true,
          dlls: [KERNEL, 'steam_api64.dll']
        }
      }
    case 'bind': {
      // The import PE's one section is `.idata`; renaming it `.bind` is what a SteamStub-wrapped exe's section table shows.
      const bytes = buildImportPe({ plus: false, dlls: [KERNEL] })
      const section = 0x80 + 24 + 224
      expect(bytes.subarray(section, section + 6).toString('latin1')).toBe(
        '.idata'
      )
      Buffer.from('.bind\0\0\0', 'latin1').copy(bytes, section)
      return {
        bytes,
        recipe: {
          kind: 'import',
          plus: false,
          dlls: [KERNEL],
          sectionName: '.bind'
        }
      }
    }
    case 'ceg':
      return {
        bytes: buildImportPe({
          plus: false,
          dlls: [KERNEL],
          trailingAscii: 'STEAM_SPLIT_GUID'
        }),
        recipe: {
          kind: 'import',
          plus: false,
          dlls: [KERNEL],
          trailingAscii: 'STEAM_SPLIT_GUID'
        }
      }
    case 'not-a-pe':
      return { bytes: Buffer.from('this is not a PE file\n'), recipe: null }
  }
}

/** The cached record a case starts from, by what it holds. */
type CachedRecord = (ctx: { gameDir: string }) => Partial<CacheRecord> & {
  verdict: unknown
}

/** A PICS launch entry as the anonymous product info carries it. */
type PicsLaunch = Record<
  string,
  {
    executable: string
    arguments?: string
    workingdir?: string
    oslist?: string
  }
>

interface VerdictCase {
  id: string
  /** The exe the case writes. `none` leaves the file out (the resolver still names it). Default `clean`. */
  exe?: ExeKind | 'none'
  /** Text files in the game folder (path relative to it). */
  files?: Record<string, string>
  /** More PEs in the game folder (path relative to it). */
  binaries?: Record<string, ExeKind>
  /** The title's local tier-1 known fix. */
  fix?: Record<string, unknown>
  host?: NodeJS.Platform
  /** The hand-off carries no install path. */
  noInstallPath?: boolean
  /** The hand-off's buildid. Default `1234567`. */
  buildid?: string
  /** The Play's connectivity reading: offline skips the PICS read. */
  offline?: boolean
  /** The PICS launch entries the anonymous client answers (default: no entry). */
  pics?: PicsLaunch
  /** The anonymous product info reply, whole (wins over `pics`). */
  picsReply?: unknown
  /** The stored `steam_direct_launch_verdict` record before the case. */
  cached?: CachedRecord
  /** Rust channel replies by name: a value, or a function of the request args (it may throw). Win over the defaults. */
  rust?: (ctx: { exePath: string; gameDir: string }) => Record<string, unknown>
  /** How many times the verdict is asked for in a row. Default 1. */
  calls?: number
}

const rejects = (message: string) => (): never => {
  throw new Error(message)
}

const APPLIES_CACHED: CachedRecord = () => ({
  verdict: {
    applies: true,
    kind: 'bridge',
    warning: 'none',
    launch: { args: ['-cached'] }
  }
})

const CASES: VerdictCase[] = [
  // ---- the host and install gates ----
  {
    id: ID('host-unsupported-linux'),
    host: 'linux',
    exe: 'none'
  },
  {
    id: ID('not-installed-no-install-path'),
    noInstallPath: true,
    exe: 'none'
  },
  // ---- the verdict reasons ----
  {
    // The tracer: a clean title applies with no warning, over a real PE, and its record is cached.
    id: ID('clean-applies-with-no-warning'),
    exe: 'clean'
  },
  {
    id: ID('known-fix-ceg-steam-drm'),
    exe: 'none',
    fix: { drm: 'ceg' }
  },
  {
    id: ID('exe-unresolved-applies-unknown-and-is-not-cached'),
    exe: 'none',
    rust: () => ({ steambridge_resolve_launch_exe: { exe: null } })
  },
  {
    id: ID('exe-resolver-rejects-applies-unknown'),
    exe: 'none',
    rust: () => ({
      steambridge_resolve_launch_exe: rejects('steambridge:not-ready scripted')
    })
  },
  {
    id: ID('exe-missing-from-the-bottle-applies-unknown'),
    exe: 'none'
  },
  {
    id: ID('exe-not-a-pe-applies-unknown'),
    exe: 'not-a-pe'
  },
  {
    id: ID('steamstub-bind-section-steam-drm'),
    exe: 'bind'
  },
  {
    id: ID('ceg-markers-steam-drm'),
    exe: 'ceg'
  },
  {
    id: ID('steam-api-import-applies-with-the-steam-api-warning'),
    exe: 'steam-api'
  },
  {
    id: ID('steam-api64-import-applies-with-the-steam-api-warning'),
    exe: 'steam-api64'
  },
  {
    id: ID('import-scan-error-applies-unknown'),
    exe: 'clean',
    rust: () => ({
      scan_steam_api_imports: rejects('scan:unavailable scripted')
    })
  },
  {
    // A runtime-loaded steam_api dll beside the exe (the exe itself imports nothing).
    id: ID('runtime-loaded-steam-api-dll-beside-the-exe'),
    exe: 'clean',
    files: { 'steam_api64.dll': 'runtime-loaded steam_api64 fixture\n' }
  },
  {
    // The Unreal layout: the dll sits six folders down, past the walk's depth, and a shipping exe holds the real import.
    id: ID('runtime-loaded-steam-api-dll-unreal-layout'),
    exe: 'clean',
    binaries: {
      'Fixture/Binaries/Win64/Fixture-Win64-Shipping.exe': 'clean'
    },
    files: {
      'Engine/Binaries/ThirdParty/Steamworks/Steamv153/Win64/steam_api64.dll':
        'unreal steam_api64 fixture\n'
    }
  },
  {
    id: ID('unreal-layout-shipping-exe-with-steamstub-is-steam-drm'),
    exe: 'clean',
    binaries: {
      'Fixture/Binaries/Win64/Fixture-Win64-Shipping.exe': 'bind'
    },
    files: {
      'Engine/Binaries/ThirdParty/Steamworks/Steamv153/Win64/steam_api64.dll':
        'unreal steam_api64 fixture\n'
    }
  },
  // ---- the PICS launch entry ----
  {
    id: ID('pics-windows-entry-arguments-split-with-quotes'),
    exe: 'clean',
    pics: {
      '0': {
        executable: 'Fixture.app/Contents/MacOS/Fixture',
        arguments: '-mac',
        oslist: 'macos'
      },
      '1': {
        executable: EXE_NAME,
        arguments: '-windowed -name "Player One" "" -x',
        oslist: 'windows'
      }
    }
  },
  {
    id: ID('pics-entry-without-an-oslist-is-the-windows-fallback'),
    exe: 'clean',
    pics: {
      '0': { executable: EXE_NAME, arguments: '  -a   -b  ' }
    }
  },
  {
    id: ID('pics-public-only-entry-reads-as-no-entry'),
    exe: 'clean',
    picsReply: {
      ok: true,
      result: {
        apps: {
          [HEAD_APP]: {
            missingToken: true,
            appinfo: {
              config: { launch: { '0': { executable: EXE_NAME } } }
            }
          }
        }
      }
    }
  },
  {
    id: ID('pics-read-fails-warns-and-goes-on'),
    exe: 'clean',
    picsReply: { ok: false, kind: 'timeout' }
  },
  {
    id: ID('pics-skipped-when-offline'),
    exe: 'clean',
    offline: true,
    pics: { '0': { executable: EXE_NAME, arguments: '-never-read' } }
  },
  // ---- the cache ----
  {
    id: ID('cache-v4-hit-answered-without-probes'),
    exe: 'none',
    cached: APPLIES_CACHED
  },
  {
    id: ID('cache-hit-steam-drm-honoured'),
    exe: 'none',
    cached: () => ({ verdict: { applies: false, reason: 'steam-drm' } })
  },
  {
    id: ID('cache-write-then-hit'),
    exe: 'clean',
    calls: 2
  },
  {
    id: ID('cache-other-buildid-recomputed'),
    exe: 'clean',
    cached: () => ({
      buildid: '7654321',
      verdict: { applies: false, reason: 'steam-drm' }
    })
  },
  {
    id: ID('cache-other-install-path-recomputed'),
    exe: 'clean',
    cached: ({ gameDir }) => ({
      installPath: `${gameDir}-old`,
      verdict: { applies: false, reason: 'steam-drm' }
    })
  },
  {
    id: ID('cache-other-no-recomputed'),
    exe: 'clean',
    cached: () => ({ verdict: { applies: false, reason: 'not-installed' } })
  },
  {
    id: ID('cache-stale-version-recomputed'),
    exe: 'clean',
    cached: () => ({
      v: 3,
      verdict: {
        applies: true,
        kind: 'bridge',
        warning: 'none',
        launch: { args: [] }
      }
    })
  },
  {
    id: ID('cache-unknown-warning-record-ignored'),
    exe: 'clean',
    cached: () => ({
      verdict: {
        applies: true,
        kind: 'bridge',
        warning: 'unknown',
        launch: { args: [] }
      }
    })
  },
  {
    id: ID('cache-malformed-launch-args-recomputed'),
    exe: 'clean',
    cached: () => ({
      verdict: {
        applies: true,
        kind: 'bridge',
        warning: 'none',
        launch: { args: [1, 2] }
      }
    })
  },
  {
    id: ID('empty-buildid-never-cached'),
    exe: 'clean',
    buildid: ''
  }
]

const CASE_IDS = CASES.map((c) => c.id)

/** The `{ level, message }` list of the logger mock's calls since the last take, in call order across the three levels. */
function captureLogs(): { take(): Array<{ level: string; message: string }> } {
  const levels = [
    ['info', logInfo as unknown as jest.Mock],
    ['warn', logWarning as unknown as jest.Mock],
    ['error', logError as unknown as jest.Mock]
  ] as const
  const seen = new Map<string, number>(
    levels.map(([level, mock]) => [level, mock.mock.calls.length])
  )
  return {
    take() {
      const entries: Array<{ level: string; message: string; order: number }> =
        []
      for (const [level, mock] of levels) {
        const from = seen.get(level) ?? 0
        mock.mock.calls.slice(from).forEach((call, i) => {
          entries.push({
            level,
            message: String(call[0]),
            order: mock.mock.invocationCallOrder[from + i] ?? 0
          })
        })
        seen.set(level, mock.mock.calls.length)
      }
      return entries
        .sort((a, b) => a.order - b.order)
        .map(({ level, message }) => ({ level, message }))
    }
  }
}

/**
 * The import scan of the bytes of `exePath`: the shared scan stub does not answer `scan_steam_api_imports`, so this
 * reads the `steam_api(64).dll` import name out of the file, as the Rust scanner reads it from the import table.
 */
function scanImportsOf(args: unknown): unknown {
  const { exePath } = (args as [{ exePath: string }])[0]
  const text = readFileSync(exePath).toString('latin1')
  const dll = text.includes('steam_api64.dll')
    ? 'steam_api64.dll'
    : text.includes('steam_api.dll')
      ? 'steam_api.dll'
      : null
  return {
    status: 'ok',
    arch: dll === 'steam_api64.dll' ? 'x64' : dll ? 'x86' : 'none',
    dll,
    symbols: [],
    diagnostics: []
  }
}

/** The product info reply for the PICS launch entries of the case. */
const picsReplyOf = (
  appId: string,
  launch: PicsLaunch | undefined
): unknown => ({
  ok: true,
  result: {
    apps: launch
      ? {
          [appId]: {
            appinfo: {
              config: {
                launch: Object.fromEntries(
                  Object.entries(launch).map(([key, entry]) => [
                    key,
                    {
                      executable: entry.executable,
                      ...(entry.arguments !== undefined
                        ? { arguments: entry.arguments }
                        : {}),
                      ...(entry.workingdir !== undefined
                        ? { workingdir: entry.workingdir }
                        : {}),
                      ...(entry.oslist !== undefined
                        ? { config: { oslist: entry.oslist } }
                        : {})
                    }
                  ])
                )
              }
            }
          }
        }
      : {},
    unknownApps: []
  }
})

/** Every file under `dir`, as `<HOME>`-relative forward-slash paths. */
function walkFiles(home: string, dir: string): string[] {
  const out: string[] = []
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = join(dir, entry.name)
    if (entry.isDirectory()) out.push(...walkFiles(home, full))
    else out.push(relative(home, full).split(sep).join('/'))
  }
  return out.sort()
}

async function runCase(
  p: SteamBridgeOracleProfile,
  def: VerdictCase
): Promise<{
  seed: Record<string, string>
  config: Record<string, unknown>
  stores: Record<string, unknown>
  steps: GoldenStep[]
}> {
  const appId = HEAD_APP
  const exePath = headExePath(p, appId)
  const gameDir = dirname(exePath)

  // The game folder: the exe, the extra PEs and the text files. The PEs' bytes are the seed's `binaries`.
  const binaryKinds: Record<string, ExeKind> = {
    ...(def.exe === 'none' ? {} : { [EXE_NAME]: def.exe ?? 'clean' }),
    ...(def.binaries ?? {})
  }
  const built = Object.fromEntries(
    Object.entries(binaryKinds).map(([rel, kind]) => [rel, buildExe(kind)])
  )
  seedBridgeBottle(p.home, appId, {
    installdir: INSTALLDIR,
    files: {
      ...(def.files ?? {}),
      ...Object.fromEntries(
        Object.entries(built).map(([rel, exe]) => [rel, exe.bytes])
      )
    }
  })
  const gameRel = relative(p.home, gameDir).split(sep).join('/')
  const binaryRels = new Set(
    Object.keys(built)
      .filter((rel) => built[rel]?.recipe !== null)
      .map((rel) => `${gameRel}/${rel}`)
  )
  const files: Record<string, string> = {}
  const binaries: Record<string, { recipe: unknown; hex: string }> = {}
  for (const rel of walkFiles(
    p.home,
    join(
      p.home,
      'Library',
      'Application Support',
      'CrossOver',
      'Bottles',
      `GameLibSteamBridge-${appId}`
    )
  )) {
    const abs = join(p.home, ...rel.split('/'))
    if (binaryRels.has(rel)) {
      const key = rel.slice(gameRel.length + 1)
      binaries[rel] = {
        recipe: built[key]?.recipe ?? null,
        hex: readFileSync(abs).toString('hex')
      }
    } else {
      files[rel] = readFileSync(abs, 'utf8').split(p.home).join('<HOME>')
    }
  }
  const fixSeed = def.fix ? seedKnownFix(p, appId, def.fix) : {}

  const storeSeed: Record<string, unknown> = {}
  if (def.cached) {
    const given = def.cached({ gameDir })
    const entry = {
      v: 4,
      kind: 'bridge',
      installPath: gameDir,
      buildid: '1234567',
      computedAt: p.nowMs,
      ...given
    }
    p.stores.steam.steamDirectLaunchVerdictStore.set(appId, entry as never)
    storeSeed.steam_direct_launch_verdict = { [appId]: entry }
  }
  // The stores' own files are part of the seeded tree, not of the first step.
  seedProfileFiles(p, {})

  // The scan channels over the real files of the profile; the import scan over the bytes.
  scriptHeadScans(p)
  p.scriptRust('scan_steam_api_imports', scanImportsOf)
  p.scriptRust('steambridge_resolve_launch_exe', { exe: exePath })
  p.scriptRust(
    'steamcm_anon_product_info',
    def.picsReply ?? picsReplyOf(appId, def.pics)
  )
  for (const [channel, reply] of Object.entries(
    def.rust?.({ exePath, gameDir }) ?? {}
  )) {
    p.scriptRust(channel, reply)
  }

  const logs = captureLogs()
  const rig = createHeadRig(
    p,
    { appId, offline: def.offline },
    jest.fn() as unknown as jest.Mock
  )
  // The PICS read goes through the real anonymous source over the scripted Rust seam.
  Object.assign(rig.deps, {
    anonymousClient: createAnonymousPicsSource(p.rustDeps)
  })
  mockProbeCalls.splice(0)

  const input = {
    appId,
    host: def.host ?? 'darwin',
    kind: 'bridge',
    ...(def.noInstallPath ? {} : { installPath: gameDir }),
    buildid: def.buildid ?? '1234567'
  } as BridgeDirectLaunchInput

  const steps: GoldenStep[] = []
  for (let call = 0; call < (def.calls ?? 1); call += 1) {
    const answer = await bridgeDirectLaunchVerdict(rig.handle, input)
    const step = recordStep(p, 'verdict', input, {})
    step.result = {
      answer,
      probes: mockProbeCalls.splice(0),
      cache: JSON.parse(
        JSON.stringify(
          p.stores.steam.steamDirectLaunchVerdictStore.get(appId) ?? null
        )
      ) as unknown,
      logs: logs.take()
    }
    steps.push(step)
  }
  return {
    seed: { ...files, ...fixSeed },
    config: { appId, ...(Object.keys(binaries).length ? { binaries } : {}) },
    stores: storeSeed,
    steps
  }
}

describe('steam bridge oracle: direct_bridge_verdict', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile(async (p) => {
      const { seed, config, stores, steps } = await runCase(p, def)
      const recorded = JSON.stringify(steps)
      expect(recorded).not.toContain('/Users/')
      // A verdict that reaches a channel the case did not script would be swallowed by its own catch and logged.
      expect(recorded).not.toContain('unscripted')
      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, {
          family: FAMILY,
          case: def.id,
          tag: 'none',
          seed: { config, files: seed, stores },
          steps
        }),
        MODE
      )
    })
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, DIRECT_BRIDGE_VERDICT_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, DIRECT_BRIDGE_VERDICT_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, DIRECT_BRIDGE_VERDICT_FLOOR)
  })
})
