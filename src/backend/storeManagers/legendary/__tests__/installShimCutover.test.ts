/**
 * The cut-over of `LegendaryGame.install` and `update` to the Rust ops (Phase 91, 91-20, D-12, D-13), with no module mocks:
 * the deps are the test builders', whose `requestRustInvoke` records every call and answers what the case scripts, and every
 * collaborator the run must not touch is the builders' unscripted one, so a path that still ran the TypeScript flow (the
 * command runner, the install info) would throw here rather than pass quietly.
 *
 * - install sends one `legendary_install` call with `{ appName, path, sdlList, platformToInstall }` and, on `done` for a
 *   non-third-party title, runs the shortcut post-step; a third-party title, an `abort` answer and an `error` answer skip it;
 * - a rejected call rejects the install (no fallback) and the controller the stall watchdog asks for is gone afterwards;
 * - the queue's cancel (`callAbortController(appName)`) reaches the run in Rust as a `launch_runner_abort` for an install in
 *   flight, and the answer `{ status: 'abort' }` comes back;
 * - update sends one `legendary_update` call and maps its `{ status }`.
 */
import { createAbortRegistry } from 'backend/utils/aborthandler/aborthandler'
import { runnerAbort } from 'backend/launchrust/runner'
import { createTestManagerDeps } from 'backend/testUtils/testServices'
import type { ManagerDeps } from 'backend/services/types'
import LegendaryGame from 'backend/storeManagers/legendary/games'
import type { LegendaryAppName } from 'backend/storeManagers/legendary/commands/base'

type Invoke = { channel: string; args: unknown[] }

const ARGS = {
  path: '/games/epic',
  sdlList: ['hd'],
  platformToInstall: 'Windows'
} as const

/** Deps whose Rust transport records every request; `answer` scripts what a flow channel replies. */
function rig(
  answer: (channel: string) => Promise<unknown>,
  extra: Partial<ManagerDeps> = {}
) {
  const invokes: Invoke[] = []
  const deps = createTestManagerDeps({
    requestRustInvoke: ((channel: string, args: unknown[]) => {
      invokes.push({ channel, args })
      return answer(channel)
    }) as unknown as ManagerDeps['requestRustInvoke'],
    ...extra
  })
  return { deps, invokes }
}

function gameOf(
  deps: ManagerDeps,
  info: Record<string, unknown> = {}
): LegendaryGame {
  const game = new LegendaryGame('Fortnite' as LegendaryAppName, deps)
  jest.spyOn(game, 'getGameInfo').mockReturnValue({
    runner: 'legendary',
    app_name: 'Fortnite',
    title: 'Fortnite',
    ...info
  } as never)
  return game
}

const flowCalls = (invokes: Invoke[]) =>
  invokes.filter((i) => i.channel.startsWith('legendary_'))

