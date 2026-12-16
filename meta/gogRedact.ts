/**
 * Redaction of a captured gogdl transcript (92-05, D-05, T-92-17, T-92-22).
 *
 * `meta/captureGogTranscripts.ts` holds the raw `data` events of a real run only in memory. They pass
 * through `redactChunks` here before anything is written, and the per-regex match counts of the parsers
 * (`parserMatchCounts`) must be equal on the raw and the redacted text: a redaction that changes what a
 * parser sees would make a fixture prove nothing, so the capture tool refuses it.
 *
 * What is replaced, with a fixed placeholder each:
 *   `<USER_ID>`         the GOG user id
 *   `<GALAXY_USER_ID>`  the Galaxy user id, when it differs from the user id
 *   `<USERNAME>`        the GOG user name
 *   `<EMAIL>`           any email address
 *   `<TOKEN>`           `access_token`/`refresh_token`/`session_id`/`certificate` values, JWT-shaped runs, the value of
 *                       `--code`, `--password`, `--access-token`, `--refresh-token` and `--token`, and a
 *                       `code`/`token` query parameter
 *   `<HOME>`            the operator's home directory and user name
 *   `<SCRATCH>`         the scratch directory the capture ran in
 *   `<REPO>`            the repository directory
 *
 * Pure: no filesystem beyond reading the two TypeScript sources a test compares, no process state. The
 * literals and roots are handed in by the caller, who reads them from the real store and the environment and
 * never prints them.
 */

export const PLACEHOLDERS = {
  userId: '<USER_ID>',
  galaxyUserId: '<GALAXY_USER_ID>',
  username: '<USERNAME>',
  email: '<EMAIL>',
  token: '<TOKEN>',
  home: '<HOME>',
  scratch: '<SCRATCH>',
  repo: '<REPO>'
} as const

type PlaceholderName = keyof typeof PLACEHOLDERS

export interface Chunk {
  pipe: 'stdout' | 'stderr'
  text: string
  delayMs: number
}

/** What identifies the account; read from the real store's `config.json`, never printed or committed. */
export interface RedactLiterals {
  userId?: string
  galaxyUserId?: string
  username?: string
  emails: readonly string[]
}

/** Directories to replace; each list may hold several spellings (`/var/...` and `/private/var/...`). */
export interface RedactRoots {
  home: readonly string[]
  userName?: string
  scratch: readonly string[]
  repo: readonly string[]
}

export type ReplaceCounts = Record<PlaceholderName, number>

export interface Redacted {
  chunks: Chunk[]
  replaced: ReplaceCounts
}

export const emptyCounts = (): ReplaceCounts => ({
  userId: 0,
  galaxyUserId: 0,
  username: 0,
  email: 0,
  token: 0,
  home: 0,
  scratch: 0,
  repo: 0
})

const escapeRegExp = (text: string): string =>
  text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')

/** The text and its percent-encoded form, when that differs (a URL or a `Referer` carries it so). */
function spellings(value: string): string[] {
  const encoded = encodeURIComponent(value)
  return encoded === value ? [value] : [value, encoded]
}

/** Replace every occurrence of each spelling of `value`; `token` keeps it from matching inside a word. */
function replaceLiteral(
  text: string,
  value: string | undefined,
  placeholder: string,
  mode: 'token' | 'substring',
  count: () => void
): string {
  if (value === undefined || value.trim().length === 0) return text
  const alternatives = spellings(value.trim())
    .sort((a, b) => b.length - a.length)
    .map(escapeRegExp)
    .join('|')
  const pattern =
    mode === 'token'
      ? new RegExp(`(?<![A-Za-z0-9])(?:${alternatives})(?![A-Za-z0-9])`, 'gi')
      : new RegExp(alternatives, 'gi')
  return text.replace(pattern, () => {
    count()
    return placeholder
  })
}

