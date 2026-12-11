/**
 * The GOG oracle harness and its scripted seams (92-06 Task 2).
 *
 * Pinned here: a hand edit of a golden fails compare mode, a missing golden fails naming the write variable, the manifest
 * guard (an empty list, a lowered floor, an extra file), an unscripted runner, Rust, HTTP or login window call rejects naming
 * no argv, query, header or url, an HTTP exchange is recorded in the Replay shape with its secrets redacted and a recorded set
 * replays in order, a case sees UTC, the pinned date and the injected platform and puts all three back with the profile
 * directory gone, and `fragment` keeps each pipe's text in every mode.
 *
 * No module mock: the goldens a test writes go to a scratch root inside a `createFakeHomeProfile()` tree (D-18).
 */
import axios from 'axios'
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'fs'
import { join } from 'path'
import { createFakeHomeProfile } from 'backend/testUtils/fakeHomeProfile'
import { axiosClient } from 'backend/utils'
import { LogPrefix } from 'backend/logger/constants'
import * as environment from 'backend/constants/environment'
import {
  assertManifest,
  expectEmptyCasesToFail,
  fragment,
  loadTranscript,
  PINNED_NOW_MS,
  recordDelta,
  syncManifest,
  withGogOracleProfile,
  writeOrCompareGolden,
  type FragmentMode,
  type GogGoldenOptions
} from '../harness'
import { loadRecordedExchanges } from '../scriptedHttp'
import { subcommandOf } from '../scriptedRunner'

describe('golden compare and write', () => {
  const scratch = createFakeHomeProfile({ prefix: 'gamelib-gog-harness-' })
  let root: string
  let write: GogGoldenOptions
  let compare: GogGoldenOptions
  let n = 0
  beforeEach(() => {
    n += 1
    root = join(scratch.root, `golden-${n}`)
    mkdirSync(root, { recursive: true })
    write = { root, mode: 'write' }
    compare = { root, mode: 'compare' }
  })
  afterAll(() => scratch.dispose())

  it('a recorded golden compares clean and a hand edit of one byte fails compare mode', () => {
    writeOrCompareGolden('runner', 'info--darwin', { argv: ['info'] }, write)
    writeOrCompareGolden('runner', 'info--darwin', { argv: ['info'] }, compare)
    const file = join(root, 'golden', 'runner', 'info--darwin.json')
    writeFileSync(file, readFileSync(file, 'utf8').replace('info', 'infa'))
    expect(() =>
      writeOrCompareGolden(
        'runner',
        'info--darwin',
        { argv: ['info'] },
        compare
      )
    ).toThrow()
  })

  it('a missing golden fails compare mode and names the write variable', () => {
    expect(() =>
      writeOrCompareGolden('runner', 'none--darwin', {}, compare)
    ).toThrow(/GAMELIB_WRITE_GOG_GOLDEN=1/)
  })

  it('a case id that is not one plain segment is refused', () => {
    expect(() => writeOrCompareGolden('runner', '../x', {}, write)).toThrow(
      /not a plain name/
    )
  })

  it('assertManifest fails on an empty case list, on a lowered floor and on an extra file', () => {
    writeOrCompareGolden('runner', 'a', 1, write)
    writeOrCompareGolden('runner', 'b', 2, write)
    writeOrCompareGolden('runner', 'stale', 3, write)
    // An extra file: a golden no case produces.
    syncManifest('runner', ['a', 'b'], 2, {}, write)
    writeOrCompareGolden('runner', 'extra', 4, write)
    expect(() => assertManifest('runner', ['a', 'b'], 2, compare)).toThrow()
    syncManifest('runner', ['a', 'b'], 2, {}, write)
    expect(existsSync(join(root, 'golden', 'runner', 'stale.json'))).toBe(false)
    expect(existsSync(join(root, 'golden', 'runner', 'extra.json'))).toBe(false)
    expect(assertManifest('runner', ['a', 'b'], 2, compare)).toMatchObject({
      count: 2,
      floor: 2
    })
    // The floor is never lowered by a rewrite, so the committed one stays 2 ...
    syncManifest('runner', ['a'], 1, {}, write)
    expect(
      JSON.parse(
        readFileSync(join(root, 'golden', 'runner', 'MANIFEST.json'), 'utf8')
      )
    ).toEqual({ count: 1, floor: 2 })
    // ... and a lowered floor in the file fails against the floor the test carries.
    writeFileSync(
      join(root, 'golden', 'runner', 'MANIFEST.json'),
      '{ "count": 1, "floor": 1 }\n'
    )
    expect(() => assertManifest('runner', ['a'], 2, compare)).toThrow(
      /below the floor/
    )
    // An empty case list fails the floor.
    expectEmptyCasesToFail('runner', 2)
    expect(() => assertManifest('runner', [], 2, compare)).toThrow(
      /below the floor/
    )
  })

  it('a delta needs a reason and the file stays sorted', () => {
    expect(() => recordDelta('runner', 'b', '  ', write)).toThrow(/reason/)
    recordDelta('runner', 'b', 'two', write)
    recordDelta('runner', 'a', 'one', write)
    expect(
      readFileSync(join(root, 'golden', 'runner', 'deltas.json'), 'utf8')
    ).toBe('{\n  "a": "one",\n  "b": "two"\n}\n')
  })
})

