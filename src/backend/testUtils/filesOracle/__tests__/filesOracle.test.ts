/**
 * The files oracle (98-08): drives the real `assertContainedPath` through each case and records, or compares, the golden the Rust
 * port (`gamelib_app::files`) replays. `GAMELIB_WRITE_FILES_GOLDEN=1` records; the default run compares, so a hand edit of a golden
 * or a change in the TypeScript fails here.
 */
import {
  assertFilesManifest,
  runContainmentCase,
  syncFilesManifest,
  writeOrCompareFilesGolden,
  type ContainmentCase
} from '../harness'

/** The fewest cases the family may hold: lowering the manifest's floor alone cannot weaken this. */
const CASE_FLOOR = 39

const POSIX_ROOT = '/Users/u/Library/Application Support/GameLib/GamesConfig'
const WIN_ROOT = 'C:\\Users\\u\\AppData\\Roaming\\GameLib\\GamesConfig'

const posix = (
  id: string,
  description: string,
  candidate: string
): ContainmentCase => ({
  id: `contain-posix-${id}`,
  description,
  flavour: 'posix',
  root: POSIX_ROOT,
  candidate
})

const win32 = (
  id: string,
  description: string,
  candidate: string
): ContainmentCase => ({
  id: `contain-win32-${id}`,
  description,
  flavour: 'win32',
  root: WIN_ROOT,
  candidate
})

const CONTAINMENT_CASES: ContainmentCase[] = [
  posix('plain-name', 'a plain app name resolves under the root', 'Game.json'),
  posix('name-with-space', 'a space is an ordinary character', 'My Game.json'),
  posix('unicode-name', 'unicode stays in one segment', 'Ünï☃ 😀.json'),
  posix('dotted-name', 'dots inside a name are not traversal', 'a.b.c.json'),
  posix(
    'dot-dot-prefix-name',
    '..hidden is a name, not a ".." segment',
    '..hidden.json'
  ),
  posix('subdirectory', 'a nested name stays inside', 'sub/Game.json'),
  posix('current-dir-prefix', './x.json is inside', './x.json'),
  posix('dot-dot-then-back', 'a/../x.json lands back inside', 'a/../x.json'),
  posix('dot-dot-escapes', '../x.json is outside', '../x.json'),
  posix(
    'dot-dot-twice-escapes',
    '../../etc/passwd is outside',
    '../../etc/passwd'
  ),
  posix('dot-dot-deep-escapes', 'a/../../x.json is outside', 'a/../../x.json'),
  posix(
    'backslash-traversal-escapes',
    'backslashes are normalised before resolving, so ..\\..\\evil is outside',
    '..\\..\\evil.json'
  ),
  posix('absolute-outside', '/etc/passwd is outside', '/etc/passwd'),
  posix(
    'absolute-inside',
    'an absolute path under the root is inside',
    `${POSIX_ROOT}/x.json`
  ),
  posix('empty-name', 'the empty name resolves to the root itself', ''),
  posix('dot-name', 'a lone dot resolves to the root itself', '.'),
  posix('dot-dot-name', 'a lone ".." is outside', '..'),
  posix('self-via-dot-dot', 'a/.. resolves to the root itself', 'a/..'),
  posix('double-slash-inside', 'a//b stays inside', 'a//b'),
  posix('trailing-slash', 'a trailing slash stays inside', 'dir/'),
  posix(
    'backslash-unc-shape',
    'backslashes become slashes, so a UNC-shaped name is the absolute path //server/share/x on a posix host, outside the root',
    '\\\\server\\share\\x'
  ),
  posix('nul-byte-inside', 'a NUL byte is not a separator', 'a\u0000.json'),
  win32('plain-name', 'a plain app name resolves under the root', 'Game.json'),
  win32('subdirectory', 'a nested name stays inside', 'sub/Game.json'),
  win32(
    'dot-dot-back',
    'sub/../Game.json lands back inside',
    'sub/../Game.json'
  ),
  win32(
    'dot-dot-prefix-name',
    '..hidden is a name, not a ".." segment',
    '..hidden.json'
  ),
  win32('dot-dot-escapes', '../x.json is outside', '../x.json'),
  win32('backslash-dot-dot-escapes', '..\\x.json is outside', '..\\x.json'),
  win32('other-drive-escapes', 'D:\\x.json is another drive', 'D:\\x.json'),
  win32(
    'same-drive-root-escapes',
    'C:\\x.json is outside the root',
    'C:\\x.json'
  ),
  win32(
    'absolute-inside',
    'an absolute path under the root is inside',
    `${WIN_ROOT}\\x.json`
  ),
  win32(
    'case-insensitive-inside',
    'the comparison ignores case, as Windows does',
    'c:\\users\\U\\appdata\\roaming\\gamelib\\gamesconfig\\x.json'
  ),
  win32(
    'drive-relative-same-drive',
    'C:x.json joins the root on its own drive',
    'C:x.json'
  ),
  win32(
    'drive-relative-other-drive-escapes',
    'D:x.json is another drive',
    'D:x.json'
  ),
  win32('rooted-escapes', '/x.json is the drive root, outside', '/x.json'),
  win32(
    'unc-escapes',
    '//server/share/x.json is a UNC root, outside',
    '//server/share/x.json'
  ),
  win32(
    'double-slash-no-share-escapes',
    '//x.json is not a UNC root and resolves on the drive root, outside',
    '//x.json'
  ),
  win32('empty-name', 'the empty name resolves to the root itself', ''),
  win32('colon-name-escapes', 'a:b is a drive-relative name on drive A', 'a:b')
]

const ALL_IDS = CONTAINMENT_CASES.map((c) => c.id)

describe('files oracle', () => {
  it.each(CONTAINMENT_CASES)('records $id', (testCase) => {
    writeOrCompareFilesGolden(testCase.id, runContainmentCase(testCase))
  })

  it('holds one golden per case, at or above the floor', () => {
    syncFilesManifest(ALL_IDS, CASE_FLOOR)
    assertFilesManifest(ALL_IDS, CASE_FLOOR)
  })

  it('refuses an empty case list', () => {
    expect(() => assertFilesManifest([], CASE_FLOOR)).toThrow()
  })
})
