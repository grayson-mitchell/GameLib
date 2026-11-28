/**
 * Quick 261129-21q: a GOG setup whose elevated launch failed (a declined UAC prompt) must not be
 * reported as an installed game. Every OS: real temp folders, plain fakes, no module mocked and
 * no process spawned. The win32-only end to end case is in setupElevation.win32.test.ts.
 */
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'

import { initHeadless } from 'backend/logger'
import setup, { type SetupDeps } from '../setup'
import { withdrawInstallAfterSetupFailure } from '../games'
import type { GOGManagerDeps } from '../library'

const ID = '1207658930'
const OTHER = '999'

const root = mkdtempSync(join(tmpdir(), 'gamelib-gog-setup-failure-'))

beforeAll(() => initHeadless())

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
