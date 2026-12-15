/**
 * 92-05: the redaction `meta/captureGogTranscripts.ts` applies to a real gogdl run before anything is written.
 * Synthetic inputs only: every value below is invented for the test.
 */
import { readFileSync } from 'fs'
import { join } from 'path'
import {
  MARKER_REFRESH_FAILURE,
  PARSER_REGEXES,
  PLACEHOLDERS,
  chunkMatchCounts,
  emptyCounts,
  leftoverLiterals,
  matchCountDifferences,
  parserMatchCounts,
  redactArgv,
  redactChunks,
  redactExchange,
  twinFor,
  type RawExchange,
  type Chunk,
  type RedactLiterals,
  type RedactRoots
} from '../gogRedact'
import { GOG_REFRESH_CONNECTION_FAILURE_MARKER } from '../../src/backend/signInProbe/classify'

const USER_ID = '51234567890123456'
const GALAXY_ID = '71234567890123456'
const LITERALS: RedactLiterals = {
  userId: USER_ID,
  galaxyUserId: GALAXY_ID,
  username: 'PlantGamer',
  emails: ['plant.gamer@mail.test']
}
const ROOTS: RedactRoots = {
  home: ['/Users/plantuser'],
  userName: 'plantuser',
  scratch: ['/var/folders/zz/T/gamelib-gog-capture-AbC123'],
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
  it('replaces the user id, the galaxy id, the user name and an email', () => {
    expect(redactOne(`id ${USER_ID}`)).toBe(`id ${PLACEHOLDERS.userId}`)
    expect(redactOne(`galaxy ${GALAXY_ID}`)).toBe(
      `galaxy ${PLACEHOLDERS.galaxyUserId}`
    )
    expect(redactOne('hello PlantGamer!')).toBe(
      `hello ${PLACEHOLDERS.username}!`
    )
    expect(redactOne('mail plant.gamer@mail.test now')).toBe(
      `mail ${PLACEHOLDERS.email} now`
    )
    expect(redactOne('other someone@else.test')).toBe(
      `other ${PLACEHOLDERS.email}`
    )
  })

  it('replaces a galaxy id only when it differs from the user id', () => {
    const same: RedactLiterals = { ...LITERALS, galaxyUserId: USER_ID }
    const out = redactChunks([chunk(`id ${USER_ID}`)], same, ROOTS)
    expect(out.chunks[0]?.text).toBe(`id ${PLACEHOLDERS.userId}`)
    expect(out.replaced.galaxyUserId).toBe(0)
  })

  it('replaces a percent-encoded email and user name', () => {
    expect(redactOne('/u/plant.gamer%40mail.test/x')).toBe(
      `/u/${PLACEHOLDERS.email}/x`
    )
    expect(
      redactChunks(
        [chunk('/u/Plant%20Gamer/x')],
        {
          ...LITERALS,
          username: 'Plant Gamer'
        },
        ROOTS
      ).chunks[0]?.text
    ).toBe(`/u/${PLACEHOLDERS.username}/x`)
  })

  it('does not replace a user name inside a longer word', () => {
    expect(redactOne('PlantGamerOfDoom')).toBe('PlantGamerOfDoom')
  })

  it('replaces token and session fields and JWT-shaped runs', () => {
    expect(
      redactOne(
        '{"access_token": "abc.def", "refresh_token": "ghi", "session_id": "jkl"}'
      )
    ).toBe(
      `{"access_token": "${PLACEHOLDERS.token}", "refresh_token": "${PLACEHOLDERS.token}", "session_id": "${PLACEHOLDERS.token}"}`
    )
    expect(redactOne('t=eyJhbGciOi.eyJzdWIiOi.c2lnbmF0dXJl;')).toBe(
      `t=${PLACEHOLDERS.token};`
    )
    expect(redactOne('{\\"access_token\\": \\"deadbeef\\"}')).toBe(
      `{\\"access_token\\": \\"${PLACEHOLDERS.token}\\"}`
    )
  })

  it('replaces the value of each sensitive flag, spaced, joined and percent-encoded', () => {
    expect(
      redactOne(
        '--code abc123 --password=hunter2 --access-token tok%2Fen --refresh-token=r1 --token t1 --keep me'
      )
    ).toBe(
      `--code ${PLACEHOLDERS.token} --password=${PLACEHOLDERS.token} --access-token ${PLACEHOLDERS.token} --refresh-token=${PLACEHOLDERS.token} --token ${PLACEHOLDERS.token} --keep me`
    )
  })

  it('replaces a code or token in a URL query', () => {
    expect(redactOne('https://x.test/cb?code=AbC-1&state=ok')).toBe(
      `https://x.test/cb?code=${PLACEHOLDERS.token}&state=ok`
    )
  })

  it('replaces the home directory, the user name, the scratch path and the repo path', () => {
    expect(redactOne('/Users/plantuser/Library/x')).toBe(
      `${PLACEHOLDERS.home}/Library/x`
    )
    expect(redactOne('owner plantuser here')).toBe(
      `owner ${PLACEHOLDERS.home} here`
    )
    expect(redactOne('/var/folders/zz/T/gamelib-gog-capture-AbC123/cfg')).toBe(
      `${PLACEHOLDERS.scratch}/cfg`
    )
    expect(redactOne('/work/GameLib/public/bin')).toBe(
      `${PLACEHOLDERS.repo}/public/bin`
    )
  })

  it('leaves a progress line unchanged and counts nothing for it', () => {
    const line =
      '[PROGRESS] INFO: Progress: 12.34 123/456 , Running for 00:00:10, ETA: 00:01:23\n'
    const out = redactChunks([chunk(line)], LITERALS, ROOTS)
    expect(out.chunks[0]?.text).toBe(line)
    expect(Object.values(out.replaced).every((n) => n === 0)).toBe(true)
  })

  it('keeps chunk boundaries, pipes and delays', () => {
    const chunks: Chunk[] = [
      { pipe: 'stdout', text: 'a PlantGamer', delayMs: 5 },
      { pipe: 'stderr', text: 'b', delayMs: 7 }
    ]
    const out = redactChunks(chunks, LITERALS, ROOTS).chunks
    expect(out.map((c) => [c.pipe, c.delayMs])).toEqual([
      ['stdout', 5],
      ['stderr', 7]
    ])
  })

  it('counts each replacement under its placeholder', () => {
    const out = redactChunks(
      [chunk(`PlantGamer ${USER_ID} /Users/plantuser/y --code zz`)],
      LITERALS,
      ROOTS
    )
    expect(out.replaced).toMatchObject({
      username: 1,
      userId: 1,
      home: 1,
      token: 1
    })
  })
})

