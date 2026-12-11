/**
 * The scripted HTTP seam the GOG oracles use (92-06, D-13, D-18).
 *
 * GOG's HTTP goes through bare `axios` and through `axiosClient` (`backend/utils`, made by `axios.create`, which COPIES the
 * default adapter when it is made). `installScriptedHttp` therefore replaces `adapter` on BOTH with one stable dispatcher
 * (`jest.replaceProperty`, not a module mock), so import order does not matter, and puts both back in `restore`.
 *
 * Each request is matched on method plus the URL without its query, in script order, answered from the step, and recorded in
 * the shape the Rust `Replay` (`gamelib-info` `http.rs`) reads: `{ id, request: { method, url, headers, body? }, response:
 * { status, headers, bodyFile? } }`, with `synthetic: true` on an exchange the test built and `networkError: true` on a
 * transport failure. Only the headers `Replay` pins are kept (`PINNED_HEADERS`), lower-cased; the secret ones
 * (`authorization`, `x-auth-token`, `x-hp-key`, `x-hp-val`) are `REDACTED`, the GOG library certificate is `<TOKEN>`, and the
 * value of a key-like query parameter is `REDACTED`. A request with no step rejects, naming the method, host and path only:
 * never a query, a header or a body.
 *
 * `loadRecordedExchanges(dir)` reads 92-05's `recorded/<case>/exchanges.json` (and its body files) back into steps, so a family
 * oracle can replay a real capture in order.
 *
 * Nothing here reaches the network, and nothing here is a module mock.
 */
import axios, {
  AxiosError,
  AxiosHeaders,
  type AxiosAdapter,
  type AxiosResponse,
  type InternalAxiosRequestConfig
} from 'axios'
import { existsSync, readFileSync } from 'fs'
import { join } from 'path'
import { axiosClient } from 'backend/utils'

/** What an exchange's secret header values become. */
const REDACTED = 'REDACTED'

/** What GOG's library certificate becomes (the placeholder the leak gate accepts). */
const TOKEN = '<TOKEN>'

/** The request headers a recorded request pins (the Rust `Replay`'s `PINNED_HEADERS`). */
const PINNED_HEADERS = new Set([
  'user-agent',
  'authorization',
  'referer',
  'content-type',
  'x-auth-token',
  'x-hp-key',
  'x-hp-val',
  'accept-language',
  'x-gog-library-cert'
])

/** The header values a recording must never hold. */
const HIDDEN_HEADERS = new Set([
  'authorization',
  'x-auth-token',
  'x-hp-key',
  'x-hp-val'
])

/** The query parameters whose values a recording must never hold. */
const HIDDEN_PARAMS = new Set([
  'key',
  'apikey',
  'api_key',
  'token',
  'access_token',
  'secret',
  'password'
])

/** One answer the test scripts for a request. */
export interface HttpScriptStep {
  method: string
  /** The absolute URL, matched without its query. */
  url: string
  status?: number
  headers?: Record<string, string>
  /** The response body: text, or bytes. */
  body?: string | Buffer
  /** The request fails at the transport: the caller sees an `AxiosError` with no response. */
  networkError?: boolean
  /** The test built this answer; it is no capture (D-05). */
  synthetic?: boolean
}

/** One exchange as the Rust `Replay` reads it. */
interface RecordedExchange {
  id: string
  request: {
    method: string
    url: string
    headers: Record<string, string>
    body?: string
  }
  response: {
    status: number
    headers: Record<string, string>
    bodyFile?: string
  }
  synthetic?: true
  networkError?: true
}

export interface ScriptedHttp {
  /** Every request made so far, in order, in the `Replay` shape. */
  readonly exchanges: readonly RecordedExchange[]
  /** The response bodies by file name (`body-<n>.<ext>`). */
  readonly bodies: ReadonlyMap<string, Buffer>
  /** Adds answers after the seam is installed. */
  script(steps: readonly HttpScriptStep[]): void
  /** Throws when a step was never requested. */
  expectAllConsumed(): void
  /** Puts both adapters back. */
  restore(): void
}

