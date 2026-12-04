/**
 * Quick 261203-nwx: an Amazon install whose Windows setup did not finish must not be reported as an
 * installed game, and a failed post-install program raises Try again / Install anyway / Cancel.
 * Every OS: real temp folders, plain fakes, no module mocked and no process spawned. The win32-only
 * end to end cases are in setupPostInstall.win32.test.ts.
 */
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'

import { initHeadless } from 'backend/logger'
import type { SpawnAsync } from 'backend/spawnAsync'
// Jest's project-wide manual mock of i18next returns the key; the dialog text is the point here, so use the real one.
jest.unmock('i18next')

import i18next from 'i18next'
import setup, { askNileSetupRetry, runNileWindowsPostInstall } from '../setup'
import { createTestAppRuntime } from 'backend/testUtils/testAppRuntime'
import { withdrawNileInstallAfterSetupFailure } from '../games'
import { runPostInstallActionsWithRetry } from '../windowsPostInstall'

const ID = 'amzn1.adg.product.nwx'

const root = mkdtempSync(join(tmpdir(), 'gamelib-nile-setup-failure-'))

const FOLDER = 'C:\\Games\\Some Game'

beforeAll(async () => {
  initHeadless()
  if (!i18next.isInitialized) {
    await i18next.init({
      lng: 'en',
      fallbackLng: 'en',
      ns: ['gamelib'],
      defaultNS: 'gamelib',
      resources: { en: { gamelib: {} } }
    })
  }
})

afterAll(() => {
  rmSync(root, { recursive: true, force: true })
})

describe('261203-nwx withdrawNileInstallAfterSetupFailure', () => {
  it('takes the game out of the installed record, refreshes the library and leaves the files on disk', () => {
    const installDir = join(root, 'games', 'Some Game')
    mkdirSync(installDir, { recursive: true })
    writeFileSync(join(installDir, 'game.exe'), 'x')

    const calls: unknown[][] = []
    const deps = {
      libraryManagers: {
        nile: {
          removeFromInstalledConfig: (appName: string) => {
            calls.push(['removeFromInstalledConfig', appName])
          },
          refreshInstalled: () => {
            calls.push(['refreshInstalled'])
          },
          installState: (appName: string, state: boolean) => {
            calls.push(['installState', appName, state])
          }
        }
      },
      sendFrontendMessage: (channel: string, payload: unknown) => {
        calls.push(['sendFrontendMessage', channel, payload])
      }
    } as unknown as Parameters<typeof withdrawNileInstallAfterSetupFailure>[0]

    const result = withdrawNileInstallAfterSetupFailure(
      deps,
      ID,
      'Some Game',
      2
    )

    expect(result.status).toBe('error')
    expect(result.error).toContain('setup')
    expect(calls).toEqual([
      ['removeFromInstalledConfig', ID],
      ['refreshInstalled'],
      ['installState', ID, false],
      ['sendFrontendMessage', 'refreshLibrary', 'nile']
    ])
    expect(existsSync(join(installDir, 'game.exe'))).toBe(true)
  })
})

type Answer = 'retry' | 'keep' | 'cancel'

/**
 * A fake spawnAsync: each Command answers the exit codes queued for it, one per spawn, and the
 * last one repeats. Every spawn's Command and argv is recorded.
 */
function scripted(codes: Record<string, number[]>): {
  spawnAsync: SpawnAsync
  spawns: { command: string; argv: string[] }[]
} {
  const spawns: { command: string; argv: string[] }[] = []
  const spawnAsync = ((_command: string, argv: string[]) => {
    const statement = argv[3] as string
    const command = /-FilePath '([^']*)'/.exec(statement)?.[1] as string
    spawns.push({ command, argv })
    const queue = codes[command] as number[]
    const code = queue.length > 1 ? (queue.shift() as number) : queue[0]
    return Promise.resolve({
      code: 0,
      stdout: `GAMELIB-POSTINSTALL-EXIT:${code}\r\n`,
      stderr: ''
    })
  }) as unknown as SpawnAsync
  return { spawnAsync, spawns }
}

function answering(...answers: Answer[]): {
  askRetry: () => Promise<Answer>
  asked: () => number
} {
  let asked = 0
  return {
    askRetry: () => {
      asked++
      return Promise.resolve(answers.shift() ?? 'cancel')
    },
    asked: () => asked
  }
}

const A = { Command: 'a.exe', Args: ['/q'] }
const B = { Command: 'b.exe', Args: ['/quiet', 'x y'] }
const C = { Command: 'c.exe', Args: [] }

