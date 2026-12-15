/**
 * The permanent identity and secret scan over every committed `gamelib-gog` fixture (92-05, D-05, T-92-17).
 *
 * `meta/captureGogTranscripts.ts` redacts a real gogdl run in memory before it writes anything: the user id,
 * Galaxy id, user name, emails, every token and session id, the home directory and user name, the scratch path
 * and the repo path become fixed placeholders. This test is the check that nothing slipped past it, and the check
 * on any fixture written some other way (the recorded library exchanges, 92-06's goldens, every later fixture).
 * It walks the WHOLE crate `tests/fixtures` tree and fails on:
 *   - a JWT-shaped run, or an `access_token`/`refresh_token`/`session_id`/`certificate` value that is not the
 *     placeholder;
 *   - a `Bearer` value that is not a placeholder, or an `authorization` value other than `REDACTED`;
 *   - a `cookie` or `set-cookie` key at all;
 *   - the value of `--code`, `--password`, `--access-token`, `--refresh-token` or `--token` that is not a
 *     placeholder;
 *   - an email address;
 *   - a macOS, Linux or Windows home path naming an account;
 *   - a `username` value that is not `<USERNAME>`;
 *   - an 8+ digit run whose sha256 equals `leak-hashes.json` `userIdSha256` or `galaxyUserIdSha256` (the ids are
 *     never committed, only their hashes), and a `leak-hashes.json` that lacks either key;
 *   - a transcript `meta.json` with no `gogdlVersion`, or whose `source` is neither `real` nor `synthetic`.
 * A failure names the file and the rule, never the value.
 *
 * When the operator hands the test their literal user name, email and ids through the environment (capture time
 * only, never written to a file), every byte of the tree is searched for them as well.
 *
 * It imports no gog module, so it outlives the 92.1 deletion of the TypeScript. The scan as a whole is held to a
 * floor; later plans only raise it.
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
  'gamelib-gog',
  'tests',
  'fixtures'
)

/**
 * The files committed so far: 30 transcript cases (10 real, each with a `--win32` and a `--linux` twin; chunks.json
 * and meta.json each: 60), the transcripts MANIFEST.json, leak-hashes.json, the five files of the recorded
 * `library-refresh` case (exchanges.json, three bodies, meta.json) and 92-06's 34 `golden/runner` files: 101 at 92-05.
 * 92-06 and 92-08 .. 92-10 then added their goldens (336 files at 92-07's start), and 92-07 adds `CAPTURE_TITLE.json` and
 * the three `install-capture-title` cases (6 files): 343 in all. The rest of 92-07's lifecycle adds nine more real or
 * synthetic cases with their twins (54 files), `recorded/real/builds-capture-title` (2 files) and
 * `layouts/uninstall-capture-title.json`: 401 in all. 92-11 adds the `golden/parsers` (105 cases), `golden/elevation` (11) and
 * `golden/install` (72) goldens with their manifests and `deltas.json`: 595 in all. 92-12 adds `golden/saves` and
 * `golden/presence_playtime` with their manifests and `deltas.json`: 598 after its tracer, 658 with the whole of `golden/saves` (61 cases) and 725 with `golden/presence_playtime` (65 cases), the
 * measured tree. A half-scanned
 * tree fails. Later plans raise it.
 */
const FILES_FLOOR = 725

const PLACEHOLDER = /^<[A-Za-z_ ]+>$/
const isPlaceholder = (value: string): boolean => PLACEHOLDER.test(value)
const isTokenPlaceholder = (value: string): boolean =>
  value === '<TOKEN>' || value === ''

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

