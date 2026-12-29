/**
 * TS -> Rust IPC contract generator (Phase 67, D-16..D-18).
 *
 * Reads the renderer transport contract (`src/common/types/sidecarTransport.ts`), the channel
 * schemas (`src/common/types/ipc/channelSchemas.ts`) and the native channel manifest
 * (`src/common/types/ipc/nativeChannels.json`) and writes `src-tauri/src/ipc_contract.rs`: the
 * transport constants the shell shares with the renderer, the renderer allow-list and the native
 * invoke/send channel sets. It also writes the renderer channel snapshot
 * (`src/common/types/ipc/ipcSchemaSnapshot.json`).
 *
 * The `rustInvoke` half (the channel name enum and one `<Channel>Args` struct per channel) left in
 * Phase 98.5 (98.5-10) with the Node sidecar that sent it: a native handler's argument decoder is
 * hand-written beside the handler.
 *
 * Run with `pnpm gen:ipc-contract`. The generated file is COMMITTED so `cargo build` needs no Node;
 * `pnpm check:ipc-contract` (CI + path-filtered pre-commit) regenerates in memory and fails on any
 * difference.
 *
 * Imports below are relative on purpose: `meta/runTs.cjs` bundling does not honour tsconfig baseUrl.
 */
import { readFileSync, writeFileSync } from 'fs'
import { join } from 'path'
import { z } from 'zod'
import {
  FRONTEND_MESSAGE_EVENT,
  IPC_INVALID_ARGS,
  IPC_INVALID_ARGS_MARKER,
  IPC_INVALID_CHANNEL_MARKER
} from '../src/common/types/sidecarTransport'
import {
  channelSchemas,
  collidingPushSchemas
} from '../src/common/types/ipc/channelSchemas'

const OUTPUT_REL = 'src-tauri/src/ipc_contract.rs'
const SNAPSHOT_REL = 'src/common/types/ipc/ipcSchemaSnapshot.json'
const NATIVE_MANIFEST_REL = 'src/common/types/ipc/nativeChannels.json'
const GENERATOR = 'meta/genIpcContract.ts'
const REGEN_CMD = 'pnpm gen:ipc-contract'

type JsonNode = Record<string, unknown>

function rustStr(s: string): string {
  return JSON.stringify(s)
}

/** One channel the Rust native router owns (Phase 83, D-06/D-07). */
interface NativeChannelSpec {
  kind: 'invoke' | 'send'
  /** kebab-case slice name, e.g. 'app-shell' */
  slice: string
  /** documentation of the positional args; the Rust args type is the schema authority */
  args: unknown[]
  returns: string
  /** positional-arg arrays the handler must accept */
  valid: unknown[][]
  /** positional-arg arrays the handler must reject; never empty */
  invalid: unknown[][]
}

export interface NativeManifest {
  channels: Record<string, NativeChannelSpec>
}

// `.` is allowed because the renderer's dotted channels (`steamgriddb.searchGame`) move native as
// they are. It is ASCII, so the sorted order is still the byte order `binary_search` needs.
const NATIVE_NAME = /^[A-Za-z0-9:_.-]+$/
const NATIVE_SLICE = /^[a-z0-9]+(-[a-z0-9]+)*$/

function isArrayOfArrays(v: unknown): v is unknown[][] {
  return Array.isArray(v) && v.every((x) => Array.isArray(x))
}

/**
 * Validates `nativeChannels.json`. Every refusal names the channel. The name charset is the
 * reason sorted output equals the byte order Rust's `binary_search` needs.
 */
