/**
 * The Steam bridge scan-readers oracle (Phase 95-03, D-14): the vectors the Rust `gamelib-scan`
 * `interface_versions` and `managed` readers are held to.
 *
 * Drives the real TypeScript readers, `parseInterfaceVersionStrings`, `parseInterfaceVersionStringsUtf16`,
 * `readInterfaceVersionStrings` and `readManagedInterfaceVersionStrings` (interfaceVersions.ts), over SYNTHETIC inputs only (no game binary, no captured bytes), and records
 * what they answered under `src-tauri/crates/gamelib-scan/tests/fixtures/readers/`:
 *
 *   interface_versions.json   [{ case, reader, maxBytes, input, answer }]
 *   managed.json              [{ case, reader, maxBytes, input, answer }]
 *
 * `input` is `{ kind: 'segments', segments }` (the bytes, as base64 runs and fill runs so a megabyte
 * of padding is a few characters), `{ kind: 'missing' }` (a path that does not exist) or
 * `{ kind: 'arch', machine, clrFlags }` (the pure `effectiveLaunchArch`). `answer` is the TS answer
 * in the Rust serde shape; the read error of `readInterfaceVersionStrings` is reduced to its kind
 * (`stat`, `cap` with the two numbers) because its message carries the OS error text and the path.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records the vectors from the TS (write mode exists here, never
 * from Rust); the default run recomputes them and asserts they equal the committed files byte for
 * byte, so a hand edit of a vector fails. Each case runs over a file in a fresh fake HOME
 * (`createFakeHomeProfile`), so nothing touches the operator's profile.
 */
import {
  mkdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
  existsSync
} from 'node:fs'
import { join } from 'node:path'
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { createFakeHomeProfile } from 'backend/testUtils/fakeHomeProfile'
import { steamBridgeGoldenMode } from 'backend/testUtils/steamBridgeOracle/harness'
import {
  parseInterfaceVersionStrings,
  parseInterfaceVersionStringsUtf16,
  readInterfaceVersionStrings,
  readManagedInterfaceVersionStrings
} from 'backend/storeManagers/steam/bridge/interfaceVersions'

const READERS_DIR = join(
  __dirname,
  '..',
  '..',
  '..',
  '..',
  'src-tauri',
  'crates',
  'gamelib-scan',
  'tests',
  'fixtures',
  'readers'
)

/** What the recorded counts must not fall below (the tests/readers.rs floors carry the same numbers). */
const INTERFACE_VERSIONS_FLOOR = 61

const CHUNK = 1024 * 1024

type Segment = { base64: string } | { fill: number; count: number }

type Input = { kind: 'segments'; segments: Segment[] } | { kind: 'missing' }

type Reader = 'parseAscii' | 'parseUtf16' | 'readAscii' | 'readManaged'

interface CaseDef {
  case: string
  reader: Reader
  maxBytes: number | null
  input: Input
}

interface RecordedCase extends CaseDef {
  answer: unknown
}

// ---------------------------------------------------------------------------------------------
// Inputs
// ---------------------------------------------------------------------------------------------

/** Inline bytes as one base64 segment. */
const inline = (bytes: Buffer): Input => ({
  kind: 'segments',
  segments: [{ base64: bytes.toString('base64') }]
})

/** `before` filler bytes, then `middle`, then `after` filler bytes (the filler is `fill`). */
function padded(
  before: number,
  middle: Buffer,
  after: number,
  fill = 0
): Input {
  const segments: Segment[] = []
  if (before > 0) segments.push({ fill, count: before })
  segments.push({ base64: middle.toString('base64') })
  if (after > 0) segments.push({ fill, count: after })
  return { kind: 'segments', segments }
}

function materialise(input: Input): Buffer {
  if (input.kind !== 'segments') throw new Error('not a byte input')
  return Buffer.concat(
    input.segments.map((s) =>
      'base64' in s
        ? Buffer.from(s.base64, 'base64')
        : Buffer.alloc(s.count, s.fill)
    )
  )
}

const ascii = (text: string): Buffer => Buffer.from(text, 'latin1')
const utf16 = (text: string): Buffer => Buffer.from(text, 'utf16le')

// ---------------------------------------------------------------------------------------------
// The TS answers
// ---------------------------------------------------------------------------------------------

