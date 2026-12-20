import type { IpcRendererEvent } from 'common/types/hostTypes'
import type { SteamRequestNoticePayload } from 'common/types/steam'
import {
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
    ['uninstall-failed', undefined],
    ['adopt-restart-game-running', undefined],
    ['adopt-restart-busy', undefined],
    ['adopt-restart-quit-timeout', undefined],
    ['direct-launch-failed', undefined],
    ['direct-launch-needs-steam', undefined],
    ['stop-not-permitted', undefined],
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
    it.each([
      'direct-launch-exit-offer-play',
      'direct-launch-exit-offer-setting-off'
    ] as const)('%s opens the dialog and leaves the toast empty', (kind) => {
      send(make({ kind, seq: 3 }))
      expect(useSteamRequestNotice.getState().latest).toBeNull()
      expect(useSteamDirectExitDialog.getState().open).toEqual(
        make({ kind, seq: 3 })
      )
    })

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
