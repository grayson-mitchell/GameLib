/**
 * Quick 261129-21q: a GOG setup whose elevated launch failed (a declined UAC prompt) must not be
 * reported as an installed game. Every OS: real temp folders, plain fakes, no module mocked and
 * no process spawned. The win32-only end to end case is in setupElevation.win32.test.ts.
 */
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'

import { initHeadless } from 'backend/logger'
// Jest's project-wide manual mock of i18next returns the key; the dialog text is the point here, so use the real one.
jest.unmock('i18next')

import i18next from 'i18next'
import setup, {
  announceDlcRemovalElevation,
  announceSetupElevation,
  announceUninstallElevation,
  askSetupElevationRetry,
  flushElevatedSetupSteps,
  SETUP_PERMISSION_NOTICE_LEAD_MS,
  waitForPermissionNotice,
  type SetupDeps
} from '../setup'
import { createFakeClock } from 'backend/testUtils/fakeClock'
import { createTestAppRuntime } from 'backend/testUtils/testAppRuntime'
import { withdrawInstallAfterSetupFailure } from '../games'
import type { GOGManagerDeps } from '../library'

const ID = '1207658930'
const OTHER = '999'

const root = mkdtempSync(join(tmpdir(), 'gamelib-gog-setup-failure-'))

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

describe('261129-21q withdrawInstallAfterSetupFailure', () => {
  it('takes the installed record back out and leaves the downloaded files on disk', () => {
    const installDir = join(root, 'games', 'Some Game')
    mkdirSync(installDir, { recursive: true })
    writeFileSync(join(installDir, 'game.exe'), 'x')

    let installed: { appName: string }[] = [{ appName: ID }, { appName: OTHER }]
    let refreshed = 0
    const sent: [string, unknown][] = []
    const deps = {
      stores: {
        gog: {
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
          refreshInstalled: () => {
            refreshed++
          }
        }
      },
      sendFrontendMessage: (channel: string, payload: unknown) => {
        sent.push([channel, payload])
      }
    } as unknown as Pick<
      GOGManagerDeps,
      'stores' | 'libraryManagers' | 'sendFrontendMessage'
    >
    const gameInfo = {
      app_name: ID,
      title: 'Some Game',
      is_installed: true,
      install: { install_path: installDir }
    } as unknown as Parameters<typeof withdrawInstallAfterSetupFailure>[2]

    const result = withdrawInstallAfterSetupFailure(deps, ID, gameInfo, 1)

    expect(result.status).toBe('error')
    expect(result.error).toContain('setup')
    expect(installed).toEqual([{ appName: OTHER }])
    expect(refreshed).toBe(1)
    expect(gameInfo.is_installed).toBe(false)
    expect(gameInfo.install).toEqual({ is_dlc: false })
    expect(sent).toEqual([['pushGameToLibrary', gameInfo]])
    expect(existsSync(join(installDir, 'game.exe'))).toBe(true)
  })
})

describe('261129-21q setup() with nothing to elevate', () => {
  it('resolves no failed elevated steps and spawns nothing for a non-windows install', async () => {
    let spawned = 0
    const deps = {
      libraryManagers: {
        gog: {
          getGameInfo: () => ({
            app_name: ID,
            title: 'Some Game',
            install: { platform: 'linux' }
          })
        }
      },
      spawnAsync: () => {
        spawned++
        return Promise.resolve({ code: 0, stdout: '', stderr: '' })
      }
    } as unknown as SetupDeps

    await expect(setup(deps, ID)).resolves.toEqual({ failedElevatedSteps: 0 })
    expect(spawned).toBe(0)
  })
})

describe('261129-21q askSetupElevationRetry', () => {
  function build(answer: { response: number } | Error): {
    deps: Parameters<typeof askSetupElevationRetry>[0]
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
    } as unknown as Parameters<typeof askSetupElevationRetry>[0]
    return { deps, options }
  }

  it('offers Try again and Cancel, with Cancel as the safe dismissal', async () => {
    const { deps, options } = build({ response: 0 })

    await askSetupElevationRetry(deps, 'Tom & Jerry')

    expect(options).toHaveLength(1)
    expect(options[0]).toMatchObject({
      type: 'warning',
      title: "Setup didn't finish",
      buttons: ['Try again', 'Cancel'],
      cancelId: 1
    })
    expect(options[0]?.message).toContain('Tom & Jerry')
    expect(options[0]?.message).not.toContain('&amp;')
  })

  it('resolves true for Try again and false for Cancel', async () => {
    await expect(
      askSetupElevationRetry(build({ response: 0 }).deps, 'G')
    ).resolves.toBe(true)
    await expect(
      askSetupElevationRetry(build({ response: 1 }).deps, 'G')
    ).resolves.toBe(false)
  })

  it('reads a failed dialog as Cancel', async () => {
    await expect(
      askSetupElevationRetry(build(new Error('no shell')).deps, 'G')
    ).resolves.toBe(false)
  })
})