/** The URL without its query or fragment: the matching key's second half. */
function withoutQuery(rawUrl: string): string {
  const url = new URL(rawUrl)
  return `${url.protocol}//${url.host.toLowerCase()}${url.pathname}`
}

/** Method, host and path, for a message: never a query. */
function describeRequest(method: string, rawUrl: string): string {
  const url = new URL(rawUrl)
  return `${method.toUpperCase()} ${url.host.toLowerCase()}${url.pathname}`
}

/** The recorded URL: a key-like query parameter's value is `REDACTED`. */
function redactUrl(rawUrl: string): string {
  const url = new URL(rawUrl)
  for (const name of [...url.searchParams.keys()]) {
    if (HIDDEN_PARAMS.has(name.toLowerCase())) {
      url.searchParams.set(name, REDACTED)
    }
  }
  return url.toString()
}

function pinnedHeaders(
  config: InternalAxiosRequestConfig
): Record<string, string> {
  const raw: unknown = config.headers
  const plain = (raw instanceof AxiosHeaders ? raw.toJSON() : raw) as Record<
    string,
    unknown
  >
  const out: Record<string, string> = {}
  for (const [name, value] of Object.entries(plain ?? {})) {
    const lower = name.toLowerCase()
    if (!PINNED_HEADERS.has(lower)) continue
    if (value === undefined || value === null || value === false) continue
    if (HIDDEN_HEADERS.has(lower)) out[lower] = REDACTED
    else if (lower === 'x-gog-library-cert') out[lower] = TOKEN
    else if (Array.isArray(value)) out[lower] = value.join(', ')
    else if (typeof value === 'string') out[lower] = value
    else out[lower] = JSON.stringify(value)
  }
  return Object.fromEntries(
    Object.entries(out).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
  )
}

function bodyAsString(data: unknown): string | undefined {
  if (data === undefined || data === null) return undefined
  if (typeof data === 'string') return data
  if (Buffer.isBuffer(data)) return data.toString('utf8')
  if (data instanceof URLSearchParams) return data.toString()
  return JSON.stringify(data)
}

