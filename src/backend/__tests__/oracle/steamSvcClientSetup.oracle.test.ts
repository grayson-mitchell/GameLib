/**
 * The Steam client setup oracle (90-06, D-14, D-06, D-17): `ensureSteamClientReady` and
 * `startGuidedClientInstall` recorded from the real TypeScript before the Rust port (90-09).
 *
 * What a golden pins: the readiness verdict per platform (`ready`, `needs-install`, `needs-launch`),
 * the `steamClientSetupRequired` payload each one emits, a non-numeric appId rejected with no event,
 * and the guided install: the download call, the `steamSetupDownloadProgress` sequence, the argv the
 * installer would be launched with and the link-out on Linux.
 *
 * T-90-15: the guided install would spawn an elevated OS installer. The recorder injects a recording
 * `spawnAsync` and `openExternal` (both are deps the function takes), so no spawn ever executes: the
 * argv and the URLs are recorded as `outcomes` and pinned. The network is the one other seam. The
 * function reaches `downloadFile` through `backend/utils` and takes no downloader dep, so the call is
 * replaced with a `jest.spyOn` of that export (not a `jest.mock`): the stub answers the progress
 * callback with the ticks a case names and writes nothing. T-21-20: every URL a case records starts
 * with `https://`.
 *
 * The readiness cases run the real `SteamUser.isSteamClientInstalled`. Its darwin and linux probe
 * reads fixed absolute paths (`/Applications/Steam.app`, `/usr/bin/steam`, `~/.steam/steam`) that a
 * developer's own machine may hold, so `graceful-fs`'s `existsSync` is spied: a call on one of those
 * paths is answered by the case and recorded as an `existsSync` outcome (the home spelled `<HOME>`),
 * and every other call goes to the real file system under the fake HOME. On win32 the probe is
 * `<defaultSteamPath>/steam.exe`, which is a real seeded file.
 *
 * `GAMELIB_WRITE_STEAMSVC_GOLDEN=1` writes the goldens (TS only, never from Rust); the default
 * compares. A wrong-looking recorded behaviour is recorded as it is and listed as a D-18 candidate
 * in the plan's SUMMARY; it is never fixed inside a golden diff.
 */
import { mkdirSync, writeFileSync } from 'fs'
import { homedir } from 'os'
import { dirname, join } from 'path'
import {
  ensureSteamClientReady,
  startGuidedClientInstall
} from 'backend/storeManagers/steam/clientSetup'
import {
  STEAM_DOWNLOAD_URL,
  STEAM_INSTALL_PATHS,
  STEAM_SETUP_EXE_URL
} from 'backend/storeManagers/steam/constants'
import * as utils from 'backend/utils'
import {
  assertManifest,
  expectEmptyCasesToFail,
  normalisePaths,
  recordStep,
  retiredCases,
  steamSvcGoldenMode,
  syncManifest,
  withSteamSvcOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenCase,
  type GoldenStep,
  type SteamSvcOracleProfile
} from 'backend/testUtils/steamServicesOracle/harness'
import { createTestGlobalConfig } from 'backend/testUtils/testConfig'
import { createTestSteamUser } from 'backend/testUtils/testSteamUser'

/** The module object the code under test reads `existsSync` from (the namespace import is read-only). */
const gracefulFs =
  jest.requireActual<typeof import('graceful-fs')>('graceful-fs')

const FAMILY = 'client_setup'
const MODE = steamSvcGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
export const CLIENT_SETUP_FLOOR = 23

const REFRESH_DURING_INSTALL: GateTag = 'refresh-during-install'

type OraclePlatform = 'darwin' | 'linux' | 'win32'

/** The Steam root of the injected platform, relative to HOME. */
const STEAM_ROOT_REL: Record<OraclePlatform, string> = {
  darwin: 'Library/Application Support/Steam',
  linux: '.local/share/Steam',
  win32: 'Program Files (x86)/Steam'
}

const VDF = '"libraryfolders"\n{\n}\n'

// ---------------------------------------------------------------------------------------------
// The case model
// ---------------------------------------------------------------------------------------------

