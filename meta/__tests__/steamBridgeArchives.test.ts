/**
 * `meta/steamBridgeArchives.ts` (the overlay archive writer and strict reader the two build scripts use) pinned to the
 * Rust `gamelib-knownfix` `golden/overlay_archive`, replayed on the same recorded steps the crate replays. Moved here
 * from `launchrust/__tests__/knownFixTwins.vectors.test.ts` by 97.3-15 together with the helpers.
 *
 * A helper that differs from a golden is a todo, never an edit to the helper or the golden (D-20).
 */
import { createHash } from 'crypto'
import { readFileSync } from 'fs'
import { join } from 'path'
import { gunzipSync } from 'zlib'
import { buildOverlayTarGz, readOverlayTarGz } from '../steamBridgeArchives'

const CRATE = 'gamelib-knownfix'

/** The step shapes of `golden/overlay_archive/cases.json`, the hand-kept list the Rust replay reads too. */
interface FileSpec {
  path: string
  text?: string
  base64?: string
}

type ArchiveStep =
  | { op: 'build'; label?: string; files: FileSpec[] }
  | { op: 'buildPair'; files: FileSpec[] }
  | { op: 'buildHeader'; files: FileSpec[] }
  | {
      op: 'roundTrip'
      files: FileSpec[]
      expected: Record<string, number>
      cap: number
    }
  | {
      op: 'read'
      label: string
      archiveBase64: string
      expected: Record<string, number>
      cap: number
    }

interface ArchiveCase {
  id: string
  steps: ArchiveStep[]
}

const goldenDir = (crate: string, slice: string): string =>
  join(
    __dirname,
    '..',
    '..',
    'src-tauri',
    'crates',
    crate,
    'tests',
    'fixtures',
    'golden',
    slice
  )

/** The hand-authored cases of a slice. Throws when the file is missing or not a list. */
function loadCases<T extends { id: string }>(
  crate: string,
  slice: string
): T[] {
  const parsed: unknown = JSON.parse(
    readFileSync(join(goldenDir(crate, slice), 'cases.json'), 'utf8')
  )
  if (!Array.isArray(parsed)) {
    throw new Error(`${slice}: cases.json must be a list`)
  }
  return parsed as T[]
}