export function parseNativeManifest(raw: unknown): NativeManifest {
  const bad = (name: string, what: string): never => {
    throw new Error(`genIpcContract: native channel "${name}": ${what}`)
  }
  if (typeof raw !== 'object' || raw === null || Array.isArray(raw)) {
    throw new Error('genIpcContract: native manifest must be an object')
  }
  const channels = (raw as { channels?: unknown }).channels
  if (
    typeof channels !== 'object' ||
    channels === null ||
    Array.isArray(channels)
  ) {
    throw new Error('genIpcContract: native manifest needs a "channels" object')
  }
  const out: Record<string, NativeChannelSpec> = {}
  for (const [name, value] of Object.entries(channels)) {
    if (!NATIVE_NAME.test(name)) {
      bad(name, 'name must match [A-Za-z0-9:_.-]')
    }
    const e = value as Partial<Record<keyof NativeChannelSpec, unknown>> | null
    if (typeof e !== 'object' || e === null)
      bad(name, 'entry must be an object')
    const spec = e as Partial<Record<keyof NativeChannelSpec, unknown>>
    if (spec.kind !== 'invoke' && spec.kind !== 'send') {
      bad(name, 'kind must be "invoke" or "send"')
    }
    if (typeof spec.slice !== 'string' || !NATIVE_SLICE.test(spec.slice)) {
      bad(name, 'slice must be a kebab-case string')
    }
    if (!Array.isArray(spec.args)) bad(name, 'args must be an array')
    if (typeof spec.returns !== 'string') bad(name, 'returns must be a string')
    if (!isArrayOfArrays(spec.valid)) {
      bad(name, 'valid must be an array of positional arg arrays')
    }
    if (!isArrayOfArrays(spec.invalid) || spec.invalid.length === 0) {
      bad(name, 'invalid must be a non-empty array of positional arg arrays')
    }
    out[name] = spec as unknown as NativeChannelSpec
  }
  return { channels: out }
}

export interface ContractInput {
  constants: Record<string, string>
  /**
   * name -> caller/kind of the inbound-keyed channel map. Drives RENDERER_CHANNELS: caller
   * 'renderer' and kind invoke|send only. Omitted = no allow-list is emitted.
   */
  entries?: Record<string, { caller: string; kind: string }>
  /**
   * Native channel manifest (Phase 83). Its names join RENDERER_CHANNELS and the sorted
   * NATIVE_INVOKE_CHANNELS / NATIVE_SEND_CHANNELS sets are emitted. Omitted = no native sets.
   */
  native?: NativeManifest
  /**
   * Names in the colliding-push map (`collidingPushSchemas`). Together with `entries` they are the
   * inbound schema names; a native channel naming one of them has two owners (83-05).
   */
  collidingPush?: readonly string[]
}

/**
 * Phase 83-05 (D-06): a channel is owned by the Rust native router or by an inbound schema entry, never both.
 * Throws naming the channel when a manifest name is also an inbound schema entry or a colliding push name.
 * One helper so the contract and the snapshot cannot disagree about what counts as a collision.
 *
 * Phase 98 (98-09): a plain `push` entry (backend -> renderer, typing only, never parsed) is not an owner of anything: it has no inbound
 * direction. `connectivity-changed` is the one name that is both the Rust-owned renderer send and the push the owner makes, and it is
 * a push entry in `channelSchemas` now that no inbound schema shares its name, so a push entry is skipped here. An inbound entry and a
 * name in the colliding-push map (a push that shares its name with an inbound channel) still count.
 */
function assertSingleOwner(
  native: NativeManifest | undefined,
  entries: Record<string, { kind: string }> | undefined,
  collidingPush: readonly string[] | undefined
): void {
  if (native === undefined) return
  const push = new Set(collidingPush ?? [])
  for (const name of Object.keys(native.channels).sort()) {
    const entry =
      entries !== undefined &&
      Object.prototype.hasOwnProperty.call(entries, name)
        ? entries[name]
        : undefined
    if ((entry !== undefined && entry.kind !== 'push') || push.has(name)) {
      throw new Error(
        `native channel ${name} also has an inbound schema (two owners)`
      )
    }
  }
}

/** Sorted manifest names of one kind. */
function nativeNames(
  native: NativeManifest,
  kind: 'invoke' | 'send'
): string[] {
  return Object.keys(native.channels)
    .filter((n) => native.channels[n]?.kind === kind)
    .sort()
}

/** Sorted names the renderer may invoke or send (D-14). Shell, local and push are excluded. */
function rendererChannelNames(
  entries: Record<string, { caller: string; kind: string }>
): string[] {
  return Object.keys(entries)
    .filter((n) => {
      const e = entries[n]
      return (
        e !== undefined &&
        e.caller === 'renderer' &&
        (e.kind === 'invoke' || e.kind === 'send')
      )
    })
    .sort()
}

