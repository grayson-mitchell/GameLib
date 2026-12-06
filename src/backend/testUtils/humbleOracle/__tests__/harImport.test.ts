/**
 * The HAR converter (94-10 Task 2, D-05, T-94-19, T-94-66, T-94-67), against a synthetic HAR.
 *
 * Every secret and identity in the HAR built here is a planted literal, written to a temp
 * directory outside the repository. The suite proves that none of them reaches a written byte,
 * that ids are pseudonymised consistently between a flight answer and the next request's part `0`,
 * and that the webview wire shape is derived from the converted exchanges only. Nothing here is
 * a real capture, and no module is mocked.
 */
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'fs'
import { join } from 'path'
import { createFakeHomeProfile } from 'backend/testUtils/fakeHomeProfile'
import { literalsFrom } from '../literalScan'
import {
  assertHarOutsideRepo,
  convertHar,
  deriveWebviewWireHeaders,
  normalizeSyncCase,
  reduceDocumentBody,
  repoRoot,
  writeHarCase,
  type HarConversion,
  type HarExchange
} from '../harImport'

const ACCOUNT = 'Planted Person'
const EMAIL = 'planted.person@mail.test'
const COOKIE = 'SECRETCOOKIEVALUE123'
const COOKIE_ARRAY = 'COOKIEARRAYVALUE789'
const CSRF = 'SECRETCSRFVALUE456'
const SERVER_IP = '203.0.113.99'
const GAMEKEY_1 = 'AbCdEfGhIjKlMnOp1'
const GAMEKEY_2 = 'QrStUvWxYzAbCdEf2'
const KEY_ID_1 = 'portalrealkeyid01'
const KEY_ID_2 = 'secondrealkeyid02'
const KEY_FORMATTED = 'AAAAA-BBBBB-CCCCC'
const REDEMPTION_GAMEKEY = 'DDDDD-EEEEE-FFFFF'
const REDEMPTION_NOTE = 'ZZZZZ-INNER-NOTE'

const HOST = 'https://www.humblebundle.com'
const BOUNDARY = '----WebKitFormBoundaryPlanted01'

const literals = literalsFrom(ACCOUNT, EMAIL)

type Header = { name: string; value: string }

function multipartText(parts: readonly [string, string][]): string {
  return (
    parts
      .map(
        ([name, value]) =>
          `--${BOUNDARY}\r\nContent-Disposition: form-data; name="${name}"\r\n\r\n${value}\r\n`
      )
      .join('') + `--${BOUNDARY}--\r\n`
  )
}

// A real result item names the account (`userId`) and the entitlement (`productEntitlementId`) by uuid.
const USER_ID = '3f2a9c1e-7b44-4d0e-9a51-0c6e5d8b2f17'
const ENTITLEMENT_ID = '9b1d4e7a-2c63-4f08-8e35-6a0f1b7c4d92'

function resultRow(page: number): Record<string, unknown> {
  return {
    results: [
      {
        id: GAMEKEY_1,
        title: `Gift for ${ACCOUNT}`,
        userId: USER_ID,
        productEntitlementId: ENTITLEMENT_ID,
        entitlements: {
          keys: [
            {
              id: KEY_ID_1,
              title: 'Fake Game',
              keyIntegrationId: 'steam',
              gameKey: null,
              redemptionData: {
                keyFormatted: KEY_FORMATTED,
                gameKey: REDEMPTION_GAMEKEY,
                note: REDEMPTION_NOTE,
                count: 1
              }
            },
            {
              id: KEY_ID_2,
              title: 'Second Game',
              keyIntegrationId: 'epic_keyless',
              gameKey: null
            }
          ],
          downloads: []
        }
      },
      {
        id: GAMEKEY_2,
        title: 'Fake Bundle Two',
        entitlements: { keys: [], downloads: [] }
      }
    ],
    bundlesCount: 0,
    pagination: { page, totalPages: 2, totalDocs: 7 },
    success: true,
    requestId: String(page)
  }
}

