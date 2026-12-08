/**
 * The permanent identity and secret scan over every committed `gamelib-legendary` fixture (91-03,
 * D-03, T-91-06).
 *
 * `meta/captureLegendaryTranscripts.ts` redacts a real legendary run in memory before it writes
 * anything: the account id, display name, emails, every token, the home directory and user name, the
 * scratch path and the repo path become fixed placeholders. This test is the check that nothing slipped
 * past it, and the check on any fixture written some other way. It walks the crate's `tests/fixtures`
 * tree and fails on:
 *   - an Epic token (`eg1~`), a JWT-shaped run, or an `access_token`/`refresh_token` value that is not
 *     the placeholder;
 *   - an email address;
 *   - a macOS, Linux or Windows home path naming an account;
 *   - a `displayName`, `display_name` or `account` value that is not `<DISPLAY_NAME>` (or legendary's
 *     own `<not logged in>`);
 *   - a launch auth parameter (`-AUTH_PASSWORD=`, `-epicusername=`, `-epicuserid=`) that is not a
 *     placeholder;
 *   - a 32-hex token whose sha256 equals `leak-hashes.json` `accountIdSha256` (the account id is never
 *     committed, only its hash; Epic app names are 32-hex too, so a pattern alone cannot tell them apart);
 *   - a `meta.json` with no `legendaryVersion`, or whose `source` is neither `real` nor `synthetic`.
 * A failure names the file and the rule, never the value.
 *
 * When the operator hands the test their literal display name, email and account id through the
 * environment (capture time only, never written to a file), every byte of the tree is searched for them
 * as well.
 *
 * It imports no legendary module, so it outlives the 91.1 deletion of the TypeScript. The scan as a whole
 * is held to a floor; later plans only raise it.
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
  'gamelib-legendary',
  'tests',
  'fixtures'
)

/**
 * The files committed so far: 44 transcript cases (20 read-only and failure from 91-03, 24 lifecycle, EOS and
 * synthetic from 91-04; chunks.json and meta.json each: 88), the transcripts MANIFEST.json and
 * CAPTURE_TITLE.json, and leak-hashes.json: 91 in all. A half-scanned tree fails. Later plans raise it.
 */
const FILES_FLOOR = 91

const PLACEHOLDER = /^<[A-Za-z_ ]+>$/
const isPlaceholder = (value: string): boolean => PLACEHOLDER.test(value)
/**
 * The made-up account of the oracle rigs (`user.oracle.test.ts` seeds it into a synthetic `user.json`; there is no
 * such person), which the recorded `golden/user` and `golden/logout` cases carry verbatim. Exactly this text and no
 * other: any other name still fails. A real display name is never on this list.
 */
const SYNTHETIC_ORACLE_DISPLAY_NAME = 'Oracle Player'
const isDisplayNamePlaceholder = (value: string): boolean =>
  value === '<DISPLAY_NAME>' ||
  value === '<not logged in>' ||
  value === SYNTHETIC_ORACLE_DISPLAY_NAME

/**
 * What a token field may hold: the placeholders the capture writes, `<EXCHANGE_CODE>` where the oracle rig
 * replaced its made-up exchange code, and nothing at all (an empty value carries no secret: the `empty-code`
 * login case sends an empty authorization code).
 */
const isTokenPlaceholder = (value: string): boolean =>
  value === '<TOKEN>' || value === '<EXCHANGE_CODE>' || value === ''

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
// A launch parameter's value, up to a space, quote, comma or bracket.
const LAUNCH_VALUE = `([^\\s'",\\]\\\\]*)`

