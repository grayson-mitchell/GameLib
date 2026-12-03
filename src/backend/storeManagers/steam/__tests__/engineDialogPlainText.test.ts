/**
 * showEngineDialog's title and body are plain text: an OS notification and a MESSAGE frame (MessageBoxModal's default
 * branch, a React text node). Their interpolated values are therefore rendered with `interpolation: { escapeValue: false }`,
 * so a title like `Baldur's Gate 3 / Director's Cut` shows as written instead of `Baldur&#39;s Gate 3 &#x2F; ...`
 * (quick 261204-bjt; the Rust twin is gamelib-engine `step.rs`, quick 261204-7je).
 *
 * The real i18next is used, over the shipped en catalog, because the backend jest project's key-echo mock
 * (`src/backend/__mocks__/i18next.ts`) cannot see escaping.
 */
import i18next from 'i18next'
import Backend from 'i18next-fs-backend/cjs'
import { join } from 'path'
import { notify, showDialogBoxModalAuto } from 'backend/dialog/dialog'
import type { CrossoverPreflight } from 'backend/enginewine/decision'
import { i18nextLanguageOptions, localeFileSegments } from 'common/languages'
import { prepareDrmBottleForCrossover } from '../gameEngineDialogs'
import { prepareBottle } from '../engine/prepareBottle'
import type SteamGame from '../games'

// The backend jest project shadows i18next with a key-echoing mock; escaping needs the real one.
jest.unmock('i18next')

jest.mock('backend/dialog/dialog', () => ({
  notify: jest.fn(),
  showDialogBoxModalAuto: jest.fn(() => true)
}))
jest.mock('backend/logger', () => ({
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  LogPrefix: { Steam: 'Steam' }
}))
jest.mock('backend/utils', () => ({ sendGameStatusUpdate: jest.fn() }))
jest.mock('../engine/pinnedEngine', () => ({ pinnedEngineReader: jest.fn() }))
jest.mock('../engine/prepareBottle', () => ({ prepareBottle: jest.fn() }))
jest.mock('../engine/steamEngineDeps', () => ({
  steamPrepareFacts: jest.fn(() => ({}))
}))

const LOCALES_DIR = join(
  __dirname,
  '..',
  '..',
  '..',
  '..',
  '..',
  'public',
  'locales'
)

/** The sidecar's i18next init, as `meta/genI18nGolden.ts` and `sidecar/bootstrap.ts` do it (locale en). */
async function initSidecarI18next(): Promise<void> {
  // The default instance, because that is the one `gameEngineDialogs.ts` calls.
  // eslint-disable-next-line import-x/no-named-as-default-member
  await i18next.use(Backend).init({
    initImmediate: false,
    backend: {
      allowMultiLoading: false,
      loadPath: (lng: string, namespace: string) =>
        join(LOCALES_DIR, ...localeFileSegments(lng, namespace))
    },
    debug: false,
    returnEmptyString: false,
    returnNull: false,
    fallbackLng: 'en',
    ...i18nextLanguageOptions('en'),
    ns: ['translation', 'gamelib'],
    defaultNS: 'translation'
  })
}

const T = "Baldur's Gate 3 / Director's Cut"

function makeStub(): SteamGame {
  return {
    appId: '1000',
    getGameInfo: () => ({ title: T }),
    deps: {
      appState: { raiseMainWindow: jest.fn() },
      dialogs: { displayAcks: { newId: () => 'ack-1', track: jest.fn() } },
      paths: {},
      requestRustInvoke: jest.fn()
    },
    restorePinEngine: jest.fn()
  } as unknown as SteamGame
}

const pre: Extract<CrossoverPreflight, { kind: 'healthy' }> = {
  kind: 'healthy',
  binDir: '/cx/bin',
  build: '24.0',
  trialDaysRemaining: null
}

beforeAll(async () => {
  await initSidecarI18next()
})

beforeEach(() => {
  jest.clearAllMocks()
})

describe('prepareDrmBottleForCrossover refusals show the game title as written', () => {
  it.each([
    [
      'dxvk-failed',
      "GameLib couldn't finish switching Baldur's Gate 3 / Director's Cut back to CrossOver, so it did not start. Check your connection and try again; GameLib retries the switch on the next launch."
    ],
    [
      'shared-bottle',
      "Baldur's Gate 3 / Director's Cut is installed in GameLib's shared bridge bottle, where changing engines could stop other games. It can only run there on CrossOver. Uninstall and reinstall it to give it its own bottle."
    ],
    [
      'marker-newer',
      "Baldur's Gate 3 / Director's Cut's game files were last set up by a newer version of GameLib, so this version won't change its engine. Launch it with the engine it already uses, or update GameLib."
    ],
    [
      'game-running',
      "Baldur's Gate 3 / Director's Cut could not start in Steam DRM mode because GameLib couldn't switch its game files back to CrossOver (game-running). Close any game running from this bottle and try again."
    ]
  ])('%s', async (reason, expected) => {
    jest
      .mocked(prepareBottle)
      .mockResolvedValue({ ok: false, reason, detail: 'x' } as never)
    const stub = makeStub()

    await expect(
      prepareDrmBottleForCrossover(stub, 'bottle-1', pre)
    ).resolves.toEqual({ ok: false })

    expect(notify).toHaveBeenCalledTimes(1)
    expect(notify).toHaveBeenCalledWith(stub.deps, { title: T, body: expected })
    expect(showDialogBoxModalAuto).toHaveBeenCalledTimes(1)
    expect(showDialogBoxModalAuto).toHaveBeenCalledWith(stub.deps, {
      title: T,
      message: expected,
      type: 'MESSAGE',
      ackId: 'ack-1'
    })
    const body = jest.mocked(notify).mock.calls[0]?.[1].body
    expect(body).not.toContain('&#')
    expect(body).not.toContain('&amp;')
  })
})