/** What the download stub does: a list of `[bytes, speed, percent]` ticks, then optionally fails. */
interface DownloadScript {
  ticks: Array<[number, number, number]>
  fails?: string
}

/** What the recording `spawnAsync` answers. */
interface SpawnScript {
  code?: number
  stderr?: string
  throws?: string
}

interface Ctx {
  p: SteamSvcOracleProfile
  platform: OraclePlatform
  /** The defaultSteamPath the case configured (an absolute path inside HOME, or blank). */
  steamRoot: string
  /** Closes one step. */
  step(op: string, input: unknown, result: unknown): void
  /** One `ensureSteamClientReady(appId)`. */
  ensure(appId: string): Promise<void>
  /** One `startGuidedClientInstall()`. */
  guided(): Promise<void>
}

interface ClientSetupCase {
  id: string
  tag: GateTag
  platform: OraclePlatform
  /** The Steam client is installed (the probe answers true). */
  installed?: boolean
  /** `steamapps/libraryfolders.vdf` exists under the Steam root. */
  vdf?: boolean
  /** `defaultSteamPath` is blank. */
  blankSteamPath?: boolean
  /** Files under HOME (the installer payload already downloaded). */
  files?: Record<string, string>
  download?: DownloadScript
  spawn?: SpawnScript
  /** `openExternal` rejects with this message. */
  openFails?: string
  run(c: Ctx): Promise<void>
}

const TICKS: Array<[number, number, number]> = [
  [1048576, 524288, 25],
  [2097152, 524288, 50],
  [4194304, 524288, 100]
]

/** The readiness cases of one platform. */
function readinessCases(platform: OraclePlatform): ClientSetupCase[] {
  const run = async (c: Ctx): Promise<void> => c.ensure('220')
  return [
    {
      id: `client_setup--ready-${platform}`,
      tag: REFRESH_DURING_INSTALL,
      platform,
      installed: true,
      vdf: true,
      run
    },
    {
      id: `client_setup--needs-install-${platform}`,
      tag: REFRESH_DURING_INSTALL,
      platform,
      installed: false,
      vdf: false,
      run
    },
    {
      id: `client_setup--needs-launch-${platform}`,
      tag: REFRESH_DURING_INSTALL,
      platform,
      installed: true,
      vdf: false,
      run
    }
  ]
}

/** The payload a guided install downloads, relative to HOME. */
const payloadRel = (platform: OraclePlatform): string =>
  `steam_store/redist/${platform === 'darwin' ? 'steam.dmg' : 'SteamSetup.exe'}`

