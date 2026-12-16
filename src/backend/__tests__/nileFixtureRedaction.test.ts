/**
 * The permanent identity and secret scan over every committed `gamelib-nile` fixture (92.2-03, D-05, T-92.2-06).
 *
 * `meta/captureNileTranscripts.ts` redacts a real nile run in memory before it writes anything: the account id, its
 * md5 (the `.enc` file name), the given name, emails, every token, the device client id, code verifier and serial, the
 * home directory and user name, the scratch path and the repo path become fixed placeholders. This test is the check
 * that nothing slipped past it, and the check on any fixture written some other way (92.2-04, -05, -10 and -12's
 * goldens, every later fixture). It walks the WHOLE crate `tests/fixtures` tree, `golden/` as well as `transcripts/`,
 * and fails on:
 *   - a JWT-shaped run or an Amazon token shape (`Atna|`, `Atnr|`, `Atza|`), or an
 *     `access_token`/`refresh_token`/`source_token`/`authorization_code` value that is not the placeholder;
 *   - a `bearer` value that is not a placeholder, or an `authorization` value other than `REDACTED`;
 *   - a `cookie` or `set-cookie` key at all;
 *   - the value of `--code`, `--password`, `--access-token`, `--refresh-token`, `--token`, `--client-id`,
 *     `--code-verifier` or `--serial` that is not a placeholder;
 *   - a `client_id`, `code_verifier` or serial field that is not its placeholder;
 *   - an `amzn1.account.*` id, an email address, a macOS, Linux or Windows home path naming an account;
 *   - a `username`, `given_name` or `display_name` value that is not `<USERNAME>`;
 *   - a run of text whose SHA-256 (lower-cased) is one of `leak-hashes.json`'s hashes: the account id, the `.enc`
 *     file name or a word of the given name (the values are never committed, only their hashes), and a
 *     `leak-hashes.json` that lacks a key;
 *   - a transcript `meta.json` with no `nileVersion`, or whose `label` is neither `real` nor `synthetic`.
 * A failure names the file and the rule, never the value.
 *
 * When the operator hands the test their literal user name, email, account id and `.enc` name through the environment
 * (capture time only, never written to a file), every byte of the tree is searched for them as well.
 *
 * It imports no nile module, so it outlives any change to the capture tool. The scan as a whole is held to a floor,
 * and `golden/` to its own, so a mis-rooted walk cannot pass; later plans only raise them.
 */
import { createHash } from 'crypto'
import {
  existsSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  writeFileSync
} from 'fs'
import { join, relative } from 'path'
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { createFakeHomeProfile } from 'backend/testUtils/fakeHomeProfile'

const FIXTURES_ROOT = join(
  __dirname,
  '..',
  '..',
  '..',
  'src-tauri',
  'crates',
  'gamelib-nile',
  'tests',
  'fixtures'
)

/**
 * The files committed so far, counted from disk at 92.2-06: 502 under `golden/` (92.2-04, -05, -07 and -10: auth,
 * classify, hooks, launch, runner, library and parsers) and, from 92.2-03 and -06, the transcripts: each real case has
 * `chunks.json` and `meta.json` and two twins (6 files per case), plus the transcripts MANIFEST.json, CAPTURE_TITLE.json
 * and the root leak-hashes.json. 16 real cases are committed (`version`, `auth-login-data`, `list-updates-none-installed`,
 * `auth-expired`, `library-sync`, `list-updates`, `install-info`, `library-sync-network-down`, `install`,
 * `install-interrupted`, `install-resumed`, `verify`, `update`, `import`, `launch`, `uninstall`), so the floor is
 * 502 + 16 * 6 + 3 = 601. A half-scanned tree fails. Later plans raise it.
 *
 * 92.2-09 adds `golden/install` (75 case goldens and its MANIFEST) and `golden/setup` (60 case goldens and its MANIFEST),
 * re-derived from the disk count: 601 + 76 + 61 = 738.
 *
 * 92.2-13 adds five transcript-fed `golden/classify` cases (three probe, two library-sync), re-derived from the disk
 * count (`find .../tests/fixtures -type f | wc -l`): 738 + 5 = 743.
 *
 * 92.2-16 adds `golden/auth/deltas.json` and the three delta goldens under `golden/auth/deltas/` (the stale-session login
 * data, the leftover account file on sign-out and the undecryptable-token probe), re-derived from the disk count:
 * 743 + 4 = 747.
 *
 * 92.2-17 adds `golden/library/deltas.json` (the named differences of the Rust library replay), re-derived from the disk
 * count: 747 + 1 = 748.
 *
 * 92.2-19 feeds the real `launch` capture and its twins to the launch: three `launch-real` cases under `golden/launch`,
 * re-derived from the disk count: 748 + 3 = 751. It also adds `golden/launch/deltas.json` (the named differences of the Rust
 * launch replay): 751 + 1 = 752, and `golden/hooks/deltas.json` (the hooks replay's): 752 + 1 = 753.
 *
 * 92.2-18 adds `golden/install/deltas.json` (the named differences of the Rust install replay) and its setup twin
 * `golden/setup/deltas.json`, re-derived from the merged disk count: 753 + 2 = 755.
 *
 * 92.2-20 adds `golden/lifecycle` (34 case goldens, its MANIFEST and its `deltas.json`), re-derived from the disk count:
 * 755 + 36 = 791.
 *
 * 92.3-04 adds golden/facade (14 cases, its MANIFEST and its deltas.json), re-derived from the disk count
 * (`find .../tests/fixtures -type f | wc -l`): 791 + 14 + 2 = 807.
 *
 * 92.3-18 deletes the ten `golden/hooks/refusal--*` goldens (92.2-HANDOFF item 5), lowering the floor by exactly those ten files,
 * re-derived from the disk count: 807 - 10 = 797.
 */