const flightText = (page: number): string =>
  `0:${JSON.stringify({ a: '$@1', f: '', b: 'x', q: page > 1 ? `page=${page}` : '' })}\n1:${JSON.stringify(resultRow(page))}\n`

const fields = (page: number, root: string): [string, string][] => [
  ['_1_requestId', String(page)],
  ['_1_query', ''],
  ['_1_sort', 'mostRecent'],
  ['_1_cursor', String(5 * page)],
  ['_1_page', String(page)],
  ['_1_limit', '5'],
  ['_1_hideRevealed', 'false'],
  ['_1_hideExpired', 'false'],
  ['_1_dateExpires', ''],
  ['0', root]
]

const browserHeaders = (extra: Header[] = []): Header[] => [
  { name: ':authority', value: 'www.humblebundle.com' },
  { name: ':method', value: 'POST' },
  { name: ':path', value: '/home/library' },
  { name: ':scheme', value: 'https' },
  { name: 'accept', value: 'text/x-component' },
  { name: 'user-agent', value: 'Mozilla/5.0 (planted)' },
  { name: 'cookie', value: `_simpleauth_sess=${COOKIE}; tracker=${COOKIE}` },
  { name: 'x-csrf-token', value: CSRF },
  { name: 'x-user-email', value: EMAIL },
  { name: 'content-length', value: '1234' },
  ...extra
]

interface HarEntryInput {
  method: string
  url: string
  headers?: Header[]
  postData?: Record<string, unknown>
  status?: number
  responseHeaders?: Header[]
  content?: Record<string, unknown>
}

function entry(input: HarEntryInput): Record<string, unknown> {
  return {
    startedDateTime: '2026-11-28T10:00:00.000Z',
    time: 123,
    serverIPAddress: SERVER_IP,
    pageref: 'page_1',
    _initiator: { type: 'script', url: `${HOST}/home/library/${GAMEKEY_1}` },
    timings: { send: 1, wait: 2, receive: 3 },
    request: {
      method: input.method,
      url: input.url,
      headers: input.headers ?? [],
      cookies: [{ name: '_simpleauth_sess', value: COOKIE_ARRAY }],
      ...(input.postData ? { postData: input.postData } : {})
    },
    response: {
      status: input.status ?? 200,
      headers: input.responseHeaders ?? [],
      cookies: [{ name: 'tracker', value: COOKIE_ARRAY }],
      content: input.content ?? { size: 0, mimeType: 'text/plain' }
    }
  }
}

const documentHtml = (): string =>
  `<html><!-- signed in as ${ACCOUNT} --><body>` +
  `<script src="/_next/static/chunks/aaa.js"></script>` +
  `<script src="/_next/static/chunks/bbb.js"></script>` +
  `<script src="/_next/static/chunks/aaa.js"></script>` +
  `<p>${EMAIL}</p><a href="/home/library/${GAMEKEY_1}">order</a>` +
  `<script>self.__next_f.push([1,"{\\"gamekey\\":\\"${GAMEKEY_1}\\"}"])</script>` +
  `</body></html>`

