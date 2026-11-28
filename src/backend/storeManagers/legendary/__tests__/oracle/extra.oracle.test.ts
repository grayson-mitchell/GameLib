/**
 * The Epic extra-info, game-override and selective-download oracle (91-10, D-13): `LegendaryGame.getExtraInfo`
 * (`games.ts`, the slug lookup, the store-content API, the GraphQL sandbox fallback), `LegendaryLibraryManager.
 * getGameOverride` and `getGameSdl` (`library.ts`) recorded from the TypeScript over the engine HTTP recorder
 * (`engineWineOracle/recorder.ts`), before any Rust for them exists. The Rust fetches of 91-18 replay the recorded
 * exchanges through `gamelib_engine::fetch::Replay` and are held to the request list and results recorded here.
 *
 * Every case is a golden `extra/<case>.json`: the rig's record (see `libraryRig.ts`: `calls` with their results,
 * `logs`, `state`) plus `requests` (what each request carried when it left the code: method, URL, headers, body),
 * `cacheWrites` (the `legendary_gameinfo` store by namespace and the `legendary_games_override` store under
 * `gamesOverride`), and `input` (the language, the online flag, what the cache held). The responses are in
 * `recorded/extra/<case>/exchanges.json` and `body-<n>.<ext>`.
 *
 * Request pinning: a bare `axios` call (the GraphQL and store-content requests) sends only the headers the code set,
 * and `axios`'s own `User-Agent` is added by its http adapter after the recorder (so the exchanges carry none); the
 * `axiosClient` calls (overrides, SDL) carry the GameLib User-Agent, written here as `GameLib/<VERSION>`.
 *
 * Recorder modes (D-08): `GAMELIB_EW_ORACLE=record` hits the live network for the cases marked `live`, only for the
 * three public hosts, and writes `recorded/extra/<case>/`; every error, empty and content-type branch is answered
 * by a synthetic response (flagged `synthetic` in `exchanges.json`) and never reaches the network. The default
 * replays, and a request with no recorded twin fails the case. `GAMELIB_WRITE_LEGENDARY_GOLDEN=1` writes the goldens
 * and seeds (the engine write flag is not used here); the default compares.
 *
 * The live titles: no title's namespace is committed for the 91-03 capture title (a namespace is a catalog id read
 * from the account's own legendary metadata, which this plan does not touch), so the GraphQL and store-content
 * exchanges are live for Fortnite (app name `Fortnite`, namespace `fn`: public, first party), the overrides document is
 * live, and the SDL is live for Fortnite (a JSON document) and for the capture title (the site answers an HTML page).
 *
 * The recorder is installed before the slice modules are imported: `axios.create` copies the default adapter when
 * an instance is made, so the modules that make `axiosClient` are loaded in `beforeAll`, after the first
 * `installRecorder`.
 */
import axios, { type AxiosInstance } from 'axios'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  syncSeeds,
  writeOrCheckSeed,
  writeOrCompareGolden
} from 'backend/testUtils/legendaryOracle/harness'
import type { LibraryRig } from 'backend/testUtils/legendaryOracle/libraryRig'
import {
  installRecorder,
  type RecorderOptions
} from 'backend/testUtils/engineWineOracle/recorder'

const SLICE = 'extra'
const CRATE = 'gamelib-legendary'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const EXTRA_FLOOR = 27

/** The capture title of 91-03 and 91-04 (its SDL answer is recorded; its namespace is not committed). */
const CAPTURE_APP = 'a65a0afe57db4cd1ae1d3f38e5c536a2'
/** A public first-party title, live for the GraphQL and store-content requests. */
const LIVE_APP = 'Fortnite'
const LIVE_NAMESPACE = 'fn'
/** A made-up title for the synthetic cases. */
const MADE_UP_APP = 'cafe0000000000000000000000000001'
const MADE_UP_TITLE = 'Oracle Quest'
const MADE_UP_NAMESPACE = 'oracle-namespace'

/** The only hosts a live case may reach. */
const PUBLIC_HOSTS = [
  'launcher.store.epicgames.com',
  'store-content.ak.epicgames.com',
  'heroic.legendary.gl'
]
const isPublicEndpoint = (url: string): boolean =>
  PUBLIC_HOSTS.includes(new URL(url).host)

type Json = Record<string, unknown>
type Synthetic = NonNullable<RecorderOptions['synthetic']>

// ---------------------------------------------------------------------------------------------
// Synthetic responses (labelled so: each is flagged `synthetic` in exchanges.json)
// ---------------------------------------------------------------------------------------------