function extensionFor(contentType: string): string {
  if (/json/i.test(contentType)) return 'json'
  if (/html/i.test(contentType)) return 'html'
  if (/^text\//i.test(contentType) || /xml/i.test(contentType)) return 'txt'
  return 'bin'
}

/** Builds the response axios would hand back, applying `validateStatus` as `settle` does. */
function respond(
  config: InternalAxiosRequestConfig,
  status: number,
  headers: Record<string, string>,
  body: Buffer
): AxiosResponse {
  const data: unknown =
    config.responseType === 'arraybuffer' ? body : body.toString('utf8')
  const response: AxiosResponse = {
    data,
    status,
    statusText: '',
    headers: new AxiosHeaders(headers),
    config,
    request: {}
  }
  if (!config.validateStatus || config.validateStatus(status)) return response
  throw new AxiosError(
    `Request failed with status code ${status}`,
    status >= 500 ? AxiosError.ERR_BAD_RESPONSE : AxiosError.ERR_BAD_REQUEST,
    config,
    response.request,
    response
  )
}

/** What axios throws for a transport failure: an `AxiosError` with a code and no `response`. */
function networkFailure(config: InternalAxiosRequestConfig): AxiosError {
  return new AxiosError(
    'connect ECONNREFUSED oracle.invalid:443',
    AxiosError.ERR_NETWORK,
    config
  )
}

/**
 * Installs the scripted adapter on `axios` and on `axiosClient`, with `steps` as the script. Call `restore()` when the case
 * ends (the harness does, in its `finally`).
 */
export function installScriptedHttp(
  steps: readonly HttpScriptStep[] = [],
  options: { normalise?: (text: string) => string } = {}
): ScriptedHttp {
  const normalise = options.normalise ?? ((text: string) => text)
  const script = steps.map((step) => ({ step, used: false }))
  const exchanges: RecordedExchange[] = []
  const bodies = new Map<string, Buffer>()

  const dispatcher: AxiosAdapter = (config) => {
    const method = (config.method ?? 'get').toUpperCase()
    const fullUrl = axios.getUri(config)
    const id = `ex-${exchanges.length + 1}`
    const entry = script.find(
      (candidate) =>
        !candidate.used &&
        candidate.step.method.toUpperCase() === method &&
        withoutQuery(candidate.step.url) === withoutQuery(fullUrl)
    )
    const recordedRequest: RecordedExchange['request'] = {
      method,
      url: normalise(redactUrl(fullUrl)),
      headers: pinnedHeaders(config)
    }
    const requestBody = bodyAsString(config.data)
    if (requestBody !== undefined) {
      recordedRequest.body = normalise(requestBody)
    }
    if (!entry) {
      // The request is kept as made, answered by nothing: a golden of a failed case is never written.
      exchanges.push({
        id,
        request: recordedRequest,
        response: { status: 0, headers: {} }
      })
      // Names the method, host and path only: a query, a header or a body can carry a secret.
      return Promise.reject(
        new Error(
          `unscripted http request: ${describeRequest(method, fullUrl)}`
        )
      )
    }
    entry.used = true
    const { step } = entry
    const status = step.status ?? 200
    const headers = step.headers ?? {}
    const bytes =
      step.body === undefined
        ? undefined
        : Buffer.isBuffer(step.body)
          ? step.body
          : Buffer.from(step.body, 'utf8')
    const exchange: RecordedExchange = {
      id,
      request: recordedRequest,
      response: {
        status: step.networkError ? 0 : status,
        headers
      }
    }
    if (step.synthetic) exchange.synthetic = true
    if (step.networkError) exchange.networkError = true
    if (bytes !== undefined && !step.networkError) {
      const name = `body-${bodies.size + 1}.${extensionFor(headers['content-type'] ?? '')}`
      bodies.set(name, bytes)
      exchange.response.bodyFile = name
    }
    exchanges.push(exchange)
    if (step.networkError) return Promise.reject(networkFailure(config))
    try {
      return Promise.resolve(
        respond(config, status, headers, bytes ?? Buffer.alloc(0))
      )
    } catch (error) {
      return Promise.reject(
        error instanceof Error ? error : new Error(String(error))
      )
    }
  }

  const replaced = [
    jest.replaceProperty(axios.defaults, 'adapter', dispatcher),
    jest.replaceProperty(axiosClient.defaults, 'adapter', dispatcher)
  ]

  return {
    exchanges,
    bodies,
    script(added) {
      for (const step of added) script.push({ step, used: false })
    },
    expectAllConsumed() {
      const left = script.filter((entry) => !entry.used)
      if (left.length > 0) {
        throw new Error(
          `unconsumed http steps: ${left
            .map((entry) => describeRequest(entry.step.method, entry.step.url))
            .join(', ')}`
        )
      }
    },
    restore() {
      for (const entry of replaced) entry.restore()
    }
  }
}

/**
 * Reads `<dir>/exchanges.json` (92-05's `recorded/<case>/`) and the body files beside it back into script steps, in order, so
 * a replay answers the requests in the order they were captured.
 *
 * @public consumed by the GOG library oracles from 92-09 on, which replay the real captures
 */
export function loadRecordedExchanges(dir: string): HttpScriptStep[] {
  const file = join(dir, 'exchanges.json')
  if (!existsSync(file)) {
    throw new Error(
      `recorded case ${JSON.stringify(dir)} has no exchanges.json`
    )
  }
  const list = JSON.parse(readFileSync(file, 'utf8')) as RecordedExchange[]
  return list.map((exchange) => {
    const step: HttpScriptStep = {
      method: exchange.request.method,
      url: exchange.request.url,
      status: exchange.response.status,
      headers: exchange.response.headers
    }
    if (exchange.response.bodyFile !== undefined) {
      const name = exchange.response.bodyFile
      // A body file sits beside exchanges.json, as the Rust `Replay` requires.
      if (!/^[A-Za-z0-9][A-Za-z0-9._-]*$/.test(name)) {
        throw new Error(
          `recorded exchange ${exchange.id}: bodyFile is not a plain name`
        )
      }
      step.body = readFileSync(join(dir, name))
    }
    if (exchange.networkError) step.networkError = true
    if (exchange.synthetic) step.synthetic = true
    return step
  })
}
