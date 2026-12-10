/**
 * The native helper's wire codec oracle (Phase 96-01, D-05, D-02): the `helper_protocol` golden family
 * the Rust `helper/protocol.rs` owner is held to, byte for byte (record before port, 95.3 Pitfall 1).
 *
 * Drives the real `bridge/protocol.ts` (the encoders, the decoders, every constant and every decode
 * error) and records one step per call. Each step's `input` holds the call's arguments and its `result`
 * the answer; every byte buffer is a lowercase hex string, never a `Buffer` object, and a call that
 * throws is recorded as `{ threw: '<ErrorClassName>', message }`. The case runs no process and no
 * socket, and the vectors are synthetic (a fixed `'a'` x 64 secret, fixed ids), so nothing of the
 * operator's machine can be captured (T-96-01).
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from
 * Rust); the default run recomputes and compares byte for byte.
 *
 * Two kinds of vector are too large to write out as hex (a frame at exactly `MAX_FRAME_BYTES` is 64 KiB):
 * their `input` is a structured spec (`declaredLength`, ids, `bodyFill`, the arg or ret blob length) and
 * their `result` records the blob length and that every blob byte is the fill byte, never the blob itself.
 */
import {
  BRIDGE_SECRET_ENV,
  BRIDGE_SECRET_HEX_LEN,
  CONTROL_ORDINAL,
  CONTROL_SLOT,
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
} from 'backend/storeManagers/steam/bridge/protocol'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GoldenStep
} from 'backend/testUtils/steamBridgeOracle/harness'

const FAMILY = 'helper_protocol'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
const HELPER_PROTOCOL_FLOOR = 19

const hex = (buffer: Buffer): string => buffer.toString('hex')

/** What a call answered, or `{ threw, message }` when it threw. */
function attempt(fn: () => unknown): unknown {
  try {
    return fn()
  } catch (error) {
    const e = error as Error
    return { threw: e.name, message: e.message }
  }
}

/** One recorded call: the function name, its arguments (buffers as hex) and the call. */
interface Call {
  op: string
  input: unknown
  run: () => unknown
}

interface ProtocolCase {
  id: string
  calls: Call[]
}

const SECRET = 'a'.repeat(BRIDGE_SECRET_HEX_LEN)
const ID = (name: string): string => `helper_protocol--${name}`

const encodeRequestCall = (
  requestId: number,
  ordinal: number,
  slot: number,
  argBlob: Buffer
): Call => ({
  op: 'encodeRequest',
  input: { requestId, ordinal, slot, argBlob: hex(argBlob) },
  run: () => ({ frame: hex(encodeRequest(requestId, ordinal, slot, argBlob)) })
})

const decodeRequestCall = (frame: Buffer): Call => ({
  op: 'decodeRequest',
  input: { frame: hex(frame) },
  run: () => {
    const decoded = decodeRequest(frame)
    return {
      requestId: decoded.requestId,
      ordinal: decoded.ordinal,
      slot: decoded.slot,
      argBlob: hex(decoded.argBlob)
    }
  }
})

const encodeResponseCall = (
  requestId: number,
  status: number,
  retBlob: Buffer
): Call => ({
  op: 'encodeResponse',
  input: { requestId, status, retBlob: hex(retBlob) },
  run: () => ({ frame: hex(encodeResponse(requestId, status, retBlob)) })
})

const decodeResponseCall = (frame: Buffer): Call => ({
  op: 'decodeResponse',
  input: { frame: hex(frame) },
  run: () => {
    const decoded = decodeResponse(frame)
    return {
      requestId: decoded.requestId,
      status: decoded.status,
      retBlob: hex(decoded.retBlob)
    }
  }
})

/** A request round trip: the encode, then the decode of the bytes the encode produced. */
const requestRoundTrip = (
  requestId: number,
  ordinal: number,
  slot: number,
  argBlob: Buffer
): Call[] => [
  encodeRequestCall(requestId, ordinal, slot, argBlob),
  decodeRequestCall(encodeRequest(requestId, ordinal, slot, argBlob))
]

/** A response round trip: the encode, then the decode of the bytes the encode produced. */
const responseRoundTrip = (
  requestId: number,
  status: number,
  retBlob: Buffer
): Call[] => [
  encodeResponseCall(requestId, status, retBlob),
  decodeResponseCall(encodeResponse(requestId, status, retBlob))
]

/** A 4-byte LE length field followed by `body`. */
const withLength = (declared: number, body: Buffer): Buffer => {
  const length = Buffer.alloc(4)
  length.writeUInt32LE(declared, 0)
  return Buffer.concat([length, body])
}

