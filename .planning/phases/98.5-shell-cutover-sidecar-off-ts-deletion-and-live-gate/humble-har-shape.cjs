#!/usr/bin/env node
'use strict'
// 98.5-30 (gap G-98.5-17): read the SHAPE of a browser-saved HAR of the Humble library, never a value.
//
// usage:  node humble-har-shape.cjs <path-to.har>     print the shape of each library action post and the
//                                                      differences from the recorded posts
//         node humble-har-shape.cjs self-test          check the script over an in-memory HAR
//
// A HAR holds the operator's sign-in (cookie headers, tokens), so this script:
//   - refuses a path inside the repo (the HAR stays in Downloads and is deleted by the operator),
//   - writes nothing (no file, no cache),
//   - prints names, counts and marker kinds only: no header value, cookie, query value, field value or
//     any value from the library data.
// Temporary: it goes with the page probe when 98.5-31 lands.

const fs = require('fs')
const os = require('os')
const path = require('path')

const REPO_ROOT = path.resolve(__dirname, '..', '..', '..')
const RECORDED = path.join(
  REPO_ROOT,
  'src-tauri/crates/gamelib-humble/tests/fixtures/recorded/real/har/exchanges.json'
)

// --- names that are safe to print ---------------------------------------------------------------

function safeName(name) {
  return typeof name === 'string' && /^[A-Za-z0-9_$-]{1,40}$/.test(name) && (name.match(/\d/g) || []).length <= 6
}
function safeKey(name) {
  return (
    typeof name === 'string' &&
    /^[A-Za-z_][A-Za-z0-9_]{0,31}$/.test(name) &&
    (name.match(/\d/g) || []).length <= 3
  )
}
function show(names, ok) {
  const shown = []
  let hidden = 0
  for (const n of names) {
    if (ok(n)) shown.push(n)
    else hidden += 1
  }
  if (hidden) shown.push('?' + hidden)
  return shown.join(',')
}

// --- flight markers -----------------------------------------------------------------------------

const MARKER_KINDS = ['undefined', 'date', 'row-ref', 'path-ref', 'escaped-dollar', 'other']

function isHex(s) {
  return /^[0-9a-f]+$/.test(s)
}
function markerKind(text) {
  if (typeof text !== 'string' || text.length < 2 || text[0] !== '$') return null
  const rest = text.slice(1)
  if (rest === 'undefined') return 'undefined'
  if (rest[0] === '$') return 'escaped-dollar'
  if (rest[0] === 'D' && /\d/.test(rest[1] || '')) return 'date'
  if (isHex(rest)) return 'row-ref'
  const colon = rest.indexOf(':')
  if (colon > 0 && isHex(rest.slice(0, colon)) && rest.length > colon + 1) return 'path-ref'
  return 'other'
}
function countMarkers(value, counts) {
  if (typeof value === 'string') {
    const kind = markerKind(value)
    if (kind) counts[kind] = (counts[kind] || 0) + 1
  } else if (Array.isArray(value)) {
    value.forEach((v) => countMarkers(v, counts))
  } else if (value && typeof value === 'object') {
    Object.values(value).forEach((v) => countMarkers(v, counts))
  }
}

// --- the shape of one library action post -------------------------------------------------------

function unionKeys(samples) {
  const names = []
  let n = 0
  for (const s of samples) {
    if (!s || typeof s !== 'object' || Array.isArray(s)) continue
    n += 1
    for (const k of Object.keys(s)) if (!names.includes(k)) names.push(k)
  }
  return { names, n }
}

/** Part 0's state (its first argument) as the key names per level and the marker kinds. */
function stateShape(root) {
  const out = { rootKind: 'none', state: null, levels: {}, markers: {}, second: null }
  let args
  try {
    args = JSON.parse(root)
  } catch {
    out.rootKind = 'not-json'
    return out
  }
  out.rootKind = Array.isArray(args) ? 'array' : typeof args
  if (!Array.isArray(args)) return out
  out.second = markerKind(args[1]) || (typeof args[1])
  const state = args[0]
  out.state = typeof state
  if (!state || typeof state !== 'object') return out
  countMarkers(state, out.markers)
  const items = Array.isArray(state.results) ? state.results : []
  const listOf = (item, name) => (item && item.entitlements && Array.isArray(item.entitlements[name]) ? item.entitlements[name] : [])
  out.levels = {
    top: unionKeys([state]),
    pagination: unionKeys([state.pagination]),
    item: unionKeys(items),
    key: unionKeys(items.flatMap((i) => listOf(i, 'keys'))),
    download: unionKeys(items.flatMap((i) => listOf(i, 'downloads'))),
  }
  return out
}

