import type { IpcRendererEvent } from 'common/types/hostTypes'
import type { SteamRequestNoticePayload } from 'common/types/steam'
import {
  createSteamRequestNoticeHandler,
  handleSteamRequestNoticeSignal,
  useSteamRequestNotice
} from '../SteamRequestNotice'
import { useSteamDirectExitDialog } from '../SteamDirectExitDialog'

const make = (
  over: Partial<SteamRequestNoticePayload> = {}
): SteamRequestNoticePayload => ({
  appId: '730',
  title: 'CS:GO',
  kind: 'install-not-started',
  seq: 1,
  ...over
})
const evt = {} as IpcRendererEvent
const send = (p: unknown) =>
  handleSteamRequestNoticeSignal(evt, p as SteamRequestNoticePayload)

describe('SteamRequestNotice store', () => {
  beforeEach(() => {
    useSteamRequestNotice.setState({ latest: null })
    useSteamDirectExitDialog.setState({ open: null, lastSeq: 0 })
  })

  it('stores a valid pushed payload', () => {
    send(make())
    expect(useSteamRequestNotice.getState().latest).toEqual(make())
  })

  it.each([
    ['non-numeric appId', make({ appId: 'abc' })],
    ['unknown kind', { ...make(), kind: 'boom' }],
    ['non-number seq', { ...make(), seq: '1' }],
    ['non-string title', { ...make(), title: 5 }],
    ['null payload', null]
  ])('ignores %s', (_n, payload) => {
    send(payload)
    expect(useSteamRequestNotice.getState().latest).toBeNull()
  })

  it.each([
    ['uninstall-refused-running', undefined],
    ['uninstall-check-failed', undefined],
    ['verify-helper-failed', undefined],
    ['uninstall-refused-unverified', undefined],
    ['uninstall-refused-installing', undefined],
    ['uninstall-refused-bottle-contents', undefined],
    ['uninstall-refused-unfinished', undefined],
    ['uninstall-failed', undefined],
    ['adopt-restart-game-running', undefined],
    ['adopt-restart-busy', undefined],
    ['adopt-restart-quit-timeout', undefined],
    ['direct-launch-failed', undefined],
    ['direct-launch-needs-steam', undefined],
    ['stop-not-permitted', undefined],
    ['launch-steam-updating', undefined],
    ['launch-steam-other-account', undefined],
    ['launch-not-started', undefined],
    ['bridge-wait-steam-not-running', undefined],
    ['bridge-wait-steam-not-signed-in', undefined],
    ['bridge-wait-end', undefined],
    ['uninstall-steam-error', 2]
  ] as const)('accepts kind %s', (kind, code) => {
    send(make({ kind, ...(code !== undefined ? { code } : {}) }))
    expect(useSteamRequestNotice.getState().latest?.kind).toBe(kind)
  })

  it.each([undefined, 1.5, '2'])(
    'drops uninstall-steam-error with code %p',
    (code) => {
      send({ ...make({ kind: 'uninstall-steam-error' }), code })
      expect(useSteamRequestNotice.getState().latest).toBeNull()
    }
  )

  it.each(['uninstall-bottle-left', 'uninstall-bottle-kept'] as const)(
    'accepts %s with the bridge bottle it names',
    (kind) => {
      const payload = { ...make({ kind }), bottle: 'GameLibSteamBridge-730' }
      send(payload)
      expect(useSteamRequestNotice.getState().latest).toEqual(payload)
    }
  )

  it.each([
    undefined,
    '',
    'GameLibSteam',
    'GameLibSteamBridge-',
    'GameLibSteamBridge-x',
    '../GameLibSteamBridge-730',
    730
  ])('drops a notice that names a bottle with bottle %p', (bottle) => {
    for (const kind of [
      'uninstall-bottle-left',
      'uninstall-bottle-kept'
    ] as const) {
      send({ ...make({ kind }), bottle })
      expect(useSteamRequestNotice.getState().latest).toBeNull()
    }
  })

  it('does not replace with a lower or equal seq', () => {
    send(make({ seq: 5, title: 'New' }))
    send(make({ seq: 5, title: 'Same' }))
    send(make({ seq: 2, title: 'Old' }))
    expect(useSteamRequestNotice.getState().latest?.title).toBe('New')
    send(make({ seq: 6, title: 'Newer' }))
    expect(useSteamRequestNotice.getState().latest?.title).toBe('Newer')
  })

  // 90.5 D-08: the early-exit dialog's kinds never reach the toast slot.
  describe('early-exit dialog kinds', () => {
    it.each(['direct-launch-exit-offer-play'] as const)(
      '%s opens the dialog and leaves the toast empty',
      (kind) => {
        send(make({ kind, seq: 3 }))
        expect(useSteamRequestNotice.getState().latest).toBeNull()
        expect(useSteamDirectExitDialog.getState().open).toEqual(
          make({ kind, seq: 3 })
        )
      }
    )

    it('direct-launch-exit-retract closes the dialog for the open game only', () => {
      send(make({ kind: 'direct-launch-exit-offer-play', seq: 3 }))
      send(make({ kind: 'direct-launch-exit-retract', appId: '999', seq: 4 }))
      expect(useSteamDirectExitDialog.getState().open).not.toBeNull()
      send(make({ kind: 'direct-launch-exit-retract', seq: 5 }))
      expect(useSteamRequestNotice.getState().latest).toBeNull()
      expect(useSteamDirectExitDialog.getState().open).toBeNull()
    })

    it('a stale dialog push does not reopen the dialog', () => {
      send(make({ kind: 'direct-launch-exit-offer-play', seq: 3 }))
      send(make({ kind: 'direct-launch-exit-retract', seq: 4 }))
      send(make({ kind: 'direct-launch-exit-offer-play', seq: 3 }))
      expect(useSteamDirectExitDialog.getState().open).toBeNull()
    })

    it('direct-launch-needs-steam (bridge games) still sets the toast', () => {
      send(make({ kind: 'direct-launch-needs-steam' }))
      expect(useSteamRequestNotice.getState().latest?.kind).toBe(
        'direct-launch-needs-steam'
      )
      expect(useSteamDirectExitDialog.getState().open).toBeNull()
    })
  })
})

