import 'frontend/testUtils/tauriWindow'
import { resetAllStores } from 'frontend/state/storeKit'
import { useReadOnlyStoresNotice } from 'frontend/state/ReadOnlyStoresNotice'
import { useRemovalRefusedNotice } from 'frontend/state/RemovalRefusedNotice'
import { useSteamRequestNotice } from 'frontend/state/SteamRequestNotice'
import { useSteamDirectExitDialog } from 'frontend/state/SteamDirectExitDialog'
import { registerNoticePreview } from '../noticePreview'
import type { NoticePreviewApi } from '../noticePreview'

type Target = { __gamelibNotices?: NoticePreviewApi }

const register = (): NoticePreviewApi => {
  const target: Target = {}
  registerNoticePreview(target)
  return target.__gamelibNotices as NoticePreviewApi
}

afterEach(() => {
  resetAllStores()
  useSteamRequestNotice.setState({ latest: null })
  useSteamDirectExitDialog.setState({ open: null, lastSeq: 0 })
  useReadOnlyStoresNotice.setState({
    entries: [],
    visible: false,
    dismissed: false
  })
  useRemovalRefusedNotice.setState({ notices: [], nextId: 1 })
})

describe('noticePreview', () => {
  it('has no top-level side effects: nothing is defined until register is called', () => {
    const target: Target = {}
    expect(target.__gamelibNotices).toBeUndefined()
    expect((globalThis as unknown as Target).__gamelibNotices).toBeUndefined()
    registerNoticePreview(target)
    expect(Object.keys(target.__gamelibNotices ?? {}).sort()).toEqual([
      'all',
      'both',
      'clear',
      'readOnly',
      'removal',
      'steam'
    ])
  })

  it('steam() routes a valid payload through the real validator', () => {
    const api = register()
    expect(api.steam()).toBe(true)
    const latest = useSteamRequestNotice.getState().latest
    expect(latest?.appId).toBe('220')
    expect(latest?.kind).toBe('install-not-started')
    expect(latest?.title.length).toBeGreaterThan(0)
  })

  it('produces strictly increasing small seq, including after clear()', () => {
    const api = register()
    expect(api.steam()).toBe(true)
    const a = useSteamRequestNotice.getState().latest?.seq as number
    expect(api.steam()).toBe(true)
    const b = useSteamRequestNotice.getState().latest?.seq as number
    expect(b).toBeGreaterThan(a)
    expect(b).toBeLessThan(1_000_000)
    api.clear()
    expect(api.steam()).toBe(true)
    expect(useSteamRequestNotice.getState().latest).not.toBeNull()
  })

  it('supplies a code for uninstall-steam-error and rejects an out-of-set kind', () => {
    const api = register()
    expect(api.steam('uninstall-steam-error')).toBe(true)
    const before = useSteamRequestNotice.getState().latest
    expect(before?.code).toBe(2)
    expect(api.steam('bogus' as never)).toBe(false)
    expect(useSteamRequestNotice.getState().latest).toBe(before)
  })

  it('steam() opens the early-exit dialog through the real handler, never the toast (D-07, D-08)', () => {
    const api = register()
    expect(api.steam('direct-launch-exit-offer-play')).toBe(true)
    const open = useSteamDirectExitDialog.getState().open
    expect(open?.kind).toBe('direct-launch-exit-offer-play')
    expect(useSteamRequestNotice.getState().latest).toBeNull()
  })

  it('steam() previews the took-over notice: closes the dialog, shows the toast, writes no setting (D-12)', async () => {
    const api = register()
    const setSetting = jest.fn()
    const requestGameSettings = jest.fn()
    ;(window as unknown as { api: object }).api = {
      setSetting,
      requestGameSettings
    }
    expect(api.steam('direct-launch-exit-offer-play')).toBe(true)
    expect(useSteamDirectExitDialog.getState().open).not.toBeNull()
    expect(api.steam('direct-launch-exit-steam-took-over')).toBe(true)
    expect(useSteamDirectExitDialog.getState().open).toBeNull()
    for (let i = 0; i < 5; i++) await Promise.resolve()
    const latest = useSteamRequestNotice.getState().latest
    expect(latest?.kind).toBe('direct-launch-exit-steam-took-over')
    expect(latest?.turnedOff).toBe(true)
    expect(setSetting).not.toHaveBeenCalled()
    expect(requestGameSettings).not.toHaveBeenCalled()
  })

  it('steam() takes its seq above the dialog store, so a repeat preview reopens after clear()', () => {
    const api = register()
    useSteamDirectExitDialog.setState({ open: null, lastSeq: 500 })
    expect(api.steam('direct-launch-exit-offer-play')).toBe(true)
    expect(useSteamDirectExitDialog.getState().open?.seq).toBeGreaterThan(500)
    api.clear()
    expect(useSteamDirectExitDialog.getState().open).toBeNull()
    expect(api.steam('direct-launch-exit-offer-play')).toBe(true)
  })

  it('steam() with a retract closes an open dialog and answers true', () => {
    const api = register()
    api.steam('direct-launch-exit-offer-play')
    expect(api.steam('direct-launch-exit-retract')).toBe(true)
    expect(useSteamDirectExitDialog.getState().open).toBeNull()
  })

  it('both() does steam() then readOnly()', () => {
    const api = register()
    api.both()
    expect(useSteamRequestNotice.getState().latest).not.toBeNull()
    expect(useReadOnlyStoresNotice.getState().visible).toBe(true)
  })

  it('clear() resets Steam latest and the read-only store', () => {
    const api = register()
    api.both()
    api.clear()
    expect(useSteamRequestNotice.getState().latest).toBeNull()
    const st = useReadOnlyStoresNotice.getState()
    expect(st.visible).toBe(false)
    expect(st.entries).toEqual([])
  })

  it('readOnly() returns true and leaves two validated entries visible', () => {
    const api = register()
    expect(api.readOnly()).toBe(true)
    const st = useReadOnlyStoresNotice.getState()
    expect(st.visible).toBe(true)
    expect(st.entries).toHaveLength(2)
  })

  it('readOnly() shows again after a dismiss', () => {
    const api = register()
    api.readOnly()
    useReadOnlyStoresNotice.getState().dismiss()
    expect(useReadOnlyStoresNotice.getState().visible).toBe(false)
    expect(api.readOnly()).toBe(true)
    expect(useReadOnlyStoresNotice.getState().visible).toBe(true)
  })

  it('all() sets Steam latest and the read-only flag', () => {
    const api = register()
    api.all()
    expect(useSteamRequestNotice.getState().latest).not.toBeNull()
    expect(useReadOnlyStoresNotice.getState().visible).toBe(true)
  })

  it('clear() resets the read-only store', () => {
    const api = register()
    api.readOnly()
    api.clear()
    const st = useReadOnlyStoresNotice.getState()
    expect(st.visible).toBe(false)
    expect(st.entries).toEqual([])
  })

  it('removal() queues a refused and a failed notice through the real validator', () => {
    const api = register()
    expect(api.removal()).toBe(true)
    const queued = useRemovalRefusedNotice.getState().notices
    expect(queued.map((n) => n.outcome)).toEqual(['refused', 'failed'])
  })

  it('all() and clear() cover the removal queue', () => {
    const api = register()
    api.all()
    expect(useRemovalRefusedNotice.getState().notices).toHaveLength(2)
    api.clear()
    expect(useRemovalRefusedNotice.getState().notices).toEqual([])
  })
})
