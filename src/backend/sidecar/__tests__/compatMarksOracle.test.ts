/**
 * Records what the TypeScript "Runs for me" handlers answered (Phase 98.1, 98.1-10), for the Rust replay in
 * `src-tauri/src/compat_native.rs`. One golden per case under
 * `src-tauri/crates/gamelib-app/tests/fixtures/golden/compat/`, written with `GAMELIB_WRITE_COMPAT_GOLDEN=1` and
 * compared otherwise.
 *
 * Each case drives the real registered handler over the real runs-for-me store in a fresh fake HOME profile, and
 * records the reply, the stored document before and after, the pushes, and whether the sidecar's argument schema
 * let the payload reach the handler (`wire`): the schema refused every malformed payload before the handler ran.
 * `getRunsForMeMap` has no registered handler once Rust serves it; its cases then call the function that handler
 * was.
 */
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'fs'
import { join } from 'path'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden,
  type GoldenOptions
} from 'backend/testUtils/goldenIo'
import { createFakeHomeProfile } from 'backend/testUtils/fakeHomeProfile'
import { createTestStoreRoot } from 'backend/testUtils/testStoreRoot'
import { createStoreRegistry } from 'backend/stores/storeRegistry'
import { createRunsForMeStores } from 'backend/runsForMe/stores'
import { getRunsForMeMap } from 'backend/runsForMe'
import { registerEnrichmentFlows } from '../enrichmentFlowRegistration'
import { validateInbound } from '../ipcValidation'

const FAMILY = 'compat'
/** The fewest cases the family may hold: lowering the manifest's floor alone cannot weaken this. */
const FLOOR = 38

const OPTIONS: GoldenOptions = {
  root: join(
    __dirname,
    '..',
    '..',
    '..',
    '..',
    'src-tauri',
    'crates',
    'gamelib-app',
    'tests',
    'fixtures'
  ),
  mode: process.env.GAMELIB_WRITE_COMPAT_GOLDEN === '1' ? 'write' : 'compare'
}

type Channel = 'getRunsForMeMap' | 'setRunsForMe'
type Doc = Record<string, unknown>

interface Case {
  id: string
  channel: Channel
  /** The store document before the call; `{}` is a store with no file. */
  seed: Doc
  args: unknown[]
}

/** A record with three valid states, and values that are not one of them. */
const MIXED = {
  games: {
    'a.dotted.name_gog': 'auto',
    b_steam: 'user-on',
    c_nile: 'user-off',
    bad_word_gog: 'yes',
    bad_case_gog: 'Auto',
    bad_number_gog: 1,
    bad_null_gog: null,
    bad_bool_gog: true,
    bad_object_gog: { state: 'auto' }
  }
}

const RUNNERS = ['legendary', 'gog', 'sideload', 'nile', 'steam']

const get = (id: string, seed: Doc): Case => ({
  id: `get-${id}`,
  channel: 'getRunsForMeMap',
  seed,
  args: []
})

const set = (id: string, seed: Doc, payload: unknown): Case => ({
  id: `set-${id}`,
  channel: 'setRunsForMe',
  seed,
  args: [payload]
})

const good = { appName: 'x.bad', runner: 'gog', on: true }