describe('261203-nwx runPostInstallActionsWithRetry', () => {
  it('asks nothing when every action passes', async () => {
    const { spawnAsync, spawns } = scripted({
      'a.exe': [0],
      'b.exe': [0],
      'c.exe': [3010]
    })
    const ask = answering()

    const result = await runPostInstallActionsWithRetry(
      { spawnAsync },
      [A, B, C],
      FOLDER,
      ask.askRetry
    )

    expect(result).toEqual({
      blockingFailures: 0,
      acceptedFailures: 0,
      attempts: 1
    })
    expect(spawns).toHaveLength(3)
    expect(ask.asked()).toBe(0)
  })

  it('re-runs only the failed actions, in order and with byte-identical argv, on Try again', async () => {
    const { spawnAsync, spawns } = scripted({
      'a.exe': [5, 0],
      'b.exe': [0],
      'c.exe': [7, 0]
    })
    const ask = answering('retry')

    const result = await runPostInstallActionsWithRetry(
      { spawnAsync },
      [A, B, C],
      FOLDER,
      ask.askRetry
    )

    expect(result).toEqual({
      blockingFailures: 0,
      acceptedFailures: 0,
      attempts: 2
    })
    expect(ask.asked()).toBe(1)
    expect(spawns.map((s) => s.command)).toEqual([
      'a.exe',
      'b.exe',
      'c.exe',
      'a.exe',
      'c.exe'
    ])
    expect(spawns[3]?.argv).toEqual(spawns[0]?.argv)
    expect(spawns[4]?.argv).toEqual(spawns[2]?.argv)
  })

  it('keeps the game on Install anyway, counting the failures it accepted', async () => {
    const { spawnAsync, spawns } = scripted({
      'a.exe': [5],
      'b.exe': [0],
      'c.exe': [7]
    })
    const ask = answering('keep')

    const result = await runPostInstallActionsWithRetry(
      { spawnAsync },
      [A, B, C],
      FOLDER,
      ask.askRetry
    )

    expect(result).toEqual({
      blockingFailures: 0,
      acceptedFailures: 2,
      attempts: 1
    })
    expect(spawns).toHaveLength(3)
  })

  it('reports the failures left as blocking on Cancel, and runs nothing more', async () => {
    const { spawnAsync, spawns } = scripted({
      'a.exe': [5],
      'b.exe': [0],
      'c.exe': [0]
    })
    const ask = answering('cancel')

    const result = await runPostInstallActionsWithRetry(
      { spawnAsync },
      [A, B, C],
      FOLDER,
      ask.askRetry
    )

    expect(result).toEqual({
      blockingFailures: 1,
      acceptedFailures: 0,
      attempts: 1
    })
    expect(spawns).toHaveLength(3)
  })

  it('asks after every round while a failure persists, each round running only what still failed', async () => {
    const { spawnAsync, spawns } = scripted({
      'a.exe': [5, 5, 5],
      'b.exe': [5, 0],
      'c.exe': [0]
    })
    const ask = answering('retry', 'retry', 'cancel')

    const result = await runPostInstallActionsWithRetry(
      { spawnAsync },
      [A, B, C],
      FOLDER,
      ask.askRetry
    )

    expect(result).toEqual({
      blockingFailures: 1,
      acceptedFailures: 0,
      attempts: 3
    })
    expect(ask.asked()).toBe(3)
    expect(spawns.map((s) => s.command)).toEqual([
      'a.exe',
      'b.exe',
      'c.exe',
      'a.exe',
      'b.exe',
      'a.exe'
    ])
  })

  it('spawns nothing and asks nothing for no actions', async () => {
    const { spawnAsync, spawns } = scripted({})
    const ask = answering()

    const result = await runPostInstallActionsWithRetry(
      { spawnAsync },
      [],
      FOLDER,
      ask.askRetry
    )

    expect(result).toEqual({
      blockingFailures: 0,
      acceptedFailures: 0,
      attempts: 0
    })
    expect(spawns).toHaveLength(0)
    expect(ask.asked()).toBe(0)
  })

  it('lets a rejected spawn propagate and asks nothing', async () => {
    const ask = answering('retry')
    const spawnAsync = (() =>
      Promise.reject(new Error('spawn powershell ENOENT'))) as SpawnAsync

    await expect(
      runPostInstallActionsWithRetry({ spawnAsync }, [A], FOLDER, ask.askRetry)
    ).rejects.toThrow('ENOENT')
    expect(ask.asked()).toBe(0)
  })
})

