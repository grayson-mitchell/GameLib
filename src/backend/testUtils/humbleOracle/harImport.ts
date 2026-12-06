/**
 * The HAR converter for the one real Humble capture (94-10, D-05, T-94-19, T-94-66, T-94-67).
 *
 * Cloudflare answers every non-browser Next-Action POST with its block page (debug
 * `humble-library-cloudflare-403`), so the two server-action POSTs can only be recorded from a real
 * browser. The operator exports one HAR from their own browser and runs the conversion in their own
 * terminal; this module turns it into the recorder's own `exchanges.json` shape, redacted and
 * pseudonymised, before anything is written under `recorded/real/har/`.
 *
 * What it keeps, and only this: an https://www.humblebundle.com entry of one of three kinds
 *   - a POST to `/home/library` (optionally `?page=N`) carrying `next-action` (a `filterUserLibrary`
 *     page, answered with React Flight rows);
 *   - a GET of an order's own page with no `_rsc` query: Humble's real address is
 *     `/home/library/content/<id>` (observed in the operator's HAR 2026-12-03), and
 *     `/home/library/<segment>` is accepted too (the synthetic cases and the TS adapter use it). A
 *     POST to an order page (a server action) is never recorded;
 *   - a GET under `/_next/static/` ending `.js` (a chunk).
 * Everything else (other hosts, images, analytics, RSC navigation fetches, the redeem POST, the
 * library document itself) is dropped and counted.
 *
 * What it reads of an entry: the method, the URL, the request headers, the request body, the
 * response status, the response headers and the response content. Nothing else of a HAR entry is
 * read, so a HAR's cookie arrays, server address, timings, initiators and pages cannot reach a
 * written byte (T-94-66). Every value goes through the recorder's own redaction
 * (`redactHeaderValue`, `redactTarget`, `redactText`), the operator's literal account name and email
 * become `REDACTED`, and the fields the recorder never named are handled structurally (T-94-67):
 * every flight `id` becomes `fake-gamekey-NNNN` (an item of a `results` array: the order's gamekey)
 * or `fake-key-NNNN` (any other `id`: a key's id), through one map per conversion so a result row
 * and the next request's part `0` (the previous page's row, echoed back) agree; every string under
 * `redemptionData`, and `keyFormatted` and `gameKey` wherever they occur, is `REDACTED`; every
 * `/home/library/<path>` in text, whatever its depth, is `/home/library/REDACTED`; and an authenticated document body
 * is reduced to the `/_next/static/...js` paths the action-id discovery reads.
 *
 * `assertHarOutsideRepo` refuses a HAR path inside the repository before the file is read: the raw
 * HAR never enters the repository.
 */
import {
  existsSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  realpathSync,
  rmSync,
  writeFileSync
} from 'fs'
import { isAbsolute, join, relative, resolve, sep } from 'path'
import type { LiteralToScan } from './literalScan'
import {
  RESPONSE_HEADER_ALLOW_LIST,
  bodyExtension,
  parseMultipart,
  redactHeaderValue,
  redactRequestBody,
  redactTarget,
  redactText,
  redactedBody,
  type RecordedRequest
} from './wireRecorder'

const REDACTED = 'REDACTED'
const HUMBLE_ORIGIN = 'https://www.humblebundle.com'
const LIBRARY_PATH = '/home/library'

/** The repository root: `src/backend/testUtils/humbleOracle` is four levels below it. */
export const repoRoot = resolve(__dirname, '..', '..', '..', '..')

// ---------------------------------------------------------------------------------------------
// Shapes
// ---------------------------------------------------------------------------------------------

/** One exchange as `exchanges.json` holds it (the recorder's own shape). */
export interface HarExchange {
  id: number
  request: RecordedRequest
  response: {
    status: number
    headers: [string, string][]
    bodyFile?: string
  }
}

export interface HarDropped {
  /** Entries for any host but www.humblebundle.com. */
  otherHost: number
  /** Entries of the right host that are none of the three kinds. */
  otherKind: number
  /** HTTP/2 pseudo-headers (`:authority`, ...) of the kept entries. */
  pseudoHeaders: number
}

export interface HarCounts {
  libraryPosts: number
  orderPages: number
  chunks: number
}

export interface HarConversion {
  exchanges: HarExchange[]
  /** `body-<id>.<ext>` to its bytes. */
  bodies: Record<string, Buffer>
  dropped: HarDropped
  counts: HarCounts
}