const FILES_FLOOR =
  502 + 16 * 6 + 3 + 76 + 61 + 5 + 4 + 1 + 3 + 1 + 1 + 1 + 1 + 36 + 14 + 2 - 10

/** The files under `golden/` at 92.2-03's start; the carry-forward from 92.2-04 is that this tree is scanned too. */
const GOLDEN_FLOOR = 236

const PLACEHOLDER = /^<[A-Za-z_ ]+>$/
const isPlaceholder = (value: string): boolean => PLACEHOLDER.test(value)
const isTokenPlaceholder = (value: string): boolean =>
  value === '<TOKEN>' || value === ''
/**
 * The device fields (client id, code verifier, serial) are a fresh random value on every `auth --login`, never the
 * operator's, but a real one is still redacted. A hand-built golden (92.2-04's `golden/auth`) carries a value that
 * says what it is: `synthetic-...`. A real client id starts `device:`, a real verifier and serial are bare random
 * runs, so that prefix cannot be a real value.
 */
const isSyntheticValue = (value: string): boolean =>
  /^synthetic-[A-Za-z0-9-]+$/.test(value)
const is = (placeholder: string) => (value: string) =>
  value === placeholder || isSyntheticValue(value)

interface Rule {
  name: string
  /** Matches the text; capture group 1 is the value the rule judges. */
  pattern: RegExp
  /** Whether a captured value is acceptable. */
  ok: (value: string) => boolean
}

// A path segment that follows `/Users/` or `/home/`. A `<` starts a placeholder (`<HOME>`).
const ACCOUNT = `([^/\\\\"'\\s<]+)`
// Not preceded by a word, dot or dash, so a URL path such as `github.com/home/x` is not a home dir.
const NOT_URL = `(?<![\\w.\\-])`
// A JSON key, plain or escaped inside another string (`\\"key\\"`), then its string value.
const field = (names: string): RegExp =>
  new RegExp(
    `\\\\?"(?:${names})\\\\?"\\s*:\\s*\\\\?"((?:[^"\\\\]|\\\\(?!"))*)(?=\\\\?")`,
    'gi'
  )
// A flag's value, up to a space, quote, comma or bracket.
const FLAG_VALUE = `([^\\s'",\\]\\\\]*)`
const flag = (names: string): RegExp =>
  new RegExp(`(?:${names})(?:=|\\s+)${FLAG_VALUE}`, 'g')

/** JSON keys whose value is a secret whatever the service: the redactor turns each into `<TOKEN>` (WR-26). */
const SECRET_FIELDS =
  'token|id_token|session_token|password|passwd|secret|client_secret|signature|sig|api_key|apikey|secret_key|private_key|access_key|access_key_id|secret_access_key|session_key'
/** Query keys whose value is a secret: OAuth codes and tokens, passwords, and signed-URL parts (S3 and CloudFront). */
const SECRET_QUERY =
  'code_challenge|authorization_code|code|token|access_token|refresh_token|password|secret|signature|sig|x-amz-signature|x-amz-credential|x-amz-security-token|awsaccesskeyid|key-pair-id|policy'
/** A run of 32 or more base64/base64url characters standing alone. */
const OPAQUE_RUN =
  /(?<![A-Za-z0-9+/_\-.=%])([A-Za-z0-9+/_-]{32,}={0,2})(?![A-Za-z0-9+/_\-.=%])/g
/**
 * The deny-list of shapes (WR-26): a long run mixing upper case, lower case and digits is an opaque secret. A hex digest
 * (lower case only), a uuid (dashed hex) and a placeholder are not.
 */
const looksOpaque = (value: string): boolean =>
  /[A-Z]/.test(value) && /[a-z]/.test(value) && /[0-9]/.test(value)