describe('261203-nwx askNileSetupRetry', () => {
  function build(answer: { response: number } | Error): {
    deps: Parameters<typeof askNileSetupRetry>[0]
    options: Record<string, unknown>[]
  } {
    const options: Record<string, unknown>[] = []
    const deps = {
      dialogs: {
        showMessageBox: (opts: Record<string, unknown>) => {
          options.push(opts)
          return answer instanceof Error
            ? Promise.reject(answer)
            : Promise.resolve(answer)
        }
      }
    } as unknown as Parameters<typeof askNileSetupRetry>[0]
    return { deps, options }
  }

  it('offers Try again, Install anyway and Cancel, with Cancel as the safe dismissal', async () => {
    const { deps, options } = build({ response: 0 })

    await askNileSetupRetry(deps, 'Tom & Jerry')

    expect(options).toHaveLength(1)
    expect(options[0]).toMatchObject({
      type: 'warning',
      title: "Setup didn't finish",
      buttons: ['Try again', 'Install anyway', 'Cancel'],
      defaultId: 0,
      cancelId: 2
    })
    expect(options[0]?.message).toContain('Tom & Jerry')
    expect(options[0]?.message).not.toContain('&amp;')
  })

  it.each([
    [0, 'retry'],
    [1, 'keep'],
    [2, 'cancel'],
    [7, 'cancel']
  ])('maps response %i to %s', async (response, expected) => {
    const { deps } = build({ response })
    await expect(askNileSetupRetry(deps, 'Some Game')).resolves.toBe(expected)
  })

  it('reads a rejected dialog as Cancel', async () => {
    const { deps } = build(new Error('transport closed'))
    await expect(askNileSetupRetry(deps, 'Some Game')).resolves.toBe('cancel')
  })

  it('reads missing dialogs as Cancel', async () => {
    await expect(
      askNileSetupRetry(
        {} as Parameters<typeof askNileSetupRetry>[0],
        'Some Game'
      )
    ).resolves.toBe('cancel')
  })
})

describe('261203-nwx setup() with nothing to run', () => {
  it('resolves no blocking failures and spawns nothing when fuel.json lists no PostInstall', async () => {
    let spawned = 0
    const deps = {
      libraryManagers: {
        nile: {
          getGameInfo: () => ({
            title: 'Some Game',
            install: { install_path: FOLDER }
          }),
          fetchFuelJSON: () => ({ PostInstall: [] })
        }
      },
      spawnAsync: () => {
        spawned++
        return Promise.resolve({ code: 0, stdout: '', stderr: '' })
      }
    } as unknown as Parameters<typeof setup>[0]

    await expect(setup(deps, ID)).resolves.toEqual({ blockingFailures: 0 })
    expect(spawned).toBe(0)
  })
})

describe('261205-cdu runNileWindowsPostInstall', () => {
  /**
   * One shared order: the watchdog pause (`awaiting:true|false`), each post-install launch and each
   * question. Exit codes come from `scripted`, answers off their queue.
   */
  function build(codes: Record<string, number[]>, answers: number[]) {
    const order: string[] = []
    const appRuntime = createTestAppRuntime()
    appRuntime.events.on(`installAwaitingUser-${ID}`, (awaiting: boolean) => {
      order.push(`awaiting:${awaiting}`)
    })
    const inner = scripted(codes)
    const spawnAsync = ((...args: Parameters<SpawnAsync>) => {
      const result = inner.spawnAsync(...args)
      order.push(`spawn ${inner.spawns[inner.spawns.length - 1]?.command}`)
      return result
    }) as SpawnAsync
    const deps = {
      appRuntime,
      spawnAsync,
      dialogs: {
        showMessageBox: () => {
          order.push('ask')
          return Promise.resolve({ response: answers.shift() ?? 2 })
        }
      }
    } as unknown as Parameters<typeof runNileWindowsPostInstall>[0]
    return { deps, order, spawns: inner.spawns }
  }

  it('261205-cdu pauses the stall watchdog across every launch and question, ending after Try again', async () => {
    const { deps, order } = build({ 'a.exe': [5, 0] }, [0])

    await expect(
      runNileWindowsPostInstall(deps, ID, 'Some Game', FOLDER, [A])
    ).resolves.toEqual({ blockingFailures: 0 })

    expect(order).toEqual([
      'awaiting:true',
      'spawn a.exe',
      'ask',
      'spawn a.exe',
      'awaiting:false'
    ])
  })

  it('261205-cdu ends the pause after a Cancel, reporting the blocking failure', async () => {
    const { deps, order } = build({ 'a.exe': [5] }, [2])

    await expect(
      runNileWindowsPostInstall(deps, ID, 'Some Game', FOLDER, [A])
    ).resolves.toEqual({ blockingFailures: 1 })

    expect(order.slice(-2)).toEqual(['ask', 'awaiting:false'])
  })

  it('261205-cdu with nothing to run spawns and asks nothing, and the pause stays balanced', async () => {
    const { deps, order, spawns } = build({}, [])

    await expect(
      runNileWindowsPostInstall(deps, ID, 'Some Game', FOLDER, [])
    ).resolves.toEqual({ blockingFailures: 0 })

    expect(spawns).toHaveLength(0)
    expect(order).toEqual(['awaiting:true', 'awaiting:false'])
  })
})