function syntheticHar(): unknown {
  const page1Root = JSON.stringify([{ requestId: '0', results: [] }, '$K1'])
  const page2Root = JSON.stringify([resultRow(1), '$K1'])
  const flightHeaders: Header[] = [
    { name: 'content-type', value: 'text/x-component' },
    {
      name: 'set-cookie',
      value: `_simpleauth_sess=${COOKIE}; Path=/; HttpOnly`
    },
    { name: 'cf-ray', value: 'abc123' },
    { name: 'content-encoding', value: 'br' }
  ]
  const post = (page: number, root: string): Record<string, unknown> =>
    entry({
      method: 'POST',
      url: `${HOST}/home/library${page > 1 ? `?page=${page}` : ''}`,
      headers: browserHeaders([
        { name: 'next-action', value: 'a'.repeat(42) },
        { name: 'next-router-state-tree', value: '%5B%22%22%5D' },
        {
          name: 'content-type',
          value: `multipart/form-data; boundary=${BOUNDARY}`
        },
        {
          name: 'referer',
          value: `${HOST}/home/library${page > 1 ? `?page=${page}` : ''}`
        },
        { name: 'origin', value: HOST }
      ]),
      postData: {
        mimeType: `multipart/form-data; boundary=${BOUNDARY}`,
        text: multipartText(fields(page, root))
      },
      responseHeaders: flightHeaders,
      content: {
        mimeType: 'text/x-component',
        size: 100,
        text: flightText(page)
      }
    })
  return {
    log: {
      version: '1.2',
      creator: { name: 'planted', version: '0' },
      pages: [{ id: 'page_1', title: ACCOUNT }],
      entries: [
        post(1, page1Root),
        post(2, page2Root),
        entry({
          method: 'GET',
          url: `${HOST}/home/library/${GAMEKEY_1}`,
          headers: [
            { name: 'accept', value: 'text/html' },
            {
              name: 'referer',
              value: `${HOST}/home/library/${GAMEKEY_2}`
            },
            { name: 'cookie', value: `_simpleauth_sess=${COOKIE}` }
          ],
          responseHeaders: [{ name: 'content-type', value: 'text/html' }],
          content: {
            mimeType: 'text/html',
            size: 10,
            text: Buffer.from(documentHtml(), 'utf8').toString('base64'),
            encoding: 'base64'
          }
        }),
        entry({
          method: 'GET',
          url: `${HOST}/_next/static/chunks/aaa.js`,
          responseHeaders: [
            { name: 'content-type', value: 'application/javascript' }
          ],
          content: {
            mimeType: 'application/javascript',
            size: 10,
            text: 'x=createServerReference("' + 'a'.repeat(42) + '")'
          }
        }),
        entry({
          method: 'GET',
          url: `${HOST}/_next/static/media/logo.png`,
          content: { mimeType: 'image/png', size: 4 }
        }),
        entry({
          method: 'GET',
          url: 'https://cdn.analytics.test/tracker.js',
          content: { mimeType: 'application/javascript', size: 4, text: 'x' }
        }),
        entry({
          method: 'GET',
          url: `${HOST}/home/library/${GAMEKEY_1}?_rsc=1abcd`,
          content: { mimeType: 'text/x-component', size: 4, text: '0:{}' }
        }),
        entry({
          method: 'POST',
          url: `${HOST}/home/library/${GAMEKEY_1}`,
          headers: [{ name: 'next-action', value: 'b'.repeat(42) }],
          postData: {
            mimeType: 'text/plain;charset=UTF-8',
            text: JSON.stringify([KEY_ID_1, 'steam', '$undefined'])
          },
          content: {
            mimeType: 'text/x-component',
            size: 4,
            text: `1:{"keyFormatted":"${KEY_FORMATTED}"}`
          }
        }),
        entry({
          method: 'GET',
          url: `${HOST}/home/library`,
          content: { mimeType: 'text/html', size: 4, text: '<html></html>' }
        })
      ]
    }
  }
}

const everyWrittenByte = (conversion: HarConversion): string =>
  JSON.stringify(conversion.exchanges) +
  Object.values(conversion.bodies)
    .map((buffer) => buffer.toString('utf8'))
    .join('\n')

const bodyOf = (conversion: HarConversion, exchange: HarExchange): string =>
  exchange.response.bodyFile
    ? (
        conversion.bodies[exchange.response.bodyFile] ?? Buffer.alloc(0)
      ).toString('utf8')
    : ''

/** The four kept exchanges of the synthetic HAR; asserting the count first keeps a failure an assertion. */
function converted(): HarConversion {
  const conversion = convertHar(syntheticHar(), { literals })
  expect(conversion.exchanges).toHaveLength(4)
  return conversion
}

