/**
 * Quick 261120-uzn: GOG setup's elevated steps run under ONE UAC prompt on Windows.
 *
 * Windows only: every describe is skipped elsewhere, so the ubuntu CI never runs this file.
 * Real temp files, an injected recording spawnAsync; no module is mocked and nothing is spawned.
 */
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'

// Jest's project-wide manual mock of i18next returns the key; the dialog text is the point here, so use the real one.
jest.unmock('i18next')

import i18next from 'i18next'
import { initHeadless } from 'backend/logger'
import { createTestAppPaths } from 'backend/testUtils/testAppPaths'
import { createFakeClock, type FakeClock } from 'backend/testUtils/fakeClock'
import setup, {
  SETUP_PERMISSION_NOTICE_LEAD_MS,
  type SetupDeps
} from '../setup'
import GOGGame from '../games'
import type { GOGManagerDeps } from '../library'
import { deriveGogPaths } from '../constants'

const winDescribe = process.platform === 'win32' ? describe : describe.skip

const ID = '1207658930'

async function initI18n(): Promise<void> {
  if (!i18next.isInitialized) {
    await i18next.init({
      lng: 'en',
      fallbackLng: 'en',
      ns: ['gamelib'],
      defaultNS: 'gamelib',
      resources: { en: { gamelib: {} } }
    })
  }
}

interface SpawnCall {
  command: string
  args: string[]
}

/**
 * 261205-arm: a clock that records each timer as `gap:<ms>` into the shared ordered events list,
 * then delegates to a fake clock. Unless the gap is held, it fires at once by advancing the fake
 * clock, so a case that does not care about the wait runs straight through it. `armed` resolves
 * when the first timer is set, so a held case waits for the wait itself, not for a count of turns
 * that a loaded machine can outrun (setup reads files on the threadpool before it gets there).
 */
function recordingClock(
  events: string[],
  holdGap = false
): { clock: FakeClock; fake: FakeClock; armed: Promise<void> } {
  const fake = createFakeClock()
  let arm: () => void = () => undefined
  const armed = new Promise<void>((resolve) => {
    arm = resolve
  })
  const clock: FakeClock = {
    ...fake,
    setTimeout(fn, ms, opts) {
      events.push(`gap:${ms}`)
      const handle = fake.setTimeout(fn, ms, opts)
      arm()
      if (!holdGap) fake.advance(ms)
      return handle
    }
  }
  return { clock, fake, armed }
}

/** Yields real event-loop turns until `done()` holds, bounded so a wrong guess cannot hang. */
async function turnsUntil(done: () => boolean, max: number): Promise<void> {
  for (let i = 0; i < max && !done(); i++) {
    await new Promise((resolve) => setImmediate(resolve))
  }
}