const RULES: Rule[] = [
  {
    name: 'JWT-shaped token',
    pattern: /(eyJ[A-Za-z0-9_-]{5,}\.[A-Za-z0-9_-]{5,}\.[A-Za-z0-9_-]*)/g,
    ok: () => false
  },
  {
    name: 'token field',
    pattern: field('access_token|refresh_token|session_id|certificate'),
    ok: isTokenPlaceholder
  },
  {
    name: 'bearer value',
    pattern: /\bBearer\s+([^\s"',\\]+)/gi,
    ok: (value) => value === '<TOKEN>' || value === 'REDACTED'
  },
  {
    name: 'authorization header',
    pattern: field('authorization'),
    ok: (value) => value === 'REDACTED'
  },
  {
    name: 'cookie key',
    // The key alone is the finding: the recorder drops cookies, so none may be present.
    pattern: /\\?"((?:set-)?cookie)\\?"\s*:/gi,
    ok: () => false
  },
  {
    name: 'sensitive flag value',
    pattern: new RegExp(
      `--(?:code|password|access-token|refresh-token|token)(?:=|\\s+)${FLAG_VALUE}`,
      'g'
    ),
    ok: isTokenPlaceholder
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
    pattern: field('username'),
    ok: (value) => value === '<USERNAME>'
  }
]

const sha256 = (text: string): string =>
  createHash('sha256').update(text).digest('hex')

interface LeakHashes {
  userIdSha256?: string
  galaxyUserIdSha256?: string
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
  const known = [hashes?.userIdSha256, hashes?.galaxyUserIdSha256].filter(
    (hash): hash is string => typeof hash === 'string'
  )
  if (known.length > 0) {
    for (const match of text.matchAll(/(?<![0-9])[0-9]{8,}(?![0-9])/g)) {
      if (known.includes(sha256(match[0]))) {
        broken.push('user id hash')
        break
      }
    }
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
  for (const key of ['userIdSha256', 'galaxyUserIdSha256']) {
    const value = parsed[key]
    if (typeof value !== 'string' || !/^[0-9a-f]{64}$/.test(value))
      broken.push(`leak-hashes.json missing ${key}`)
  }
  return broken
}

/** The names of the rules a transcript `meta.json` body breaks. */
function findMetaViolations(
  text: string,
  options: { needsGogdlVersion?: boolean } = {}
): string[] {
  const needsGogdlVersion = options.needsGogdlVersion ?? true
  let meta: Record<string, unknown>
  try {
    meta = JSON.parse(text) as Record<string, unknown>
  } catch {
    return ['meta.json is not JSON']
  }
  const broken: string[] = []
  if (
    needsGogdlVersion &&
    (typeof meta.gogdlVersion !== 'string' || meta.gogdlVersion === '')
  )
    broken.push('meta.json missing gogdlVersion')
  if (meta.source !== 'real' && meta.source !== 'synthetic')
    broken.push('meta.json source is neither real nor synthetic')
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

/** A recorded exchange case's `meta.json`: `recorded/<kind>/<case>/meta.json`. */
const isRecordedMeta = (rel: string): boolean =>
  /^recorded\/[^/]+\/[^/]+\/meta\.json$/.test(rel)

/** Every `rel/path: rule` under `root`; a root that does not exist yields no files. */
function scanTree(
  root: string,
  options: { requireHashFile?: boolean } = {}
): { files: number; offenders: string[] } {
  let files: string[]
  try {
    files = walk(root)
  } catch {
    return { files: 0, offenders: [] }
  }
  const hashes = hashesOf(root)
  const offenders: string[] = []
  if (options.requireHashFile === true) {
    for (const rule of findHashFileViolations(hashFileOf(root))) {
      offenders.push(`leak-hashes.json: ${rule}`)
    }
  }
  for (const file of files) {
    const rel = relative(root, file).split('\\').join('/')
    const text = readFileSync(file, 'utf8')
    for (const rule of findViolations(text, hashes)) {
      offenders.push(`${rel}: ${rule}`)
    }
    if (isTranscriptMeta(rel)) {
      for (const rule of findMetaViolations(text)) {
        offenders.push(`${rel}: ${rule}`)
      }
    }
    if (isRecordedMeta(rel)) {
      for (const rule of findMetaViolations(text, {
        needsGogdlVersion: false
      })) {
        offenders.push(`${rel}: ${rule}`)
      }
    }
  }
  return { files: files.length, offenders }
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
    ['user name', env.GAMELIB_GOG_LEAK_USERNAME],
    ['email', env.GAMELIB_GOG_LEAK_EMAIL],
    ['user id', env.GAMELIB_GOG_LEAK_USER_ID],
    ['galaxy id', env.GAMELIB_GOG_LEAK_GALAXY_USER_ID]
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

describe('Phase 92 gog fixture redaction scan', () => {
  it('no committed gog fixture carries a secret or an identity', () => {
    const { files, offenders } = scanTree(FIXTURES_ROOT, {
      requireHashFile: true
    })
    assertAtOrAboveFloor('Phase 92 gog fixtures scanned', files, FILES_FLOOR)
    expect(offenders).toEqual([])
  })

  it('the leak-hashes file carries both SHA-256 keys and no id', () => {
    expect(findHashFileViolations(hashFileOf(FIXTURES_ROOT))).toEqual([])
  })

  it('holds neither the user name, the email nor the ids, when the environment supplies them', () => {
    const literals = literalsFromEnv(process.env)
    if (literals.length === 0) {
      console.info(
        'gogFixtureRedaction: the user name, email and id literals are not supplied, so only the pattern and hash rules ran'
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
      assertAtOrAboveFloor('Phase 92 gog fixtures scanned', 0, FILES_FLOOR)
    ).toThrow(/below the floor/)
  })

  describe('self-test: each rule fails on a planted value and passes on its clean twin', () => {
    it('self-test: a planted JWT fails, a placeholder does not', () => {
      const out = plantedScan(
        'jwt',
        'a=eyJhbGciOi.eyJzdWIiOi.c2ln',
        'a=<TOKEN>'
      )
      expect(out.planted).toEqual(['JWT-shaped token'])
      expect(out.cleanTwin).toEqual([])
      expect(out.leaked).toBe(false)
    })

    it('self-test: a planted token, session or certificate field fails, the placeholder does not', () => {
      for (const name of [
        'access_token',
        'refresh_token',
        'session_id',
        'certificate'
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
      const out = plantedScan('bearer', 'Bearer abc123', 'Bearer <TOKEN>')
      expect(out.planted).toEqual(['bearer value'])
      expect(out.cleanTwin).toEqual([])
      expect(findViolations('Bearer REDACTED')).toEqual([])
    })

    it('self-test: an authorization other than REDACTED fails', () => {
      const out = plantedScan(
        'auth-header',
        '{"Authorization": "Bearer <TOKEN>"}',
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
      for (const flag of [
        '--password',
        '--access-token',
        '--refresh-token',
        '--token'
      ]) {
        expect(findViolations(`${flag}=hunter2`)).toEqual([
          'sensitive flag value'
        ])
        expect(findViolations(`${flag}=<TOKEN>`)).toEqual([])
      }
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
      const out = plantedScan(
        'username',
        '{"username": "Some Person"}',
        '{"username": "<USERNAME>"}'
      )
      expect(out.planted).toEqual(['username field'])
      expect(out.cleanTwin).toEqual([])
    })

    it('self-test: an 8+ digit run whose hash is a leak hash fails, any other does not', () => {
      const userId = '51234567890123456'
      const galaxyId = '71234567890123456'
      const hashes = {
        userIdSha256: sha256(userId),
        galaxyUserIdSha256: sha256(galaxyId)
      }
      const viaUser = plantedScan(
        'uid',
        `id ${userId}`,
        'id 99999999999',
        hashes
      )
      expect(viaUser.planted).toEqual(['user id hash'])
      expect(viaUser.cleanTwin).toEqual([])
      expect(viaUser.leaked).toBe(false)
      expect(findViolations(`g ${galaxyId}`, hashes)).toEqual(['user id hash'])
      // Not an 8+ digit run on its own: the id with a digit run glued on.
      expect(findViolations(`id ${userId}9`, hashes)).toEqual([])
      expect(findViolations(`id ${userId}`)).toEqual([])
    })

    it('self-test: a leak-hashes file that lacks a key, or is missing, fails', () => {
      expect(
        findHashFileViolations(
          JSON.stringify({
            userIdSha256: sha256('1'),
            galaxyUserIdSha256: sha256('2')
          })
        )
      ).toEqual([])
      expect(
        findHashFileViolations(JSON.stringify({ userIdSha256: sha256('1') }))
      ).toEqual(['leak-hashes.json missing galaxyUserIdSha256'])
      expect(findHashFileViolations('{}')).toEqual([
        'leak-hashes.json missing userIdSha256',
        'leak-hashes.json missing galaxyUserIdSha256'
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

    it('self-test: a transcript meta.json without gogdlVersion, or with another source, fails', () => {
      expect(
        findMetaViolations('{"gogdlVersion":"1.3.0","source":"real"}')
      ).toEqual([])
      expect(
        findMetaViolations('{"gogdlVersion":"1.3.0","source":"synthetic"}')
      ).toEqual([])
      expect(findMetaViolations('{"source":"real"}')).toEqual([
        'meta.json missing gogdlVersion'
      ])
      expect(
        findMetaViolations('{"gogdlVersion":"1.3.0","source":"hand-made"}')
      ).toEqual(['meta.json source is neither real nor synthetic'])
      expect(findMetaViolations('not json')).toEqual(['meta.json is not JSON'])
      const profile = createFakeHomeProfile({ prefix: 'gamelib-redaction-' })
      try {
        const root = join(profile.root, 'fixtures')
        mkdirSync(join(root, 'transcripts', 'c'), { recursive: true })
        mkdirSync(join(root, 'transcripts', 'd'), { recursive: true })
        writeFileSync(
          join(root, 'transcripts', 'c', 'meta.json'),
          '{"source":"real"}'
        )
        writeFileSync(
          join(root, 'transcripts', 'd', 'meta.json'),
          '{"gogdlVersion":"1.3.0","source":"real"}'
        )
        expect(scanTree(root).offenders).toEqual([
          'transcripts/c/meta.json: meta.json missing gogdlVersion'
        ])
        // A recorded exchange case needs a source, not a gogdl version.
        mkdirSync(join(root, 'recorded', 'real', 'e'), { recursive: true })
        mkdirSync(join(root, 'recorded', 'real', 'f'), { recursive: true })
        writeFileSync(
          join(root, 'recorded', 'real', 'e', 'meta.json'),
          '{"source":"real"}'
        )
        writeFileSync(
          join(root, 'recorded', 'real', 'f', 'meta.json'),
          '{"source":"typed-by-hand"}'
        )
        expect(scanTree(root).offenders).toEqual([
          'recorded/real/f/meta.json: meta.json source is neither real nor synthetic',
          'transcripts/c/meta.json: meta.json missing gogdlVersion'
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
          GAMELIB_GOG_LEAK_USERNAME: 'Some Person',
          GAMELIB_GOG_LEAK_EMAIL: 'some.person@mail.test'
        })
        const { files, findings } = scanForLiterals(root, literals)
        expect(files).toBe(3)
        expect(findings.sort()).toEqual([
          't/a.json: user name',
          't/b.json: email'
        ])
        expect(findings.join()).not.toContain('Some Person')
        expect(literalsFromEnv({ GAMELIB_GOG_LEAK_EMAIL: '  ' })).toEqual([])
      } finally {
        profile.dispose()
      }
    })

    it('a missing fixture root scans nothing instead of throwing', () => {
      expect(scanTree(join(FIXTURES_ROOT, 'no-such-dir'))).toEqual({
        files: 0,
        offenders: []
      })
    })
  })
})