export function renderIpcContract(input: ContractInput): string {
  assertSingleOwner(input.native, input.entries, input.collidingPush)
  const consts = Object.entries(input.constants)
    .map(([k, v]) => `pub(crate) const ${k}: &str = ${rustStr(v)};`)
    .join('\n')

  let allowList = ''
  if (input.entries) {
    const names = [
      ...new Set([
        ...rendererChannelNames(input.entries),
        ...(input.native ? Object.keys(input.native.channels) : [])
      ])
    ].sort()
    allowList = `/// Channel names the renderer may name through \`sidecar_invoke\` / \`sidecar_send\` (D-14): every\n/// schema entry with caller 'renderer' and kind invoke or send, plus every native channel, sorted.\n/// Shell-only, local and push channels are absent. Arguments are validated by the native handler.\npub(crate) const RENDERER_CHANNELS: &[&str] = &[\n${names.map((n) => `    ${rustStr(n)},`).join('\n')}\n];\n\npub(crate) fn is_renderer_channel(name: &str) -> bool {\n    RENDERER_CHANNELS.binary_search(&name).is_ok()\n}`
  }

  let nativeBlock = ''
  if (input.native) {
    const native = input.native
    const set = (kind: 'invoke' | 'send'): string => {
      const body = nativeNames(native, kind)
        .map((n) => `    ${rustStr(n)},`)
        .join('\n')
      return body.length > 0 ? `[\n${body}\n]` : '[]'
    }
    nativeBlock = `/// Renderer invoke channels owned by the Rust native router (Phase 83), sorted. Generated from\n/// src/common/types/ipc/nativeChannels.json.\npub(crate) const NATIVE_INVOKE_CHANNELS: &[&str] = &${set('invoke')};\n\n/// Renderer send channels owned by the Rust native router (Phase 83), sorted.\npub(crate) const NATIVE_SEND_CHANNELS: &[&str] = &${set('send')};\n\npub(crate) fn is_native_invoke_channel(name: &str) -> bool {\n    NATIVE_INVOKE_CHANNELS.binary_search(&name).is_ok()\n}\n\npub(crate) fn is_native_send_channel(name: &str) -> bool {\n    NATIVE_SEND_CHANNELS.binary_search(&name).is_ok()\n}`
  }

  const parts = [
    `// @generated by ${GENERATOR} — DO NOT EDIT. Regenerate with: ${REGEN_CMD}\n//\n// Phase 67 (D-16..D-18): src/common/types/sidecarTransport.ts, the channel schemas and\n// src/common/types/ipc/nativeChannels.json are the only source of these items.\n// \`pnpm check:ipc-contract\` fails CI when this file is stale.\n//\n// dead_code is allowed because members are consumed by tests and by cfg-specific code.\n#![allow(dead_code)]`,
    consts,
    allowList,
    nativeBlock
  ].filter((p) => p.length > 0)
  return `${parts.join('\n\n')}\n`
}

/** One `channelSchemas` entry as the snapshot reads it (the shape of `ChannelEntry`). */
interface SnapshotEntryInput {
  caller: string
  kind: string
  args: z.ZodType
}

/**
 * Lowest renderer-channel count the snapshot generator accepts (83-05, D-06 vacuous-pass guard).
 * Measured at execution on 2026-11-20: 237 renderer channels (236 sidecar plus 1 native,
 * getHeroicVersion); the floor was that minus 6.
 * A truncated or empty scan fails loudly instead of writing, or passing `--check` against, a
 * snapshot that proves nothing. Raise it when the channel set grows for good; never lower it to
 * make a red run green. Lowered first, by exactly 2 (231 to 229), when the operator-decided cleanup
 * deleted the caller-less native `isLoggedIn` and `getEpicGamesStatus` channels (debug/epic-at-boot,
 * 232 to 230 renderer channels, the one-channel margin kept): a deliberate removal, not a broken scan.
 * Lowered again by exactly 2 (229 to 227) for the same reason when Epic's code sign-in form took its
 * two fixed-page link channels with it (quick 261229-c3e, 230 to 228).
 */
export const SNAPSHOT_CHANNELS_FLOOR = 227

/**
 * The committed IPC schema snapshot (83-05, D-06): one entry per renderer channel with its kind,
 * its owner and its argument schema. Native args are the manifest's args description (plus
 * `returns`). The owner `sidecar` is a leftover label for a `channelSchemas` entry with no native
 * handler, whose args are the zod tuple's JSON Schema in input mode; the committed snapshot holds none.
 *
 * Sorted by channel name; each entry's keys are emitted in a fixed order, so two runs on the same
 * tree are byte-identical. A reviewer sees every renderer-reachable channel change as a diff.
 */
