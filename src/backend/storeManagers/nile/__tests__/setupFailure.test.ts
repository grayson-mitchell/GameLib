/**
 * Quick 261203-nwx: an Amazon install whose Windows setup did not finish must not be reported as an
 * installed game. Every OS: real temp folders, plain fakes, no module mocked and no process spawned.
 * The win32-only end to end cases are in setupPostInstall.win32.test.ts.
 */
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'

import { initHeadless } from 'backend/logger'
import { withdrawNileInstallAfterSetupFailure } from '../games'

const ID = 'amzn1.adg.product.nwx'

const root = mkdtempSync(join(tmpdir(), 'gamelib-nile-setup-failure-'))

beforeAll(() => initHeadless())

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