describe('261204-bjw announceSetupElevation', () => {
  it('sends one plain-text notice naming the game, with the title unescaped', () => {
    const shown: { title?: string; body?: string }[] = []
    const deps = {
      notifications: {
        show: (options: { title?: string; body?: string }) => {
          shown.push(options)
        }
      }
    } as unknown as Parameters<typeof announceSetupElevation>[0]

    // 261205-arm (D-04): true says the notice went out, so the caller waits for it.
    expect(announceSetupElevation(deps, "Tom & Jerry's Game")).toBe(true)

    expect(shown).toHaveLength(1)
    expect(shown[0]?.title).toBe('Windows will ask for permission')
    expect(shown[0]?.body).toContain("Tom & Jerry's Game")
    expect(shown[0]?.body).toContain('Windows PowerShell')
    expect(shown[0]?.body).not.toContain('&amp;')
    expect(shown[0]?.body).not.toContain('&#39;')
  })

  it('swallows a throwing notifications service', () => {
    const deps = {
      notifications: {
        show: () => {
          throw new Error('no host')
        }
      }
    } as unknown as Parameters<typeof announceSetupElevation>[0]

    // 261205-arm (D-04): false from the catch, so no wait follows a notice that never went out.
    // Returning at all also proves it did not throw.
    expect(announceSetupElevation(deps, 'G')).toBe(false)
  })
})

describe('261205-bgm announceUninstallElevation', () => {
  it('261205-bgm sends one plain-text notice naming the game, with the title unescaped', () => {
    const shown: { title?: string; body?: string }[] = []
    const deps = {
      notifications: {
        show: (options: { title?: string; body?: string }) => {
          shown.push(options)
        }
      }
    } as unknown as Parameters<typeof announceUninstallElevation>[0]

    // True says the notice went out, so the uninstall waits for it (261205-arm D-04).
    expect(announceUninstallElevation(deps, "Tom & Jerry's Game")).toBe(true)

    expect(shown).toHaveLength(1)
    expect(shown[0]?.title).toBe('Windows will ask for permission')
    expect(shown[0]?.body).toContain("Tom & Jerry's Game")
    expect(shown[0]?.body).toContain('uninstall')
    expect(shown[0]?.body).toContain('Windows PowerShell')
    expect(shown[0]?.body).not.toContain('&amp;')
    expect(shown[0]?.body).not.toContain('&#39;')
  })

  it('261205-bgm swallows a throwing notifications service', () => {
    const deps = {
      notifications: {
        show: () => {
          throw new Error('no host')
        }
      }
    } as unknown as Parameters<typeof announceUninstallElevation>[0]

    // False from the catch, so no wait follows. Returning at all also proves it did not throw.
    expect(announceUninstallElevation(deps, 'G')).toBe(false)
  })
})

describe('261205-bgm announceDlcRemovalElevation', () => {
  it('261205-bgm sends one plain-text notice naming the game, with the title unescaped', () => {
    const shown: { title?: string; body?: string }[] = []
    const deps = {
      notifications: {
        show: (options: { title?: string; body?: string }) => {
          shown.push(options)
        }
      }
    } as unknown as Parameters<typeof announceDlcRemovalElevation>[0]

    // True says the notice went out, so the update waits for it before the DLC's prompt (D-04).
    expect(announceDlcRemovalElevation(deps, "Tom & Jerry's Game")).toBe(true)

    expect(shown).toHaveLength(1)
    expect(shown[0]?.title).toBe('Windows will ask for permission')
    expect(shown[0]?.body).toContain("Tom & Jerry's Game")
    expect(shown[0]?.body).toContain('DLC')
    expect(shown[0]?.body).toContain('Windows PowerShell')
    expect(shown[0]?.body).not.toContain('&amp;')
    expect(shown[0]?.body).not.toContain('&#39;')
  })

  it('261205-bgm swallows a throwing notifications service', () => {
    const deps = {
      notifications: {
        show: () => {
          throw new Error('no host')
        }
      }
    } as unknown as Parameters<typeof announceDlcRemovalElevation>[0]

    // False from the catch, so no wait follows. Returning at all also proves it did not throw.
    expect(announceDlcRemovalElevation(deps, 'G')).toBe(false)
  })
})

