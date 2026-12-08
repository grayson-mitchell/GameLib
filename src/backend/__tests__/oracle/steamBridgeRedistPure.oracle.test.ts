/**
 * The shared-redist pure-helper oracle (Phase 95.1-01, D-14): the golden/redist_pure family the Rust
 * `gamelib-steambridge` redist module is held to for every pure helper of `sharedRedists.ts` that has
 * no Rust twin yet.
 *
 * One case per helper group, one step per vector: `op` is the helper name, `input` its arguments and
 * `result` the TypeScript answer (`null` stays `null`; a throw is recorded as `{ throws: <message> }`,
 * the messages being the helper's own). The three helpers that already have Rust twins in
 * `gamelib-steaminstall` (`classifySharedRedist`, `declaredSharedRedistDepotIds`,
 * `readInstallScript`, 25 golden cases there) are not recorded again. Every vector the TS suite
 * (`sharedRedists.test.ts`) uses for these helpers is here, with hostile ones for each builder that
 * takes text: control characters, `..` segments, quotes, `%INSTALLDIR%` escapes, cmd metacharacters in
 * `.cmd` paths, arguments and the install dir, and non-switch arguments for the auto kinds.
 *
 * `REDIST_PURE_VECTOR_FLOOR` is the measured total of vectors; 95.1-06 asserts the same number in
 * Rust. `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TS (write mode exists here, never from
 * Rust); the default run recomputes and compares byte for byte. Every case runs on a fresh fake HOME
 * and spells its paths synthetically.
 */
import {
  BOTTLE_WINDOWS_VERSION,
  buildHasRunKeyAddParts,
  buildHasRunKeyQueryParts,
  buildMonoSupportMsiParts,
  buildRedistProcessCommandParts,
  buildWineGraphicsDeleteParts,
  buildWineGraphicsQueryParts,
  buildWineGraphicsSetParts,
  entryAppliesToBottle,
  isRedistSuccessExit,
  normaliseSharedRedistOptIn,
  parseRegQueryDword,
  parseRegQueryGraphics,
  sharedRedistLedgerKey,
  systemRegHasWineMono,
  toBottleWindowsPath,
  type InstallScriptEntry,
  type SharedRedistKind
} from 'backend/storeManagers/steam/bridge/sharedRedists'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GoldenStep
} from 'backend/testUtils/steamBridgeOracle/harness'
import { loadRedistEntryFixtures } from 'backend/testUtils/steamBridgeOracle/redistRig'

const FAMILY = 'redist_pure'
const MODE = steamBridgeGoldenMode()

/**
 * The floors the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken them.
 * The case floor is the case count; the vector floor is the total step count across the cases, and
 * 95.1-06 asserts the same number in Rust.
 */
const REDIST_PURE_CASE_FLOOR = 11
export const REDIST_PURE_VECTOR_FLOOR = 342

const ENTRIES = loadRedistEntryFixtures()
const entriesOf = (file: string): InstallScriptEntry[] => ENTRIES[file] ?? []
const entryAt = (file: string, index: number): InstallScriptEntry => {
  const entry = entriesOf(file)[index]
  if (!entry) throw new Error(`redist_pure: ${file} has no entry ${index}`)
  return entry
}
const procAt = (file: string, index: number) => {
  const proc = entryAt(file, index).processes[0]
  if (!proc)
    throw new Error(`redist_pure: ${file} entry ${index} has no process`)
  return proc
}

const VC2010 = '228983-vcredist-2010.vdf'
const VC2015 = '228986-vcredist-2015.vdf'
const VC2022 = '228989-vcredist-2022.vdf'
const DX = '228990-directx-jun2010.vdf'
const NET452 = '229004-dotnet-4.5.2.vdf'
const NET48 = '229007-dotnet-4.8.vdf'
const PHYSX = '229033-physx-9.14.0702.vdf'

/** A synthetic install dir, as `toBottleWindowsPath` builds it from a host path. */
const DIR = 'Z:\\cache\\steamapps\\common\\Steamworks Shared'
const VC = '%INSTALLDIR%\\_CommonRedist\\vcredist\\2010\\'
const KINDS: readonly SharedRedistKind[] = ['vcredist', 'directx', 'other']