describe('the HAR converter, against a synthetic HAR', () => {
  it('keeps only the three kinds and counts what it drops', () => {
    const conversion = convertHar(syntheticHar(), { literals })
    expect(
      conversion.exchanges.map((e) => `${e.request.method} ${e.request.target}`)
    ).toEqual([
      'POST /home/library',
      'POST /home/library?page=2',
      'GET /home/library/REDACTED',
      'GET /_next/static/chunks/aaa.js'
    ])
    expect(conversion.counts).toEqual({
      libraryPosts: 2,
      orderPages: 1,
      chunks: 1
    })
    // The image, the other host, the RSC navigation fetch, the redeem POST and the library
    // document itself; and the four pseudo-headers of each of the two library POSTs.
    expect(conversion.dropped).toEqual({
      otherHost: 1,
      otherKind: 4,
      pseudoHeaders: 8
    })
    expect(conversion.exchanges.map((e) => e.id)).toEqual([1, 2, 3, 4])
    for (const exchange of conversion.exchanges) {
      for (const [name] of exchange.request.headers) {
        expect(name.startsWith(':')).toBe(false)
      }
    }
  })

  it('a planted cookie, token, identity, key value and gamekey is absent from every written byte', () => {
    const conversion = converted()
    const written = everyWrittenByte(conversion)
    for (const planted of [
      COOKIE,
      COOKIE_ARRAY,
      CSRF,
      EMAIL,
      ACCOUNT,
      encodeURIComponent(EMAIL),
      SERVER_IP,
      KEY_FORMATTED,
      REDEMPTION_GAMEKEY,
      REDEMPTION_NOTE,
      GAMEKEY_1,
      GAMEKEY_2,
      KEY_ID_1,
      KEY_ID_2
    ]) {
      expect(written).not.toContain(planted)
    }
    // No HAR-only field survives either.
    for (const field of [
      'serverIPAddress',
      'timings',
      '_initiator',
      'pageref'
    ]) {
      expect(written).not.toContain(field)
    }
    const [first] = conversion.exchanges
    const cookie = first?.request.headers.find(
      ([name]) => name === 'cookie'
    )?.[1]
    expect(cookie).toBe('_simpleauth_sess=REDACTED; tracker=REDACTED')
    expect(
      first?.request.headers.find(([name]) => name === 'x-csrf-token')?.[1]
    ).toBe('REDACTED')
    expect(
      first?.request.headers.find(([name]) => name === 'content-length')?.[1]
    ).toBe('<LENGTH>')
    expect(
      first?.request.headers.find(([name]) => name === 'content-type')?.[1]
    ).toBe('multipart/form-data; boundary=<BOUNDARY>')
    // The response headers are the recorder's allow-list, with the set-cookie value redacted.
    expect(first?.response.headers).toEqual([
      ['content-type', 'text/x-component'],
      ['set-cookie', '_simpleauth_sess=REDACTED; Path=/; HttpOnly']
    ])
  })

  it('pseudonymises ids consistently across the flight answers and the next request part 0', () => {
    const conversion = converted()
    const [page1, page2] = conversion.exchanges
    const answer1 = bodyOf(conversion, page1 as HarExchange)
    const rows = answer1
      .split('\n')
      .filter((line) => line.startsWith('1:'))
      .map((line) => JSON.parse(line.slice(2)) as Record<string, unknown>)
    const results = rows[0]?.results as {
      id: string
      entitlements: { keys: { id: string; redemptionData?: unknown }[] }
    }[]
    expect(results.map((r) => r.id)).toEqual([
      'fake-gamekey-0001',
      'fake-gamekey-0002'
    ])
    expect(results[0]?.entitlements.keys.map((k) => k.id)).toEqual([
      'fake-key-0001',
      'fake-key-0002'
    ])
    // Every string under redemptionData is REDACTED; non-strings stay.
    expect(results[0]?.entitlements.keys[0]?.redemptionData).toEqual({
      keyFormatted: 'REDACTED',
      gameKey: 'REDACTED',
      note: 'REDACTED',
      count: 1
    })
    // Page 2's part 0 carries page 1's result row: the same pseudonyms.
    const part0 = page2?.request.multipart?.find((part) => part.name === '0')
    const prevState = JSON.parse(part0?.value ?? '[]') as [
      { results: { id: string; entitlements: { keys: { id: string }[] } }[] },
      string
    ]
    expect(prevState[0].results.map((r) => r.id)).toEqual([
      'fake-gamekey-0001',
      'fake-gamekey-0002'
    ])
    expect(prevState[0].results[0]?.entitlements.keys.map((k) => k.id)).toEqual(
      ['fake-key-0001', 'fake-key-0002']
    )
    expect(prevState[1]).toBe('$K1')
    // The account uuid and the entitlement uuid never reach the written bytes (T-94-67): the
    // same real value is the same pseudonym in the answer and in the next request's part 0.
    expect(answer1).not.toContain(USER_ID)
    expect(answer1).not.toContain(ENTITLEMENT_ID)
    expect(answer1).toContain('"userId":"fake-user-0001"')
    expect(answer1).toContain('"productEntitlementId":"fake-entitlement-0001"')
    expect(part0?.value).toContain('"userId":"fake-user-0001"')
    // A title that carried the account name keeps its words but not the name.
    expect(answer1).toContain('Gift for REDACTED')
    // Row order and key order are those of the server's own serialisation.
    expect(answer1.split('\n').map((line) => line.slice(0, 2))).toEqual([
      '0:',
      '1:',
      ''
    ])
    expect(Object.keys(rows[0] ?? {})).toEqual([
      'results',
      'bundlesCount',
      'pagination',
      'success',
      'requestId'
    ])
  })

  it('turns a multipart body into ordered parts without the boundary, and decodes base64 content', () => {
    const conversion = converted()
    const [page1, page2, order] = conversion.exchanges
    expect(page1?.request.multipart?.map((part) => part.name)).toEqual([
      '_1_requestId',
      '_1_query',
      '_1_sort',
      '_1_cursor',
      '_1_page',
      '_1_limit',
      '_1_hideRevealed',
      '_1_hideExpired',
      '_1_dateExpires',
      '0'
    ])
    expect(
      page2?.request.multipart?.find((p) => p.name === '_1_page')?.value
    ).toBe('2')
    expect(page1?.request.body).toBeUndefined()
    expect(JSON.stringify(page1?.request)).not.toContain('WebKitFormBoundary')
    // The base64 order page was decoded before it was reduced to its script paths.
    expect(bodyOf(conversion, order as HarExchange)).toBe(
      '/_next/static/chunks/aaa.js\n/_next/static/chunks/bbb.js\n'
    )
  })

  it('a library POST with no request body or no response body fails with counts only', () => {
    const har = syntheticHar() as {
      log: {
        entries: {
          request: Record<string, unknown>
          response: { content: Record<string, unknown> }
        }[]
      }
    }
    delete har.log.entries[0]?.request.postData
    delete har.log.entries[1]?.response.content.text
    let message = ''
    try {
      convertHar(har, { literals })
    } catch (error) {
      message = error instanceof Error ? error.message : String(error)
    }
    expect(message).toMatch(/1 library POST.*no request body/)
    expect(message).toMatch(/1.*no response body/)
    for (const planted of [GAMEKEY_1, COOKIE, ACCOUNT, EMAIL]) {
      expect(message).not.toContain(planted)
    }
  })

  it('reduces a document body to its static script paths, one per line, in page order', () => {
    expect(reduceDocumentBody(documentHtml())).toBe(
      '/_next/static/chunks/aaa.js\n/_next/static/chunks/bbb.js\n'
    )
    // Idempotent: a reduced body reduces to itself.
    const reduced = reduceDocumentBody(documentHtml())
    expect(reduceDocumentBody(reduced)).toBe(reduced)
    expect(reduceDocumentBody('<p>no scripts</p>')).toBe('')
  })

  it('a HAR path inside the repository is refused before the file is read', () => {
    // The file does not exist: a refusal that read first would fail with "cannot be found".
    expect(() =>
      assertHarOutsideRepo(join(repoRoot, 'no-such-dir', 'x.har'))
    ).toThrow(/inside the repository/)
    expect(() => assertHarOutsideRepo(join(repoRoot, 'package.json'))).toThrow(
      /inside the repository/
    )
    const profile = createFakeHomeProfile({ prefix: 'gamelib-har-' })
    try {
      const outside = join(profile.root, 'a.har')
      writeFileSync(outside, '{}')
      expect(() => assertHarOutsideRepo(outside)).not.toThrow()
    } finally {
      profile.dispose()
    }
  })

  it('writes exchanges.json and the body files, and replaces an earlier conversion', () => {
    const profile = createFakeHomeProfile({ prefix: 'gamelib-har-' })
    try {
      const dir = join(profile.root, 'har')
      mkdirSync(dir, { recursive: true })
      writeFileSync(join(dir, 'body-99.txt'), 'stale')
      const conversion = converted()
      writeHarCase(dir, conversion)
      expect(existsSync(join(dir, 'body-99.txt'))).toBe(false)
      const written = JSON.parse(
        readFileSync(join(dir, 'exchanges.json'), 'utf8')
      ) as HarExchange[]
      expect(written).toEqual(conversion.exchanges)
      for (const [file, body] of Object.entries(conversion.bodies)) {
        expect(readFileSync(join(dir, file)).equals(body)).toBe(true)
      }
    } finally {
      profile.dispose()
    }
  })
})

