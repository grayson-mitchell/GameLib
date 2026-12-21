import { createDialogs } from '../dialogs'
import type { RequestRustInvoke } from '../index'
import { RUST_DIALOG_MESSAGE } from 'common/types/sidecarTransport'

function build(invoke: jest.Mock) {
  return {
    invoke,
    dialogs: createDialogs({
      requestRustInvoke: invoke as unknown as RequestRustInvoke
    })
  }
}

let warn: jest.SpyInstance
beforeEach(() => {
  warn = jest.spyOn(console, 'warn').mockImplementation(() => {})
})
afterEach(() => warn.mockRestore())

const reject = () => jest.fn(() => Promise.reject(new Error('boom')))

describe('showErrorBox', () => {
  it('forwards an error-kind message', async () => {
    const t = build(jest.fn(() => Promise.resolve(null)))
    await t.dialogs.showErrorBox('t', 'c')
    expect(t.invoke).toHaveBeenCalledWith(RUST_DIALOG_MESSAGE, [
      { message: 'c', title: 't', kind: 'error' }
    ])
  })

  it('swallows a rejected invoke', async () => {
    const t = build(reject())
    await expect(t.dialogs.showErrorBox('t', 'c')).resolves.toBeUndefined()
    expect(warn).toHaveBeenCalledTimes(1)
  })
})

describe('showMessageBox', () => {
  it('returns the clicked index', async () => {
    const t = build(jest.fn(() => Promise.resolve(1)))
    const result = await t.dialogs.showMessageBox({
      message: 'm',
      buttons: ['a', 'b']
    })
    expect(result).toEqual({ response: 1, checkboxChecked: false })
  })

  it('folds detail into the message', async () => {
    const t = build(jest.fn(() => Promise.resolve(0)))
    await t.dialogs.showMessageBox({ message: 'm', detail: 'd' })
    expect(
      (t.invoke.mock.calls[0]?.[1] as Array<{ message: string }>)[0]?.message
    ).toBe('m\n\nd')
  })

  it("resolves the caller's cancelId when the invoke rejects", async () => {
    const t = build(reject())
    await expect(
      t.dialogs.showMessageBox({
        message: 'm',
        buttons: ['Yes', 'No'],
        cancelId: 0
      })
    ).resolves.toEqual({ response: 0, checkboxChecked: false })
  })

  it('falls back to the last index without a cancelId, and on dismissal', async () => {
    const rejected = build(reject())
    await expect(
      rejected.dialogs.showMessageBox({ message: 'm', buttons: ['a', 'b'] })
    ).resolves.toMatchObject({ response: 1 })
    const dismissed = build(jest.fn(() => Promise.resolve(null)))
    await expect(
      dismissed.dialogs.showMessageBox({
        message: 'm',
        buttons: ['a', 'b'],
        cancelId: 0
      })
    ).resolves.toMatchObject({ response: 0 })
  })
})
