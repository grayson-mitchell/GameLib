/**
 * 92.2-03: the redaction `meta/captureNileTranscripts.ts` applies to a real nile run before anything is written.
 * Synthetic inputs only: every value below is invented for the test.
 */
import { readFileSync } from 'fs'
import { join } from 'path'
import { stripSourceComments } from '../../src/backend/testUtils/stripSourceComments'
import {
  MARKER_LIBRARY_SYNC_SUCCESS,
  MARKER_NO_GAMES_INSTALLED,
  MARKER_REFRESH_FAILURE,
  PARSER_REGEXES,
  PLACEHOLDERS,
  chunkMatchCounts,
  emptyCounts,
  leakHashesOf,
  leakLabelsIn,
  leftoverLiterals,
  matchCountDifferences,
  parserMatchCounts,
  redactArgv,
  redactChunks,
  scanForLeaks,
  twinFor,
  type Chunk,
  type RedactLiterals,
  type RedactRoots
} from '../nileRedact'

const USER_ID = 'amzn1.account.AFPLANTEDACCOUNTID123'
const ACCOUNT_HASH = '0123456789abcdef0123456789abcdef'
const LITERALS: RedactLiterals = {
  userId: USER_ID,
  username: 'Plantgamer',
  accountHash: ACCOUNT_HASH,
  emails: ['plant.gamer@mail.test']
}
const ROOTS: RedactRoots = {
  home: ['/Users/plantuser'],
  userName: 'plantuser',
  scratch: ['/var/folders/zz/T/gamelib-nile-capture-AbC123'],
  repo: ['/work/GameLib']
}

const chunk = (text: string, pipe: Chunk['pipe'] = 'stderr'): Chunk => ({
  pipe,
  text,
  delayMs: 0
})

const redactOne = (text: string) =>
  redactChunks([chunk(text)], LITERALS, ROOTS).chunks[0]?.text ?? ''