interface Vector {
  op: string
  input: unknown
  run: () => unknown
}

const vec = (op: string, input: unknown, run: () => unknown): Vector => ({
  op,
  input,
  run
})

interface PureCase {
  id: string
  vectors: Vector[]
}

// ----- entryAppliesToBottle ---------------------------------------------------------------------

const entryOf = (
  requirementOs: InstallScriptEntry['requirementOs']
): InstallScriptEntry => ({
  name: 'x',
  minimumHasRunValue: 1,
  processes: [],
  requirementOs
})

const REQUIREMENTS: InstallScriptEntry['requirementOs'][] = [
  null,
  {},
  { is64BitWindows: '1' },
  { is64BitWindows: '0' },
  { is64BitWindows: ' 0 ' },
  { is64BitWindows: '' },
  { is64BitWindows: '2' },
  { osType: 'Windows XP' },
  { osType: BOTTLE_WINDOWS_VERSION.toUpperCase() },
  { osType: BOTTLE_WINDOWS_VERSION.toLowerCase() },
  { osType: ` ${BOTTLE_WINDOWS_VERSION} ` },
  { osType: '' },
  { is64BitWindows: '1', osType: 'Windows XP' },
  { is64BitWindows: '0', osType: BOTTLE_WINDOWS_VERSION },
  { is64BitWindows: '1', osType: BOTTLE_WINDOWS_VERSION }
]

const ENTRY_APPLIES: Vector[] = [
  vec('BOTTLE_WINDOWS_VERSION', null, () => BOTTLE_WINDOWS_VERSION),
  ...REQUIREMENTS.map((req) =>
    vec('entryAppliesToBottle', { requirementOs: req }, () =>
      entryAppliesToBottle(entryOf(req))
    )
  ),
  // The recorded .NET entries: the noop (Windows XP) one is skipped, the real one kept.
  ...[NET452, NET48].flatMap((file) =>
    [0, 1].map((index) =>
      vec(
        'entryAppliesToBottle',
        { requirementOs: entryAt(file, index).requirementOs },
        () => entryAppliesToBottle(entryAt(file, index))
      )
    )
  )
]

// ----- toBottleWindowsPath ----------------------------------------------------------------------

const HOST_PATHS = [
  '/cache/steamapps/common/Steamworks Shared',
  '/cache/steam_store/sharedRedist/steamapps/common/Steamworks Shared',
  '/',
  '/a',
  '/a/',
  '//double//slash',
  '/with space/and\\backslash',
  '/unicode/\u00e9\u00e8/\u4e2d\u6587',
  'relative/dir',
  '',
  'C:\\Windows',
  './x',
  '/line\nbreak',
  '/carriage\rreturn',
  '/nul\0byte'
]

const TO_WINDOWS: Vector[] = HOST_PATHS.map((hostPath) =>
  vec('toBottleWindowsPath', { hostPath }, () => toBottleWindowsPath(hostPath))
)

// ----- buildRedistProcessCommandParts -----------------------------------------------------------

interface ProcInput {
  proc: { process: string; command?: string }
  kind: SharedRedistKind
  installDirWin: string
}

const buildVec = (input: ProcInput): Vector =>
  vec('buildRedistProcessCommandParts', input, () =>
    buildRedistProcessCommandParts(input.proc, input.kind, input.installDirWin)
  )

const procVec = (
  file: string,
  index: number,
  kind: SharedRedistKind,
  installDirWin = DIR
): Vector => buildVec({ proc: procAt(file, index), kind, installDirWin })

const INJECTIONS = [
  `${VC}a & evil.exe & b.cmd`,
  `${VC}a" & x "b.cmd`,
  `${VC}a & reg add HKCU\\Software\\X /f & b.cmd`
]
const METACHARS = ['&', '|', '<', '>', '^', '(', ')', '%', '!', '@', '"']

