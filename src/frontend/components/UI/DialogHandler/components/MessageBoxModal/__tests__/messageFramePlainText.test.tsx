/**
 * @jest-environment jsdom
 */
import 'frontend/testUtils/jsdomNoticeEnv'

import { use as registerI18nPlugin } from 'i18next'
import { initReactI18next } from 'react-i18next'
import { cleanup, render } from '@testing-library/react'
import MessageBoxModal from '../index'
import { StoreEmbedSuppressionProvider } from 'frontend/components/UI/NavShell/StoreEmbedSuppressionContext'
import { resetAllStores } from 'frontend/state/storeKit'

void registerI18nPlugin(initReactI18next).init({
  lng: 'en',
  resources: {},
  initImmediate: false
})

const TITLE = "Baldur's Gate 3 / Director's Cut"

const PROBE = '__gamelib7jeProbe'
const readProbe = (): unknown =>
  (globalThis as unknown as Record<string, unknown>)[PROBE]

beforeEach(() => {
  Object.assign(window, {
    api: {
      storeNew: () => undefined,
      storeGet: (_name: string, _key: string, dflt?: unknown) => dflt,
      storeSet: () => undefined,
      gamepadAction: () => Promise.resolve()
    }
  })
})

afterEach(() => {
  cleanup()
  resetAllStores()
})

const renderMessage = (
  title: string,
  message: string
): { header: HTMLElement; dialog: HTMLElement } => {
  render(
    <StoreEmbedSuppressionProvider>
      <MessageBoxModal
        title={title}
        message={message}
        type="MESSAGE"
        buttons={[]}
        onClose={jest.fn()}
      />
    </StoreEmbedSuppressionProvider>
  )
  // MessageBoxModal's title goes through DialogHeader (MUI's DialogTitle), not Dialog's `header` prop.
  const header = document.querySelector<HTMLElement>('.MuiDialogTitle-root')
  if (!header) throw new Error('the MESSAGE frame rendered no header')
  const dialog = document.querySelector<HTMLElement>('[role="dialog"]')
  if (!dialog) throw new Error('the MESSAGE frame rendered no dialog')
  return { header, dialog }
}

describe('MessageBoxModal MESSAGE frames show their text as given (quick 261204-7je)', () => {
  it("shows a raw ' and / as written", () => {
    const { header, dialog } = renderMessage(TITLE, TITLE)
    expect(header.textContent).toBe(TITLE)
    expect(dialog.textContent).toContain(TITLE)
  })

  it('shows an escaped entity literally, because the MESSAGE branch does not decode', () => {
    // What the engine sent before quick 261204-7je: the escaping `t` turned the title into entities, and this
    // branch shows them as they are. That is why plain-text surfaces take the unescaped call.
    const escaped = 'Baldur&#39;s Gate 3 &#x2F; Director&#39;s Cut'
    const { dialog } = renderMessage(TITLE, escaped)
    expect(dialog.textContent).toContain(escaped)
  })

  it('keeps markup in a MESSAGE body as text', () => {
    const markup =
      '<img src=x onerror="globalThis.__gamelib7jeProbe=1"><b>bold</b>'
    const { dialog } = renderMessage(TITLE, markup)
    expect(dialog.querySelector('img')).toBeNull()
    expect(dialog.querySelector('b')).toBeNull()
    expect(dialog.textContent).toContain(markup)
    expect(readProbe()).toBeUndefined()
  })
})