/** `{ pagePath, queryNames, headerNames, partNames, root }` for one request, names only. */
function requestShape(method, url, headerNames, parts) {
  let pathname = ''
  let queryNames = []
  try {
    const u = new URL(url, 'https://www.humblebundle.com')
    pathname = u.pathname
    queryNames = Array.from(new Set(Array.from(u.searchParams.keys())))
  } catch {
    pathname = '?'
  }
  const rootPart = parts.find((p) => p.name === '0')
  return {
    method,
    pathname,
    queryNames,
    headerNames: headerNames.map((h) => h.toLowerCase()),
    partNames: parts.map((p) => p.name),
    rootLast: parts.length > 0 && parts[parts.length - 1].name === '0',
    state: rootPart ? stateShape(rootPart.value) : stateShape('null'),
    page: pageOf(url),
  }
}

function pageOf(url) {
  try {
    const p = new URL(url, 'https://www.humblebundle.com').searchParams.get('page')
    const n = Number(p)
    return Number.isInteger(n) && n > 0 ? n : 1
  } catch {
    return 1
  }
}

// --- reading a HAR ------------------------------------------------------------------------------

function parseMultipart(text, boundary) {
  const parts = []
  if (!boundary) return parts
  for (const chunk of text.split('--' + boundary)) {
    const m = /name="([^"]*)"/.exec(chunk.split(/\r?\n\r?\n/)[0] || '')
    if (!m) continue
    const idx = chunk.search(/\r?\n\r?\n/)
    if (idx < 0) continue
    const rest = chunk.slice(idx).replace(/^\r?\n\r?\n/, '').replace(/\r?\n$/, '')
    parts.push({ name: m[1], value: rest })
  }
  return parts
}

function libraryPosts(har) {
  const entries = (har && har.log && har.log.entries) || []
  const found = []
  for (const entry of entries) {
    const req = entry && entry.request
    if (!req || String(req.method).toUpperCase() !== 'POST') continue
    const headers = Array.isArray(req.headers) ? req.headers : []
    const lower = headers.map((h) => String(h.name).toLowerCase())
    if (!lower.includes('next-action')) continue
    let pathname = ''
    try {
      pathname = new URL(req.url, 'https://www.humblebundle.com').pathname
    } catch {
      continue
    }
    if (!pathname.startsWith('/home/library')) continue
    const post = req.postData || {}
    let parts = []
    if (Array.isArray(post.params) && post.params.length) {
      parts = post.params.map((p) => ({ name: String(p.name), value: String(p.value == null ? '' : p.value) }))
    } else if (typeof post.text === 'string') {
      const ct = headers.find((h) => String(h.name).toLowerCase() === 'content-type')
      const mime = (ct && String(ct.value)) || String(post.mimeType || '')
      const b = /boundary=([^;]+)/.exec(mime)
      parts = parseMultipart(post.text, b && b[1].replace(/^"|"$/g, ''))
    }
    found.push(requestShape('POST', req.url, headers.map((h) => String(h.name)), parts))
  }
  return found
}

function recordedPosts() {
  const exchanges = JSON.parse(fs.readFileSync(RECORDED, 'utf8'))
  return exchanges
    .filter((e) => e.request && e.request.method === 'POST')
    .map((e) =>
      requestShape(
        'POST',
        e.request.target,
        e.request.headers.map((h) => h[0]),
        (e.request.multipart || []).map((p) => ({ name: p.name, value: p.value }))
      )
    )
}

// --- printing -----------------------------------------------------------------------------------

function diff(label, a, b, ok) {
  const only = (x, y) => x.filter((n) => !y.includes(n))
  const extra = only(a, b)
  const missing = only(b, a)
  if (!extra.length && !missing.length) return null
  return `${label}: extra[${show(extra, ok)}] missing[${show(missing, ok)}]`
}

