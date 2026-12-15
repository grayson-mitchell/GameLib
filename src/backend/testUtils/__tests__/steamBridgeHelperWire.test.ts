/**
 * The test-only helper codec is held to the recorded `helper_protocol` goldens (Phase 96-18).
 *
 * `steamBridgeHelperWire.ts` is what the C helper's integration suite and `gen_vtables.test.ts` speak
 * the wire through once the production TypeScript helper is gone. The goldens are the recording of the
 * wire codec (96-01) that the Rust `helper/protocol.rs` is also held to, so replaying every step here
 * makes the TS test codec, the Rust codec and the recording one truth. The replay only compares: it
 * never writes a golden (the recording belongs to the oracle case).
 */
import { readdirSync, readFileSync } from 'fs'
import { join } from 'path'
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import {
  BRIDGE_SECRET_ENV,
  BRIDGE_SECRET_HEX_LEN,
  CONTROL_ORDINAL,
  CONTROL_SLOT,
  FrameTooLargeError,
  FrameTruncatedError,
  HELLO_ROLE_PROBE,
  INTERFACE_ORDINAL,
  MAX_FRAME_BYTES,
  STATUS_ERR,
  STATUS_OK,
  WHOAMI_ERR_REASON_ACCESSOR_MISSING,
  WHOAMI_ERR_REASON_NOT_LOGGED_ON,
  WHOAMI_ERR_REASON_NOT_SIGNED_IN,
  decodeRequest,
  decodeResponse,
  encodeControl,
  encodeHello,
  encodeRequest,
  encodeResponse
} from 'backend/testUtils/steamBridgeHelperWire'

/** Where the committed `gamelib-steambridge` golden families live (the TypeScript recorder is retired, 97.3-18). */
const GOLDEN_ROOT = join(
  __dirname,
  '..',
  '..',
  '..',
  '..',
  'src-tauri',
  'crates',
  'gamelib-steambridge',
  'tests',
  'fixtures',
  'golden'
)

const FAMILY = 'helper_protocol'
const FAMILY_DIR = join(GOLDEN_ROOT, FAMILY)

/** The MANIFEST floor the recording carries (19 cases); the replay may not fall below it. */
const HELPER_PROTOCOL_FLOOR = 19

interface GoldenStep {
  op: string
  input: Record<string, unknown>
  result: unknown
}

interface GoldenFile {
  case: string
  steps: GoldenStep[]
}

const hex = (buffer: Buffer): string => buffer.toString('hex')

/** What a call answered, or `{ threw, message }` when it threw (the recording's own shape). */
function attempt(fn: () => unknown): unknown {
  try {
    return fn()
  } catch (error) {
    const e = error as Error
    return { threw: e.name, message: e.message }
  }
}

const num = (input: Record<string, unknown>, key: string): number => {
  const value = input[key]
  if (typeof value !== 'number') {
    throw new Error(`golden step input has no numeric ${key}`)
  }
  return value
}

const str = (input: Record<string, unknown>, key: string): string => {
  const value = input[key]
  if (typeof value !== 'string') {
    throw new Error(`golden step input has no string ${key}`)
  }
  return value
}

/** A blob of `length` bytes, every byte the recorded `bodyFill` (a two-digit hex byte). */
const filled = (length: number, fill: string): Buffer =>
  Buffer.alloc(length, parseInt(fill, 16))

const allEqual = (buffer: Buffer, fill: string): boolean =>
  buffer.every((byte) => byte === parseInt(fill, 16))

const frameShape = (frame: Buffer): unknown => ({
  frameLength: frame.length,
  declaredLength: frame.readUInt32LE(0)
})

/** A frame whose declared length is `declaredLength`, with the header ids set and the rest filled. */
function specFrame(
  input: Record<string, unknown>,
  header: 'request' | 'response'
): Buffer {
  const declared = num(input, 'declaredLength')
  const body = Buffer.alloc(declared)
  body.writeUInt32LE(num(input, 'requestId'), 0)
  if (header === 'request') {
    body.writeUInt16LE(num(input, 'ordinal'), 4)
    body.writeUInt16LE(num(input, 'slot'), 6)
  } else {
    body.writeUInt8(num(input, 'status'), 4)
  }
  const length = Buffer.alloc(4)
  length.writeUInt32LE(declared, 0)
  return Buffer.concat([length, body])
}

/** The slot numbers below the highest named slot that no `CONTROL_SLOT` name maps to. */
function retiredSlots(): number[] {
  const used = new Set<number>(Object.values(CONTROL_SLOT))
  const highest = Math.max(...used)
  const retired: number[] = []
  for (let slot = 0; slot <= highest; slot += 1) {
    if (!used.has(slot)) retired.push(slot)
  }
  return retired
}