describe('the real order page address, /home/library/content/<id> (observed in the operator HAR 2026-12-03)', () => {
  const REAL_ID = 'AbCdEfGhIjKlMnOpQr'
  const REAL_ID_2 = 'StUvWxYzAbCdEfGhIj'

  function realAddressHar(): unknown {
    const orderUrl = `${HOST}/home/library/content/${REAL_ID}`
    return {
      log: {
        version: '1.2',
        creator: { name: 'planted', version: '0' },
        entries: [
          entry({
            method: 'GET',
            url: orderUrl,
            headers: [
              { name: 'accept', value: 'text/html' },
              {
                name: 'referer',
                value: `${HOST}/home/library/content/${REAL_ID_2}`
              }
            ],
            responseHeaders: [{ name: 'content-type', value: 'text/html' }],
            content: {
              mimeType: 'text/html',
              size: 10,
              text: `<script src="/_next/static/chunks/aaa.js"></script><a href="/home/library/content/${REAL_ID}">order</a>`
            }
          }),
          entry({
            method: 'GET',
            url: `${orderUrl}?_rsc=1abcd`,
            content: { mimeType: 'text/x-component', size: 4, text: '0:{}' }
          }),
          ...[1, 2, 3].map((n) =>
            entry({
              method: 'POST',
              url: orderUrl,
              headers: [{ name: 'next-action', value: `${n}`.repeat(42) }],
              postData: {
                mimeType: 'text/plain;charset=UTF-8',
                text: JSON.stringify([KEY_ID_1, 'steam', '$undefined'])
              },
              content: {
                mimeType: 'text/x-component',
                size: 4,
                text: `1:{"keyFormatted":"${KEY_FORMATTED}"}`
              }
            })
          )
        ]
      }
    }
  }

  it('a planted order page at the real address is classified as the order page, its _rsc fetch and its POSTs are dropped', () => {
    const conversion = convertHar(realAddressHar(), { literals })
    expect(
      conversion.exchanges.map((e) => `${e.request.method} ${e.request.target}`)
    ).toEqual(['GET /home/library/REDACTED'])
    expect(conversion.counts).toEqual({
      libraryPosts: 0,
      orderPages: 1,
      chunks: 0
    })
    // The RSC fetch and the three server-action POSTs: counted among the dropped, never recorded.
    expect(conversion.dropped.otherKind).toBe(4)
    const written = everyWrittenByte(conversion)
    expect(written).not.toContain(REAL_ID)
    expect(written).not.toContain(REAL_ID_2)
    expect(written).not.toContain(KEY_FORMATTED)
    expect(written).not.toContain(KEY_ID_1)
    // The order page's headers and body are redacted by the same path rule.
    const [exchange] = conversion.exchanges
    expect(JSON.stringify(exchange?.request.headers)).toContain(
      '/home/library/REDACTED'
    )
  })

  it('a planted real order address in text is redacted to /home/library/REDACTED, whatever its depth', () => {
    const har = {
      log: {
        entries: [
          entry({
            method: 'GET',
            url: `${HOST}/home/library/content/${REAL_ID}`,
            content: {
              mimeType: 'text/html',
              size: 10,
              text:
                `<script src="/_next/static/chunks/aaa.js"></script>` +
                `<a href="/home/library/content/${REAL_ID}">x</a>`
            }
          }),
          entry({
            method: 'POST',
            url: `${HOST}/home/library`,
            headers: [{ name: 'next-action', value: 'a'.repeat(42) }],
            postData: {
              mimeType: 'text/plain;charset=UTF-8',
              text: '[]'
            },
            content: {
              mimeType: 'text/x-component',
              size: 10,
              text: `1:{"path":"/home/library/content/${REAL_ID}","other":"/home/library/${REAL_ID_2}"}\n`
            }
          })
        ]
      }
    }
    const conversion = convertHar(har, { literals })
    const written = everyWrittenByte(conversion)
    expect(written).not.toContain(REAL_ID)
    expect(written).not.toContain(REAL_ID_2)
    expect(written).toContain('/home/library/REDACTED')
    expect(written).not.toContain('/home/library/REDACTED/')
    expect(written).not.toContain('content/')
  })
})