const RULES: Rule[] = [
  {
    name: 'Epic token',
    pattern: /(eg1~[A-Za-z0-9._~+/=-]*)/g,
    ok: () => false
  },
  {
    name: 'JWT-shaped token',
    pattern: /(eyJ[A-Za-z0-9_-]{5,}\.[A-Za-z0-9_-]{5,}\.[A-Za-z0-9_-]*)/g,
    ok: () => false
  },
  {
    name: 'token field',
    pattern: field(
      'access_token|refresh_token|exchange_code|exchangeCode|authorization_code|authorizationCode'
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
    name: 'display name or account field',
    pattern: field('displayName|display_name|account'),
    ok: isDisplayNamePlaceholder
  },
  {
    name: 'launch auth parameter',
    pattern: new RegExp(`-AUTH_PASSWORD=${LAUNCH_VALUE}`, 'g'),
    ok: (value) => value === '<TOKEN>'
  },
  {
    name: 'launch user name parameter',
    pattern: new RegExp(`-epicusername=${LAUNCH_VALUE}`, 'g'),
    ok: (value) => value === '<DISPLAY_NAME>'
  },
  {
    name: 'launch user id parameter',
    pattern: new RegExp(`-epicuserid=${LAUNCH_VALUE}`, 'g'),
    ok: (value) => value === '<ACCOUNT_ID>'
  }
]

const sha256 = (text: string): string =>
  createHash('sha256').update(text).digest('hex')

/** The names of the rules `text` breaks. Never returns a value. */
function findViolations(text: string, accountIdSha256?: string): string[] {
  const broken: string[] = []
  for (const rule of RULES) {
    for (const match of text.matchAll(rule.pattern)) {
      if (!rule.ok(match[1] ?? '')) {
        broken.push(rule.name)
        break
      }
    }
  }
  if (accountIdSha256 !== undefined) {
    for (const match of text.matchAll(
      /(?<![0-9A-Fa-f])[0-9A-Fa-f]{32}(?![0-9A-Fa-f])/g
    )) {
      if (sha256(match[0].toLowerCase()) === accountIdSha256) {
        broken.push('account id hash')
        break
      }
    }
  }
  return broken
}

/** The names of the rules a `meta.json` body breaks. */
function findMetaViolations(text: string): string[] {
  let meta: Record<string, unknown>
  try {
    meta = JSON.parse(text) as Record<string, unknown>
  } catch {
    return ['meta.json is not JSON']
  }
  const broken: string[] = []
  if (typeof meta.legendaryVersion !== 'string' || meta.legendaryVersion === '')
    broken.push('meta.json missing legendaryVersion')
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

const hashesOf = (root: string): string | undefined => {
  const path = join(root, 'leak-hashes.json')
  if (!existsSync(path)) return undefined
  const parsed = JSON.parse(readFileSync(path, 'utf8')) as {
    accountIdSha256?: string
  }
  return parsed.accountIdSha256
}

/** Every `rel/path: rule` under `root`; a root that does not exist yields no files. */
function scanTree(root: string): { files: number; offenders: string[] } {
  let files: string[]
  try {
    files = walk(root)
  } catch {
    return { files: 0, offenders: [] }
  }
  const accountIdSha256 = hashesOf(root)
  const offenders: string[] = []
  for (const file of files) {
    const rel = relative(root, file).split('\\').join('/')
    const text = readFileSync(file, 'utf8')
    for (const rule of findViolations(text, accountIdSha256)) {
      offenders.push(`${rel}: ${rule}`)
    }
    if (rel.endsWith('/meta.json')) {
      for (const rule of findMetaViolations(text)) {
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
    ['display name', env.GAMELIB_LEGENDARY_LEAK_DISPLAY_NAME],
    ['email', env.GAMELIB_LEGENDARY_LEAK_EMAIL],
    ['account id', env.GAMELIB_LEGENDARY_LEAK_ACCOUNT_ID]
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

describe('Phase 91 legendary fixture redaction scan', () => {
  it('no committed legendary fixture carries a secret or an identity', () => {
    const { files, offenders } = scanTree(FIXTURES_ROOT)
    assertAtOrAboveFloor(
      'Phase 91 legendary fixtures scanned',
      files,
      FILES_FLOOR
    )
    expect(offenders).toEqual([])
  })

  it('the leak-hashes file carries a SHA-256 and no account id', () => {
    const hash = hashesOf(FIXTURES_ROOT)
    expect(hash).toMatch(/^[0-9a-f]{64}$/)
  })

  it('holds neither the display name, the email nor the account id, when the environment supplies them', () => {
    const literals = literalsFromEnv(process.env)
    if (literals.length === 0) {
      console.info(
        'legendaryFixtureRedaction: the display name, email and account id literals are not supplied, so only the pattern and hash rules ran'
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
      assertAtOrAboveFloor(
        'Phase 91 legendary fixtures scanned',
        0,
        FILES_FLOOR
      )
    ).toThrow(/below the floor/)
  })

  describe('planted negatives: each rule fails on a planted value and passes on its safe form', () => {
    it('a planted Epic token or JWT fails, a placeholder does not', () => {
      expect(findViolations('Bearer eg1~abc123')).toEqual(['Epic token'])
      expect(findViolations('t=eyJhbGciOi.eyJzdWIiOi.c2ln')).toEqual([
        'JWT-shaped token'
      ])
      expect(findViolations('Bearer <TOKEN>')).toEqual([])
    })

    it('a planted token field fails, the placeholder does not', () => {
      expect(findViolations('{"access_token": "abc"}')).toEqual(['token field'])
      expect(findViolations('\\"refresh_token\\": \\"abc\\"')).toEqual([
        'token field'
      ])
      expect(findViolations('{"access_token": "<TOKEN>"}')).toEqual([])
      // The oracle rig's own placeholder and an empty value are not secrets; a lookalike still fails.
      expect(
        findViolations('{"authorizationCode": "<EXCHANGE_CODE>"}')
      ).toEqual([])
      expect(findViolations('{"authorizationCode": ""}')).toEqual([])
      expect(
        findViolations('{"authorizationCode": "<EXCHANGE_CODE>x"}')
      ).toEqual(['token field'])
    })

    it('a planted email fails, the placeholder does not', () => {
      expect(findViolations('mail someone@example.test')).toEqual([
        'email address'
      ])
      expect(findViolations('mail <EMAIL>')).toEqual([])
    })

    it('a planted /Users/<name> or /home/<name> path fails, a placeholder does not', () => {
      expect(findViolations('"/Users/alice/Library/x"')).toEqual([
        'macOS home path'
      ])
      expect(findViolations('"/home/bob/.config"')).toEqual(['Linux home path'])
      expect(findViolations('"<HOME>/Library/x"')).toEqual([])
      expect(findViolations('"https://example.test/home/x"')).toEqual([])
    })

    it('a planted C:\\Users\\<name> path fails raw and JSON-escaped, a placeholder does not', () => {
      expect(findViolations('C:\\Users\\carol\\AppData')).toEqual([
        'Windows home path'
      ])
      expect(findViolations('"C:\\\\Users\\\\carol\\\\AppData"')).toEqual([
        'Windows home path'
      ])
      expect(findViolations('"<HOME>\\\\AppData"')).toEqual([])
    })

    it("a planted displayName or account value fails, the placeholder and legendary's own text do not", () => {
      expect(findViolations('{"account": "Some Person"}')).toEqual([
        'display name or account field'
      ])
      expect(findViolations('\\"displayName\\": \\"Some Person\\"')).toEqual([
        'display name or account field'
      ])
      expect(findViolations('{"account": "<DISPLAY_NAME>"}')).toEqual([])
      expect(findViolations('{"account": "<not logged in>"}')).toEqual([])
      // The oracle rigs' made-up account is exactly one text; any other name, or a longer one, still fails.
      expect(findViolations('{"displayName": "Oracle Player"}')).toEqual([])
      expect(findViolations('{"displayName": "Oracle Player 2"}')).toEqual([
        'display name or account field'
      ])
    })

    it('a planted launch auth parameter fails, the placeholders do not', () => {
      expect(findViolations('-AUTH_PASSWORD=9f8e7d6c')).toEqual([
        'launch auth parameter'
      ])
      expect(findViolations('-epicusername=Somebody')).toEqual([
        'launch user name parameter'
      ])
      expect(findViolations('-epicuserid=1a2b3c')).toEqual([
        'launch user id parameter'
      ])
      expect(
        findViolations(
          '-AUTH_LOGIN=unused -AUTH_PASSWORD=<TOKEN> -epicusername=<DISPLAY_NAME> -epicuserid=<ACCOUNT_ID>'
        )
      ).toEqual([])
    })

    it('a 32-hex token whose hash is the account id hash fails, any other 32-hex does not', () => {
      const accountId = '0123456789abcdef0123456789abcdef'
      const hash = sha256(accountId)
      expect(findViolations(`id ${accountId}`, hash)).toEqual([
        'account id hash'
      ])
      expect(findViolations(`id ${accountId.toUpperCase()}`, hash)).toEqual([
        'account id hash'
      ])
      expect(
        findViolations('app fedcba9876543210fedcba9876543210', hash)
      ).toEqual([])
      // Not a 32-hex token: a longer run of hex digits.
      expect(findViolations(`id ${accountId}ab`, hash)).toEqual([])
      expect(findViolations(`id ${accountId}`)).toEqual([])
    })

    it('a meta.json without legendaryVersion, or with another source, fails', () => {
      expect(
        findMetaViolations('{"legendaryVersion":"0.21.0","source":"real"}')
      ).toEqual([])
      expect(
        findMetaViolations('{"legendaryVersion":"0.21.0","source":"synthetic"}')
      ).toEqual([])
      expect(findMetaViolations('{"source":"real"}')).toEqual([
        'meta.json missing legendaryVersion'
      ])
      expect(
        findMetaViolations('{"legendaryVersion":"0.21.0","source":"hand-made"}')
      ).toEqual(['meta.json source is neither real nor synthetic'])
      expect(findMetaViolations('{"legendaryVersion":"0.21.0"}')).toEqual([
        'meta.json source is neither real nor synthetic'
      ])
      expect(findMetaViolations('not json')).toEqual(['meta.json is not JSON'])
    })

    it('a planted fixture in a walked tree is found and named without its value', () => {
      const profile = createFakeHomeProfile({ prefix: 'gamelib-redaction-' })
      try {
        const root = join(profile.root, 'fixtures')
        const bad = join(root, 'transcripts', 'c', 'chunks.json')
        mkdirSync(join(root, 'transcripts', 'c'), { recursive: true })
        writeFileSync(bad, '[{"text":"Bearer eg1~hunter2 /Users/alice/x"}]')
        writeFileSync(
          join(root, 'transcripts', 'c', 'meta.json'),
          '{"source":"real"}'
        )
        writeFileSync(
          join(root, 'transcripts', 'ok.json'),
          '[{"text":"Bearer <TOKEN> <HOME>/x"}]'
        )
        const { files, offenders } = scanTree(root)
        expect(files).toBe(3)
        expect(offenders).toEqual([
          'transcripts/c/chunks.json: Epic token',
          'transcripts/c/chunks.json: macOS home path',
          'transcripts/c/meta.json: meta.json missing legendaryVersion'
        ])
        expect(offenders.join()).not.toContain('hunter2')
        expect(offenders.join()).not.toContain('alice')
      } finally {
        profile.dispose()
      }
    })

    it('a planted account hash in a walked tree is found through leak-hashes.json', () => {
      const profile = createFakeHomeProfile({ prefix: 'gamelib-redaction-' })
      try {
        const root = join(profile.root, 'fixtures')
        mkdirSync(join(root, 'transcripts'), { recursive: true })
        const accountId = 'aabbccddeeff00112233445566778899'
        writeFileSync(
          join(root, 'leak-hashes.json'),
          JSON.stringify({ accountIdSha256: sha256(accountId) })
        )
        writeFileSync(join(root, 'transcripts', 'x.json'), accountId)
        const { offenders } = scanTree(root)
        expect(offenders).toEqual(['transcripts/x.json: account id hash'])
        expect(offenders.join()).not.toContain(accountId)
      } finally {
        profile.dispose()
      }
    })

    it('a planted display name, email or account id in a walked tree is found and named without its value', () => {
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
          GAMELIB_LEGENDARY_LEAK_DISPLAY_NAME: 'Some Person',
          GAMELIB_LEGENDARY_LEAK_EMAIL: 'some.person@mail.test'
        })
        const { files, findings } = scanForLiterals(root, literals)
        expect(files).toBe(3)
        expect(findings.sort()).toEqual([
          't/a.json: display name',
          't/b.json: email'
        ])
        expect(findings.join()).not.toContain('Some Person')
        expect(literalsFromEnv({ GAMELIB_LEGENDARY_LEAK_EMAIL: '  ' })).toEqual(
          []
        )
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