describe('buildOverlayTarGz and readOverlayTarGz against golden/overlay_archive (88-14)', () => {
  const SLICE = 'overlay_archive'
  const ARCHIVE_FLOOR = 25

  const sha256 = (data: Buffer): string =>
    createHash('sha256').update(data).digest('hex')
  const dataOf = (f: FileSpec): Buffer =>
    f.base64 !== undefined
      ? Buffer.from(f.base64, 'base64')
      : Buffer.from(f.text ?? '')
  /** The text after "bytes (" in a gunzip failure is the zlib build's own; the golden holds a token. */
  const normaliseMessage = (message: string): string =>
    message.startsWith('overlay archive: gunzip failed or exceeded')
      ? message.replace(/\([\s\S]*\)$/, '(<ZLIB-MESSAGE>)')
      : message
  const filesOf = (files: FileSpec[]) =>
    files.map((f) => ({ path: f.path, data: dataOf(f) }))
  const listOf = (map: Map<string, Buffer>) =>
    [...map].map(([path, data]) => ({
      path,
      size: data.length,
      sha256: sha256(data)
    }))

  async function runStep(
    s: ArchiveCase['steps'][number]
  ): Promise<Record<string, unknown>> {
    switch (s.op) {
      case 'build': {
        try {
          const out = buildOverlayTarGz(filesOf(s.files))
          const tar = gunzipSync(out)
          return {
            op: s.op,
            label: s.label ?? null,
            error: null,
            size: out.length,
            sha256: sha256(out),
            tarSize: tar.length,
            tarSha256: sha256(tar),
            base64: out.length < 64 * 1024 ? out.toString('base64') : null
          }
        } catch (error) {
          return {
            op: s.op,
            label: s.label ?? null,
            error: (error as Error).message
          }
        }
      }
      case 'buildPair': {
        const one = buildOverlayTarGz(filesOf(s.files))
        const two = buildOverlayTarGz([...filesOf(s.files)].reverse())
        return {
          op: s.op,
          identical: one.equals(two),
          size: one.length,
          sha256: sha256(one)
        }
      }
      case 'buildHeader': {
        const arc = buildOverlayTarGz(filesOf(s.files))
        const tar = gunzipSync(arc)
        const h = tar.subarray(0, 512)
        const cString = (start: number, len: number) => {
          const slice = h.subarray(start, start + len)
          const nul = slice.indexOf(0)
          return slice.subarray(0, nul === -1 ? len : nul).toString('latin1')
        }
        return {
          op: s.op,
          gzipMtime: arc.readUInt32LE(4),
          gzipOsByte: arc[9],
          tarLengthModulo10240: tar.length % 10240,
          tarSize: tar.length,
          tarSha256: sha256(tar),
          firstEntry: {
            name: cString(0, 100),
            mode: cString(100, 8),
            uid: cString(108, 8),
            gid: cString(116, 8),
            size: cString(124, 12),
            mtime: cString(136, 12),
            checksum: h.subarray(148, 156).toString('latin1'),
            typeflag: h.subarray(156, 157).toString('latin1'),
            linkname: cString(157, 100),
            magic: h.subarray(257, 263).toString('latin1'),
            version: h.subarray(263, 265).toString('latin1'),
            unameAndGnameAreZero: h.subarray(265, 329).every((b) => b === 0),
            prefixIsZero: h.subarray(345, 500).every((b) => b === 0)
          }
        }
      }
      case 'roundTrip': {
        const files = filesOf(s.files)
        const out = await readOverlayTarGz(
          buildOverlayTarGz(files),
          new Map(Object.entries(s.expected)),
          s.cap
        )
        return {
          op: s.op,
          files: listOf(out),
          byteExact: files.every(
            (f) => out.get(f.path)?.equals(f.data) === true
          )
        }
      }
      case 'read': {
        try {
          const out = await readOverlayTarGz(
            Buffer.from(s.archiveBase64, 'base64'),
            new Map(Object.entries(s.expected)),
            s.cap
          )
          return { op: s.op, label: s.label, ok: true, files: listOf(out) }
        } catch (error) {
          return {
            op: s.op,
            label: s.label,
            ok: false,
            message: normaliseMessage((error as Error).message)
          }
        }
      }
    }
  }

  const runCase = async (
    c: ArchiveCase
  ): Promise<{ steps: Array<Record<string, unknown>> }> => {
    const steps: Array<Record<string, unknown>> = []
    for (const s of c.steps) steps.push(await runStep(s))
    return { steps }
  }
  const golden = (id: string): { steps: Array<Record<string, unknown>> } =>
    JSON.parse(
      readFileSync(
        join(goldenDir(CRATE, SLICE), 'expected', id, 'result.json'),
        'utf8'
      )
    )

  const cases = loadCases<ArchiveCase>(CRATE, SLICE)

  /**
   * The goldens hold the gzip bytes the recorded Node's zlib produced. Another zlib build deflates the same tar
   * to other bytes (Node on the Linux CI runner gave 134 bytes where the macOS recording has 127), which is the
   * zlib build and not the twin. Rust's replay compares the gzip bytes only for the cases whose bytes match the golden (and requires at least one to). So the compressed-only
   * fields (size, sha256, base64 of the gzip) are compared only where this Node's zlib reproduces the recorded
   * archive of a reference case; elsewhere they are dropped from both sides, and everything that is not
   * compression (the tar bytes and their digest, the header fields, the gzip header, round trips, errors) is
   * still compared.
   */
  const exactGzip = ((): boolean => {
    const ref = cases.find((x) => x.id === 'build-three-files-sorted-by-bytes')
    // A renamed or removed reference case must fail loudly: returning false here would drop the gzip
    // fields from the comparison on every OS, macOS included, and nothing would notice (WR-09).
    if (!ref) {
      throw new Error(
        'reference case build-three-files-sorted-by-bytes missing from golden/overlay_archive'
      )
    }
    const step = ref.steps[0]
    const want = golden(ref.id).steps[0]
    if (step?.op !== 'build' || !want) return false
    return (
      buildOverlayTarGz(filesOf(step.files)).toString('base64') ===
      want['base64']
    )
  })()
  const comparable = (result: { steps: Array<Record<string, unknown>> }) => {
    if (exactGzip) return result
    return {
      steps: result.steps.map((st) => {
        const { size, sha256: gz, base64, ...rest } = st
        void size
        void gz
        void base64
        return st['op'] === 'build' || st['op'] === 'buildPair' ? rest : st
      })
    }
  }

  it('reports whether the gzip bytes were compared on this leg', () => {
    // Surfaced so a degraded leg (another zlib build) is visible in the log and not silent.
    console.info(
      exactGzip
        ? 'overlay archive twin: gzip bytes compared against the golden'
        : 'overlay archive twin: gzip bytes NOT compared on this leg (zlib build differs); Rust compares them'
    )
    expect(typeof exactGzip).toBe('boolean')
  })

  it('visits every recorded case, and every step kind is among them', () => {
    expect(cases.length).toBeGreaterThanOrEqual(ARCHIVE_FLOOR)
    const ops = new Set(cases.flatMap((c) => c.steps.map((s) => s.op)))
    expect([...ops].sort()).toEqual([
      'build',
      'buildHeader',
      'buildPair',
      'read',
      'roundTrip'
    ])
  })

  it.each(cases)('$id', async (c) => {
    expect(comparable(await runCase(c))).toEqual(comparable(golden(c.id)))
  })

  it('self-test: a planted mismatch (one expected digest altered in memory) fails the comparison', async () => {
    const id = 'build-three-files-sorted-by-bytes'
    const c = cases.find((x) => x.id === id)
    if (!c) throw new Error(`${id} is missing from golden/overlay_archive`)
    const want = golden(id)
    expect(comparable(await runCase(c))).toEqual(comparable(want))
    const planted = JSON.parse(JSON.stringify(want)) as typeof want
    const first = planted.steps[0]
    if (!first) throw new Error('the golden has no first step')
    first['tarSha256'] = `${String(first['tarSha256'])}-planted`
    expect(comparable(await runCase(c))).not.toEqual(comparable(planted))
  })
})
