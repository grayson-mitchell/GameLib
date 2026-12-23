/**
 * Assumption A3 (67-19): every channel the preload binds or sends is on the renderer allow-list
 * the Rust relay enforces, or is tagged 'local'. A miss here would be a legitimate call the relay
 * silently blocks (T-67-62). Also guards the generator's filter against the same computation
 * done here (T-67-63).
 */
import { readdirSync, readFileSync } from 'fs'
import { join } from 'path'

import { channelSchemas } from '../../src/common/types/ipc/channelSchemas'
import * as transport from '../../src/common/types/sidecarTransport'
import { nativeChannelNames } from '../testUtils/ipcDomainParse'
import { defined } from './fixtures/indexed'

const ROOT = join(__dirname, '../..')
const PRELOAD = join(ROOT, 'src/preload')

/** Strip block and line comments so doc examples are not read as bindings. */
function stripComments(src: string): string {
  return src
    .replace(/\/\*[\s\S]*?\*\//g, '')
    .replace(/(^|[^:'"`])\/\/.*$/gm, '$1')
}

function sourceFiles(dir: string): string[] {
  const out: string[] = []
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    if (e.name === '__tests__') continue
    const p = join(dir, e.name)
    if (e.isDirectory()) out.push(...sourceFiles(p))
    else if (/\.tsx?$/.test(e.name)) out.push(p)
  }
  return out
}

const BIND =
  /\b(makeHandlerInvoker|makeListenerCaller|frontendListenerSlot)\s*(?:<[^>]*>)?\s*\(\s*(['"`])([^'"`]+)\2/g

function preloadChannels(): Map<string, string> {
  const bound = new Map<string, string>() // channel -> where
  for (const file of sourceFiles(PRELOAD)) {
    const src = stripComments(readFileSync(file, 'utf8'))
    for (const m of src.matchAll(BIND)) {
      if (m[1] === 'frontendListenerSlot') continue // push: not an allow-list member
      bound.set(defined(m[3], 'BIND channel capture'), `${file}`)
    }
  }
  // tauriTransport sends/invokes: literal channels and the STORE_*_CHANNEL constants
  const tt = stripComments(
    readFileSync(join(PRELOAD, 'tauriTransport.ts'), 'utf8')
  )
  for (const m of tt.matchAll(/(?<![\w.])send\(\s*(['"])([^'"]+)\1/g)) {
    bound.set(defined(m[2], 'send channel capture'), 'tauriTransport.ts')
  }
  for (const m of tt.matchAll(
    /(?<![\w.])(?:send|invoke)(?:<[^>]*>)?\(\s*([A-Z_]+_CHANNEL)\b/g
  )) {
    const v = (transport as Record<string, unknown>)[
      defined(m[1], 'channel constant capture')
    ]
    if (typeof v !== 'string') throw new Error(`unknown constant ${m[1]}`)
    bound.set(v, 'tauriTransport.ts')
  }
  return bound
}

/**
 * Phase 83 (D-06/D-14): the generator's RENDERER_CHANNELS is every renderer invoke/send schema
 * entry PLUS every channel the Rust native router owns (`nativeChannels.json`, which has no zod
 * entry). The native names are read from the manifest, as the other censuses do, never a hand list.
 */
function computedRendererSet(): string[] {
  const schemaNames = Object.keys(channelSchemas).filter((n) => {
    const e = defined(channelSchemas[n], `channel schema ${n}`)
    return e.caller === 'renderer' && (e.kind === 'invoke' || e.kind === 'send')
  })
  return [...new Set([...schemaNames, ...nativeChannelNames()])].sort()
}

function rustList(): string[] {
  const rs = readFileSync(join(ROOT, 'src-tauri/src/ipc_contract.rs'), 'utf8')
  const body = /RENDERER_CHANNELS: &\[&str\] = &\[([\s\S]*?)\];/.exec(rs)?.[1]
  if (body === undefined) throw new Error('RENDERER_CHANNELS not found')
  return [...body.matchAll(/"([^"]+)"/g)].map((m) =>
    defined(m[1], 'RENDERER_CHANNELS entry')
  )
}

describe('renderer channel allow-list', () => {
  const allowed = new Set(computedRendererSet())

  test('the preload surface was actually found', () => {
    expect(preloadChannels().size).toBeGreaterThan(100)
  })

  test('every preload invoke/send channel is allow-listed or local', () => {
    const missing: string[] = []
    for (const [channel, where] of preloadChannels()) {
      if (allowed.has(channel)) continue
      const e = Object.prototype.hasOwnProperty.call(channelSchemas, channel)
        ? channelSchemas[channel]
        : undefined
      if (e?.caller === 'local') continue
      missing.push(`${channel} (${where})`)
    }
    expect(missing).toEqual([])
  })

  test('generated Rust list equals the TS computation', () => {
    expect(rustList()).toEqual(computedRendererSet())
  })

  test('generated list is byte-sorted (binary search precondition)', () => {
    const l = rustList()
    expect(l).toEqual(
      [...l].sort((a, b) => Buffer.compare(Buffer.from(a), Buffer.from(b)))
    )
  })

  test('shell-only and dev channels are excluded', () => {
    const l = new Set(rustList())
    for (const n of [
      'health',
      // 98.4-08 (T-98.4-22): the channel is gone and must stay unreachable.
      'handleProtocolUrl',
      'minimizeWindow',
      // 87-42 (T-87-41), retired in 97.3-16: the channel is gone and must stay unreachable.
      'engineSelectionChanged',
      // 96.2-14 (T-96.2-31), retired in 97.3-13: the channel is gone and must stay unreachable.
      'steamBridgeSessionEvent',
      // 88.2-15 (T-88.2-23): Rust to sidecar only; the renderer cannot pose as a runner's output.
      'runnerOutput',
      'runnerSpawned',
      // 91.1-14 (T-91.1-31): Rust to sidecar only; the renderer cannot forge an Epic library change.
      'legendaryLibraryChanged',
      // 92.3-14 (T-92.3-43): the renderer cannot forge Steam's `credentialsMissing` flag. 98.3-14: the frame is deleted; the
      // flag is written by the shell, and the name must stay unreachable.
      'steamCredentialsMissingChanged',
      // 92.1-06 (T-92.1-14): Rust to sidecar only; the renderer cannot forge a GOG library change.
      'gogLibraryChanged',
      // 92.3-01 (T-92.3-04): Rust to sidecar only; the renderer cannot forge an Amazon library change.
      'nileLibraryChanged'
    ]) {
      expect(l.has(n)).toBe(false)
    }
  })

  test('engineSelectionChanged is retired (97.3-16): no schema, and the renderer cannot reach it', () => {
    expect(channelSchemas['engineSelectionChanged']).toBeUndefined()
    expect(allowed.has('engineSelectionChanged')).toBe(false)
    expect(preloadChannels().has('engineSelectionChanged')).toBe(false)
  })

  test('steamBridgeSessionEvent is retired (97.3-13): no schema, and the renderer cannot reach it', () => {
    expect(channelSchemas['steamBridgeSessionEvent']).toBeUndefined()
    expect(allowed.has('steamBridgeSessionEvent')).toBe(false)
    expect(preloadChannels().has('steamBridgeSessionEvent')).toBe(false)
  })

  test('the two Steam sign-in frames are retired (98.3-14): no schema, and the renderer cannot reach them', () => {
    for (const name of [
      'steamSignInChanged',
      'steamCredentialsMissingChanged'
    ]) {
      expect(channelSchemas[name]).toBeUndefined()
      expect(allowed.has(name)).toBe(false)
      expect(preloadChannels().has(name)).toBe(false)
    }
  })

  test('the three Mac arch verdict frames are retired (98.3-12): no schema, and the renderer cannot reach them', () => {
    for (const name of [
      'steamMacArchVerdict',
      'legendaryMacArchVerdict',
      'gogMacArchVerdict'
    ]) {
      expect(channelSchemas[name]).toBeUndefined()
      expect(allowed.has(name)).toBe(false)
      expect(preloadChannels().has(name)).toBe(false)
    }
  })

  test('runnerOutput and runnerSpawned are shell-originated send channels the renderer cannot reach (T-88.2-23)', () => {
    for (const name of ['runnerOutput', 'runnerSpawned']) {
      const entry = channelSchemas[name]
      expect(entry?.kind).toBe('send')
      expect(entry?.caller).toBe('shell')
      expect(allowed.has(name)).toBe(false)
      expect(preloadChannels().has(name)).toBe(false)
    }
  })

  test('legendaryLibraryChanged is a shell-originated send channel the renderer cannot reach (T-91.1-31)', () => {
    const entry = channelSchemas['legendaryLibraryChanged']
    expect(entry?.kind).toBe('send')
    expect(entry?.caller).toBe('shell')
    expect(allowed.has('legendaryLibraryChanged')).toBe(false)
    expect(preloadChannels().has('legendaryLibraryChanged')).toBe(false)
  })

  test('the GOG and Amazon frames are shell-originated send channels the renderer cannot reach (T-92.1-14, T-92.3-04)', () => {
    for (const name of [
      'gogLibraryChanged',
      // 92.3-01 (T-92.3-04): the renderer cannot forge an Amazon library change.
      'nileLibraryChanged'
    ]) {
      const entry = channelSchemas[name]
      expect(entry?.kind).toBe('send')
      expect(entry?.caller).toBe('shell')
      expect(allowed.has(name)).toBe(false)
      expect(preloadChannels().has(name)).toBe(false)
    }
  })

  test('the progress and awaiting-user frames are retired (93-22): no schema, and the renderer cannot reach them', () => {
    for (const name of [
      'steamInstallProgress',
      'legendaryProgress',
      'gogProgress',
      'gogInstallAwaitingUser',
      'nileProgress',
      'nileInstallAwaitingUser'
    ]) {
      expect(channelSchemas[name]).toBeUndefined()
      expect(allowed.has(name)).toBe(false)
      expect(preloadChannels().has(name)).toBe(false)
    }
  })

  test('a push-only name never opens the renderer direction', () => {
    const native = nativeChannelNames()
    for (const [n, e] of Object.entries(channelSchemas)) {
      // 98-09 (2026-12-18): a push that shares its name with a Rust-owned renderer channel is allowed through that channel, not through the
      // push: `connectivity-changed` is the renderer's native send and the Rust owner's push to it, and only the send opens the direction.
      if (e.kind === 'push' && !native.has(n)) {
        expect(allowed.has(n)).toBe(false)
      }
    }
  })
})
