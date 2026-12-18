/**
 * The store-embed oracle (98-07): drives the real `registerStoreEmbedFlows` through each case and records, or compares,
 * the golden the Rust repack and reply code (`gamelib_app::store_embed`) replays. `GAMELIB_WRITE_STORE_EMBED_GOLDEN=1`
 * records; the default run compares, so a hand edit of a golden or a change in the registration fails here.
 */
import {
  assertStoreEmbedManifest,
  runStoreEmbedCase,
  syncStoreEmbedManifest,
  writeOrCompareStoreEmbedGolden,
  type RustScript,
  type StoreEmbedCase
} from '../harness'

/** The fewest cases the family may hold: lowering the manifest's floor alone cannot weaken this. */
const CASE_FLOOR = 58

const URL_A = 'https://store.steampowered.com/app/220'
const HOME = 'https://store.steampowered.com/'
const BOUNDS = { x: 290.5, y: 96.5, w: 760.25, h: 560.75 }

/**
 * A malformed answer is echoed into the message by `JSON.stringify`, which prints keys in insertion order, and `serde_json` prints
 * them sorted: so every scripted answer is written with its keys sorted, and the two agree.
 */
const sortKeys = (value: unknown): unknown => {
  if (Array.isArray(value)) return value.map(sortKeys)
  if (value !== null && typeof value === 'object') {
    const object = value as Record<string, unknown>
    return Object.fromEntries(
      Object.keys(object)
        .sort()
        .map((key) => [key, sortKeys(object[key])])
    )
  }
  return value
}

const ok = (value: unknown = null): RustScript => ({ ok: sortKeys(value) })
const fail = (error: string): RustScript => ({ error })

/** The state the Tauri-managed embed pushes: no `surface` field at all. */
const TAURI_STATE = {
  url: URL_A,
  host: 'store.steampowered.com',
  canGoBack: true,
  canGoForward: false
}

/** The state the macOS Epic surface pushes: every `'epic'` field is present. */
const EPIC_STATE = {
  url: 'https://store.epicgames.com/en-US/',
  host: 'store.epicgames.com',
  canGoBack: false,
  canGoForward: false,
  surface: 'epic',
  loadTimedOut: false,
  challenged: false,
  blockedLauncherSchemeCount: 2
}

const BAD_SURFACE = {
  canGoBack: false,
  canGoForward: false,
  host: 'x.test',
  surface: 'banana',
  url: 'https://x.test/'
}
const MISSING_CAN_GO_BACK = {
  canGoForward: false,
  host: 'x.test',
  url: 'https://x.test/'
}

const open = (
  id: string,
  description: string,
  args: unknown[],
  rust: RustScript
): StoreEmbedCase => ({
  id,
  description,
  channel: 'storeEmbedOpen',
  args,
  rust
})

const noArg = (
  channel: string,
  id: string,
  description: string,
  rust: RustScript
): StoreEmbedCase => ({ id, description, channel, args: [], rust })

const navigate = (
  id: string,
  description: string,
  rust: RustScript
): StoreEmbedCase => ({
  id,
  description,
  channel: 'storeEmbedNavigate',
  args: [URL_A],
  rust
})

const setBounds = (
  id: string,
  description: string,
  args: unknown[],
  rust: RustScript
): StoreEmbedCase => ({
  id,
  description,
  channel: 'storeEmbedSetBounds',
  args,
  rust
})