/** Runs one recorded call through the codec and returns the answer in the recording's shape. */
function replay(step: GoldenStep): unknown {
  const { op, input } = step
  switch (op) {
    case 'constants':
      return {
        MAX_FRAME_BYTES,
        CONTROL_ORDINAL,
        INTERFACE_ORDINAL,
        CONTROL_SLOT,
        retiredSlots: retiredSlots(),
        BRIDGE_SECRET_ENV,
        BRIDGE_SECRET_HEX_LEN,
        HELLO_ROLE_PROBE,
        STATUS_OK,
        STATUS_ERR,
        WHOAMI_ERR_REASON_ACCESSOR_MISSING,
        WHOAMI_ERR_REASON_NOT_SIGNED_IN,
        WHOAMI_ERR_REASON_NOT_LOGGED_ON
      }
    case 'encodeControl':
      return attempt(() => ({
        frame: hex(
          encodeControl(
            num(input, 'requestId'),
            str(input, 'slot') as keyof typeof CONTROL_SLOT
          )
        )
      }))
    case 'encodeHello':
      return attempt(() => ({
        frame: hex(
          encodeHello(
            num(input, 'requestId'),
            str(input, 'secretHex'),
            typeof input.role === 'number' ? input.role : undefined
          )
        )
      }))
    case 'encodeRequest':
      return attempt(() => {
        if ('argBlobLength' in input) {
          return frameShape(
            encodeRequest(
              num(input, 'requestId'),
              num(input, 'ordinal'),
              num(input, 'slot'),
              filled(num(input, 'argBlobLength'), str(input, 'bodyFill'))
            )
          )
        }
        return {
          frame: hex(
            encodeRequest(
              num(input, 'requestId'),
              num(input, 'ordinal'),
              num(input, 'slot'),
              Buffer.from(str(input, 'argBlob'), 'hex')
            )
          )
        }
      })
    case 'encodeResponse':
      return attempt(() => {
        if ('retBlobLength' in input) {
          return frameShape(
            encodeResponse(
              num(input, 'requestId'),
              num(input, 'status'),
              filled(num(input, 'retBlobLength'), str(input, 'bodyFill'))
            )
          )
        }
        return {
          frame: hex(
            encodeResponse(
              num(input, 'requestId'),
              num(input, 'status'),
              Buffer.from(str(input, 'retBlob'), 'hex')
            )
          )
        }
      })
    case 'decodeRequest':
      return attempt(() => {
        if ('frame' in input) {
          const decoded = decodeRequest(Buffer.from(str(input, 'frame'), 'hex'))
          return {
            requestId: decoded.requestId,
            ordinal: decoded.ordinal,
            slot: decoded.slot,
            argBlob: hex(decoded.argBlob)
          }
        }
        const decoded = decodeRequest(specFrame(input, 'request'))
        return {
          requestId: decoded.requestId,
          ordinal: decoded.ordinal,
          slot: decoded.slot,
          argBlobLength: decoded.argBlob.length,
          argBlobAllFill: allEqual(decoded.argBlob, str(input, 'bodyFill'))
        }
      })
    case 'decodeResponse':
      return attempt(() => {
        if ('frame' in input) {
          const decoded = decodeResponse(
            Buffer.from(str(input, 'frame'), 'hex')
          )
          return {
            requestId: decoded.requestId,
            status: decoded.status,
            retBlob: hex(decoded.retBlob)
          }
        }
        const decoded = decodeResponse(specFrame(input, 'response'))
        return {
          requestId: decoded.requestId,
          status: decoded.status,
          retBlobLength: decoded.retBlob.length,
          retBlobAllFill: allEqual(decoded.retBlob, str(input, 'bodyFill'))
        }
      })
    default:
      throw new Error(
        `helper_protocol golden has an op the codec test does not replay: ${op}`
      )
  }
}

function readGoldens(): GoldenFile[] {
  return readdirSync(FAMILY_DIR)
    .filter((name) => name.endsWith('.json') && name !== 'MANIFEST.json')
    .sort()
    .map((name) =>
      JSON.parse(readFileSync(join(FAMILY_DIR, name), 'utf8'))
    ) as GoldenFile[]
}

describe('steamBridgeHelperWire: the test codec equals the recorded helper_protocol goldens', () => {
  const goldens = readGoldens()

  it('replays at or above the recorded floor of cases', () => {
    assertAtOrAboveFloor(
      `${FAMILY} replayed goldens`,
      goldens.length,
      HELPER_PROTOCOL_FLOOR
    )
    const manifest = JSON.parse(
      readFileSync(join(FAMILY_DIR, 'MANIFEST.json'), 'utf8')
    ) as { count: number; floor: number }
    expect(goldens.length).toBe(manifest.count)
    assertAtOrAboveFloor(
      `${FAMILY} manifest floor`,
      manifest.floor,
      HELPER_PROTOCOL_FLOOR
    )
  })

  it('fails the floor guard on an empty family', () => {
    expect(() =>
      assertAtOrAboveFloor(
        `${FAMILY} replayed goldens`,
        0,
        HELPER_PROTOCOL_FLOOR
      )
    ).toThrow(/below the floor/)
  })

  it.each(goldens.map((g) => [g.case, g] as const))('%s', (_id, golden) => {
    expect(golden.steps.length).toBeGreaterThan(0)
    for (const step of golden.steps) {
      expect({ op: step.op, result: replay(step) }).toEqual({
        op: step.op,
        result: step.result
      })
    }
  })

  it('throws the two classes the recording names, as real instances', () => {
    const oversized = Buffer.alloc(4)
    oversized.writeUInt32LE(MAX_FRAME_BYTES + 1, 0)
    expect(() => decodeRequest(oversized)).toThrow(FrameTooLargeError)
    expect(() => decodeResponse(oversized)).toThrow(FrameTooLargeError)
    expect(() => decodeRequest(Buffer.alloc(3))).toThrow(FrameTruncatedError)
    expect(() => decodeResponse(Buffer.alloc(3))).toThrow(FrameTruncatedError)
  })

  it('replays a tampered recording as a mismatch (the compare is not vacuous)', () => {
    const control = goldens.find((g) => g.case.endsWith('control-health-frame'))
    const step = control?.steps[0]
    if (!step) throw new Error('control-health-frame golden is missing')
    expect(replay(step)).toEqual(step.result)
    expect(
      replay({ ...step, input: { requestId: 2, slot: 'health' } })
    ).not.toEqual(step.result)
  })
})