// 90.5-18, D-12 case (a): Steam started the game, so GameLib turns the setting off by itself.
describe('direct-launch-exit-steam-took-over', () => {
  const KIND = 'direct-launch-exit-steam-took-over'
  type Deferred = {
    resolve: (v: boolean) => void
    reject: (e: unknown) => void
  }
  const setup = () => {
    const calls: Array<[string, boolean]> = []
    const pending: Deferred[] = []
    const fake = {
      set: jest.fn((appName: string, on: boolean) => {
        calls.push([appName, on])
        return new Promise<boolean>((resolve, reject) => {
          pending.push({ resolve, reject })
        })
      })
    }
    const handler = createSteamRequestNoticeHandler(fake)
    const push = (p: unknown) => handler(evt, p as SteamRequestNoticePayload)
    return { fake, calls, pending, push }
  }
  const flush = async () => {
    for (let i = 0; i < 5; i++) await Promise.resolve()
  }

  beforeEach(() => {
    useSteamRequestNotice.setState({ latest: null })
    useSteamDirectExitDialog.setState({ open: null, lastSeq: 0 })
  })

  it('closes the open dialog, writes off once for that app, and publishes turnedOff true', async () => {
    const { fake, calls, pending, push } = setup()
    push(make({ kind: 'direct-launch-exit-offer-play', seq: 2 }))
    expect(useSteamDirectExitDialog.getState().open).not.toBeNull()
    push(make({ kind: KIND, seq: 3 }))
    expect(useSteamDirectExitDialog.getState().open).toBeNull()
    expect(fake.set).toHaveBeenCalledTimes(1)
    expect(calls[0]).toEqual(['730', false])
    expect(useSteamRequestNotice.getState().latest).toBeNull()
    pending[0]?.resolve(true)
    await flush()
    expect(useSteamRequestNotice.getState().latest).toEqual({
      appId: '730',
      title: 'CS:GO',
      kind: KIND,
      seq: 3,
      turnedOff: true
    })
  })

  it.each([
    ['answers false', 'resolve'],
    ['rejects', 'reject']
  ] as const)('publishes turnedOff false when the port %s', async (_n, how) => {
    const { pending, push } = setup()
    push(make({ kind: KIND, seq: 3 }))
    if (how === 'resolve') pending[0]?.resolve(false)
    else pending[0]?.reject(new Error('boom'))
    await flush()
    expect(useSteamRequestNotice.getState().latest?.turnedOff).toBe(false)
  })

  it('leaves another game dialog open and advances its lastSeq', () => {
    const { push } = setup()
    push(make({ kind: 'direct-launch-exit-offer-play', appId: '999', seq: 2 }))
    push(make({ kind: KIND, seq: 3 }))
    expect(useSteamDirectExitDialog.getState().open?.appId).toBe('999')
    expect(useSteamDirectExitDialog.getState().lastSeq).toBe(3)
  })

  it('drops a push at or below the toast latest seq without asking the port', () => {
    const { fake, push } = setup()
    push(make({ kind: 'install-not-started', seq: 5 }))
    push(make({ kind: KIND, seq: 5 }))
    push(make({ kind: KIND, seq: 4 }))
    expect(fake.set).not.toHaveBeenCalled()
    expect(useSteamRequestNotice.getState().latest?.kind).toBe(
      'install-not-started'
    )
  })

  it('still publishes over a newer notice that arrived while the write settled', async () => {
    const { fake, pending, push } = setup()
    push(make({ kind: KIND, seq: 3 }))
    push(make({ kind: 'install-not-started', seq: 4 }))
    pending[0]?.resolve(true)
    await flush()
    expect(fake.set).toHaveBeenCalledTimes(1)
    // The write stood, so its notice (and its Undo) is not lost; it sits just above the newer seq.
    const latest = useSteamRequestNotice.getState().latest
    expect(latest?.kind).toBe(KIND)
    expect(latest?.turnedOff).toBe(true)
    expect(latest?.seq).toBeGreaterThan(4)
    expect(latest?.seq).toBeLessThan(5)
    // A later push a whole seq up still replaces it.
    push(make({ kind: 'install-not-started', seq: 5 }))
    expect(useSteamRequestNotice.getState().latest?.seq).toBe(5)
  })

  it('ignores a pushed turnedOff value', async () => {
    const { pending, push } = setup()
    push({ ...make({ kind: KIND, seq: 3 }), turnedOff: true })
    pending[0]?.resolve(false)
    await flush()
    expect(useSteamRequestNotice.getState().latest?.turnedOff).toBe(false)
  })

  it('never stores a pushed turnedOff on another kind', () => {
    const { push } = setup()
    push({ ...make({ seq: 3 }), turnedOff: true })
    expect(useSteamRequestNotice.getState().latest).toEqual(make({ seq: 3 }))
    expect(useSteamRequestNotice.getState().latest).not.toHaveProperty(
      'turnedOff'
    )
  })

  it('a payload that fails validation never asks the port', () => {
    const { fake, push } = setup()
    push(make({ kind: KIND, appId: 'abc', seq: 3 }))
    push(make({ kind: KIND, appId: '../x', seq: 4 }))
    expect(fake.set).not.toHaveBeenCalled()
  })

  it('the exported handler writes through the live setting', async () => {
    const setSetting = jest.fn()
    const requestGameSettings = jest
      .fn()
      .mockResolvedValue({ launchWithoutSteam: false })
    // The suite runs in the node environment: stand a window in for the live setting's reads.
    const g = globalThis as unknown as { window?: unknown }
    const before = g.window
    g.window = { api: { setSetting, requestGameSettings } }
    try {
      handleSteamRequestNoticeSignal(evt, make({ kind: KIND, seq: 3 }))
      await flush()
      expect(setSetting).toHaveBeenCalledWith({
        appName: '730',
        key: 'launchWithoutSteam',
        value: false
      })
      expect(useSteamRequestNotice.getState().latest?.turnedOff).toBe(true)
    } finally {
      g.window = before
    }
  })
})
