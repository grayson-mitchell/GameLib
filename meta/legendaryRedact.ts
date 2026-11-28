/**
 * Redaction of a captured legendary transcript (91-03, D-03, T-91-06, T-91-09).
 *
 * `meta/captureLegendaryTranscripts.ts` holds the raw `data` events of a real run only in memory. They
 * pass through `redactChunks` here before anything is written, and the per-regex match counts of the
 * parsers (`parserMatchCounts`) must be equal on the raw and the redacted text: a redaction that
 * changes what a parser sees would make a fixture prove nothing, so the capture tool refuses it.
 *
 * What is replaced, with a fixed placeholder each:
 *   `<ACCOUNT_ID>`   the account id, and a launch `-epicuserid=` value
 *   `<DISPLAY_NAME>` the display name, and a launch `-epicusername=` value
 *   `<EMAIL>`        any email address (the account's own, and any other)
 *   `<TOKEN>`        `access_token`/`refresh_token` values, `eg1~` runs, JWT-shaped runs, a launch
 *                    `-AUTH_PASSWORD=` value and an exchange code
 *   `<HOME>`         the operator's home directory and user name
 *   `<SCRATCH>`      the scratch directory the capture ran in
 *   `<REPO>`         the repository directory
 *
 * Pure: no filesystem, no process state. The literals and roots are handed in by the caller, who reads
 * them from the scratch `user.json` and the environment and never prints them.
 */

export const PLACEHOLDERS = {
  accountId: '<ACCOUNT_ID>',
  displayName: '<DISPLAY_NAME>',
  email: '<EMAIL>',
  token: '<TOKEN>',
  home: '<HOME>',
  scratch: '<SCRATCH>',
  repo: '<REPO>'
} as const

export type PlaceholderName = keyof typeof PLACEHOLDERS

export interface Chunk {
  pipe: 'stdout' | 'stderr'
  text: string
  delayMs: number
}

/** What identifies the account; read from the scratch `user.json`, never printed or committed. */
export interface RedactLiterals {
  accountId?: string
  displayName?: string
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

const emptyCounts = (): ReplaceCounts => ({
  accountId: 0,
  displayName: 0,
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

const TOKEN_RULES: ReadonlyArray<{ pattern: RegExp; keepKey: boolean }> = [
  // `"access_token": "..."`, `"refresh_token": "..."` and the exchange-code fields: the key stays.
  {
    pattern: jsonField(
      'access_token|refresh_token|exchange_code|exchangeCode|authorization_code|authorizationCode'
    ),
    keepKey: true
  },
  // An Epic bearer token.
  { pattern: /eg1~[A-Za-z0-9._~+/=-]+/g, keepKey: false },
  // A JWT-shaped run.
  {
    pattern: /eyJ[A-Za-z0-9_-]{5,}\.[A-Za-z0-9_-]{5,}\.[A-Za-z0-9_-]*/g,
    keepKey: false
  }
]

/** The launch parameters `legendary launch --dry-run` prints; each value up to a quote, comma or space. */
const LAUNCH_VALUE = '[^\\s\'",\\]]+'
const LAUNCH_RULES: ReadonlyArray<[RegExp, PlaceholderName]> = [
  [new RegExp(`(-AUTH_PASSWORD=)(?!<)${LAUNCH_VALUE}`, 'g'), 'token'],
  [new RegExp(`(-epicusername=)(?!<)${LAUNCH_VALUE}`, 'g'), 'displayName'],
  [new RegExp(`(-epicuserid=)(?!<)${LAUNCH_VALUE}`, 'g'), 'accountId']
]

/** Any email address. */
const EMAIL_RULE = /[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}/g

/** Redact one string. `counts` is mutated. */
export function redactText(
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

  // Tokens and launch parameters, before the literals, so a token never survives half-replaced.
  for (const { pattern, keepKey } of TOKEN_RULES) {
    out = out.replace(pattern, (_whole: string, key?: string) => {
      counts.token += 1
      return keepKey ? `${key ?? ''}${PLACEHOLDERS.token}` : PLACEHOLDERS.token
    })
  }
  for (const [rule, name] of LAUNCH_RULES) {
    out = out.replace(rule, (_whole: string, key: string) => {
      counts[name] += 1
      return `${key}${PLACEHOLDERS[name]}`
    })
  }

  out = replaceLiteral(
    out,
    literals.accountId,
    PLACEHOLDERS.accountId,
    'substring',
    bump('accountId')
  )
  out = replaceLiteral(
    out,
    literals.displayName,
    PLACEHOLDERS.displayName,
    'token',
    bump('displayName')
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

// The three markers the TypeScript classifiers look for; `legendaryRedact.test.ts` pins the first two to
// `signInProbe/classify.ts` and the third to `legendary/launchFailure.ts`.
export const MARKER_AUTH_FAILURE = 'Stored credentials are no longer valid'
export const MARKER_NETWORK_FAILURE = 'HTTP request for login failed'
export const MARKER_LOGIN_FAILED = 'Login failed, cannot continue'

const countOf = (text: string, pattern: RegExp): number =>
  [...text.matchAll(pattern)].length

const countLiteral = (text: string, literal: string): number =>
  text.split(literal).length - 1

/**
 * How many times each regex the Epic parsers apply matches `text`, keyed by a stable name. The five
 * progress regexes are those of `games.ts` `onInstallOrUpdateOutput`, `Overlay enabled` and the install
 * size line those of `eos_overlay.ts`, `^.*ERROR:.*$` and `MemoryError:` those of `games.ts`.
 */
export function parserMatchCounts(text: string): Record<string, number> {
  return {
    downloadSize: countOf(text, /Download size: ([\d.]+) MiB/g),
    eta: countOf(text, /ETA: (\d\d:\d\d:\d\d)/gm),
    downloaded: countOf(text, /Downloaded: (\S+.) MiB/gm),
    downSpeed: countOf(text, /Download\t- (\S+.) MiB/gm),
    diskSpeed: countOf(text, /Disk\t- (\S+.) MiB/gm),
    overlayEnabled: countLiteral(text, 'Overlay enabled'),
    errorLine: countOf(text, /^.*ERROR:.*$/gm),
    memoryError: countLiteral(text, 'MemoryError:'),
    authFailure: countLiteral(text, MARKER_AUTH_FAILURE),
    networkFailure: countLiteral(text, MARKER_NETWORK_FAILURE),
    loginFailed: countLiteral(text, MARKER_LOGIN_FAILED)
  }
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
  if (has(literals.accountId, 'substring')) found.push('accountId')
  if (has(literals.displayName, 'token')) found.push('displayName')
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