winDescribe('261120-uzn GOG setup batches its elevated steps', () => {
  const root = mkdtempSync(join(tmpdir(), 'gamelib-gog-setup-elev-'))
  const paths = createTestAppPaths(root)
  const { gogdlConfigPath, gogRedistPath } = deriveGogPaths(paths)
  // The install folder name holds a space.
  const installPath = join(root, 'games', 'Some Game')

  beforeAll(async () => {
    initHeadless()
    await initI18n()
    mkdirSync(installPath, { recursive: true })
    mkdirSync(join(gogdlConfigPath, 'manifests'), { recursive: true })
    mkdirSync(join(gogRedistPath, '__redist', 'ISI'), { recursive: true })
    writeFileSync(
      join(gogdlConfigPath, 'manifests', ID),
      JSON.stringify({
        version: 2,
        scriptInterpreter: true,
        dependencies: ['MSVC2017', 'MSVC2017_x64'],
        products: [{ productId: ID }]
      })
    )
    writeFileSync(
      join(gogRedistPath, '__redist', 'ISI', 'scriptinterpreter.exe'),
      'x'
    )
    writeFileSync(
      join(gogRedistPath, '.gogdl-redist-manifest'),
      JSON.stringify({
        depots: ['MSVC2017', 'MSVC2017_x64'].map((dependencyId) => ({
          dependencyId,
          readableName: dependencyId,
          executable: { path: `${dependencyId}\\setup.exe`, arguments: '/q' }
        }))
      })
    )
  })

  afterAll(() => {
    rmSync(root, { recursive: true, force: true })
  })

  const GAP = `gap:${SETUP_PERMISSION_NOTICE_LEAD_MS}`

  function build(
    opts: {
      codes?: number[]
      answers?: number[]
      holdGap?: boolean
      noticeThrows?: boolean
    } = {}
  ): {
    deps: SetupDeps
    calls: SpawnCall[]
    dialogCalls: Record<string, unknown>[]
    notices: { title?: string; body?: string }[]
    events: string[]
    clock: FakeClock
    armed: Promise<void>
  } {
    const dialogCalls: Record<string, unknown>[] = []
    // 261204-bjw: the notice and the elevated spawn record into one ordered list.
    const events: string[] = []
    const notices: { title?: string; body?: string }[] = []
    const answers = [...(opts.answers ?? [])]
    const calls: SpawnCall[] = []
    const codes = [...(opts.codes ?? [])]
    // 261205-arm: the notice's lead records as `gap:<ms>` into the same ordered list.
    const { clock, fake, armed } = recordingClock(events, opts.holdGap)
    const info = {
      app_name: ID,
      title: 'Some Game',
      is_installed: true,
      install: {
        platform: 'windows',
        install_path: installPath,
        language: 'en-US',
        buildId: '42',
        version: '1.0',
        installedDLCs: []
      }
    }
    const deps = {
      paths,
      libraryManagers: { gog: { getGameInfo: () => info } },
      gameConfigs: { get: () => ({ config: {} }) },
      dialogs: {
        showMessageBox: (options: Record<string, unknown>) => {
          dialogCalls.push(options)
          return Promise.resolve({ response: answers.shift() ?? 1 })
        }
      },
      notifications: {
        show: (options: { title?: string; body?: string }) => {
          if (opts.noticeThrows) throw new Error('no host')
          notices.push(options)
          events.push('notice')
        }
      },
      clock,
      sendFrontendMessage: () => undefined,
      appRuntime: { events: { emit: () => undefined } },
      spawnAsync: (command: string, args: string[]) => {
        calls.push({ command, args })
        events.push('spawn')
        const code = codes.shift() ?? 0
        return Promise.resolve({ code, stdout: '', stderr: code ? 'x' : '' })
      }
    } as unknown as SetupDeps
    return { deps, calls, dialogCalls, notices, events, clock: fake, armed }
  }

  function decode(statement: string): string[] {
    const encoded = /'-EncodedCommand','([A-Za-z0-9+/=]+)'/.exec(statement)?.[1]
    return Buffer.from(encoded as string, 'base64')
      .toString('utf16le')
      .split('\n')
  }

  it('runs the interpreter and both redists under one elevated spawn', async () => {
    const { deps, calls, notices, events } = build()

    await expect(setup(deps, ID)).resolves.toEqual({
      failedElevatedSteps: 0
    })

    // 261204-bjw: one notice naming the game goes out before the one elevated spawn.
    // 261205-arm: and the notice's lead runs between them.
    expect(events).toEqual(['notice', GAP, 'spawn'])
    expect(notices[0]?.body).toContain('Some Game')
    expect(calls).toHaveLength(1)
    expect(calls[0]?.command).toBe('powershell')
    const statement = calls[0]?.args[3] as string
    expect(statement.match(/-Verb RunAs/g)).toHaveLength(1)
    expect(statement).toContain('-EncodedCommand')
    const lines = decode(statement)
    expect(lines).toHaveLength(3)
    expect(lines[0]).toContain('scriptinterpreter.exe')
    expect(lines[0]).toContain(`/ProductId=${ID}`)
    expect(lines[0]).toContain(
      `-WorkingDirectory '${installPath.replaceAll("'", "''")}'`
    )
    expect(lines[1]).toContain('MSVC2017\\setup.exe')
    expect(lines[2]).toContain('MSVC2017_x64\\setup.exe')
    for (const line of lines.slice(1)) {
      expect(line).toContain(`-WorkingDirectory '${gogRedistPath}'`)
    }
  })

  it('queues only the interpreter step when redists are skipped, and elevates it directly', async () => {
    const { deps, calls, events } = build()

    await expect(setup(deps, ID, undefined, false)).resolves.toEqual({
      failedElevatedSteps: 0
    })

    // 261204-bjw: a single-step setup gets the notice too, before its spawn.
    // 261205-arm: with the same lead.
    expect(events).toEqual(['notice', GAP, 'spawn'])
    expect(calls).toHaveLength(1)
    const args = calls[0]?.args as string[]
    expect(args.join(' ')).not.toContain('-EncodedCommand')
    expect(args[0]).toBe('-NoProfile')
    expect(args[3]).toContain('scriptinterpreter.exe')
    expect(args[3]).toContain('-Verb RunAs')
  })

  it('resolves the failed count when the elevated launch exits non-zero', async () => {
    const { deps, calls, dialogCalls, notices } = build({
      codes: [1],
      answers: [1]
    })

    await expect(setup(deps, ID)).resolves.toEqual({ failedElevatedSteps: 1 })

    expect(notices).toHaveLength(1)
    expect(calls).toHaveLength(1)
    expect(dialogCalls).toHaveLength(1)
    expect(dialogCalls[0]?.message).toContain('Some Game')
  })

  it('runs the same steps again when Try again is chosen, and finishes clean', async () => {
    const { deps, calls, dialogCalls } = build({ codes: [1, 0], answers: [0] })

    await expect(setup(deps, ID)).resolves.toEqual({ failedElevatedSteps: 0 })

    expect(calls).toHaveLength(2)
    expect(calls[1]?.args).toEqual(calls[0]?.args)
    expect(dialogCalls).toHaveLength(1)
  })

  it('261204-bjw 261205-arm sends the notice and its lead once: Try again gets no second notice and no second gap', async () => {
    const { deps, events } = build({ codes: [1, 0], answers: [0] })

    await expect(setup(deps, ID)).resolves.toEqual({ failedElevatedSteps: 0 })

    expect(events).toEqual(['notice', GAP, 'spawn', 'spawn'])
  })

  it('261205-arm the elevated spawn waits for the lead', async () => {
    const { deps, calls, events, clock, armed } = build({ holdGap: true })

    const running = setup(deps, ID)
    await armed
    expect(clock.pendingCount()).toBe(1)

    expect(events).toEqual(['notice', GAP])
    expect(calls).toHaveLength(0)
    // The wait's timer has no keep-alive reason: the boot clock unrefs it (D-02).
    expect(clock.keepAliveReasons()).toEqual([])

    clock.advance(SETUP_PERMISSION_NOTICE_LEAD_MS - 1)
    await turnsUntil(() => calls.length > 0, 20)
    expect(calls).toHaveLength(0)

    clock.advance(1)
    await expect(running).resolves.toEqual({ failedElevatedSteps: 0 })
    expect(events).toEqual(['notice', GAP, 'spawn'])
  })

  it('261205-arm a notice that throws gets no gap', async () => {
    const { deps, events } = build({ noticeThrows: true })

    await expect(setup(deps, ID)).resolves.toEqual({ failedElevatedSteps: 0 })

    expect(events).toEqual(['spawn'])
  })

  it('261204-bjw sends no notice when nothing is elevated', async () => {
    const { deps, events } = build()

    // No manifest file exists for this id, so nothing is queued.
    await expect(setup(deps, 'no-manifest-261204-bjw')).resolves.toEqual({
      failedElevatedSteps: 0
    })

    expect(events).toEqual([])
  })
})