describe('an unscripted seam rejects, naming nothing a secret could be in', () => {
  const SECRET = 'SECRET-VALUE-9f2c'

  it('the runner: names the channel and the subcommand only', async () => {
    await withGogOracleProfile(async (profile) => {
      const error = await profile.deps.commandRunner
        .callRunner(
          [
            '--auth-config-path',
            `/x/${SECRET}/auth.json`,
            'auth',
            '--code',
            SECRET
          ],
          { name: 'gog', logPrefix: LogPrefix.Gog, bin: 'gogdl', dir: '/x' },
          { env: { GOG_TEST_ENV: SECRET }, abortId: SECRET }
        )
        .then(
          () => undefined,
          (rejected: Error) => rejected
        )
      expect(error?.message).toBe(
        'unscripted rustInvoke channel: launch_runner_call (subcommand "auth")'
      )
      expect(error?.message).not.toContain(SECRET)
      // The call is still recorded, with its argv as it was sent.
      expect(profile.runnerCalls).toHaveLength(1)
    })
  })

  it('Rust: names the channel only', async () => {
    await withGogOracleProfile(async (profile) => {
      await expect(
        profile.deps.requestRustInvoke(
          'some_unscripted_channel' as never,
          [SECRET] as never
        )
      ).rejects.toThrow(
        'unscripted rustInvoke channel: some_unscripted_channel'
      )
      await expect(
        profile.deps.requestRustInvoke(
          'some_unscripted_channel' as never,
          [SECRET] as never
        )
      ).rejects.not.toThrow(SECRET)
    })
  })

  it('HTTP: names the method, host and path only, through axios and through axiosClient', async () => {
    await withGogOracleProfile(async () => {
      for (const client of [axios, axiosClient]) {
        const error = await client
          .get(`https://api.example.test/v1/thing?token=${SECRET}`, {
            headers: { authorization: `Bearer ${SECRET}` }
          })
          .then(
            () => undefined,
            (rejected: Error) => rejected
          )
        expect(error?.message).toBe(
          'unscripted http request: GET api.example.test/v1/thing'
        )
      }
    })
  })

  it('the login window: names the seam method only', async () => {
    await withGogOracleProfile(async (profile) => {
      const seam = profile.deps.loginWindowSeam.getOrThrow()
      const error = await seam
        .open(`https://login.example.test/${SECRET}`, {
          visible: false,
          userAgent: SECRET
        })
        .then(
          () => undefined,
          (rejected: Error) => rejected
        )
      expect(error?.message).toBe('unscripted login window seam method: open')
      expect(profile.loginWindow).toHaveLength(1)
      expect(profile.loginWindow[0]?.method).toBe('open')
    })
  })

  it('a scripted step answers once, in order, and a step never used fails expectAllConsumed', async () => {
    await withGogOracleProfile(async (profile) => {
      profile.scriptRunner([
        {
          subcommand: 'auth',
          reply: {
            source: 'synthetic',
            chunks: [{ pipe: 'stdout', text: '{}\n' }]
          }
        },
        { subcommand: 'info', reply: { source: 'synthetic', chunks: [] } }
      ])
      const result = await profile.deps.commandRunner.callRunner(
        ['--auth-config-path', '/x/auth.json', 'auth'],
        { name: 'gog', logPrefix: LogPrefix.Gog, bin: 'gogdl', dir: '/x' },
        {}
      )
      expect(result.stdout).toBe('{}')
      expect(() => profile.rust.expectAllConsumed()).toThrow(/"info"/)
      expect(subcommandOf(['--auth-config-path', '/x', '--version'])).toBe(
        '--version'
      )
    })
  })
})