const CASES: Case[] = [
  get('no-file', {}),
  get('empty-games', { games: {} }),
  get('mixed-states', MIXED),
  get('games-array', { games: ['auto', 'user-on'] }),
  get('games-string', { games: 'auto' }),
  get('games-number', { games: 7 }),
  get('games-null', { games: null }),
  ...RUNNERS.flatMap((runner) => [
    set(`on-${runner}`, {}, { appName: 'the.game', runner, on: true }),
    set(`off-${runner}`, MIXED, { appName: 'the.game', runner, on: false })
  ]),
  set('off-over-auto', MIXED, {
    appName: 'a.dotted.name',
    runner: 'gog',
    on: false
  }),
  set('on-over-off', MIXED, { appName: 'c', runner: 'nile', on: true }),
  set('on-over-array', { games: ['auto'] }, good),
  set('on-over-string', { games: 'auto' }, good),
  set('null-payload', MIXED, null),
  set('string-payload', MIXED, 'x.bad'),
  set('number-payload', MIXED, 7),
  set('array-payload', MIXED, ['x.bad', 'gog', true]),
  set('empty-object', MIXED, {}),
  set('missing-app-name', MIXED, { runner: 'gog', on: true }),
  set('empty-app-name', MIXED, { ...good, appName: '' }),
  set('number-app-name', MIXED, { ...good, appName: 7 }),
  set('missing-runner', MIXED, { appName: 'x.bad', on: true }),
  set('unknown-runner', MIXED, { ...good, runner: 'epic' }),
  set('upper-case-runner', MIXED, { ...good, runner: 'GOG' }),
  set('number-runner', MIXED, { ...good, runner: 3 }),
  set('missing-on', MIXED, { appName: 'x.bad', runner: 'gog' }),
  set('string-on', MIXED, { ...good, on: 'yes' }),
  set('number-on', MIXED, { ...good, on: 1 }),
  set('null-on', MIXED, { ...good, on: null }),
  set('malformed-over-array', { games: ['auto'] }, null)
]

type Handler = (event: unknown, ...args: unknown[]) => unknown

function readDoc(path: string): Doc {
  if (!existsSync(path)) return {}
  const doc = JSON.parse(readFileSync(path, 'utf8')) as Doc
  delete doc.__internal__
  return doc
}

/** Runs one case through the real handler over the real store, in its own fake HOME. */
async function record(testCase: Case): Promise<Doc> {
  const profile = createFakeHomeProfile({ prefix: 'gamelib-compatoracle-' })
  try {
    const userData = join(profile.root, 'GameLib')
    const path = join(userData, 'store', 'runs-for-me.json')
    if (Object.keys(testCase.seed).length > 0) {
      mkdirSync(join(userData, 'store'), { recursive: true })
      writeFileSync(path, JSON.stringify(testCase.seed))
    }
    const stores = {
      runsForMe: createRunsForMeStores({
        registry: createStoreRegistry(),
        root: createTestStoreRoot(userData)
      })
    }
    const pushes: unknown[][] = []
    const sendFrontendMessage = (...message: unknown[]) => {
      pushes.push(structuredClone(message))
    }
    const handlers = new Map<string, Handler>()
    const deps = {
      ipc: {
        handle: (channel: string, handler: Handler) =>
          handlers.set(channel, handler)
      },
      stores,
      sendFrontendMessage
    }
    registerEnrichmentFlows(deps as never)

    const handler =
      handlers.get(testCase.channel) ??
      (testCase.channel === 'getRunsForMeMap'
        ? () => getRunsForMeMap(deps as never)
        : undefined)
    if (!handler) throw new Error(`${testCase.channel} is not registered`)
    const reply = await handler(undefined, ...structuredClone(testCase.args))

    const wire =
      testCase.channel === 'getRunsForMeMap' ||
      validateInbound(testCase.channel, 'invoke', testCase.args).ok
        ? 'accepted'
        : 'refused'
    return {
      channel: testCase.channel,
      args: testCase.args,
      seed: testCase.seed,
      reply,
      after: readDoc(path),
      pushes,
      wire
    }
  } finally {
    profile.dispose()
  }
}

describe('compatibility marks oracle (98.1-10)', () => {
  it.each(CASES.map((testCase) => [testCase.id, testCase] as const))(
    '%s',
    async (id, testCase) => {
      const golden = await record(testCase)
      writeOrCompareGolden(FAMILY, id, golden, OPTIONS)
    }
  )

  it('holds one golden per case, at or above the floor', () => {
    const ids = CASES.map((testCase) => testCase.id)
    syncManifest(FAMILY, ids, FLOOR, OPTIONS)
    assertManifest(FAMILY, ids, FLOOR, OPTIONS)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(FAMILY, FLOOR, OPTIONS)
  })
})
