/**
 * The bridge pre-launch update gate (`bridge/bridgeLaunchUpdateGate.ts`, which the bridge launch branch calls; Phase 74 D-04..D-07), split
 * along user ruling 2 (90.1-25): Rust decides (`steaminstall_update_prompt_plan`) from the queue facts this side holds,
 * and records the answer (`steaminstall_update_prompt_answer`); this side shows the notice or the three-button dialog
 * and adds the update to the download queue. Rust never calls the queue (D-04).
 *
 * Over a scripted rustInvoke, with `notify` spied (no module mocks). What the plan decides inside (the ACF bit-4 check,
 * the bounded detection, the ack read, the copy) is pinned by its goldens (`gamelib-steaminstall`), not here.
 */
import * as dialog from 'backend/dialog/dialog'
import * as titleSettings from '../../titleSettings'
import { playBehindUpdateGate } from '../bridgeLaunchUpdateGate'
import type { SteamGameHandle } from '../../router/steamGameHandle'

const APP = '1603180'

/** `steamlaunch_route`'s answer to `bridge-launch` for a game whose Play takes the bridge. */
const BRIDGE_ROUTE = true

/** What one press does at the gate: `launch` when the Play behind it runs, `stop` when it does not. */
async function prepareBridgeLaunch(game: SteamGameHandle) {
  return (await playBehindUpdateGate(game, () => Promise.resolve(true)))
    ? 'launch'
    : 'stop'
}

/** The gate through the scheduled wrapper (97.3-02: the gate itself is private to its file); `stop` is its abort. */
async function gateBridgeLaunchOnUpdate(game: SteamGameHandle) {
  return (await prepareBridgeLaunch(game)) === 'stop' ? 'abort' : 'launch'
}

interface Call {
  channel: string
  arg: unknown
}

const ASK = {
  kind: 'ask',
  messageKey: 'gamelib:steam.update.prompt.message',
  title: 'Update available',
  message:
    'Game has an update (build 42). Update now, or play the build you have?',
  targetBuild: '42'
}

const GAME_INFO = {
  title: 'Game',
  runner: 'steam',
  install: { install_path: '/p', platform: 'Windows' }
}

function setup(
  opts: {
    plan?: () => unknown
    answer?: (arg: { answer: string }) => unknown
    response?: number
    queued?: boolean
    queueState?: string
    inFlight?: { aborted: boolean }
    gameInfo?: unknown
    route?: () => unknown
  } = {}
) {
  const calls: Call[] = []
  const requestRustInvoke = (
    channel: string,
    args: unknown[]
  ): Promise<unknown> => {
    calls.push({ channel, arg: args[0] })
    return Promise.resolve().then(() => {
      switch (channel) {
        case 'steamlaunch_route':
          return (opts.route ?? (() => BRIDGE_ROUTE))()
        case 'steaminstall_update_prompt_plan':
          return (opts.plan ?? (() => ASK))()
        case 'steaminstall_update_prompt_answer': {
          const arg = args[0] as { answer: string }
          return opts.answer
            ? opts.answer(arg)
            : {
                kind: arg.answer === 'update-now' ? 'queue-update' : 'launch'
              }
        }
        default:
          throw new Error(`unscripted ${channel}`)
      }
    })
  }
  const showMessageBox = jest
    .fn()
    .mockResolvedValue({ response: opts.response ?? 0 })
  const addToQueue = jest.fn().mockResolvedValue(undefined)
  const deps = {
    requestRustInvoke,
    steamSession: {
      gameSession: {
        nativeInstallsInFlight: new Map(
          opts.inFlight ? [[APP, opts.inFlight]] : []
        ),
        updateGatesInFlight: new Map(),
        playsInFlight: new Set()
      }
    },
    dialogs: { showMessageBox },
    getDownloadQueue: () => ({
      addToQueue,
      getQueueInformation: () => ({
        elements: opts.queued
          ? [{ type: 'update', params: { appName: APP } }]
          : [],
        state: opts.queueState ?? 'idle'
      })
    })
  }
  const game = {
    appId: APP,
    deps,
    findGameInfo: () =>
      opts.gameInfo === undefined ? GAME_INFO : opts.gameInfo
  } as unknown as SteamGameHandle
  const sent = (channel: string) =>
    calls.filter((c) => c.channel === channel).map((c) => c.arg)
  return { game, showMessageBox, addToQueue, sent }
}

let notify: jest.SpyInstance
let readStoredTitleConfig: jest.SpyInstance
beforeEach(() => {
  readStoredTitleConfig = jest
    .spyOn(titleSettings, 'readStoredTitleConfig')
    .mockReturnValue(undefined)
  notify = jest.spyOn(dialog, 'notify').mockImplementation(() => undefined)
})
afterEach(() => {
  jest.restoreAllMocks()
})