describe('the HTTP seam records Replay-shaped exchanges and replays a recorded set in order', () => {
  it('records the pinned headers with the secrets redacted, and a query secret too', async () => {
    await withGogOracleProfile(async (profile) => {
      profile.scriptHttp([
        {
          method: 'GET',
          url: 'https://api.example.test/v1/thing',
          headers: { 'content-type': 'application/json' },
          body: '{"ok":true}'
        },
        {
          method: 'POST',
          url: 'https://api.example.test/v1/thing',
          status: 503,
          synthetic: true
        }
      ])
      const first = await axios.get(
        'https://api.example.test/v1/thing?key=SECRET&page=2',
        {
          headers: {
            Authorization: 'Bearer SECRET',
            'X-Auth-Token': 'SECRET',
            'X-GOG-Library-Cert': 'SECRET',
            'User-Agent': 'oracle-test',
            'X-Not-Pinned': 'dropped'
          }
        }
      )
      expect(first.data).toEqual({ ok: true })
      await expect(
        axiosClient.post('https://api.example.test/v1/thing', { a: 1 })
      ).rejects.toMatchObject({ response: { status: 503 } })
      profile.http.expectAllConsumed()
      expect(profile.http.exchanges).toEqual([
        {
          id: 'ex-1',
          request: {
            method: 'GET',
            url: 'https://api.example.test/v1/thing?key=REDACTED&page=2',
            headers: {
              authorization: 'REDACTED',
              'user-agent': 'oracle-test',
              'x-auth-token': 'REDACTED',
              'x-gog-library-cert': '<TOKEN>'
            }
          },
          response: {
            status: 200,
            headers: { 'content-type': 'application/json' },
            bodyFile: 'body-1.json'
          }
        },
        {
          id: 'ex-2',
          request: {
            method: 'POST',
            url: 'https://api.example.test/v1/thing',
            headers: {
              'content-type': 'application/json',
              // `axiosClient` carries its own default User-Agent, which a recording keeps.
              'user-agent': expect.stringMatching(/^GameLib\//)
            },
            body: '{"a":1}'
          },
          response: { status: 503, headers: {} },
          synthetic: true
        }
      ])
      expect(profile.http.bodies.get('body-1.json')?.toString('utf8')).toBe(
        '{"ok":true}'
      )
      expect(JSON.stringify(profile.http.exchanges)).not.toContain('SECRET')
    })
  })

  it('a transport failure is recorded as a networkError exchange and the caller sees no response', async () => {
    await withGogOracleProfile(async (profile) => {
      profile.scriptHttp([
        {
          method: 'GET',
          url: 'https://api.example.test/down',
          networkError: true,
          synthetic: true
        }
      ])
      const error = (await axios
        .get('https://api.example.test/down')
        .catch((rejected: unknown) => rejected)) as {
        response?: unknown
        code?: string
      }
      expect(error.response).toBeUndefined()
      expect(error.code).toBe('ERR_NETWORK')
      expect(profile.http.exchanges[0]).toMatchObject({
        networkError: true,
        synthetic: true,
        response: { status: 0 }
      })
    })
  })

  it('loadRecordedExchanges replays a captured set in order, and both adapters are back afterwards', async () => {
    const before = [axios.defaults.adapter, axiosClient.defaults.adapter]
    const scratch = createFakeHomeProfile({ prefix: 'gamelib-gog-http-' })
    try {
      const dir = join(scratch.root, 'case')
      mkdirSync(dir, { recursive: true })
      writeFileSync(
        join(dir, 'exchanges.json'),
        JSON.stringify([
          {
            id: 'ex-1',
            request: {
              method: 'GET',
              url: 'https://api.example.test/list',
              headers: {}
            },
            response: { status: 200, headers: {}, bodyFile: 'body-1.json' }
          },
          {
            id: 'ex-2',
            request: {
              method: 'GET',
              url: 'https://api.example.test/list',
              headers: {}
            },
            response: { status: 200, headers: {}, bodyFile: 'body-2.json' }
          }
        ])
      )
      writeFileSync(join(dir, 'body-1.json'), '"one"')
      writeFileSync(join(dir, 'body-2.json'), '"two"')
      await withGogOracleProfile(async (profile) => {
        profile.scriptHttp(loadRecordedExchanges(dir))
        const a = await axios.get('https://api.example.test/list?page=1')
        const b = await axiosClient.get('https://api.example.test/list?page=2')
        expect([a.data, b.data]).toEqual(['one', 'two'])
        profile.http.expectAllConsumed()
      })
      writeFileSync(
        join(dir, 'exchanges.json'),
        JSON.stringify([
          {
            id: 'ex-1',
            request: {
              method: 'GET',
              url: 'https://api.example.test/x',
              headers: {}
            },
            response: { status: 200, headers: {}, bodyFile: '../escape.json' }
          }
        ])
      )
      expect(() => loadRecordedExchanges(dir)).toThrow(/not a plain name/)
    } finally {
      scratch.dispose()
    }
    expect([axios.defaults.adapter, axiosClient.defaults.adapter]).toEqual(
      before
    )
  })
})

describe('the case environment', () => {
  it('runs in UTC at the pinned date on the injected platform, then puts all three back and removes the profile', async () => {
    const hostPlatform = process.platform
    const hostOffset = new Date(2026, 5, 1).getTimezoneOffset()
    const hostNow = Date.now()
    let home = ''
    await withGogOracleProfile(
      (profile) => {
        home = profile.home
        expect(existsSync(home)).toBe(true)
        expect(new Date(2026, 5, 1).getTimezoneOffset()).toBe(0)
        expect(Date.now()).toBe(PINNED_NOW_MS)
        expect(profile.clock.now()).toBe(PINNED_NOW_MS)
        expect(process.platform).toBe('win32')
        expect(environment.isWindows).toBe(true)
        expect(environment.isMac).toBe(false)
        expect(environment.isLinux).toBe(false)
        expect(profile.platform).toBe('win32')
      },
      { platform: 'win32' }
    )
    expect(process.platform).toBe(hostPlatform)
    expect(environment.isWindows).toBe(hostPlatform === 'win32')
    expect(new Date(2026, 5, 1).getTimezoneOffset()).toBe(hostOffset)
    expect(Math.abs(Date.now() - hostNow)).toBeLessThan(60_000)
    expect(Date.now()).not.toBe(PINNED_NOW_MS)
    expect(existsSync(home)).toBe(false)
  })

  it('restores everything and removes the profile when the case throws', async () => {
    const hostPlatform = process.platform
    let home = ''
    await expect(
      withGogOracleProfile(
        (profile) => {
          home = profile.home
          throw new Error('boom')
        },
        { platform: 'linux' }
      )
    ).rejects.toThrow('boom')
    expect(process.platform).toBe(hostPlatform)
    expect(existsSync(home)).toBe(false)
  })

  it('every case gets a fresh profile', async () => {
    const homes = new Set<string>()
    for (let i = 0; i < 2; i += 1) {
      await withGogOracleProfile((profile) => {
        homes.add(profile.home)
      })
    }
    expect(homes.size).toBe(2)
  })

  it('normalises the profile paths to placeholders', async () => {
    await withGogOracleProfile((profile) => {
      const text = profile.normalise(
        `${profile.gogdlConfigPath} ${profile.toolsPath} ${join(profile.home, 'x')}`
      )
      expect(text).toBe('<CONFIG>/heroic_gogdl <TOOLS> <HOME>/x')
      expect(text).not.toContain(profile.home)
    })
  })
})

describe('fragment', () => {
  const chunks = [
    { pipe: 'stderr' as const, text: 'one\ntw' },
    { pipe: 'stdout' as const, text: '{"a":\n1}\n' },
    { pipe: 'stderr' as const, text: 'o\n' }
  ]
  const perPipe = (
    pieces: Array<{ pipe: string; text: string }>,
    pipe: string
  ) =>
    pieces
      .filter((piece) => piece.pipe === pipe)
      .map((piece) => piece.text)
      .join('')

  it.each<FragmentMode>(['recorded', 'line', 'whole', 'split-mid-line'])(
    '%s keeps the text of each pipe, and with crlf each newline is CRLF',
    (mode) => {
      for (const crlf of [false, true]) {
        const pieces = fragment(chunks, mode, { crlf })
        const expectText = (pipe: 'stdout' | 'stderr') => {
          const joined = chunks
            .filter((chunk) => chunk.pipe === pipe)
            .map((chunk) => chunk.text)
            .join('')
          return crlf ? joined.replace(/\n/g, '\r\n') : joined
        }
        expect(perPipe(pieces, 'stdout')).toBe(expectText('stdout'))
        expect(perPipe(pieces, 'stderr')).toBe(expectText('stderr'))
      }
    }
  )

  it('line cuts at newlines and split-mid-line cuts each line in two', () => {
    expect(fragment(chunks, 'line').map((piece) => piece.text)).toEqual([
      'one\n',
      '{"a":\n',
      '1}\n',
      'two\n'
    ])
    expect(
      fragment([{ pipe: 'stdout', text: 'abcd\n' }], 'split-mid-line').map(
        (piece) => piece.text
      )
    ).toEqual(['ab', 'cd\n'])
  })

  it('a transcript that is not committed is refused by name', () => {
    expect(() => loadTranscript('no-such-case')).toThrow(/no-such-case/)
    expect(loadTranscript('version').meta.exit).toEqual({
      code: 0,
      signal: null
    })
  })
})
