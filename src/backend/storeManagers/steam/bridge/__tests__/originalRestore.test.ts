/**
 * Quick 261026-lif: restoreBridgeSteamApiOriginals. Real fs under
 * mkdtempSync(tmpdir()), no network, no spawn. 90.1-23: the select-files download is
 * `steaminstall_select_files`, so the spec scripts that channel's reply (a double over
 * rustInvoke that writes the selected files into the staging tree) and reads what the TS sent.
 */
import {
  RUST_STEAMINSTALL_CANCEL,
  RUST_STEAMINSTALL_SELECT_FILES
} from 'common/types/sidecarTransport'
import type { SelectFilesArgs } from '../originalRestore'
import { at } from '../../__tests__/fixtures/indexed'
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  symlinkSync,
  writeFileSync
} from 'node:fs'
import { tmpdir } from 'node:os'
import { createHash } from 'node:crypto'
import { dirname, join } from 'node:path'

import { restoreBridgeSteamApiOriginals } from '../originalRestore'
import { yieldUntil } from 'backend/testUtils/yieldUntil'

jest.mock('backend/logger', () => ({
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logError: jest.fn(),
  LogPrefix: { Steam: 'Steam' }
}))

jest.mock('../importScan', () => ({ scanSteamApiImports: jest.fn() }))

jest.mock('backend/enginewine/twin', () => ({
  ...jest.requireActual<typeof import('backend/enginewine/twin')>(
    'backend/enginewine/twin'
  ),
  sanitizeBottleName: (n: string) => n,
  getBottleDir: jest.fn()
}))
jest.mock('../../bottle', () => ({
  DEFAULT_BRIDGE_BOTTLE_NAME: 'GameLibSteamBridge'
}))
jest.mock('../../bridgeBottle', () => ({}))

const SHIM = Buffer.from('MZ....GameLibSteamBridgeShim....')
const ORIG = Buffer.from('MZ-original-steam-api-bytes')
const sha1 = (b: Buffer) => createHash('sha1').update(b).digest('hex')

const CONFIG = { getSettings: () => ({ defaultSteamPath: '/steam' }) }

let bottle: string
let root: string
const INSTALLDIR = 'Game'

beforeEach(() => {
  bottle = mkdtempSync(join(tmpdir(), 'lif-restore-'))
  root = join(bottle, 'drive_c', 'steamapps', 'common', INSTALLDIR)
  mkdirSync(join(root, 'bin'), { recursive: true })
})
afterEach(() => {
  if (bottle.startsWith(tmpdir()))
    rmSync(bottle, { recursive: true, force: true })
})

const put = (rel: string, b: Buffer) => {
  const p = join(root, rel)
  mkdirSync(dirname(p), { recursive: true })
  writeFileSync(p, b)
  return p
}

/**
 * The channel double: `steaminstall_select_files` writes `files[rel]` bytes into staging for each
 * selected path and answers what Rust does; `steaminstall_cancel` answers true. Every call is recorded.
 */