const BUILD_MEASURED: Vector[] = [
  // The measured entries, built as the runner builds them.
  procVec(VC2010, 0, 'vcredist'),
  procVec(VC2010, 1, 'vcredist'),
  procVec(VC2015, 0, 'vcredist'),
  procVec(VC2022, 1, 'vcredist'),
  procVec(DX, 0, 'directx'),
  procVec(PHYSX, 0, 'other'),
  procVec(NET452, 1, 'other'),
  procVec(NET48, 1, 'other'),
  // The same entries under the wrong kind.
  procVec(PHYSX, 0, 'vcredist'),
  procVec(PHYSX, 0, 'directx'),
  procVec(NET452, 1, 'vcredist'),
  procVec(DX, 0, 'vcredist')
]

const BUILD_CONTAINMENT: Vector[] = [
  // Auto kinds take switch-only arguments, no control characters.
  buildVec({
    proc: { ...procAt(VC2010, 0), command: '/quiet C:\\evil.exe' },
    kind: 'vcredist',
    installDirWin: DIR
  }),
  buildVec({
    proc: { ...procAt(VC2010, 0), command: '/quiet\n/x' },
    kind: 'vcredist',
    installDirWin: DIR
  }),
  buildVec({
    proc: { ...procAt(VC2010, 0), command: '/quiet\r/x' },
    kind: 'vcredist',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: `${procAt(VC2010, 0).process}\0`, command: '/q' },
    kind: 'vcredist',
    installDirWin: DIR
  }),
  buildVec({
    proc: { ...procAt(VC2010, 0), command: '/quiet "/norestart"' },
    kind: 'vcredist',
    installDirWin: DIR
  }),
  buildVec({
    proc: { ...procAt(VC2010, 0), command: '/quiet /no-restart' },
    kind: 'vcredist',
    installDirWin: DIR
  }),
  buildVec({
    proc: { ...procAt(VC2010, 0), command: '/qu/iet' },
    kind: 'vcredist',
    installDirWin: DIR
  }),
  buildVec({
    proc: { ...procAt(VC2010, 0), command: '/log:C:' },
    kind: 'vcredist',
    installDirWin: DIR
  }),
  buildVec({
    proc: { ...procAt(VC2010, 0), command: '   /quiet    /norestart  ' },
    kind: 'vcredist',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: procAt(VC2010, 0).process },
    kind: 'vcredist',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: procAt(VC2010, 0).process, command: '' },
    kind: 'directx',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: procAt(VC2010, 0).process, command: '/a\tb' },
    kind: 'vcredist',
    installDirWin: DIR
  }),
  // A process that escapes _CommonRedist, or is the wrong shape.
  ...KINDS.map((kind) =>
    buildVec({
      proc: { process: '%INSTALLDIR%\\_CommonRedist\\..\\evil.exe' },
      kind,
      installDirWin: DIR
    })
  ),
  ...KINDS.map((kind) =>
    buildVec({
      proc: { process: '%INSTALLDIR%\\_CommonRedist/../evil.exe' },
      kind,
      installDirWin: DIR
    })
  ),
  ...KINDS.map((kind) =>
    buildVec({
      proc: { process: 'C:\\Windows\\system32\\cmd.exe', command: '/c' },
      kind,
      installDirWin: DIR
    })
  ),
  buildVec({
    proc: { process: '%INSTALLDIR%\\other\\x.exe' },
    kind: 'vcredist',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: '%installdir%\\_commonredist\\vcredist\\x.exe' },
    kind: 'vcredist',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: '%INSTALLDIR%%INSTALLDIR%\\_CommonRedist\\x.exe' },
    kind: 'other',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: '%INSTALLDIR%\\_CommonRedist\\x.EXE' },
    kind: 'vcredist',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: '%INSTALLDIR%\\_CommonRedist\\x.CMD' },
    kind: 'vcredist',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: '%INSTALLDIR%\\_CommonRedist\\x.bat' },
    kind: 'other',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: '%INSTALLDIR%\\_CommonRedist\\x.msi' },
    kind: 'other',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: '%INSTALLDIR%\\_CommonRedist\\x' },
    kind: 'other',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: '' },
    kind: 'other',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: '  %INSTALLDIR%\\_CommonRedist\\x.exe  ', command: '/q' },
    kind: 'vcredist',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: '%INSTALLDIR%\\_CommonRedist\\a\tb.exe', command: '/q' },
    kind: 'vcredist',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: '%INSTALLDIR%\\_CommonRedist\\a"b.exe' },
    kind: 'other',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: '%INSTALLDIR%\\_CommonRedist\\a\rb.exe' },
    kind: 'other',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: '%INSTALLDIR%\\_CommonRedist\\a\nb.exe' },
    kind: 'other',
    installDirWin: DIR
  }),
  // msiexec: bare msiexec is for kind other only, and its %INSTALLDIR% tokens stay contained.
  buildVec({
    proc: {
      process: 'msiexec',
      command: '/i "%INSTALLDIR%\\_CommonRedist\\x\\y z.msi" /quiet /norestart'
    },
    kind: 'other',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: 'MSIEXEC', command: '/x {GUID}' },
    kind: 'other',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: '  msiexec  ', command: '/i' },
    kind: 'other',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: 'msiexec.exe', command: '/i' },
    kind: 'other',
    installDirWin: DIR
  }),
  ...(['vcredist', 'directx'] as const).map((kind) =>
    buildVec({
      proc: { process: 'msiexec', command: '/i x.msi' },
      kind,
      installDirWin: DIR
    })
  ),
  buildVec({
    proc: {
      process: 'msiexec',
      command: '/i "%INSTALLDIR%\\other\\x.msi" /quiet'
    },
    kind: 'other',
    installDirWin: DIR
  }),
  buildVec({
    proc: {
      process: 'msiexec',
      command: '/i "%INSTALLDIR%\\_CommonRedist\\..\\x.msi"'
    },
    kind: 'other',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: 'msiexec', command: '/i "%INSTALLDIR%\\..\\x.msi"' },
    kind: 'other',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: 'msiexec', command: '/i %installdir%\\x.msi' },
    kind: 'other',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: 'msiexec', command: '/i "unterminated' },
    kind: 'other',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: 'msiexec', command: '/i ""' },
    kind: 'other',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: 'msiexec', command: '/i "a b" "" c' },
    kind: 'other',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: 'msiexec', command: '/i\tx.msi\t/quiet' },
    kind: 'other',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: 'msiexec', command: '/i x.msi\n/quiet' },
    kind: 'other',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: 'msiexec', command: '/i x.msi\0' },
    kind: 'other',
    installDirWin: DIR
  }),
  // The install dir: trailing backslashes are trimmed, a `..` segment or a metacharacter refuses.
  buildVec({
    proc: procAt(VC2010, 0),
    kind: 'vcredist',
    installDirWin: `${DIR}\\\\`
  }),
  buildVec({
    proc: procAt(VC2010, 0),
    kind: 'vcredist',
    installDirWin: 'Z:\\cache\\..\\steamapps'
  }),
  buildVec({
    proc: procAt(VC2010, 0),
    kind: 'vcredist',
    installDirWin: 'Z:\\cache\\a\nb'
  }),
  buildVec({
    proc: procAt(VC2010, 0),
    kind: 'vcredist',
    installDirWin: 'Z:\\cache\\a\rb'
  }),
  buildVec({
    proc: procAt(VC2010, 0),
    kind: 'vcredist',
    installDirWin: 'Z:\\cache\\a\0b'
  }),
  buildVec({
    proc: procAt(VC2010, 0),
    kind: 'vcredist',
    installDirWin: ''
  })
]

