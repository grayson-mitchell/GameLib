/**
 * The one real Humble capture (94-10, D-05, Pitfall 4), in two parts, redacted before it is written
 * and replayed offline.
 *
 * Synthetic fixtures cannot show what Cloudflare and Humble really return, nor which implicit
 * headers a client puts on the wire to the real host. Cloudflare answers every non-browser
 * Next-Action POST with its block page (debug `humble-library-cloudflare-403`), so the capture is
 * two parts:
 *   - `recorded/real/sync/`: the GETs, recorded by the forward-mode wire recorder from the
 *     operator's own session: `getSessionStatus`, the library page and the chunk scan up to the
 *     `filterUserLibrary` action id. The forward driver stops before the first server-action POST;
 *   - `recorded/real/har/`: the server-action POST pages and one order page, from one HAR the
 *     operator exports from their own browser and converts in their own terminal
 *     (`harImport.ts`, armed by `GAMELIB_HUMBLE_HAR_PATH`).
 * It is read-only by construction: the forward driver sends no POST at all (asserted on the wire),
 * it never imports the key-reveal function (a spy asserts the module's reveal export is never
 * called), and the converter drops a POST to an order page (`/home/library/content/<id>`) if the operator pressed a
 * reveal control.
 *
 * Modes, by the environment (the cookie and the HAR never reach a file, a log or a failure message):
 *   - forward (`GAMELIB_ORACLE_HUMBLE=forward` and `GAMELIB_HUMBLE_CAPTURE_COOKIE` set, in the
 *     operator's own terminal): drives the adapter against the recorder, which forwards to
 *     www.humblebundle.com, writes `recorded/real/sync/` and `recorded/real/WIRE_HEADERS.json`
 *     (the GET kinds, `transport: "http"`), and searches every written byte for the literal
 *     `GAMELIB_HUMBLE_REDACT_ACCOUNT` and `GAMELIB_HUMBLE_REDACT_EMAIL` values;
 *   - HAR (`GAMELIB_HUMBLE_HAR_PATH` set, alone): refuses a path inside the repository, converts the
 *     HAR into `recorded/real/har/`, normalises `sync/` (drops the Node POST, reduces the
 *     authenticated library page), rewrites `WIRE_HEADERS.json` (the POST kinds and the order page
 *     as the webview sends them, `transport: "webview"`), writes `CAPTURE.json` (`normalized: true`),
 *     runs the literal scan, and prints counts only;
 *   - otherwise, when `CAPTURE.json` says `normalized`: replays `sync/` offline through the TS
 *     adapter, checks `har/` by structure, and checks that `WIRE_HEADERS.json`'s webview entries are
 *     what `har/` derives;
 *   - otherwise: skips, and says why.
 * The capture driver and the HAR mode are held by self-tests against a local stand-in for Humble
 * and a synthetic HAR, so a driver fault is found without touching the real site.
 */
import { createServer, type Server } from 'http'
import { gzipSync } from 'zlib'
import type { AddressInfo } from 'net'
import {
  existsSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  rmSync,
  writeFileSync
} from 'fs'
import { dirname, join } from 'path'
import * as adapterModule from '../../adapter'
import { getLibraryOrders, getSessionStatus } from '../../adapter'
import { createHumbleActionIdCache } from '../../actionIdCache'
import {
  withHumbleOracleProfile,
  withWireRecorder
} from 'backend/testUtils/humbleOracle/harness'
import {
  humbleOracleMode,
  humbleRecordedCaseDir,
  overrideFixturesRoot,
  type RecordedRequest,
  type SyntheticResponse,
  type UpstreamObservation,
  type WireRecorder
} from 'backend/testUtils/humbleOracle/wireRecorder'
import {
  literalsFrom,
  scanForLiterals,
  type LiteralToScan
} from 'backend/testUtils/humbleOracle/literalScan'
import {
  assertHarOutsideRepo,
  convertHar,
  deriveWebviewWireHeaders,
  normalizeSyncCase,
  repoRoot,
  writeHarCase,
  type HarCounts,
  type HarDropped,
  type HarExchange
} from 'backend/testUtils/humbleOracle/harImport'
import { createFakeHomeProfile } from 'backend/testUtils/fakeHomeProfile'
import {
  CHUNK_PATHS,
  FAKE_COOKIE,
  LIBRARY_ACTION_ID,
  LIBRARY_PATH,
  compressAdapterGaps,
  discoveryResponses,
  libraryFlightPage,
  libraryPageResponses,
  type FlightItem
} from './flight'

const SLICE = 'real'
const CASE = 'sync'
const HAR_CASE = 'har'
/**
 * The library fetch stops here: before the first server-action POST. Cloudflare answers every
 * Node POST with its block page, so the POST pages come from the operator's HAR, not from this
 * driver.
 */
const CAPTURE_PAGES = 0

const SESSION_PATH = '/api/auth/session-status'

// ---------------------------------------------------------------------------------------------
// The driver: the capture and its replay run exactly this
// ---------------------------------------------------------------------------------------------

interface SyncOutcome {
  session: string
  library: string
}

/** A spy on the module's reveal export: every test asserts it was never called. */
const watchReveal = (): jest.SpyInstance =>
  jest.spyOn(adapterModule, 'revealKey')

const ABORTED = 'library fetch aborted'

/** Text with every occurrence of `secret` removed, for an error that may carry a request. */
const without = (text: string, secret: string): string =>
  secret.length > 0 ? text.split(secret).join('REDACTED') : text

/**
 * One sync: the session probe, then the library fetch cut after `pages` pages. The two adapter
 * calls the plan lists; nothing else. A thrown error is re-raised with the cookie scrubbed, because
 * an axios error serialises the request headers it was sent.
 */
async function driveSync(cookie: string, pages: number): Promise<SyncOutcome> {
  const actionIds = createHumbleActionIdCache()
  try {
    const session = await getSessionStatus(cookie)
    let asked = 0
    let library: string
    try {
      const result = await getLibraryOrders(cookie, actionIds, {
        signal: () => ++asked > pages
      })
      library =
        result.status === 'ok' ? `ok:${result.data.length}` : `${result.status}`
    } catch (error) {
      if (!(error instanceof Error) || error.message !== ABORTED) throw error
      library = `cut-after-${pages}-pages`
    }
    return { session, library }
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error)
    throw new Error(`humble sync failed: ${without(message, cookie)}`)
  }
}

