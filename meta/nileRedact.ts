/**
 * Redaction of a captured nile transcript (92.2-03, D-05, T-92.2-06). A fork of `meta/gogRedact.ts` (HANDOFF [92-05]):
 * nile's secrets differ from gogdl's, so the rules do.
 *
 * `meta/captureNileTranscripts.ts` holds the raw `data` events of a real run only in memory. They pass through
 * `redactChunks` here before anything is written, and the per-regex match counts of the parsers
 * (`parserMatchCounts`) must be equal on the raw and the redacted text: a redaction that changes what a parser sees
 * would make a fixture prove nothing, so the capture tool refuses it.
 *
 * What is replaced, with a fixed placeholder each:
 *   `<ACCOUNT_ID>`    the Amazon account / customer id (`amzn1.account.*`) and the value of an id field
 *   `<ACCOUNT_HASH>`  `md5(account id)`, the name of nile's `.enc` token file
 *   `<USERNAME>`      the account's given name (`current_user.json` `name`)
 *   `<EMAIL>`         any email address
 *   `<TOKEN>`         Amazon access and refresh token shapes (`Atna|`, `Atnr|`, `Atza|`), JWT-shaped runs, a `bearer`
 *                     value, `access_token`/`refresh_token`/`source_token` fields, the value of `--code` and the
 *                     like, and a `code_challenge`/`authorization_code` query parameter
 *   `<CLIENT_ID>`     the device `client_id` (a field, a flag or a query parameter)
 *   `<CODE_VERIFIER>` the PKCE `code_verifier`
 *   `<SERIAL>`        the device serial (`serial`, `device_serial`, `device_serial_number`)
 *   `<HOME>`          the operator's home directory and user name
 *   `<SCRATCH>`       the scratch directory the capture ran in
 *   `<REPO>`          the repository directory
 *
 * Pure: no filesystem, no process state. The literals and roots are handed in by the caller, who reads them from the
 * real nile config and the environment and never prints them.
 */
import { createHash } from 'node:crypto'

export const PLACEHOLDERS = {
  accountId: '<ACCOUNT_ID>',
  accountHash: '<ACCOUNT_HASH>',
  username: '<USERNAME>',
  email: '<EMAIL>',
  token: '<TOKEN>',
  clientId: '<CLIENT_ID>',
  codeVerifier: '<CODE_VERIFIER>',
  serial: '<SERIAL>',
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

/** What identifies the account; read from the real `current_user.json`, never printed or committed. */
export interface RedactLiterals {
  /** `amzn1.account.*`. */
  userId?: string
  /** The given name `current_user.json` holds. */
  username?: string
  /** `md5(userId)`: the `.enc` file's name. */
  accountHash?: string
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
  accountId: 0,
  accountHash: 0,
  username: 0,
  email: 0,
  token: 0,
  clientId: 0,
  codeVerifier: 0,
  serial: 0,
  home: 0,
  scratch: 0,
  repo: 0
})

const escapeRegExp = (text: string): string =>
  text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')

/** The text and its percent-encoded form, when that differs (a URL carries it so). */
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

/** The flags whose next argument is a secret, each with the placeholder its value becomes. */
const SENSITIVE_FLAGS: Readonly<Record<string, PlaceholderName>> = {
  '--code': 'token',
  '--access-token': 'token',
  '--refresh-token': 'token',
  '--token': 'token',
  '--password': 'token',
  '--client-id': 'clientId',
  '--code-verifier': 'codeVerifier',
  '--serial': 'serial'
}

const FLAG_NAMES = Object.keys(SENSITIVE_FLAGS)
  // Longest first, so `--code-verifier` is never read as `--code`.
  .sort((a, b) => b.length - a.length)
  .map((flag) => escapeRegExp(flag))
  .join('|')
/** A flag's value: quoted, or up to a space, quote, comma or bracket. A value already a placeholder is skipped. */
const FLAG_VALUE = `(?:"[^"]*"|'[^']*'|[^\\s'",\\]]+)`

/** A JSON field rule and what its value becomes. */
const FIELD_RULES: ReadonlyArray<readonly [RegExp, PlaceholderName]> = [
  [
    jsonField('access_token|refresh_token|source_token|authorization_code'),
    'token'
  ],
  [jsonField('client_id'), 'clientId'],
  [jsonField('code_verifier'), 'codeVerifier'],
  [jsonField('serial|device_serial|device_serial_number'), 'serial'],
  [
    jsonField('user_id|customer_id|account_id|directed_id|directedId'),
    'accountId'
  ],
  [jsonField('username|given_name|display_name'), 'username'],
  // WR-26: secrets outside nile's own vocabulary; the CI scan holds the same list.
  [
    jsonField(
      'token|id_token|session_token|password|passwd|secret|client_secret|signature|sig|api_key|apikey|secret_key|private_key|access_key|access_key_id|secret_access_key|session_key'
    ),
    'token'
  ]
]