describe('gateBridgeLaunchOnUpdate (90.1-25, user ruling 2)', () => {
  it('sends the queue facts it holds and launches without a dialog when the plan says launch', async () => {
    const t = setup({ plan: () => ({ kind: 'launch' }) })

    await expect(gateBridgeLaunchOnUpdate(t.game)).resolves.toBe('launch')

    expect(t.sent('steaminstall_update_prompt_plan')).toEqual([
      { appId: APP, inFlight: false, queuedUpdate: false, queueRunning: false }
    ])
    expect(t.showMessageBox).not.toHaveBeenCalled()
    expect(t.sent('steaminstall_update_prompt_answer')).toEqual([])
  })

  it('T-90.1-75: an update in flight and a queued update in a running queue reach the plan as facts', async () => {
    const t = setup({
      inFlight: { aborted: false },
      queued: true,
      queueState: 'running',
      plan: () => ({
        kind: 'abort-notice',
        messageKey: 'gamelib:steam.update.prompt.updating',
        title: 'Game',
        body: 'Game is updating.'
      })
    })

    await expect(gateBridgeLaunchOnUpdate(t.game)).resolves.toBe('abort')

    expect(t.sent('steaminstall_update_prompt_plan')).toEqual([
      { appId: APP, inFlight: true, queuedUpdate: true, queueRunning: true }
    ])
    // The notice the plan names is shown here; no dialog, no queue add.
    expect(notify).toHaveBeenCalledWith(t.game.deps, {
      title: 'Game',
      body: 'Game is updating.'
    })
    expect(t.showMessageBox).not.toHaveBeenCalled()
    expect(t.addToQueue).not.toHaveBeenCalled()
  })

  it('an aborted in-flight entry is not in flight', async () => {
    const t = setup({
      inFlight: { aborted: true },
      plan: () => ({ kind: 'launch' })
    })

    await gateBridgeLaunchOnUpdate(t.game)

    expect(t.sent('steaminstall_update_prompt_plan')).toEqual([
      expect.objectContaining({ inFlight: false })
    ])
  })

  it('Update now: the dialog is shown here, the answer goes to Rust, and the queue add happens here', async () => {
    const t = setup({ response: 1 })

    await expect(gateBridgeLaunchOnUpdate(t.game)).resolves.toBe('abort')

    expect(t.showMessageBox).toHaveBeenCalledTimes(1)
    expect(t.showMessageBox).toHaveBeenCalledWith(
      expect.objectContaining({
        type: 'question',
        title: ASK.title,
        message: ASK.message,
        defaultId: 0,
        cancelId: 0
      })
    )
    const { buttons } = t.showMessageBox.mock.calls[0][0] as {
      buttons: string[]
    }
    expect(buttons).toHaveLength(3)
    expect(t.sent('steaminstall_update_prompt_answer')).toEqual([
      { appId: APP, targetBuild: '42', answer: 'update-now' }
    ])
    expect(t.addToQueue).toHaveBeenCalledTimes(1)
    expect(t.addToQueue).toHaveBeenCalledWith(
      expect.objectContaining({
        type: 'update',
        params: expect.objectContaining({
          appName: APP,
          runner: 'steam',
          path: '/p',
          platformToInstall: 'Windows'
        })
      })
    )
  })

  it("Don't ask again: the ack is sent through steaminstall_update_prompt_answer and Play launches", async () => {
    const t = setup({ response: 2 })

    await expect(gateBridgeLaunchOnUpdate(t.game)).resolves.toBe('launch')

    expect(t.sent('steaminstall_update_prompt_answer')).toEqual([
      { appId: APP, targetBuild: '42', answer: 'dont-ask-again' }
    ])
    expect(t.addToQueue).not.toHaveBeenCalled()
  })

  it.each([[0], [7]])(
    'response %p (Play anyway, a dismissal or anything unexpected) answers play-anyway and launches',
    async (response) => {
      const t = setup({ response })

      await expect(gateBridgeLaunchOnUpdate(t.game)).resolves.toBe('launch')

      expect(t.sent('steaminstall_update_prompt_answer')).toEqual([
        { appId: APP, targetBuild: '42', answer: 'play-anyway' }
      ])
      expect(t.addToQueue).not.toHaveBeenCalled()
    }
  )

  it('Update now on a cache miss queues nothing and launches (WR-07)', async () => {
    const t = setup({ response: 1, gameInfo: null })

    await expect(gateBridgeLaunchOnUpdate(t.game)).resolves.toBe('launch')

    expect(t.addToQueue).not.toHaveBeenCalled()
  })

  it('a rejected or malformed plan launches with no dialog', async () => {
    for (const plan of [
      () => {
        throw new Error('steaminstall:not-ready')
      },
      () => ({ kind: 'ask', title: 'no target build' }),
      () => 'ask'
    ]) {
      const t = setup({ plan })

      await expect(gateBridgeLaunchOnUpdate(t.game)).resolves.toBe('launch')

      expect(t.showMessageBox).not.toHaveBeenCalled()
    }
  })

  it('a rejected answer launches and queues nothing (an unrecorded ack only means the prompt shows again)', async () => {
    const t = setup({
      response: 1,
      answer: () => {
        throw new Error('steaminstall:not-ready')
      }
    })

    await expect(gateBridgeLaunchOnUpdate(t.game)).resolves.toBe('launch')

    expect(t.addToQueue).not.toHaveBeenCalled()
  })

  it('a queue that cannot be read launches (every failure launches)', async () => {
    const t = setup()
    ;(
      t.game.deps as unknown as { getDownloadQueue: () => never }
    ).getDownloadQueue = () => {
      throw new Error('unscripted call: getDownloadQueue')
    }

    await expect(gateBridgeLaunchOnUpdate(t.game)).resolves.toBe('launch')

    expect(t.sent('steaminstall_update_prompt_plan')).toEqual([])
  })
})

