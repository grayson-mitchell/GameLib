/**
 * @jest-environment jsdom
 */
import 'frontend/testUtils/jsdomNoticeEnv'
import i18next from 'i18next'
import type { IpcRendererEvent } from 'common/types/hostTypes'
import { resetAllStores } from '../storeKit'
import useUiState from '../uiState'
import useSettingsState from '../settingsState'
import {
  SETTING_POLL_TIMEOUT_MS,
  setLaunchWithoutSteam
} from '../launchWithoutSteamSetting'
import { handleSettingWriteFailedSignal } from '../SettingWriteFailed'

// Empty resources: t(key, default) returns the English default.
void i18next.init({ lng: 'en', resources: {}, initImmediate: false })

const push = (payload: unknown) =>
  handleSettingWriteFailedSignal({} as IpcRendererEvent, payload)

const open = () => useUiState.getState().dialogModalOptions
const queue = () => useUiState.getState().dialogQueue
const close = () => useUiState.getState().showDialogModal({ showDialog: false })

const general =
  "GameLib couldn't save a settings change, so it was not kept. Try again. The log has the details."
const language =
  "GameLib now uses the language you picked, but couldn't save it for notifications and some messages. Those stay in the previous language. To try again, pick another language and then this one. The log has the details."

const requestAppSettings = jest.fn()
const requestGameSettings = jest.fn()
const setSetting = jest.fn()
const applyFrameless = jest.fn()
const logError = jest.fn()

beforeEach(() => {
  resetAllStores()
  requestAppSettings.mockReset().mockResolvedValue({})
  requestGameSettings.mockReset().mockResolvedValue({})
  setSetting.mockReset()
  applyFrameless.mockReset()
  logError.mockReset()
  Object.assign(window, {
    api: {
      requestAppSettings,
      requestGameSettings,
      setSetting,
      applyFrameless,
      logError
    }
  })
})

const settle = () => new Promise((resolve) => setTimeout(resolve, 0))

describe('handleSettingWriteFailedSignal', () => {
  it.each([
    ['the global settings', { appName: 'default', key: 'maxWorkers' }, general],
    ['a game', { appName: '264160', key: 'showFps' }, general],
    ['the language', { appName: 'default', key: 'language' }, language],
    [
      "a game's own language key",
      { appName: '264160', key: 'language' },
      general
    ]
  ])('opens one ERROR dialog for %s', (_name, payload, message) => {
    push(payload)
    expect(open()).toMatchObject({
      showDialog: true,
      type: 'ERROR',
      title: 'Settings not saved',
      message,
      buttons: [{ text: 'OK' }]
    })
    expect(queue()).toHaveLength(0)
  })

  it('leaves one open dialog and an empty queue after three pushes', () => {
    push({ appName: 'default', key: 'maxWorkers' })
    push({ appName: '264160', key: 'showFps' })
    push({ appName: 'default', key: 'language' })
    expect(open()).toMatchObject({ showDialog: true, message: language })
    expect(queue()).toHaveLength(0)
  })

  it('leaves exactly one queued entry behind another dialog', () => {
    useUiState.getState().showDialogModal({ title: 'Other' })
    push({ appName: 'default', key: 'maxWorkers' })
    push({ appName: 'default', key: 'maxWorkers' })
    expect(open().title).toBe('Other')
    expect(queue().map((d) => d.title)).toEqual(['Settings not saved'])
  })

  it('opens again after the dialog was closed', () => {
    push({ appName: 'default', key: 'maxWorkers' })
    close()
    expect(open().showDialog).toBe(false)
    push({ appName: 'default', key: 'maxWorkers' })
    expect(open()).toMatchObject({
      showDialog: true,
      title: 'Settings not saved'
    })
  })

  it.each([
    ['null', null],
    ['a string', 'maxWorkers'],
    ['no key', { appName: 'default' }],
    ['no appName', { key: 'maxWorkers' }],
    ['a non-string key', { appName: 'default', key: 1 }],
    ['a non-string appName', { appName: 1, key: 'maxWorkers' }]
  ])('opens nothing for %s', (_name, payload) => {
    push(payload)
    expect(open().showDialog).toBe(false)
    expect(queue()).toHaveLength(0)
  })
})

