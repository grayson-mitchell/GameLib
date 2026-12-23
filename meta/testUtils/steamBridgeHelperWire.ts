/**
 * TEST-ONLY: the native helper's binary wire frame, for the tests that talk to the compiled C helper
 * (`native/steam-bridge/helper/bridge_helper.c`) over its loopback socket: its integration suite
 * (`helperIntegration.test.ts`) and the generator test (`meta/__tests__/gen_vtables.test.ts`, which
 * pins the generated shim's slot defines to `CONTROL_SLOT`).
 *
 * Production speaks this wire in Rust (`gamelib-steambridge/src/helper/protocol.rs`). This codec is
 * held to the recorded `helper_protocol` goldens by its own test (`steamBridgeHelperWire.test.ts`),
 * so it, the Rust codec and the recording cannot drift.
 *
 * Both request and response frames start with a 4-byte LE length whose VALUE EXCLUDES ITSELF:
 *
 *   Request:  [4B len][4B request_id][2B ordinal][2B slot][argBlob...]
 *             ordinal 0 = flat API, 1 = ISteamUser, 2 = ISteamFriends, 0xffff = CONTROL
 *   Response: [4B len][4B request_id][1B status][retBlob...]
 *             status 0 = ok, 1 = err (a CONTROL WHOAMI err with a ONE-byte retBlob is a reason code)
 *
 * HEALTH and HELLO are the only slots the helper serves unauthenticated; HELLO carries the 64-hex
 * per-spawn secret (plus an optional probe role byte). A 64-bit Steam ID is bytes, never a number.
 */

const LENGTH_FIELD_BYTES = 4
const REQUEST_ID_BYTES = 4
const ORDINAL_BYTES = 2
const SLOT_BYTES = 2
const STATUS_BYTES = 1

/** Byte count of request_id+ordinal+slot. */
const REQUEST_HEADER_BYTES = REQUEST_ID_BYTES + ORDINAL_BYTES + SLOT_BYTES // 8

/** Byte count of request_id+status. */
const RESPONSE_HEADER_BYTES = REQUEST_ID_BYTES + STATUS_BYTES // 5

/** The hard cap on a frame's DECLARED length, checked before any slice of the body. */
export const MAX_FRAME_BYTES = 65536

/** The generator's ordinal assignment; ordinal 0 is the flat `SteamAPI_*` exports. */
export const INTERFACE_ORDINAL = {
  flat: 0,
  user: 1,
  friends: 2
} as const

/** The reserved ordinal of the CONTROL frame, never a real Steamworks interface. */
export const CONTROL_ORDINAL = 0xffff

/**
 * The CONTROL slots. Slots 3, 13 and 14 are retired and never reused (an old shim could still send
 * them); the goldens pin that list.
 */
export const CONTROL_SLOT = {
  health: 0,
  whoami: 1,
  hello: 2,
  reportVersion: 4,
  reportInit: 5,
  drainCallbacks: 6,
  reportNullSret: 7,
  reportStubCall: 8,
  requestCurrentStats: 9,
  reportCbDispatch: 10,
  drainCallResults: 11,
  drainServerEvents: 12,
  reportCbRegister: 15
} as const

/** Env var carrying the per-spawn secret backend -> helper (never argv). */
export const BRIDGE_SECRET_ENV = 'GAMELIB_BRIDGE_SECRET'

/** Secret length in ASCII hex chars; equals `BRIDGE_SECRET_HEX_LEN` in `bridge_helper.c`. */
export const BRIDGE_SECRET_HEX_LEN = 64

/** The single trailing role byte on HELLO that marks a readiness probe: it authenticates but is not logged as a shim attach. */
export const HELLO_ROLE_PROBE = 0x01

const SECRET_HEX = /^[0-9a-f]{64}$/

type ControlSlotName = keyof typeof CONTROL_SLOT

export const STATUS_OK = 0
/** Generic error, or (on a CONTROL WHOAMI) "not yet inited against a live session". */
export const STATUS_ERR = 1

/** WHOAMI err reason: InitFlat succeeded but the SteamUser accessor could not be resolved. Equals the C define. */
export const WHOAMI_ERR_REASON_ACCESSOR_MISSING = 0x02

/** WHOAMI err reason: Mac Steam is parked at its sign-in screen (no signed-in account). Equals the C define. */
export const WHOAMI_ERR_REASON_NOT_SIGNED_IN = 0x03

/** WHOAMI err reason: Steam holds the account but is not logged on (offline mode, or kicked). Equals the C define. */
export const WHOAMI_ERR_REASON_NOT_LOGGED_ON = 0x04

interface DecodedRequest {
  requestId: number
  ordinal: number
  slot: number
  argBlob: Buffer
}

interface DecodedResponse {
  requestId: number
  status: number
  retBlob: Buffer
}

/** Thrown when a frame's DECLARED length exceeds `MAX_FRAME_BYTES`, before any body is read. */
export class FrameTooLargeError extends Error {
  constructor(declaredLength: number) {
    super(
      `Frame declares length ${declaredLength}, exceeding MAX_FRAME_BYTES (${MAX_FRAME_BYTES}) -- rejected before allocating (T-24-03)`
    )
    this.name = 'FrameTooLargeError'
  }
}

/** Thrown when the buffer holds fewer bytes than the frame's own declared length promises. */
export class FrameTruncatedError extends Error {
  constructor(declaredLength: number, availableLength: number) {
    super(
      `Frame declares length ${declaredLength} but only ${availableLength} bytes are available -- truncated, not accepted`
    )
    this.name = 'FrameTruncatedError'
  }
}

