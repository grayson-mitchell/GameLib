/**
 * 91-03: the redaction `meta/captureLegendaryTranscripts.ts` applies to a real legendary run before
 * anything is written. Synthetic inputs only: every value below is invented for the test.
 */
import { readFileSync } from 'fs'
import { join } from 'path'
import {
  MARKER_AUTH_FAILURE,
  MARKER_LOGIN_FAILED,
  MARKER_NETWORK_FAILURE,
  PLACEHOLDERS,
  chunkMatchCounts,
  leftoverLiterals,
  matchCountDifferences,
  parserMatchCounts,
  redactChunks,
  type Chunk,
  type RedactLiterals,
  type RedactRoots
} from '../legendaryRedact'

const ACCOUNT_ID = '0123456789abcdef0123456789abcdef'
const LITERALS: RedactLiterals = {
  accountId: ACCOUNT_ID,
  displayName: 'Plant Person',
  emails: ['plant.person@mail.test']
}
const ROOTS: RedactRoots = {
  home: ['/Users/plantuser'],
  userName: 'plantuser',
  scratch: ['/var/folders/zz/T/gamelib-fakehome-AbC123'],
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
  it('replaces the account id, the display name and an email', () => {
    expect(redactOne(`id ${ACCOUNT_ID}`)).toBe(`id ${PLACEHOLDERS.accountId}`)
    expect(redactOne('hello Plant Person!')).toBe(
      `hello ${PLACEHOLDERS.displayName}!`
    )
    expect(redactOne('mail plant.person@mail.test now')).toBe(
      `mail ${PLACEHOLDERS.email} now`
    )
    expect(redactOne('other someone@else.test')).toBe(
      `other ${PLACEHOLDERS.email}`
    )
  })

  it('replaces a percent-encoded display name and email', () => {
    expect(redactOne('/u/Plant%20Person/x')).toBe(
      `/u/${PLACEHOLDERS.displayName}/x`
    )
    expect(redactOne('/u/plant.person%40mail.test/x')).toBe(
      `/u/${PLACEHOLDERS.email}/x`
    )
  })

  it('does not replace a display name inside a longer word', () => {
    expect(redactOne('Plant Personality')).toBe('Plant Personality')
  })

  it('replaces token fields, eg1~ runs and JWT-shaped runs', () => {
    expect(
      redactOne('{"access_token": "abc.def", "refresh_token": "ghi"}')
    ).toBe(
      `{"access_token": "${PLACEHOLDERS.token}", "refresh_token": "${PLACEHOLDERS.token}"}`
    )
    expect(redactOne('Bearer eg1~abc123_-.xyz')).toBe(
      `Bearer ${PLACEHOLDERS.token}`
    )
    expect(redactOne('t=eyJhbGciOi.eyJzdWIiOi.c2lnbmF0dXJl;')).toBe(
      `t=${PLACEHOLDERS.token};`
    )
    expect(redactOne('{\\"exchange_code\\": \\"deadbeef\\"}')).toBe(
      `{\\"exchange_code\\": \\"${PLACEHOLDERS.token}\\"}`
    )
  })

  it('replaces the launch auth parameters and leaves the other parameters alone', () => {
    const out = redactOne(
      '-AUTH_LOGIN=unused -AUTH_PASSWORD=9f8e7d6c -AUTH_TYPE=exchangecode -epicusername=Somebody -epicuserid=1a2b3c -epiclocale=en'
    )
    expect(out).toBe(
      `-AUTH_LOGIN=unused -AUTH_PASSWORD=${PLACEHOLDERS.token} -AUTH_TYPE=exchangecode -epicusername=${PLACEHOLDERS.displayName} -epicuserid=${PLACEHOLDERS.accountId} -epiclocale=en`
    )
    // A python-repr list: the quote after the value survives.
    expect(redactOne("['-AUTH_PASSWORD=9f8e7d6c', '-x']")).toBe(
      `['-AUTH_PASSWORD=${PLACEHOLDERS.token}', '-x']`
    )
  })

  it('replaces the home directory, the user name, the scratch path and the repo path', () => {
    expect(redactOne('/Users/plantuser/Library/x')).toBe(
      `${PLACEHOLDERS.home}/Library/x`
    )
    expect(redactOne('owner plantuser here')).toBe(
      `owner ${PLACEHOLDERS.home} here`
    )
    expect(redactOne('/var/folders/zz/T/gamelib-fakehome-AbC123/cfg')).toBe(
      `${PLACEHOLDERS.scratch}/cfg`
    )
    expect(redactOne('/work/GameLib/public/bin')).toBe(
      `${PLACEHOLDERS.repo}/public/bin`
    )
  })

  it('leaves a progress line unchanged and counts nothing for it', () => {
    const line =
      '[DLManager] INFO: = Progress: 12.34% (123/456), Running for 00:00:10, ETA: 00:01:23\n'
    const out = redactChunks([chunk(line)], LITERALS, ROOTS)
    expect(out.chunks[0]?.text).toBe(line)
    expect(Object.values(out.replaced).every((n) => n === 0)).toBe(true)
  })

  it('keeps chunk boundaries, pipes and delays', () => {
    const chunks: Chunk[] = [
      { pipe: 'stdout', text: 'a Plant Person', delayMs: 5 },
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
      [chunk(`Plant Person ${ACCOUNT_ID} eg1~x /Users/plantuser/y`)],
      LITERALS,
      ROOTS
    )
    expect(out.replaced).toMatchObject({
      accountId: 1,
      displayName: 1,
      token: 1,
      home: 1
    })
  })
})

