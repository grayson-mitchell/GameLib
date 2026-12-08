/**
 * Pins the declarative game-tree spec the Phase 95 bridge oracles seed (95-05): every entry kind builds
 * what it says, a symlink target may name the fake HOME, and a path that escapes its base is refused.
 */
import { lstatSync, readFileSync, readlinkSync } from 'fs'
import { join } from 'path'
import { createFakeHomeProfile } from 'backend/testUtils/fakeHomeProfile'
import { buildTree } from '../treeSpec'

describe('steam bridge oracle tree spec', () => {
  let fake: ReturnType<typeof createFakeHomeProfile>
  let game: string
  beforeEach(() => {
    fake = createFakeHomeProfile({ prefix: 'gamelib-steambridge-spec-' })
    game = join(fake.root, 'game')
  })
  afterEach(() => fake.dispose())

  it('builds text, base64, templated and empty-folder entries', () => {
    buildTree(fake.root, game, [
      { path: 'a/b.txt', text: 'hello' },
      { path: 'raw.bin', base64: Buffer.from([1, 2, 3]).toString('base64') },
      { template: 'bulk/f{i}.dll', count: 3, text: 'x' },
      { path: 'empty', dir: true },
      { base: 'home', path: 'outside/o.txt', text: 'o' }
    ])
    expect(readFileSync(join(game, 'a', 'b.txt'), 'utf8')).toBe('hello')
    expect([...readFileSync(join(game, 'raw.bin'))]).toEqual([1, 2, 3])
    expect(readFileSync(join(game, 'bulk', 'f0002.dll'), 'utf8')).toBe('x')
    expect(lstatSync(join(game, 'empty')).isDirectory()).toBe(true)
    expect(readFileSync(join(fake.root, 'outside', 'o.txt'), 'utf8')).toBe('o')
  })

  it('builds an import PE and a managed PE with a UTF-16 tail', () => {
    buildTree(fake.root, game, [
      { path: 'i.exe', importPe: { plus: true, dlls: ['steam_api64.dll'] } },
      {
        path: 'm.dll',
        managedPe: {
          moduleRefs: ['steam_api64'],
          implMaps: [{ name: 'SteamAPI_Init', module: 1 }]
        },
        utf16Tail: 'SteamUser023'
      }
    ])
    expect(readFileSync(join(game, 'i.exe')).toString('latin1')).toContain(
      'steam_api64.dll'
    )
    const bytes = readFileSync(join(game, 'm.dll'))
    // The reader that parsed this is Rust's now (`gamelib-scan`); the tree builder is pinned by the bytes it writes:
    // an MZ image whose #Strings heap carries the module reference and the imported name, NUL-terminated.
    expect(bytes.subarray(0, 2).toString('latin1')).toBe('MZ')
    expect(bytes.toString('latin1')).toContain('steam_api64\0')
    expect(bytes.toString('latin1')).toContain('SteamAPI_Init\0')
    expect(bytes.toString('latin1')).toContain(
      Buffer.from('SteamUser023', 'utf16le').toString('latin1')
    )
  })

  it('builds a relative symlink and one that names the fake HOME', () => {
    buildTree(fake.root, game, [
      { path: 'real/f.txt', text: 'f' },
      { path: 'rel', symlink: 'real' },
      { base: 'home', path: 'out/o.txt', text: 'o' },
      { path: 'abs', symlink: '<HOME>/out' }
    ])
    expect(readlinkSync(join(game, 'rel'))).toBe('real')
    expect(readlinkSync(join(game, 'abs'))).toBe(join(fake.root, 'out'))
    expect(readFileSync(join(game, 'abs', 'o.txt'), 'utf8')).toBe('o')
  })

  it('refuses a path that escapes its base', () => {
    for (const path of ['../x', 'a/../../x', '']) {
      expect(() => buildTree(fake.root, game, [{ path, text: 'x' }])).toThrow(
        /escapes/
      )
    }
  })
})
