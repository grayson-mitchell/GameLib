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

/**
 * The disk, writability and path-root cases are FROZEN (98-08 task 3): their goldens were recorded from the real `utils/filesystem`
 * (`getDiskInfo_unix`, `getDiskInfo_windows`), the `checkDiskSpace` handler and the zod `Path` schema before that TypeScript was deleted,
 * and the Rust replay (`gamelib-app`'s `golden_files.rs`) is now their only gate. These tables keep the ids, so the manifest still holds
 * exactly one golden per case; a golden cannot be dropped or hand-edited without this list or the manifest noticing. The recorder
 * functions are gone with the TypeScript, so write mode cannot re-record them.
 */
interface DfCase {
  id: string
  description: string
  stdout: string
}

interface DfTargetCase {
  id: string
  description: string
  /** `{root}` stands for the temporary root the tree is built under. */
  path: string
  tree: TreeEntry[]
}

interface LogicalDiskCase {
  id: string
  description: string
  stdout: string
  path: string
}

interface DiskReplyCase {
  id: string
  description: string
  stdout: string
}

interface ValidPathCase {
  id: string
  description: string
  path: string
  tree: TreeEntry[]
  /** Make this tree entry read-only (mode 0555) before the call. */
  readOnly?: string
}

interface PathRootCase {
  id: string
  description: string
  flavour: 'posix' | 'win32'
  path: string
}

/** The fewest cases the family may hold: lowering the manifest's floor alone cannot weaken this. */
const CASE_FLOOR = 135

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

const DF_HEADER = 'Filesystem 1024-blocks Used Available Capacity Mounted on'

const df = (id: string, description: string, stdout: string): DfCase => ({
  id: `df-${id}`,
  description,
  stdout
})

const DF_CASES: DfCase[] = [
  df(
    'normal',
    'columns 2 and 4 of line 2, times 1024',
    `${DF_HEADER}\n/dev/sda1 100 90 10 90% /`
  ),
  df(
    'large',
    'a terabyte-sized disk keeps its integer figure',
    `${DF_HEADER}\n/dev/disk3s5 976490576 563872264 394618312 59% /System/Volumes/Data`
  ),
  df(
    'trailing-newline',
    'a trailing newline after the data line changes nothing',
    `${DF_HEADER}\n/dev/sda1 100 90 10 90% /\n`
  ),
  df(
    'crlf',
    'a CRLF listing: the carriage return is trailing whitespace',
    `${DF_HEADER}\r\n/dev/sda1 100 90 10 90% /\r\n`
  ),
  df(
    'mount-point-with-spaces',
    'a mount point with a space adds columns past the fourth',
    `${DF_HEADER}\n/dev/sdb1 200 50 150 25% /mnt/My Disk`
  ),
  df(
    'wrapped-device-name',
    'a long device name wrapped onto its own line leaves no figures: zero',
    `${DF_HEADER}\n/dev/mapper/a-very-long-volume-group-name\n 100 90 10 90% /`
  ),
  df(
    'leading-whitespace',
    'a leading space shifts every column by one',
    `${DF_HEADER}\n /dev/sda1 100 90 10 90% /`
  ),
  df(
    'too-few-columns',
    'a data line with two columns reads the rest as 0',
    `${DF_HEADER}\n/dev/sda1 100`
  ),
  df(
    'header-only',
    'a listing with a header and no data line fails',
    DF_HEADER
  ),
  df('empty', 'an empty listing has no data line', ''),
  df('newline-only', 'a lone newline has a blank second line: zero', '\n'),
  df(
    'blank-data-line',
    'a blank data line reads as zero figures',
    `${DF_HEADER}\n\n`
  ),
  df('zero-free', 'a full disk', `${DF_HEADER}\n/dev/sda1 100 100 0 100% /`),
  df(
    'fractional-free',
    'blocks are whole numbers; a decimal is read as is',
    `${DF_HEADER}\n/dev/sda1 100.5 90 10.25 90% /`
  )
]

const LD_HEAD = (extra: string) => `[${extra}]`
const disk = (caption: string, free: number | null, size: number | null) =>
  JSON.stringify({ Caption: caption, FreeSpace: free, Size: size })

const ld = (
  id: string,
  description: string,
  stdout: string,
  path: string
): LogicalDiskCase => ({ id: `logical-disk-${id}`, description, stdout, path })