/** The request shape the hidden webview sends, pinned in WIRE_HEADERS.json (94-23 reads it). */
export interface WebviewWireKind {
  transport: 'webview'
  method: string
  /** The target of the first request of this kind, redacted. */
  target: string
  /** The headers an in-page fetch may set through the humble_action op, lower-cased. */
  callerHeaders: Record<string, string>
  /** The other header names the browser engine added: observed, not pinned. */
  engineHeaderNames: string[]
  /** The multipart field names in order. */
  multipartFields?: string[]
  responseStatus: number
}

// ---------------------------------------------------------------------------------------------
// The HAR file, read defensively
// ---------------------------------------------------------------------------------------------

type Rec = Record<string, unknown>

const rec = (value: unknown): Rec | undefined =>
  value !== null && typeof value === 'object' && !Array.isArray(value)
    ? (value as Rec)
    : undefined
const arr = (value: unknown): unknown[] => (Array.isArray(value) ? value : [])
const str = (value: unknown): string | undefined =>
  typeof value === 'string' ? value : undefined

interface HeaderPair {
  name: string
  value: string
}

function headerPairs(value: unknown): HeaderPair[] {
  const out: HeaderPair[] = []
  for (const item of arr(value)) {
    const header = rec(item)
    const name = str(header?.name)
    const headerValue = str(header?.value)
    if (name !== undefined && headerValue !== undefined) {
      out.push({ name, value: headerValue })
    }
  }
  return out
}

const headerOf = (
  headers: readonly HeaderPair[],
  name: string
): string | undefined =>
  headers.find((h) => h.name.toLowerCase() === name)?.value

/** A HAR content or post body as bytes: base64 content is decoded. */
function contentBytes(content: Rec | undefined): Buffer | undefined {
  const text = str(content?.text)
  if (text === undefined) return undefined
  return str(content?.encoding)?.toLowerCase() === 'base64'
    ? Buffer.from(text, 'base64')
    : Buffer.from(text, 'utf8')
}

// ---------------------------------------------------------------------------------------------
// Scrubbing
// ---------------------------------------------------------------------------------------------

const escapeRegExp = (text: string): string =>
  text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')

/** The capture-time literals as global patterns, the way the literal scan reads them. */
function literalPatterns(literals: readonly LiteralToScan[]): RegExp[] {
  return literals.map((literal) => {
    const encoded = encodeURIComponent(literal.value)
    const alternatives = (
      encoded === literal.value ? [literal.value] : [literal.value, encoded]
    )
      .map(escapeRegExp)
      .join('|')
    return literal.match === 'token'
      ? new RegExp(`(?<![A-Za-z0-9])(?:${alternatives})(?![A-Za-z0-9])`, 'gi')
      : new RegExp(alternatives, 'gi')
  })
}