async function runReader(def: CaseDef, dir: string): Promise<unknown> {
  const { input } = def
  const options = def.maxBytes === null ? undefined : { maxBytes: def.maxBytes }
  if (input.kind === 'missing') {
    const path = join(dir, 'does-not-exist.bin')
    if (def.reader === 'readAscii') {
      return readErrorKind(await readInterfaceVersionStrings(path, options))
    }
    return readManagedInterfaceVersionStrings(path, options)
  }
  const bytes = materialise(input)
  switch (def.reader) {
    case 'parseAscii':
      return parseInterfaceVersionStrings(bytes)
    case 'parseUtf16':
      return parseInterfaceVersionStringsUtf16(bytes)
    case 'readAscii':
    case 'readManaged': {
      const path = join(dir, 'input.bin')
      writeFileSync(path, bytes)
      if (def.reader === 'readAscii') {
        return readErrorKind(await readInterfaceVersionStrings(path, options))
      }
      return readManagedInterfaceVersionStrings(path, options)
    }
  }
}

type ReadAnswer = Awaited<ReturnType<typeof readInterfaceVersionStrings>>

/** The error message carries the path and the OS error text, so the vector keeps the kind and numbers. */
function readErrorKind(answer: ReadAnswer): unknown {
  if (answer.status === 'ok') return answer
  const cap = /" is (\d+) bytes, exceeding the (\d+)-byte cap$/.exec(
    answer.error
  )
  if (cap)
    return { status: 'error', kind: 'cap', size: +cap[1]!, max: +cap[2]! }
  if (answer.error.startsWith('Failed to stat "')) {
    return { status: 'error', kind: 'stat' }
  }
  throw new Error(`unclassified read error: ${answer.error}`)
}

async function record(defs: CaseDef[]): Promise<RecordedCase[]> {
  const fake = createFakeHomeProfile({ prefix: 'gamelib-scan-readers-' })
  try {
    const dir = join(fake.root, 'case')
    const out: RecordedCase[] = []
    for (const def of defs) {
      rmSync(dir, { recursive: true, force: true })
      mkdirSync(dir, { recursive: true })
      out.push({
        case: def.case,
        reader: def.reader,
        maxBytes: def.maxBytes,
        input: def.input,
        answer: await runReader(def, dir)
      })
    }
    return out
  } finally {
    fake.dispose()
  }
}

function compareOrWrite(file: string, recorded: RecordedCase[]): void {
  const text = `${JSON.stringify(recorded, null, 2)}\n`
  const path = join(READERS_DIR, file)
  if (steamBridgeGoldenMode() === 'write') {
    mkdirSync(READERS_DIR, { recursive: true })
    writeFileSync(path, text)
    return
  }
  if (!existsSync(path)) {
    throw new Error(
      `${file}: the vectors are missing, record them with GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1`
    )
  }
  expect(text).toBe(readFileSync(path, 'utf8'))
}

function uniqueCases(defs: CaseDef[]): void {
  const names = defs.map((d) => d.case)
  expect(new Set(names).size).toBe(names.length)
}

// ---------------------------------------------------------------------------------------------
// The interface-version cases
// ---------------------------------------------------------------------------------------------

const ascii1 = (
  name: string,
  reader: Reader,
  input: Input,
  maxBytes: number | null = null
): CaseDef => ({ case: name, reader, maxBytes, input })