describe('normalizeSyncCase', () => {
  const sync = (profileRoot: string): string => {
    const dir = join(profileRoot, 'sync')
    mkdirSync(dir, { recursive: true })
    const request = (method: string, target: string) => ({
      method,
      target,
      headers: [['Host', 'www.humblebundle.com']] as [string, string][]
    })
    const exchanges = [
      {
        id: 1,
        request: request('GET', '/api/auth/session-status'),
        response: {
          status: 200,
          headers: [['content-type', 'application/json']],
          bodyFile: 'body-1.json'
        }
      },
      {
        id: 2,
        request: request('GET', '/home/library'),
        response: {
          status: 200,
          headers: [['content-type', 'text/html']],
          bodyFile: 'body-2.html'
        }
      },
      {
        id: 3,
        request: request('GET', '/_next/static/chunks/aaa.js'),
        response: {
          status: 200,
          headers: [['content-type', 'application/javascript']],
          bodyFile: 'body-3.js'
        }
      },
      {
        id: 4,
        request: request('POST', '/home/library'),
        response: {
          status: 403,
          headers: [['content-type', 'text/html']],
          bodyFile: 'body-4.html'
        }
      }
    ]
    writeFileSync(
      join(dir, 'exchanges.json'),
      `${JSON.stringify(exchanges, null, 2)}\n`
    )
    writeFileSync(join(dir, 'body-1.json'), '{"status":"authenticated"}')
    writeFileSync(join(dir, 'body-2.html'), documentHtml())
    writeFileSync(join(dir, 'body-3.js'), 'chunk')
    writeFileSync(join(dir, 'body-4.html'), 'a block page')
    return dir
  }

  it('drops every POST and its body, reduces the library page, and is idempotent', () => {
    const profile = createFakeHomeProfile({ prefix: 'gamelib-har-' })
    try {
      const dir = sync(profile.root)
      expect(normalizeSyncCase(dir)).toEqual({
        droppedPosts: 1,
        reducedDocuments: 1
      })
      const exchanges = JSON.parse(
        readFileSync(join(dir, 'exchanges.json'), 'utf8')
      ) as HarExchange[]
      expect(exchanges.map((e) => e.request.method)).toEqual([
        'GET',
        'GET',
        'GET'
      ])
      expect(existsSync(join(dir, 'body-4.html'))).toBe(false)
      expect(readFileSync(join(dir, 'body-2.html'), 'utf8')).toBe(
        '/_next/static/chunks/aaa.js\n/_next/static/chunks/bbb.js\n'
      )
      expect(readFileSync(join(dir, 'body-3.js'), 'utf8')).toBe('chunk')
      const before = readFileSync(join(dir, 'exchanges.json'), 'utf8')
      expect(normalizeSyncCase(dir)).toEqual({
        droppedPosts: 0,
        reducedDocuments: 0
      })
      expect(readFileSync(join(dir, 'exchanges.json'), 'utf8')).toBe(before)
    } finally {
      profile.dispose()
    }
  })
})

