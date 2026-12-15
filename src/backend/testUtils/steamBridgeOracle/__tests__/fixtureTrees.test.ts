/**
 * Pins the Phase 95 bridge fixture-tree builders (95-02): the bottle tree matches what
 * `bridge_facts.rs` reads, the synthetic PEs parse as what they claim to be, the fake built shims read
 * as GameLib shims, and the tree manifest hashes only the files the placement rules decide the bytes
 * of and tells two trees one shim byte apart.
 */
import {
  existsSync,
  mkdirSync,
  readFileSync,
  symlinkSync,
  writeFileSync
} from 'fs'
import { join } from 'path'
import { createFakeHomeProfile } from 'backend/testUtils/fakeHomeProfile'
import {
  bottlesManifest,
  seedBridgeBottle,
  treeManifest,
  writeBuiltShims,
  writeGamePe
} from '../fixtureTrees'

// The marker check the deleted TS `shimOriginals.ts` made (97.3-14): GameLib's bridge shim bytes carry either marker.
function isGameLibShimBytes(buf: Buffer): boolean {
  const text = buf.toString('latin1')
  return text.includes('GameLibSteamBridgeShim') || text.includes('127.0.0.1')
}

describe('steam bridge oracle fixture trees', () => {
  let fake: ReturnType<typeof createFakeHomeProfile>
  beforeEach(() => {
    fake = createFakeHomeProfile({ prefix: 'gamelib-steambridge-trees-' })
  })
  afterEach(() => fake.dispose())

  describe('seedBridgeBottle', () => {
    it('creates the per-game bottle, its manifest and the game folder where bridge_facts.rs looks', () => {
      const { bottleDir, gameDir } = seedBridgeBottle(fake.root, '440', {
        installdir: 'Team Fortress 2',
        files: { 'bin/game.exe': 'MZ', 'readme.txt': 'hi' }
      })
      const bottle = join(
        fake.root,
        'Library',
        'Application Support',
        'CrossOver',
        'Bottles',
        'GameLibSteamBridge-440'
      )
      expect(bottleDir).toBe(bottle)
      expect(existsSync(join(bottle, 'cxbottle.conf'))).toBe(true)
      const steamapps = join(
        bottle,
        'drive_c',
        'Program Files (x86)',
        'Steam',
        'steamapps'
      )
      const acf = readFileSync(join(steamapps, 'appmanifest_440.acf'), 'utf8')
      expect(acf).toContain('"installdir"\t\t"Team Fortress 2"')
      expect(acf).toContain('"appid"\t\t"440"')
      expect(gameDir).toBe(join(steamapps, 'common', 'Team Fortress 2'))
      expect(readFileSync(join(gameDir, 'bin', 'game.exe'), 'utf8')).toBe('MZ')
      expect(readFileSync(join(gameDir, 'readme.txt'), 'utf8')).toBe('hi')
    })

    it('refuses a non-numeric app id, an installdir that is not one plain name and a file that escapes the game folder', () => {
      expect(() =>
        seedBridgeBottle(fake.root, '../440', { installdir: 'G' })
      ).toThrow(/not a numeric app id/)
      expect(() =>
        seedBridgeBottle(fake.root, '440', { installdir: '../G' })
      ).toThrow(/not a plain name/)
      expect(() =>
        seedBridgeBottle(fake.root, '440', { installdir: 'a/b' })
      ).toThrow(/not a plain name/)
      expect(() =>
        seedBridgeBottle(fake.root, '440', {
          installdir: 'G',
          files: { '../escape.txt': 'x' }
        })
      ).toThrow(/not a path inside/)
    })
  })

  describe('writeGamePe', () => {
    it('writes a synthetic x64 and x86 import PE naming the imported DLLs', () => {
      const x64 = writeGamePe(join(fake.root, 'g', 'a64.exe'), {
        kind: 'import',
        plus: true,
        dlls: ['steam_api64.dll', 'KERNEL32.dll']
      })
      const x86 = writeGamePe(join(fake.root, 'g', 'a86.exe'), {
        kind: 'import',
        plus: false,
        dlls: ['steam_api.dll']
      })
      expect(readFileSync(join(fake.root, 'g', 'a64.exe')).equals(x64)).toBe(
        true
      )
      expect(x64.subarray(0, 2).toString('latin1')).toBe('MZ')
      expect(x64.toString('latin1')).toContain('steam_api64.dll')
      expect(x86.toString('latin1')).toContain('steam_api.dll')
      // Machine type: x64 is 0x8664, x86 is 0x14c, at PE offset 0x80 + 4.
      expect(x64.readUInt16LE(0x84)).toBe(0x8664)
      expect(x86.readUInt16LE(0x84)).toBe(0x14c)
    })

    it('writes a managed PE with a CLR header', () => {
      const bytes = writeGamePe(join(fake.root, 'g', 'Game.exe'), {
        kind: 'managed',
        moduleRefs: ['steam_api64'],
        implMaps: [{ name: 'SteamAPI_Init', module: 1 }]
      })
      expect(bytes.subarray(0, 2).toString('latin1')).toBe('MZ')
      expect(bytes.toString('latin1')).toContain('SteamAPI_Init')
    })
  })

  describe('writeBuiltShims', () => {
    it('writes an x86 and an x64 shim that isGameLibShimBytes reads as shims, and that differ', () => {
      const { shimSourcePath, shim64SourcePath } = writeBuiltShims(fake.root)
      const x86 = readFileSync(shimSourcePath)
      const x64 = readFileSync(shim64SourcePath)
      expect(isGameLibShimBytes(x86)).toBe(true)
      expect(isGameLibShimBytes(x64)).toBe(true)
      expect(x86.equals(x64)).toBe(false)
      expect(shimSourcePath.startsWith(fake.root)).toBe(true)
      expect(shim64SourcePath.startsWith(fake.root)).toBe(true)
    })
  })

  describe('treeManifest', () => {
    const build = (shimByte: string) => {
      const { gameDir } = seedBridgeBottle(fake.root, '1', {
        installdir: 'G',
        files: {
          'steam_api64.dll': `MZ${shimByte}`,
          'steam_api64.dll.gamelib-orig': 'ORIG',
          'sub/Z.txt': 'zz',
          'sub/a.txt': 'a',
          'game.exe': 'MZ'
        }
      })
      return gameDir
    }

    it('lists sorted relative paths with sizes and hashes only the shim and original files', () => {
      const manifest = treeManifest(build('A'))
      expect(manifest.map((e) => e.path)).toEqual([
        'game.exe',
        'steam_api64.dll',
        'steam_api64.dll.gamelib-orig',
        'sub/Z.txt',
        'sub/a.txt'
      ])
      expect(manifest.map((e) => e.size)).toEqual([2, 3, 4, 2, 1])
      expect(
        manifest.filter((e) => e.sha1 !== undefined).map((e) => e.path)
      ).toEqual(['steam_api64.dll', 'steam_api64.dll.gamelib-orig'])
      expect(manifest[1]?.sha1).toMatch(/^[0-9a-f]{40}$/)
    })

    it('gives two trees one shim byte apart different manifests, and one non-shim byte apart the same hashes', () => {
      const dir = build('A')
      const before = treeManifest(dir)
      writeFileSync(join(dir, 'steam_api64.dll'), 'MZB')
      const after = treeManifest(dir)
      expect(after).not.toEqual(before)
      expect(after[1]?.sha1).not.toBe(before[1]?.sha1)
      // A byte of a file nothing decides the bytes of changes no hash (the size is the same).
      writeFileSync(join(dir, 'sub', 'a.txt'), 'b')
      expect(treeManifest(dir)).toEqual(after)
    })

    it('lists a symlink as its own entry, never as what it points at', () => {
      const dir = build('A')
      mkdirSync(join(dir, 'real'))
      writeFileSync(join(dir, 'real', 'f.bin'), 'abcdef')
      symlinkSync('real', join(dir, 'dirlink'))
      symlinkSync(join('real', 'f.bin'), join(dir, 'filelink'))
      const manifest = treeManifest(dir)
      expect(manifest.filter((e) => e.link).map((e) => e.path)).toEqual([
        'dirlink',
        'filelink'
      ])
      expect(manifest.filter((e) => e.link).map((e) => e.size)).toEqual([0, 0])
      expect(manifest.find((e) => e.path === 'real/f.bin')?.size).toBe(6)
    })

    it('is the same for the same tree built twice in two profiles', () => {
      const second = createFakeHomeProfile({
        prefix: 'gamelib-steambridge-trees-'
      })
      try {
        const a = treeManifest(build('A'))
        const { gameDir } = seedBridgeBottle(second.root, '1', {
          installdir: 'G',
          files: {
            'steam_api64.dll': 'MZA',
            'steam_api64.dll.gamelib-orig': 'ORIG',
            'sub/Z.txt': 'zz',
            'sub/a.txt': 'a',
            'game.exe': 'MZ'
          }
        })
        expect(treeManifest(gameDir)).toEqual(a)
      } finally {
        second.dispose()
      }
    })
  })
  describe('bottlesManifest', () => {
    const put = (rel: string, content: string): void => {
      const file = join(fake.root, 'Bottles', ...rel.split('/'))
      mkdirSync(join(file, '..'), { recursive: true })
      writeFileSync(file, content)
    }
    const root = (): string => join(fake.root, 'Bottles')

    it('lists files with size and sha1, directories by path and links by target, sorted by path', () => {
      put('B/cxbottle.conf', '[Bottle]\n')
      put('A/drive_c/x.txt', 'xx')
      mkdirSync(join(root(), 'A', 'empty'))

      expect(bottlesManifest(root())).toEqual([
        { path: 'A', kind: 'dir' },
        { path: 'A/drive_c', kind: 'dir' },
        {
          path: 'A/drive_c/x.txt',
          kind: 'file',
          size: 2,
          sha1: 'dd7b7b74ea160e049dd128478e074ce47254bde8'
        },
        { path: 'A/empty', kind: 'dir' },
        { path: 'B', kind: 'dir' },
        {
          path: 'B/cxbottle.conf',
          kind: 'file',
          size: 9,
          sha1: expect.stringMatching(/^[0-9a-f]{40}$/)
        }
      ])
    })

    it('lists a link and its target and never follows it', () => {
      const referent = join(fake.root, 'referent')
      mkdirSync(referent)
      writeFileSync(join(referent, 'precious.txt'), 'keep me')
      mkdirSync(root())
      symlinkSync(referent, join(root(), 'LINKED'))

      const manifest = bottlesManifest(root())

      expect(manifest).toEqual([
        { path: 'LINKED', kind: 'link', target: referent }
      ])
    })

    it('gives two trees differing in one byte of a sibling file two manifests', () => {
      put('target/a.txt', 'same')
      put('sibling/b.txt', 'aaaa')
      const one = bottlesManifest(root())
      writeFileSync(join(root(), 'sibling', 'b.txt'), 'aaab')

      const two = bottlesManifest(root())

      expect(two).not.toEqual(one)
      expect(two.filter((e) => e.path.startsWith('target'))).toEqual(
        one.filter((e) => e.path.startsWith('target'))
      )
    })

    it('has an empty manifest for a root that does not exist', () => {
      expect(bottlesManifest(join(fake.root, 'nowhere'))).toEqual([])
    })
  })
})