const CASES: StoreEmbedCase[] = [
  // ---- storeEmbedOpen ----
  open(
    'open-ok-with-home-url',
    'the renderer args [url, bounds, storeKey, homeUrl] become one wire object; null answers {status: ok}',
    [HOME, BOUNDS, 'steam', 'https://store.steampowered.com/home'],
    ok()
  ),
  open(
    'open-ok-without-home-url',
    'a missing homeUrl is absent from the wire object, not null',
    [HOME, BOUNDS, 'gog'],
    ok()
  ),
  open(
    'open-ok-null-home-url',
    'a positional undefined crosses the renderer wire as null and reaches Rust as homeUrl null',
    [HOME, BOUNDS, 'gog', undefined],
    ok()
  ),
  open(
    'open-store-key-reaches-the-wire',
    'storeKey is in the open wire args (Phase 50: it routes the Epic store key to the macOS surface)',
    ['https://store.epicgames.com/', BOUNDS, 'epic'],
    ok()
  ),
  open(
    'open-rust-error',
    'a Rust error string is the renderer error, with no wrapping',
    [HOME, BOUNDS, 'steam'],
    fail('store_embed_open:bad-url:relative URL without a base')
  ),
  open(
    'open-malformed-response',
    'any answer but null is a malformed response, answered as an error',
    [HOME, BOUNDS, 'steam'],
    ok('x')
  ),

  // ---- storeEmbedSetBounds (send) ----
  setBounds(
    'set-bounds-ok',
    'the rect crosses unchanged as one wire object, fractions included',
    [BOUNDS],
    ok()
  ),
  setBounds(
    'set-bounds-zero-rect',
    'a zero rect is a valid rect to the courier (Rust ignores it as an unmounted slot)',
    [{ x: 0, y: 0, w: 0, h: 0 }],
    ok()
  ),
  setBounds(
    'set-bounds-rust-error',
    'a Rust error is logged, never answered (a send has no reply)',
    [BOUNDS],
    fail('store_embed_set_bounds:set_size-failed:boom')
  ),
  setBounds(
    'set-bounds-malformed-response',
    'any answer but null is logged as a malformed response',
    [BOUNDS],
    ok(true)
  ),
  setBounds(
    'set-bounds-missing-coordinate-refused',
    'a missing coordinate is refused before Rust is called, never substituted',
    [{ y: 0, w: 10, h: 10 }],
    ok()
  ),
  setBounds(
    'set-bounds-null-coordinate-refused',
    'a null coordinate is refused before Rust is called',
    [{ x: null, y: 0, w: 10, h: 10 }],
    ok()
  ),
  setBounds(
    'set-bounds-string-coordinate-refused',
    'a string coordinate is refused before Rust is called',
    [{ x: 0, y: 'a', w: 10, h: 10 }],
    ok()
  ),

  // ---- hide, show, close ----
  noArg('storeEmbedHide', 'hide-ok', 'null answers {status: ok}', ok()),
  noArg(
    'storeEmbedHide',
    'hide-rust-error',
    'a Rust error is the renderer error',
    fail('store_embed_hide:failed:boom')
  ),
  noArg(
    'storeEmbedHide',
    'hide-malformed-response',
    'any answer but null is a malformed response',
    ok({ status: 'ok' })
  ),
  noArg('storeEmbedShow', 'show-ok', 'null answers {status: ok}', ok()),
  noArg(
    'storeEmbedShow',
    'show-rust-error',
    'a Rust error is the renderer error',
    fail('store_embed_show:failed:boom')
  ),
  noArg(
    'storeEmbedShow',
    'show-malformed-response',
    'any answer but null is a malformed response',
    ok(1)
  ),
  noArg('storeEmbedClose', 'close-ok', 'null answers {status: ok}', ok()),
  noArg(
    'storeEmbedClose',
    'close-rust-error',
    'a Rust error is the renderer error',
    fail('store_embed_close:failed:boom')
  ),
  noArg(
    'storeEmbedClose',
    'close-malformed-response',
    'any answer but null is a malformed response',
    ok(['x'])
  ),

  // ---- storeEmbedTakeNavEvents ----
  noArg(
    'storeEmbedTakeNavEvents',
    'take-nav-events-empty',
    'an empty drain is the healthy idle answer',
    ok([])
  ),
  noArg(
    'storeEmbedTakeNavEvents',
    'take-nav-events-two-events-in-order',
    'events come back oldest first, each rebuilt field for field',
    ok([TAURI_STATE, { ...TAURI_STATE, canGoBack: false, loadTimedOut: true }])
  ),
  noArg(
    'storeEmbedTakeNavEvents',
    'take-nav-events-epic-event',
    "a valid 'epic' surface passes through with its three required fields",
    ok([EPIC_STATE])
  ),
  noArg(
    'storeEmbedTakeNavEvents',
    'take-nav-events-event-without-surface-accepted',
    'an event with no surface field is accepted and stays without one',
    ok([TAURI_STATE])
  ),
  noArg(
    'storeEmbedTakeNavEvents',
    'take-nav-events-extra-fields-dropped',
    'a field the shape does not name is dropped from the rebuilt event',
    ok([{ ...TAURI_STATE, junk: 1 }])
  ),
  noArg(
    'storeEmbedTakeNavEvents',
    'take-nav-events-malformed-surface-answers-empty',
    'a surface that is neither tauri nor epic refuses the whole drain, answered as []',
    ok([TAURI_STATE, BAD_SURFACE])
  ),
  noArg(
    'storeEmbedTakeNavEvents',
    'take-nav-events-not-an-array-answers-empty',
    'a non-array answer is answered as []',
    ok({ url: 'x' })
  ),
  noArg(
    'storeEmbedTakeNavEvents',
    'take-nav-events-rust-error-answers-empty',
    'a Rust error is logged and answered as []',
    fail('store_embed_take_nav_events:unsupported-platform')
  ),
  noArg(
    'storeEmbedTakeNavEvents',
    'take-nav-events-epic-missing-load-timed-out-answers-empty',
    "an 'epic' event without loadTimedOut is refused",
    ok([
      {
        blockedLauncherSchemeCount: 0,
        canGoBack: false,
        canGoForward: false,
        challenged: false,
        host: 'store.epicgames.com',
        surface: 'epic',
        url: 'https://store.epicgames.com/'
      }
    ])
  ),
  noArg(
    'storeEmbedTakeNavEvents',
    'take-nav-events-challenged-off-epic-answers-empty',
    "challenged is forbidden off the 'epic' surface",
    ok([{ ...TAURI_STATE, challenged: true }])
  ),
  noArg(
    'storeEmbedTakeNavEvents',
    'take-nav-events-fractional-blocked-count-answers-empty',
    "blockedLauncherSchemeCount must be a non-negative integer on 'epic'",
    ok([{ ...EPIC_STATE, blockedLauncherSchemeCount: 1.5 }])
  ),
  noArg(
    'storeEmbedTakeNavEvents',
    'take-nav-events-non-boolean-load-timed-out-answers-empty',
    'loadTimedOut present off epic must be a boolean',
    ok([{ ...TAURI_STATE, loadTimedOut: 'yes' }])
  ),

  // ---- storeEmbedBack ----
  noArg(
    'storeEmbedBack',
    'back-ok',
    'the nav state rides alongside the status',
    ok(TAURI_STATE)
  ),
  noArg(
    'storeEmbedBack',
    'back-ok-epic-state',
    "an 'epic' nav state passes through",
    ok(EPIC_STATE)
  ),
  noArg(
    'storeEmbedBack',
    'back-rust-error',
    'a Rust error is the renderer error',
    fail('store_embed_back:no-back-entry')
  ),
  noArg(
    'storeEmbedBack',
    'back-malformed-surface',
    "a surface that is neither 'tauri' nor 'epic' is a malformed response",
    ok(BAD_SURFACE)
  ),
  noArg(
    'storeEmbedBack',
    'back-malformed-missing-can-go-back',
    'a state without canGoBack is a malformed response, never defaulted',
    ok(MISSING_CAN_GO_BACK)
  ),
  noArg(
    'storeEmbedBack',
    'back-malformed-null-answer',
    'null is not a navigation state',
    ok(null)
  ),

  // ---- storeEmbedForward, storeEmbedReload ----
  noArg(
    'storeEmbedForward',
    'forward-ok',
    'the nav state rides alongside the status',
    ok({ ...TAURI_STATE, canGoForward: true })
  ),
  noArg(
    'storeEmbedForward',
    'forward-rust-error',
    'a Rust error is the renderer error',
    fail('store_embed_forward:no-forward-entry')
  ),
  noArg(
    'storeEmbedForward',
    'forward-malformed-surface',
    'a bad surface is a malformed response',
    ok(BAD_SURFACE)
  ),
  noArg(
    'storeEmbedReload',
    'reload-ok',
    'the nav state rides alongside the status',
    ok(TAURI_STATE)
  ),
  noArg(
    'storeEmbedReload',
    'reload-rust-error',
    'a Rust error is the renderer error',
    fail('store_embed_reload:failed:boom')
  ),
  noArg(
    'storeEmbedReload',
    'reload-malformed-string-answer',
    'a string is not a navigation state',
    ok('nope')
  ),

  // ---- storeEmbedNavigate ----
  navigate(
    'navigate-ok',
    'the url crosses as one wire object; the nav state rides alongside the status',
    ok(TAURI_STATE)
  ),
  navigate(
    'navigate-rust-error',
    'a Rust error is the renderer error',
    fail('store_embed_navigate:bad-url:relative URL without a base')
  ),
  navigate(
    'navigate-malformed-surface',
    'a bad surface is a malformed response',
    ok(BAD_SURFACE)
  ),
  navigate(
    'navigate-malformed-non-string-url',
    'a state whose url is not a string is a malformed response',
    ok({
      canGoBack: false,
      canGoForward: false,
      host: 'x.test',
      url: 5
    })
  ),
  navigate(
    'navigate-malformed-non-string-host',
    'a state whose host is not a string is a malformed response',
    ok({
      canGoBack: false,
      canGoForward: false,
      host: null,
      url: 'https://x.test/'
    })
  ),
  navigate(
    'navigate-malformed-can-go-forward',
    'a state whose canGoForward is not a boolean is a malformed response',
    ok({
      canGoBack: false,
      canGoForward: 'no',
      host: 'x.test',
      url: 'https://x.test/'
    })
  ),
  navigate(
    'navigate-malformed-epic-missing-challenged',
    "an 'epic' state without challenged is a malformed response",
    ok({
      blockedLauncherSchemeCount: 0,
      canGoBack: false,
      canGoForward: false,
      host: 'store.epicgames.com',
      loadTimedOut: false,
      surface: 'epic',
      url: 'https://store.epicgames.com/'
    })
  ),
  navigate(
    'navigate-malformed-epic-negative-count',
    "an 'epic' state with a negative blocked count is a malformed response",
    ok({ ...EPIC_STATE, blockedLauncherSchemeCount: -1 })
  ),
  navigate(
    'navigate-malformed-blocked-count-off-epic',
    "blockedLauncherSchemeCount is forbidden off the 'epic' surface",
    ok({
      blockedLauncherSchemeCount: 1,
      canGoBack: false,
      canGoForward: false,
      host: 'x.test',
      url: 'https://x.test/'
    })
  ),
  navigate(
    'navigate-ok-load-timed-out-off-epic',
    'loadTimedOut present off epic is kept, never defaulted',
    ok({ ...TAURI_STATE, loadTimedOut: true })
  ),
  navigate(
    'navigate-ok-surface-tauri',
    "an explicit 'tauri' surface passes through",
    ok({ ...TAURI_STATE, surface: 'tauri' })
  ),
  noArg(
    'storeEmbedBack',
    'back-malformed-array-answer',
    'an array is an object to the TypeScript, so the first missing field is named',
    ok([])
  )
]