/** Every recorded request must be a read: no POST to an order's own page (the reveal). */
function assertNoRevealOnTheWire(requests: readonly RecordedRequest[]): void {
  const reveals = requests.filter(
    (r) => r.method === 'POST' && /^\/home\/library\/[^?#]/.test(r.target)
  )
  expect(reveals).toEqual([])
}

/** The forward capture sends no POST at all: Cloudflare would answer it with its block page. */
const posts = (requests: readonly RecordedRequest[]): RecordedRequest[] =>
  requests.filter((r) => r.method === 'POST')

// ---------------------------------------------------------------------------------------------
// WIRE_HEADERS.json: the real request shape, derived from what was recorded
// ---------------------------------------------------------------------------------------------

/** The headers whose value is a fixed part of the request shape (a build-stable string). */
const FIXED_HEADERS = [
  'User-Agent',
  'Accept',
  'Content-Type',
  'Next-Router-State-Tree',
  'Origin',
  'Referer',
  'Accept-Encoding'
] as const

interface WireKind {
  /** How the request travels: an HTTP client (the GETs) or the hidden webview (the POSTs). */
  transport: 'http'
  method: string
  /** The target of the first request of this kind, redacted. */
  target: string
  /** Header names in wire order, as they arrived. */
  headerNames: string[]
  /** The fixed values, by header name; a header the request did not send is absent. */
  fixedHeaders: Record<string, string>
  nextActionPresent: boolean
  cookiePresent: boolean
  /** What the real host answered; `null` when the forward failed. */
  responseStatus: number | null
  /** The `Content-Encoding` the real host answered with; `identity` when it sent none. */
  responseCompression: string | null
}

function kindOf(request: RecordedRequest): string {
  const path = request.target.split('?')[0] ?? ''
  if (request.method === 'GET' && path === SESSION_PATH) return 'session-status'
  if (request.method === 'GET' && path === LIBRARY_PATH) return 'library-page'
  if (request.method === 'GET' && path.startsWith('/_next/static/')) {
    return 'chunk'
  }
  return `other-${request.method}-${path}`
}

function wireKind(
  request: RecordedRequest,
  observed: UpstreamObservation | null
): WireKind {
  const lookup = (name: string): string | undefined =>
    request.headers.find(([n]) => n.toLowerCase() === name.toLowerCase())?.[1]
  const fixedHeaders: Record<string, string> = {}
  for (const name of FIXED_HEADERS) {
    const value = lookup(name)
    if (value !== undefined) fixedHeaders[name] = value
  }
  return {
    transport: 'http',
    method: request.method,
    target: request.target,
    headerNames: request.headers.map(([name]) => name),
    fixedHeaders,
    nextActionPresent: lookup('Next-Action') !== undefined,
    cookiePresent: lookup('Cookie') !== undefined,
    responseStatus: observed?.status ?? null,
    responseCompression: observed
      ? (observed.contentEncoding ?? 'identity')
      : null
  }
}

/** The first request of each kind, keyed by kind, in the order the kinds first appeared. */
function deriveWireHeaders(
  requests: readonly RecordedRequest[],
  upstream: readonly (UpstreamObservation | null)[]
): Record<string, WireKind> {
  const out: Record<string, WireKind> = {}
  requests.forEach((request, index) => {
    const kind = kindOf(request)
    if (!(kind in out)) out[kind] = wireKind(request, upstream[index] ?? null)
  })
  return out
}

const wireHeadersFile = (): string =>
  join(dirname(humbleRecordedCaseDir(SLICE, CASE)), 'WIRE_HEADERS.json')

// ---------------------------------------------------------------------------------------------
// The capture and the replay
// ---------------------------------------------------------------------------------------------

/** `recorded/real/<case>/`, and the pinned shape beside it. Removed when a capture leaks. */
function discardCapture(): void {
  rmSync(humbleRecordedCaseDir(SLICE, CASE), { recursive: true, force: true })
  rmSync(wireHeadersFile(), { force: true })
}

// ---------------------------------------------------------------------------------------------
// The HAR mode: the operator's HAR, converted and redacted in their own terminal
// ---------------------------------------------------------------------------------------------

/** `recorded/real`: the capture's two parts, WIRE_HEADERS.json and CAPTURE.json. */
const realDir = (): string => dirname(humbleRecordedCaseDir(SLICE, CASE))
const harDir = (): string => humbleRecordedCaseDir(SLICE, HAR_CASE)
const captureFile = (): string => join(realDir(), 'CAPTURE.json')

/** The GET kinds the forward capture pinned; the POST kinds and the order page come from `har/`. */
const HTTP_KINDS = ['session-status', 'library-page', 'chunk'] as const

type WireFile = Record<string, Record<string, unknown>>

const readWireFile = (): WireFile =>
  JSON.parse(readFileSync(wireHeadersFile(), 'utf8')) as WireFile

/** The webview half removed again: a leak leaves the GET kinds only. */
function discardHar(): void {
  rmSync(harDir(), { recursive: true, force: true })
  rmSync(captureFile(), { force: true })
  if (existsSync(wireHeadersFile())) {
    const kept: WireFile = {}
    for (const [kind, entry] of Object.entries(readWireFile())) {
      if (entry.transport === 'http') kept[kind] = entry
    }
    writeFileSync(wireHeadersFile(), `${JSON.stringify(kept, null, 2)}\n`)
  }
}

interface HarImportResult {
  counts: HarCounts
  dropped: HarDropped
  sync: { droppedPosts: number; reducedDocuments: number }
}

/**
 * The HAR mode. The path is refused before it is read when it is inside the repository; the
 * conversion fails, writing nothing, when the HAR lacks two library POST pages or an order page;
 * and after everything is written the literal scan runs over all of `recorded/real`: a finding
 * deletes `har/` and `CAPTURE.json` and fails with the file and the label, never the value.
 * `scanLiterals` is what the scan looks for, `literals` what the converter replaces (the same
 * values at capture time; a self-test separates them to prove the scan's deletion).
 */
function importHarCapture(options: {
  harPath: string
  literals: readonly LiteralToScan[]
  scanLiterals?: readonly LiteralToScan[]
}): HarImportResult {
  assertHarOutsideRepo(options.harPath)
  const syncDir = humbleRecordedCaseDir(SLICE, CASE)
  if (
    !existsSync(join(syncDir, 'exchanges.json')) ||
    !existsSync(wireHeadersFile())
  ) {
    throw new Error(
      'the forward capture (recorded/real/sync and WIRE_HEADERS.json) is missing: there is nothing to extend'
    )
  }
  let har: unknown
  try {
    har = JSON.parse(readFileSync(options.harPath, 'utf8'))
  } catch {
    // The parser's own message quotes the start of the file: say only that it failed.
    throw new Error('the HAR file could not be read as JSON')
  }
  const conversion = convertHar(har, { literals: options.literals })
  const { libraryPosts, orderPages } = conversion.counts
  if (libraryPosts < 2 || orderPages < 1) {
    throw new Error(
      `the HAR holds ${libraryPosts} library POST page(s) and ${orderPages} order page(s); at least 2 and 1 are needed (step to library pages 2 to 4, then reload one order's page); nothing was written`
    )
  }
  assertNoRevealOnTheWire(conversion.exchanges.map((e) => e.request))

  writeHarCase(harDir(), conversion)
  const sync = normalizeSyncCase(syncDir)
  const landed = readWireFile()
  const wire: WireFile = {}
  for (const kind of HTTP_KINDS) {
    const entry = landed[kind]
    if (entry === undefined) continue
    const { transport: _previous, ...rest } = entry
    wire[kind] = { transport: 'http', ...rest }
  }
  Object.assign(wire, deriveWebviewWireHeaders(conversion.exchanges))
  writeFileSync(wireHeadersFile(), `${JSON.stringify(wire, null, 2)}\n`)
  writeFileSync(
    captureFile(),
    `${JSON.stringify(
      {
        normalized: true,
        sources: {
          sync: 'the forward capture of the GETs (session-status, the library page, the chunk scan)',
          har: "one HAR export from the operator's own browser (the filterUserLibrary POST pages and one order page)"
        },
        counts: {
          sync: { exchanges: wireExchangeCount(syncDir), ...sync },
          har: { exchanges: conversion.exchanges.length, ...conversion.counts },
          dropped: conversion.dropped
        }
      },
      null,
      2
    )}\n`
  )

  const { findings } = scanForLiterals(
    realDir(),
    options.scanLiterals ?? options.literals
  )
  if (findings.length > 0) {
    discardHar()
    throw new Error(
      `the converted capture carried the operator's own identity and har/ was deleted: ${findings.join(', ')}`
    )
  }
  return { counts: conversion.counts, dropped: conversion.dropped, sync }
}

/** How many exchanges a case's `exchanges.json` lists. */
function wireExchangeCount(dir: string): number {
  return (
    JSON.parse(readFileSync(join(dir, 'exchanges.json'), 'utf8')) as unknown[]
  ).length
}

interface CaptureResult {
  outcome: SyncOutcome
  exchanges: number
}

/**
 * Forward mode: the recorder proxies to `upstream` (the real host unless a self-test names a
 * stand-in), writes the recording, then the pinned request shape and the literal scan. A leak
 * deletes everything written and fails with the file and the label, never the value.
 */
async function capture(
  cookie: string,
  upstream: ((target: string) => string) | undefined,
  literals: ReturnType<typeof literalsFrom>
): Promise<CaptureResult> {
  let outcome: SyncOutcome | undefined
  let requests: readonly RecordedRequest[] = []
  let observed: readonly (UpstreamObservation | null)[] = []
  const reveal = watchReveal()
  try {
    await withHumbleOracleProfile(async () => {
      await withWireRecorder(
        { slice: SLICE, caseId: CASE, mode: 'forward', upstream },
        async (recorder: WireRecorder) => {
          try {
            outcome = await driveSync(cookie, CAPTURE_PAGES)
          } finally {
            requests = [...recorder.requests]
            observed = [...recorder.upstream]
          }
        }
      )
    })
  } catch (error) {
    discardCapture()
    throw error
  } finally {
    expect(reveal).not.toHaveBeenCalled()
    reveal.mockRestore()
  }
  if (posts(requests).length > 0) {
    discardCapture()
    throw new Error(
      `the forward driver sent ${posts(requests).length} POST request(s); it must send none, so nothing was kept`
    )
  }
  if (outcome === undefined || outcome.session !== 'authenticated') {
    discardCapture()
    throw new Error(
      `the cookie is not an authenticated Humble session (session-status said ${outcome?.session ?? 'nothing'}); nothing was kept`
    )
  }
  mkdirSync(dirname(wireHeadersFile()), { recursive: true })
  writeFileSync(
    wireHeadersFile(),
    `${JSON.stringify(deriveWireHeaders(requests, observed), null, 2)}\n`
  )
  const { findings } = scanForLiterals(dirname(wireHeadersFile()), literals)
  if (findings.length > 0) {
    discardCapture()
    throw new Error(
      `the capture carried the operator's own identity and was deleted: ${findings.join(', ')}`
    )
  }
  return { outcome, exchanges: requests.length }
}

/** The cookie string a recorded request carried, as the adapter takes it (already redacted). */
function recordedCookie(): string {
  const exchanges = JSON.parse(
    readFileSync(
      join(humbleRecordedCaseDir(SLICE, CASE), 'exchanges.json'),
      'utf8'
    )
  ) as { request: RecordedRequest }[]
  const header = exchanges[0]?.request.headers.find(
    ([name]) => name.toLowerCase() === 'cookie'
  )?.[1]
  if (header === undefined) throw new Error('the recording holds no Cookie')
  // The adapter prefixes a bare value with `_simpleauth_sess=`; give it the bare value back.
  return header.startsWith('_simpleauth_sess=')
    ? header.slice('_simpleauth_sess='.length)
    : header
}

/** Replay mode: every request must find its recording, and every recording must be used. */
async function replay(
  options: {
    upstream?: (target: string) => string
    compressGaps?: boolean
  } = {}
): Promise<SyncOutcome> {
  const restoreGaps =
    options.compressGaps === false ? () => undefined : compressAdapterGaps()
  const reveal = watchReveal()
  try {
    let outcome: SyncOutcome | undefined
    await withHumbleOracleProfile(async () => {
      await withWireRecorder(
        {
          slice: SLICE,
          caseId: CASE,
          mode: 'replay',
          upstream: options.upstream
        },
        async (recorder) => {
          outcome = await driveSync(recordedCookie(), CAPTURE_PAGES)
          assertNoRevealOnTheWire(recorder.requests)
        }
      )
    })
    expect(reveal).not.toHaveBeenCalled()
    return outcome as SyncOutcome
  } finally {
    reveal.mockRestore()
    restoreGaps()
  }
}

// ---------------------------------------------------------------------------------------------
// The converted capture: what the replay branch checks
// ---------------------------------------------------------------------------------------------

/** True when `CAPTURE.json` says the capture was converted and normalised. */
function isNormalized(): boolean {
  try {
    return (
      (
        JSON.parse(readFileSync(captureFile(), 'utf8')) as {
          normalized?: unknown
        }
      ).normalized === true
    )
  } catch {
    return false
  }
}

const readHarExchanges = (): HarExchange[] =>
  JSON.parse(
    readFileSync(join(harDir(), 'exchanges.json'), 'utf8')
  ) as HarExchange[]

/** The flight rows of a body: every `<hex>:{json}` line that parses. */
function flightRows(text: string): Record<string, unknown>[] {
  const rows: Record<string, unknown>[] = []
  for (const line of text.split('\n')) {
    const match = /^[0-9a-f]+:(\{[\s\S]*\})$/.exec(line)
    if (!match?.[1]) continue
    try {
      rows.push(JSON.parse(match[1]) as Record<string, unknown>)
    } catch {
      /* not a JSON row */
    }
  }
  return rows
}

/**
 * `har/` by structure: only the three kinds, at least two library POST pages and one order page,
 * part `0` last in every POST, no POST to an order's own page, and a flight answer with a results
 * row whose `success` is not false for every POST.
 */
function assertHarStructure(): void {
  const exchanges = readHarExchanges()
  const kinds = exchanges.map((e) => {
    const path = e.request.target.split('?')[0] ?? ''
    if (e.request.method === 'POST' && path === LIBRARY_PATH) return 'post'
    if (e.request.method === 'GET' && /^\/home\/library\/[^/]+$/.test(path)) {
      return 'order'
    }
    if (
      e.request.method === 'GET' &&
      path.startsWith('/_next/static/') &&
      path.endsWith('.js')
    ) {
      return 'chunk'
    }
    return `other ${e.request.method}`
  })
  expect(kinds.filter((k) => k.startsWith('other'))).toEqual([])
  expect(kinds.filter((k) => k === 'post').length).toBeGreaterThanOrEqual(2)
  expect(kinds.filter((k) => k === 'order').length).toBeGreaterThanOrEqual(1)
  assertNoRevealOnTheWire(exchanges.map((e) => e.request))
  exchanges.forEach((e, index) => {
    if (kinds[index] !== 'post') return
    expect(e.request.multipart?.slice(-1).map((part) => part.name)).toEqual([
      '0'
    ])
    const text = e.response.bodyFile
      ? readFileSync(join(harDir(), e.response.bodyFile), 'utf8')
      : ''
    const withResults = flightRows(text).filter((row) =>
      Array.isArray(row.results)
    )
    expect(withResults.length).toBeGreaterThanOrEqual(1)
    expect(withResults.every((row) => row.success !== false)).toBe(true)
  })
}

/** WIRE_HEADERS.json: the GET kinds as `http`, the webview kinds as `har/` derives them. */
function assertWireHeaders(): void {
  const wire = readWireFile()
  const derived = deriveWebviewWireHeaders(readHarExchanges())
  const webview = Object.entries(wire)
    .filter(([, entry]) => entry.transport === 'webview')
    .map(([kind]) => kind)
  expect(webview).toEqual(Object.keys(derived))
  for (const [kind, entry] of Object.entries(derived)) {
    expect(wire[kind]).toEqual(entry)
  }
  for (const kind of HTTP_KINDS) {
    expect(wire[kind]?.transport).toBe('http')
  }
  expect(wire['library-action']?.responseStatus).toBe(200)
}

// ---------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------

const cookie = process.env.GAMELIB_HUMBLE_CAPTURE_COOKIE ?? ''
const armed = humbleOracleMode() === 'forward' && cookie.length > 0
const harPath = process.env.GAMELIB_HUMBLE_HAR_PATH ?? ''
const harArmed = harPath.length > 0
const recorded = existsSync(
  join(humbleRecordedCaseDir(SLICE, CASE), 'exchanges.json')
)

// The replay branch needs a converted capture. A run that converts in the same command (HAR mode)
// converts first: the tests of one file run in order.
let skipReason: string | null = null
if (!harArmed && !isNormalized()) {
  skipReason = recorded
    ? 'recorded/real/sync is present but CAPTURE.json does not say normalized: run the HAR conversion (Task 3 of 94-10: GAMELIB_HUMBLE_HAR_PATH)'
    : humbleOracleMode() === 'forward'
      ? 'forward mode is set but GAMELIB_HUMBLE_CAPTURE_COOKIE is not: nothing is sent to Humble'
      : 'recorded/real is not committed yet and neither forward mode (GAMELIB_ORACLE_HUMBLE=forward with the capture cookie) nor the HAR mode (GAMELIB_HUMBLE_HAR_PATH) is armed'
  console.info(`realCapture.oracle: skipped, ${skipReason}`)
}

describe('the real Humble capture (94-10, D-05)', () => {
  if (armed) {
    it('records the GETs of one real sync from the operator account, redacted before they are written', async () => {
      const literals = literalsFrom(
        process.env.GAMELIB_HUMBLE_REDACT_ACCOUNT,
        process.env.GAMELIB_HUMBLE_REDACT_EMAIL
      )
      const { outcome, exchanges } = await capture(cookie, undefined, literals)
      console.info(
        `realCapture.oracle: captured ${exchanges} exchanges (session ${outcome.session}, library ${outcome.library}); literal scan over ${literals.length} value(s) found nothing`
      )
      expect(exchanges).toBeGreaterThanOrEqual(4)
    }, 120_000)
  }

  if (harArmed) {
    it("converts the operator's HAR into recorded/real/har, redacted and pseudonymised", () => {
      const literals = literalsFrom(
        process.env.GAMELIB_HUMBLE_REDACT_ACCOUNT,
        process.env.GAMELIB_HUMBLE_REDACT_EMAIL
      )
      const { counts, dropped, sync } = importHarCapture({
        harPath,
        literals
      })
      // Counts only: the operator reports these back.
      console.info(
        `realCapture.oracle: converted: ${counts.libraryPosts} POST pages, ${counts.orderPages} order pages, ${counts.chunks} chunks, ${dropped.otherHost + dropped.otherKind} dropped entries (${dropped.pseudoHeaders} pseudo-headers); sync/ lost ${sync.droppedPosts} POST and ${sync.reducedDocuments} document body reduced; literal scan over ${literals.length} value(s) found nothing. Now delete the HAR and unset the three variables.`
      )
      expect(counts.libraryPosts).toBeGreaterThanOrEqual(2)
    })
  }

  const replayIt = skipReason === null ? it : it.skip
  const skipped = (name: string): string =>
    skipReason === null ? name : `${name} (skipped: ${skipReason})`

  replayIt(
    skipped('replays the recorded real GETs offline, request for request'),
    async () => {
      const outcome = await replay()
      expect(outcome.session).toBe('authenticated')
      expect(outcome.library).toBe(`cut-after-${CAPTURE_PAGES}-pages`)
      expect(readWireFile()['library-action']?.transport).toBe('webview')
    },
    30_000
  )

  replayIt(skipped('holds har/ to its structure and sync/ to its GETs'), () => {
    assertHarStructure()
    const sync = JSON.parse(
      readFileSync(
        join(humbleRecordedCaseDir(SLICE, CASE), 'exchanges.json'),
        'utf8'
      )
    ) as HarExchange[]
    expect(sync.filter((e) => e.request.method !== 'GET')).toEqual([])
  })

  replayIt(
    skipped("pins WIRE_HEADERS.json's webview entries to what har/ derives"),
    () => {
      assertWireHeaders()
    }
  )

  describe('the capture driver, against a local stand-in for Humble', () => {
    const items: FlightItem[] = Array.from({ length: 12 }, (_, i) => ({
      id: `fake-gamekey-${String(i + 1).padStart(4, '0')}`,
      title: `Fake Bundle ${i + 1}`,
      keys: [{ id: `fake_game_${i + 1}_steam`, title: `Fake Game ${i + 1}` }]
    }))
    const baseAnswers: SyntheticResponse[] = [
      {
        method: 'GET',
        target: SESSION_PATH,
        status: 200,
        headers: [['content-type', 'application/json']],
        body: JSON.stringify({ status: 'authenticated' })
      },
      ...discoveryResponses({
        pagePath: LIBRARY_PATH,
        actionId: LIBRARY_ACTION_ID,
        actionName: 'filterUserLibrary'
      }),
      ...libraryPageResponses(items, { requestIds: true })
    ]
    let answers: SyntheticResponse[] = baseAnswers
    const hits: string[] = []
    let server: Server
    let origin = ''
    let restoreRoot: () => void = () => undefined
    let profile: ReturnType<typeof createFakeHomeProfile>
    let restoreGaps: () => void = () => undefined

    beforeAll(async () => {
      server = createServer((req, res) => {
        hits.push(`${req.method} ${req.url}`)
        const answer = answers.find(
          (a) =>
            (a.method === undefined || a.method === req.method) &&
            a.target === req.url
        )
        // Drain the body before answering, as a real host does.
        req.on('data', () => undefined)
        req.on('end', () => {
          if (!answer) {
            res.statusCode = 404
            res.end()
            return
          }
          res.statusCode = answer.status
          for (const [name, value] of answer.headers ?? []) {
            res.setHeader(name, value)
          }
          const body = Buffer.from(String(answer.body ?? ''), 'utf8')
          if (req.url === SESSION_PATH) {
            res.setHeader('content-encoding', 'gzip')
            res.end(gzipSync(body))
            return
          }
          res.end(body)
        })
      })
      await new Promise<void>((resolve) =>
        server.listen(0, '127.0.0.1', resolve)
      )
      origin = `http://127.0.0.1:${(server.address() as AddressInfo).port}`
    })
    afterAll(async () => {
      await new Promise<void>((resolve) => {
        server.close(() => resolve())
        server.closeAllConnections()
      })
    })
    beforeEach(() => {
      profile = createFakeHomeProfile({ prefix: 'gamelib-real-capture-' })
      restoreRoot = overrideFixturesRoot(join(profile.root, 'fixtures'))
      restoreGaps = compressAdapterGaps()
      hits.length = 0
      answers = baseAnswers
    })
    afterEach(() => {
      restoreGaps()
      restoreRoot()
      profile.dispose()
    })

    it('captures the GETs only, writes the pinned shape, and replays it offline', async () => {
      const { outcome, exchanges } = await capture(
        FAKE_COOKIE,
        () => origin,
        []
      )
      expect(outcome).toEqual({
        session: 'authenticated',
        library: 'cut-after-0-pages'
      })
      // session-status, the library page, the two chunks scanned up to the holder: no POST.
      expect(exchanges).toBe(4)
      expect(hits.filter((h) => h.startsWith('POST'))).toEqual([])
      expect(hits.some((h) => /\/home\/library\/./.test(h))).toBe(false)

      const wire = JSON.parse(
        readFileSync(wireHeadersFile(), 'utf8')
      ) as Record<string, WireKind>
      expect(Object.keys(wire)).toEqual([
        'session-status',
        'library-page',
        'chunk'
      ])
      expect(wire['session-status']).toMatchObject({
        transport: 'http',
        method: 'GET',
        responseStatus: 200,
        responseCompression: 'gzip',
        cookiePresent: true,
        nextActionPresent: false
      })
      expect(wire['session-status']?.fixedHeaders.Accept).toBe(
        'application/json'
      )
      expect(wire['library-page']?.transport).toBe('http')
      expect(wire.chunk?.transport).toBe('http')

      // The recording replays offline, request for request, from the same driver.
      const again = await replay({
        upstream: () => origin,
        compressGaps: false
      })
      expect(again.library).toBe('cut-after-0-pages')
    })

    it('keeps nothing when the cookie is not an authenticated session', async () => {
      const anonymous = createServer((req, res) => {
        req.resume()
        res.setHeader('content-type', 'application/json')
        res.end(JSON.stringify({ status: 'anonymous' }))
      })
      await new Promise<void>((resolve) =>
        anonymous.listen(0, '127.0.0.1', resolve)
      )
      try {
        const base = `http://127.0.0.1:${(anonymous.address() as AddressInfo).port}`
        await expect(capture(FAKE_COOKIE, () => base, [])).rejects.toThrow(
          /not an authenticated Humble session/
        )
        expect(existsSync(humbleRecordedCaseDir(SLICE, CASE))).toBe(false)
        expect(existsSync(wireHeadersFile())).toBe(false)
      } finally {
        await new Promise<void>((resolve) => {
          anonymous.close(() => resolve())
          anonymous.closeAllConnections()
        })
      }
    })

    it('deletes the capture when a literal identity value is found in it', async () => {
      // The stand-in's titles carry the planted literal, as a greeting on a real page might.
      const planted = [
        ...answers.slice(0, 1),
        ...discoveryResponses({
          pagePath: LIBRARY_PATH,
          actionId: LIBRARY_ACTION_ID,
          actionName: 'filterUserLibrary'
        }).map((a) =>
          a.target === LIBRARY_PATH
            ? {
                ...a,
                body: `${String(a.body)}<p>Welcome back, Planted Person</p>`
              }
            : a
        ),
        ...libraryPageResponses(items, { requestIds: true })
      ]
      answers = planted
      await expect(
        capture(FAKE_COOKIE, () => origin, [
          { label: 'account', value: 'Planted Person', match: 'token' }
        ])
      ).rejects.toThrow(/was deleted: .*: account/)
      expect(existsSync(humbleRecordedCaseDir(SLICE, CASE))).toBe(false)
      expect(existsSync(wireHeadersFile())).toBe(false)
    })

    it('a failing forward leaves no partial recording behind', async () => {
      await expect(
        capture(FAKE_COOKIE, () => 'http://127.0.0.1:1', [])
      ).rejects.toThrow()
      expect(existsSync(humbleRecordedCaseDir(SLICE, CASE))).toBe(false)
    })

    it('the cookie is scrubbed from a failure message', async () => {
      const secret = 'ory_session_zzz=ThisIsTheSecretValue'
      let message = ''
      await capture(secret, () => 'http://127.0.0.1:1', []).catch(
        (error: unknown) => {
          message = error instanceof Error ? error.message : String(error)
        }
      )
      expect(message.length).toBeGreaterThan(0)
      expect(message).not.toContain('ThisIsTheSecretValue')
    })
  })

  describe('the HAR import, against a synthetic HAR', () => {
    const ACCOUNT = 'Planted Person'
    const EMAIL = 'planted.person@mail.test'
    const REAL_GAMEKEYS = ['AbCdEfGhIjKlMnOp1', 'QrStUvWxYzAbCdEf2']
    const REAL_KEY_IDS = ['portalrealkeyid01', 'secondrealkeyid02']
    const REAL_KEY_VALUE = 'AAAAA-BBBBB-CCCCC'
    const COOKIE_VALUE = 'SECRETCOOKIEVALUE123'
    const HOST = 'https://www.humblebundle.com'
    const BOUNDARY = '----WebKitFormBoundaryPlanted01'
    const literals = literalsFrom(ACCOUNT, EMAIL)

    let profile: ReturnType<typeof createFakeHomeProfile>
    let restoreRoot: () => void = () => undefined
    let harFile = ''

    const items: FlightItem[] = REAL_GAMEKEYS.map((id, i) => ({
      id,
      title: `Fake Bundle ${i + 1} for ${ACCOUNT}`,
      keys: [
        {
          id: REAL_KEY_IDS[i] ?? 'x',
          title: `Fake Game ${i + 1}`,
          keyFormatted: REAL_KEY_VALUE
        }
      ]
    }))

    const multipartBody = (page: number, root: string): string =>
      [
        ['_1_requestId', String(page)],
        ['_1_query', ''],
        ['_1_page', String(page)],
        ['0', root]
      ]
        .map(
          ([name, value]) =>
            `--${BOUNDARY}\r\nContent-Disposition: form-data; name="${name}"\r\n\r\n${value}\r\n`
        )
        .join('')
        .concat(`--${BOUNDARY}--\r\n`)

    const post = (
      page: number,
      root: string,
      options: { omitResponse?: boolean } = {}
    ): unknown => ({
      request: {
        method: 'POST',
        url: `${HOST}${LIBRARY_PATH}${page > 1 ? `?page=${page}` : ''}`,
        headers: [
          { name: ':authority', value: 'www.humblebundle.com' },
          { name: 'accept', value: 'text/x-component' },
          { name: 'next-action', value: LIBRARY_ACTION_ID },
          { name: 'cookie', value: `_simpleauth_sess=${COOKIE_VALUE}` },
          {
            name: 'content-type',
            value: `multipart/form-data; boundary=${BOUNDARY}`
          }
        ],
        cookies: [{ name: '_simpleauth_sess', value: COOKIE_VALUE }],
        postData: {
          mimeType: `multipart/form-data; boundary=${BOUNDARY}`,
          text: multipartBody(page, root)
        }
      },
      response: {
        status: 200,
        headers: [{ name: 'content-type', value: 'text/x-component' }],
        content: {
          mimeType: 'text/x-component',
          ...(options.omitResponse
            ? {}
            : {
                text: libraryFlightPage({
                  page,
                  totalPages: 2,
                  totalDocs: 2,
                  items,
                  requestId: String(page)
                })
              })
        }
      }
    })

    const orderPage = (): unknown => ({
      request: {
        method: 'GET',
        url: `${HOST}${LIBRARY_PATH}/${REAL_GAMEKEYS[0]}`,
        headers: [
          {
            name: 'referer',
            value: `${HOST}${LIBRARY_PATH}/${REAL_GAMEKEYS[1]}`
          }
        ]
      },
      response: {
        status: 200,
        headers: [{ name: 'content-type', value: 'text/html' }],
        content: {
          mimeType: 'text/html',
          text: `<html>Welcome ${ACCOUNT}<script src="${CHUNK_PATHS[0]}"></script></html>`
        }
      }
    })

    const chunk = (): unknown => ({
      request: { method: 'GET', url: `${HOST}${CHUNK_PATHS[1]}`, headers: [] },
      response: {
        status: 200,
        headers: [{ name: 'content-type', value: 'application/javascript' }],
        content: { mimeType: 'application/javascript', text: 'nothing' }
      }
    })

    const revealByMistake = (): unknown => ({
      request: {
        method: 'POST',
        url: `${HOST}${LIBRARY_PATH}/${REAL_GAMEKEYS[0]}`,
        headers: [{ name: 'next-action', value: 'b'.repeat(42) }],
        postData: { mimeType: 'text/plain', text: `["${REAL_KEY_IDS[0]}"]` }
      },
      response: {
        status: 200,
        headers: [],
        content: {
          mimeType: 'text/x-component',
          text: `1:{"k":"${REAL_KEY_VALUE}"}`
        }
      }
    })

    /** The state the landed forward capture leaves: the GETs and the Node POST's 403. */
    function seedForwardCapture(): void {
      const dir = humbleRecordedCaseDir(SLICE, CASE)
      mkdirSync(dir, { recursive: true })
      const exchange = (
        id: number,
        method: string,
        target: string,
        status: number,
        contentType: string,
        bodyFile: string
      ): unknown => ({
        id,
        request: {
          method,
          target,
          headers: [['Host', 'www.humblebundle.com']]
        },
        response: {
          status,
          headers: [['content-type', contentType]],
          bodyFile
        }
      })
      writeFileSync(
        join(dir, 'exchanges.json'),
        JSON.stringify([
          exchange(
            1,
            'GET',
            SESSION_PATH,
            200,
            'application/json',
            'body-1.json'
          ),
          exchange(2, 'GET', LIBRARY_PATH, 200, 'text/html', 'body-2.html'),
          exchange(
            3,
            'GET',
            CHUNK_PATHS[0],
            200,
            'application/javascript',
            'body-3.js'
          ),
          exchange(4, 'POST', LIBRARY_PATH, 403, 'text/html', 'body-4.html')
        ])
      )
      writeFileSync(join(dir, 'body-1.json'), '{"status":"authenticated"}')
      writeFileSync(
        join(dir, 'body-2.html'),
        `<html>${CHUNK_PATHS.map((c) => `<script src="${c}"></script>`).join('')}<p>${ACCOUNT}</p></html>`
      )
      writeFileSync(join(dir, 'body-3.js'), 'nothing')
      writeFileSync(join(dir, 'body-4.html'), 'a block page')
      const kind = (
        method: string,
        status: number
      ): Record<string, unknown> => ({
        method,
        target: '/x',
        headerNames: ['Accept'],
        fixedHeaders: {},
        nextActionPresent: false,
        cookiePresent: true,
        responseStatus: status,
        responseCompression: 'identity'
      })
      writeFileSync(
        wireHeadersFile(),
        JSON.stringify({
          'session-status': kind('GET', 200),
          'library-page': kind('GET', 200),
          chunk: kind('GET', 200),
          'library-action': kind('POST', 403)
        })
      )
    }

    function writeHar(entries: unknown[]): void {
      writeFileSync(harFile, JSON.stringify({ log: { entries } }))
    }

    const everyByte = (): string => {
      const walk = (dir: string): string[] =>
        readdirSync(dir, { withFileTypes: true }).flatMap((e) =>
          e.isDirectory()
            ? walk(join(dir, e.name))
            : [readFileSync(join(dir, e.name), 'utf8')]
        )
      return walk(realDir()).join('\n')
    }

    const page1Root = JSON.stringify([{ requestId: '0', results: [] }, '$K1'])
    const page2Root = JSON.stringify([
      JSON.parse(
        libraryFlightPage({
          page: 1,
          totalPages: 2,
          items,
          requestId: '1'
        })
          .split('\n')[1]
          ?.slice(2) ?? '{}'
      ),
      '$K1'
    ])

    beforeEach(() => {
      profile = createFakeHomeProfile({ prefix: 'gamelib-real-har-' })
      restoreRoot = overrideFixturesRoot(join(profile.root, 'fixtures'))
      harFile = join(profile.root, 'humble-library.har')
      seedForwardCapture()
    })
    afterEach(() => {
      restoreRoot()
      profile.dispose()
    })

    it('converts the HAR into har/, normalises sync/, re-pins WIRE_HEADERS.json, and writes CAPTURE.json', () => {
      writeHar([
        post(1, page1Root),
        post(2, page2Root),
        orderPage(),
        chunk(),
        revealByMistake()
      ])
      const result = importHarCapture({ harPath: harFile, literals })
      expect(result.counts).toEqual({
        libraryPosts: 2,
        orderPages: 1,
        chunks: 1
      })
      // The reveal POST was dropped (it is no kind), and so was the pseudo-header of the first POST.
      expect(result.dropped).toEqual({
        otherHost: 0,
        otherKind: 1,
        pseudoHeaders: 2
      })
      expect(result.sync).toEqual({ droppedPosts: 1, reducedDocuments: 1 })

      const capture = JSON.parse(readFileSync(captureFile(), 'utf8')) as {
        normalized: boolean
        counts: { har: { libraryPosts: number }; sync: { exchanges: number } }
      }
      expect(capture.normalized).toBe(true)
      expect(capture.counts.har.libraryPosts).toBe(2)
      expect(isNormalized()).toBe(true)

      // sync/ lost its POST, har/ holds two POST pages and the order page and the chunk.
      const sync = JSON.parse(
        readFileSync(
          join(humbleRecordedCaseDir(SLICE, CASE), 'exchanges.json'),
          'utf8'
        )
      ) as HarExchange[]
      expect(sync.map((e) => e.request.method)).toEqual(['GET', 'GET', 'GET'])
      expect(
        existsSync(join(humbleRecordedCaseDir(SLICE, CASE), 'body-4.html'))
      ).toBe(false)
      expect(readHarExchanges().map((e) => e.request.target)).toEqual([
        LIBRARY_PATH,
        `${LIBRARY_PATH}?page=2`,
        `${LIBRARY_PATH}/REDACTED`,
        CHUNK_PATHS[1]
      ])

      // The replay branch's own checks pass on it.
      assertHarStructure()
      assertWireHeaders()
      const wire = readWireFile()
      expect(Object.keys(wire)).toEqual([
        'session-status',
        'library-page',
        'chunk',
        'library-action',
        'library-action-next-page',
        'redeem-page'
      ])
      expect(wire['library-action']).toMatchObject({
        transport: 'webview',
        responseStatus: 200,
        multipartFields: ['_1_requestId', '_1_query', '_1_page', '0'],
        callerHeaders: {
          accept: 'text/x-component',
          'next-action': LIBRARY_ACTION_ID
        }
      })

      // No planted value is in a byte of recorded/real, and the literal scan agrees.
      const bytes = everyByte()
      for (const planted of [
        ACCOUNT,
        EMAIL,
        COOKIE_VALUE,
        REAL_KEY_VALUE,
        ...REAL_GAMEKEYS,
        ...REAL_KEY_IDS
      ]) {
        expect(bytes).not.toContain(planted)
      }
      expect(scanForLiterals(realDir(), literals).findings).toEqual([])
      expect(bytes).toContain('fake-gamekey-0001')
    })

    it('is idempotent on sync/ and replaces an earlier har/ when run again', () => {
      writeHar([post(1, page1Root), post(2, page2Root), orderPage()])
      importHarCapture({ harPath: harFile, literals })
      const second = importHarCapture({ harPath: harFile, literals })
      expect(second.sync).toEqual({ droppedPosts: 0, reducedDocuments: 0 })
      assertHarStructure()
      assertWireHeaders()
    })

    it('refuses a HAR path inside the repository before reading it, and writes nothing', () => {
      expect(() =>
        importHarCapture({
          harPath: join(repoRoot, 'package.json'),
          literals
        })
      ).toThrow(/inside the repository/)
      expect(existsSync(harDir())).toBe(false)
      expect(existsSync(captureFile())).toBe(false)
    })

    it('a HAR with fewer than two library POST pages or no order page writes nothing', () => {
      writeHar([post(1, page1Root), orderPage()])
      expect(() => importHarCapture({ harPath: harFile, literals })).toThrow(
        /1 library POST page\(s\) and 1 order page\(s\); at least 2 and 1/
      )
      writeHar([post(1, page1Root), post(2, page2Root)])
      expect(() => importHarCapture({ harPath: harFile, literals })).toThrow(
        /2 library POST page\(s\) and 0 order page\(s\)/
      )
      expect(existsSync(harDir())).toBe(false)
      expect(existsSync(captureFile())).toBe(false)
      expect(readWireFile()['library-action']?.responseStatus).toBe(403)
    })

    it('a HAR POST with no response body fails the conversion with counts only', () => {
      writeHar([
        post(1, page1Root),
        post(2, page2Root, { omitResponse: true }),
        orderPage()
      ])
      expect(() => importHarCapture({ harPath: harFile, literals })).toThrow(
        /0 library POST entries carry no request body and 1 no response body/
      )
      expect(existsSync(harDir())).toBe(false)
    })

    it('a HAR that is not JSON fails without quoting any of it', () => {
      writeFileSync(harFile, `not json ${ACCOUNT}`)
      let message = ''
      try {
        importHarCapture({ harPath: harFile, literals })
      } catch (error) {
        message = error instanceof Error ? error.message : String(error)
      }
      expect(message).toMatch(/could not be read as JSON/)
      expect(message).not.toContain(ACCOUNT)
    })

    it('a literal the scan finds after conversion deletes har/ and CAPTURE.json and names the file and the label', () => {
      writeHar([post(1, page1Root), post(2, page2Root), orderPage()])
      // The converter does not know this value; the scan does (a title that stays by design).
      const scanOnly: LiteralToScan[] = [
        { label: 'account', value: 'Fake Bundle', match: 'token' }
      ]
      let message = ''
      try {
        importHarCapture({ harPath: harFile, literals, scanLiterals: scanOnly })
      } catch (error) {
        message = error instanceof Error ? error.message : String(error)
      }
      expect(message).toMatch(/was deleted: .*har\/.*: account/)
      expect(message).not.toContain('Fake Bundle')
      expect(existsSync(harDir())).toBe(false)
      expect(existsSync(captureFile())).toBe(false)
      expect(
        Object.values(readWireFile()).every((e) => e.transport === 'http')
      ).toBe(true)
    })
  })

  describe('deriveWireHeaders', () => {
    const request = (
      method: string,
      target: string,
      headers: [string, string][],
      multipart?: { name: string }[]
    ): RecordedRequest => ({ method, target, headers, multipart })

    it('keeps the first request of each kind, header names in wire order', () => {
      const wire = deriveWireHeaders(
        [
          request('GET', SESSION_PATH, [
            ['Accept', 'application/json'],
            ['Cookie', 'a=REDACTED'],
            ['User-Agent', 'axios/9']
          ]),
          request('GET', CHUNK_PATHS[0], [['User-Agent', 'ua']]),
          request('GET', CHUNK_PATHS[1], [['User-Agent', 'second']]),
          request('GET', '/something/else', [])
        ],
        [{ status: 200, contentEncoding: null }, null, null, null]
      )
      expect(Object.keys(wire)).toEqual([
        'session-status',
        'chunk',
        'other-GET-/something/else'
      ])
      expect(wire['session-status']?.headerNames).toEqual([
        'Accept',
        'Cookie',
        'User-Agent'
      ])
      expect(wire['session-status']?.responseCompression).toBe('identity')
      expect(wire.chunk?.fixedHeaders).toEqual({ 'User-Agent': 'ua' })
      expect(wire.chunk?.responseCompression).toBeNull()
    })
  })
})