describe('parserMatchCounts', () => {
  const progress = [
    '[DLManager] INFO: = Progress: 12.34% (123/456), Running for 00:00:10, ETA: 00:01:23',
    '[DLManager] INFO:  - Downloaded: 12.5 MiB, Written: 10.0 MiB',
    '[DLManager] INFO:  - Download\t- 3.20 MiB/s (raw) / 3.10 MiB/s (decompressed)',
    '[DLManager] INFO:  - Disk\t- 9.90 MiB/s (write) / 0.00 MiB/s (read)',
    '[cli] INFO: Download size: 1234.5 MiB (Compression savings: 10%)',
    '[Core] ERROR: something broke',
    'MemoryError: nope',
    'Overlay enabled: Yes',
    `${MARKER_AUTH_FAILURE} ${MARKER_NETWORK_FAILURE} ${MARKER_LOGIN_FAILED}`
  ].join('\n')

  it('counts the progress regexes, the error shapes and the three markers', () => {
    expect(parserMatchCounts(progress)).toEqual({
      downloadSize: 1,
      eta: 1,
      downloaded: 1,
      downSpeed: 1,
      diskSpeed: 1,
      overlayEnabled: 1,
      errorLine: 1,
      memoryError: 1,
      authFailure: 1,
      networkFailure: 1,
      loginFailed: 1
    })
  })

  it('is equal before and after redaction on a progress transcript', () => {
    const planted = `${progress}\n[x] INFO: /Users/plantuser ${ACCOUNT_ID} Plant Person`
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
    const raw = chunkMatchCounts([chunk('[Core] ERROR: x')])
    const bad = chunkMatchCounts([chunk('[Core] x')])
    expect(matchCountDifferences(raw, bad)).toEqual(['stderr.errorLine'])
  })

  // 92.3-19: the TypeScript classifier these two markers were pinned to is deleted; Rust's sign-in probe owns them now.
  it('the markers equal the ones the Rust sign-in probe reads (`auth/probe.rs`)', () => {
    const probe = readFileSync(
      join(
        __dirname,
        '..',
        '..',
        'src-tauri',
        'crates',
        'gamelib-legendary',
        'src',
        'auth',
        'probe.rs'
      ),
      'utf8'
    )
    expect(probe).toContain(
      `AUTH_FAILURE_MARKER: &str = "${MARKER_AUTH_FAILURE}"`
    )
    expect(probe).toContain(
      `NETWORK_FAILURE_MARKER: &str = "${MARKER_NETWORK_FAILURE}"`
    )
  })
})

describe('leftoverLiterals', () => {
  it('finds a literal that straddled a chunk boundary, by label only', () => {
    const chunks = [chunk('Plant Pe'), chunk('rson says hi')]
    const redacted = redactChunks(chunks, LITERALS, ROOTS).chunks
    const joined = redacted.map((c) => c.text).join('')
    expect(leftoverLiterals(joined, LITERALS, ROOTS)).toEqual(['displayName'])
  })

  it('finds a planted literal in a path and passes a clean text', () => {
    expect(
      leftoverLiterals(
        '/var/folders/zz/T/gamelib-fakehome-AbC123/x',
        LITERALS,
        ROOTS
      )
    ).toEqual(['scratch'])
    expect(leftoverLiterals('<HOME>/x <SCRATCH>', LITERALS, ROOTS)).toEqual([])
  })
})
