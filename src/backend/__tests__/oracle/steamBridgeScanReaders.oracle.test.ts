/**
 * The Steam bridge scan-readers oracle (Phase 95-03, D-14): the vectors the Rust `gamelib-scan`
 * `interface_versions` and `managed` readers are held to.
 *
 * Drives the real TypeScript readers, `parseInterfaceVersionStrings`, `parseInterfaceVersionStringsUtf16`,
 * `readInterfaceVersionStrings` and `readManagedInterfaceVersionStrings` (interfaceVersions.ts), and
 * `readPeClrHeader`, `effectiveLaunchArch`, `readPeEffectiveArch` and `readManagedSteamApiImports`
 * (managedImports.ts), over SYNTHETIC inputs only (no game binary, no captured bytes), and records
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
  effectiveLaunchArch,
  readManagedSteamApiImports,
  readPeClrHeader,
  readPeEffectiveArch
} from 'backend/storeManagers/steam/bridge/managedImports'
import {
  parseInterfaceVersionStrings,
  parseInterfaceVersionStringsUtf16,
  readInterfaceVersionStrings,
  readManagedInterfaceVersionStrings
} from 'backend/storeManagers/steam/bridge/interfaceVersions'
import {
  buildManagedPe,
  bufferReader
} from 'backend/storeManagers/steam/bridge/__tests__/fixtures/managedPe'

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
const MANAGED_FLOOR = 117

const CHUNK = 1024 * 1024

type Segment = { base64: string } | { fill: number; count: number }

type Input =
  | { kind: 'segments'; segments: Segment[] }
  | { kind: 'missing' }
  | { kind: 'arch'; machine: 'x86' | 'x64' | null; clrFlags: number | null }

type Reader =
  | 'parseAscii'
  | 'parseUtf16'
  | 'readAscii'
  | 'readManaged'
  | 'clrHeader'
  | 'effectiveArch'
  | 'effectiveLaunchArch'
  | 'imports'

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

/** Compresses runs of 64 or more zero bytes into fill segments, so a big zero table stays small. */
function compress(bytes: Buffer): Input {
  const segments: Segment[] = []
  let start = 0
  let i = 0
  while (i < bytes.length) {
    if (bytes[i] !== 0) {
      i++
      continue
    }
    let end = i
    while (end < bytes.length && bytes[end] === 0) end++
    if (end - i >= 64) {
      if (i > start) {
        segments.push({ base64: bytes.subarray(start, i).toString('base64') })
      }
      segments.push({ fill: 0, count: end - i })
      start = end
    }
    i = end
  }
  if (start < bytes.length) {
    segments.push({ base64: bytes.subarray(start).toString('base64') })
  }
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
  if (input.kind === 'arch') {
    return effectiveLaunchArch(input.machine, input.clrFlags)
  }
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
    case 'clrHeader':
      return readPeClrHeader(bufferReader(bytes))
    case 'effectiveArch':
      return readPeEffectiveArch(bufferReader(bytes))
    case 'imports':
      return readManagedSteamApiImports(bufferReader(bytes))
    case 'effectiveLaunchArch':
      throw new Error('effectiveLaunchArch takes an arch input')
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
// The managed cases
// ---------------------------------------------------------------------------------------------

const PE_OFFSET = 0x80
const OPT = PE_OFFSET + 24
const NUMBER_OF_RVA_AND_SIZES = OPT + 92
const CLR_DIRECTORY = OPT + 96 + 14 * 8
const SECTION_RAW = 0x200
const CLR_HEADER = SECTION_RAW
const METADATA_ROOT = SECTION_RAW + 72

type PeOptions = NonNullable<Parameters<typeof buildManagedPe>[0]>

function managedCases(): CaseDef[] {
  const cases: CaseDef[] = []
  const add = (name: string, reader: Reader, buf: Buffer): void => {
    cases.push({ case: name, reader, maxBytes: null, input: compress(buf) })
  }
  const base: PeOptions = {
    moduleRefs: ['steam_api64'],
    implMaps: [{ name: 'SteamAPI_Init', module: 1 }]
  }
  const mutate = (buf: Buffer, f: (b: Buffer) => void): Buffer => {
    const b = Buffer.from(buf)
    f(b)
    return b
  }

  // The pure arch rule.
  const machines: Array<'x86' | 'x64' | null> = ['x86', 'x64', null]
  const flagSets: Array<number | null> = [
    null,
    0x0,
    0x1,
    0x2,
    0x3,
    0x20000,
    0x20001,
    0x20003
  ]
  for (const machine of machines) {
    for (const clrFlags of flagSets) {
      cases.push({
        case: `launch-arch-${String(machine)}-${String(clrFlags)}`,
        reader: 'effectiveLaunchArch',
        maxBytes: null,
        input: { kind: 'arch', machine, clrFlags }
      })
    }
  }

  // Arch and CLR header over PE bytes.
  const arches: Array<[string, PeOptions]> = [
    ['anycpu-ilonly', { machine: 0x14c, clrFlags: 0x1 }],
    ['mixed-mode-no-ilonly', { machine: 0x14c, clrFlags: 0x0 }],
    ['anycpu-32bit-required', { machine: 0x14c, clrFlags: 0x3 }],
    ['anycpu-32bit-preferred', { machine: 0x14c, clrFlags: 0x20001 }],
    ['pe32-native', { machine: 0x14c, clr: false }],
    ['x64-native', { machine: 0x8664, clr: false }],
    ['x64-managed', { machine: 0x8664, clrFlags: 0x1 }],
    ['arm-machine', { machine: 0x1c0, clrFlags: 0x1 }],
    ['unknown-machine', { machine: 0x0, clr: false }]
  ]
  for (const [name, options] of arches) {
    const pe = buildManagedPe(options)
    add(`arch-${name}`, 'effectiveArch', pe)
    add(`clr-header-${name}`, 'clrHeader', pe)
  }
  const full = buildManagedPe(base)
  add('arch-empty-file', 'effectiveArch', Buffer.alloc(0))
  add('clr-header-empty-file', 'clrHeader', Buffer.alloc(0))
  add('arch-not-mz', 'effectiveArch', Buffer.alloc(64, 0x41))
  add('arch-mz-only', 'effectiveArch', ascii('MZ'))
  add(
    'arch-pe-signature-wrong',
    'effectiveArch',
    mutate(full, (b) => b.writeUInt32LE(0x4550 + 1, PE_OFFSET))
  )
  add(
    'arch-sparse-coff-header-only',
    'effectiveArch',
    full.subarray(0, PE_OFFSET + 6)
  )
  add(
    'arch-sparse-x86-no-optional-header',
    'effectiveArch',
    full.subarray(0, PE_OFFSET + 8)
  )
  add(
    'arch-e-lfanew-past-eof',
    'effectiveArch',
    mutate(full, (b) => b.writeUInt32LE(0x7fffffff, 0x3c))
  )
  add(
    'clr-header-e-lfanew-past-eof',
    'clrHeader',
    mutate(full, (b) => b.writeUInt32LE(0x7fffffff, 0x3c))
  )
  add(
    'clr-header-e-lfanew-at-u32-max',
    'clrHeader',
    mutate(full, (b) => b.writeUInt32LE(0xffffffff, 0x3c))
  )
  add(
    'clr-header-directory-past-eof',
    'clrHeader',
    mutate(full, (b) => b.writeUInt32LE(0x70000000, CLR_DIRECTORY))
  )
  add(
    'clr-header-directory-size-zero',
    'clrHeader',
    mutate(full, (b) => b.writeUInt32LE(0, CLR_DIRECTORY + 4))
  )
  add(
    'clr-header-directory-rva-zero',
    'clrHeader',
    mutate(full, (b) => b.writeUInt32LE(0, CLR_DIRECTORY))
  )
  add(
    'clr-header-rva-count-below-15',
    'clrHeader',
    mutate(full, (b) => b.writeUInt32LE(10, NUMBER_OF_RVA_AND_SIZES))
  )
  add('clr-header-truncated', 'clrHeader', full.subarray(0, 0x90))
  add(
    'clr-header-bad-optional-magic',
    'clrHeader',
    mutate(full, (b) => b.writeUInt16LE(0x1234, OPT))
  )
  add(
    'clr-header-pe32plus-magic-moves-the-directories',
    'clrHeader',
    mutate(full, (b) => b.writeUInt16LE(0x20b, OPT))
  )
  add(
    'clr-header-section-count-above-the-cap',
    'clrHeader',
    mutate(full, (b) => b.writeUInt16LE(0xffff, PE_OFFSET + 6))
  )
  add(
    'clr-header-no-section-covers-the-rva',
    'clrHeader',
    mutate(full, (b) => b.writeUInt32LE(0x100000, OPT + 224 + 12))
  )
  add(
    'clr-header-metadata-rva-zero',
    'clrHeader',
    mutate(full, (b) => b.writeUInt32LE(0, CLR_HEADER + 8))
  )
  add(
    'clr-header-metadata-rva-unmapped',
    'clrHeader',
    mutate(full, (b) => b.writeUInt32LE(0x900000, CLR_HEADER + 8))
  )
  add(
    'clr-header-flags-cut-off',
    'clrHeader',
    full.subarray(0, CLR_HEADER + 18)
  )
  add(
    'arch-x86-clr-header-corrupt-keeps-x86',
    'effectiveArch',
    mutate(full, (b) => b.writeUInt32LE(0x70000000, CLR_DIRECTORY))
  )

  // The imports.
  add('imports-one-entry', 'imports', full)
  add(
    'imports-steamworks-net-style',
    'imports',
    buildManagedPe({
      moduleRefs: [
        'steam_api',
        'steam_api64',
        'CSteamworks',
        'STEAM_API64.DLL',
        'kernel32'
      ],
      implMaps: [
        { name: 'SteamAPI_Init', module: 2 },
        { name: 'SteamAPI_Init', module: 1 },
        { name: 'SteamAPI_Shutdown', module: 2 },
        { name: 'ISteamUser_GetSteamID', module: 2 },
        { name: 'ISteamUser_GetSteamID', module: 4 },
        { name: 'CSteamworks_Thing', module: 3 },
        { name: 'GetTickCount', module: 5 },
        { name: 'SteamAPI_RunCallbacks', module: 2 }
      ]
    })
  )
  add(
    'imports-module-name-case-and-dll-suffix',
    'imports',
    buildManagedPe({
      moduleRefs: ['Steam_API64.DLL', 'steam_api.Dll', 'steam_api64'],
      implMaps: [
        { name: 'A', module: 1 },
        { name: 'B', module: 2 },
        { name: 'C', module: 3 }
      ]
    })
  )
  add(
    'imports-wide-strings',
    'imports',
    buildManagedPe({ ...base, wideStrings: true })
  )
  add(
    'imports-method-def-count-65536',
    'imports',
    buildManagedPe({ ...base, methodDefRows: 65536 })
  )
  add(
    'imports-method-def-count-32768',
    'imports',
    buildManagedPe({ ...base, methodDefRows: 32768 })
  )
  add('imports-no-module-refs-no-impl-maps', 'imports', buildManagedPe({}))
  add(
    'imports-module-refs-only',
    'imports',
    buildManagedPe({ moduleRefs: ['steam_api64'] })
  )
  add(
    'imports-native-pe-is-parsed-not-managed',
    'imports',
    buildManagedPe({ clr: false })
  )
  add(
    'imports-native-x64-pe-is-parsed-not-managed',
    'imports',
    buildManagedPe({ machine: 0x8664, clr: false })
  )
  add(
    'imports-extra-streams-at-the-cap',
    'imports',
    buildManagedPe({ ...base, extraStreams: 14 })
  )

  // Hostile.
  add('imports-hostile-empty-file', 'imports', Buffer.alloc(0))
  add('imports-hostile-garbage-bytes', 'imports', Buffer.alloc(64, 0xff))
  add(
    'imports-hostile-not-a-pe',
    'imports',
    ascii('#!/bin/sh\necho not a pe\n')
  )
  add(
    'imports-hostile-truncated-in-the-tilde-stream',
    'imports',
    full.subarray(0, full.length - 40)
  )
  add(
    'imports-hostile-truncated-in-the-strings-heap',
    'imports',
    full.subarray(0, full.length - 4)
  )
  add(
    'imports-hostile-truncated-in-the-pe-headers',
    'imports',
    full.subarray(0, 0x90)
  )
  add(
    'imports-hostile-truncated-before-the-section',
    'imports',
    full.subarray(0, SECTION_RAW)
  )
  add(
    'imports-hostile-truncated-in-the-clr-header',
    'imports',
    full.subarray(0, CLR_HEADER + 20)
  )
  add(
    'imports-hostile-truncated-in-the-metadata-root',
    'imports',
    full.subarray(0, METADATA_ROOT + 20)
  )
  add(
    'imports-hostile-e-lfanew-past-eof',
    'imports',
    mutate(full, (b) => b.writeUInt32LE(0x7fffffff, 0x3c))
  )
  add(
    'imports-hostile-directory-past-eof',
    'imports',
    mutate(full, (b) => b.writeUInt32LE(0x70000000, CLR_DIRECTORY))
  )
  add(
    'imports-hostile-stream-offset-past-the-blob',
    'imports',
    buildManagedPe({ ...base, streamOffsetOverride: 0x7ffffff0 })
  )
  add(
    'imports-hostile-stream-offset-wraps-past-u32',
    'imports',
    buildManagedPe({ ...base, streamOffsetOverride: 0xfffffff0 })
  )
  add(
    'imports-hostile-row-count-runs-past-eof',
    'imports',
    buildManagedPe({ ...base, rowCountOverride: 1 << 21 })
  )
  add(
    'imports-hostile-row-count-past-the-stream',
    'imports',
    buildManagedPe({ ...base, rowCountOverride: 100000 })
  )
  add(
    'imports-hostile-row-count-above-the-cap',
    'imports',
    buildManagedPe({ ...base, rowCountOverride: (1 << 22) + 1 })
  )
  add(
    'imports-hostile-row-count-at-the-cap',
    'imports',
    buildManagedPe({ ...base, rowCountOverride: 1 << 22 })
  )
  add(
    'imports-hostile-row-count-u32-max',
    'imports',
    buildManagedPe({ ...base, rowCountOverride: 0xffffffff })
  )
  add(
    'imports-hostile-string-index-past-the-heap',
    'imports',
    buildManagedPe({ ...base, importNameIndexOverride: 0xfff0 })
  )
  add(
    'imports-hostile-string-index-just-past-the-heap-end',
    'imports',
    buildManagedPe({ ...base, importNameIndexOverride: 0x0020 })
  )
  add(
    'imports-hostile-strings-heap-oversized',
    'imports',
    buildManagedPe({ ...base, stringsSizeOverride: 0x7fffff00 })
  )
  add(
    'imports-hostile-strings-heap-u32-max',
    'imports',
    buildManagedPe({ ...base, stringsSizeOverride: 0xffffffff })
  )
  add(
    'imports-hostile-too-many-streams',
    'imports',
    buildManagedPe({ ...base, extraStreams: 20 })
  )
  add(
    'imports-hostile-one-over-the-stream-cap',
    'imports',
    buildManagedPe({ ...base, extraStreams: 15 })
  )
  add(
    'imports-hostile-impl-map-scope-zero',
    'imports',
    buildManagedPe({
      moduleRefs: ['steam_api64'],
      implMaps: [{ name: 'A', module: 0 }]
    })
  )
  add(
    'imports-hostile-impl-map-scope-past-the-module-refs',
    'imports',
    buildManagedPe({
      moduleRefs: ['steam_api64'],
      implMaps: [{ name: 'A', module: 9 }]
    })
  )
  add(
    'imports-hostile-no-bsjb-signature',
    'imports',
    mutate(full, (b) => b.writeUInt32LE(0x12345678, METADATA_ROOT))
  )
  add(
    'imports-hostile-version-length-above-the-cap',
    'imports',
    mutate(full, (b) => b.writeUInt32LE(257, METADATA_ROOT + 12))
  )
  add(
    'imports-hostile-version-length-at-the-cap',
    'imports',
    mutate(full, (b) => b.writeUInt32LE(256, METADATA_ROOT + 12))
  )
  add(
    'imports-hostile-version-length-u32-max',
    'imports',
    mutate(full, (b) => b.writeUInt32LE(0xffffffff, METADATA_ROOT + 12))
  )
  add(
    'imports-hostile-stream-count-past-the-headers',
    'imports',
    mutate(full, (b) => b.writeUInt16LE(16, METADATA_ROOT + 16 + 12 + 2))
  )
  add(
    'imports-hostile-metadata-size-zero',
    'imports',
    mutate(full, (b) => b.writeUInt32LE(0, CLR_HEADER + 12))
  )
  add(
    'imports-hostile-metadata-size-over-64-mib',
    'imports',
    mutate(full, (b) => b.writeUInt32LE(64 * 1024 * 1024 + 1, CLR_HEADER + 12))
  )
  add(
    'imports-hostile-metadata-size-at-64-mib',
    'imports',
    mutate(full, (b) => b.writeUInt32LE(64 * 1024 * 1024, CLR_HEADER + 12))
  )
  add(
    'imports-hostile-metadata-rva-zero',
    'imports',
    mutate(full, (b) => b.writeUInt32LE(0, CLR_HEADER + 8))
  )
  add(
    'imports-hostile-metadata-rva-unmapped',
    'imports',
    mutate(full, (b) => b.writeUInt32LE(0x900000, CLR_HEADER + 8))
  )
  add(
    'imports-hostile-bad-optional-magic',
    'imports',
    mutate(full, (b) => b.writeUInt16LE(0x1234, OPT))
  )
  add(
    'imports-hostile-tilde-heap-sizes-all-wide',
    'imports',
    mutate(full, (b) => b.writeUInt8(0xff, METADATA_ROOT + 64 + 6))
  )
  add(
    'imports-hostile-section-count-above-the-cap',
    'imports',
    mutate(full, (b) => b.writeUInt16LE(0xffff, PE_OFFSET + 6))
  )
  add(
    'imports-hostile-all-ones-after-the-pe-headers',
    'imports',
    Buffer.concat([full.subarray(0, 0x200), Buffer.alloc(300, 0xff)])
  )
  add(
    'imports-hostile-all-zero-after-the-pe-headers',
    'imports',
    Buffer.concat([full.subarray(0, 0x200), Buffer.alloc(300, 0)])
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

  it('records and replays the managed vectors', async () => {
    const defs = managedCases()
    uniqueCases(defs)
    assertAtOrAboveFloor('managed vectors', defs.length, MANAGED_FLOOR)
    const recorded = await record(defs)
    compareOrWrite('managed.json', recorded)
    // At least one truncated, one oversized-table and one non-PE case answers "not parsed".
    const parsedOf = (name: string): unknown =>
      (recorded.find((c) => c.case === name)?.answer as { parsed?: boolean })
        ?.parsed
    expect(parsedOf('imports-hostile-truncated-in-the-tilde-stream')).toBe(
      false
    )
    expect(parsedOf('imports-hostile-row-count-above-the-cap')).toBe(false)
    expect(parsedOf('imports-hostile-not-a-pe')).toBe(false)
    expect(parsedOf('imports-one-entry')).toBe(true)
  })

  it('an empty case list fails the floor guard', () => {
    expect(() => assertAtOrAboveFloor('empty', 0, 1)).toThrow(/below the floor/)
  })
})