describe('a write its own caller reports (Launch without Steam)', () => {
  beforeEach(() => jest.useFakeTimers())
  afterEach(() => jest.useRealTimers())

  const own = { appName: '264160', key: 'launchWithoutSteam' }

  it.each([
    ['confirmed', { launchWithoutSteam: true }, true],
    ['never confirmed', {}, false]
  ])(
    'opens nothing while that write is waiting, then does once it is %s',
    async (_name, read, result) => {
      requestGameSettings.mockResolvedValue(read)
      const written = setLaunchWithoutSteam('264160', true)
      push(own)
      expect(open().showDialog).toBe(false)

      await jest.advanceTimersByTimeAsync(SETTING_POLL_TIMEOUT_MS + 500)
      await expect(written).resolves.toBe(result)
      push(own)
      expect(open().showDialog).toBe(true)
    }
  )

  it.each([
    ['another game', { appName: '730', key: 'launchWithoutSteam' }],
    ['another key', { appName: '264160', key: 'showFps' }]
  ])('still opens the dialog for %s', async (_name, payload) => {
    const written = setLaunchWithoutSteam('264160', true)
    push(payload)
    expect(open().showDialog).toBe(true)
    await jest.advanceTimersByTimeAsync(SETTING_POLL_TIMEOUT_MS + 500)
    await written
  })
})

describe('the settings the app keeps its own copy of', () => {
  const unsaved = {
    focusRow: { kind: 'view', value: 'all' } as const,
    hideChangelogsOnStartup: true,
    experimentalFeatures: { cometSupport: false }
  }
  const stored = {
    focusRow: { kind: 'view', value: 'installed' },
    hideChangelogsOnStartup: false,
    experimentalFeatures: {},
    framelessWindow: true
  }
  const applied: Record<keyof typeof unsaved, unknown> = {
    focusRow: stored.focusRow,
    hideChangelogsOnStartup: false,
    experimentalFeatures: { cometSupport: true }
  }
  const mirrored = () => {
    const { focusRow, hideChangelogsOnStartup, experimentalFeatures } =
      useSettingsState.getState()
    return { focusRow, hideChangelogsOnStartup, experimentalFeatures }
  }

  beforeEach(() => {
    useSettingsState.setState(unsaved)
    requestAppSettings.mockResolvedValue(stored)
  })

  it.each(Object.keys(applied) as (keyof typeof applied)[])(
    'puts back the stored %s and nothing else',
    async (key) => {
      push({ appName: 'default', key })
      await settle()
      expect(requestAppSettings).toHaveBeenCalledTimes(1)
      expect(mirrored()).toEqual({ ...unsaved, [key]: applied[key] })
      expect(applyFrameless).not.toHaveBeenCalled()
      expect(setSetting).not.toHaveBeenCalled()
    }
  )

  it('puts the window frame back to the stored setting', async () => {
    push({ appName: 'default', key: 'framelessWindow' })
    await settle()
    expect(applyFrameless).toHaveBeenCalledTimes(1)
    expect(applyFrameless).toHaveBeenCalledWith(true)
    expect(mirrored()).toEqual(unsaved)
    expect(setSetting).not.toHaveBeenCalled()
  })

  it('turns an invalid stored focusRow into null', async () => {
    requestAppSettings.mockResolvedValue({
      focusRow: { kind: 'view', value: 'nope' }
    })
    push({ appName: 'default', key: 'focusRow' })
    await settle()
    expect(mirrored().focusRow).toBeNull()
  })

  it.each([
    ['dismissedSignInNotices', 'default'],
    ['language', 'default'],
    ['maxWorkers', 'default'],
    ['toString', 'default'],
    ['focusRow', '264160'],
    ['framelessWindow', '264160']
  ])('reads and changes nothing for %s of %s', async (key, appName) => {
    push({ appName, key })
    await settle()
    expect(requestAppSettings).not.toHaveBeenCalled()
    expect(applyFrameless).not.toHaveBeenCalled()
    expect(mirrored()).toEqual(unsaved)
  })

  it('leaves the stores and logs one line when the read fails', async () => {
    requestAppSettings.mockRejectedValue(new Error('boom'))
    push({ appName: 'default', key: 'focusRow' })
    await settle()
    expect(mirrored()).toEqual(unsaved)
    expect(logError).toHaveBeenCalledTimes(1)
  })
})