describe('redactChunks', () => {
  it('replaces the account id, its md5, the given name and an email', () => {
    expect(redactOne(`id ${USER_ID}`)).toBe(`id ${PLACEHOLDERS.accountId}`)
    expect(redactOne(`file ${ACCOUNT_HASH}.enc`)).toBe(
      `file ${PLACEHOLDERS.accountHash}.enc`
    )
    expect(redactOne('hello Plantgamer!')).toBe(
      `hello ${PLACEHOLDERS.username}!`
    )
    expect(redactOne('mail plant.gamer@mail.test now')).toBe(
      `mail ${PLACEHOLDERS.email} now`
    )
  })

  it('replaces any amzn1.account id, not only the operator`s, and keeps a product id', () => {
    expect(redactOne('amzn1.account.AFOTHER777')).toBe(PLACEHOLDERS.accountId)
    expect(redactOne('amzn1.adg.product.1234-abcd')).toBe(
      'amzn1.adg.product.1234-abcd'
    )
  })

  it('replaces Amazon token shapes, JWT-shaped runs and a bearer value', () => {
    expect(redactOne('t=Atna|EwICIAbcdefghijklmnop1234 end')).toBe(
      `t=${PLACEHOLDERS.token} end`
    )
    expect(redactOne('Atnr|EwICIAbcdefghijklmnop1234')).toBe(PLACEHOLDERS.token)
    expect(redactOne('a=eyJhbGciOi.eyJzdWIiOi.c2ln')).toBe(
      `a=${PLACEHOLDERS.token}`
    )
    expect(redactOne('Authorization: bearer abc123')).toBe(
      `Authorization: bearer ${PLACEHOLDERS.token}`
    )
  })

  it('replaces the PKCE login data fields, plain and JSON-escaped', () => {
    const raw =
      '{"client_id": "device:abc#A2UMVHOX7UP4V7", "code_verifier": "vvv", "serial": "SER1", "url": "x"}'
    expect(redactOne(raw)).toBe(
      `{"client_id": "${PLACEHOLDERS.clientId}", "code_verifier": "${PLACEHOLDERS.codeVerifier}", "serial": "${PLACEHOLDERS.serial}", "url": "x"}`
    )
    expect(redactOne('\\"device_serial_number\\": \\"SER2\\"')).toBe(
      `\\"device_serial_number\\": \\"${PLACEHOLDERS.serial}\\"`
    )
    expect(redactOne('{"access_token": "abc", "refresh_token": "def"}')).toBe(
      `{"access_token": "${PLACEHOLDERS.token}", "refresh_token": "${PLACEHOLDERS.token}"}`
    )
    expect(redactOne('{"user_id": "amzn1.account.AFX"}')).toBe(
      `{"user_id": "${PLACEHOLDERS.accountId}"}`
    )
  })

  it('replaces the secret query parameters of the login URL and keeps the rest', () => {
    const url =
      'https://www.amazon.com/ap/signin?openid.oa2.client_id=device%3Aabc%23A2U&openid.oa2.code_challenge=chal123&openid.oa2.code_challenge_method=S256&openid.oa2.response_type=code'
    expect(redactOne(url)).toBe(
      `https://www.amazon.com/ap/signin?openid.oa2.client_id=${PLACEHOLDERS.clientId}&openid.oa2.code_challenge=${PLACEHOLDERS.token}&openid.oa2.code_challenge_method=S256&openid.oa2.response_type=code`
    )
  })

  it('replaces the secrets outside nile`s vocabulary the review probed (WR-26)', () => {
    expect(redactOne('{"token": "secretvalue"}')).toBe('{"token": "<TOKEN>"}')
    expect(redactOne('{"client_secret": "abc"}')).toBe(
      '{"client_secret": "<TOKEN>"}'
    )
    expect(redactOne('login password=hunter2 ok')).toBe(
      'login password=<TOKEN> ok'
    )
    expect(redactOne('?openid.oa2.device_serial=SER1&x=1')).toBe(
      '?openid.oa2.device_serial=<SERIAL>&x=1'
    )
    expect(redactOne('{"serial": 12345}')).toBe('{"serial": "<SERIAL>"}')
    expect(redactOne('{\\"serial\\": 12345}')).toBe(
      '{\\"serial\\": \\"<SERIAL>\\"}'
    )
    // A count is not a value.
    expect(redactOne('{"serial": 0}')).toBe('{"serial": 0}')
    expect(
      redactOne(
        'https://cdn.example/x?X-Amz-Credential=AKIA1&X-Amz-Signature=beef'
      )
    ).toBe(
      'https://cdn.example/x?X-Amz-Credential=<TOKEN>&X-Amz-Signature=<TOKEN>'
    )
    expect(redactOne('?Signature=abc&Key-Pair-Id=K1&Policy=p')).toBe(
      '?Signature=<TOKEN>&Key-Pair-Id=<TOKEN>&Policy=<TOKEN>'
    )
  })

  it('replaces a sensitive flag value and keeps the flag', () => {
    expect(redactOne('register --code abc --client-id cid')).toBe(
      `register --code ${PLACEHOLDERS.token} --client-id ${PLACEHOLDERS.clientId}`
    )
    expect(redactOne('--code-verifier=vv --serial=ss')).toBe(
      `--code-verifier=${PLACEHOLDERS.codeVerifier} --serial=${PLACEHOLDERS.serial}`
    )
    // A value that is already a placeholder is left, and counts nothing.
    expect(redactOne(`--code ${PLACEHOLDERS.token}`)).toBe(
      `--code ${PLACEHOLDERS.token}`
    )
  })

  it('replaces the scratch, repo and home paths, longest first', () => {
    expect(
      redactOne('/var/folders/zz/T/gamelib-nile-capture-AbC123/nile_config/x')
    ).toBe('<SCRATCH>/nile_config/x')
    expect(redactOne('/work/GameLib/public/bin')).toBe('<REPO>/public/bin')
    expect(redactOne('/Users/plantuser/Library/x plantuser')).toBe(
      '<HOME>/Library/x <HOME>'
    )
  })

  it('keeps chunk boundaries and delays, and counts every replacement', () => {
    const chunks: Chunk[] = [
      { pipe: 'stdout', text: `a ${USER_ID}`, delayMs: 5 },
      { pipe: 'stderr', text: 'b', delayMs: 9 }
    ]
    const out = redactChunks(chunks, LITERALS, ROOTS)
    expect(out.chunks.map((c) => [c.pipe, c.delayMs])).toEqual([
      ['stdout', 5],
      ['stderr', 9]
    ])
    expect(out.replaced.accountId).toBe(1)
    expect(out.replaced).toEqual({ ...emptyCounts(), accountId: 1 })
  })
})