describe('261205-arm waitForPermissionNotice', () => {
  it("261205-arm waitForPermissionNotice resolves only after the lead, on one unref'd timer", async () => {
    const clock = createFakeClock()
    let settled = false
    const waiting = waitForPermissionNotice({ clock }).then(() => {
      settled = true
    })

    // One timer, with no keep-alive reason: the boot clock unrefs it (D-02).
    expect(clock.pendingCount()).toBe(1)
    expect(clock.keepAliveReasons()).toEqual([])

    clock.advance(SETUP_PERMISSION_NOTICE_LEAD_MS - 1)
    await Promise.resolve()
    expect(settled).toBe(false)

    clock.advance(1)
    await waiting
    expect(settled).toBe(true)
    expect(clock.pendingCount()).toBe(0)
  })

  it('261205-arm the lead is bounded', () => {
    expect(SETUP_PERMISSION_NOTICE_LEAD_MS).toBeGreaterThan(0)
    expect(SETUP_PERMISSION_NOTICE_LEAD_MS).toBeLessThanOrEqual(5000)
  })
})

describe('261205-cdu flushElevatedSetupSteps', () => {
  const STEP = { filePath: 'C:\\a.exe', args: ['/x'] }

  /**
   * One shared order for every observable act: the watchdog pause (`awaiting:true|false`), the
   * notice, each elevated launch and each question. Exit codes and answers come off their queues.
   */
  function build(codes: number[] | Error, answers: number[]) {
    const order: string[] = []
    const appRuntime = createTestAppRuntime()
    appRuntime.events.on(`installAwaitingUser-${ID}`, (awaiting: boolean) => {
      order.push(`awaiting:${awaiting}`)
    })
    const clock = createFakeClock()
    const deps = {
      appRuntime,
      clock,
      notifications: {
        show: () => {
          order.push('notice')
        }
      },
      spawnAsync: () => {
        order.push('spawn')
        if (codes instanceof Error) return Promise.reject(codes)
        return Promise.resolve({
          code: codes.shift() ?? 0,
          stdout: '',
          stderr: ''
        })
      },
      dialogs: {
        showMessageBox: () => {
          order.push('ask')
          return Promise.resolve({ response: answers.shift() ?? 1 })
        }
      }
    } as unknown as Parameters<typeof flushElevatedSetupSteps>[0]
    return { deps, order, clock }
  }

  /** Starts the flush, then gives the notice its lead once it has gone out. */
  function flush({ deps, order, clock }: ReturnType<typeof build>) {
    const flushing = flushElevatedSetupSteps(deps, ID, 'Some Game', [STEP])
    expect(order).toContain('notice')
    clock.advance(SETUP_PERMISSION_NOTICE_LEAD_MS)
    return flushing
  }

  it('261205-cdu pauses the stall watchdog from before the notice until after the last answer', async () => {
    const built = build([1, 0], [0])

    await expect(flush(built)).resolves.toBe(0)

    expect(built.order).toEqual([
      'awaiting:true',
      'notice',
      'spawn',
      'ask',
      'spawn',
      'awaiting:false'
    ])
  })

  it('261205-cdu ends the pause after a Cancel, resolving the failed launch count', async () => {
    const built = build([1], [1])

    await expect(flush(built)).resolves.toBe(1)

    expect(built.order.slice(-2)).toEqual(['ask', 'awaiting:false'])
  })

  it('261205-cdu ends the pause when an elevated launch rejects', async () => {
    const built = build(new Error('spawn failed'), [])

    await expect(flush(built)).rejects.toThrow('spawn failed')

    expect(built.order.slice(0, 1)).toEqual(['awaiting:true'])
    expect(built.order.slice(-1)).toEqual(['awaiting:false'])
  })
})
