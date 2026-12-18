/**
 * The files oracle (98-08): drives the real `assertContainedPath` through each case and records, or compares, the golden the Rust
 * port (`gamelib_app::files`) replays. `GAMELIB_WRITE_FILES_GOLDEN=1` records; the default run compares, so a hand edit of a golden
 * or a change in the TypeScript fails here.
 */
import {
  assertFilesManifest,
  runBundleCase,
  runClassifyCase,
  runContainmentCase,
  syncFilesManifest,
  writeOrCompareFilesGolden,
  type BundleCase,
  type ClassifyCase,
  type ContainmentCase,
  type TreeEntry
} from '../harness'

/** The fewest cases the family may hold: lowering the manifest's floor alone cannot weaken this. */
const CASE_FLOOR = 84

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

const bundle = (id: string, description: string, name: string): BundleCase => ({
  id: `bundle-${id}`,
  description,
  name
})

const BUNDLE_CASES: BundleCase[] = [
  bundle('app', 'an .app directory is a bundle', '/Applications/Game.app'),
  bundle('app-upper', 'the extension is ASCII case-insensitive', '/x/GAME.APP'),
  bundle(
    'app-mixed',
    'the extension is ASCII case-insensitive',
    '/x/Game.AppX.App'
  ),
  bundle('trailing-slash', 'trailing separators are dropped', '/x/Game.app/'),
  bundle(
    'trailing-backslashes',
    'trailing backslashes are dropped',
    'C:\\x\\Game.app\\\\'
  ),
  bundle(
    'backslash-path',
    'either separator splits the last segment',
    'C:\\x\\Game.app'
  ),
  bundle(
    'plain-folder',
    'a folder with no extension is not a bundle',
    '/x/folder'
  ),
  bundle(
    'dotted-folder',
    'an ordinary extension is not a bundle',
    '/x/my.game'
  ),
  bundle('dotfile', 'a leading dot is not an extension', '/x/.app'),
  bundle(
    'dir-named-app-inside',
    'only the last segment counts',
    '/x/Game.app/Contents'
  ),
  bundle('framework', 'a framework bundle', '/x/Some.framework'),
  bundle('pkg', 'an installer package', '/x/Setup.pkg'),
  bundle('empty', 'the empty name is not a bundle', ''),
  bundle('only-slashes', 'a name of separators only is not a bundle', '///'),
  bundle(
    'extension-only-dot',
    'a trailing dot is an empty extension',
    '/x/Game.'
  )
]

const dir = (path: string): TreeEntry => ({ path, type: 'dir' })
const file = (path: string): TreeEntry => ({ path, type: 'file' })
const link = (path: string, target: string): TreeEntry => ({
  path,
  type: 'symlink',
  target
})

const classify = (
  id: string,
  description: string,
  path: string,
  tree: TreeEntry[] = [],
  flavour: 'posix' | 'win32' = 'posix',
  unixOnly = false
): ClassifyCase => ({
  id: `classify-${flavour}-${id}`,
  description,
  flavour,
  path,
  tree,
  unixOnly
})