function describe(shape, index, recorded) {
  const lines = []
  lines.push(
    `post ${index + 1}: page=${shape.page} path=${shape.pathname} query-names=[${show(shape.queryNames, safeName)}]`
  )
  lines.push(`  headers (${shape.headerNames.length}): ${show(shape.headerNames, safeName)}`)
  lines.push(`  parts (${shape.partNames.length}, root last: ${shape.rootLast}): ${show(shape.partNames, safeName)}`)
  const s = shape.state
  lines.push(`  part 0: root=${s.rootKind} second-arg=${s.second} state=${s.state}`)
  const markers = MARKER_KINDS.map((k) => `${k}:${s.markers[k] || 0}`).join(',')
  lines.push(`  part 0 markers: ${markers}`)
  for (const [level, { names, n }] of Object.entries(s.levels)) {
    lines.push(`  part 0 ${level} keys (n=${n}): ${show(names, safeKey)}`)
  }
  if (!recorded) {
    lines.push('  differences: no recorded post to compare with')
    return lines
  }
  const diffs = [
    diff('header names', shape.headerNames, recorded.headerNames, safeName),
    diff('query names', shape.queryNames, recorded.queryNames, safeName),
    diff('part names', shape.partNames, recorded.partNames, safeName),
    shape.partNames.join('|') !== recorded.partNames.join('|') &&
    !diff('part names', shape.partNames, recorded.partNames, safeName)
      ? 'part order differs'
      : null,
    shape.rootLast !== recorded.rootLast ? `root-last: ${shape.rootLast} (recorded ${recorded.rootLast})` : null,
    shape.state.second !== recorded.state.second ? `second arg: ${shape.state.second} (recorded ${recorded.state.second})` : null,
  ]
  for (const level of Object.keys(shape.state.levels)) {
    const a = shape.state.levels[level]
    const b = (recorded.state.levels || {})[level]
    if (b) diffs.push(diff(`${level} keys`, a.names, b.names, safeKey))
  }
  const kinds = (st) => MARKER_KINDS.filter((k) => st.markers[k])
  diffs.push(diff('marker kinds', kinds(shape.state), kinds(recorded.state), safeName))
  const real = diffs.filter(Boolean)
  lines.push(real.length ? '  differences from the recorded post of that page:' : '  differences: none')
  real.forEach((d) => lines.push('    ' + d))
  return lines
}

function report(har) {
  const posts = libraryPosts(har)
  const recorded = recordedPosts()
  const out = [`library action posts found: ${posts.length}`]
  const seenPerPage = {}
  posts.forEach((shape, i) => {
    // The n-th post of a page is compared with the n-th recorded post of that page (the recording answered
    // page 1 twice: once from the initial state, once from page 1's own result), else with the last one.
    const nth = (seenPerPage[shape.page] = (seenPerPage[shape.page] || 0) + 1)
    const same = recorded.filter((r) => r.page === shape.page)
    const match = same[nth - 1] || same[same.length - 1] || recorded[0]
    out.push(...describe(shape, i, match))
  })
  return out
}

// --- the repo guard -----------------------------------------------------------------------------

/** A reason string when `file` is inside the repo, otherwise null. */
function insideRepo(file) {
  let real
  try {
    real = fs.realpathSync(file)
  } catch {
    real = path.resolve(file)
  }
  const rel = path.relative(REPO_ROOT, real)
  return rel === '' || (!rel.startsWith('..') && !path.isAbsolute(rel))
    ? 'refusing a path inside the repo: save the HAR in Downloads and delete it afterwards'
    : null
}

// --- the self-test (in memory, writes nothing) --------------------------------------------------

