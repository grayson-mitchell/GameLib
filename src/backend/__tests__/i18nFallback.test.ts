/**
 * Quick 261204-l6w: `tOrFallback`'s values path against the REAL i18next, both uninitialised (the headless sidecar's
 * state before any init, CR-04) and initialised in memory with i18next's default `escapeValue` (true), as the sidecar
 * runs it. The per-call `escapeValue: false` is what keeps a `&` or `<` in a title as typed.
 */

// The Backend project's `roots` is `src/backend`, so `src/backend/__mocks__/i18next.ts` (`{ t: key => key }`) replaces
// the real package in every Backend test. `jest.unmock` restores the real module, as gamelibNamespaceLoad.test.ts does.
jest.unmock('i18next')

import { init } from 'i18next'
import { tOrFallback } from '../i18nFallback'

const NAMED_KEY = 'gamelib:box.quit.gameRunningNamed'
const NAMED_DEFAULT = '{{title}} is running. Quitting GameLib closes it.'

describe('tOrFallback on an uninitialised i18next (quick 261204-l6w)', () => {
  type FallbackModule = { tOrFallback: typeof tOrFallback }

  // A fresh module registry: a fresh i18next that no init has touched, and the module that imports it.
  function freshTOrFallback(): typeof tOrFallback {
    let fresh: typeof tOrFallback | undefined
    jest.isolateModules(() => {
      // eslint-disable-next-line @typescript-eslint/no-require-imports
      const loaded = require('../i18nFallback') as FallbackModule
      fresh = loaded.tOrFallback
    })
    if (fresh === undefined) throw new Error('i18nFallback did not load')
    return fresh
  }

  test('two arguments answer the fallback', () => {
    expect(freshTOrFallback()('box.yes', 'Yes')).toBe('Yes')
  })

  test('values are put into the default as typed: no &amp;, no %%, and $& stays literal', () => {
    expect(
      freshTOrFallback()(NAMED_KEY, '{{title}} is running.', {
        title: 'Command & Conquer <$&> 100% %s'
      })
    ).toBe('Command & Conquer <$&> 100% %s is running.')
  })

  test('a placeholder with no value is left as written', () => {
    expect(
      freshTOrFallback()(NAMED_KEY, '{{title}} and {{other}}', {
        title: 'SOMA'
      })
    ).toBe('SOMA and {{other}}')
  })
})

describe('tOrFallback on an initialised i18next (quick 261204-l6w)', () => {
  beforeAll(async () => {
    // The module singleton's bound `init`, because tOrFallback imports the singleton. No `escapeValue`: i18next's
    // default (true), as the sidecar runs it.
    await init({
      lng: 'en',
      fallbackLng: 'en',
      ns: ['translation', 'gamelib'],
      defaultNS: 'translation',
      resources: {
        en: {
          translation: { box: { yes: 'Yes from the catalogue' } },
          gamelib: { box: { quit: { gameRunningNamed: NAMED_DEFAULT } } }
        }
      },
      initImmediate: false
    })
  })

  test('the named key interpolates the title with no HTML escaping', () => {
    expect(
      tOrFallback(NAMED_KEY, NAMED_DEFAULT, { title: 'Command & Conquer <b>' })
    ).toBe('Command & Conquer <b> is running. Quitting GameLib closes it.')
  })

  test('a key absent from the catalogue answers the interpolated default', () => {
    expect(
      tOrFallback('gamelib:box.quit.absent', '{{title}} is absent.', {
        title: 'A & B'
      })
    ).toBe('A & B is absent.')
  })

  test('a two-argument call for a present key answers the catalogue text', () => {
    expect(tOrFallback('box.yes', 'Yes')).toBe('Yes from the catalogue')
  })
})