function interfaceVersionCases(): CaseDef[] {
  const mixed = Buffer.concat([
    Buffer.from([0x00, 0x01, 0xff, 0xfe]),
    ascii('SteamUser016\0'),
    Buffer.from([0x10, 0x20]),
    ascii('STEAMAPPS_INTERFACE_VERSION004\0'),
    ascii('garbageSteamFriends015more\0'),
    ascii('SteamUser016\0'),
    ascii('STEAMUGC_INTERFACE_VERSION_015\0'),
    ascii('STEAMHTTP_INTERFACE_V003\0')
  ])
  const cases: CaseDef[] = []

  // The pure parsers.
  cases.push(
    ascii1('parse-ascii-mixed-dedupe-sorted', 'parseAscii', inline(mixed))
  )
  cases.push(ascii1('parse-ascii-empty', 'parseAscii', inline(Buffer.alloc(0))))
  cases.push(
    ascii1(
      'parse-ascii-no-tokens',
      'parseAscii',
      inline(ascii('SteamUser\0Steam012\0STEAMAPPS_INTERFACE\0'))
    )
  )
  const shapes: Array<[string, string]> = [
    ['one-letter-run-is-too-short', 'SteamA012'],
    ['two-letter-run-is-the-minimum', 'SteamAB012'],
    ['lowercase-letters-are-allowed-after-steam', 'Steamab012'],
    ['forty-letter-run-matches', `Steam${'A'.repeat(40)}012`],
    ['forty-one-letter-run-does-not', `Steam${'A'.repeat(41)}012`],
    ['four-digits-keep-three', 'SteamUser0161'],
    ['digit-after-letters-must-be-zero', 'SteamUser116'],
    ['only-two-digits', 'SteamUser01'],
    ['adjacent-tokens', 'SteamUser016SteamFriends015'],
    ['letters-before-steam-join-the-run', 'SteamUserSteamUser016'],
    ['prefix-garbage-does-not-join', 'xSteamUser016'],
    ['macro-v-form', 'STEAMAB_INTERFACE_V001'],
    ['macro-version-form', 'STEAMAPPS_INTERFACE_VERSION004'],
    ['macro-version-underscore-form', 'STEAMAPPS_INTERFACE_VERSION_004'],
    [
      'macro-version-underscore-v-form-fails',
      'STEAMAPPS_INTERFACE_VERSION_V004'
    ],
    ['macro-one-letter-fails', 'STEAMA_INTERFACE_V001'],
    ['macro-lowercase-name-fails', 'STEAMapps_INTERFACE_V001'],
    ['macro-forty-letter-name', `STEAM${'A'.repeat(40)}_INTERFACE_V001`],
    [
      'macro-forty-one-letter-name-fails',
      `STEAM${'A'.repeat(41)}_INTERFACE_V001`
    ],
    ['macro-two-digit-fails', 'STEAMAPPS_INTERFACE_VERSION04'],
    ['unknown-family-is-still-a-shape', 'SteamNothingAtAll012'],
    ['upper-steam-prefix-with-camel-fails', 'STEAMUser016']
  ]
  for (const [name, text] of shapes) {
    cases.push(ascii1(`parse-ascii-${name}`, 'parseAscii', inline(ascii(text))))
  }

  // UTF-16LE, both parities.
  cases.push(
    ascii1(
      'parse-utf16-even',
      'parseUtf16',
      inline(utf16('xxSteamUser016\0STEAMAPPS_INTERFACE_VERSION004'))
    )
  )
  cases.push(
    ascii1(
      'parse-utf16-odd-aligned',
      'parseUtf16',
      inline(Buffer.concat([Buffer.from([0x7]), utf16('SteamFriends015\0')]))
    )
  )
  cases.push(
    ascii1(
      'parse-utf16-odd-length-drops-the-trailing-byte',
      'parseUtf16',
      inline(Buffer.concat([utf16('SteamUtils010'), Buffer.from([0x30])]))
    )
  )
  cases.push(
    ascii1(
      'parse-utf16-non-ascii-digits-are-not-digits',
      'parseUtf16',
      inline(utf16('SteamUser0١٢ SteamUser016'))
    )
  )
  cases.push(
    ascii1(
      'parse-utf16-non-ascii-letters-do-not-match',
      'parseUtf16',
      inline(utf16('Steaméé016'))
    )
  )
  cases.push(
    ascii1(
      'parse-utf16-ascii-bytes-are-not-text',
      'parseUtf16',
      inline(ascii('SteamUser016'))
    )
  )
  cases.push(ascii1('parse-utf16-empty', 'parseUtf16', inline(Buffer.alloc(0))))
  cases.push(
    ascii1('parse-utf16-one-byte', 'parseUtf16', inline(Buffer.from([0x53])))
  )

  // The chunked ASCII reader.
  cases.push(ascii1('read-ascii-small-file', 'readAscii', inline(mixed)))
  cases.push(
    ascii1('read-ascii-empty-file', 'readAscii', inline(Buffer.alloc(0)))
  )
  cases.push(
    ascii1('read-ascii-missing-path', 'readAscii', { kind: 'missing' })
  )
  cases.push(
    ascii1(
      'read-ascii-over-the-cap',
      'readAscii',
      padded(2048, ascii('SteamUser016'), 0),
      1024
    )
  )
  cases.push(
    ascii1(
      'read-ascii-exactly-at-the-cap',
      'readAscii',
      inline(ascii('SteamUser016')),
      'SteamUser016'.length
    )
  )
  cases.push(
    ascii1(
      'read-ascii-empty-file-with-a-zero-cap',
      'readAscii',
      inline(Buffer.alloc(0)),
      0
    )
  )
  const user = ascii('SteamUser016')
  const macro = ascii('STEAMAPPS_INTERFACE_VERSION004')
  cases.push(
    ascii1(
      'read-ascii-straddles-the-chunk-boundary',
      'readAscii',
      padded(CHUNK - 5, user, 200)
    )
  )
  cases.push(
    ascii1(
      'read-ascii-macro-straddles-the-chunk-boundary',
      'readAscii',
      padded(CHUNK - 10, macro, 200)
    )
  )
  cases.push(
    ascii1(
      'read-ascii-ends-exactly-at-the-chunk-boundary',
      'readAscii',
      padded(CHUNK - user.length, user, 300)
    )
  )
  cases.push(
    ascii1(
      'read-ascii-starts-exactly-at-the-chunk-boundary',
      'readAscii',
      padded(CHUNK, user, 300)
    )
  )
  cases.push(
    ascii1(
      'read-ascii-straddles-the-second-boundary',
      'readAscii',
      padded(2 * CHUNK - 3, user, 400)
    )
  )
  cases.push(
    ascii1(
      'read-ascii-final-short-chunk',
      'readAscii',
      padded(CHUNK + 1000, macro, 0)
    )
  )
  const long = ascii(`Steam${'B'.repeat(40)}012`)
  cases.push(
    ascii1(
      'read-ascii-longest-token-straddles-the-boundary',
      'readAscii',
      padded(CHUNK - 20, long, 200)
    )
  )
  cases.push(
    ascii1(
      'read-ascii-run-too-long-straddles-the-boundary',
      'readAscii',
      padded(CHUNK - 20, ascii(`Steam${'B'.repeat(41)}012`), 200)
    )
  )
  cases.push(
    ascii1('read-ascii-two-tokens-one-either-side', 'readAscii', {
      kind: 'segments',
      segments: [
        { fill: 0x2e, count: CHUNK - 12 },
        { base64: user.toString('base64') },
        { base64: macro.toString('base64') },
        { fill: 0x2e, count: 100 }
      ]
    })
  )
  cases.push(
    ascii1(
      'read-ascii-letters-through-two-chunks-no-token',
      'readAscii',
      padded(0, ascii('Steam'), 2 * CHUNK + 10, 0x41)
    )
  )

  // The chunked UTF-16 reader.
  const user16 = utf16('SteamUser016')
  const macro16 = utf16('STEAMAPPS_INTERFACE_VERSION004')
  cases.push(
    ascii1(
      'read-managed-small-file',
      'readManaged',
      inline(Buffer.concat([Buffer.from([0, 1, 2]), user16, macro16]))
    )
  )
  cases.push(
    ascii1('read-managed-empty-file', 'readManaged', inline(Buffer.alloc(0)))
  )
  cases.push(
    ascii1('read-managed-missing-path', 'readManaged', { kind: 'missing' })
  )
  cases.push(
    ascii1(
      'read-managed-over-the-cap',
      'readManaged',
      padded(2048, user16, 0),
      1024
    )
  )
  cases.push(
    ascii1(
      'read-managed-exactly-at-the-cap',
      'readManaged',
      inline(user16),
      user16.length
    )
  )
  cases.push(
    ascii1(
      'read-managed-ascii-bytes-are-not-text',
      'readManaged',
      inline(ascii('SteamUser016SteamUser016'))
    )
  )
  cases.push(
    ascii1(
      'read-managed-straddles-the-chunk-boundary-even',
      'readManaged',
      padded(CHUNK - 10, user16, 200)
    )
  )
  cases.push(
    ascii1(
      'read-managed-straddles-the-chunk-boundary-odd',
      'readManaged',
      padded(CHUNK - 11, user16, 200)
    )
  )
  cases.push(
    ascii1(
      'read-managed-macro-straddles-the-chunk-boundary',
      'readManaged',
      padded(CHUNK - 31, macro16, 200)
    )
  )
  cases.push(
    ascii1(
      'read-managed-starts-exactly-at-the-chunk-boundary',
      'readManaged',
      padded(CHUNK, user16, 100)
    )
  )
  cases.push(
    ascii1(
      'read-managed-straddles-the-second-boundary-odd',
      'readManaged',
      padded(2 * CHUNK - 7, macro16, 100)
    )
  )
  cases.push(
    ascii1(
      'read-managed-odd-length-file',
      'readManaged',
      inline(Buffer.concat([user16, Buffer.from([0x30])]))
    )
  )
  return cases
}

// ---------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------

describe('steam bridge scan readers oracle (95-03)', () => {
  it('records and replays the interface-version vectors', async () => {
    const defs = interfaceVersionCases()
    uniqueCases(defs)
    assertAtOrAboveFloor(
      'interface-version vectors',
      defs.length,
      INTERFACE_VERSIONS_FLOOR
    )
    const recorded = await record(defs)
    compareOrWrite('interface_versions.json', recorded)
    // The straddling vectors really are over a boundary, and the readers found the token.
    const straddle = recorded.find(
      (c) => c.case === 'read-ascii-straddles-the-chunk-boundary'
    )
    expect(straddle?.answer).toEqual({
      status: 'ok',
      versions: ['SteamUser016']
    })
  })

  it('an empty case list fails the floor guard', () => {
    expect(() => assertAtOrAboveFloor('empty', 0, 1)).toThrow(/below the floor/)
  })
})