function selfTest() {
  const S = ['SENTINEL-COOKIE-9f3a', 'SENTINEL-TITLE-Zebra', 'SENTINEL-ID-0123456789abcdef', 'SENTINEL-QUERYVALUE', 'SENTINEL-KEY-AAAAA-BBBBB']
  const boundary = '----WebKitFormBoundarySENTINELBOUNDARY'
  const state = {
    results: [
      {
        id: S[2],
        title: S[1],
        releaseDate: '$undefined',
        choiceDate: '$D2030-01-01T00:00:00.000Z',
        collection: '$2',
        brandNewItemKey: S[4],
        entitlements: { keys: [{ id: 'k', redemptionData: { keyFormatted: S[4] }, newKeyField: '$1:results:0' }], downloads: [] },
      },
    ],
    pagination: { page: 1, totalPages: 3, totalDocs: 12 },
    success: true,
    requestId: '1',
    [S[2]]: 1,
  }
  // Pairs, not an object: JavaScript would order the integer-like key `0` first.
  const fields = [
    ['_1_requestId', '2'],
    ['_1_query', S[3]],
    ['_1_sort', 'mostRecent'],
    ['_1_cursor', '10'],
    ['_1_page', '2'],
    ['_1_limit', '5'],
    ['_1_hideRevealed', 'false'],
    ['_1_hideExpired', 'false'],
    ['_1_dateExpires', ''],
    ['0', JSON.stringify([state, '$K1'])],
  ]
  const text =
    fields
      .map(([n, v]) => `--${boundary}\r\nContent-Disposition: form-data; name="${n}"\r\n\r\n${v}\r\n`)
      .join('') + `--${boundary}--\r\n`
  const har = {
    log: {
      entries: [
        { request: { method: 'GET', url: 'https://www.humblebundle.com/home/library', headers: [] } },
        {
          request: {
            method: 'POST',
            url: `https://www.humblebundle.com/home/library?page=2&token=${S[3]}`,
            headers: [
              { name: 'Accept', value: 'text/x-component' },
              { name: 'Cookie', value: S[0] },
              { name: 'Next-Action', value: S[0] },
              { name: 'Content-Type', value: `multipart/form-data; boundary=${boundary}` },
              { name: 'X-Mystery-Header', value: S[0] },
            ],
            postData: { mimeType: `multipart/form-data; boundary=${boundary}`, text },
          },
        },
      ],
    },
  }
  const output = report(har).join('\n')
  const failures = []
  for (const sentinel of S) if (output.includes(sentinel)) failures.push(`output carries ${sentinel}`)
  if (output.includes('0123456789abcdef')) failures.push('output carries an id-shaped key name')
  if (output.includes(boundary)) failures.push('output carries the boundary')
  const wants = [
    'library action posts found: 1',
    'page=2',
    'query-names=[page,token]',
    'x-mystery-header',
    'cookie',
    'root last: true',
    'markers: undefined:1,date:1,row-ref:1,path-ref:1,escaped-dollar:0,other:0',
    'item keys (n=1)',
    'brandNewItemKey',
    'newKeyField',
    '?1',
  ]
  for (const w of wants) if (!output.includes(w)) failures.push(`output lacks ${w}`)
  if (!output.includes('header names: extra[')) failures.push('no header-name difference reported')
  // The repo guard.
  if (!insideRepo(__filename)) failures.push('a path inside the repo was not refused')
  if (insideRepo(path.join(os.tmpdir(), 'x.har'))) failures.push('a path in the temp directory was refused')
  // Writes nothing: this module never imports a writer.
  if (/writeFile|appendFile|createWriteStream|mkdir|unlink|rmSync/.test(fs.readFileSync(__filename, 'utf8').replace(/\/\/.*$/gm, '').split('function selfTest')[0])) {
    failures.push('the script contains a file writer')
  }
  if (failures.length) {
    console.error('self-test FAILED:\n  ' + failures.join('\n  '))
    return 1
  }
  console.log('self-test ok (' + wants.length + ' shape checks, no sentinel printed)')
  return 0
}

function main(argv) {
  const arg = argv[2]
  if (!arg) {
    console.error('usage: node humble-har-shape.cjs <path-to.har> | self-test')
    return 2
  }
  if (arg === 'self-test') return selfTest()
  const refusal = insideRepo(arg)
  if (refusal) {
    console.error(refusal)
    return 2
  }
  let har
  try {
    har = JSON.parse(fs.readFileSync(arg, 'utf8'))
  } catch (e) {
    console.error('could not read the HAR as JSON (' + (e && e.code ? e.code : 'parse error') + ')')
    return 2
  }
  report(har).forEach((l) => console.log(l))
  return 0
}

process.exitCode = main(process.argv)