const BUILD_CMD_META: Vector[] = [
  // CR-01: a separator, or a quote that closes Wine's own quoting, in a process path, for every kind.
  ...INJECTIONS.flatMap((process) =>
    KINDS.map((kind) =>
      buildVec({ proc: { process }, kind, installDirWin: DIR })
    )
  ),
  // CR-01: each cmd metacharacter in a .cmd path, a .cmd argument and the install dir.
  ...METACHARS.flatMap((ch) => [
    buildVec({
      proc: { process: `${VC}a${ch}b.cmd` },
      kind: 'other',
      installDirWin: DIR
    }),
    buildVec({
      proc: { process: `${VC}ok.cmd`, command: `"x${ch}y"` },
      kind: 'other',
      installDirWin: DIR
    }),
    buildVec({
      proc: { process: `${VC}vcredist_x86.exe`, command: '/q' },
      kind: 'vcredist',
      installDirWin: `Z:\\cache${ch}\\Steamworks Shared`
    })
  ]),
  // The same characters in an .exe path and an .exe argument, which cmd never re-parses.
  ...METACHARS.filter((ch) => ch !== '"').flatMap((ch) => [
    buildVec({
      proc: { process: `${VC}a${ch}b.exe`, command: '/q' },
      kind: 'other',
      installDirWin: DIR
    }),
    buildVec({
      proc: { process: `${VC}ok.exe`, command: `"x${ch}y"` },
      kind: 'other',
      installDirWin: DIR
    })
  ]),
  // CR-01: a %VAR% left over after %INSTALLDIR% expansion in a .cmd.
  buildVec({
    proc: { process: `${VC}%COMSPEC%.cmd` },
    kind: 'other',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: `${VC}%TEMP%.exe` },
    kind: 'vcredist',
    installDirWin: DIR
  }),
  // A .cmd with spaces and a plus sign, measured and built.
  buildVec({
    proc: { process: `${VC}Microsoft Visual C++ 2010 x86.cmd` },
    kind: 'vcredist',
    installDirWin: DIR
  }),
  buildVec({
    proc: { process: `${VC}ok.cmd`, command: '/a b+c' },
    kind: 'other',
    installDirWin: DIR
  })
]