/**
 * A sensitive JSON field with a number for a value (`"serial": 12345`), four digits or more so a count is not one: the
 * number becomes the quoted placeholder, with the key's own escaping (WR-26).
 */
const NUMERIC_FIELD_RULE =
  /(\\?)"(serial|device_serial|device_serial_number|client_id|code_verifier|token|id_token|session_token|password|passwd|secret|client_secret|signature|sig|api_key|apikey|secret_key|private_key|access_key|access_key_id|secret_access_key|session_key)\\?"(\s*:\s*)-?\d{4,}[\d.eE+-]*/g
const numericPlaceholder = (key: string): PlaceholderName =>
  key === 'client_id'
    ? 'clientId'
    : key === 'code_verifier'
      ? 'codeVerifier'
      : key.includes('serial')
        ? 'serial'
        : 'token'

/** `password=value` or `secret:value` in free text (not a `--flag`, which SENSITIVE_FLAGS handles). */
const PASSWORD_RULE =
  /((?<!-)\b(?:password|passwd|secret)(?:=|:(?!\s)))(?!<)[^\s"',&\\]+/gi

/** A query parameter whose value is secret, with the placeholder it becomes: the key stays. */
const QUERY_RULES: ReadonlyArray<readonly [RegExp, PlaceholderName]> = [
  // OAuth codes and tokens, passwords, and the parts of a signed URL (S3, CloudFront): WR-26.
  [
    /([?&](?:openid\.oa2\.)?(?:code_challenge|authorization_code|code|token|access_token|refresh_token|password|secret|signature|sig|x-amz-signature|x-amz-credential|x-amz-security-token|awsaccesskeyid|key-pair-id|policy)=)(?!<)[^&\s"'#\\]+/gi,
    'token'
  ],
  [/([?&](?:openid\.oa2\.)?client_id=)(?!<)[^&\s"'#\\]+/gi, 'clientId'],
  [/([?&](?:openid\.oa2\.)?code_verifier=)(?!<)[^&\s"'#\\]+/gi, 'codeVerifier'],
  // The `openid.oa2.` prefix too, as the login URL spells it (WR-26).
  [/([?&](?:openid\.oa2\.)?(?:device_)?serial=)(?!<)[^&\s"'#\\]+/gi, 'serial']
]

/** An Amazon token: `Atna|...`, `Atnr|...`, `Atza|...`. */
const AMAZON_TOKEN_RULE = /\bAt[a-z]{2}\|[A-Za-z0-9_\-=.+/]{12,}/g
/** A JWT-shaped run. */
const JWT_RULE = /eyJ[A-Za-z0-9_-]{5,}\.[A-Za-z0-9_-]{5,}\.[A-Za-z0-9_-]*/g
/** A `bearer` value (nile prints the header it sends). */
const BEARER_RULE = /(\bbearer\s+)(?!<)[^\s"',\\]+/gi
/** An Amazon account or customer id. */
const ACCOUNT_ID_RULE = /\bamzn1\.account\.[A-Za-z0-9]+/gi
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

  // Fields, flags and query parameters, before the literals, so a secret never survives half-replaced.
  for (const [pattern, name] of FIELD_RULES) {
    out = out.replace(pattern, (_whole: string, key: string) => {
      counts[name] += 1
      return `${key}${PLACEHOLDERS[name]}`
    })
  }
  out = out.replace(
    new RegExp(`((?:${FLAG_NAMES})(?:=|\\s+))(?!<)(${FLAG_VALUE})`, 'g'),
    (_whole: string, key: string) => {
      const flag = key.replace(/(?:=|\s+)$/, '')
      const name = SENSITIVE_FLAGS[flag] ?? 'token'
      counts[name] += 1
      return `${key}${PLACEHOLDERS[name]}`
    }
  )
  for (const [pattern, name] of QUERY_RULES) {
    out = out.replace(pattern, (_whole: string, key: string) => {
      counts[name] += 1
      return `${key}${PLACEHOLDERS[name]}`
    })
  }
  out = out.replace(
    NUMERIC_FIELD_RULE,
    (_whole: string, slash: string, key: string, colon: string) => {
      const name = numericPlaceholder(key.toLowerCase())
      counts[name] += 1
      return `${slash}"${key}${slash}"${colon}${slash}"${PLACEHOLDERS[name]}${slash}"`
    }
  )
  out = out.replace(PASSWORD_RULE, (_whole: string, key: string) => {
    counts.token += 1
    return `${key}${PLACEHOLDERS.token}`
  })
  out = out.replace(BEARER_RULE, (_whole: string, key: string) => {
    counts.token += 1
    return `${key}${PLACEHOLDERS.token}`
  })
  for (const pattern of [AMAZON_TOKEN_RULE, JWT_RULE]) {
    out = out.replace(pattern, () => {
      counts.token += 1
      return PLACEHOLDERS.token
    })
  }
  out = out.replace(ACCOUNT_ID_RULE, () => {
    counts.accountId += 1
    return PLACEHOLDERS.accountId
  })

  // The account literals: the md5 first, a hex run, then the id, then the name.
  out = replaceLiteral(
    out,
    literals.accountHash,
    PLACEHOLDERS.accountHash,
    'token',
    bump('accountHash')
  )
  out = replaceLiteral(
    out,
    literals.userId,
    PLACEHOLDERS.accountId,
    'substring',
    bump('accountId')
  )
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
    const flagName =
      previous === undefined ? undefined : SENSITIVE_FLAGS[previous]
    if (flagName !== undefined) {
      counts[flagName] += 1
      out.push(PLACEHOLDERS[flagName])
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

/** The text of one pipe, in arrival order. Counting over the joined text of a pipe is the only comparison that holds. */
export function joinPipe(
  chunks: readonly Chunk[],
  pipe: 'stdout' | 'stderr'
): string {
  return chunks
    .filter((chunk) => chunk.pipe === pipe)
    .map((chunk) => chunk.text)
    .join('')
}

/** The markers the Rust classifier looks for (`parse/classify.rs`); `nileRedact.test.ts` pins each to that file. */
export const MARKER_REFRESH_FAILURE = 'Failed to refresh the token'
export const MARKER_NO_GAMES_INSTALLED = 'No games installed'
export const MARKER_LIBRARY_SYNC_SUCCESS = 'Successfully synced the library'

/**
 * The regexes the nile parsers apply, as the TypeScript wrote them (`nile/games.ts` `onInstallOrUpdateOutput` and
 * `importGame`, deleted in 92.3-18; the classifier, deleted in 92.3-19); Rust's `parse/progress.rs` documents the five progress ones. `parserMatchCounts` counts with `gm`.
 */
export const PARSER_REGEXES = {
  percent: /Progress: (\d+\.\d+) /,
  eta: /ETA: (\d\d:\d\d:\d\d)/,
  bytes: /Downloaded: (\S+) MiB/,
  downSpeed: /Download\t- (\S+.) MiB/,
  diskSpeed: /Disk\t- (\S+.) MiB/,
  importError: /ERROR \[IMPORT\]:\t(.*)/,
  refreshResponse: /Failed to refresh the token\s*<Response \[(\d{3})\]>/
} as const

const countOf = (text: string, pattern: RegExp): number =>
  [...text.matchAll(pattern)].length

const countLiteral = (text: string, literal: string): number =>
  text.split(literal).length - 1

/** How many times each regex and marker the nile parsers apply matches `text`, keyed by a stable name. */
export function parserMatchCounts(text: string): Record<string, number> {
  const counts: Record<string, number> = {}
  for (const [name, re] of Object.entries(PARSER_REGEXES)) {
    counts[name] = countOf(text, new RegExp(re.source, 'gm'))
  }
  counts.refreshFailure = countLiteral(text, MARKER_REFRESH_FAILURE)
  counts.noGamesInstalled = countLiteral(text, MARKER_NO_GAMES_INSTALLED)
  counts.librarySyncSuccess = countLiteral(text, MARKER_LIBRARY_SYNC_SUCCESS)
  counts.traceback = countLiteral(text, 'Traceback (most recent call last)')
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
 * Which of the in-memory literals still occur in `text`, by label only (never the value). Used on every byte about
 * to be written: a literal that straddles a chunk boundary, which per-chunk redaction cannot see, shows up here when
 * the pipe text is joined.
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
  if (has(literals.accountHash, 'token')) found.push('accountHash')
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
// The leak-hash scan (T-92.2-06, T-92.2-08)
// ---------------------------------------------------------------------------------------------------------

/**
 * SHA-256 hashes (of the lower-cased value) of the identifiers of the capture machine and its account. Only hashes are
 * ever committed. `nameSha256` holds the hash of each word of the given name.
 */
export interface LeakHashes {
  userIdSha256?: string
  accountHashSha256?: string
  nameSha256?: string[]
}

/** The lower-case SHA-256 of a value, as `leak-hashes.json` stores it. */
const leakHash = (value: string): string =>
  createHash('sha256').update(value.trim().toLowerCase()).digest('hex')

/** The hashes of `literals`; a missing literal leaves its key out. */
export function leakHashesOf(literals: RedactLiterals): LeakHashes {
  const hashes: LeakHashes = {}
  if (literals.userId !== undefined)
    hashes.userIdSha256 = leakHash(literals.userId)
  if (literals.accountHash !== undefined)
    hashes.accountHashSha256 = leakHash(literals.accountHash)
  if (literals.username !== undefined) {
    hashes.nameSha256 = [
      ...new Set(
        literals.username
          .split(/[^A-Za-z0-9]+/)
          .filter((word) => word.length >= 3)
          .map(leakHash)
      )
    ]
  }
  return hashes
}

/** The most `.`/`-`/`_`-separated segments a sub-run spans: an account id is three (`amzn1.account.<id>`). */
const MAX_RUN_SEGMENTS = 8

/**
 * The runs of a text a hash is compared against: every `[A-Za-z0-9._-]` run, and every contiguous sub-run of its
 * alphanumeric segments joined by the separators between them (up to MAX_RUN_SEGMENTS segments; a lone segment from 3
 * characters). So an id glued to a `.`, `-` or `_` (`amzn1.account.X.` at the end of a sentence, `x_amzn1.account.X`)
 * still yields the id itself (92.2 review WR-23).
 */
function candidateRuns(text: string): Set<string> {
  const runs = new Set<string>()
  for (const match of text.matchAll(/[A-Za-z0-9][A-Za-z0-9._-]*/g)) {
    const run = match[0].toLowerCase()
    runs.add(run)
    const parts = [...run.matchAll(/[a-z0-9]+/g)].map((part) => ({
      start: part.index ?? 0,
      end: (part.index ?? 0) + part[0].length
    }))
    parts.forEach((first, at) => {
      parts.slice(at, at + MAX_RUN_SEGMENTS).forEach((last, span) => {
        const sub = run.slice(first.start, last.end)
        if (span > 0 || sub.length >= 3) runs.add(sub)
      })
    })
  }
  return runs
}

/**
 * Which hashed identifiers occur in `text`, by label only. A run of the text whose hash is a known hash is a leak:
 * the account id, the `.enc` file name, or a word of the given name.
 */
export function leakLabelsIn(text: string, hashes: LeakHashes): string[] {
  const known = new Map<string, string>()
  if (hashes.userIdSha256 !== undefined)
    known.set(hashes.userIdSha256, 'account id hash')
  if (hashes.accountHashSha256 !== undefined)
    known.set(hashes.accountHashSha256, 'account hash hash')
  for (const hash of hashes.nameSha256 ?? []) known.set(hash, 'name hash')
  if (known.size === 0) return []
  const found = new Set<string>()
  for (const run of candidateRuns(text)) {
    const label = known.get(leakHash(run))
    if (label !== undefined) found.add(label)
  }
  return [...found].sort()
}

/**
 * The hash scan over a whole tree (`relative path -> text`): `relative path: label` per leak, never a value. The
 * capture tool runs it over the written fixtures; `nileFixtureRedaction.test.ts` runs the same rule in CI.
 */
export function scanForLeaks(
  tree: Readonly<Record<string, string>>,
  hashes: LeakHashes
): string[] {
  const out: string[] = []
  for (const [rel, text] of Object.entries(tree)) {
    for (const label of leakLabelsIn(text, hashes)) out.push(`${rel}: ${label}`)
  }
  return out
}

// ---------------------------------------------------------------------------------------------------------
// OS twins (D-15)
// ---------------------------------------------------------------------------------------------------------

export type TwinOs = 'win32' | 'linux'

/**
 * A path rooted at a placeholder: the placeholder, then characters up to a quote, a line end, a tab, a bracket or a
 * pipe (spaces stay, a path holds `Application Support`).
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
 * directory `arm64/darwin` becomes `x64/<os>`, and on win32 the separators become `\` (`\\` inside a JSON document,
 * which is detected, so the twin still parses). Nothing a parser matches is touched, and the capture tool refuses a
 * twin whose match counts differ.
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