function assertUint16(value: number, fieldName: string): void {
  if (!Number.isInteger(value) || value < 0 || value > 0xffff) {
    throw new RangeError(
      `${fieldName} must be a uint16 (0-65535), got ${value}`
    )
  }
}

function assertUint32(value: number, fieldName: string): void {
  if (!Number.isInteger(value) || value < 0 || value > 0xffffffff) {
    throw new RangeError(`${fieldName} must be a uint32, got ${value}`)
  }
}

function assertUint8(value: number, fieldName: string): void {
  if (!Number.isInteger(value) || value < 0 || value > 0xff) {
    throw new RangeError(`${fieldName} must be a uint8 (0-255), got ${value}`)
  }
}

export function encodeRequest(
  requestId: number,
  ordinal: number,
  slot: number,
  argBlob: Buffer = Buffer.alloc(0)
): Buffer {
  assertUint32(requestId, 'requestId')
  assertUint16(ordinal, 'ordinal')
  assertUint16(slot, 'slot')

  const totalLen = REQUEST_HEADER_BYTES + argBlob.length
  if (totalLen > MAX_FRAME_BYTES) {
    throw new FrameTooLargeError(totalLen)
  }

  const buf = Buffer.alloc(LENGTH_FIELD_BYTES + totalLen)
  buf.writeUInt32LE(totalLen, 0)
  buf.writeUInt32LE(requestId, 4)
  buf.writeUInt16LE(ordinal, 8)
  buf.writeUInt16LE(slot, 10)
  argBlob.copy(buf, 12)
  return buf
}

/** Decodes the first request frame in `buffer`; the cap is checked before the arg blob is sliced. */
export function decodeRequest(buffer: Buffer): DecodedRequest {
  if (buffer.length < LENGTH_FIELD_BYTES) {
    throw new FrameTruncatedError(LENGTH_FIELD_BYTES, buffer.length)
  }

  const totalLen = buffer.readUInt32LE(0)
  if (totalLen > MAX_FRAME_BYTES) {
    throw new FrameTooLargeError(totalLen)
  }
  if (totalLen < REQUEST_HEADER_BYTES) {
    throw new FrameTruncatedError(REQUEST_HEADER_BYTES, totalLen)
  }

  const frameEnd = LENGTH_FIELD_BYTES + totalLen
  if (buffer.length < frameEnd) {
    throw new FrameTruncatedError(frameEnd, buffer.length)
  }

  return {
    requestId: buffer.readUInt32LE(4),
    ordinal: buffer.readUInt16LE(8),
    slot: buffer.readUInt16LE(10),
    argBlob: buffer.subarray(12, frameEnd)
  }
}

export function encodeResponse(
  requestId: number,
  status: number,
  retBlob: Buffer = Buffer.alloc(0)
): Buffer {
  assertUint32(requestId, 'requestId')
  assertUint8(status, 'status')

  const totalLen = RESPONSE_HEADER_BYTES + retBlob.length
  if (totalLen > MAX_FRAME_BYTES) {
    throw new FrameTooLargeError(totalLen)
  }

  const buf = Buffer.alloc(LENGTH_FIELD_BYTES + totalLen)
  buf.writeUInt32LE(totalLen, 0)
  buf.writeUInt32LE(requestId, 4)
  buf.writeUInt8(status, 8)
  retBlob.copy(buf, 9)
  return buf
}

/** Decodes the first response frame in `buffer`; the cap is checked before the ret blob is sliced. */
export function decodeResponse(buffer: Buffer): DecodedResponse {
  if (buffer.length < LENGTH_FIELD_BYTES) {
    throw new FrameTruncatedError(LENGTH_FIELD_BYTES, buffer.length)
  }

  const totalLen = buffer.readUInt32LE(0)
  if (totalLen > MAX_FRAME_BYTES) {
    throw new FrameTooLargeError(totalLen)
  }
  if (totalLen < RESPONSE_HEADER_BYTES) {
    throw new FrameTruncatedError(RESPONSE_HEADER_BYTES, totalLen)
  }

  const frameEnd = LENGTH_FIELD_BYTES + totalLen
  if (buffer.length < frameEnd) {
    throw new FrameTruncatedError(frameEnd, buffer.length)
  }

  return {
    requestId: buffer.readUInt32LE(4),
    status: buffer.readUInt8(8),
    retBlob: buffer.subarray(9, frameEnd)
  }
}

/** A CONTROL request frame (reserved `CONTROL_ORDINAL`) with an empty arg blob. */
export function encodeControl(
  requestId: number,
  slot: ControlSlotName
): Buffer {
  return encodeRequest(
    requestId,
    CONTROL_ORDINAL,
    CONTROL_SLOT[slot],
    Buffer.alloc(0)
  )
}

/**
 * The CONTROL HELLO request (slot 2): the arg blob is the 64 ASCII hex bytes of the secret,
 * optionally followed by ONE role byte (`HELLO_ROLE_PROBE`). Throws on a secret that is not exactly
 * 64 lowercase hex chars.
 */
export function encodeHello(
  requestId: number,
  secretHex: string,
  role?: number
): Buffer {
  if (!SECRET_HEX.test(secretHex)) {
    throw new RangeError(
      `secret must be exactly ${BRIDGE_SECRET_HEX_LEN} lowercase hex chars`
    )
  }
  const secretBytes = Buffer.from(secretHex, 'ascii')
  const blob =
    role === undefined
      ? secretBytes
      : Buffer.concat([secretBytes, Buffer.from([role])])
  return encodeRequest(requestId, CONTROL_ORDINAL, CONTROL_SLOT.hello, blob)
}