// ----- the HasRunKey builders and the DWORD reader ----------------------------------------------

const KEY =
  'HKEY_LOCAL_MACHINE\\Software\\Valve\\Steam\\Apps\\CommonRedist\\vcredist\\2022'
const FORBIDDEN = ['"', '\r', '\n', '\0']

const RUN_KEY_NAMES = [
  'x64 14.51.36247.0',
  'DXSetup',
  'X64',
  'x86 Update 3 14.0.24215.0',
  '',
  'name with spaces and . dots',
  '\u00c9T\u00c9',
  'UPPER\u0130'
]

const HAS_RUN_KEY: Vector[] = [
  ...RUN_KEY_NAMES.flatMap((name) => [
    vec('buildHasRunKeyAddParts', { key: KEY, name }, () =>
      buildHasRunKeyAddParts(KEY, name)
    ),
    vec('buildHasRunKeyQueryParts', { key: KEY, name }, () =>
      buildHasRunKeyQueryParts(KEY, name)
    )
  ]),
  vec('buildHasRunKeyAddParts', { key: '', name: 'a' }, () =>
    buildHasRunKeyAddParts('', 'a')
  ),
  vec('buildHasRunKeyQueryParts', { key: '', name: 'a' }, () =>
    buildHasRunKeyQueryParts('', 'a')
  ),
  vec('buildHasRunKeyAddParts', { key: 'HKCU\\a & b|c', name: 'a' }, () =>
    buildHasRunKeyAddParts('HKCU\\a & b|c', 'a')
  ),
  ...FORBIDDEN.flatMap((c) => [
    vec('buildHasRunKeyAddParts', { key: KEY + c, name: 'a' }, () =>
      buildHasRunKeyAddParts(KEY + c, 'a')
    ),
    vec('buildHasRunKeyAddParts', { key: KEY, name: `a${c}` }, () =>
      buildHasRunKeyAddParts(KEY, `a${c}`)
    ),
    vec('buildHasRunKeyQueryParts', { key: KEY + c, name: 'a' }, () =>
      buildHasRunKeyQueryParts(KEY + c, 'a')
    ),
    vec('buildHasRunKeyQueryParts', { key: KEY, name: `a${c}` }, () =>
      buildHasRunKeyQueryParts(KEY, `a${c}`)
    )
  ]),
  ...[
    '    x64    REG_DWORD    0x1\r\n',
    '    x64    REG_DWORD    0x0',
    '    x64    REG_DWORD    0xFFFFFFFF',
    '    x64    REG_DWORD    0X1F',
    '    x64    reg_dword    0xa',
    '    x64    REG_DWORD\t0x2\n',
    'ERROR: The system was unable to find',
    '',
    '    x64    REG_SZ    0x1',
    '    x64    REG_DWORD    1',
    '    x64    REG_DWORD0x1',
    '    x64    REG_DWORD    0x',
    '    a    REG_DWORD    0x1\r\n    b    REG_DWORD    0x2\r\n',
    '    x64    REG_DWORD    0x00000001 (1)\r\n'
  ].map((stdout) =>
    vec('parseRegQueryDword', { stdout }, () => parseRegQueryDword(stdout))
  )
]