describe('redactArgv', () => {
  it('replaces the element after a sensitive flag and redacts the rest as text', () => {
    const counts = emptyCounts()
    const argv = redactArgv(
      [
        '--auth-config-path',
        '/Users/plantuser/x/auth.json',
        '--code',
        'abc123',
        '--token=xyz',
        'auth'
      ],
      LITERALS,
      ROOTS,
      counts
    )
    expect(argv).toEqual([
      '--auth-config-path',
      `${PLACEHOLDERS.home}/x/auth.json`,
      '--code',
      PLACEHOLDERS.token,
      `--token=${PLACEHOLDERS.token}`,
      'auth'
    ])
    expect(counts.token).toBe(2)
  })
})

describe('twinFor', () => {
  const darwin =
    '<SCRATCH>/Library/Application Support/gamelib/gog_store/auth.json'

  it('swaps the userData segment and the path separators per OS', () => {
    expect(twinFor('linux', darwin)).toBe(
      '<SCRATCH>/.config/gamelib/gog_store/auth.json'
    )
    expect(twinFor('win32', darwin)).toBe(
      '<SCRATCH>\\AppData\\Roaming\\gamelib\\gog_store\\auth.json'
    )
  })

  it('swaps the bundled binary directory for the OS one', () => {
    const bin = '<REPO>/public/bin/arm64/darwin/gogdl/gogdl'
    expect(twinFor('linux', bin)).toBe(
      '<REPO>/public/bin/x64/linux/gogdl/gogdl'
    )
    expect(twinFor('win32', bin)).toBe(
      '<REPO>\\public\\bin\\x64\\win32\\gogdl\\gogdl'
    )
  })

  it('uses a doubled backslash inside JSON, and the text still parses', () => {
    const json = JSON.stringify({ path: `${darwin}`, n: 3 })
    const out = twinFor('win32', json)
    expect(JSON.parse(out)).toEqual({
      path: '<SCRATCH>\\AppData\\Roaming\\gamelib\\gog_store\\auth.json',
      n: 3
    })
    expect(out).toContain('<SCRATCH>\\\\AppData')
  })

  it('changes only paths rooted at a placeholder', () => {
    const text = 'Progress: 12.34 123/456 at /var/x and a/b <HOME>/y z'
    expect(twinFor('win32', text)).toBe(
      'Progress: 12.34 123/456 at /var/x and a/b <HOME>\\y z'
    )
    expect(twinFor('linux', 'no paths here: 1/2')).toBe('no paths here: 1/2')
  })

  it('keeps every parser match count equal', () => {
    const text =
      '<HOME>/Library/Application Support/gamelib/x\nProgress: 12.34 123/456 \nnull\n'
    for (const os of ['win32', 'linux'] as const) {
      expect(parserMatchCounts(twinFor(os, text))).toEqual(
        parserMatchCounts(text)
      )
    }
  })
})