describe('redactArgv', () => {
  it('replaces the element after a sensitive flag by position, with the flag`s own placeholder', () => {
    const counts = emptyCounts()
    expect(
      redactArgv(
        ['register', '--code', 'xyz', '--serial', 's1', '--token', 't'],
        LITERALS,
        ROOTS,
        counts
      )
    ).toEqual([
      'register',
      '--code',
      PLACEHOLDERS.token,
      '--serial',
      PLACEHOLDERS.serial,
      '--token',
      PLACEHOLDERS.token
    ])
    expect(counts.token).toBe(2)
    expect(counts.serial).toBe(1)
  })

  it('redacts a joined flag and an ordinary element as text', () => {
    const counts = emptyCounts()
    expect(
      redactArgv(
        ['x', '--code=abc', `/Users/plantuser/y`],
        LITERALS,
        ROOTS,
        counts
      )
    ).toEqual(['x', `--code=${PLACEHOLDERS.token}`, '<HOME>/y'])
  })
})

describe('the parser match counts', () => {
  const lines = [
    'INFO [AUTH_MANAGER]:\t Refreshing token',
    'ERROR [AUTH_MANAGER]:\t Failed to refresh the token <Response [400]>',
    'ERROR [CLI]:\t No games installed',
    'INFO [LIBRARY]:\t Successfully synced the library',
    'ERROR [IMPORT]:\t not a game folder',
    'Traceback (most recent call last):'
  ].join('\n')

  it('counts each marker and regex the parsers apply', () => {
    const counts = parserMatchCounts(lines)
    expect(counts).toMatchObject({
      refreshFailure: 1,
      refreshResponse: 1,
      noGamesInstalled: 1,
      librarySyncSuccess: 1,
      importError: 1,
      traceback: 1,
      percent: 0
    })
  })

  // 92.3-19: the TypeScript classifier these markers were pinned to is deleted; the Rust classifier owns them now.
  it('the markers equal the ones the Rust classifier reads (`parse/classify.rs`)', () => {
    const classify = readFileSync(
      join(
        __dirname,
        '..',
        '..',
        'src-tauri',
        'crates',
        'gamelib-nile',
        'src',
        'parse',
        'classify.rs'
      ),
      'utf8'
    )
    expect(classify).toContain(
      `NILE_REFRESH_FAILURE_MARKER: &str = "${MARKER_REFRESH_FAILURE}"`
    )
    expect(classify).toContain(
      `NILE_NO_GAMES_INSTALLED_MARKER: &str = "${MARKER_NO_GAMES_INSTALLED}"`
    )
    expect(classify).toContain(
      `NILE_LIBRARY_SYNC_SUCCESS_MARKER: &str = "${MARKER_LIBRARY_SYNC_SUCCESS}"`
    )
  })

  // 92.3-18: the TypeScript `nile/games.ts` these regexes were read from is deleted. 92.3 WR-13: the pin reads `progress.rs` with its
  // comments stripped, so the comment above each `pattern!` cannot satisfy it; it anchors on the `JS_SOURCES` table in the file's tests,
  // and the Rust test beside that table holds each documented source to the live pattern on a probe set.
  it('the progress regexes are the JS sources the Rust progress parser holds to its live patterns', () => {
    const source = stripSourceComments(
      readFileSync(
        join(
          __dirname,
          '..',
          '..',
          'src-tauri',
          'crates',
          'gamelib-nile',
          'src',
          'parse',
          'progress.rs'
        ),
        'utf8'
      )
    )
    const live = {
      percent: 'percent_re',
      eta: 'eta_re',
      bytes: 'bytes_re',
      downSpeed: 'down_speed_re',
      diskSpeed: 'disk_speed_re'
    } as const
    const keys = Object.keys(live) as (keyof typeof live)[]
    for (const key of keys) {
      expect(source).toContain(
        `("${key}", ${live[key]}, r"${PARSER_REGEXES[key].source}")`
      )
    }
    // The comment-only form no longer counts: the documented `/.../m` lines are stripped before the check.
    expect(source).not.toContain(`\`/${PARSER_REGEXES.percent.source}/m\``)
  })

  it('a redaction that keeps the counts passes, and one that changes them is named', () => {
    const raw = chunkMatchCounts([chunk(lines)])
    const same = chunkMatchCounts(
      redactChunks([chunk(lines)], LITERALS, ROOTS).chunks
    )
    expect(matchCountDifferences(raw, same)).toEqual([])
    const broken = chunkMatchCounts([
      chunk(lines.replace('Failed to refresh the token', 'X'))
    ])
    expect(matchCountDifferences(raw, broken)).toEqual(
      expect.arrayContaining([
        'stderr.refreshFailure',
        'stderr.refreshResponse'
      ])
    )
  })
})