const RULES: Rule[] = [
  {
    name: 'JWT-shaped token',
    pattern: /(eyJ[A-Za-z0-9_-]{5,}\.[A-Za-z0-9_-]{5,}\.[A-Za-z0-9_-]*)/g,
    ok: () => false
  },
  {
    name: 'Amazon token',
    pattern: /(\bAt[a-z]{2}\|[A-Za-z0-9_\-=.+/]{12,})/g,
    ok: () => false
  },
  {
    name: 'token field',
    pattern: field(
      'access_token|refresh_token|source_token|authorization_code'
    ),
    ok: isTokenPlaceholder
  },
  {
    name: 'bearer value',
    pattern: /\bbearer\s+([^\s"',\\]+)/gi,
    ok: (value) => value === '<TOKEN>' || value === 'REDACTED'
  },
  {
    name: 'authorization header',
    pattern: field('authorization'),
    ok: (value) => value === 'REDACTED'
  },
  {
    name: 'cookie key',
    // The key alone is the finding: no fixture carries a cookie.
    pattern: /\\?"((?:set-)?cookie)\\?"\s*:/gi,
    ok: () => false
  },
  {
    name: 'sensitive flag value',
    pattern: flag(
      '--code(?!-)|--password|--access-token|--refresh-token|--token'
    ),
    ok: isTokenPlaceholder
  },
  {
    name: 'client id flag value',
    pattern: flag('--client-id'),
    ok: is('<CLIENT_ID>')
  },
  {
    name: 'code verifier flag value',
    pattern: flag('--code-verifier'),
    ok: is('<CODE_VERIFIER>')
  },
  {
    name: 'serial flag value',
    pattern: flag('--serial'),
    ok: is('<SERIAL>')
  },
  {
    name: 'client id field',
    pattern: field('client_id'),
    ok: is('<CLIENT_ID>')
  },
  {
    name: 'code verifier field',
    pattern: field('code_verifier'),
    ok: is('<CODE_VERIFIER>')
  },
  {
    name: 'serial field',
    pattern: field('serial|device_serial|device_serial_number'),
    ok: is('<SERIAL>')
  },
  {
    name: 'account id',
    pattern: /\b(amzn1\.account\.[A-Za-z0-9]+)/gi,
    ok: () => false
  },
  {
    name: 'email address',
    pattern: /([A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,})/g,
    ok: () => false
  },
  {
    name: 'macOS home path',
    pattern: new RegExp(`${NOT_URL}/Users/${ACCOUNT}`, 'g'),
    ok: isPlaceholder
  },
  {
    name: 'Linux home path',
    pattern: new RegExp(`${NOT_URL}/home/${ACCOUNT}`, 'g'),
    ok: isPlaceholder
  },
  {
    name: 'Windows home path',
    // `C:\Users\x` as raw text, or `C:\\Users\\x` as JSON-escaped text, or with forward slashes.
    pattern: new RegExp(
      `[A-Za-z]:(?:\\\\\\\\|\\\\|/)Users(?:\\\\\\\\|\\\\|/)${ACCOUNT}`,
      'gi'
    ),
    ok: isPlaceholder
  },
  {
    name: 'username field',
    pattern: field('username|given_name|display_name'),
    ok: is('<USERNAME>')
  },
  // WR-26: the secrets outside nile's own vocabulary, so a miss in the redactor is still caught here.
  {
    name: 'secret field',
    pattern: field(SECRET_FIELDS),
    ok: isTokenPlaceholder
  },
  {
    // Four digits or more: the redaction counts in every meta.json (`"serial": 0`) are not a value.
    name: 'secret field with a non-string value',
    pattern: new RegExp(
      `\\\\?"(?:${SECRET_FIELDS}|serial|device_serial|device_serial_number|client_id|code_verifier)\\\\?"\\s*:\\s*(-?\\d{4,}[\\d.eE+-]*)`,
      'gi'
    ),
    ok: () => false
  },
  {
    name: 'secret query value',
    pattern: new RegExp(
      `[?&](?:openid\\.oa2\\.)?(?:${SECRET_QUERY})=([^&\\s"'#\\\\]*)`,
      'gi'
    ),
    ok: isTokenPlaceholder
  },
  {
    name: 'client id query value',
    pattern: /[?&](?:openid\.oa2\.)?client_id=([^&\s"'#\\]*)/gi,
    ok: is('<CLIENT_ID>')
  },
  {
    name: 'code verifier query value',
    pattern: /[?&](?:openid\.oa2\.)?code_verifier=([^&\s"'#\\]*)/gi,
    ok: is('<CODE_VERIFIER>')
  },
  {
    name: 'serial query value',
    pattern: /[?&](?:openid\.oa2\.)?(?:device_)?serial=([^&\s"'#\\]*)/gi,
    ok: is('<SERIAL>')
  },
  {
    name: 'password assignment',
    // Not after a dash: `--password` is the sensitive-flag rule's.
    pattern: /(?<!-)\b(?:password|passwd|secret)(?:=|:(?!\s))([^\s"',&]*)/gi,
    ok: isTokenPlaceholder
  },
  {
    name: 'opaque secret-shaped run',
    pattern: OPAQUE_RUN,
    ok: (value) => !looksOpaque(value)
  }
]

const sha256 = (text: string): string =>
  createHash('sha256').update(text).digest('hex')

/** The lower-case hash a `leak-hashes.json` stores for a value. */
const leakHash = (value: string): string => sha256(value.trim().toLowerCase())

interface LeakHashes {
  userIdSha256?: string
  accountHashSha256?: string
  nameSha256?: string[]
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

/** The names of the rules `text` breaks. Never returns a value. */
function findViolations(text: string, hashes?: LeakHashes): string[] {
  const broken: string[] = []
  for (const rule of RULES) {
    for (const match of text.matchAll(rule.pattern)) {
      if (!rule.ok(match[1] ?? '')) {
        broken.push(rule.name)
        break
      }
    }
  }
  const known = new Map<string, string>()
  if (hashes?.userIdSha256 !== undefined)
    known.set(hashes.userIdSha256, 'account id hash')
  if (hashes?.accountHashSha256 !== undefined)
    known.set(hashes.accountHashSha256, 'account hash hash')
  for (const hash of hashes?.nameSha256 ?? []) known.set(hash, 'name hash')
  if (known.size > 0) {
    const found = new Set<string>()
    for (const run of candidateRuns(text)) {
      const label = known.get(leakHash(run))
      if (label !== undefined) found.add(label)
    }
    broken.push(...[...found].sort())
  }
  return broken
}

/** The names of the rules a `leak-hashes.json` body breaks. */
function findHashFileViolations(text: string | undefined): string[] {
  if (text === undefined) return ['leak-hashes.json is missing']
  let parsed: Record<string, unknown>
  try {
    parsed = JSON.parse(text) as Record<string, unknown>
  } catch {
    return ['leak-hashes.json is not JSON']
  }
  const broken: string[] = []
  for (const key of ['userIdSha256', 'accountHashSha256']) {
    const value = parsed[key]
    if (typeof value !== 'string' || !/^[0-9a-f]{64}$/.test(value))
      broken.push(`leak-hashes.json missing ${key}`)
  }
  const names = parsed.nameSha256
  if (
    !Array.isArray(names) ||
    names.length === 0 ||
    !names.every(
      (name) => typeof name === 'string' && /^[0-9a-f]{64}$/.test(name)
    )
  )
    broken.push('leak-hashes.json missing nameSha256')
  return broken
}

/** The names of the rules a transcript `meta.json` body breaks. */
function findMetaViolations(text: string): string[] {
  let meta: Record<string, unknown>
  try {
    meta = JSON.parse(text) as Record<string, unknown>
  } catch {
    return ['meta.json is not JSON']
  }
  const broken: string[] = []
  if (typeof meta.nileVersion !== 'string' || meta.nileVersion === '')
    broken.push('meta.json missing nileVersion')
  if (meta.label !== 'real' && meta.label !== 'synthetic')
    broken.push('meta.json label is neither real nor synthetic')
  return broken
}

function walk(dir: string): string[] {
  const out: string[] = []
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = join(dir, entry.name)
    if (entry.isDirectory()) out.push(...walk(full))
    else out.push(full)
  }
  return out
}

const hashFileOf = (root: string): string | undefined => {
  const path = join(root, 'leak-hashes.json')
  return existsSync(path) ? readFileSync(path, 'utf8') : undefined
}

const hashesOf = (root: string): LeakHashes | undefined => {
  const text = hashFileOf(root)
  if (text === undefined) return undefined
  try {
    return JSON.parse(text) as LeakHashes
  } catch {
    return undefined
  }
}

/** A transcript case's own `meta.json`: `transcripts/<case>/meta.json`. */
const isTranscriptMeta = (rel: string): boolean =>
  /^transcripts\/[^/]+\/meta\.json$/.test(rel)

/** Every `rel/path: rule` under `root`; a root that does not exist yields no files. */
function scanTree(
  root: string,
  options: { requireHashFile?: boolean } = {}
): { files: string[]; offenders: string[] } {
  let files: string[]
  try {
    files = walk(root)
  } catch {
    return { files: [], offenders: [] }
  }
  const hashes = hashesOf(root)
  const offenders: string[] = []
  if (options.requireHashFile === true) {
    for (const rule of findHashFileViolations(hashFileOf(root))) {
      offenders.push(`leak-hashes.json: ${rule}`)
    }
  }
  const rels: string[] = []
  for (const file of files) {
    const rel = relative(root, file).split('\\').join('/')
    rels.push(rel)
    const text = readFileSync(file, 'utf8')
    for (const rule of findViolations(text, hashes)) {
      offenders.push(`${rel}: ${rule}`)
    }
    if (isTranscriptMeta(rel)) {
      for (const rule of findMetaViolations(text)) {
        offenders.push(`${rel}: ${rule}`)
      }
    }
  }
  return { files: rels, offenders }
}

interface LiteralToScan {
  /** What a finding calls the value; never the value. */
  label: string
  value: string
}

const escapeRegExp = (text: string): string =>
  text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')

/** The literals the environment supplied; unset or blank ones are absent. */
function literalsFromEnv(env: NodeJS.ProcessEnv): LiteralToScan[] {
  const pairs: [string, string | undefined][] = [
    ['user name', env.GAMELIB_NILE_LEAK_USERNAME],
    ['email', env.GAMELIB_NILE_LEAK_EMAIL],
    ['account id', env.GAMELIB_NILE_LEAK_USER_ID],
    ['account hash', env.GAMELIB_NILE_LEAK_ACCOUNT_HASH]
  ]
  return pairs
    .filter(([, value]) => value !== undefined && value.trim().length > 0)
    .map(([label, value]) => ({ label, value: (value ?? '').trim() }))
}

/** Every `rel/path: label` under `root` whose bytes contain a literal, as itself or percent-encoded. */
function scanForLiterals(
  root: string,
  literals: readonly LiteralToScan[]
): { files: number; findings: string[] } {
  let files: string[]
  try {
    files = walk(root)
  } catch {
    return { files: 0, findings: [] }
  }
  const patterns = literals.map(({ label, value }) => {
    const encoded = encodeURIComponent(value)
    const alternatives = [...new Set([value, encoded])]
      .map(escapeRegExp)
      .join('|')
    return {
      label,
      pattern: new RegExp(
        `(?<![A-Za-z0-9])(?:${alternatives})(?![A-Za-z0-9])`,
        'i'
      )
    }
  })
  const findings: string[] = []
  for (const file of files) {
    const text = readFileSync(file, 'utf8')
    const rel = relative(root, file).split('\\').join('/')
    for (const { label, pattern } of patterns) {
      if (pattern.test(text)) findings.push(`${rel}: ${label}`)
    }
  }
  return { files: files.length, findings }
}

/** A planted file and its clean twin, written into a fresh profile's tree, scanned, and reported by rule name. */
function plantedScan(
  name: string,
  violation: string,
  clean: string,
  hashes?: LeakHashes
): { planted: string[]; cleanTwin: string[]; leaked: boolean } {
  const profile = createFakeHomeProfile({ prefix: 'gamelib-redaction-' })
  try {
    const root = join(profile.root, 'fixtures')
    mkdirSync(join(root, 'transcripts'), { recursive: true })
    if (hashes !== undefined) {
      writeFileSync(join(root, 'leak-hashes.json'), JSON.stringify(hashes))
    }
    writeFileSync(join(root, 'transcripts', `${name}-bad.json`), violation)
    writeFileSync(join(root, 'transcripts', `${name}-ok.json`), clean)
    const { offenders } = scanTree(root)
    const offenderText = offenders.join()
    return {
      planted: offenders
        .filter((o) => o.startsWith(`transcripts/${name}-bad.json: `))
        .map((o) => o.slice(`transcripts/${name}-bad.json: `.length)),
      cleanTwin: offenders.filter((o) =>
        o.startsWith(`transcripts/${name}-ok.json: `)
      ),
      // The report must name the rule and never the planted value.
      leaked: violation.length > 0 && offenderText.includes(violation)
    }
  } finally {
    profile.dispose()
  }
}

describe('Phase 92.2 nile fixture redaction scan', () => {
  it('no committed nile fixture carries a secret or an identity', () => {
    const { files, offenders } = scanTree(FIXTURES_ROOT, {
      requireHashFile: true
    })
    assertAtOrAboveFloor(
      'Phase 92.2 nile fixtures scanned',
      files.length,
      FILES_FLOOR
    )
    expect(offenders).toEqual([])
  })

  it('scans golden/ as well as transcripts/', () => {
    const { files } = scanTree(FIXTURES_ROOT)
    const golden = files.filter((rel) => rel.startsWith('golden/')).length
    const transcripts = files.filter((rel) =>
      rel.startsWith('transcripts/')
    ).length
    assertAtOrAboveFloor(
      'Phase 92.2 nile golden fixtures scanned',
      golden,
      GOLDEN_FLOOR
    )
    assertAtOrAboveFloor(
      'Phase 92.2 nile transcript fixtures scanned',
      transcripts,
      1
    )
  })

  it('the leak-hashes file carries the three hash keys and no value', () => {
    const text = hashFileOf(FIXTURES_ROOT)
    expect(findHashFileViolations(text)).toEqual([])
    // Hashes only: every value is a 64-digit hex string.
    const flat = JSON.stringify(JSON.parse(text ?? '{}')).replace(
      /[0-9a-f]{64}/g,
      ''
    )
    expect(flat).toMatch(/^[{}[\]":,A-Za-z0-9]*$/)
    expect(flat).not.toMatch(/amzn1|@/)
  })

  it('holds neither the user name, the email, the id nor the account hash, when the environment supplies them', () => {
    const literals = literalsFromEnv(process.env)
    if (literals.length === 0) {
      // stderr, not `console`, so a passing run prints no jest console block.
      process.stderr.write(
        'nileFixtureRedaction: the user name, email, account id and account hash literals are not supplied, so only the pattern and hash rules ran\n'
      )
      return
    }
    // A literal scan over nothing would pass for the wrong reason.
    const { files, findings } = scanForLiterals(FIXTURES_ROOT, literals)
    expect(files).toBeGreaterThan(0)
    expect(findings).toEqual([])
  })

  it('an empty fixture tree fails the floor', () => {
    expect(() =>
      assertAtOrAboveFloor('Phase 92.2 nile fixtures scanned', 0, FILES_FLOOR)
    ).toThrow(/below the floor/)
  })

  describe('self-test: each rule fails on a planted value and passes on its clean twin', () => {
    it('self-test: a planted JWT or Amazon token fails, a placeholder does not', () => {
      const jwt = plantedScan(
        'jwt',
        'a=eyJhbGciOi.eyJzdWIiOi.c2ln',
        'a=<TOKEN>'
      )
      expect(jwt.planted).toEqual(['JWT-shaped token'])
      expect(jwt.cleanTwin).toEqual([])
      expect(jwt.leaked).toBe(false)
      const amazon = plantedScan(
        'amazon',
        'token Atna|EwICIAbcdefghijklmnop1234',
        'token <TOKEN>'
      )
      expect(amazon.planted).toEqual(['Amazon token'])
      expect(amazon.cleanTwin).toEqual([])
    })

    it('self-test: a planted token field fails, the placeholder does not', () => {
      for (const name of [
        'access_token',
        'refresh_token',
        'source_token',
        'authorization_code'
      ]) {
        const out = plantedScan(
          name,
          `{"${name}": "abc"}`,
          `{"${name}": "<TOKEN>"}`
        )
        expect(out.planted).toEqual(['token field'])
        expect(out.cleanTwin).toEqual([])
      }
      expect(findViolations('\\"refresh_token\\": \\"abc\\"')).toEqual([
        'token field'
      ])
    })

    it('self-test: a planted bearer value fails, a placeholder does not', () => {
      const out = plantedScan('bearer', 'bearer abc123', 'bearer <TOKEN>')
      expect(out.planted).toEqual(['bearer value'])
      expect(out.cleanTwin).toEqual([])
      expect(findViolations('Bearer REDACTED')).toEqual([])
    })

    it('self-test: an authorization other than REDACTED fails', () => {
      const out = plantedScan(
        'auth-header',
        '{"Authorization": "bearer <TOKEN>"}',
        '{"Authorization": "REDACTED"}'
      )
      expect(out.planted).toEqual(['authorization header'])
      expect(out.cleanTwin).toEqual([])
    })

    it('self-test: a cookie key fails whatever its value, its absence passes', () => {
      const out = plantedScan(
        'cookie',
        '{"headers": {"cookie": "REDACTED"}}',
        '{"headers": {"content-type": "application/json"}}'
      )
      expect(out.planted).toEqual(['cookie key'])
      expect(out.cleanTwin).toEqual([])
      expect(findViolations('{"set-cookie": ""}')).toEqual(['cookie key'])
    })

    it('self-test: a planted sensitive-flag value fails, the placeholders do not', () => {
      const out = plantedScan('flag', '--code abc123', '--code <TOKEN>')
      expect(out.planted).toEqual(['sensitive flag value'])
      expect(out.cleanTwin).toEqual([])
      for (const name of [
        '--password',
        '--access-token',
        '--refresh-token',
        '--token'
      ]) {
        expect(findViolations(`${name}=hunter2`)).toEqual([
          'sensitive flag value'
        ])
        expect(findViolations(`${name}=<TOKEN>`)).toEqual([])
      }
      // `--code-verifier` is its own rule and is not read as `--code`.
      expect(findViolations('--code-verifier=<CODE_VERIFIER>')).toEqual([])
      expect(findViolations('--code-verifier=vv')).toEqual([
        'code verifier flag value'
      ])
      expect(findViolations('--client-id cid')).toEqual([
        'client id flag value'
      ])
      expect(findViolations('--client-id <CLIENT_ID>')).toEqual([])
      expect(findViolations('--serial s1')).toEqual(['serial flag value'])
      expect(findViolations('--serial <SERIAL>')).toEqual([])
    })

    it('self-test: a planted client id, code verifier or serial field fails, the placeholders do not', () => {
      expect(findViolations('{"client_id": "device:abc"}')).toEqual([
        'client id field'
      ])
      expect(findViolations('{"client_id": "<CLIENT_ID>"}')).toEqual([])
      // A hand-built golden says what it is; a real `device:` client id never starts `synthetic-`.
      expect(findViolations('{"client_id": "synthetic-client-0001"}')).toEqual(
        []
      )
      expect(findViolations('{"client_id": "device:synthetic-x"}')).toEqual([
        'client id field'
      ])
      expect(findViolations('{"code_verifier": "vvv"}')).toEqual([
        'code verifier field'
      ])
      expect(findViolations('{"code_verifier": "<CODE_VERIFIER>"}')).toEqual([])
      for (const name of ['serial', 'device_serial', 'device_serial_number']) {
        expect(findViolations(`{"${name}": "SER1"}`)).toEqual(['serial field'])
        expect(findViolations(`{"${name}": "<SERIAL>"}`)).toEqual([])
      }
    })

    it("self-test: a secret outside nile's vocabulary fails, its placeholder does not (WR-26)", () => {
      // The review's probes, each a miss of the old vocabulary.
      expect(findViolations('{"token": "secretvalue"}')).toEqual([
        'secret field'
      ])
      expect(findViolations('{"token": "<TOKEN>"}')).toEqual([])
      expect(findViolations('{"client_secret": "abc"}')).toEqual([
        'secret field'
      ])
      expect(findViolations('login password=hunter2 ok')).toEqual([
        'password assignment'
      ])
      expect(findViolations('login password=<TOKEN> ok')).toEqual([])
      expect(
        findViolations(
          'https://www.amazon.com/ap/signin?openid.oa2.device_serial=SER1&x=1'
        )
      ).toEqual(['serial query value'])
      expect(
        findViolations(
          'https://www.amazon.com/ap/signin?openid.oa2.device_serial=<SERIAL>&x=1'
        )
      ).toEqual([])
      expect(findViolations('{"serial": 12345}')).toEqual([
        'secret field with a non-string value'
      ])
      // The redaction counts every meta.json carries are not a value.
      expect(findViolations('{"serial": 0, "token": 3}')).toEqual([])
      // Signed URLs.
      expect(
        findViolations(
          'https://cdn.example/x?X-Amz-Credential=AKIA1&X-Amz-Signature=deadbeef'
        )
      ).toEqual(['secret query value'])
      expect(
        findViolations('https://cdn.example/x?Signature=<TOKEN>&Key-Pair-Id=')
      ).toEqual([])
      expect(
        findViolations('https://cdn.example/x?AWSAccessKeyId=AKIA1')
      ).toEqual(['secret query value'])
      // The shape deny-list: a long mixed-case run is opaque; a hex digest, a uuid and a placeholder are not.
      expect(
        findViolations('value Zx9Qk2Lm8Vb4Np7Rt1Ws6Yh3Jd5Gf0Ac2Xe end')
      ).toEqual(['opaque secret-shaped run'])
      expect(
        findViolations(
          'sha 0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef'
        )
      ).toEqual([])
      expect(
        findViolations('id 1d092246-e48f-40f6-83fd-924af905ca9b end')
      ).toEqual([])
    })

    it('self-test: a planted account id fails, a product id and a placeholder do not', () => {
      const out = plantedScan(
        'account',
        'id amzn1.account.AFSOMEID123',
        'id <ACCOUNT_ID> amzn1.adg.product.1234-abcd'
      )
      expect(out.planted).toEqual(['account id'])
      expect(out.cleanTwin).toEqual([])
    })

    it('self-test: a planted email fails, the placeholder does not', () => {
      const out = plantedScan(
        'email',
        'mail someone@example.test',
        'mail <EMAIL>'
      )
      expect(out.planted).toEqual(['email address'])
      expect(out.cleanTwin).toEqual([])
    })

    it('self-test: a planted /Users/<name> path fails, a placeholder does not', () => {
      const out = plantedScan(
        'mac',
        '"/Users/alice/Library/x"',
        '"<HOME>/Library/x"'
      )
      expect(out.planted).toEqual(['macOS home path'])
      expect(out.cleanTwin).toEqual([])
    })

    it('self-test: a planted /home/<name> path fails, a URL path does not', () => {
      const out = plantedScan(
        'linux',
        '"/home/bob/.config"',
        '"https://example.test/home/x"'
      )
      expect(out.planted).toEqual(['Linux home path'])
      expect(out.cleanTwin).toEqual([])
    })

    it('self-test: a planted C:\\Users\\<name> path fails raw and JSON-escaped, a placeholder does not', () => {
      const out = plantedScan(
        'win',
        '"C:\\\\Users\\\\carol\\\\AppData"',
        '"<HOME>\\\\AppData"'
      )
      expect(out.planted).toEqual(['Windows home path'])
      expect(out.cleanTwin).toEqual([])
      expect(findViolations('C:\\Users\\carol\\AppData')).toEqual([
        'Windows home path'
      ])
    })

    it('self-test: a planted username value fails, the placeholder does not', () => {
      for (const name of ['username', 'given_name', 'display_name']) {
        const out = plantedScan(
          name,
          `{"${name}": "Some Person"}`,
          `{"${name}": "<USERNAME>"}`
        )
        expect(out.planted).toEqual(['username field'])
        expect(out.cleanTwin).toEqual([])
      }
    })

    it('self-test: a run whose hash is a leak hash fails, any other does not, and the report names no value', () => {
      const userId = 'amzn1.account.AFPLANTEDID123'
      const accountHash = 'fedcba9876543210fedcba9876543210'
      const hashes: LeakHashes = {
        userIdSha256: leakHash(userId),
        accountHashSha256: leakHash(accountHash),
        nameSha256: [leakHash('Plantgamer')]
      }
      // The account id is also an `account id` rule break; the hash rule is what names it when the shape differs.
      const viaHash = plantedScan(
        'uid',
        `id ${accountHash} done`,
        'id 0123456789abcdef0123456789abcdef done',
        hashes
      )
      expect(viaHash.planted).toEqual(['account hash hash'])
      expect(viaHash.cleanTwin).toEqual([])
      expect(viaHash.leaked).toBe(false)
      expect(findViolations(`hi PLANTGAMER!`, hashes)).toEqual(['name hash'])
      expect(findViolations('hi <USERNAME>!', hashes)).toEqual([])
      expect(findViolations(`file ${accountHash}.enc`, hashes)).toEqual([
        'account hash hash'
      ])
      // Not a run on its own: the hash with letters glued on.
      expect(findViolations(`id ${accountHash}zz`, hashes)).toEqual([])
      // Glued to a separator it is still a run (WR-23): the id at the end of a sentence, under a prefix, before a suffix.
      expect(findViolations(`hash ${accountHash}.`, hashes)).toEqual([
        'account hash hash'
      ])
      expect(findViolations(`x_${accountHash}-y`, hashes)).toEqual([
        'account hash hash'
      ])
      expect(findViolations(`by plantgamer_2.`, hashes)).toEqual(['name hash'])
      expect(findViolations(`x_${userId}.`, hashes)).toContain(
        'account id hash'
      )
      expect(findViolations(`id ${accountHash}`)).toEqual([])
    })

    it('self-test: a leak-hashes file that lacks a key, or is missing, fails', () => {
      const good = {
        userIdSha256: sha256('1'),
        accountHashSha256: sha256('2'),
        nameSha256: [sha256('3')]
      }
      expect(findHashFileViolations(JSON.stringify(good))).toEqual([])
      expect(
        findHashFileViolations(
          JSON.stringify({ ...good, accountHashSha256: undefined })
        )
      ).toEqual(['leak-hashes.json missing accountHashSha256'])
      expect(
        findHashFileViolations(JSON.stringify({ ...good, nameSha256: [] }))
      ).toEqual(['leak-hashes.json missing nameSha256'])
      expect(findHashFileViolations('{}')).toEqual([
        'leak-hashes.json missing userIdSha256',
        'leak-hashes.json missing accountHashSha256',
        'leak-hashes.json missing nameSha256'
      ])
      expect(findHashFileViolations(undefined)).toEqual([
        'leak-hashes.json is missing'
      ])
      expect(findHashFileViolations('nope')).toEqual([
        'leak-hashes.json is not JSON'
      ])
      const profile = createFakeHomeProfile({ prefix: 'gamelib-redaction-' })
      try {
        const root = join(profile.root, 'fixtures')
        mkdirSync(root, { recursive: true })
        writeFileSync(join(root, 'x.json'), 'clean')
        expect(scanTree(root, { requireHashFile: true }).offenders).toEqual([
          'leak-hashes.json: leak-hashes.json is missing'
        ])
      } finally {
        profile.dispose()
      }
    })

    it('self-test: a transcript meta.json without nileVersion, or with another label, fails', () => {
      expect(
        findMetaViolations('{"nileVersion":"1.2.0","label":"real"}')
      ).toEqual([])
      expect(
        findMetaViolations('{"nileVersion":"1.2.0","label":"synthetic"}')
      ).toEqual([])
      expect(findMetaViolations('{"label":"real"}')).toEqual([
        'meta.json missing nileVersion'
      ])
      expect(
        findMetaViolations('{"nileVersion":"1.2.0","label":"hand-made"}')
      ).toEqual(['meta.json label is neither real nor synthetic'])
      expect(findMetaViolations('not json')).toEqual(['meta.json is not JSON'])
      const profile = createFakeHomeProfile({ prefix: 'gamelib-redaction-' })
      try {
        const root = join(profile.root, 'fixtures')
        mkdirSync(join(root, 'transcripts', 'c'), { recursive: true })
        mkdirSync(join(root, 'transcripts', 'd'), { recursive: true })
        writeFileSync(
          join(root, 'transcripts', 'c', 'meta.json'),
          '{"label":"real"}'
        )
        writeFileSync(
          join(root, 'transcripts', 'd', 'meta.json'),
          '{"nileVersion":"1.2.0","label":"real"}'
        )
        expect(scanTree(root).offenders).toEqual([
          'transcripts/c/meta.json: meta.json missing nileVersion'
        ])
      } finally {
        profile.dispose()
      }
    })

    it('self-test: a planted user name, email or id in a walked tree is found and named without its value', () => {
      const profile = createFakeHomeProfile({ prefix: 'gamelib-redaction-' })
      try {
        const root = join(profile.root, 'fixtures')
        mkdirSync(join(root, 't'), { recursive: true })
        writeFileSync(join(root, 't', 'a.json'), '"Welcome, Some Person"')
        writeFileSync(
          join(root, 't', 'b.json'),
          '"/u/some.person%40mail.test/x"'
        )
        writeFileSync(join(root, 't', 'c.json'), 'clean')
        const literals = literalsFromEnv({
          GAMELIB_NILE_LEAK_USERNAME: 'Some Person',
          GAMELIB_NILE_LEAK_EMAIL: 'some.person@mail.test'
        })
        const { files, findings } = scanForLiterals(root, literals)
        expect(files).toBe(3)
        expect(findings.sort()).toEqual([
          't/a.json: user name',
          't/b.json: email'
        ])
        expect(findings.join()).not.toContain('Some Person')
        expect(literalsFromEnv({ GAMELIB_NILE_LEAK_EMAIL: '  ' })).toEqual([])
      } finally {
        profile.dispose()
      }
    })

    it('a missing fixture root scans nothing instead of throwing', () => {
      expect(scanTree(join(FIXTURES_ROOT, 'no-such-dir'))).toEqual({
        files: [],
        offenders: []
      })
    })
  })
})