const LOGICAL_DISK_CASES: LogicalDiskCase[] = [
  ld(
    'array-one-disk',
    'one disk in an array matches its drive prefix',
    LD_HEAD(disk('C:', 10, 100)),
    'C:'
  ),
  ld(
    'path-under-drive',
    'a path under the drive matches by prefix',
    LD_HEAD(disk('C:', 10, 100)),
    'C:/foo/bar/baz'
  ),
  ld(
    'single-object',
    'ConvertTo-Json prints one disk as an object, not an array',
    disk('C:', 10, 100),
    'C:\\Games'
  ),
  ld(
    'two-disks-second-matches',
    'the matching disk is picked among several',
    LD_HEAD(`${disk('C:', 10, 100)},${disk('D:', 20, 200)}`),
    'D:\\SteamLibrary'
  ),
  ld(
    'no-matching-drive',
    'no drive prefix matches: zero',
    LD_HEAD(disk('C:', 10, 100)),
    'E:\\x'
  ),
  ld(
    'lowercase-path-does-not-match',
    'the prefix test is case-sensitive: zero',
    LD_HEAD(disk('C:', 10, 100)),
    'c:\\x'
  ),
  ld(
    'disk-without-media',
    'a drive with no media (null figures) is skipped',
    LD_HEAD(`${disk('D:', null, null)},${disk('C:', 10, 100)}`),
    'D:\\x'
  ),
  ld(
    'zero-free-skipped',
    'a drive with zero free space is skipped like one with no media: zero',
    LD_HEAD(disk('C:', 0, 100)),
    'C:\\x'
  ),
  ld(
    'zero-size-skipped',
    'a drive with zero size is skipped',
    LD_HEAD(disk('C:', 10, 0)),
    'C:\\x'
  ),
  ld(
    'large-figures',
    'a terabyte-sized drive keeps its integer figures',
    LD_HEAD(disk('C:', 394618312704, 999989838848)),
    'C:\\x'
  ),
  ld('empty-output', 'a timed-out probe prints nothing: zero', '', 'C:\\x'),
  ld(
    'not-json',
    'output that is not JSON reads as no disks',
    'Get-CimInstance : error',
    'C:\\x'
  ),
  ld('empty-array', 'no disks at all', '[]', 'C:\\x'),
  ld('null-output', 'a JSON null reads as no disks', 'null', 'C:\\x'),
  ld(
    'missing-size-key',
    'a disk object missing a key fails the whole parse: zero',
    '[{"Caption":"C:","FreeSpace":10}]',
    'C:\\x'
  ),
  ld(
    'string-figure',
    'a text figure fails the whole parse: zero',
    '[{"Caption":"C:","FreeSpace":"10","Size":100}]',
    'C:\\x'
  ),
  ld(
    'one-bad-disk-fails-all',
    'one malformed disk fails the whole parse even when another matches: zero',
    '[{"Caption":"C:","FreeSpace":10,"Size":100},{"Caption":5,"FreeSpace":1,"Size":2}]',
    'C:\\x'
  ),
  ld(
    'extra-keys-allowed',
    'extra keys are ignored',
    '[{"Caption":"C:","FreeSpace":10,"Size":100,"Name":"x"}]',
    'C:\\x'
  )
]

const dfTarget = (
  id: string,
  description: string,
  path: string,
  tree: TreeEntry[]
): DfTargetCase => ({ id: `df-target-${id}`, description, path, tree })

const DF_TARGET_CASES: DfTargetCase[] = [
  dfTarget(
    'existing-directory',
    'an existing path is asked about as it is',
    '{root}/games',
    [dir('games')]
  ),
  dfTarget(
    'one-level-missing',
    'a missing leaf walks up to its parent',
    '{root}/games/new',
    [dir('games')]
  ),
  dfTarget(
    'three-levels-missing',
    'several missing levels walk up to the first that exists',
    '{root}/games/a/b/c',
    [dir('games')]
  ),
  dfTarget(
    'existing-file',
    'an existing file counts as existing',
    '{root}/a.txt',
    [file('a.txt')]
  ),
  dfTarget(
    'trailing-slash-missing',
    'a missing path with a trailing slash walks up past it',
    '{root}/games/new/',
    [dir('games')]
  ),
  dfTarget(
    'dot-dot-segments',
    'a path with .. is tested as given, then normalised on the way up',
    '{root}/games/x/../y',
    [dir('games')]
  ),
  dfTarget(
    'whole-tree-missing',
    'a path under a missing root walks up to the temporary root',
    '{root}/nope/a/b',
    []
  ),
  dfTarget('root', 'the filesystem root exists', '/', [])
]