// ----- the Wine Graphics driver helpers ---------------------------------------------------------

const DRIVERS = 'HKEY_CURRENT_USER\\Software\\Wine\\Drivers'

const GRAPHICS: Vector[] = [
  vec('buildWineGraphicsQueryParts', {}, () => buildWineGraphicsQueryParts()),
  vec('buildWineGraphicsDeleteParts', {}, () => buildWineGraphicsDeleteParts()),
  ...['null', 'mac', 'x11', '', 'mac,x11', 'with space', '\u00e9', 'a&b|c'].map(
    (value) =>
      vec('buildWineGraphicsSetParts', { value }, () =>
        buildWineGraphicsSetParts(value)
      )
  ),
  ...FORBIDDEN.map((c) =>
    vec('buildWineGraphicsSetParts', { value: `a${c}` }, () =>
      buildWineGraphicsSetParts(`a${c}`)
    )
  ),
  vec('buildWineGraphicsSetParts', { value: '"' }, () =>
    buildWineGraphicsSetParts('"')
  ),
  ...[
    `${DRIVERS}\r\n    Graphics    REG_SZ    mac\r\n`,
    `${DRIVERS}\r\n    Graphics    REG_SZ    \r\n`,
    `${DRIVERS}\r\n    Graphics    REG_SZ\r\n`,
    `${DRIVERS}\r\n    Graphics    REG_SZ`,
    '    graphics    reg_sz    x11\r\n',
    `${DRIVERS}\r\n`,
    '    Other    REG_SZ    mac\r\n',
    '',
    `${DRIVERS}\n    Graphics\tREG_SZ\tmac,x11  \n`,
    `${DRIVERS}\r\n    Graphics    REG_DWORD    0x1\r\n`,
    '    MyGraphics    REG_SZ    mac\r\n',
    'Graphics    REG_SZ    first\r\n    Graphics    REG_SZ    second\r\n',
    `${DRIVERS}\r\n    Other    REG_SZ    a\r\n    Graphics    REG_SZ    late\r\n`,
    '    Graphics    REG_SZ    with  inner   spaces  \r\n',
    '    Graphics    REG_SZ    \u00e9t\u00e9\r\n'
  ].map((stdout) =>
    vec('parseRegQueryGraphics', { stdout }, () =>
      parseRegQueryGraphics(stdout)
    )
  )
]

// ----- isRedistSuccessExit ----------------------------------------------------------------------

const EXIT_CODES: (number | null)[] = [
  0,
  3010,
  1638,
  1,
  -1,
  259,
  1641,
  3011,
  247,
  null
]

const SUCCESS_EXIT: Vector[] = KINDS.flatMap((kind) =>
  EXIT_CODES.map((code) =>
    vec('isRedistSuccessExit', { kind, code }, () =>
      isRedistSuccessExit(kind, code ?? undefined)
    )
  )
)

// ----- normaliseSharedRedistOptIn ---------------------------------------------------------------

const OPT_INS: unknown[] = [
  ['229007', 229004, 'abc', '229007', null],
  ['229007', '229004'],
  ['1', '1', '2', '1'],
  [],
  [''],
  ['0'],
  ['007', '7'],
  ['\u0661\u0662\u0663'],
  [' 1'],
  ['1 '],
  ['1\n'],
  ['-1'],
  ['1.5'],
  ['1e3'],
  ['99999999999999999999'],
  [['1'], { a: 1 }, true, 1],
  undefined,
  null,
  '229007',
  229007,
  { 0: '1', length: 1 }
]

const OPT_IN: Vector[] = OPT_INS.map((value) =>
  vec('normaliseSharedRedistOptIn', { value }, () =>
    normaliseSharedRedistOptIn(value)
  )
)

