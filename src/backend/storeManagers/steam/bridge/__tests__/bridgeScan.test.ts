import { defined } from '../../__tests__/fixtures/indexed'
import {
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import {
  findRuntimeLoadedSteamApiDlls,
  findUnrealLayout,
  isContainedWithin,
  resolveWalkRoot
} from '../bridgeScan'

let root: string

beforeEach(() => {
  root = mkdtempSync(join(tmpdir(), 'bridgescan-'))
})
afterEach(() => {
  rmSync(root, { recursive: true, force: true })
})

const put = (rel: string, data: Buffer | string = 'x') => {
  const full = join(root, rel)
  mkdirSync(join(full, '..'), { recursive: true })
  writeFileSync(full, data)
  return full
}

const deps = {
  isShimBytes: (b: Buffer) =>
    b.toString('latin1').includes('GameLibSteamBridgeShim')
}

describe('D-53-12 import boundary', () => {
  it('imports only node: and relative modules', () => {
    const src = readFileSync(join(__dirname, '..', 'bridgeScan.ts'), 'utf8')
    expect(src).not.toMatch(/from 'backend\//)
    const specs = [...src.matchAll(/from '([^']+)'/g)].map((m) =>
      defined(m[1], 'import specifier')
    )
    expect(specs.length).toBeGreaterThan(0)
    for (const spec of specs) {
      expect(spec.startsWith('node:') || spec.startsWith('./')).toBe(true)
    }
  })
})

describe('lifted walks (smoke)', () => {
  it('isContainedWithin accepts children whose names start with two dots', () => {
    expect(isContainedWithin(root, join(root, '..foo'))).toBe(true)
    expect(isContainedWithin(root, join(root, '..foo', 'bar'))).toBe(true)
    expect(isContainedWithin(root, join(root, 'a'))).toBe(true)
    expect(isContainedWithin(root, root)).toBe(false)
    expect(isContainedWithin(root, join(root, '..'))).toBe(false)
    expect(isContainedWithin(root, join(root, '..', 'x'))).toBe(false)
    expect(isContainedWithin(root, `${root}x`)).toBe(false)
  })

  it('isContainedWithin and resolveWalkRoot', () => {
    expect(isContainedWithin(root, join(root, 'a'))).toBe(true)
    expect(isContainedWithin(root, root)).toBe(false)
    expect(isContainedWithin(root, join(root, '..', 'x'))).toBe(false)
    expect(resolveWalkRoot(root, join(root, 'g', 'a.exe'), undefined)).toBe(
      join(root, 'g')
    )
    expect(resolveWalkRoot(root, join(root, 'g', 'a.exe'), '/elsewhere')).toBe(
      join(root, 'g')
    )
    expect(
      resolveWalkRoot(root, join(root, 'g', 'a.exe'), join(root, 'i'))
    ).toBe(join(root, 'i'))
  })

  it('findRuntimeLoadedSteamApiDlls finds originals and shims, not backups', async () => {
    const orig = put('bin/steam_api64.dll', 'original')
    const shim = put('bin2/steam_api.dll', 'GameLibSteamBridgeShim')
    put('bin/steam_api64.dll.gamelib-orig', 'backup')
    const found = await findRuntimeLoadedSteamApiDlls(root, [], deps)
    expect(found.map((d) => [d.name, d.path, d.isGameLibShim]).sort()).toEqual(
      [
        ['steam_api.dll', shim, true],
        ['steam_api64.dll', orig, false]
      ].sort()
    )
  })

  it('findUnrealLayout reports the Steamworks dir and Shipping exes', async () => {
    put('Game.exe')
    put('Engine/Binaries/ThirdParty/Steamworks/Steamv1/Win64/steam_api64.dll')
    const ship = put('Game/Binaries/Win64/Game-Win64-Shipping.exe')
    const layout = await findUnrealLayout(root, root)
    expect(layout?.steamworksDir).toBe(
      join(root, 'Engine', 'Binaries', 'ThirdParty', 'Steamworks')
    )
    expect(layout?.shippingExes).toEqual([ship])
    expect(await findUnrealLayout(root, join(root, 'Game'))).toBeNull()
  })
})