const JSON_TYPE = { 'content-type': 'application/json; charset=utf-8' }
/** Exactly what `getGameSdl` compares the content type with. */
const PLAIN_JSON_TYPE = { 'content-type': 'application/json' }
const HTML_TYPE = { 'content-type': 'text/html; charset=utf-8' }

/** A GraphQL answer; several for one case are served in order (the slug query, then the sandbox query). */
const graphql = (body: unknown): Synthetic[number] => ({
  method: 'POST',
  path: '/graphql',
  status: 200,
  headers: JSON_TYPE,
  body: JSON.stringify(body)
})
const graphqlFailing = (): Synthetic[number] => ({
  method: 'POST',
  path: '/graphql',
  status: 0,
  body: '',
  networkError: true
})
const slugAnswer = (slug: string | null) =>
  graphql({
    data: {
      Catalog: {
        catalogNs: {
          mappings:
            slug === null ? [] : [{ pageSlug: slug, pageType: 'productHome' }]
        }
      }
    }
  })
const requirements = [
  { title: 'OS', minimum: 'Windows 10', recommended: 'Windows 11' },
  { title: 'Memory', minimum: '4 GB', recommended: '8 GB' }
]
const sandboxAnswer = (
  configuration: unknown[],
  windows: unknown = requirements
) =>
  graphql({
    data: {
      Product: {
        sandbox: {
          configuration: configuration.length
            ? [
                {
                  configs: {
                    shortDescription: 'A made-up sandbox description.',
                    technicalRequirements: { windows, macos: null }
                  }
                }
              ]
            : []
        }
      }
    }
  })

const productPath = (lang: string, slug: string): string =>
  `/api/${lang}/content/products/${slug}`
const productHome = (slug: string, withRequirements = true): unknown => ({
  pages: [
    { type: 'somethingElse', data: {} },
    {
      type: 'productHome',
      data: {
        about: {
          description: `${MADE_UP_TITLE} is a made-up product page (${slug}).`,
          shortDescription: 'A made-up short description.'
        },
        requirements: withRequirements
          ? { systems: [{ details: requirements }] }
          : {},
        meta: { releaseDate: '2020-01-01T00:00:00.000Z' }
      }
    }
  ]
})
const productPage = (
  lang: string,
  slug: string,
  body: unknown,
  status = 200
): Synthetic[number] => ({
  method: 'GET',
  path: productPath(lang, slug),
  status,
  headers: JSON_TYPE,
  body: JSON.stringify(body)
})
const productFailing = (
  lang: string,
  slug: string,
  status = 404
): Synthetic[number] =>
  productPage(
    lang,
    slug,
    { errorCode: 'errors.com.epicgames.not_found' },
    status
  )
const productNetworkError = (
  lang: string,
  slug: string
): Synthetic[number] => ({
  method: 'GET',
  path: productPath(lang, slug),
  status: 0,
  body: '',
  networkError: true
})

// ---------------------------------------------------------------------------------------------
// The rig modules (loaded after the recorder is installed) and the seeds
// ---------------------------------------------------------------------------------------------

type RigModule = typeof import('backend/testUtils/legendaryOracle/libraryRig')
let rigModule: RigModule
let axiosClient: AxiosInstance

type Seed = Record<string, string>
const metadataSeed = (
  app: string,
  title: string,
  namespace: string | undefined
): Seed => ({
  [`metadata/${app}.json`]: rigModule.metadataFile(app, title, { namespace })
})
/** Built once the rig module is loaded (a seed's text comes from the rig's builders). */
function seeds(): Record<string, Seed> {
  return {
    'game-live': metadataSeed(LIVE_APP, 'Fortnite', LIVE_NAMESPACE),
    'game-made-up': metadataSeed(MADE_UP_APP, MADE_UP_TITLE, MADE_UP_NAMESPACE),
    'game-no-namespace': metadataSeed(MADE_UP_APP, MADE_UP_TITLE, undefined)
  }
}

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

interface ExtraCase {
  id: string
  fn: 'getExtraInfo' | 'getGameOverride' | 'getGameSdl'
  seed: string
  /** The `language` the config store holds (absent: none, so `''`). */
  language?: string
  /** Whether the online monitor says online (default true). */
  online?: boolean
  /** The case may reach the live network (only the three public hosts) in record mode. */
  live?: boolean
  synthetic?: Synthetic
  /** A cache the case starts from (written before the recording starts). */
  cached?: { store: 'gameinfo' | 'override'; key: string; value: unknown }
  run: (rig: LibraryRig) => Promise<unknown>
  notes?: readonly string[]
}