export function renderIpcSchemaSnapshot(input: {
  entries: Record<string, SnapshotEntryInput>
  native: NativeManifest
  floor: number
  collidingPush?: readonly string[]
}): string {
  assertSingleOwner(input.native, input.entries, input.collidingPush)
  const rows: {
    channel: string
    kind: string
    owner: 'native' | 'sidecar'
    args: unknown
    returns?: string
  }[] = []
  for (const name of rendererChannelNames(input.entries)) {
    const e = input.entries[name]
    if (e === undefined) continue
    const schema = z.toJSONSchema(e.args, {
      io: 'input',
      unrepresentable: 'any'
    }) as JsonNode
    delete schema.$schema
    rows.push({ channel: name, kind: e.kind, owner: 'sidecar', args: schema })
  }
  for (const name of Object.keys(input.native.channels)) {
    const spec = input.native.channels[name]
    if (spec === undefined) continue
    rows.push({
      channel: name,
      kind: spec.kind,
      owner: 'native',
      args: spec.args,
      returns: spec.returns
    })
  }
  rows.sort((a, b) =>
    a.channel < b.channel ? -1 : a.channel > b.channel ? 1 : 0
  )
  if (rows.length < input.floor) {
    throw new Error(
      `ipc schema snapshot: scanned ${rows.length} renderer channels, below the floor ${input.floor}`
    )
  }
  // Keys are listed explicitly so the emitted order is fixed regardless of how a row was built.
  const channels = rows.map((r) =>
    r.returns === undefined
      ? { channel: r.channel, kind: r.kind, owner: r.owner, args: r.args }
      : {
          channel: r.channel,
          kind: r.kind,
          owner: r.owner,
          args: r.args,
          returns: r.returns
        }
  )
  const doc = { generatedBy: GENERATOR, channelCount: rows.length, channels }
  return `${JSON.stringify(doc, null, 2)}\n`
}

// ---------------------------------------------------------------------------
// CLI
// ---------------------------------------------------------------------------

const RECOGNISED_FLAGS = ['--check']

export function parseCliFlags(argv: string[]): { check: boolean } {
  let check = false
  for (const token of argv) {
    if (token === '--check') {
      check = true
      continue
    }
    // A typo must fail loudly rather than degrade into a plain regenerate.
    throw new Error(
      `${GENERATOR}: unrecognised argument "${token}". Recognised flags: ${RECOGNISED_FLAGS.join(', ')}.`
    )
  }
  return { check }
}

function loadNative(): NativeManifest {
  return parseNativeManifest(
    JSON.parse(
      readFileSync(join(process.cwd(), NATIVE_MANIFEST_REL), 'utf8')
    ) as unknown
  )
}

export function buildContract(): string {
  return renderIpcContract({
    constants: {
      FRONTEND_MESSAGE_EVENT,
      IPC_INVALID_CHANNEL_MARKER,
      IPC_INVALID_ARGS_MARKER,
      IPC_INVALID_ARGS
    },
    // channelSchemas is inbound-keyed: pushes whose names collide with an inbound channel live
    // in collidingPushSchemas and are NOT here, so a push name never opens (or shadows) the
    // renderer invoke/send direction.
    entries: channelSchemas,
    native: loadNative(),
    collidingPush: Object.keys(collidingPushSchemas)
  })
}

function buildSnapshot(): string {
  return renderIpcSchemaSnapshot({
    entries: channelSchemas,
    native: loadNative(),
    floor: SNAPSHOT_CHANNELS_FLOOR,
    collidingPush: Object.keys(collidingPushSchemas)
  })
}

function main(): void {
  let flags: { check: boolean }
  try {
    flags = parseCliFlags(process.argv.slice(2))
  } catch (e) {
    console.error(`::error::${(e as Error).message}`)
    process.exit(1)
  }
  const outputs = [
    { rel: OUTPUT_REL, next: buildContract() },
    { rel: SNAPSHOT_REL, next: buildSnapshot() }
  ]
  if (flags.check) {
    let stale = false
    for (const { rel, next } of outputs) {
      let current = ''
      try {
        current = readFileSync(join(process.cwd(), rel), 'utf8')
      } catch {
        // missing counts as stale
      }
      if (current !== next) {
        console.error(`::error::${rel} is stale; run ${REGEN_CMD}`)
        stale = true
      } else {
        console.log(`${rel} is up to date`)
      }
    }
    if (stale) process.exit(1)
    return
  }
  for (const { rel, next } of outputs) {
    writeFileSync(join(process.cwd(), rel), next)
    console.log(`wrote ${rel}`)
  }
}

// Guarded so the jest suite can import the pure emitter without running the CLI.
if (!process.env.JEST_WORKER_ID) main()