describe('prepareBridgeLaunch (97.3-02, D-14, Pitfall 5)', () => {
  it('the route read is the side-effect-free one, never the launch route and its CrossOver pre-flight (97.3 review WR-63)', async () => {
    const t = setup()
    await prepareBridgeLaunch(t.game)
    expect(t.sent('steamlaunch_route')).toEqual([
      { appId: APP, op: 'bridge-launch' }
    ])
  })

  it('a Play that does not take the bridge (a live session, the bottle) never gates', async () => {
    const t = setup({ route: () => false })
    await expect(prepareBridgeLaunch(t.game)).resolves.toBe('launch')
    expect(t.sent('steaminstall_update_prompt_plan')).toEqual([])
    expect(t.showMessageBox).not.toHaveBeenCalled()
  })

  it('a bridge game with Launch without Steam on is still asked: its Play can fall back to the bridge launch (97.3 review WR-61)', async () => {
    readStoredTitleConfig.mockReturnValue({ launchWithoutSteam: true })
    const t = setup({ response: 1 })
    await expect(prepareBridgeLaunch(t.game)).resolves.toBe('stop')
    expect(t.showMessageBox).toHaveBeenCalledTimes(1)
  })

  it('a bridge game with Launch without Steam on and a half-finished update does not launch (97.3 review WR-61)', async () => {
    readStoredTitleConfig.mockReturnValue({ launchWithoutSteam: true })
    const t = setup({
      plan: () => ({
        kind: 'abort-notice',
        messageKey: 'gamelib:steam.update.prompt.finishFirst',
        title: 'Game',
        body: 'Finish updating before you play'
      })
    })
    await expect(prepareBridgeLaunch(t.game)).resolves.toBe('stop')
  })

  it('a cancelled gate (the update queued) answers stop', async () => {
    const t = setup({ response: 1 })
    await expect(prepareBridgeLaunch(t.game)).resolves.toBe('stop')
    expect(t.addToQueue).toHaveBeenCalledTimes(1)
  })

  it('a second press while the first gate is open joins it: one queue read, one dialog, one answer for both', async () => {
    const t = setup({ response: 1 })
    const first = prepareBridgeLaunch(t.game)
    const second = prepareBridgeLaunch(t.game)
    await expect(Promise.all([first, second])).resolves.toEqual([
      'stop',
      'stop'
    ])
    expect(t.sent('steaminstall_update_prompt_plan')).toHaveLength(1)
    expect(t.showMessageBox).toHaveBeenCalledTimes(1)
    expect(t.addToQueue).toHaveBeenCalledTimes(1)
  })

  it('after the first gate settles a later press starts a new gate', async () => {
    const t = setup({ response: 0 })
    await expect(prepareBridgeLaunch(t.game)).resolves.toBe('launch')
    await expect(prepareBridgeLaunch(t.game)).resolves.toBe('launch')
    expect(t.sent('steaminstall_update_prompt_plan')).toHaveLength(2)
  })

  it('a failing route read launches', async () => {
    const t = setup({
      route: () => {
        throw new Error('route read failed')
      }
    })
    await expect(prepareBridgeLaunch(t.game)).resolves.toBe('launch')
    expect(t.sent('steaminstall_update_prompt_plan')).toEqual([])
  })
})