const EXTRA_INFO_CACHED = {
  about: { description: 'cached description', shortDescription: 'cached' },
  reqs: requirements,
  storeUrl: 'https://www.epicgames.com/store/product/cached'
}

const extraInfo = (app: string) => async (rig: LibraryRig) =>
  rig.call(`getExtraInfo(${app})`, () =>
    rig.manager.getGame(app).getExtraInfo()
  )
const gameOverride = async (rig: LibraryRig) =>
  rig.call('getGameOverride()', () => rig.manager.getGameOverride())
const gameSdl = (app: string) => async (rig: LibraryRig) =>
  rig.call(`getGameSdl(${app})`, () => rig.manager.getGameSdl(app))

const MADE_UP_SLUG = 'oracle-quest-slug'
const TITLE_SLUG = 'oracle-quest'

/** A made-up case over the made-up title with the slug query answering `slugAnswer(MADE_UP_SLUG)` unless it says. */
const madeUp = (
  id: string,
  synthetic: Synthetic,
  extra: Partial<ExtraCase> = {}
): ExtraCase => ({
  id,
  fn: 'getExtraInfo',
  seed: 'game-made-up',
  synthetic,
  run: extraInfo(MADE_UP_APP),
  ...extra
})

const CASES: ExtraCase[] = [
  // --- getExtraInfo: before any request ---
  {
    id: 'extra--getExtraInfo--no-namespace-answers-the-empty-info',
    fn: 'getExtraInfo',
    seed: 'game-no-namespace',
    run: extraInfo(MADE_UP_APP)
  },
  {
    id: 'extra--getExtraInfo--cached-by-namespace-makes-no-request',
    fn: 'getExtraInfo',
    seed: 'game-made-up',
    cached: {
      store: 'gameinfo',
      key: MADE_UP_NAMESPACE,
      value: EXTRA_INFO_CACHED
    },
    run: extraInfo(MADE_UP_APP)
  },
  {
    id: 'extra--getExtraInfo--offline-answers-the-empty-info-with-no-request',
    fn: 'getExtraInfo',
    seed: 'game-made-up',
    online: false,
    run: extraInfo(MADE_UP_APP)
  },

  // --- getExtraInfo: the live title ---
  {
    id: 'extra--getExtraInfo--live-slug-mapping-found-and-the-api-answers',
    fn: 'getExtraInfo',
    seed: 'game-live',
    language: 'en-US',
    live: true,
    notes: [
      'Live (public, first party): the slug query on `launcher.store.epicgames.com/graphql` for the sandbox `fn`, then ' +
        'the store-content product page for the slug it answered; the result is written to `legendary_gameinfo` under `fn`.'
    ],
    run: extraInfo(LIVE_APP)
  },
  {
    id: 'extra--getExtraInfo--live-api-not-found-falls-back-to-the-sandbox-query',
    fn: 'getExtraInfo',
    seed: 'game-live',
    language: 'en-US',
    live: true,
    synthetic: [
      {
        method: 'GET',
        path: /^\/api\/en-US\/content\/products\//,
        status: 404,
        headers: JSON_TYPE,
        body: JSON.stringify({ errorCode: 'errors.com.epicgames.not_found' })
      }
    ],
    notes: [
      'The slug query and the sandbox query are live; the store-content page is a synthetic 404, so the GraphQL ' +
        'sandbox fallback runs.'
    ],
    run: extraInfo(LIVE_APP)
  },

  // --- getExtraInfo: the slug lookup ---
  madeUp(
    'extra--getExtraInfo--slug-not-found-uses-the-title-derived-slug',
    [slugAnswer(null), productPage('en', TITLE_SLUG, productHome(TITLE_SLUG))],
    { language: 'en' }
  ),
  madeUp(
    'extra--getExtraInfo--slug-request-failing-uses-the-title-derived-slug',
    [graphqlFailing(), productPage('en', TITLE_SLUG, productHome(TITLE_SLUG))],
    { language: 'en' }
  ),
  madeUp(
    'extra--getExtraInfo--slug-found-and-the-api-answers',
    [
      slugAnswer(MADE_UP_SLUG),
      productPage('en', MADE_UP_SLUG, productHome(MADE_UP_SLUG))
    ],
    { language: 'en' }
  ),

  // --- getExtraInfo: the language mapping ---
  madeUp(
    'extra--getExtraInfo--language-pt-maps-to-pt-BR',
    [
      slugAnswer(MADE_UP_SLUG),
      productPage('pt-BR', MADE_UP_SLUG, productHome(MADE_UP_SLUG))
    ],
    { language: 'pt' }
  ),
  madeUp(
    'extra--getExtraInfo--language-zh_Hans-maps-to-zh-CN',
    [
      slugAnswer(MADE_UP_SLUG),
      productPage('zh-CN', MADE_UP_SLUG, productHome(MADE_UP_SLUG))
    ],
    { language: 'zh_Hans' }
  ),
  madeUp(
    'extra--getExtraInfo--language-es-maps-to-es-ES',
    [
      slugAnswer(MADE_UP_SLUG),
      productPage('es-ES', MADE_UP_SLUG, productHome(MADE_UP_SLUG))
    ],
    { language: 'es' }
  ),
  madeUp(
    'extra--getExtraInfo--language-fr-is-used-as-is',
    [
      slugAnswer(MADE_UP_SLUG),
      productPage('fr', MADE_UP_SLUG, productHome(MADE_UP_SLUG))
    ],
    { language: 'fr' }
  ),
  madeUp(
    'extra--getExtraInfo--no-language-configured-leaves-an-empty-path-segment',
    [
      slugAnswer(MADE_UP_SLUG),
      {
        method: 'GET',
        path: `/api//content/products/${MADE_UP_SLUG}`,
        status: 200,
        headers: JSON_TYPE,
        body: JSON.stringify(productHome(MADE_UP_SLUG))
      }
    ],
    {
      notes: [
        'With no `language` in the config store the URL is `.../api//content/products/<slug>`: the empty language is ' +
          'interpolated as it is.'
      ]
    }
  ),

  // --- getExtraInfo: the API does not answer, the sandbox query does ---
  madeUp(
    'extra--getExtraInfo--api-without-a-product-home-falls-back-to-the-sandbox-query',
    [
      slugAnswer(MADE_UP_SLUG),
      productPage('en', MADE_UP_SLUG, { pages: [{ type: 'other', data: {} }] }),
      sandboxAnswer([{}])
    ],
    { language: 'en' }
  ),
  madeUp(
    'extra--getExtraInfo--api-page-without-requirements-throws-and-falls-back',
    [
      slugAnswer(MADE_UP_SLUG),
      productPage('en', MADE_UP_SLUG, productHome(MADE_UP_SLUG, false)),
      sandboxAnswer([{}])
    ],
    {
      language: 'en',
      notes: [
        'A product page with no `requirements.systems` throws inside the API parse; the error is logged and the ' +
          'sandbox query answers.'
      ]
    }
  ),
  madeUp(
    'extra--getExtraInfo--sandbox-without-a-configuration-answers-the-empty-info',
    [
      slugAnswer(MADE_UP_SLUG),
      productFailing('en', MADE_UP_SLUG),
      sandboxAnswer([])
    ],
    { language: 'en' }
  ),
  madeUp(
    'extra--getExtraInfo--sandbox-without-windows-requirements-answers-the-empty-info',
    [
      slugAnswer(MADE_UP_SLUG),
      productFailing('en', MADE_UP_SLUG),
      sandboxAnswer([{}], null)
    ],
    { language: 'en' }
  ),
  madeUp(
    'extra--getExtraInfo--every-fetch-failing-answers-the-empty-info',
    [graphqlFailing(), productNetworkError('en', TITLE_SLUG), graphqlFailing()],
    { language: 'en' }
  ),

  // --- getGameOverride ---
  {
    id: 'extra--getGameOverride--cached-makes-no-request',
    fn: 'getGameOverride',
    seed: 'game-made-up',
    cached: {
      store: 'override',
      key: 'gamesOverride',
      value: { 'made-up': { executable: 'Game.exe' } }
    },
    run: gameOverride
  },
  {
    id: 'extra--getGameOverride--live-fetched-and-stored',
    fn: 'getGameOverride',
    seed: 'game-made-up',
    live: true,
    notes: [
      'Live: `heroic.legendary.gl/v1/version.json` through `axiosClient`; its `game_overrides` is written to ' +
        '`legendary_games_override` under `gamesOverride`.'
    ],
    run: gameOverride
  },
  {
    id: 'extra--getGameOverride--response-without-overrides-stores-nothing',
    fn: 'getGameOverride',
    seed: 'game-made-up',
    synthetic: [
      {
        method: 'GET',
        path: '/v1/version.json',
        status: 200,
        headers: JSON_TYPE,
        body: JSON.stringify({ cx_bottles: [] })
      }
    ],
    run: gameOverride
  },
  {
    id: 'extra--getGameOverride--failure-is-rethrown-after-a-warning',
    fn: 'getGameOverride',
    seed: 'game-made-up',
    synthetic: [
      {
        method: 'GET',
        path: '/v1/version.json',
        status: 500,
        headers: JSON_TYPE,
        body: JSON.stringify({ error: 'synthetic' })
      }
    ],
    run: gameOverride
  },

  // --- getGameSdl ---
  {
    id: 'extra--getGameSdl--live-json-answer-puts-the-required-entry-first',
    fn: 'getGameSdl',
    seed: 'game-live',
    live: true,
    notes: [
      'Live: `heroic.legendary.gl/v1/sdl/Fortnite.json`, an `application/json` document. A `__required` entry becomes ' +
        '`required: true` and is placed first.'
    ],
    run: gameSdl(LIVE_APP)
  },
  {
    id: 'extra--getGameSdl--synthetic-json-answer-moves-required-to-the-front',
    fn: 'getGameSdl',
    seed: 'game-made-up',
    synthetic: [
      {
        method: 'GET',
        path: `/v1/sdl/${MADE_UP_APP}.json`,
        status: 200,
        headers: PLAIN_JSON_TYPE,
        body: JSON.stringify({
          optional: {
            name: 'Voice packs',
            description: 'Voices',
            tags: ['voice']
          },
          __required: { name: 'Game', description: 'The game', tags: [''] }
        })
      }
    ],
    notes: [
      'Synthetic: the `__required` entry comes last in the document and first in the answer.'
    ],
    run: gameSdl(MADE_UP_APP)
  },
  {
    id: 'extra--getGameSdl--live-non-json-content-type-answers-empty',
    fn: 'getGameSdl',
    seed: 'game-made-up',
    live: true,
    notes: [
      'Live: the capture title has no SDL document; the site answers its HTML page with status 200, and a content type ' +
        'that is not exactly `application/json` answers `[]`.'
    ],
    run: gameSdl(CAPTURE_APP)
  },
  {
    id: 'extra--getGameSdl--json-with-a-charset-is-not-application-json',
    fn: 'getGameSdl',
    seed: 'game-made-up',
    synthetic: [
      {
        method: 'GET',
        path: `/v1/sdl/${MADE_UP_APP}.json`,
        status: 200,
        headers: JSON_TYPE,
        body: JSON.stringify({ a: { name: 'A', description: 'a', tags: [] } })
      }
    ],
    notes: [
      'The check is a strict string comparison with `application/json`: a real JSON answer that adds `; charset=utf-8` ' +
        'answers `[]`.'
    ],
    run: gameSdl(MADE_UP_APP)
  },
  {
    id: 'extra--getGameSdl--failure-answers-empty-after-a-warning',
    fn: 'getGameSdl',
    seed: 'game-made-up',
    synthetic: [
      {
        method: 'GET',
        path: `/v1/sdl/${MADE_UP_APP}.json`,
        status: 500,
        headers: HTML_TYPE,
        body: '<html>synthetic</html>'
      }
    ],
    run: gameSdl(MADE_UP_APP)
  }
]