describe('leftoverLiterals', () => {
  it('finds a planted literal and passes a clean text', () => {
    expect(leftoverLiterals(`id ${USER_ID}`, LITERALS, ROOTS)).toEqual([
      'userId'
    ])
    expect(leftoverLiterals(`f ${ACCOUNT_HASH}`, LITERALS, ROOTS)).toEqual([
      'accountHash'
    ])
    expect(leftoverLiterals('hi Plantgamer', LITERALS, ROOTS)).toEqual([
      'username'
    ])
    expect(
      leftoverLiterals(
        '/var/folders/zz/T/gamelib-nile-capture-AbC123/x',
        LITERALS,
        ROOTS
      )
    ).toEqual(['scratch'])
    expect(
      leftoverLiterals('<HOME>/x <SCRATCH> <ACCOUNT_ID>', LITERALS, ROOTS)
    ).toEqual([])
  })

  it('finds a literal that straddles a chunk boundary once the pipe is joined', () => {
    const redacted = redactChunks(
      [chunk('amzn1.acc'), chunk('ount.AFPLANTEDACCOUNTID123')],
      LITERALS,
      ROOTS
    ).chunks
    expect(
      leftoverLiterals(redacted.map((c) => c.text).join(''), LITERALS, ROOTS)
    ).toEqual(['userId'])
  })
})

describe('the leak hashes', () => {
  const hashes = leakHashesOf(LITERALS)

  it('hashes each identifier and stores no value', () => {
    expect(hashes.userIdSha256).toMatch(/^[0-9a-f]{64}$/)
    expect(hashes.accountHashSha256).toMatch(/^[0-9a-f]{64}$/)
    expect(hashes.nameSha256).toHaveLength(1)
    const text = JSON.stringify(hashes)
    for (const value of [USER_ID, ACCOUNT_HASH, 'Plantgamer'])
      expect(text.toLowerCase()).not.toContain(value.toLowerCase())
    expect(leakHashesOf({ emails: [] })).toEqual({})
  })

  it('finds each hashed identifier in a text, whatever its case, and names the label only', () => {
    expect(leakLabelsIn(`id ${USER_ID}`, hashes)).toEqual(['account id hash'])
    expect(leakLabelsIn(`id ${USER_ID.toUpperCase()}`, hashes)).toEqual([
      'account id hash'
    ])
    expect(leakLabelsIn(`file ${ACCOUNT_HASH}.enc`, hashes)).toEqual([
      'account hash hash'
    ])
    expect(leakLabelsIn('"name": "PLANTGAMER"', hashes)).toEqual(['name hash'])
    expect(
      leakLabelsIn('<ACCOUNT_ID> <USERNAME> amzn1.account.OTHER', hashes)
    ).toEqual([])
  })

  it('finds an identifier glued to a separator, and not one glued to letters (WR-23)', () => {
    expect(leakLabelsIn(`the id was ${USER_ID}.`, hashes)).toEqual([
      'account id hash'
    ])
    expect(leakLabelsIn(`x_${USER_ID}`, hashes)).toEqual(['account id hash'])
    expect(leakLabelsIn(`${USER_ID}-suffix`, hashes)).toEqual([
      'account id hash'
    ])
    expect(leakLabelsIn(`file_${ACCOUNT_HASH}_enc`, hashes)).toEqual([
      'account hash hash'
    ])
    expect(leakLabelsIn(`${USER_ID}zz`, hashes)).toEqual([])
    expect(leakLabelsIn('x_amzn1.account.OTHER.', hashes)).toEqual([])
  })

  it('scans a tree and reports file and label', () => {
    const found = scanForLeaks(
      {
        'a/ok.json': '{"x": "<USERNAME>"}',
        'a/bad.json': `{"x": "${USER_ID}"}`
      },
      hashes
    )
    expect(found).toEqual(['a/bad.json: account id hash'])
    expect(found.join()).not.toContain(USER_ID)
  })
})