/** Replace a directory in any of its spellings, longest first so a parent never splits a child. */
function replaceRoots(
  text: string,
  roots: readonly string[],
  placeholder: string,
  count: () => void
): string {
  const ordered = [...new Set(roots)]
    .filter((root) => root.trim().length > 1)
    .map((root) => root.replace(/[\\/]+$/, ''))
    .sort((a, b) => b.length - a.length)
  let out = text
  for (const root of ordered) {
    const pattern = new RegExp(escapeRegExp(root), 'g')
    out = out.replace(pattern, () => {
      count()
      return placeholder
    })
  }
  return out
}

/** A JSON field, plain or escaped inside another string: `"name": "value"` -> the value is replaced. */
const jsonField = (names: string): RegExp =>
  new RegExp(
    `(\\\\?"(?:${names})\\\\?"\\s*:\\s*\\\\?")((?:[^"\\\\]|\\\\(?!"))*)`,
    'g'
  )

/** The flags whose next argument is a secret (D-05). */
const SENSITIVE_FLAGS = [
  '--code',
  '--password',
  '--access-token',
  '--refresh-token',
  '--token'
] as const

const FLAG_NAMES = SENSITIVE_FLAGS.map((flag) => escapeRegExp(flag)).join('|')
/** A flag's value: quoted, or up to a space, quote, comma or bracket. A value already a placeholder is skipped. */
const FLAG_VALUE = `(?:"[^"]*"|'[^']*'|[^\\s'",\\]]+)`