// ---------------------------------------------------------------------------------------------
// The runner
// ---------------------------------------------------------------------------------------------

const GAMELIB_UA = /^GameLib\/\S+/

/** What one request carried as it left the code, with the version of the GameLib User-Agent made stable. */
function describeRequest(config: {
  method?: string
  headers?: unknown
  data?: unknown
}): (url: string) => Json {
  const rawHeaders = config.headers as { toJSON?: () => Json } | undefined
  const headers = Object.fromEntries(
    Object.entries(rawHeaders?.toJSON?.() ?? {})
      .filter(([, value]) => value !== undefined)
      .map(([name, value]) => [
        name,
        typeof value === 'string'
          ? value.replace(GAMELIB_UA, 'GameLib/<VERSION>')
          : value
      ])
      .sort(([a], [b]) => ((a as string) < (b as string) ? -1 : 1))
  )
  const body =
    config.data === undefined
      ? undefined
      : typeof config.data === 'string'
        ? config.data
        : JSON.stringify(config.data)
  return (url) => ({
    method: (config.method ?? 'get').toUpperCase(),
    url,
    headers,
    ...(body === undefined ? {} : { body })
  })
}

/** Records every request an axios instance sends, as it leaves the code. */
function captureRequests(client: AxiosInstance, into: Json[]): () => void {
  const id = client.interceptors.request.use((config) => {
    into.push(describeRequest(config)(axios.getUri(config)))
    return config
  })
  return () => client.interceptors.request.eject(id)
}