/** A frame whose declared length is exactly `MAX_FRAME_BYTES`, header ids fixed, body zero-filled. */
const maxRequestFrame = (): Buffer => {
  const body = Buffer.alloc(MAX_FRAME_BYTES)
  body.writeUInt32LE(7, 0)
  body.writeUInt16LE(INTERFACE_ORDINAL.user, 4)
  body.writeUInt16LE(2, 6)
  return withLength(MAX_FRAME_BYTES, body)
}

const maxResponseFrame = (): Buffer => {
  const body = Buffer.alloc(MAX_FRAME_BYTES)
  body.writeUInt32LE(7, 0)
  body.writeUInt8(STATUS_OK, 4)
  return withLength(MAX_FRAME_BYTES, body)
}

const allZero = (buffer: Buffer): boolean => buffer.every((byte) => byte === 0)

/** The most an arg blob (request header 8) or a ret blob (response header 5) can carry. */
const MAX_ARG_BLOB = MAX_FRAME_BYTES - 8
const MAX_RET_BLOB = MAX_FRAME_BYTES - 5

const frameShape = (frame: Buffer): unknown => ({
  frameLength: frame.length,
  declaredLength: frame.readUInt32LE(0)
})

const CASES: ProtocolCase[] = [
  {
    id: ID('control-health-frame'),
    calls: [
      {
        op: 'encodeControl',
        input: { requestId: 1, slot: 'health' },
        run: () => ({ frame: hex(encodeControl(1, 'health')) })
      },
      decodeRequestCall(encodeControl(1, 'health'))
    ]
  },
  {
    id: ID('constants'),
    calls: [
      {
        op: 'constants',
        input: {},
        run: () => ({
          MAX_FRAME_BYTES,
          CONTROL_ORDINAL,
          INTERFACE_ORDINAL,
          CONTROL_SLOT,
          // Slot numbers no CONTROL_SLOT name maps to: never reused, an old shim could still send them.
          retiredSlots: [3, 13, 14],
          BRIDGE_SECRET_ENV,
          BRIDGE_SECRET_HEX_LEN,
          HELLO_ROLE_PROBE,
          STATUS_OK,
          STATUS_ERR,
          WHOAMI_ERR_REASON_ACCESSOR_MISSING,
          WHOAMI_ERR_REASON_NOT_SIGNED_IN,
          WHOAMI_ERR_REASON_NOT_LOGGED_ON
        })
      }
    ]
  },
  {
    id: ID('encode-control-every-slot'),
    calls: (Object.keys(CONTROL_SLOT) as (keyof typeof CONTROL_SLOT)[]).map(
      (slot) => ({
        op: 'encodeControl',
        input: { requestId: 1, slot },
        run: () => ({ frame: hex(encodeControl(1, slot)) })
      })
    )
  },
  {
    id: ID('request-round-trip-every-ordinal'),
    calls: [
      ...requestRoundTrip(1, INTERFACE_ORDINAL.flat, 5, Buffer.alloc(0)),
      ...requestRoundTrip(2, INTERFACE_ORDINAL.user, 6, Buffer.alloc(0)),
      ...requestRoundTrip(3, INTERFACE_ORDINAL.friends, 7, Buffer.alloc(0)),
      ...requestRoundTrip(
        4,
        CONTROL_ORDINAL,
        CONTROL_SLOT.whoami,
        Buffer.alloc(0)
      )
    ]
  },
  {
    id: ID('request-round-trip-arg-blobs'),
    calls: [
      // The empty edge: a zero-length arg blob.
      ...requestRoundTrip(9, INTERFACE_ORDINAL.user, 3, Buffer.alloc(0)),
      ...requestRoundTrip(
        10,
        INTERFACE_ORDINAL.friends,
        3,
        Buffer.from([0x01, 0x02, 0x03])
      )
    ]
  },
  {
    id: ID('request-round-trip-id-bounds'),
    calls: [
      ...requestRoundTrip(0, INTERFACE_ORDINAL.flat, 0, Buffer.from([0xff])),
      ...requestRoundTrip(0xffffffff, 0xffff, 0xffff, Buffer.from([0x00, 0xff]))
    ]
  },
  {
    id: ID('response-round-trip-ok-steamid'),
    calls: responseRoundTrip(
      11,
      STATUS_OK,
      // An 8-byte SteamID64 as raw bytes, never a number (a fixed synthetic id).
      Buffer.from('0100000000000001', 'hex')
    )
  },
  {
    id: ID('response-round-trip-empty-ret-blob'),
    calls: [
      // The empty edge: a zero-length ret blob, on both statuses.
      ...responseRoundTrip(12, STATUS_ERR, Buffer.alloc(0)),
      ...responseRoundTrip(13, STATUS_OK, Buffer.alloc(0))
    ]
  },
  {
    id: ID('response-round-trip-whoami-err-reasons'),
    calls: [
      WHOAMI_ERR_REASON_ACCESSOR_MISSING,
      WHOAMI_ERR_REASON_NOT_SIGNED_IN,
      WHOAMI_ERR_REASON_NOT_LOGGED_ON
    ].flatMap((reason, i) =>
      responseRoundTrip(20 + i, STATUS_ERR, Buffer.from([reason]))
    )
  },
  {
    id: ID('hello-secret-with-and-without-probe'),
    calls: [
      {
        op: 'encodeHello',
        input: { requestId: 1, secretHex: SECRET },
        run: () => ({ frame: hex(encodeHello(1, SECRET)) })
      },
      {
        op: 'encodeHello',
        input: { requestId: 1, secretHex: SECRET, role: HELLO_ROLE_PROBE },
        run: () => ({ frame: hex(encodeHello(1, SECRET, HELLO_ROLE_PROBE)) })
      },
      decodeRequestCall(encodeHello(1, SECRET)),
      decodeRequestCall(encodeHello(1, SECRET, HELLO_ROLE_PROBE))
    ]
  },
  {
    id: ID('hello-refuses-a-malformed-secret'),
    calls: [
      {
        op: 'encodeHello',
        input: { requestId: 1, secretHex: 'a'.repeat(63) },
        run: () => encodeHello(1, 'a'.repeat(63))
      },
      {
        op: 'encodeHello',
        input: { requestId: 1, secretHex: 'A'.repeat(64) },
        run: () => encodeHello(1, 'A'.repeat(64))
      }
    ]
  },
  {
    id: ID('range-guards'),
    calls: [
      {
        op: 'encodeRequest',
        input: { requestId: -1, ordinal: 0, slot: 0, argBlob: '' },
        run: () => encodeRequest(-1, 0, 0)
      },
      {
        op: 'encodeRequest',
        input: { requestId: 2 ** 32, ordinal: 0, slot: 0, argBlob: '' },
        run: () => encodeRequest(2 ** 32, 0, 0)
      },
      {
        op: 'encodeRequest',
        input: { requestId: 1, ordinal: 65536, slot: 0, argBlob: '' },
        run: () => encodeRequest(1, 65536, 0)
      },
      {
        op: 'encodeRequest',
        input: { requestId: 1, ordinal: 0, slot: 65536, argBlob: '' },
        run: () => encodeRequest(1, 0, 65536)
      },
      {
        op: 'encodeResponse',
        input: { requestId: 1, status: 256, retBlob: '' },
        run: () => encodeResponse(1, 256)
      },
      {
        op: 'encodeResponse',
        input: { requestId: -1, status: 0, retBlob: '' },
        run: () => encodeResponse(-1, 0)
      }
    ]
  },
  {
    id: ID('encode-frame-cap'),
    calls: [
      // A frame whose declared length is exactly MAX_FRAME_BYTES encodes; one blob byte more throws.
      {
        op: 'encodeRequest',
        input: {
          requestId: 1,
          ordinal: 0,
          slot: 0,
          argBlobLength: MAX_ARG_BLOB,
          bodyFill: '00'
        },
        run: () =>
          frameShape(encodeRequest(1, 0, 0, Buffer.alloc(MAX_ARG_BLOB)))
      },
      {
        op: 'encodeRequest',
        input: {
          requestId: 1,
          ordinal: 0,
          slot: 0,
          argBlobLength: MAX_ARG_BLOB + 1,
          bodyFill: '00'
        },
        run: () => encodeRequest(1, 0, 0, Buffer.alloc(MAX_ARG_BLOB + 1))
      },
      {
        op: 'encodeResponse',
        input: {
          requestId: 1,
          status: 0,
          retBlobLength: MAX_RET_BLOB,
          bodyFill: '00'
        },
        run: () => frameShape(encodeResponse(1, 0, Buffer.alloc(MAX_RET_BLOB)))
      },
      {
        op: 'encodeResponse',
        input: {
          requestId: 1,
          status: 0,
          retBlobLength: MAX_RET_BLOB + 1,
          bodyFill: '00'
        },
        run: () => encodeResponse(1, 0, Buffer.alloc(MAX_RET_BLOB + 1))
      }
    ]
  },
  {
    id: ID('decode-shorter-than-the-length-field'),
    calls: [
      decodeRequestCall(Buffer.alloc(0)),
      decodeRequestCall(Buffer.from([0x01, 0x02, 0x03])),
      decodeResponseCall(Buffer.from([0x01, 0x02, 0x03]))
    ]
  },
  {
    id: ID('decode-declared-length-at-max-frame'),
    calls: [
      // Adjacency: a declared length of exactly MAX_FRAME_BYTES with the full body decodes.
      {
        op: 'decodeRequest',
        input: {
          declaredLength: MAX_FRAME_BYTES,
          requestId: 7,
          ordinal: INTERFACE_ORDINAL.user,
          slot: 2,
          argBlobLength: MAX_ARG_BLOB,
          bodyFill: '00'
        },
        run: () => {
          const decoded = decodeRequest(maxRequestFrame())
          return {
            requestId: decoded.requestId,
            ordinal: decoded.ordinal,
            slot: decoded.slot,
            argBlobLength: decoded.argBlob.length,
            argBlobAllFill: allZero(decoded.argBlob)
          }
        }
      },
      {
        op: 'decodeResponse',
        input: {
          declaredLength: MAX_FRAME_BYTES,
          requestId: 7,
          status: STATUS_OK,
          retBlobLength: MAX_RET_BLOB,
          bodyFill: '00'
        },
        run: () => {
          const decoded = decodeResponse(maxResponseFrame())
          return {
            requestId: decoded.requestId,
            status: decoded.status,
            retBlobLength: decoded.retBlob.length,
            retBlobAllFill: allZero(decoded.retBlob)
          }
        }
      }
    ]
  },
  {
    id: ID('decode-declared-length-over-max-frame-reads-no-body'),
    calls: [
      // One byte over: only the length field is supplied, so a throw of FrameTooLargeError (not
      // FrameTruncatedError) proves the cap is checked before any body is read.
      decodeRequestCall(withLength(MAX_FRAME_BYTES + 1, Buffer.alloc(0))),
      decodeResponseCall(withLength(MAX_FRAME_BYTES + 1, Buffer.alloc(0))),
      decodeRequestCall(withLength(0xffffffff, Buffer.alloc(0)))
    ]
  },
  {
    id: ID('decode-declared-length-below-the-header'),
    calls: [
      // A request header is 8 bytes (id, ordinal, slot), a response header 5 (id, status).
      decodeRequestCall(withLength(7, Buffer.alloc(7))),
      decodeRequestCall(withLength(0, Buffer.alloc(0))),
      decodeResponseCall(withLength(4, Buffer.alloc(4))),
      decodeResponseCall(withLength(0, Buffer.alloc(0)))
    ]
  },
  {
    id: ID('decode-header-announces-more-than-the-buffer-holds'),
    calls: [
      decodeRequestCall(withLength(100, Buffer.alloc(8))),
      decodeResponseCall(withLength(100, Buffer.alloc(5))),
      // One byte short of the declared length (9: a header and a 1-byte blob, with the blob missing).
      decodeRequestCall(withLength(9, Buffer.alloc(8)))
    ]
  },
  {
    id: ID('decode-two-concatenated-frames'),
    calls: [
      // TS decode exposes no consumed-byte count; the first frame's length bounds its blob, so only the
      // first frame decodes and the second is left in the buffer.
      decodeRequestCall(
        Buffer.concat([
          encodeRequest(1, INTERFACE_ORDINAL.user, 1, Buffer.from([0xaa])),
          encodeRequest(2, INTERFACE_ORDINAL.friends, 2, Buffer.from([0xbb]))
        ])
      ),
      decodeResponseCall(
        Buffer.concat([
          encodeResponse(1, STATUS_OK, Buffer.from([0xaa])),
          encodeResponse(2, STATUS_ERR, Buffer.from([0xbb]))
        ])
      )
    ]
  }
]

const CASE_IDS = CASES.map((c) => c.id)

async function runCase(def: ProtocolCase): Promise<void> {
  await withSteamBridgeOracleProfile((p) => {
    const steps: GoldenStep[] = def.calls.map((call) =>
      recordStep(p, call.op, call.input, attempt(call.run))
    )
    writeOrCompareGolden(
      FAMILY,
      def.id,
      goldenCase(p, { family: FAMILY, case: def.id, tag: 'none', steps }),
      MODE
    )
  })
}

describe('steam bridge oracle: helper_protocol', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await runCase(def)
  })

  it('records the length-cap adjacency and the empty-blob edges', () => {
    for (const id of [
      ID('decode-declared-length-at-max-frame'),
      ID('decode-declared-length-over-max-frame-reads-no-body'),
      ID('decode-shorter-than-the-length-field'),
      ID('request-round-trip-arg-blobs'),
      ID('response-round-trip-empty-ret-blob')
    ]) {
      expect(CASE_IDS).toContain(id)
    }
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, HELPER_PROTOCOL_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, HELPER_PROTOCOL_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, HELPER_PROTOCOL_FLOOR)
  })
})