// ----- sharedRedistLedgerKey --------------------------------------------------------------------

const LEDGER_KEYS: {
  hasRunKey: string | null
  name: string
  depotId: string
}[] = [
  { hasRunKey: 'HKEY\\A', name: 'X64 1.0', depotId: '1' },
  { hasRunKey: null, name: 'N', depotId: '229004' },
  { hasRunKey: null, name: 'N', depotId: '229007' },
  { hasRunKey: 'K', name: 'N', depotId: '1' },
  { hasRunKey: 'K', name: 'N', depotId: '2' },
  { hasRunKey: 'a|b', name: 'c', depotId: '1' },
  { hasRunKey: 'a', name: 'b|c', depotId: '1' },
  { hasRunKey: '', name: '1|n', depotId: '9' },
  { hasRunKey: null, name: 'n', depotId: '1' },
  { hasRunKey: 'a%7Cb', name: 'c', depotId: '1' },
  { hasRunKey: 'a%b', name: 'c%d', depotId: '1%2' },
  { hasRunKey: null, name: 'a|b', depotId: 'c|d' },
  { hasRunKey: '', name: '', depotId: '' },
  { hasRunKey: null, name: '', depotId: '' },
  { hasRunKey: 'UPPER', name: '\u00c9T\u00c9', depotId: '1' },
  { hasRunKey: 'I\u0307', name: '\u0130', depotId: '1' },
  {
    hasRunKey:
      'HKEY_LOCAL_MACHINE\\Software\\Valve\\Steam\\Apps\\CommonRedist\\vcredist\\2010',
    name: 'x86',
    depotId: '228983'
  }
]

const LEDGER_KEY: Vector[] = LEDGER_KEYS.map((input) =>
  vec('sharedRedistLedgerKey', input, () =>
    sharedRedistLedgerKey(
      input.hasRunKey ?? undefined,
      input.name,
      input.depotId
    )
  )
)

// ----- the Wine Mono helpers --------------------------------------------------------------------

const MONO_PATHS = [
  '/a b/mono/support.msi',
  '/cache/engine/share/wine/mono/wine-mono-9.4.0/support/winemono-support.msi',
  '/',
  '/x',
  '/a/b/',
  'rel/x.msi',
  '',
  'Z:/x.msi',
  '/a"b.msi',
  '/a\nb.msi',
  '/a\rb.msi',
  '/a\0b.msi',
  '/a\\b.msi',
  '/a%b&c|d.msi',
  '/unicode/\u00e9/\u4e2d.msi',
  '//double//slash.msi'
]

const SYSTEM_REGS = [
  '"x"="mono\\\\wine-mono-11.3.0"',
  'WINE REGISTRY Version 2',
  '',
  'WINE-MONO',
  'wine mono',
  'wine_mono',
  'prefix wine-mono suffix',
  '[Software\\\\Wine\\\\Mono] 1\n"RuntimeVersion"="9.4.0"',
  '\0wine-mono'
]

const MONO: Vector[] = [
  ...MONO_PATHS.map((msiUnixPath) =>
    vec('buildMonoSupportMsiParts', { msiUnixPath }, () =>
      buildMonoSupportMsiParts(msiUnixPath)
    )
  ),
  ...SYSTEM_REGS.map((systemReg) =>
    vec('systemRegHasWineMono', { systemReg }, () =>
      systemRegHasWineMono(systemReg)
    )
  )
]

// ----- the cases --------------------------------------------------------------------------------

const CASES: PureCase[] = [
  { id: 'pure--entry-applies-to-bottle', vectors: ENTRY_APPLIES },
  { id: 'pure--to-bottle-windows-path', vectors: TO_WINDOWS },
  { id: 'pure--process-command-parts-measured', vectors: BUILD_MEASURED },
  {
    id: 'pure--process-command-parts-containment',
    vectors: BUILD_CONTAINMENT
  },
  {
    id: 'pure--process-command-parts-cmd-metacharacters',
    vectors: BUILD_CMD_META
  },
  { id: 'pure--has-run-key', vectors: HAS_RUN_KEY },
  { id: 'pure--wine-graphics', vectors: GRAPHICS },
  { id: 'pure--success-exit', vectors: SUCCESS_EXIT },
  { id: 'pure--opt-in', vectors: OPT_IN },
  { id: 'pure--ledger-key', vectors: LEDGER_KEY },
  { id: 'pure--wine-mono', vectors: MONO }
]