const runCase = async (c: ExtraCase): Promise<void> => {
  const allSeeds = seeds()
  const seedDir = writeOrCheckSeed(SLICE, c.seed, allSeeds[c.seed] ?? {})
  const recorder = installRecorder({
    crate: CRATE,
    slice: SLICE,
    caseId: c.id,
    synthetic: c.synthetic,
    allowLive: c.live ? isPublicEndpoint : () => false
  })
  const requests: Json[] = []
  const cacheWrites: Json[] = []
  const stop = [
    captureRequests(axios, requests),
    captureRequests(axiosClient, requests)
  ]
  try {
    await rigModule.withLibraryRig(
      {
        seedDir,
        epicOffline: false,
        online: c.online ?? true,
        script: [],
        setup: (rig) => {
          if (c.language !== undefined) {
            rig.deps.stores.kvs.configStore.set('language', c.language)
          }
          if (c.cached?.store === 'gameinfo') {
            rig.deps.stores.legendary.gameInfoStore.set(
              c.cached.key,
              c.cached.value as never
            )
          }
          if (c.cached?.store === 'override') {
            rig.deps.stores.legendary.gamesOverrideStore.set(
              'gamesOverride',
              c.cached.value as never
            )
          }
        }
      },
      async (rig) => {
        const stores = rig.deps.stores.legendary
        const watch = (
          name: string,
          store: { set: (key: never, value: never) => unknown }
        ) => {
          const real = store.set.bind(store)
          jest.spyOn(store, 'set').mockImplementation(((
            key: string,
            value: unknown
          ) => {
            cacheWrites.push({
              store: name,
              key,
              value: structuredClone(value)
            })
            return real(key as never, value as never)
          }) as never)
        }
        watch('legendary_gameinfo', stores.gameInfoStore)
        watch('legendary_games_override', stores.gamesOverrideStore)
        await rig.boot()
        await c.run(rig)
        await recorder.finish()
        writeOrCompareGolden(SLICE, c.id, {
          case: c.id,
          fn: c.fn,
          seed: c.seed,
          input: {
            language: c.language ?? null,
            online: c.online ?? true,
            cached: c.cached ?? null,
            live: c.live ?? false
          },
          meta: { notes: c.notes ?? [] },
          ...rig.record({ requests, cacheWrites })
        })
      }
    )
  } finally {
    for (const eject of stop) eject()
  }
}