function fakeDownload(
  files: Record<string, Buffer>,
  over: { status?: 'error' | 'cancelled'; sha1Override?: string } = {}
) {
  return jest.fn((channel: string, args: unknown[]): Promise<unknown> => {
    if (channel === RUST_STEAMINSTALL_CANCEL) return Promise.resolve(true)
    expect(channel).toBe(RUST_STEAMINSTALL_SELECT_FILES)
    const o = args[0] as SelectFilesArgs
    if (over.status) {
      return Promise.resolve({ status: over.status, files: [], error: 'boom' })
    }
    const out: Array<{ filename: string; size: number; sha1: string }> = []
    for (const [rel, bytes] of Object.entries(files)) {
      if (!o.selectPaths.includes(rel.toLowerCase())) continue
      const target = join(
        o.opts.targetSteamappsDir,
        'common',
        o.opts.installdir,
        rel
      )
      mkdirSync(dirname(target), { recursive: true })
      writeFileSync(target, bytes)
      out.push({
        filename: rel.replace(/\//g, '\\'),
        size: bytes.length,
        sha1: over.sha1Override ?? sha1(bytes)
      })
    }
    return Promise.resolve({ status: 'done' as const, files: out })
  })
}

const run = (dl: jest.Mock, extra: Partial<{ signal: AbortSignal }> = {}) =>
  restoreBridgeSteamApiOriginals({
    rust: { requestRustInvoke: dl } as never,
    config: CONFIG,
    appId: '123',
    bottleDir: bottle,
    installRoot: root,
    installdir: INSTALLDIR,
    ...extra
  })

describe('restoreBridgeSteamApiOriginals', () => {
  it('writes .gamelib-orig from sha1-verified bytes, leaves the shim, removes staging', async () => {
    const shim = put('bin/steam_api64.dll', SHIM)
    const dl = fakeDownload({ 'bin/steam_api64.dll': ORIG })
    const r = await run(dl)
    expect(r.status).toBe('ok')
    expect(r.outcomes).toEqual([{ path: shim, outcome: 'restored' }])
    expect(readFileSync(shim + '.gamelib-orig')).toEqual(ORIG)
    expect(readFileSync(shim)).toEqual(SHIM)
    expect(existsSync(join(bottle, '.gamelib-restore', '123'))).toBe(false)
  })

  it('reports already-backed-up and never downloads', async () => {
    const shim = put('bin/steam_api64.dll', SHIM)
    writeFileSync(shim + '.gamelib-orig', ORIG)
    const dl = fakeDownload({})
    const r = await run(dl)
    expect(r.outcomes).toEqual([{ path: shim, outcome: 'already-backed-up' }])
    expect(dl).not.toHaveBeenCalled()
  })

  it('reports original-in-place for a non-shim dll and writes nothing', async () => {
    const dll = put('bin/steam_api64.dll', ORIG)
    const dl = fakeDownload({})
    const r = await run(dl)
    expect(r.outcomes).toEqual([{ path: dll, outcome: 'original-in-place' }])
    expect(existsSync(dll + '.gamelib-orig')).toBe(false)
    expect(dl).not.toHaveBeenCalled()
  })

  it('reports not-in-depot when the depot lacks the path', async () => {
    const shim = put('bin/steam_api64.dll', SHIM)
    const r = await run(fakeDownload({}))
    expect(r.outcomes).toEqual([{ path: shim, outcome: 'not-in-depot' }])
    expect(r.status).toBe('ok')
    expect(existsSync(shim + '.gamelib-orig')).toBe(false)
  })

  it('refuses downloaded bytes that carry shim markers', async () => {
    const shim = put('bin/steam_api64.dll', SHIM)
    const r = await run(fakeDownload({ 'bin/steam_api64.dll': SHIM }))
    expect(at(r.outcomes, 0).outcome).toBe('refused')
    expect(r.status).toBe('partial')
    expect(existsSync(shim + '.gamelib-orig')).toBe(false)
  })

  it('refuses bytes whose sha1 differs from the manifest', async () => {
    const shim = put('bin/steam_api64.dll', SHIM)
    const r = await run(
      fakeDownload({ 'bin/steam_api64.dll': ORIG }, { sha1Override: 'ab' })
    )
    expect(at(r.outcomes, 0).outcome).toBe('refused')
    expect(existsSync(shim + '.gamelib-orig')).toBe(false)
  })

  it('reports backup-refused for a symlinked backup path and leaves its target', async () => {
    const shim = put('bin/steam_api64.dll', SHIM)
    const victim = join(bottle, 'victim.bin')
    writeFileSync(victim, 'keep')
    symlinkSync(victim, shim + '.gamelib-orig')
    const dl = fakeDownload({ 'bin/steam_api64.dll': ORIG })
    const r = await run(dl)
    expect(at(r.outcomes, 0).outcome).toBe('backup-refused')
    expect(readFileSync(victim, 'utf8')).toBe('keep')
    expect(dl).not.toHaveBeenCalled()
  })

  // WR-07: a game in the bottle can create symlinks (T-95-27).
  it('refuses a dll whose folder is a link out of the bottle and writes nothing outside', async () => {
    const outside = mkdtempSync(join(tmpdir(), 'lif-outside-'))
    try {
      writeFileSync(join(outside, 'steam_api64.dll'), SHIM)
      symlinkSync(outside, join(root, 'linked'))
      const dll = join(root, 'linked', 'steam_api64.dll')
      const r = await restoreBridgeSteamApiOriginals(
        {
          rust: {
            requestRustInvoke: fakeDownload({ 'linked/steam_api64.dll': ORIG })
          } as never,
          config: CONFIG,
          appId: '123',
          bottleDir: bottle,
          installRoot: root,
          installdir: INSTALLDIR
        },
        {
          findDlls: () =>
            Promise.resolve([
              { name: 'steam_api64.dll', path: dll, isGameLibShim: true }
            ])
        }
      )
      expect(at(r.outcomes, 0).outcome).toBe('backup-refused')
      expect(existsSync(join(outside, 'steam_api64.dll.gamelib-orig'))).toBe(
        false
      )
      expect(readFileSync(join(outside, 'steam_api64.dll'))).toEqual(SHIM)
    } finally {
      rmSync(outside, { recursive: true, force: true })
    }
  })

  it('writes the backup through a temp and leaves none behind, replacing a planted temp link', async () => {
    const shim = put('bin/steam_api64.dll', SHIM)
    const victim = join(bottle, 'victim.bin')
    writeFileSync(victim, 'keep')
    symlinkSync(victim, shim + '.gamelib-orig.gamelib-tmp')
    const r = await run(fakeDownload({ 'bin/steam_api64.dll': ORIG }))
    expect(r.outcomes).toEqual([{ path: shim, outcome: 'restored' }])
    expect(readFileSync(shim + '.gamelib-orig')).toEqual(ORIG)
    expect(readFileSync(victim, 'utf8')).toBe('keep')
    expect(existsSync(shim + '.gamelib-orig.gamelib-tmp')).toBe(false)
  })

  it('reports download-failed with the error text and removes staging', async () => {
    put('bin/steam_api64.dll', SHIM)
    const r = await run(fakeDownload({}, { status: 'error' }))
    expect(r.status).toBe('error')
    expect(r.outcomes[0]).toMatchObject({
      outcome: 'download-failed',
      detail: 'boom'
    })
    expect(existsSync(join(bottle, '.gamelib-restore', '123'))).toBe(false)
  })

  it('makes exactly one download call selecting both x86 and x64 shims', async () => {
    const a = put('bin/steam_api.dll', SHIM)
    const b = put('bin/steam_api64.dll', SHIM)
    const dl = fakeDownload({
      'bin/steam_api.dll': Buffer.from('x86-orig'),
      'bin/steam_api64.dll': ORIG
    })
    const r = await run(dl)
    expect(dl).toHaveBeenCalledTimes(1)
    expect(r.outcomes.map((o) => o.outcome)).toEqual(['restored', 'restored'])
    expect(existsSync(a + '.gamelib-orig')).toBe(true)
    expect(existsSync(b + '.gamelib-orig')).toBe(true)
  })

  it('returns error with no outcomes for a non-numeric appId or an escaping root', async () => {
    const dl = fakeDownload({})
    const bad = await restoreBridgeSteamApiOriginals({
      rust: { requestRustInvoke: dl } as never,
      config: CONFIG,
      appId: '1/..',
      bottleDir: bottle,
      installRoot: root,
      installdir: 'G'
    })
    expect(bad).toEqual({ status: 'error', outcomes: [] })
    const out = await restoreBridgeSteamApiOriginals({
      rust: { requestRustInvoke: dl } as never,
      config: CONFIG,
      appId: '1',
      bottleDir: bottle,
      installRoot: tmpdir(),
      installdir: 'G'
    })
    expect(out).toEqual({ status: 'error', outcomes: [] })
    expect(dl).not.toHaveBeenCalled()
  })

  it('sends steaminstall_select_files with the staging target and the normalised selection', async () => {
    put('bin/steam_api64.dll', SHIM)
    const dl = fakeDownload({ 'bin/steam_api64.dll': ORIG })
    await run(dl)
    expect(dl.mock.calls).toEqual([
      [
        RUST_STEAMINSTALL_SELECT_FILES,
        [
          {
            appId: '123',
            opts: {
              os: 'windows',
              targetSteamappsDir: join(
                bottle,
                '.gamelib-restore',
                '123',
                'steamapps'
              ),
              installdir: INSTALLDIR,
              defaultSteamPath: '/steam'
            },
            selectPaths: ['bin/steam_api64.dll']
          }
        ]
      ]
    ])
  })

  it('a malformed or rejected reply is download-failed, never a restore', async () => {
    const shim = put('bin/steam_api64.dll', SHIM)
    const malformed = jest.fn(() =>
      Promise.resolve({ status: 'done', files: [{ filename: 7 }] })
    )
    const r = await run(malformed)
    expect(r.status).toBe('error')
    expect(at(r.outcomes, 0).outcome).toBe('download-failed')
    const rejected = jest.fn(() =>
      Promise.reject(new Error('steaminstall:not-ready'))
    )
    expect((await run(rejected)).status).toBe('error')
    expect(existsSync(shim + '.gamelib-orig')).toBe(false)
  })

  it('an aborted signal sends no select-files job and reports cancelled', async () => {
    put('bin/steam_api64.dll', SHIM)
    const dl = fakeDownload({ 'bin/steam_api64.dll': ORIG })
    const ctl = new AbortController()
    ctl.abort()
    const r = await run(dl, { signal: ctl.signal })
    expect(r.outcomes[0]).toMatchObject({
      outcome: 'download-failed',
      detail: 'cancelled'
    })
    expect(dl).not.toHaveBeenCalled()
  })

  it('an abort during the job sends steaminstall_cancel for the app', async () => {
    put('bin/steam_api64.dll', SHIM)
    const ctl = new AbortController()
    let finish: (v: unknown) => void = () => undefined
    const dl = jest.fn((channel: string): Promise<unknown> => {
      if (channel === RUST_STEAMINSTALL_CANCEL) return Promise.resolve(true)
      return new Promise((res) => {
        finish = res
      })
    })
    const p = run(dl, { signal: ctl.signal })
    await yieldUntil(() => dl.mock.calls.length > 0)
    ctl.abort()
    expect(dl).toHaveBeenCalledWith(RUST_STEAMINSTALL_CANCEL, [
      { appId: '123' }
    ])
    finish({ status: 'cancelled', files: [] })
    expect((await p).status).toBe('error')
  })
})