describe('redactExchange', () => {
  const raw: RawExchange = {
    id: 'ex-1',
    request: {
      method: 'GET',
      url: `https://galaxy-library.gog.com/users/${USER_ID}/releases`,
      headers: {
        Authorization: 'Bearer abc.def',
        'X-GOG-Library-Cert': 'cert-value',
        Cookie: 'sid=1',
        'Accept-Encoding': 'gzip'
      }
    },
    response: {
      status: 200,
      headers: {
        'Content-Type': 'application/json',
        ETag: '"abc"',
        'Set-Cookie': 'sid=2',
        Date: 'Mon'
      },
      body: `{"items":[{"external_id":"1","certificate":"c3VwZXI=","owner":"PlantGamer"}],"user":"${USER_ID}"}`
    }
  }

  it('sets Authorization to REDACTED, drops cookies and unlisted headers', () => {
    const out = redactExchange(raw, LITERALS, ROOTS, emptyCounts())
    expect(out.request.headers).toEqual({
      Authorization: 'REDACTED',
      'X-GOG-Library-Cert': PLACEHOLDERS.token
    })
    expect(out.response.headers).toEqual({
      'Content-Type': 'application/json',
      ETag: '"abc"'
    })
  })

  it('runs the redaction over the url and the bodies, and masks a certificate', () => {
    const out = redactExchange(raw, LITERALS, ROOTS, emptyCounts())
    expect(out.request.url).toBe(
      `https://galaxy-library.gog.com/users/${PLACEHOLDERS.userId}/releases`
    )
    expect(out.response.body).toBe(
      `{"items":[{"external_id":"1","certificate":"${PLACEHOLDERS.token}","owner":"${PLACEHOLDERS.username}"}],"user":"${PLACEHOLDERS.userId}"}`
    )
    expect(out.response.status).toBe(200)
    expect(out.id).toBe('ex-1')
  })

  it('keeps a request body, redacted', () => {
    const post: RawExchange = {
      ...raw,
      request: { ...raw.request, method: 'POST', body: `{"u":"${USER_ID}"}` }
    }
    expect(
      redactExchange(post, LITERALS, ROOTS, emptyCounts()).request.body
    ).toBe(`{"u":"${PLACEHOLDERS.userId}"}`)
  })
})