const TOKEN_RULES: ReadonlyArray<RegExp> = [
  // `"access_token": "..."`, `"refresh_token": "..."`, `"session_id": "..."`: the key stays.
  jsonField('access_token|refresh_token|session_id|certificate'),
  // A sensitive flag, spaced or joined: the flag stays.
  new RegExp(`((?:${FLAG_NAMES})(?:=|\\s+))(?!<)${FLAG_VALUE}`, 'g'),
  // A `code`, `token`, `access_token` or `refresh_token` query parameter: the key stays.
  /([?&](?:code|token|access_token|refresh_token)=)(?!<)[^&\s"'#]+/g
]

/** A JWT-shaped run. */
const JWT_RULE = /eyJ[A-Za-z0-9_-]{5,}\.[A-Za-z0-9_-]{5,}\.[A-Za-z0-9_-]*/g

/** The GOG user name as a JSON field value, whatever the literal read: the gate wants `<USERNAME>`. */
const USERNAME_FIELD = jsonField('username')

/** Any email address. */
const EMAIL_RULE = /[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}/g

/** Redact one string. `counts` is mutated. */
function redactText(
  text: string,
  literals: RedactLiterals,
  roots: RedactRoots,
  counts: ReplaceCounts
): string {
  const bump = (name: PlaceholderName) => () => {
    counts[name] += 1
  }
  let out = text

  // Directories first: a path holds the user name, and a longer root must win over a shorter one.
  out = replaceRoots(out, roots.scratch, PLACEHOLDERS.scratch, bump('scratch'))
  out = replaceRoots(out, roots.repo, PLACEHOLDERS.repo, bump('repo'))
  out = replaceRoots(out, roots.home, PLACEHOLDERS.home, bump('home'))

  // Tokens, before the literals, so a token never survives half-replaced.
  for (const pattern of TOKEN_RULES) {
    out = out.replace(pattern, (_whole: string, key: string) => {
      counts.token += 1
      return `${key}${PLACEHOLDERS.token}`
    })
  }
  out = out.replace(JWT_RULE, () => {
    counts.token += 1
    return PLACEHOLDERS.token
  })
  out = out.replace(USERNAME_FIELD, (_whole: string, key: string) => {
    counts.username += 1
    return `${key}${PLACEHOLDERS.username}`
  })

  // The longer id first, so one id that holds the other is never split.
  const ids = [
    ['userId', literals.userId],
    [
      'galaxyUserId',
      literals.galaxyUserId === literals.userId
        ? undefined
        : literals.galaxyUserId
    ]
  ] as const
  for (const [name, value] of [...ids].sort(
    (a, b) => (b[1]?.length ?? 0) - (a[1]?.length ?? 0)
  )) {
    out = replaceLiteral(
      out,
      value,
      PLACEHOLDERS[name],
      'substring',
      bump(name)
    )
  }
  out = replaceLiteral(
    out,
    literals.username,
    PLACEHOLDERS.username,
    'token',
    bump('username')
  )
  for (const email of literals.emails) {
    out = replaceLiteral(
      out,
      email,
      PLACEHOLDERS.email,
      'substring',
      bump('email')
    )
  }
  out = out.replace(EMAIL_RULE, () => {
    counts.email += 1
    return PLACEHOLDERS.email
  })
  out = replaceLiteral(
    out,
    roots.userName,
    PLACEHOLDERS.home,
    'token',
    bump('home')
  )
  return out
}

/**
 * Redact an argument vector. The element after a sensitive flag is a secret by position; every other element is
 * redacted as text (which also catches a joined `--token=value`).
 */
export function redactArgv(
  argv: readonly string[],
  literals: RedactLiterals,
  roots: RedactRoots,
  counts: ReplaceCounts
): string[] {
  const out: string[] = []
  argv.forEach((arg, index) => {
    const previous = argv[index - 1]
    if (
      previous !== undefined &&
      (SENSITIVE_FLAGS as readonly string[]).includes(previous)
    ) {
      counts.token += 1
      out.push(PLACEHOLDERS.token)
      return
    }
    out.push(redactText(arg, literals, roots, counts))
  })
  return out
}

/** Redact a chunk sequence. Chunk boundaries and delays are kept; only the text changes. */
export function redactChunks(
  chunks: readonly Chunk[],
  literals: RedactLiterals,
  roots: RedactRoots
): Redacted {
  const replaced = emptyCounts()
  const out = chunks.map((chunk) => ({
    pipe: chunk.pipe,
    delayMs: chunk.delayMs,
    text: redactText(chunk.text, literals, roots, replaced)
  }))
  return { chunks: out, replaced }
}

/**
 * The text of one pipe, in arrival order. Counting over the joined text of a pipe (not over each chunk)
 * is the only comparison that holds when a redaction changes where a match sits.
 */
export function joinPipe(
  chunks: readonly Chunk[],
  pipe: 'stdout' | 'stderr'
): string {
  return chunks
    .filter((chunk) => chunk.pipe === pipe)
    .map((chunk) => chunk.text)
    .join('')
}

/** The marker the Rust sign-in probe looks for (`auth/probe.rs`); `gogRedact.test.ts` pins it to that file. */
export const MARKER_REFRESH_FAILURE = 'Failed to refresh credentials'

/**
 * The regexes the gogdl parsers apply, as the TypeScript wrote them (without the `m` flag the sources carried there;
 * `parserMatchCounts` counts with `gm`). `percent`, `eta`, `bytes`, `downSpeed` and `diskSpeed` were those of the deleted
 * `GOGGame.onInstallOrUpdateOutput`; `progressTotals` was `PROGRESS_RE` of the deleted `resumeProgress.ts`. 92.1-16 deleted both
 * files; `gogRedact.test.ts` pins each source against its Rust twin in `gamelib-gog/src/parse/progress.rs` instead.
 */
export const PARSER_REGEXES = {
  percent: /Progress: (\d+\.\d+) /,
  eta: /ETA: (\d\d:\d\d:\d\d)/,
  bytes: /Downloaded: (\S+) MiB/,
  downSpeed: /Download\t- (\S+.) MiB/,
  diskSpeed: /Disk\t- (\S+.) MiB/,
  progressTotals: /Progress: (\d+\.\d+) (\d+)\/(\d+)/
} as const

const countOf = (text: string, pattern: RegExp): number =>
  [...text.matchAll(pattern)].length

const countLiteral = (text: string, literal: string): number =>
  text.split(literal).length - 1

/**
 * How many times each regex the gogdl parsers apply matches `text`, keyed by a stable name. `nullLine` counts
 * the bare `null` line gogdl prints for any non-OK refresh (`classifyGogdlAuth` reads it as `JSON.parse` of the
 * trimmed stdout).
 */
export function parserMatchCounts(text: string): Record<string, number> {
  const counts: Record<string, number> = {}
  for (const [name, re] of Object.entries(PARSER_REGEXES)) {
    counts[name] = countOf(text, new RegExp(re.source, 'gm'))
  }
  counts.refreshFailure = countLiteral(text, MARKER_REFRESH_FAILURE)
  counts.nullLine = countOf(text, /^[ \t]*null[ \t]*\r?$/gm)
  return counts
}

/** Counts for both pipes of a chunk sequence, keyed `stdout.<name>` and `stderr.<name>`. */
export function chunkMatchCounts(
  chunks: readonly Chunk[]
): Record<string, number> {
  const out: Record<string, number> = {}
  for (const pipe of ['stdout', 'stderr'] as const) {
    const counts = parserMatchCounts(joinPipe(chunks, pipe))
    for (const [name, n] of Object.entries(counts)) out[`${pipe}.${name}`] = n
  }
  return out
}

/** The names whose counts differ between two count maps; empty when redaction left the parsers alone. */
export function matchCountDifferences(
  raw: Readonly<Record<string, number>>,
  redacted: Readonly<Record<string, number>>
): string[] {
  const names = new Set([...Object.keys(raw), ...Object.keys(redacted)])
  return [...names].filter((name) => (raw[name] ?? 0) !== (redacted[name] ?? 0))
}

/**
 * Which of the in-memory literals still occur in `text`, by label only (never the value). Used on every
 * byte about to be written: a literal that straddles a chunk boundary, which per-chunk redaction cannot
 * see, shows up here when the pipe text is joined.
 */
export function leftoverLiterals(
  text: string,
  literals: RedactLiterals,
  roots: RedactRoots
): string[] {
  const found: string[] = []
  const has = (value: string | undefined, mode: 'token' | 'substring') => {
    if (value === undefined || value.trim().length === 0) return false
    const alternatives = spellings(value.trim()).map(escapeRegExp).join('|')
    const pattern =
      mode === 'token'
        ? new RegExp(`(?<![A-Za-z0-9])(?:${alternatives})(?![A-Za-z0-9])`, 'i')
        : new RegExp(alternatives, 'i')
    return pattern.test(text)
  }
  if (has(literals.userId, 'substring')) found.push('userId')
  if (has(literals.galaxyUserId, 'substring')) found.push('galaxyUserId')
  if (has(literals.username, 'token')) found.push('username')
  if (literals.emails.some((email) => has(email, 'substring')))
    found.push('email')
  if (has(roots.userName, 'token')) found.push('userName')
  for (const [label, list] of [
    ['home', roots.home],
    ['scratch', roots.scratch],
    ['repo', roots.repo]
  ] as const) {
    if (list.some((root) => root.trim().length > 1 && text.includes(root)))
      found.push(label)
  }
  return found
}

// ---------------------------------------------------------------------------------------------------------
// OS twins (D-15)
// ---------------------------------------------------------------------------------------------------------

export type TwinOs = 'win32' | 'linux'

/**
 * A path rooted at a placeholder: the placeholder, then characters up to a quote, a line end, a tab, a bracket
 * or a pipe (spaces stay, a path holds `Application Support`).
 */
const ROOTED_PATH = /(<SCRATCH>|<HOME>|<REPO>)([^"'\n\r\t<>|?*]*)/g

const USER_DATA_MAC = '/Library/Application Support/gamelib'
const USER_DATA_BY_OS: Record<TwinOs, string> = {
  linux: '/.config/gamelib',
  win32: '/AppData/Roaming/gamelib'
}

const isJsonDocument = (text: string): boolean => {
  const trimmed = text.trim()
  if (!(trimmed.startsWith('{') || trimmed.startsWith('['))) return false
  try {
    JSON.parse(trimmed)
    return true
  } catch {
    return false
  }
}

/**
 * The same redacted text as another OS would have produced it, for a synthetic twin (D-15). Only paths rooted at
 * `<SCRATCH>`, `<HOME>` or `<REPO>` change: the macOS userData segment becomes the OS's own, the bundled binary
 * directory `arm64/darwin` becomes `x64/<os>`, and on win32 the separators become `\` (`\\` inside a JSON
 * document, which is detected, so the twin still parses). Nothing a parser matches is touched, and the capture
 * tool refuses a twin whose match counts differ.
 */
export function twinFor(
  os: TwinOs,
  text: string,
  options: { json?: boolean } = {}
): string {
  const json = options.json ?? isJsonDocument(text)
  const separator = json ? '\\\\' : '\\'
  return text.replace(
    ROOTED_PATH,
    (_whole: string, root: string, rest: string) => {
      let path = rest
        .split(USER_DATA_MAC)
        .join(USER_DATA_BY_OS[os])
        .split('/public/bin/arm64/darwin/')
        .join(`/public/bin/x64/${os}/`)
      if (os === 'win32') path = path.split('/').join(separator)
      return `${root}${path}`
    }
  )
}

// ---------------------------------------------------------------------------------------------------------
// Recorded exchanges (D-05)
// ---------------------------------------------------------------------------------------------------------

/** One real request/response pair, as captured; in memory only. */
export interface RawExchange {
  id: string
  request: {
    method: string
    url: string
    headers: Record<string, string>
    body?: string
  }
  response: { status: number; headers: Record<string, string>; body: string }
}

/** The request headers a recorded exchange pins (the `Replay` set); a secret one is masked, the rest is dropped. */
const REQUEST_HEADERS_KEPT = new Set([
  'authorization',
  'x-auth-token',
  'x-hp-key',
  'x-hp-val',
  'x-gog-library-cert',
  'content-type',
  'user-agent',
  'referer',
  'accept-language'
])
/** Masked as the `Replay` recorder writes a secret header: the bare word. */
const MASKED_AS_REDACTED = new Set([
  'authorization',
  'x-auth-token',
  'x-hp-key',
  'x-hp-val'
])
const RESPONSE_HEADERS_KEPT = new Set(['content-type', 'etag'])

/**
 * Redact one captured exchange into the `Replay` format: Authorization (and the other secret headers) become
 * `REDACTED`, the library certificate becomes `<TOKEN>`, cookies are dropped, only the pinned request headers
 * and `content-type`/`etag` of the response are kept, and the redaction runs over the URL and both bodies.
 */
export function redactExchange(
  exchange: RawExchange,
  literals: RedactLiterals,
  roots: RedactRoots,
  counts: ReplaceCounts
): RawExchange {
  const text = (value: string) => redactText(value, literals, roots, counts)
  const requestHeaders: Record<string, string> = {}
  for (const [name, value] of Object.entries(exchange.request.headers)) {
    const key = name.toLowerCase()
    if (!REQUEST_HEADERS_KEPT.has(key)) continue
    if (MASKED_AS_REDACTED.has(key)) requestHeaders[name] = 'REDACTED'
    else if (key === 'x-gog-library-cert') {
      counts.token += 1
      requestHeaders[name] = PLACEHOLDERS.token
    } else requestHeaders[name] = text(value)
  }
  const responseHeaders: Record<string, string> = {}
  for (const [name, value] of Object.entries(exchange.response.headers)) {
    if (RESPONSE_HEADERS_KEPT.has(name.toLowerCase()))
      responseHeaders[name] = text(value)
  }
  return {
    id: exchange.id,
    request: {
      method: exchange.request.method,
      url: text(exchange.request.url),
      headers: requestHeaders,
      ...(exchange.request.body === undefined
        ? {}
        : { body: text(exchange.request.body) })
    },
    response: {
      status: exchange.response.status,
      headers: responseHeaders,
      body: text(exchange.response.body)
    }
  }
}