describe('twinFor', () => {
  it('rewrites a rooted path for another OS and nothing else', () => {
    expect(
      twinFor('linux', '<HOME>/Library/Application Support/gamelib/nile_config')
    ).toBe('<HOME>/.config/gamelib/nile_config')
    expect(
      twinFor('win32', '<HOME>/Library/Application Support/gamelib/nile_config')
    ).toBe('<HOME>\\AppData\\Roaming\\gamelib\\nile_config')
    expect(twinFor('win32', 'INFO [LIBRARY]:\t Synchronizing library')).toBe(
      'INFO [LIBRARY]:\t Synchronizing library'
    )
    expect(twinFor('linux', '<REPO>/public/bin/arm64/darwin/nile/nile')).toBe(
      '<REPO>/public/bin/x64/linux/nile/nile'
    )
  })
})

/**
 * T-92.2-07: the capture tool only READS the real `nile_config`. Every call of its one accessor must be the first
 * argument of a read verb or of the `cpSync` that copies the config into the scratch profile, and the raw path
 * constant is named nowhere else.
 */
describe('the real-config source scan', () => {
  const READ_VERBS =
    'readFileSync|existsSync|statSync|readdirSync|readRealJson|cpSync|lstatSync|accessSync'
  const stripComments = (source: string): string =>
    source.replace(/\/\*[\s\S]*?\*\//g, '').replace(/^\s*\/\/.*$/gm, '')

  /** The ways the real-config path is used that are not a read; empty when the source is clean. */
  function realConfigViolations(source: string): string[] {
    const text = stripComments(source)
    const broken: string[] = []
    for (const match of text.matchAll(/realConfigPath\(/g)) {
      const before = text.slice(0, match.index)
      const isDeclaration = /function\s+$/.test(before)
      const isRead = new RegExp(`(?:${READ_VERBS})\\(\\s*$`).test(before)
      if (!isDeclaration && !isRead) broken.push('a call that is not a read')
    }
    // The constant: its declaration and the accessor's own `join`, nothing else.
    const constant = [...text.matchAll(/\bREAL_CONFIG\b/g)].length
    if (constant !== 2) broken.push('REAL_CONFIG named outside its two places')
    return broken
  }

  const source = readFileSync(
    join(__dirname, '..', 'captureNileTranscripts.ts'),
    'utf8'
  )

  it('every use of the real config is a read or the cpSync source', () => {
    expect(realConfigViolations(source)).toEqual([])
    // The scan is not blind: the tool does read and copy from the real config.
    expect(source).toMatch(/cpSync\(\s*realConfigPath\(\)/)
    expect(
      [...stripComments(source).matchAll(/realConfigPath\(/g)].length
    ).toBeGreaterThanOrEqual(6)
  })

  it('never names a `.enc` token file at the real path: it is copied, then only the copy`s bytes are flipped', () => {
    const code = stripComments(source)
    expect(code).not.toMatch(/realConfigPath\([^)]*enc/)
    // The one byte flip is on the scratch copy (`nileDir`), inside `prepare`.
    expect(code).toMatch(
      /prepare: \(nileDir\) => \{[\s\S]*?\.enc[\s\S]*?nileDir/
    )
  })

  it('spawns nile only inside a fake-HOME profile', () => {
    expect(source).toContain('createFakeHomeProfile(')
    expect(source).toContain('profile.childEnv(')
    expect(source).not.toMatch(/\bHOME\s*:/)
  })

  it('can fail on planted writes and a stray use of the constant', () => {
    const planted = [
      "writeFileSync(realConfigPath('nile', 'x'), x)",
      "renameSync(realConfigPath('a'), b)",
      "const p = realConfigPath('nile')",
      "rmSync(realConfigPath('x'))"
    ]
    for (const line of planted) {
      expect(realConfigViolations(`${line}\nREAL_CONFIG REAL_CONFIG`)).toEqual([
        'a call that is not a read'
      ])
    }
    expect(
      realConfigViolations(
        "function realConfigPath() {}\nconst REAL_CONFIG = 1\njoin(REAL_CONFIG)\nreadFileSync(realConfigPath('x'))"
      )
    ).toEqual([])
    expect(
      realConfigViolations("readFileSync(realConfigPath('x'))\nREAL_CONFIG")
    ).toEqual(['REAL_CONFIG named outside its two places'])
  })
})