/** Everything after `/home/library/` up to `?`, `#`, whitespace or a quote: `content/<id>` is two segments. */
const HOME_LIBRARY_SEGMENT = /(\/home\/library\/)([^?#\s"'\\]+)/g

/** An order's own page: `/home/library/content/<id>` (observed) or `/home/library/<segment>`. */
const ORDER_PAGE_PATH = /^\/home\/library\/(?:content\/)?[^/]+$/

interface Scrubber {
  /** Only the operator's literals. */
  literals(text: string): string
  /** The recorder's redaction, order paths, then the literals. */
  text(text: string): string
}

function scrubber(literals: readonly LiteralToScan[]): Scrubber {
  const patterns = literalPatterns(literals)
  const scrubLiterals = (text: string): string =>
    patterns.reduce((out, pattern) => out.replace(pattern, REDACTED), text)
  return {
    literals: scrubLiterals,
    text: (text) =>
      scrubLiterals(
        redactText(text).replace(HOME_LIBRARY_SEGMENT, `$1${REDACTED}`)
      )
  }
}

// ---------------------------------------------------------------------------------------------
// Pseudonymisation of the flight rows and of part `0`
// ---------------------------------------------------------------------------------------------

const fakeId = (prefix: string, n: number): string =>
  `${prefix}-${String(n).padStart(4, '0')}`

/** One map per conversion: the same real id is the same pseudonym in every body. */
class Pseudonyms {
  private readonly gamekeys = new Map<string, string>()
  private readonly keys = new Map<string, string>()
  private readonly users = new Map<string, string>()
  private readonly entitlements = new Map<string, string>()

  /** The account's own uuid (`userId` on every result item). */
  user(real: string): string {
    let fake = this.users.get(real)
    if (fake === undefined) {
      fake = fakeId('fake-user', this.users.size + 1)
      this.users.set(real, fake)
    }
    return fake
  }

  /** An entitlement uuid (`productEntitlementId`), unique to the account. */
  entitlement(real: string): string {
    let fake = this.entitlements.get(real)
    if (fake === undefined) {
      fake = fakeId('fake-entitlement', this.entitlements.size + 1)
      this.entitlements.set(real, fake)
    }
    return fake
  }

  gamekey(real: string): string {
    let fake = this.gamekeys.get(real)
    if (fake === undefined) {
      fake = fakeId('fake-gamekey', this.gamekeys.size + 1)
      this.gamekeys.set(real, fake)
    }
    return fake
  }

  key(real: string): string {
    let fake = this.keys.get(real)
    if (fake === undefined) {
      fake = fakeId('fake-key', this.keys.size + 1)
      this.keys.set(real, fake)
    }
    return fake
  }
}

/** The names whose string value is a key value, wherever they sit. Lower-cased. */
const KEY_VALUE_FIELDS = new Set(['keyformatted', 'gamekey'])

/**
 * A parsed flight row (or part `0`) with its identifiers replaced. `item` is true for an element of
 * a `results` array (its `id` is the order's gamekey); `redemption` is true under `redemptionData`.
 * Key order is kept, so `JSON.stringify` of the result reads as the server wrote it.
 */
function pseudonymise(
  value: unknown,
  pseudonyms: Pseudonyms,
  item = false,
  redemption = false
): unknown {
  if (typeof value === 'string') {
    return redemption && value !== '$undefined' ? REDACTED : value
  }
  if (Array.isArray(value)) {
    return value.map((element) =>
      pseudonymise(element, pseudonyms, item, redemption)
    )
  }
  const object = rec(value)
  if (!object) return value
  const out: Rec = {}
  for (const [name, member] of Object.entries(object)) {
    if (redemption) {
      out[name] = pseudonymise(member, pseudonyms, false, true)
    } else if (name === 'id' && typeof member === 'string') {
      out[name] = item ? pseudonyms.gamekey(member) : pseudonyms.key(member)
    } else if (name === 'userId' && typeof member === 'string') {
      out[name] = pseudonyms.user(member)
    } else if (name === 'productEntitlementId' && typeof member === 'string') {
      out[name] = pseudonyms.entitlement(member)
    } else if (KEY_VALUE_FIELDS.has(name.toLowerCase())) {
      out[name] =
        typeof member === 'string' && member !== '$undefined'
          ? REDACTED
          : pseudonymise(member, pseudonyms)
    } else if (name === 'redemptionData') {
      out[name] = pseudonymise(member, pseudonyms, false, true)
    } else if (name === 'results' && Array.isArray(member)) {
      out[name] = member.map((element) =>
        pseudonymise(element, pseudonyms, true)
      )
    } else {
      out[name] = pseudonymise(member, pseudonyms)
    }
  }
  return out
}

/** A JSON text pseudonymised and scrubbed; text that is not JSON is only scrubbed. */
function convertJson(
  text: string,
  pseudonyms: Pseudonyms,
  scrub: Scrubber
): string {
  try {
    const parsed: unknown = JSON.parse(text)
    return scrub.text(JSON.stringify(pseudonymise(parsed, pseudonyms)))
  } catch {
    return scrub.text(text)
  }
}

/** A React Flight body: each `<hex>:{json}` row structurally, every other line as text. */
function convertFlight(
  text: string,
  pseudonyms: Pseudonyms,
  scrub: Scrubber
): string {
  return text
    .split('\n')
    .map((line) => {
      const row = /^([0-9a-f]+):([[{][\s\S]*[\]}])$/.exec(line)
      if (!row?.[1] || !row[2]) return scrub.text(line)
      try {
        const parsed: unknown = JSON.parse(row[2])
        return `${row[1]}:${scrub.text(JSON.stringify(pseudonymise(parsed, pseudonyms)))}`
      } catch {
        return scrub.text(line)
      }
    })
    .join('\n')
}

// ---------------------------------------------------------------------------------------------
// Document bodies
// ---------------------------------------------------------------------------------------------

/** The scripts the action-id discovery reads: the adapter's own pattern. */
const STATIC_SCRIPT = /\/_next\/static\/[A-Za-z0-9_\-/()[\].%~]+\.js/g

/**
 * An authenticated document reduced to the `/_next/static/...js` paths it lists, one per line, in
 * page order, each once. Everything else in it (a greeting, an inline payload) is dropped. A reduced
 * body reduces to itself.
 */
export function reduceDocumentBody(html: string): string {
  const paths = [...new Set([...html.matchAll(STATIC_SCRIPT)].map((m) => m[0]))]
  return paths.length === 0 ? '' : `${paths.join('\n')}\n`
}

// ---------------------------------------------------------------------------------------------
// The conversion
// ---------------------------------------------------------------------------------------------

type Kind = 'library-post' | 'order-page' | 'chunk'

function kindOf(
  method: string,
  url: URL,
  headers: readonly HeaderPair[]
): Kind | undefined {
  const path = url.pathname
  if (
    method === 'POST' &&
    path === LIBRARY_PATH &&
    headerOf(headers, 'next-action') !== undefined
  ) {
    return 'library-post'
  }
  if (
    method === 'GET' &&
    ORDER_PAGE_PATH.test(path) &&
    !url.searchParams.has('_rsc')
  ) {
    return 'order-page'
  }
  if (
    method === 'GET' &&
    path.startsWith('/_next/static/') &&
    path.endsWith('.js')
  ) {
    return 'chunk'
  }
  return undefined
}

const MULTIPART = /^multipart\/form-data/i

function requestHeaders(
  headers: readonly HeaderPair[],
  scrub: Scrubber,
  dropped: HarDropped
): [string, string][] {
  const out: [string, string][] = []
  for (const { name, value } of headers) {
    if (name.startsWith(':')) {
      dropped.pseudoHeaders += 1
      continue
    }
    if (name.toLowerCase() === 'content-length') {
      out.push([name, '<LENGTH>'])
      continue
    }
    const normalised = MULTIPART.test(value)
      ? value.replace(/boundary=(?:"[^"]*"|[^;\s]+)/i, 'boundary=<BOUNDARY>')
      : value
    out.push([name, scrub.literals(redactHeaderValue(name, normalised))])
  }
  return out
}

function responseHeaders(
  headers: readonly HeaderPair[],
  scrub: Scrubber
): [string, string][] {
  return headers
    .filter(({ name }) =>
      RESPONSE_HEADER_ALLOW_LIST.includes(name.toLowerCase())
    )
    .map(({ name, value }) => [
      name,
      scrub.literals(redactHeaderValue(name, value))
    ])
}

/** The ordered form parts of a library POST, or `undefined` when the entry carries no body. */
function libraryRequestBody(
  postData: Rec | undefined,
  headers: readonly HeaderPair[],
  target: string,
  pseudonyms: Pseudonyms,
  scrub: Scrubber
): Pick<RecordedRequest, 'body' | 'multipart'> | undefined {
  if (!postData) return undefined
  const contentType =
    headerOf(headers, 'content-type') ?? str(postData.mimeType) ?? ''
  const text = str(postData.text) ?? ''
  if (MULTIPART.test(contentType)) {
    let parts: { name: string; value?: string }[] | undefined =
      text.length > 0
        ? parseMultipart(Buffer.from(text, 'utf8'), contentType)
        : undefined
    if (!parts || parts.length === 0) {
      parts = arr(postData.params).flatMap((param) => {
        const name = str(rec(param)?.name)
        const value = str(rec(param)?.value)
        return name !== undefined && value !== undefined
          ? [{ name, value }]
          : []
      })
    }
    if (parts.length === 0) return undefined
    return {
      multipart: parts.map(({ name, value }) => ({
        name,
        ...(value !== undefined
          ? {
              value:
                name === '0'
                  ? convertJson(value, pseudonyms, scrub)
                  : scrub.text(value)
            }
          : {})
      }))
    }
  }
  if (text.length === 0) return undefined
  return { body: { utf8: scrub.text(redactRequestBody(target, text)) } }
}

/**
 * Converts one HAR (the parsed JSON) into recorder-shaped exchanges and body files. Throws, with
 * counts and no values, when a library POST has no request body or no response body.
 */
export function convertHar(
  har: unknown,
  options: { literals: readonly LiteralToScan[] }
): HarConversion {
  const scrub = scrubber(options.literals)
  const pseudonyms = new Pseudonyms()
  const dropped: HarDropped = { otherHost: 0, otherKind: 0, pseudoHeaders: 0 }
  const counts: HarCounts = { libraryPosts: 0, orderPages: 0, chunks: 0 }
  const exchanges: HarExchange[] = []
  const bodies: Record<string, Buffer> = {}
  let noRequestBody = 0
  let noResponseBody = 0

  for (const raw of arr(rec(rec(har)?.log)?.entries)) {
    const entry = rec(raw)
    const request = rec(entry?.request)
    const response = rec(entry?.response)
    const method = (str(request?.method) ?? '').toUpperCase()
    let url: URL
    try {
      url = new URL(str(request?.url) ?? '')
    } catch {
      dropped.otherKind += 1
      continue
    }
    if (url.origin !== HUMBLE_ORIGIN) {
      dropped.otherHost += 1
      continue
    }
    const headers = headerPairs(request?.headers)
    const kind = kindOf(method, url, headers)
    if (!kind) {
      dropped.otherKind += 1
      continue
    }

    const id = exchanges.length + 1
    const target = scrub.literals(redactTarget(`${url.pathname}${url.search}`))
    const recorded: RecordedRequest = {
      method,
      target,
      headers: requestHeaders(headers, scrub, dropped)
    }
    const responseHeaderPairs = headerPairs(response?.headers)
    const content = rec(response?.content)
    const contentType =
      headerOf(responseHeaderPairs, 'content-type') ??
      str(content?.mimeType) ??
      ''
    const bytes = contentBytes(content)
    let body: Buffer | undefined

    if (kind === 'library-post') {
      counts.libraryPosts += 1
      const requestBody = libraryRequestBody(
        rec(request?.postData),
        headers,
        target,
        pseudonyms,
        scrub
      )
      if (requestBody) Object.assign(recorded, requestBody)
      else noRequestBody += 1
      if (bytes && bytes.length > 0) {
        body = Buffer.from(
          convertFlight(bytes.toString('utf8'), pseudonyms, scrub),
          'utf8'
        )
      } else noResponseBody += 1
    } else if (kind === 'order-page') {
      counts.orderPages += 1
      if (bytes) {
        body = Buffer.from(reduceDocumentBody(bytes.toString('utf8')), 'utf8')
      }
    } else {
      counts.chunks += 1
      if (bytes) {
        const redacted = redactedBody(contentType, bytes)
        const text = redacted.toString('utf8')
        body = Buffer.from(text, 'utf8').equals(redacted)
          ? Buffer.from(scrub.literals(text), 'utf8')
          : redacted
      }
    }

    const bodyFile =
      body !== undefined && body.length > 0
        ? `body-${id}.${bodyExtension(contentType)}`
        : undefined
    if (bodyFile && body) bodies[bodyFile] = body
    exchanges.push({
      id,
      request: recorded,
      response: {
        status: typeof response?.status === 'number' ? response.status : 0,
        headers: responseHeaders(responseHeaderPairs, scrub),
        ...(bodyFile ? { bodyFile } : {})
      }
    })
  }

  if (noRequestBody > 0 || noResponseBody > 0) {
    throw new Error(
      `HAR conversion refused: ${noRequestBody} library POST entr${noRequestBody === 1 ? 'y carries' : 'ies carry'} no request body and ${noResponseBody} no response body (was the HAR exported with content?); nothing was written`
    )
  }
  return { exchanges, bodies, dropped, counts }
}

// ---------------------------------------------------------------------------------------------
// Writing, and the sync/ case
// ---------------------------------------------------------------------------------------------

const jsonFile = (value: unknown): string =>
  `${JSON.stringify(value, null, 2)}\n`

/** Writes `exchanges.json` and the body files into `dir`, replacing an earlier conversion's. */
export function writeHarCase(dir: string, conversion: HarConversion): void {
  mkdirSync(dir, { recursive: true })
  for (const name of readdirSync(dir)) {
    if (name.startsWith('body-')) rmSync(join(dir, name))
  }
  for (const [file, body] of Object.entries(conversion.bodies)) {
    writeFileSync(join(dir, file), body)
  }
  writeFileSync(join(dir, 'exchanges.json'), jsonFile(conversion.exchanges))
}

/**
 * Normalises the forward capture's `sync/` case in place: every POST exchange goes (Cloudflare
 * answered the Node POST with its block page, and the browser's POSTs are in `har/`), with any body
 * file it names, and an authenticated document body (the library page) is reduced to its script
 * paths. Idempotent: a second run changes nothing and reports zeros.
 */
export function normalizeSyncCase(dir: string): {
  droppedPosts: number
  reducedDocuments: number
} {
  const file = join(dir, 'exchanges.json')
  const exchanges = JSON.parse(readFileSync(file, 'utf8')) as HarExchange[]
  const kept: HarExchange[] = []
  let droppedPosts = 0
  let reducedDocuments = 0
  for (const exchange of exchanges) {
    if (exchange.request.method === 'POST') {
      droppedPosts += 1
      if (exchange.response.bodyFile) {
        rmSync(join(dir, exchange.response.bodyFile), { force: true })
      }
      continue
    }
    kept.push(exchange)
    const contentType =
      exchange.response.headers.find(
        ([name]) => name.toLowerCase() === 'content-type'
      )?.[1] ?? ''
    if (exchange.response.bodyFile && /html/i.test(contentType)) {
      const path = join(dir, exchange.response.bodyFile)
      const before = readFileSync(path, 'utf8')
      const after = reduceDocumentBody(before)
      if (after !== before) {
        writeFileSync(path, after)
        reducedDocuments += 1
      }
    }
  }
  if (droppedPosts > 0) writeFileSync(file, jsonFile(kept))
  return { droppedPosts, reducedDocuments }
}

// ---------------------------------------------------------------------------------------------
// The webview wire shape
// ---------------------------------------------------------------------------------------------

/** The headers an in-page fetch may set through the humble_action op (`ACTION_HEADER_ALLOWLIST`). */
const CALLER_HEADERS = new Set([
  'accept',
  'content-type',
  'next-action',
  'next-router-state-tree',
  'next-url'
])

function webviewKindOf(request: RecordedRequest): string | undefined {
  const path = request.target.split('?')[0] ?? ''
  if (request.method === 'POST' && path === LIBRARY_PATH) {
    return request.target.includes('?page=')
      ? 'library-action-next-page'
      : 'library-action'
  }
  if (request.method === 'GET' && ORDER_PAGE_PATH.test(path)) {
    return 'redeem-page'
  }
  return undefined
}

/**
 * The request shape of the browser's own POSTs and order page, from the converted exchanges: the
 * headers the adapter must set itself (`callerHeaders`: only names the humble_action op allows, with
 * `content-type` only for a text body, because a multipart body's carries the engine's boundary),
 * the names the engine adds (`engineHeaderNames`: observed, not pinned) and the multipart field
 * names in order. The first exchange of each kind wins.
 */
export function deriveWebviewWireHeaders(
  exchanges: readonly HarExchange[]
): Record<string, WebviewWireKind> {
  const out: Record<string, WebviewWireKind> = {}
  for (const { request, response } of exchanges) {
    const kind = webviewKindOf(request)
    if (!kind || kind in out) continue
    const callerHeaders: Record<string, string> = {}
    const engine: string[] = []
    for (const [name, value] of request.headers) {
      const lower = name.toLowerCase()
      const caller =
        CALLER_HEADERS.has(lower) &&
        !(lower === 'content-type' && request.multipart)
      if (caller) {
        if (!(lower in callerHeaders)) callerHeaders[lower] = value
      } else if (!engine.includes(lower)) {
        engine.push(lower)
      }
    }
    out[kind] = {
      transport: 'webview',
      method: request.method,
      target: request.target,
      callerHeaders,
      engineHeaderNames: engine,
      ...(request.multipart
        ? { multipartFields: request.multipart.map((part) => part.name) }
        : {}),
      responseStatus: response.status
    }
  }
  return out
}

// ---------------------------------------------------------------------------------------------
// The raw HAR never enters the repository
// ---------------------------------------------------------------------------------------------

const isInside = (root: string, path: string): boolean => {
  const rel = relative(root, path)
  return (
    rel === '' ||
    (rel !== '..' && !rel.startsWith(`..${sep}`) && !isAbsolute(rel))
  )
}

/**
 * Throws when `harPath` is inside the repository, by its written path and (when it exists) by its
 * real path, so a symlink does not get around it. Called before the file is read; the message names
 * no path.
 */
export function assertHarOutsideRepo(
  harPath: string,
  root: string = repoRoot
): void {
  const refusal = new Error(
    'refusing a HAR path inside the repository: the raw HAR must stay outside it. Export it somewhere else (for example ~/Downloads) and point the HAR path variable there'
  )
  const written = resolve(harPath)
  if (isInside(resolve(root), written)) throw refusal
  if (existsSync(written)) {
    const real = realpathSync(written)
    if (isInside(realpathSync(root), real)) throw refusal
  }
}