describe('legendary extra-info, override and SDL oracle', () => {
  beforeAll(async () => {
    // The first install sets the shared adapter; the modules that make `axiosClient` are loaded after it.
    installRecorder({ crate: CRATE, slice: SLICE, caseId: '_boot' })
    rigModule = await import('backend/testUtils/legendaryOracle/libraryRig')
    axiosClient = (await import('backend/utils')).axiosClient
  })

  it('the shared axios client passes through the recorder', () => {
    expect(axiosClient.defaults.adapter).toBe(axios.defaults.adapter)
  })

  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await runCase(c)
  })

  it('has the vacuous-pass guards', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(SLICE, ids, EXTRA_FLOOR)
    syncSeeds(
      SLICE,
      CASES.map((c) => c.seed)
    )
    assertManifest(SLICE, ids, EXTRA_FLOOR)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(SLICE, EXTRA_FLOOR)
  })

  it('every case runs over a seed this file builds, and every seed has a case', () => {
    const built = Object.keys(seeds())
    for (const c of CASES) expect(built).toContain(c.seed)
    expect(built.filter((id) => !CASES.some((c) => c.seed === id))).toEqual([])
  })

  it('every live case reaches only the public hosts', () => {
    expect(PUBLIC_HOSTS).toEqual([
      'launcher.store.epicgames.com',
      'store-content.ak.epicgames.com',
      'heroic.legendary.gl'
    ])
    expect(
      isPublicEndpoint('https://heroic.legendary.gl/v1/version.json')
    ).toBe(true)
    expect(isPublicEndpoint('https://example.invalid/x')).toBe(false)
  })
})
