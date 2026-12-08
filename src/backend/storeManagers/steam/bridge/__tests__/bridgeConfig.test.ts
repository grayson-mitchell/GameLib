/**
 * Unit tests for the backend->shim port handoff (Phase 51 Plan 01,
 * D-51-01/T-51-02).
 *
 * Real-tmpdir black-box fs testing (shimGenerate.test.ts precedent) --
 * `writeBridgeConfig` performs REAL `writeFileSync`/`renameSync` calls
 * against a genuine temp directory tree, then this test reads the result
 * back off the real filesystem rather than mocking `node:fs`.
 *
 * `getBottleDir`/`sanitizeBottleName` are mocked at the module boundary
 * (avoids pulling in bottle.ts's transitive `electron`/`electron-store`
 * dependency graph) -- `sanitizeBottleName` is re-implemented verbatim
 * (the exact T-17-01 guard from bottle.ts:170), mirroring
 * shimGenerate.test.ts's own mock shape exactly.
 */
import {
  existsSync,
  lstatSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  statSync,
  symlinkSync,
  writeFileSync
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

import { writeBridgeConfig, BRIDGE_CONFIG_FILENAME } from '../bridgeConfig'
import { getBottleDir } from 'backend/enginewine/twin'
import { createContainedHomeAppPaths } from 'backend/testUtils/testAppPaths'

const { userHome } = createContainedHomeAppPaths()
const appPaths = { userHome }
import { logError, logWarning } from 'backend/logger'

jest.mock('backend/logger', () => ({
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logError: jest.fn(),
  LogPrefix: { Steam: 'Steam' }
}))

jest.mock('backend/enginewine/twin', () => ({
  ...jest.requireActual<typeof import('backend/enginewine/twin')>(
    'backend/enginewine/twin'
  ),
  // Verbatim re-implementation of bottle.ts:170's T-17-01 guard -- kept
  // here (not imported) so this suite never loads bottle.ts's transitive
  // electron/electron-store dependency graph.
  sanitizeBottleName: (name: string | null): string | null => {
    if (typeof name !== 'string') return null
    const trimmed = name.trim()
    if (!trimmed) return null
    if (
      trimmed.includes('/') ||
      trimmed.includes('\\') ||
      trimmed.includes('..') ||
      trimmed.includes('\0')
    ) {
      return null
    }
    return trimmed
  },
  getBottleDir: jest.fn()
}))
jest.mock('../../bottle', () => ({}))

const mockedGetBottleDir = getBottleDir as jest.Mock

const APP_ID = '206060'
const PORT = 55123
const SECRET = 'ab'.repeat(32)

describe('bridgeConfig.ts -- writeBridgeConfig', () => {
  let root: string
  let bottleDir: string
  let gameDir: string
  let gameExePath: string

  beforeEach(() => {
    root = mkdtempSync(join(tmpdir(), 'gamelib-bridgeconfig-test-'))
    bottleDir = join(root, 'bottle')
    gameDir = join(bottleDir, 'drive_c', 'Program Files', 'Avernum 6')
    gameExePath = join(gameDir, 'Avernum 6.exe')
    mkdirSync(gameDir, { recursive: true })
    mockedGetBottleDir.mockReset().mockReturnValue(bottleDir)
  })

  afterEach(() => {
    rmSync(root, { recursive: true, force: true })
  })

  test('writes port=<n>/appid=<id> beside the exe and returns { status: "written" }', () => {
    const result = writeBridgeConfig({
      paths: appPaths,
      exePath: gameExePath,
      bottleName: 'GameLibSteamBridge-206060',
      appId: APP_ID,
      port: PORT,
      secret: SECRET
    })

    const expectedPath = join(gameDir, BRIDGE_CONFIG_FILENAME)
    expect(result).toEqual({ status: 'written', path: expectedPath })
    expect(existsSync(expectedPath)).toBe(true)
    expect(readFileSync(expectedPath, 'utf-8')).toBe(
      `port=${PORT}\nappid=${APP_ID}\nsecret=${SECRET}\n`
    )
    // No stray .tmp file left behind on success.
    expect(existsSync(`${expectedPath}.tmp`)).toBe(false)
  })

  test('appends one iface.<Family>=<Version> line per supplied interfaceVersions entry', () => {
    const result = writeBridgeConfig({
      paths: appPaths,
      exePath: gameExePath,
      bottleName: 'GameLibSteamBridge-206060',
      appId: APP_ID,
      port: PORT,
      secret: SECRET,
      interfaceVersions: { SteamUser: '023', SteamFriends: '018' }
    })

    expect(result.status).toBe('written')
    const content = readFileSync(join(gameDir, BRIDGE_CONFIG_FILENAME), 'utf-8')
    expect(content).toBe(
      `port=${PORT}\nappid=${APP_ID}\nsecret=${SECRET}\niface.SteamUser=023\niface.SteamFriends=018\n`
    )
  })

  test('a path escaping the bottle is rejected, no file written', () => {
    const outsidePath = join(root, 'outside', 'Rogue.exe')
    mkdirSync(join(root, 'outside'), { recursive: true })

    const result = writeBridgeConfig({
      paths: appPaths,
      exePath: outsidePath,
      bottleName: 'GameLibSteamBridge-206060',
      appId: APP_ID,
      port: PORT,
      secret: SECRET
    })

    expect(result.status).toBe('error')
    expect(existsSync(join(root, 'outside', BRIDGE_CONFIG_FILENAME))).toBe(
      false
    )
  })

  test('a non-numeric appId is rejected before any path/write operation', () => {
    const result = writeBridgeConfig({
      paths: appPaths,
      exePath: gameExePath,
      bottleName: 'GameLibSteamBridge-206060',
      appId: 'not-numeric',
      port: PORT,
      secret: SECRET
    })

    expect(result).toEqual({
      status: 'error',
      error: 'Invalid appId: "not-numeric"'
    })
    expect(mockedGetBottleDir).not.toHaveBeenCalled()
    expect(existsSync(join(gameDir, BRIDGE_CONFIG_FILENAME))).toBe(false)
  })

  test('port 54 (below the ephemeral/registered floor) is rejected', () => {
    const result = writeBridgeConfig({
      paths: appPaths,
      exePath: gameExePath,
      bottleName: 'GameLibSteamBridge-206060',
      appId: APP_ID,
      port: 54,
      secret: SECRET
    })

    expect(result).toEqual({ status: 'error', error: 'Invalid port: 54' })
    expect(existsSync(join(gameDir, BRIDGE_CONFIG_FILENAME))).toBe(false)
  })

  test('port 70000 (above the valid uint16 range) is rejected', () => {
    const result = writeBridgeConfig({
      paths: appPaths,
      exePath: gameExePath,
      bottleName: 'GameLibSteamBridge-206060',
      appId: APP_ID,
      port: 70000,
      secret: SECRET
    })

    expect(result.status).toBe('error')
    expect(existsSync(join(gameDir, BRIDGE_CONFIG_FILENAME))).toBe(false)
  })

  test('an unsafe bottle name is rejected, no file written', () => {
    const result = writeBridgeConfig({
      paths: appPaths,
      exePath: gameExePath,
      bottleName: '../escape',
      appId: APP_ID,
      port: PORT,
      secret: SECRET
    })

    expect(result.status).toBe('error')
    expect(existsSync(join(gameDir, BRIDGE_CONFIG_FILENAME))).toBe(false)
  })

  describe('quick 261023-ue0: cfg beside every placed shim', () => {
    const BOTTLE = 'GameLibSteamBridge-206060'

    test('Unity layout: cfg in the exe dir AND the shim subdir, identical content', () => {
      const pluginsDir = join(
        gameDir,
        "Vampire's Fall Origins_Data",
        'Plugins',
        'x86_64'
      )
      mkdirSync(pluginsDir, { recursive: true })
      const exe = join(gameDir, "Vampire's Fall Origins.exe")

      const result = writeBridgeConfig({
        paths: appPaths,
        exePath: exe,
        bottleName: BOTTLE,
        appId: APP_ID,
        port: PORT,
        secret: SECRET,
        shimPaths: [join(pluginsDir, 'steam_api64.dll')]
      })

      const exeCfg = join(gameDir, BRIDGE_CONFIG_FILENAME)
      const shimCfg = join(pluginsDir, BRIDGE_CONFIG_FILENAME)
      expect(result).toEqual({
        status: 'written',
        path: exeCfg,
        extraPaths: [shimCfg]
      })
      const expected = `port=${PORT}\nappid=${APP_ID}\nsecret=${SECRET}\n`
      expect(readFileSync(exeCfg, 'utf-8')).toBe(expected)
      expect(readFileSync(shimCfg, 'utf-8')).toBe(expected)
      expect(existsSync(`${exeCfg}.tmp`)).toBe(false)
      expect(existsSync(`${shimCfg}.tmp`)).toBe(false)
    })

    test('a shim beside the exe writes exactly one cfg and no extraPaths key', () => {
      const result = writeBridgeConfig({
        paths: appPaths,
        exePath: gameExePath,
        bottleName: BOTTLE,
        appId: APP_ID,
        port: PORT,
        secret: SECRET,
        shimPaths: [join(gameDir, 'steam_api.dll')]
      })

      expect(result).toEqual({
        status: 'written',
        path: join(gameDir, BRIDGE_CONFIG_FILENAME)
      })
      expect('extraPaths' in result).toBe(false)
    })

    test('two shims in the same subdir dedupe to one extra write', () => {
      const sub = join(gameDir, 'Plugins')
      mkdirSync(sub, { recursive: true })

      const result = writeBridgeConfig({
        paths: appPaths,
        exePath: gameExePath,
        bottleName: BOTTLE,
        appId: APP_ID,
        port: PORT,
        secret: SECRET,
        shimPaths: [join(sub, 'steam_api.dll'), join(sub, 'steam_api64.dll')]
      })

      expect(result).toEqual({
        status: 'written',
        path: join(gameDir, BRIDGE_CONFIG_FILENAME),
        extraPaths: [join(sub, BRIDGE_CONFIG_FILENAME)]
      })
    })

    test('a shimPath outside the bottle rejects the call with nothing written', () => {
      mkdirSync(join(root, 'outside'), { recursive: true })

      const result = writeBridgeConfig({
        paths: appPaths,
        exePath: gameExePath,
        bottleName: BOTTLE,
        appId: APP_ID,
        port: PORT,
        secret: SECRET,
        shimPaths: [join(root, 'outside', 'steam_api64.dll')]
      })

      expect(result.status).toBe('error')
      expect(existsSync(join(gameDir, BRIDGE_CONFIG_FILENAME))).toBe(false)
      expect(existsSync(join(root, 'outside', BRIDGE_CONFIG_FILENAME))).toBe(
        false
      )
    })

    test('a write failure on an extra copy returns an error, never throws, leaves no .tmp', () => {
      // Directory does not exist, so writeFileSync throws.
      const missing = join(gameDir, 'does-not-exist')

      const result = writeBridgeConfig({
        paths: appPaths,
        exePath: gameExePath,
        bottleName: BOTTLE,
        appId: APP_ID,
        port: PORT,
        secret: SECRET,
        shimPaths: [join(missing, 'steam_api64.dll')]
      })

      expect(result.status).toBe('error')
      expect(existsSync(missing)).toBe(false)
    })
  })

  // WR-07: a game in the bottle can create symlinks (T-95-27). The cfg carries the launch secret.
  describe('WR-07 never follows a link', () => {
    const BOTTLE = 'GameLibSteamBridge-206060'
    const posix = process.platform !== 'win32'
    const write = (exePath: string, shimPaths?: string[]) =>
      writeBridgeConfig({
        paths: appPaths,
        exePath,
        bottleName: BOTTLE,
        appId: APP_ID,
        port: PORT,
        secret: SECRET,
        shimPaths
      })

    test('a planted .tmp link is replaced, its target is never written', () => {
      if (!posix) return
      const victim = join(root, 'victim.txt')
      writeFileSync(victim, 'keep')
      symlinkSync(victim, join(gameDir, `${BRIDGE_CONFIG_FILENAME}.tmp`))
      const result = write(gameExePath)
      expect(result.status).toBe('written')
      expect(readFileSync(victim, 'utf-8')).toBe('keep')
      const cfg = join(gameDir, BRIDGE_CONFIG_FILENAME)
      expect(lstatSync(cfg).isSymbolicLink()).toBe(false)
      expect(readFileSync(cfg, 'utf-8')).toContain(`secret=${SECRET}`)
      expect(statSync(cfg).mode & 0o777).toBe(0o600)
      expect(existsSync(`${cfg}.tmp`)).toBe(false)
    })

    test('a directory link that leaves the bottle is refused, nothing is written outside', () => {
      if (!posix) return
      const outside = join(root, 'outside')
      mkdirSync(outside, { recursive: true })
      symlinkSync(outside, join(gameDir, 'bin'))
      const result = write(join(gameDir, 'bin', 'Game.exe'))
      expect(result.status).toBe('error')
      expect(existsSync(join(outside, BRIDGE_CONFIG_FILENAME))).toBe(false)
      expect(existsSync(join(outside, `${BRIDGE_CONFIG_FILENAME}.tmp`))).toBe(
        false
      )
    })

    test('a shim directory that is a link out of the bottle is refused', () => {
      if (!posix) return
      const outside = join(root, 'outside')
      mkdirSync(outside, { recursive: true })
      symlinkSync(outside, join(gameDir, 'plugins'))
      const result = write(gameExePath, [
        join(gameDir, 'plugins', 'steam_api64.dll')
      ])
      expect(result.status).toBe('error')
      expect(readdirSync(outside)).toEqual([])
    })

    test('a link at the cfg path itself is replaced, never written through', () => {
      if (!posix) return
      const victim = join(root, 'victim.txt')
      writeFileSync(victim, 'keep')
      const cfg = join(gameDir, BRIDGE_CONFIG_FILENAME)
      symlinkSync(victim, cfg)
      expect(write(gameExePath).status).toBe('written')
      expect(readFileSync(victim, 'utf-8')).toBe('keep')
      expect(lstatSync(cfg).isSymbolicLink()).toBe(false)
    })
  })

  test('no partial .tmp file survives a rejected call', () => {
    writeBridgeConfig({
      paths: appPaths,
      exePath: gameExePath,
      bottleName: 'GameLibSteamBridge-206060',
      appId: 'not-numeric',
      port: PORT,
      secret: SECRET
    })

    expect(existsSync(join(gameDir, `${BRIDGE_CONFIG_FILENAME}.tmp`))).toBe(
      false
    )
  })

  // Spike 034: tier-2 shimFeatures ride in the same cfg as `fix.` lines.
  it('appends fix lines after the port/appid/iface lines, dropping malformed ones', () => {
    const result = writeBridgeConfig({
      paths: appPaths,
      exePath: gameExePath,
      bottleName: 'GameLibSteamBridge-206060',
      appId: APP_ID,
      port: PORT,
      secret: SECRET,
      fixLines: [
        'fix.wgl.hideExtensions=WGL_ARB_create_context*',
        'port=1',
        'fix.x=1\nport=2'
      ]
    })
    expect(result.status).toBe('written')
    expect(readFileSync(join(gameDir, BRIDGE_CONFIG_FILENAME), 'utf-8')).toBe(
      `port=${PORT}\nappid=${APP_ID}\nsecret=${SECRET}\nfix.wgl.hideExtensions=WGL_ARB_create_context*\n`
    )
  })

  // WR-03: the launch secret rides in the cfg, mode 0600, in every copy.
  describe('WR-03 secret= line and 0600 mode', () => {
    const BOTTLE = 'GameLibSteamBridge-206060'
    const posix = process.platform !== 'win32'

    test('secret= follows appid= in every copy (exe dir + shim dir), each 0600', () => {
      const unityDir = join(gameDir, 'Game_Data', 'Plugins', 'x86_64')
      mkdirSync(unityDir, { recursive: true })
      const result = writeBridgeConfig({
        paths: appPaths,
        exePath: gameExePath,
        bottleName: BOTTLE,
        appId: APP_ID,
        port: PORT,
        secret: SECRET,
        shimPaths: [join(unityDir, 'steam_api64.dll')]
      })
      expect(result.status).toBe('written')
      const paths = [
        join(gameDir, BRIDGE_CONFIG_FILENAME),
        join(unityDir, BRIDGE_CONFIG_FILENAME)
      ]
      for (const p of paths) {
        const lines = readFileSync(p, 'utf-8').split('\n')
        expect(lines[1]).toBe(`appid=${APP_ID}`)
        expect(lines[2]).toBe(`secret=${SECRET}`)
        if (posix) expect(statSync(p).mode & 0o777).toBe(0o600)
      }
    })

    test('a pre-existing 0644 .tmp does not leak its mode into the result', () => {
      if (!posix) return
      const target = join(gameDir, BRIDGE_CONFIG_FILENAME)
      writeFileSync(`${target}.tmp`, 'stale', { mode: 0o644 })
      const result = writeBridgeConfig({
        paths: appPaths,
        exePath: gameExePath,
        bottleName: BOTTLE,
        appId: APP_ID,
        port: PORT,
        secret: SECRET
      })
      expect(result.status).toBe('written')
      expect(statSync(target).mode & 0o777).toBe(0o600)
    })

    test.each([
      ['missing', undefined],
      ['short', 'ab'.repeat(31)],
      ['uppercase', 'AB'.repeat(32)],
      ['non-hex', 'zz'.repeat(32)]
    ])(
      'a %s secret is rejected, nothing written, value never logged',
      (_n, bad) => {
        const result = writeBridgeConfig({
          paths: appPaths,
          exePath: gameExePath,
          bottleName: BOTTLE,
          appId: APP_ID,
          port: PORT,
          secret: bad as unknown as string
        })
        expect(result.status).toBe('error')
        expect(existsSync(join(gameDir, BRIDGE_CONFIG_FILENAME))).toBe(false)
        expect(existsSync(join(gameDir, `${BRIDGE_CONFIG_FILENAME}.tmp`))).toBe(
          false
        )
        const logged = JSON.stringify([
          ...(logWarning as jest.Mock).mock.calls,
          ...(logError as jest.Mock).mock.calls
        ])
        if (typeof bad === 'string') expect(logged).not.toContain(bad)
      }
    )

    test('a valid secret is never passed to the logger', () => {
      writeBridgeConfig({
        paths: appPaths,
        exePath: gameExePath,
        bottleName: BOTTLE,
        appId: APP_ID,
        port: PORT,
        secret: SECRET
      })
      const logged = JSON.stringify([
        ...(logWarning as jest.Mock).mock.calls,
        ...(logError as jest.Mock).mock.calls
      ])
      expect(logged).not.toContain(SECRET)
    })
  })
})
