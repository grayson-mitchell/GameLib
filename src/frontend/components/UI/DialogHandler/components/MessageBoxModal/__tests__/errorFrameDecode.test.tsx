/**
 * @jest-environment jsdom
 */
import 'frontend/testUtils/jsdomNoticeEnv'

import { readFileSync } from 'fs'
import { join, resolve } from 'path'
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

/**
 * The Rust golden for gamelib-launch's error_handler. Its ERROR frames hold the message exactly as the escaping
 * `i18n.t` built it, so rendering them here pins the renderer half of the escape/decode pair.
 */
const GOLDEN_DIR = resolve(
  __dirname,
  '../../../../../../../..',
  'src-tauri/crates/gamelib-launch/tests/fixtures/golden/error_handler'
)

interface GoldenCase {
  id: string
  error: string
}

interface GoldenFrame {
  channel: string
  title: string
  message: string
  type: string
}

interface GoldenResult {
  frontend: GoldenFrame[]
}

const ENTITY_SPELLINGS = ['&#x2F;', '&lt;', '&gt;', '&quot;', '&#39;', '&amp;']

const PROBE = '__gamelib5kyProbe'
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

const renderError = (title: string, message: string): HTMLElement => {
  render(
    <StoreEmbedSuppressionProvider>
      <MessageBoxModal
        title={title}
        message={message}
        type="ERROR"
        buttons={[]}
        onClose={jest.fn()}
      />
    </StoreEmbedSuppressionProvider>
  )
  const box = document.querySelector<HTMLElement>('.errorDialog.error-box')
  if (!box) throw new Error('the ERROR branch rendered no error box')
  return box
}

const legendaryGenericFrames = (): Array<{
  id: string
  error: string
  frame: GoldenFrame
}> => {
  const cases = JSON.parse(
    readFileSync(join(GOLDEN_DIR, 'cases.json'), 'utf8')
  ) as GoldenCase[]
  return cases.flatMap((goldenCase) => {
    const result = JSON.parse(
      readFileSync(
        join(GOLDEN_DIR, 'expected', goldenCase.id, 'result.json'),
        'utf8'
      )
    ) as GoldenResult
    return result.frontend
      .filter(
        (frame) =>
          frame.type === 'ERROR' &&
          frame.message.startsWith('An error has occurred!')
      )
      .map((frame) => ({ id: goldenCase.id, error: goldenCase.error, frame }))
  })
}

describe('MessageBoxModal ERROR frames decode the escaped message (quick 261204-5ky)', () => {
  it('shows the raw error for every recorded legendary generic ERROR frame', () => {
    const frames = legendaryGenericFrames()
    // A floor, like the Rust replay's: an empty selection must not pass.
    expect(frames.length).toBeGreaterThanOrEqual(21)

    for (const { id, error, frame } of frames) {
      // The frame really holds escaping: every one of these errors holds a slash.
      expect({ id, escaped: frame.message.includes('&#x2F;') }).toEqual({
        id,
        escaped: true
      })

      const shown = renderError(frame.title, frame.message).textContent ?? ''
      // decodeHTML puts each line in its own span, so the lines join with nothing between them.
      const raw = error.split('\n').join('')
      expect({ id, raw, shown, showsRaw: shown.includes(raw) }).toEqual({
        id,
        raw,
        shown,
        showsRaw: true
      })
      for (const entity of ENTITY_SPELLINGS) {
        expect({ id, entity, left: shown.includes(entity) }).toEqual({
          id,
          entity,
          left: false
        })
      }
      cleanup()
    }
  })

  it('shows escaped entity-like text exactly as the original error', () => {
    // What the escaping `t` sends for the raw text `a&amp;b ?x=1&region=us&copy=2`. This is the case that would break
    // if error_handler.rs switched to the unescaped call: decodeHTML would then turn `&amp;` into `&` and
    // `&region=` / `&copy=` into `®ion=` / `©=`.
    const box = renderError(
      'Legendary (Epic Games)',
      'a&amp;amp;b ?x=1&amp;region=us&amp;copy=2'
    )
    expect(box.textContent).toBe('a&amp;b ?x=1&region=us&copy=2')
  })

  it('keeps markup in an ERROR message as text, escaped or raw', () => {
    const escaped = renderError(
      'Legendary (Epic Games)',
      '&lt;img src=x onerror=&quot;globalThis.__gamelib5kyProbe=1&quot;&gt;&lt;b&gt;bold&lt;&#x2F;b&gt;'
    )
    expect(escaped.textContent).toContain(
      '<img src=x onerror="globalThis.__gamelib5kyProbe=1">'
    )
    expect(escaped.querySelector('img')).toBeNull()
    expect(escaped.querySelector('b')).toBeNull()

    cleanup()
    const raw = renderError(
      'Legendary (Epic Games)',
      '</textarea><img src=x onerror="globalThis.__gamelib5kyProbe=1">'
    )
    expect(raw.querySelector('img')).toBeNull()
    expect(document.querySelector('img')).toBeNull()

    expect(readProbe()).toBeUndefined()
  })
})