const CLASSIFY_CASES: ClassifyCase[] = [
  classify(
    'directory',
    'an existing plain directory is opened',
    '{root}/plain',
    [dir('plain')]
  ),
  classify(
    'directory-trailing-slash',
    'a trailing slash does not change it',
    '{root}/plain/',
    [dir('plain')]
  ),
  classify('file', 'a file is revealed, never opened', '{root}/a.txt', [
    file('a.txt')
  ]),
  classify(
    'bundle-directory',
    'a .app directory is revealed',
    '{root}/Game.app',
    [dir('Game.app')]
  ),
  classify(
    'bundle-directory-upper',
    'an uppercase .APP directory is revealed',
    '{root}/GAME.APP',
    [dir('GAME.APP')]
  ),
  classify(
    'bundle-trailing-slash',
    'a .app directory with a trailing slash is revealed',
    '{root}/Game.app/',
    [dir('Game.app')]
  ),
  classify(
    'file-named-app',
    'a file named like a bundle is revealed',
    '{root}/a.app',
    [file('a.app')]
  ),
  classify(
    'dot-app-directory',
    'a directory named .app has no extension, so it is opened',
    '{root}/.app',
    [dir('.app')]
  ),
  classify(
    'dotted-directory',
    'a directory with an ordinary extension is opened',
    '{root}/my.game',
    [dir('my.game')]
  ),
  classify(
    'symlink-to-directory',
    'a symlink to a directory is opened',
    '{root}/link',
    [dir('real'), link('link', 'real')],
    'posix',
    true
  ),
  classify(
    'symlink-to-bundle',
    'a symlink to a bundle is revealed: the real path decides',
    '{root}/link',
    [dir('Real.app'), link('link', 'Real.app')],
    'posix',
    true
  ),
  classify(
    'symlink-named-app-to-directory',
    'a symlink named .app to a plain directory is opened: the real path decides',
    '{root}/Link.app',
    [dir('real'), link('Link.app', 'real')],
    'posix',
    true
  ),
  classify(
    'missing',
    'a path that does not exist is refused as missing',
    '{root}/nope'
  ),
  classify(
    'relative',
    'a relative path is refused as a bad shape',
    'relative/dir'
  ),
  classify('empty', 'the empty path is refused as a bad shape', ''),
  classify('whitespace', 'a blank path is refused as a bad shape', '   '),
  classify(
    'nul-byte',
    'a NUL byte is refused as a bad shape',
    '{root}/a\u0000b'
  ),
  classify(
    'parent-segment',
    'a ".." segment is refused as a bad shape',
    '{root}/a/../b'
  ),
  classify(
    'dot-dot-prefix-name',
    'a name starting with .. is not a ".." segment',
    '{root}/..hidden',
    [dir('..hidden')]
  ),
  classify('url', 'a URL is refused as a bad shape', 'file:///etc'),
  classify(
    'url-inside-path',
    'a "://" anywhere is refused as a bad shape',
    '{root}/plain://x',
    [dir('plain')]
  ),
  classify(
    'unc-backslashes',
    'a backslash UNC path is refused as a bad shape',
    '\\\\server\\share'
  ),
  classify(
    'double-slash',
    'a leading // is refused as a bad shape',
    '//server/share'
  ),
  classify(
    'missing-after-shape-ok',
    'an absolute path with a leading single slash reaches the probe',
    '/definitely/not/here-gamelib-oracle'
  ),
  classify(
    'win32-absolute-reaches-the-probe',
    'a drive path is a plausible shape; this host has no such path',
    'C:\\Games\\x',
    [],
    'win32'
  ),
  classify(
    'win32-drive-relative',
    'C:x is not absolute',
    'C:Games',
    [],
    'win32'
  ),
  classify(
    'win32-unc',
    'a UNC path is refused as a bad shape',
    '\\\\server\\share\\x',
    [],
    'win32'
  ),
  classify(
    'win32-parent-segment',
    'a ".." segment is refused as a bad shape',
    'C:\\a\\..\\b',
    [],
    'win32'
  ),
  classify(
    'win32-rooted-reaches-the-probe',
    'a rooted path with no drive is absolute on Windows',
    '/Games',
    [],
    'win32'
  ),
  classify(
    'win32-forward-slashes-reach-the-probe',
    'C:/Games is absolute',
    'C:/Games',
    [],
    'win32'
  )
]

const ALL_IDS = [
  ...CONTAINMENT_CASES.map((c) => c.id),
  ...BUNDLE_CASES.map((c) => c.id),
  ...CLASSIFY_CASES.map((c) => c.id)
]

describe('files oracle', () => {
  it.each(CONTAINMENT_CASES)('records $id', (testCase) => {
    writeOrCompareFilesGolden(testCase.id, runContainmentCase(testCase))
  })

  it.each(BUNDLE_CASES)('records $id', (testCase) => {
    writeOrCompareFilesGolden(testCase.id, runBundleCase(testCase))
  })

  it.each(CLASSIFY_CASES)('records $id', async (testCase) => {
    writeOrCompareFilesGolden(testCase.id, await runClassifyCase(testCase))
  })

  it('holds one golden per case, at or above the floor', () => {
    syncFilesManifest(ALL_IDS, CASE_FLOOR)
    assertFilesManifest(ALL_IDS, CASE_FLOOR)
  })

  it('refuses an empty case list', () => {
    expect(() => assertFilesManifest([], CASE_FLOOR)).toThrow()
  })
})