describe('deriveWebviewWireHeaders', () => {
  const ALLOWED = [
    'accept',
    'content-type',
    'next-action',
    'next-router-state-tree',
    'next-url'
  ]

  it('pins the caller headers an in-page fetch may set, the engine header names and the multipart fields', () => {
    const conversion = converted()
    const wire = deriveWebviewWireHeaders(conversion.exchanges)
    expect(Object.keys(wire)).toEqual([
      'library-action',
      'library-action-next-page',
      'redeem-page'
    ])
    const action = wire['library-action']
    expect(action).toMatchObject({
      transport: 'webview',
      method: 'POST',
      target: '/home/library',
      responseStatus: 200
    })
    for (const name of Object.keys(action?.callerHeaders ?? {})) {
      expect(ALLOWED).toContain(name)
    }
    expect(action?.callerHeaders).toEqual({
      accept: 'text/x-component',
      'next-action': 'a'.repeat(42),
      'next-router-state-tree': '%5B%22%22%5D'
    })
    // A multipart body's content-type (with its boundary) belongs to the engine.
    expect(action?.engineHeaderNames).toContain('content-type')
    expect(action?.engineHeaderNames).toContain('user-agent')
    expect(action?.engineHeaderNames).toContain('cookie')
    expect(action?.engineHeaderNames).not.toContain('next-action')
    expect(action?.multipartFields?.slice(-1)).toEqual(['0'])
    expect(action?.multipartFields).toHaveLength(10)
    expect(wire['library-action-next-page']?.target).toBe(
      '/home/library?page=2'
    )
    expect(wire['redeem-page']).toMatchObject({
      transport: 'webview',
      method: 'GET',
      target: '/home/library/REDACTED',
      responseStatus: 200
    })
    expect(wire['redeem-page']?.multipartFields).toBeUndefined()
  })

  it('keeps content-type as a caller header for a text body, and next-url when the browser sent it', () => {
    const exchange: HarExchange = {
      id: 1,
      request: {
        method: 'POST',
        target: '/home/library',
        headers: [
          ['content-type', 'text/plain;charset=UTF-8'],
          ['next-action', 'a'.repeat(42)],
          ['next-url', '/home/library'],
          ['sec-fetch-mode', 'cors']
        ],
        body: { utf8: '[]' }
      },
      response: { status: 200, headers: [] }
    }
    const wire = deriveWebviewWireHeaders([exchange])
    expect(wire['library-action']?.callerHeaders).toEqual({
      'content-type': 'text/plain;charset=UTF-8',
      'next-action': 'a'.repeat(42),
      'next-url': '/home/library'
    })
    expect(wire['library-action']?.engineHeaderNames).toEqual([
      'sec-fetch-mode'
    ])
    expect(wire['library-action']?.multipartFields).toBeUndefined()
  })
})