/**
 * Channels whose TypeScript handler is already deleted (98-07): the committed golden is their record, so a case is not re-run (there
 * is nothing left to run) and only the manifest still counts it. A channel moves here in the commit that deletes its handler; at the end
 * of Task 2 that is all ten, and the recorder is deleted with the registration it drove in Task 3.
 */
const DELETED_CHANNELS = new Set<string>([
  'storeEmbedOpen',
  'storeEmbedSetBounds',
  'storeEmbedHide',
  'storeEmbedShow',
  'storeEmbedClose',
  'storeEmbedBack',
  'storeEmbedForward',
  'storeEmbedReload',
  'storeEmbedNavigate',
  'storeEmbedTakeNavEvents'
])

const LIVE_CASES = CASES.filter((c) => !DELETED_CHANNELS.has(c.channel))

describe('store embed oracle', () => {
  // Every channel's handler is deleted, so no case has a TypeScript left to run; the table is kept for its ids and as the record of what
  // the goldens cover. A live case (a channel not yet in DELETED_CHANNELS) is recorded or compared as before.
  if (LIVE_CASES.length > 0) {
    it.each(LIVE_CASES)('records $id', async (testCase) => {
      const golden = await runStoreEmbedCase(testCase)
      writeOrCompareStoreEmbedGolden(testCase.id, golden)
    })

    it('records the same golden twice: nothing in a case depends on the host or the run', async () => {
      const first = LIVE_CASES[0]
      if (!first) throw new Error('no case to run')
      expect(JSON.stringify(await runStoreEmbedCase(first))).toBe(
        JSON.stringify(await runStoreEmbedCase(first))
      )
    })
  }

  it('names a channel the goldens cover for every case', () => {
    const names = new Set(CASES.map((testCase) => testCase.channel))
    expect(names.size).toBe(10)
  })

  it('holds one golden per case, at or above the floor', () => {
    const ids = CASES.map((testCase) => testCase.id)
    syncStoreEmbedManifest(ids, CASE_FLOOR)
    assertStoreEmbedManifest(ids, CASE_FLOOR)
  })

  it('refuses an empty case list', () => {
    expect(() => assertStoreEmbedManifest([], CASE_FLOOR)).toThrow()
  })
})