function clientSetupCases(): ClientSetupCase[] {
  return [
    // The tracer: the ready verdict on macOS.
    ...readinessCases('darwin'),
    ...readinessCases('linux'),
    ...readinessCases('win32'),
    {
      id: 'client_setup--blank-steam-path-win32',
      tag: REFRESH_DURING_INSTALL,
      platform: 'win32',
      blankSteamPath: true,
      installed: false,
      vdf: false,
      run: (c) => c.ensure('220')
    },
    {
      id: 'client_setup--non-numeric-appid',
      tag: 'none',
      platform: 'darwin',
      installed: false,
      vdf: false,
      async run(c) {
        // No event for any of them, and no probe is read.
        for (const appId of ['', 'abc', '220; rm -rf', '../220', '-1']) {
          await c.ensure(appId)
        }
      }
    },
    // -- the guided install --------------------------------------------------------------------
    {
      id: 'client_setup--guided-darwin',
      tag: REFRESH_DURING_INSTALL,
      platform: 'darwin',
      download: { ticks: TICKS },
      run: (c) => c.guided()
    },
    {
      id: 'client_setup--guided-win32',
      tag: REFRESH_DURING_INSTALL,
      platform: 'win32',
      download: { ticks: TICKS },
      run: (c) => c.guided()
    },
    {
      id: 'client_setup--guided-linux-link-out',
      tag: REFRESH_DURING_INSTALL,
      platform: 'linux',
      run: (c) => c.guided()
    },
    {
      id: 'client_setup--guided-download-fails',
      tag: REFRESH_DURING_INSTALL,
      platform: 'win32',
      download: {
        ticks: [TICKS[0] as [number, number, number]],
        fails: 'boom'
      },
      run: (c) => c.guided()
    },
    {
      id: 'client_setup--guided-spawn-fails',
      tag: REFRESH_DURING_INSTALL,
      platform: 'win32',
      download: { ticks: TICKS },
      // UAC declined: PowerShell exits non-zero.
      spawn: { code: 1, stderr: 'The operation was canceled by the user.' },
      run: (c) => c.guided()
    },
    {
      id: 'client_setup--guided-win32-spawn-throws',
      tag: REFRESH_DURING_INSTALL,
      platform: 'win32',
      download: { ticks: TICKS },
      spawn: { throws: 'spawn powershell ENOENT' },
      run: (c) => c.guided()
    },
    {
      id: 'client_setup--guided-darwin-spawn-fails',
      tag: REFRESH_DURING_INSTALL,
      platform: 'darwin',
      download: { ticks: TICKS },
      spawn: { code: 1, stderr: 'The file could not be opened.' },
      run: (c) => c.guided()
    },
    {
      id: 'client_setup--guided-darwin-download-fails',
      tag: REFRESH_DURING_INSTALL,
      platform: 'darwin',
      download: { ticks: [], fails: 'Failed to get headers' },
      run: (c) => c.guided()
    },
    {
      id: 'client_setup--guided-darwin-already-downloaded',
      tag: REFRESH_DURING_INSTALL,
      platform: 'darwin',
      // The payload is on disk from an earlier attempt: no download, no progress, straight to `open`.
      files: { [payloadRel('darwin')]: 'synthetic dmg\n' },
      download: { ticks: TICKS },
      run: (c) => c.guided()
    },
    {
      id: 'client_setup--guided-win32-already-downloaded',
      tag: REFRESH_DURING_INSTALL,
      platform: 'win32',
      files: { [payloadRel('win32')]: 'synthetic exe\n' },
      download: { ticks: TICKS },
      run: (c) => c.guided()
    },
    {
      id: 'client_setup--guided-win32-progress-clamped',
      tag: REFRESH_DURING_INSTALL,
      platform: 'win32',
      // The percent is rounded and clamped to 0..100; a non-finite one is 0.
      download: {
        ticks: [
          [1000, 500, 12.6],
          [2000, 500, 140],
          [3000, 500, -5],
          [4000, 500, Number.NaN]
        ]
      },
      run: (c) => c.guided()
    },
    {
      id: 'client_setup--guided-linux-link-out-fails',
      tag: REFRESH_DURING_INSTALL,
      platform: 'linux',
      openFails: 'no handler for https',
      run: (c) => c.guided()
    }
  ]
}

// ---------------------------------------------------------------------------------------------
// The runner
// ---------------------------------------------------------------------------------------------

