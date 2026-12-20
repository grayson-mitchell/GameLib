import type { IpcRendererEvent } from 'common/types/hostTypes'
import type { SteamRequestNoticePayload } from 'common/types/steam'
import { useSteamDirectExitDialog } from '../SteamDirectExitDialog'
import {
  handleSteamRequestNoticeSignal,
  useSteamRequestNotice
} from '../SteamRequestNotice'

const make = (
  over: Partial<SteamRequestNoticePayload> = {}
): SteamRequestNoticePayload => ({
  appId: '264160',
  title: 'Some Game',
  kind: 'direct-launch-exit-offer-play',
  seq: 5,
  ...over
})
const evt = {} as IpcRendererEvent
const send = (p: unknown) =>
  handleSteamRequestNoticeSignal(evt, p as SteamRequestNoticePayload)
const dialog = () => useSteamDirectExitDialog.getState()

describe('the early-exit dialog store (90.5 D-07)', () => {
  beforeEach(() => {
    useSteamDirectExitDialog.setState({ open: null, lastSeq: 0 })
    useSteamRequestNotice.setState({ latest: null })
  })

  it('an offer-play push opens the dialog and leaves the toast slot alone', () => {
    send(make())
    expect(dialog().open).toEqual(make())
    expect(useSteamRequestNotice.getState().latest).toBeNull()
  })

  it('an offer-setting-off push for the same game switches the open dialog', () => {
    send(make())
    send(make({ kind: 'direct-launch-exit-offer-setting-off', seq: 6 }))
    expect(dialog().open?.kind).toBe('direct-launch-exit-offer-setting-off')
    expect(useSteamRequestNotice.getState().latest).toBeNull()
  })

  it('a retract for the open game closes it; one for another game keeps it', () => {
    send(make())
    send(make({ kind: 'direct-launch-exit-retract', appId: '730', seq: 6 }))
    expect(dialog().open).toEqual(make())
    send(make({ kind: 'direct-launch-exit-retract', seq: 7 }))
    expect(dialog().open).toBeNull()
    expect(useSteamRequestNotice.getState().latest).toBeNull()
  })

  it('a seq not above lastSeq is ignored, including after a close', () => {
    send(make({ seq: 5 }))
    dialog().close()
    expect(dialog().open).toBeNull()
    expect(dialog().lastSeq).toBe(5)
    send(make({ seq: 5 }))
    send(make({ seq: 4 }))
    expect(dialog().open).toBeNull()
    send(make({ seq: 6 }))
    expect(dialog().open?.seq).toBe(6)
  })

  it('a retract advances lastSeq even for another game, so an older offer cannot reopen', () => {
    send(make({ kind: 'direct-launch-exit-retract', seq: 8 }))
    send(make({ seq: 7 }))
    expect(dialog().open).toBeNull()
  })

  it.each([
    ['non-numeric appId', make({ appId: 'abc' })],
    ['non-number seq', { ...make(), seq: '5' }],
    ['non-string title', { ...make(), title: 5 }],
    ['null payload', null]
  ])('ignores %s', (_n, payload) => {
    send(payload)
    expect(dialog().open).toBeNull()
    expect(dialog().lastSeq).toBe(0)
  })

  it('a toast kind still reaches the toast slot and not the dialog', () => {
    send(make({ kind: 'direct-launch-needs-steam', seq: 1 }))
    expect(useSteamRequestNotice.getState().latest?.kind).toBe(
      'direct-launch-needs-steam'
    )
    expect(dialog().open).toBeNull()
  })
})