winDescribe(
  '261129-21q GOGGame.install reports a declined setup prompt as a failed install',
  () => {
    const root = mkdtempSync(join(tmpdir(), 'gamelib-gog-install-declined-'))
    const paths = createTestAppPaths(root)
    const { gogdlConfigPath, gogRedistPath } = deriveGogPaths(paths)
    const gamesRoot = join(root, 'games')
    const installPath = join(gamesRoot, 'Some Game')

    beforeAll(async () => {
      initHeadless()
      await initI18n()
      mkdirSync(installPath, { recursive: true })
      mkdirSync(join(gogdlConfigPath, 'manifests'), { recursive: true })
      mkdirSync(join(gogRedistPath, '__redist', 'ISI'), { recursive: true })
      writeFileSync(
        join(gogdlConfigPath, 'manifests', ID),
        JSON.stringify({
          version: 2,
          scriptInterpreter: true,
          dependencies: [],
          products: [{ productId: ID }]
        })
      )
      writeFileSync(
        join(gogRedistPath, '__redist', 'ISI', 'scriptinterpreter.exe'),
        'x'
      )
      writeFileSync(
        join(gogRedistPath, '.gogdl-redist-manifest'),
        JSON.stringify({ depots: [] })
      )
    })

    afterAll(() => {
      rmSync(root, { recursive: true, force: true })
    })

    it('resolves error, drops the installed record and keeps the files', async () => {
      let installed: { appName: string }[] = []
      let refreshed = 0
      const sent: [string, unknown][] = []
      const spawns: string[][] = []
      const notices: unknown[] = []
      const info: Record<string, unknown> = {
        app_name: ID,
        title: 'Some Game',
        folder_name: 'Some Game',
        is_installed: false,
        install: { is_dlc: false }
      }
      const deps = {
        paths,
        config: { getSettings: () => ({}) },
        onlineMonitor: { isOnline: () => true },
        gogRuntime: {
          credentials: {
            getFresh: () =>
              Promise.resolve({
                access_token: 't',
                refresh_token: 'r',
                expires_in: 3600,
                loginTime: Date.now(),
                user_id: 'u',
                username: 'n'
              })
          },
          resumeBaselines: { clearResumeBaseline: () => undefined }
        },
        stores: {
          gog: {
            privateBranchesStore: { get: () => '' },
            installedGamesStore: {
              get: () => installed,
              set: (_key: string, value: { appName: string }[]) => {
                installed = value
              }
            }
          }
        },
        libraryManagers: {
          gog: {
            runRunnerCommand: () => Promise.resolve({ stdout: '', stderr: '' }),
            getInstallInfo: () =>
              Promise.resolve({
                game: { version: '1.0', buildId: '42' },
                manifest: { versionEtag: 'e' }
              }),
            getGameInfo: () => info,
            refreshInstalled: () => {
              refreshed++
            }
          }
        },
        gameConfigs: { get: () => ({ config: {} }) },
        dialogs: { showMessageBox: () => Promise.resolve({ response: 1 }) },
        notifications: {
          show: (options: unknown) => {
            notices.push(options)
          }
        },
        // 261205-arm: the notice's lead fires at once on this clock.
        clock: recordingClock([]).clock,
        sendFrontendMessage: (channel: string, payload: unknown) => {
          sent.push([channel, payload])
        },
        appRuntime: { events: { emit: () => undefined } },
        spawnAsync: (_command: string, args: string[]) => {
          spawns.push(args)
          return Promise.resolve({ code: 1, stdout: '', stderr: 'x' })
        }
      } as unknown as GOGManagerDeps

      const result = await new GOGGame(ID, deps).install({
        path: gamesRoot,
        platformToInstall: 'Windows',
        installLanguage: 'en-US',
        installDlcs: []
      })

      expect(result.status).toBe('error')
      expect(typeof result.error).toBe('string')
      expect(spawns).toHaveLength(1)
      // 261204-bjw: one setup-permission notice alongside the one elevated spawn.
      expect(
        notices.filter(
          (n) =>
            (n as { title?: string }).title ===
            'Windows will ask for permission'
        )
      ).toHaveLength(1)
      expect(installed.some((entry) => entry.appName === ID)).toBe(false)
      expect(info.is_installed).toBe(false)
      expect(info.install).toEqual({ is_dlc: false })
      expect(refreshed).toBeGreaterThan(0)
      expect(sent.some(([channel]) => channel === 'pushGameToLibrary')).toBe(
        true
      )
      expect(existsSync(installPath)).toBe(true)
    })
  }
)