const CASE_IDS = CASES.map((c) => c.id).sort()
const VECTOR_COUNT = CASES.reduce((n, c) => n + c.vectors.length, 0)

// ---------------------------------------------------------------------------------------------
// The runner
// ---------------------------------------------------------------------------------------------

const messageOf = (error: unknown): string =>
  error instanceof Error ? error.message : String(error)

async function runCase(def: PureCase): Promise<void> {
  await withSteamBridgeOracleProfile((p) => {
    const steps: GoldenStep[] = def.vectors.map((vector) => {
      let result: unknown
      try {
        result = vector.run()
      } catch (error) {
        result = { throws: messageOf(error) }
      }
      return recordStep(p, vector.op, vector.input, result)
    })
    writeOrCompareGolden(
      FAMILY,
      def.id,
      goldenCase(p, {
        family: FAMILY,
        case: def.id,
        tag: 'none',
        steps
      }),
      MODE
    )
  })
}

describe('steam bridge oracle: redist_pure', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await runCase(def)
  })

  it('covers every pure helper of sharedRedists.ts that has no Rust twin', () => {
    const ops = new Set(CASES.flatMap((c) => c.vectors.map((v) => v.op)))
    expect([...ops].sort()).toEqual(
      [
        'BOTTLE_WINDOWS_VERSION',
        'buildHasRunKeyAddParts',
        'buildHasRunKeyQueryParts',
        'buildMonoSupportMsiParts',
        'buildRedistProcessCommandParts',
        'buildWineGraphicsDeleteParts',
        'buildWineGraphicsQueryParts',
        'buildWineGraphicsSetParts',
        'entryAppliesToBottle',
        'isRedistSuccessExit',
        'normaliseSharedRedistOptIn',
        'parseRegQueryDword',
        'parseRegQueryGraphics',
        'sharedRedistLedgerKey',
        'systemRegHasWineMono',
        'toBottleWindowsPath'
      ].sort()
    )
    // The three helpers with Rust twins in gamelib-steaminstall are not recorded again.
    for (const twinned of [
      'classifySharedRedist',
      'declaredSharedRedistDepotIds',
      'readInstallScript'
    ]) {
      expect(ops.has(twinned)).toBe(false)
    }
  })

  it('records a hostile vector for every builder that takes text', () => {
    const hostile = (op: string, pick: (v: Vector) => boolean): void => {
      const mine = CASES.flatMap((c) => c.vectors).filter((v) => v.op === op)
      expect(mine.some(pick)).toBe(true)
    }
    const text = (v: Vector): string => JSON.stringify(v.input)
    hostile('buildRedistProcessCommandParts', (v) =>
      text(v).includes('\\u0000')
    )
    hostile('buildRedistProcessCommandParts', (v) => text(v).includes('..'))
    hostile('buildRedistProcessCommandParts', (v) => text(v).includes('&'))
    hostile('buildHasRunKeyAddParts', (v) => text(v).includes('\\"'))
    hostile('buildHasRunKeyQueryParts', (v) => text(v).includes('\\n'))
    hostile('buildWineGraphicsSetParts', (v) => text(v).includes('\\r'))
    hostile('buildMonoSupportMsiParts', (v) => text(v).includes('\\u0000'))
    hostile('toBottleWindowsPath', (v) => text(v).includes('\\n'))
  })

  it('keeps the manifest, the floors and the folder in step with the case list', () => {
    expect(VECTOR_COUNT).toBeGreaterThanOrEqual(REDIST_PURE_VECTOR_FLOOR)
    expect(VECTOR_COUNT).toBe(REDIST_PURE_VECTOR_FLOOR)
    syncManifest(FAMILY, CASE_IDS, REDIST_PURE_CASE_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, REDIST_PURE_CASE_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, REDIST_PURE_CASE_FLOOR)
  })
})