async function runCase(c: ClientSetupCase): Promise<GoldenCase> {
  return withSteamSvcOracleProfile(
    async (p) => {
      const home = p.home
      const platform = c.platform
      const steamRootRel = STEAM_ROOT_REL[platform]
      const steamRoot = c.blankSteamPath ? '' : join(home, steamRootRel)

      // Files: the win32 client is a real `steam.exe`; the vdf and any payload are seeded files.
      const files: Record<string, string> = { ...(c.files ?? {}) }
      if (!c.blankSteamPath) {
        if (platform === 'win32' && c.installed) {
          files[`${steamRootRel}/steam.exe`] = 'synthetic steam.exe\n'
        }
        if (c.vdf) files[`${steamRootRel}/steamapps/libraryfolders.vdf`] = VDF
      }
      for (const [rel, text] of Object.entries(files)) {
        const abs = join(home, rel)
        mkdirSync(dirname(abs), { recursive: true })
        writeFileSync(abs, text)
      }

      const homeSpelling = (path: string): string =>
        path.startsWith(homedir())
          ? `<HOME>${path.slice(homedir().length)}`
          : path

      // The darwin and linux install probe: answered by the case and recorded, never read from the host.
      const probePaths = new Set<string>(STEAM_INSTALL_PATHS[platform] ?? [])
      const realExists = gracefulFs.existsSync.bind(gracefulFs)
      const existsSpy = jest
        .spyOn(gracefulFs, 'existsSync')
        .mockImplementation((path) => {
          if (typeof path === 'string' && probePaths.has(path)) {
            p.recordOutcome('existsSync', homeSpelling(path))
            return c.installed === true
          }
          return realExists(path)
        })
      // `jest.replaceProperty` cannot restore `process.platform` (read-only): swap the descriptor.
      const platformBefore = Object.getOwnPropertyDescriptor(
        process,
        'platform'
      )
      Object.defineProperty(process, 'platform', {
        value: platform,
        configurable: true
      })

      const download = c.download ?? { ticks: [] }
      const downloadSpy = jest
        .spyOn(utils, 'downloadFile')
        .mockImplementation(({ url, dest, progressCallback }) => {
          p.recordOutcome('downloadFile', { url, dest })
          for (const [bytes, speed, percent] of download.ticks) {
            progressCallback?.(bytes, speed, percent, 0)
          }
          return download.fails
            ? Promise.reject(new Error(download.fails))
            : Promise.resolve()
        })

      try {
        const config = createTestGlobalConfig({ defaultSteamPath: steamRoot })
        const user = createTestSteamUser({ stores: p.stores, config })
        const emit = ((channel: string, ...args: unknown[]) => {
          p.emits.push({
            channel,
            args: JSON.parse(JSON.stringify(args)) as unknown[]
          })
          return true
        }) as never
        const spawn = c.spawn ?? {}
        const spawnAsync = ((cmd: string, args: string[], opts?: unknown) => {
          p.recordOutcome('spawnAsync', cmd, args, opts ?? null)
          if (spawn.throws) return Promise.reject(new Error(spawn.throws))
          return Promise.resolve({
            code: spawn.code ?? 0,
            stdout: '',
            stderr: spawn.stderr ?? ''
          })
        }) as never
        const openExternal = {
          openExternal: (url: string) => {
            p.recordOutcome('openExternal', url)
            return c.openFails
              ? Promise.reject(new Error(c.openFails))
              : Promise.resolve()
          }
        } as never

        const steps: GoldenStep[] = []
        const step = (op: string, input: unknown, result: unknown): void => {
          steps.push(recordStep(p, op, input, result))
        }
        const ctx: Ctx = {
          p,
          platform,
          steamRoot,
          step,
          ensure: async (appId) => {
            const result = await ensureSteamClientReady(
              { config, steamUser: user, sendFrontendMessage: emit },
              appId
            )
            step('ensureSteamClientReady', { appId }, result)
          },
          guided: async () => {
            const result = await startGuidedClientInstall({
              spawnAsync,
              runner: {
                run: () => Promise.reject(new Error('runner is not used'))
              } as never,
              openExternal,
              sendFrontendMessage: emit,
              paths: { steamSupportPath: join(home, 'steam_store') }
            })
            step('startGuidedClientInstall', {}, result)
          }
        }
        await c.run(ctx)
        return {
          family: FAMILY,
          case: c.id,
          tag: c.tag,
          platform,
          seed: {
            config: normalisePaths({ defaultSteamPath: steamRoot }, home),
            metadata: null,
            files: normalisePaths(
              Object.fromEntries(
                Object.entries(files).sort(([a], [b]) =>
                  a < b ? -1 : a > b ? 1 : 0
                )
              ),
              home
            )
          },
          steps: normalisePaths(steps, home)
        }
      } finally {
        downloadSpy.mockRestore()
        existsSpy.mockRestore()
        if (platformBefore) {
          Object.defineProperty(process, 'platform', platformBefore)
        }
      }
    },
    { platform: c.platform }
  )
}

// ---------------------------------------------------------------------------------------------
// The oracle
// ---------------------------------------------------------------------------------------------