describe('LegendaryGame.install through legendaryInstall', () => {
  it('sends one legendary_install call and runs the shortcut post-step on done', async () => {
    const { deps, invokes } = rig(() => Promise.resolve({ status: 'done' }))
    const game = gameOf(deps)
    const shortcuts = jest.spyOn(game, 'addShortcuts').mockResolvedValue()

    await expect(game.install({ ...ARGS } as never)).resolves.toEqual({
      status: 'done'
    })

    expect(flowCalls(invokes)).toEqual([
      {
        channel: 'legendary_install',
        args: [
          {
            appName: 'Fortnite',
            path: '/games/epic',
            sdlList: ['hd'],
            platformToInstall: 'Windows'
          }
        ]
      }
    ])
    expect(shortcuts).toHaveBeenCalledTimes(1)
  })

  it('skips the post-steps for a third-party title (Rust records it)', async () => {
    const { deps } = rig(() => Promise.resolve({ status: 'done' }))
    const game = gameOf(deps, {
      thirdPartyManagedApp: 'EA App',
      isEAManaged: true
    })
    const shortcuts = jest.spyOn(game, 'addShortcuts').mockResolvedValue()

    await expect(game.install({ ...ARGS } as never)).resolves.toEqual({
      status: 'done'
    })
    expect(shortcuts).not.toHaveBeenCalled()
  })

  it('answers abort and skips the post-steps', async () => {
    const { deps } = rig(() => Promise.resolve({ status: 'abort' }))
    const game = gameOf(deps)
    const shortcuts = jest.spyOn(game, 'addShortcuts').mockResolvedValue()

    await expect(game.install({ ...ARGS } as never)).resolves.toEqual({
      status: 'abort'
    })
    expect(shortcuts).not.toHaveBeenCalled()
  })

  it('answers an error with its text and skips the post-steps', async () => {
    const { deps } = rig(() =>
      Promise.resolve({ status: 'error', error: 'disk full' })
    )
    const game = gameOf(deps)
    const shortcuts = jest.spyOn(game, 'addShortcuts').mockResolvedValue()

    await expect(game.install({ ...ARGS } as never)).resolves.toEqual({
      status: 'error',
      error: 'disk full'
    })
    expect(shortcuts).not.toHaveBeenCalled()
  })

  it('rejects when the Rust call is rejected: no TypeScript fallback runs, and no controller is left registered', async () => {
    const { deps, invokes } = rig(() =>
      Promise.reject(new Error('legendary_install:not-ready'))
    )
    const game = gameOf(deps)
    const shortcuts = jest.spyOn(game, 'addShortcuts').mockResolvedValue()

    await expect(game.install({ ...ARGS } as never)).rejects.toThrow(
      'legendary_install:not-ready'
    )

    // The builders' command runner, launcher and install info are unscripted: a fallback would have thrown another error.
    expect(flowCalls(invokes)).toHaveLength(1)
    expect(shortcuts).not.toHaveBeenCalled()
    expect(deps.aborts.has('Fortnite')).toBe(false)
  })

  it('rejects an answer that is not a status (a lost or forged reply)', async () => {
    const { deps } = rig(() => Promise.resolve({ status: 'whatever' }))
    await expect(gameOf(deps).install({ ...ARGS } as never)).rejects.toThrow()
  })

  it('holds the app name in the abort registry while the run is in flight (the stall watchdog asks has() first)', async () => {
    let finish: (value: unknown) => void = () => {}
    const { deps } = rig(() => new Promise((resolve) => (finish = resolve)), {})
    const game = gameOf(deps)
    jest.spyOn(game, 'addShortcuts').mockResolvedValue()

    const running = game.install({ ...ARGS } as never)
    expect(deps.aborts.has('Fortnite')).toBe(true)
    finish({ status: 'done' })
    await running
    expect(deps.aborts.has('Fortnite')).toBe(false)
  })

  it("the queue's cancel reaches the Rust run: callAbortController forwards launch_runner_abort for an install in flight", async () => {
    let finish: (value: unknown) => void = () => {}
    const invokes: Invoke[] = []
    const requestRustInvoke = ((channel: string, args: unknown[]) => {
      invokes.push({ channel, args })
      if (channel === 'launch_runner_abort') return Promise.resolve(true)
      return new Promise((resolve) => (finish = resolve))
    }) as unknown as ManagerDeps['requestRustInvoke']
    // The boot's wiring: an id the registry forwards ends the run in Rust (bootstrap.ts, `forwardAbort`).
    const aborts = createAbortRegistry({
      forwardAbort: (id) => runnerAbort({ requestRustInvoke }, id).then(Boolean)
    })
    const deps = createTestManagerDeps({ requestRustInvoke, aborts })
    const game = gameOf(deps)
    const shortcuts = jest.spyOn(game, 'addShortcuts').mockResolvedValue()

    const running = game.install({ ...ARGS } as never)
    deps.aborts.call('Fortnite')
    expect(invokes.map((i) => [i.channel, i.args])).toEqual([
      [
        'legendary_install',
        [
          {
            appName: 'Fortnite',
            path: '/games/epic',
            sdlList: ['hd'],
            platformToInstall: 'Windows'
          }
        ]
      ],
      ['launch_runner_abort', ['Fortnite']]
    ])

    // Rust ends the run and the install answers abort.
    finish({ status: 'abort' })
    await expect(running).resolves.toEqual({ status: 'abort' })
    expect(shortcuts).not.toHaveBeenCalled()
  })
})

describe('LegendaryGame.update through legendaryUpdate', () => {
  it('sends one legendary_update call and answers done', async () => {
    const { deps, invokes } = rig(() => Promise.resolve({ status: 'done' }))
    await expect(gameOf(deps).update()).resolves.toEqual({ status: 'done' })
    expect(flowCalls(invokes)).toEqual([
      { channel: 'legendary_update', args: [{ appName: 'Fortnite' }] }
    ])
    expect(deps.aborts.has('Fortnite')).toBe(false)
  })

  it('answers error for a failed update', async () => {
    const { deps } = rig(() => Promise.resolve({ status: 'error' }))
    await expect(gameOf(deps).update()).resolves.toEqual({ status: 'error' })
  })

  it('rejects when the Rust call is rejected (no fallback)', async () => {
    const { deps } = rig(() =>
      Promise.reject(new Error('legendary_update:failed'))
    )
    await expect(gameOf(deps).update()).rejects.toThrow(
      'legendary_update:failed'
    )
  })
})
