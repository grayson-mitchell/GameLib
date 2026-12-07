/**
 * 90.3-10 (todo 23): an Amazon install logs one `install end for <id>: library says installed=<bool>`
 * line just before it answers done, so a live Windows run can say whether the backend's state was right
 * when the renderer's page went stale. A failed or withdrawn install logs nothing. The line carries the
 * appName and one boolean only.
 *
 * No module is mocked and no process is spawned: the logger's own transport is bound to a recorder, and
 * every collaborator `install()` calls arrives through the ManagerDeps slice the constructor takes.
 */
import type { LogFrame } from 'common/types/sidecarTransport'
import { bindLogTransport, flushLogForwarder } from 'backend/logger'
import { createTestManagerDeps } from 'backend/testUtils/testServices'

import NileGameManager from '../games'

const ID = 'amzn1.adg.product.diag'
const LINE = `install end for ${ID}: library says installed=`

const frames: LogFrame[] = []
beforeAll(() => {
  bindLogTransport({
    send(frame, onWritten) {
      frames.push(frame)
      onWritten()
      return true
    },
    onReady() {
      // Never backed up.
    }
  })
})
beforeEach(() => {
  frames.length = 0
})

/** The general-log lines sent so far, as `PREFIX: text`-agnostic message text. */
async function generalLines(): Promise<string[]> {
  await flushLogForwarder()
  return frames
    .flatMap((f) => f.batch)
    .filter((batch) => batch.target.kind === 'general')
    .flatMap((batch) =>
      batch.entries.map((entry) =>
        'line' in entry ? String(entry.line.msg) : entry.raw
      )
    )
}

function harness(opts: {
  runResult: { abort?: boolean; error?: string }
  libraryInstalled: boolean | undefined
}) {
  const installState = jest.fn()
  const deps = createTestManagerDeps({
    config: {
      getSettings: () => ({ maxWorkers: 0, disableLogs: true })
    } as never,
    libraryManagers: {
      nile: {
        runRunnerCommand: jest.fn(() =>
          Promise.resolve({ stdout: '', stderr: '', ...opts.runResult })
        ),
        installState,
        getInstallMetadata: jest.fn(() => undefined),
        getGameInfo: jest.fn(() =>
          opts.libraryInstalled === undefined
            ? undefined
            : // `install: {}` has no install_path, so the Windows-only setup() step (which reads it)
              // skips cleanly and the test gives the same answer on every OS.
              {
                app_name: ID,
                is_installed: opts.libraryInstalled,
                install: {}
              }
        )
      }
    } as never
  })
  const game = new NileGameManager(ID, deps as never)
  jest.spyOn(game, 'addShortcuts').mockResolvedValue(undefined)
  return { game, installState }
}

describe('90.3-10 the Amazon install-end diagnostic line', () => {
  it('a successful install logs the library installed flag true, once, before it answers done', async () => {
    const { game, installState } = harness({
      runResult: {},
      libraryInstalled: true
    })

    await expect(game.install({ path: '/games' } as never)).resolves.toEqual({
      status: 'done'
    })

    expect(installState).toHaveBeenCalledWith(ID, true)
    const lines = (await generalLines()).filter((l) => l.includes(LINE))
    expect(lines).toHaveLength(1)
    expect(lines[0]).toContain(`${LINE}true`)
  })

  it('logs installed=false when the library does not hold the game as installed', async () => {
    const { game } = harness({ runResult: {}, libraryInstalled: false })
    await game.install({ path: '/games' } as never)
    const lines = (await generalLines()).filter((l) => l.includes(LINE))
    expect(lines).toEqual([expect.stringContaining(`${LINE}false`)])
  })

  it('logs installed=false when the library has no entry for the game', async () => {
    const { game } = harness({ runResult: {}, libraryInstalled: undefined })
    await game.install({ path: '/games' } as never)
    const lines = (await generalLines()).filter((l) => l.includes(LINE))
    expect(lines).toEqual([expect.stringContaining(`${LINE}false`)])
  })

  it('carries the appName and the boolean only: no path from the install', async () => {
    const { game } = harness({ runResult: {}, libraryInstalled: true })
    await game.install({ path: '/secret/install/place' } as never)
    const lines = (await generalLines()).filter((l) => l.includes(LINE))
    expect(lines[0]).not.toContain('/secret/install/place')
    expect(lines[0]?.endsWith('installed=true')).toBe(true)
  })

  it('a failed install logs no install-end line', async () => {
    const { game } = harness({
      runResult: { error: 'nile exited with 1' },
      libraryInstalled: true
    })
    await expect(game.install({ path: '/games' } as never)).resolves.toEqual({
      status: 'error',
      error: 'nile exited with 1'
    })
    expect(
      (await generalLines()).some((l) => l.includes('install end for'))
    ).toBe(false)
  })

  it('an aborted install logs no install-end line', async () => {
    const { game } = harness({
      runResult: { abort: true },
      libraryInstalled: true
    })
    await expect(game.install({ path: '/games' } as never)).resolves.toEqual({
      status: 'abort'
    })
    expect(
      (await generalLines()).some((l) => l.includes('install end for'))
    ).toBe(false)
  })
})