const REPLY_STDOUTS: [string, string, string][] = [
  [
    'small-disk',
    'whole KiB figures',
    `${DF_HEADER}\n/dev/sda1 100 90 10 90% /`
  ],
  [
    'gibibytes',
    'gibibyte figures with a fraction',
    `${DF_HEADER}\n/dev/sda1 976490576 563872264 394618312 59% /`
  ],
  [
    'tebibytes',
    'a tebibyte-sized disk',
    `${DF_HEADER}\n/dev/sda1 3907029168 1000000000 2907029168 26% /`
  ],
  [
    'zero-figures',
    'no figures prints zero bytes',
    `${DF_HEADER}\n/dev/sda1 0 0 0 0% /`
  ],
  [
    'exact-power',
    'exactly 1 GiB free of 2 GiB',
    `${DF_HEADER}\n/dev/sda1 2097152 1048576 1048576 50% /`
  ],
  [
    'just-under-a-step',
    'a figure that rounds up to the next unit',
    `${DF_HEADER}\n/dev/sda1 1048575 0 1048575 0% /`
  ],
  [
    'bytes-only',
    'a tiny disk stays in KiB',
    `${DF_HEADER}\n/dev/sda1 1 0 1 0% /`
  ],
  [
    'no-data-line',
    'the TypeScript rejects when df prints no data line; Rust answers zero figures (deltas.json)',
    DF_HEADER
  ]
]

const REPLY_CASES: DiskReplyCase[] = REPLY_STDOUTS.map(
  ([id, description, stdout]) => ({
    id: `disk-reply-${id}`,
    description,
    stdout
  })
)

const validPath = (
  id: string,
  description: string,
  path: string,
  tree: TreeEntry[],
  readOnly?: string
): ValidPathCase => ({
  id: `valid-path-${id}`,
  description,
  path,
  tree,
  ...(readOnly ? { readOnly } : {})
})

const VALID_PATH_CASES: ValidPathCase[] = [
  validPath(
    'existing-directory',
    'an existing directory is a valid path',
    '{root}/games',
    [dir('games')]
  ),
  validPath(
    'missing-directory',
    'a path that does not exist yet is not valid',
    '{root}/games/new',
    [dir('games')]
  ),
  validPath(
    'read-only-directory',
    'the TypeScript tested existence only, so a read-only directory was valid; Rust tests writability (deltas.json)',
    '{root}/ro',
    [dir('ro')],
    'ro'
  )
]

const pathRoot = (
  id: string,
  description: string,
  flavour: 'posix' | 'win32',
  path: string
): PathRootCase => ({
  id: `path-root-${flavour}-${id}`,
  description,
  flavour,
  path
})

const PATH_ROOT_CASES: PathRootCase[] = [
  pathRoot('absolute', 'a rooted path', 'posix', '/home/user/Games'),
  pathRoot('root-only', 'the root itself', 'posix', '/'),
  pathRoot('empty', 'the empty string has no root', 'posix', ''),
  pathRoot('relative', 'a relative path has no root', 'posix', 'Games/x'),
  pathRoot('dot', 'a lone dot has no root', 'posix', '.'),
  pathRoot(
    'windows-path-on-posix',
    'a drive path has no root on a posix host',
    'posix',
    'C:\\Games'
  ),
  pathRoot('drive-absolute', 'a drive path is rooted', 'win32', 'C:\\Games'),
  pathRoot(
    'drive-forward-slashes',
    'a drive path with forward slashes is rooted',
    'win32',
    'C:/Games/x'
  ),
  pathRoot('drive-only', 'a bare drive is rooted', 'win32', 'C:'),
  pathRoot(
    'drive-relative',
    'a drive-relative path is rooted by its drive',
    'win32',
    'C:Games'
  ),
  pathRoot(
    'rooted-no-drive',
    'a path with a leading backslash is rooted',
    'win32',
    '\\Games'
  ),
  pathRoot('unc', 'a UNC path is rooted', 'win32', '\\\\server\\share\\x'),
  pathRoot('relative', 'a relative path has no root', 'win32', 'Games\\x'),
  pathRoot('empty', 'the empty string has no root', 'win32', ''),
  pathRoot('single-letter', 'a single letter is not a drive', 'win32', 'C'),
  pathRoot(
    'posix-path',
    'a posix path is rooted by its leading slash',
    'win32',
    '/home/user'
  )
]

const ALL_IDS = [
  ...DF_CASES.map((c) => c.id),
  ...DF_TARGET_CASES.map((c) => c.id),
  ...LOGICAL_DISK_CASES.map((c) => c.id),
  ...REPLY_CASES.map((c) => c.id),
  ...VALID_PATH_CASES.map((c) => c.id),
  ...PATH_ROOT_CASES.map((c) => c.id),
  ...CONTAINMENT_CASES.map((c) => c.id),
  ...BUNDLE_CASES.map((c) => c.id),
  ...CLASSIFY_CASES.map((c) => c.id)
]

describe('files oracle', () => {
  it('keeps the frozen disk goldens, which no recorder can regenerate', () => {
    const frozen = [
      ...DF_CASES,
      ...DF_TARGET_CASES,
      ...LOGICAL_DISK_CASES,
      ...REPLY_CASES,
      ...VALID_PATH_CASES,
      ...PATH_ROOT_CASES
    ]
    expect(frozen.length).toBeGreaterThanOrEqual(66)
    expect(frozen.every((c) => ALL_IDS.includes(c.id))).toBe(true)
  })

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
