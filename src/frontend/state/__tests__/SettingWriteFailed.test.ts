/**
 * @jest-environment jsdom
 */
import 'frontend/testUtils/jsdomNoticeEnv'
import i18next from 'i18next'
import type { IpcRendererEvent } from 'common/types/hostTypes'
import { resetAllStores } from '../storeKit'
import useUiState from '../uiState'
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

beforeEach(() => {
  resetAllStores()
})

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