describe('steam services oracle: client_setup', () => {
  const cases = clientSetupCases()
  const retired = retiredCases(FAMILY, [], MODE)
  const produced = new Map<string, GoldenCase>()

  it.each(
    cases.filter((c) => !retired.has(c.id)).map((c) => [c.id, c] as const)
  )('%s', async (_id, c) => {
    const golden = await runCase(c)
    produced.set(c.id, golden)
    writeOrCompareGolden(FAMILY, c.id, golden, MODE)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    const ids = cases.map((c) => c.id)
    syncManifest(FAMILY, ids, CLIENT_SETUP_FLOOR, MODE)
    assertManifest(FAMILY, ids, CLIENT_SETUP_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, CLIENT_SETUP_FLOOR)
  })

  describe('what the plan pins, asserted on the recorded cases', () => {
    const steps = (id: string): GoldenStep[] => {
      const golden = produced.get(id)
      if (!golden) throw new Error(`${id} was not recorded`)
      return golden.steps
    }
    const outcomes = (id: string) => steps(id).flatMap((s) => s.outcomes)
    const spawns = (id: string) =>
      outcomes(id).filter((o) => o.call === 'spawnAsync')

    it('the win32 guided install is PowerShell Start-Process -Verb RunAs, with no silent flag', () => {
      const [spawn] = spawns('client_setup--guided-win32')
      expect(spawn?.args[0]).toBe('powershell')
      const argv = spawn?.args[1] as string[]
      expect(argv).toContain('Start-Process')
      expect(argv.join(' ')).toContain('-Verb RunAs')
      expect(argv.join(' ')).not.toMatch(/\/(S|VERYSILENT|SILENT)\b/i)
      expect(argv).not.toContain('-Wait')
    })

    it('the darwin guided install opens the downloaded dmg', () => {
      const [spawn] = spawns('client_setup--guided-darwin')
      expect(spawn?.args[0]).toBe('open')
      expect(spawn?.args[1]).toEqual(['<HOME>/steam_store/redist/steam.dmg'])
    })

    it('the linux guided install links out and spawns nothing', () => {
      const id = 'client_setup--guided-linux-link-out'
      expect(spawns(id)).toEqual([])
      expect(outcomes(id)).toEqual([
        { call: 'openExternal', args: [STEAM_DOWNLOAD_URL] }
      ])
      expect(steps(id)[0]?.result).toEqual({ status: 'link-opened' })
    })

    it('the win32 installer URL is the pinned constant', () => {
      const [download] = outcomes('client_setup--guided-win32').filter(
        (o) => o.call === 'downloadFile'
      )
      expect((download?.args[0] as { url: string }).url).toBe(
        STEAM_SETUP_EXE_URL
      )
    })

    it('every URL a case records is https (T-21-20)', () => {
      let seen = 0
      for (const golden of produced.values()) {
        for (const o of golden.steps.flatMap((s) => s.outcomes)) {
          const url =
            o.call === 'downloadFile'
              ? (o.args[0] as { url: string }).url
              : o.call === 'openExternal'
                ? (o.args[0] as string)
                : null
          if (url === null) continue
          seen++
          expect(url.startsWith('https://')).toBe(true)
        }
      }
      expect(seen).toBeGreaterThan(0)
    })

    it('no spawn is ever the installer itself, only `open` or `powershell`', () => {
      for (const golden of produced.values()) {
        for (const o of golden.steps.flatMap((s) => s.outcomes)) {
          if (o.call === 'spawnAsync') {
            expect(['open', 'powershell']).toContain(o.args[0])
          }
        }
      }
    })

    it('a non-numeric appId sends no event and reads no probe', () => {
      for (const s of steps('client_setup--non-numeric-appid')) {
        expect(s.emits).toEqual([])
        expect(s.outcomes).toEqual([])
      }
    })

    it('the progress sequence is running, running..., done', () => {
      const states = steps('client_setup--guided-win32')[0]?.emits.map(
        (e) => (e.args[0] as { state: string }).state
      )
      expect(states).toEqual([
        'running',
        'running',
        'running',
        'running',
        'done'
      ])
    })
  })
})