describe('parserMatchCounts', () => {
  const progress = [
    '[PROGRESS] INFO: Progress: 12.34 123/456 , Running for 00:00:10, ETA: 00:01:23',
    '[PROGRESS] INFO:  = Downloaded: 12.5 MiB, Written: 10.0 MiB',
    '[PROGRESS] INFO:  + Download\t- 3.20 MiB/s (raw) / 3.10 MiB/s (decompressed)',
    '[PROGRESS] INFO:  + Disk\t- 9.90 MiB/s (write) / 0.00 MiB/s (read)',
    'null',
    `${MARKER_REFRESH_FAILURE}`
  ].join('\n')

  it('counts the five progress regexes, the resume regex, the marker and a bare null line', () => {
    expect(parserMatchCounts(progress)).toEqual({
      percent: 1,
      eta: 1,
      bytes: 1,
      downSpeed: 1,
      diskSpeed: 1,
      progressTotals: 1,
      refreshFailure: 1,
      nullLine: 1
    })
  })

  it('is equal before and after redaction', () => {
    const planted = `${progress}\n[x] INFO: /Users/plantuser ${USER_ID} PlantGamer`
    const chunks = [chunk(planted.slice(0, 40)), chunk(planted.slice(40))]
    const redacted = redactChunks(chunks, LITERALS, ROOTS).chunks
    expect(
      matchCountDifferences(
        chunkMatchCounts(chunks),
        chunkMatchCounts(redacted)
      )
    ).toEqual([])
  })

  it('names a regex whose count a bad redaction changed', () => {
    const raw = chunkMatchCounts([chunk('null\n', 'stdout')])
    const bad = chunkMatchCounts([chunk('<TOKEN>\n', 'stdout')])
    expect(matchCountDifferences(raw, bad)).toEqual(['stdout.nullLine'])
  })

  it('the marker equals the one the TypeScript classifier uses', () => {
    expect(MARKER_REFRESH_FAILURE).toBe(GOG_REFRESH_CONNECTION_FAILURE_MARKER)
  })

  it('the marker equals the one the Rust sign-in probe uses (92.1-16: `auth/probe.rs`)', () => {
    const probe = readFileSync(
      join(
        __dirname,
        '..',
        '..',
        'src-tauri/crates/gamelib-gog/src/auth/probe.rs'
      ),
      'utf8'
    )
    expect(probe).toContain(
      `GOG_REFRESH_CONNECTION_FAILURE_MARKER: &str = "${MARKER_REFRESH_FAILURE}"`
    )
  })

  // 92.1-16 (92-05 owed line): the TypeScript the regexes were copied from (`gog/games.ts`, `gog/resumeProgress.ts`) is deleted, so
  // each regex source is pinned against the Rust parser that owns the pattern now, `gamelib-gog/src/parse/progress.rs`.
  describe('each regex source equals the Rust parser pattern', () => {
    const rust = readFileSync(
      join(
        __dirname,
        '..',
        '..',
        'src-tauri/crates/gamelib-gog/src/parse/progress.rs'
      ),
      'utf8'
    )
      .replace(/\/\*[\s\S]*?\*\//g, '')
      .replace(/^\s*\/\/.*$/gm, '')

    /**
     * The Rust twin of a JS regex source, spelled the way `progress.rs` writes it: `\d` is `[0-9]`, `\.` is `[.]`, `\/` is `/`, `\S` is
     * the `NON_SPACE` class and a bare `.` is the `DOT` class (Rust's `.` matches a line terminator the JS one does not); a pattern
     * that names a class is a `format!`, one that does not is a `String::from`.
     */
    function rustTwin(source: string): string {
      let out = ''
      for (let i = 0; i < source.length; i++) {
        const c = source.charAt(i)
        if (c === '\\') {
          const next = source.charAt(++i)
          if (next === 'd') out += '[0-9]'
          else if (next === '.') out += '[.]'
          else if (next === '/') out += '/'
          else if (next === 'S') out += '{NON_SPACE}'
          else if (next === 't') out += '\\\\t'
          else throw new Error(`no Rust twin for the escape \\${next}`)
        } else if (c === '.') {
          out += '{DOT}'
        } else {
          out += c
        }
      }
      return out.includes('{') ? `format!("${out}")` : `String::from("${out}")`
    }

    it.each([
      'percent',
      'eta',
      'bytes',
      'downSpeed',
      'diskSpeed',
      'progressTotals'
    ] as const)('%s', (name) => {
      // The capture tool counts with `g`; only the pattern text is compared.
      expect(rust).toContain(rustTwin(PARSER_REGEXES[name].source))
    })

    it('the translation sees a changed pattern: a planted drift is not found in the Rust source', () => {
      expect(rust).not.toContain(rustTwin('Progress: (\\d+\\.\\d+) X'))
    })
  })
})

describe('leftoverLiterals', () => {
  it('finds a literal that straddled a chunk boundary, by label only', () => {
    const chunks = [chunk('Plant'), chunk('Gamer says hi')]
    const redacted = redactChunks(chunks, LITERALS, ROOTS).chunks
    const joined = redacted.map((c) => c.text).join('')
    expect(leftoverLiterals(joined, LITERALS, ROOTS)).toEqual(['username'])
  })

  it('finds a planted literal in a path and passes a clean text', () => {
    expect(
      leftoverLiterals(
        '/var/folders/zz/T/gamelib-gog-capture-AbC123/x',
        LITERALS,
        ROOTS
      )
    ).toEqual(['scratch'])
    expect(
      leftoverLiterals(`id ${USER_ID} ${GALAXY_ID}`, LITERALS, ROOTS)
    ).toEqual(['userId', 'galaxyUserId'])
    expect(
      leftoverLiterals('<HOME>/x <SCRATCH> <USER_ID>', LITERALS, ROOTS)
    ).toEqual([])
  })
})

/**
 * T-92-18: the capture tool only READS the real `gog_store`. Every call of its one accessor must be the first
 * argument of a read verb or of the `cpSync` that copies `auth.json` into the scratch profile, and the raw path
 * constant is named nowhere else.
 */
describe('the real-store source scan', () => {
  const READ_VERBS =
    'readFileSync|existsSync|statSync|readdirSync|readJson|cpSync|lstatSync|accessSync'
  const stripComments = (source: string): string =>
    source.replace(/\/\*[\s\S]*?\*\//g, '').replace(/^\s*\/\/.*$/gm, '')

  /** The ways the real-store path is used that are not a read; empty when the source is clean. */
  function realStoreViolations(source: string): string[] {
    const text = stripComments(source)
    const broken: string[] = []
    const accessor = [...text.matchAll(/realStorePath\(/g)]
    for (const match of accessor) {
      const before = text.slice(0, match.index)
      const isDeclaration = /function\s+$/.test(before)
      const isRead = new RegExp(`(?:${READ_VERBS})\\(\\s*$`).test(before)
      if (!isDeclaration && !isRead) broken.push('a call that is not a read')
    }
    // The constant: its declaration and the accessor's own `join`, nothing else.
    const constant = [...text.matchAll(/\bREAL_STORE\b/g)].length
    if (constant !== 2) broken.push('REAL_STORE named outside its two places')
    return broken
  }

  const source = readFileSync(
    join(__dirname, '..', 'captureGogTranscripts.ts'),
    'utf8'
  )

  it('every use of the real store is a read or the cpSync source', () => {
    expect(realStoreViolations(source)).toEqual([])
    // The scan is not blind: the tool does read and copy from the real store.
    expect(source).toMatch(/cpSync\(\s*realStorePath\('auth\.json'\)/)
    expect(
      [...stripComments(source).matchAll(/realStorePath\(/g)].length
    ).toBeGreaterThanOrEqual(6)
  })

  it('can fail on planted writes and a stray use of the constant', () => {
    const planted = [
      "writeFileSync(realStorePath('auth.json'), x)",
      "renameSync(realStorePath('a'), b)",
      "const p = realStorePath('auth.json')",
      "rmSync(realStorePath('x'))"
    ]
    for (const line of planted) {
      expect(realStoreViolations(`${line}\nREAL_STORE REAL_STORE`)).toEqual([
        'a call that is not a read'
      ])
    }
    expect(
      realStoreViolations(
        "function realStorePath() {}\nconst REAL_STORE = 1\njoin(REAL_STORE)\nreadFileSync(realStorePath('x'))"
      )
    ).toEqual([])
    expect(
      realStoreViolations("readFileSync(realStorePath('x'))\nREAL_STORE")
    ).toEqual(['REAL_STORE named outside its two places'])
  })
})
