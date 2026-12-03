/**
 * The Steam install-location oracle (Phase 90.1, D-14): the golden/install_location family.
 *
 * Drives the real TypeScript install target (`installLocation.ts`: `resolveSteamInstallTarget`,
 * `resolveSteamLibraryRoot`, `listSteamLibraryTargets`, `sanitizeInstalldir`,
 * `fallbackInstalldirFor`), the ACF reads (`acfInstalldir.ts`, `acfInstalledDepots.ts`) and the
 * bridge-bottle facts the Rust `bridge_facts` module ports (`bridgeBottle.ts`:
 * `bridgeBottleNameFor`, `isBridgeBottleReady`, `findBridgeInstallBottle`) over a fake HOME seeded
 * per platform with `libraryfolders.vdf`, `appmanifest_<id>.acf` and Steam roots, and records each
 * call as a golden the Rust location module replays. The install target is the path-safety boundary
 * (T-37-01, T-90.1-03): every unsafe installdir is pinned as a rejection, so the port cannot widen it.
 *
 * Every case runs in a fresh fake HOME (D-20). The Steam files are read through `steamfiles_*`, which
 * the harness answers from the seed; the one Rust call a case may record is the anonymous PICS read
 * (`steamcm_anon_product_info`), scripted per case. `seed.config` holds the global settings slice the
 * code reads (`defaultSteamPath`). A thrown error is recorded as `{ threw, message }`.
 * `GAMELIB_WRITE_STEAMINSTALL_GOLDEN=1` records, the default compares.
 */
import { existsSync } from 'fs'
import { join } from 'path'
import {
  fallbackInstalldirFor,
  listSteamLibraryTargets,
  resolveSteamInstallTarget,
  resolveSteamLibraryRoot,
  sanitizeInstalldir
} from 'backend/storeManagers/steam/installLocation'
import { readAcfInstalldir } from 'backend/storeManagers/steam/acfInstalldir'
import { readAcfInstalledDepots } from 'backend/storeManagers/steam/acfInstalledDepots'
import {
  bridgeBottleNameFor,
  findBridgeInstallBottle,
  isBridgeBottleReady
} from 'backend/storeManagers/steam/bridgeBottle'
import { createAnonymousPicsSource } from 'backend/storeManagers/steam/session/anonPics'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  retiredCases,
  seedFiles,
  steamInstallGoldenMode,
  syncManifest,
  withSteamInstallOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenSeed,
  type GoldenStep,
  type SteamInstallOracleOptions,
  type SteamInstallOracleProfile
} from 'backend/testUtils/steamInstallOracle/harness'

const FAMILY = 'install_location'
const MODE = steamInstallGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
export const INSTALL_LOCATION_FLOOR = 43

type Platform = NonNullable<SteamInstallOracleOptions['platform']>

/**
 * `getSteamLibraries` always puts `/usr/share/steam` first and keeps it unfiltered when
 * libraryfolders.vdf is missing; where it exists it is a real library on the recording host, so a
 * host that has it would record that machine's Steam. Refuse such a host rather than record it.
 */
const HOST_SYSTEM_STEAM = '/usr/share/steam'

// ---------------------------------------------------------------------------------------------
// Seeds
// ---------------------------------------------------------------------------------------------

/** The primary Steam root, relative to `<HOME>`, per platform (a fake layout in the profile). */
const STEAM_ROOT: Record<Platform, string> = {
  darwin: 'Library/Application Support/Steam',
  linux: '.local/share/Steam',
  win32: 'Program Files (x86)/Steam'
}

const abs = (p: SteamInstallOracleProfile, rel: string): string =>
  join(p.home, ...rel.split('/'))

/** libraryfolders.vdf listing `roots` (relative to `<HOME>`) in the shape Steam writes. */
function libraryFoldersVdf(roots: string[]): string {
  const lines = ['"libraryfolders"', '{']
  roots.forEach((root, i) => {
    lines.push(
      `\t"${i}"`,
      '\t{',
      `\t\t"path"\t\t"<HOME>/${root}"`,
      '\t\t"label"\t\t""',
      `\t\t"contentid"\t\t"${1000 + i}"`,
      '\t\t"totalsize"\t\t"0"',
      '\t\t"apps"',
      '\t\t{',
      '\t\t}',
      '\t}'
    )
  })
  lines.push('}', '')
  return lines.join('\n')
}

/** appmanifest text with an installdir (a missing installdir key when `installdir` is null). */
function acfText(
  appId: string,
  installdir: string | null,
  depots: Array<{
    id: string
    manifest: string
    size: string
    dlcappid?: string
  }> = []
): string {
  const lines = [
    '"AppState"',
    '{',
    `\t"appid"\t\t"${appId}"`,
    '\t"name"\t\t"Oracle Game"',
    '\t"StateFlags"\t\t"4"'
  ]
  if (installdir !== null) lines.push(`\t"installdir"\t\t"${installdir}"`)
  lines.push('\t"buildid"\t\t"8812345"', '\t"InstalledDepots"', '\t{')
  for (const d of depots) {
    lines.push(
      `\t\t"${d.id}"`,
      '\t\t{',
      `\t\t\t"manifest"\t\t"${d.manifest}"`,
      `\t\t\t"size"\t\t"${d.size}"`
    )
    if (d.dlcappid !== undefined) {
      lines.push(`\t\t\t"dlcappid"\t\t"${d.dlcappid}"`)
    }
    lines.push('\t\t}')
  }
  lines.push('\t}', '}', '')
  return lines.join('\n')
}

/**
 * A Steam root at `root` whose libraryfolders.vdf lists `listed` (the root first), with every
 * listed library created except those in `missing`.
 */
function seedLibraries(
  root: string,
  listed: string[],
  missing: string[] = [],
  extra: Record<string, string> = {}
): Record<string, string> {
  const files: Record<string, string> = {
    [`${root}/steamapps/libraryfolders.vdf`]: libraryFoldersVdf(listed)
  }
  for (const lib of listed) {
    if (lib === root || missing.includes(lib)) continue
    files[`${lib}/libraryfolder.vdf`] =
      '"libraryfolder"\n{\n\t"contentid"\t\t"1"\n\t"label"\t\t""\n}\n'
  }
  return { ...files, ...extra }
}

/** The global settings slice the install code reads. */
const configFor = (p: SteamInstallOracleProfile, root: string) => {
  const settings = { defaultSteamPath: abs(p, root) }
  return {
    settings,
    config: { getSettings: () => settings } as never
  }
}

/** A `steamcm_anon_product_info` reply naming an installdir (or a public-only entry). */
const picsReply = (
  appId: string,
  entry: Record<string, unknown>
): Record<string, unknown> => ({
  ok: true,
  result: { apps: { [appId]: entry } }
})

const thrown = (error: unknown) => ({
  threw: error instanceof Error ? error.constructor.name : typeof error,
  message: error instanceof Error ? error.message : String(error)
})

async function settle<T>(fn: () => Promise<T>): Promise<unknown> {
  try {
    return await fn()
  } catch (error) {
    return thrown(error)
  }
}

function settleSync<T>(fn: () => T): unknown {
  try {
    return fn()
  } catch (error) {
    return thrown(error)
  }
}

/** One resolveSteamInstallTarget step: anonymous PICS over the scripted Rust seam, no open session. */
async function stepResolveTarget(
  p: SteamInstallOracleProfile,
  root: string,
  appId: string,
  overridePath: string | undefined
): Promise<GoldenStep> {
  const { config } = configFor(p, root)
  const deps = {
    config,
    requestRustInvoke: p.requestRustInvoke,
    anonymousClient: createAnonymousPicsSource({
      requestRustInvoke: p.requestRustInvoke
    }),
    steamUser: { acquireOpenAuthenticated: () => Promise.resolve(null) }
  }
  const args = overridePath === undefined ? {} : { path: overridePath }
  const result = await settle(() =>
    resolveSteamInstallTarget(deps as never, appId, args as never)
  )
  return recordStep(
    p,
    'resolveSteamInstallTarget',
    { appId, args, openSession: null },
    result
  )
}

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

type CaseResult = { seed?: Partial<GoldenSeed>; steps: GoldenStep[] }

interface OracleCase {
  id: string
  tag: GateTag
  platform: Platform
  run(p: SteamInstallOracleProfile): Promise<CaseResult> | CaseResult
}

/** A resolveSteamInstallTarget case over the platform's primary Steam root plus `others`. */
function targetCase(
  id: string,
  platform: Platform,
  opts: {
    others?: string[]
    missing?: string[]
    files?: (root: string) => Record<string, string>
    pics?: unknown
    steps: Array<{
      appId: string
      override?: (p: SteamInstallOracleProfile) => string
    }>
    tag?: GateTag
  }
): OracleCase {
  return {
    id,
    tag: opts.tag ?? 'refresh-during-install',
    platform,
    run: async (p) => {
      const root = STEAM_ROOT[platform]
      const files = seedFiles(
        p,
        seedLibraries(
          root,
          [root, ...(opts.others ?? [])],
          opts.missing,
          opts.files?.(root)
        )
      )
      if (opts.pics !== undefined) {
        p.scriptRust('steamcm_anon_product_info', opts.pics)
      }
      const steps: GoldenStep[] = []
      for (const s of opts.steps) {
        steps.push(await stepResolveTarget(p, root, s.appId, s.override?.(p)))
      }
      return { seed: { config: configFor(p, root).settings, files }, steps }
    }
  }
}

/** A sanitizeInstalldir case: one step per candidate against the darwin primary steamapps. */
function sanitizeCase(
  id: string,
  candidates: Array<string | undefined>,
  tag: GateTag = 'refresh-during-install'
): OracleCase {
  return {
    id,
    tag,
    platform: 'darwin',
    run: (p) => {
      const steamappsDir = abs(p, `${STEAM_ROOT.darwin}/steamapps`)
      return {
        steps: candidates.map((candidate) =>
          recordStep(
            p,
            'sanitizeInstalldir',
            { candidate: candidate ?? null, appId: '440', steamappsDir },
            settleSync(() => sanitizeInstalldir(candidate, '440', steamappsDir))
          )
        )
      }
    }
  }
}

/** A readAcfInstalldir / readAcfInstalledDepots case over one seeded (or absent) ACF. */
function acfReadCase(
  id: string,
  op: 'readAcfInstalldir' | 'readAcfInstalledDepots',
  acf: string | null,
  tag: GateTag,
  appIds: string[] = ['440']
): OracleCase {
  return {
    id,
    tag,
    platform: 'darwin',
    run: async (p) => {
      const steamapps = `${STEAM_ROOT.darwin}/steamapps`
      const files = seedFiles(
        p,
        acf === null
          ? {
              [`${steamapps}/libraryfolders.vdf`]: libraryFoldersVdf([
                STEAM_ROOT.darwin
              ])
            }
          : { [`${steamapps}/appmanifest_440.acf`]: acf }
      )
      const steamappsDir = abs(p, steamapps)
      const steps: GoldenStep[] = []
      for (const appId of appIds) {
        const result =
          op === 'readAcfInstalldir'
            ? await readAcfInstalldir(p.rustDeps, steamappsDir, appId)
            : await readAcfInstalledDepots(p.rustDeps, steamappsDir, appId)
        steps.push(recordStep(p, op, { steamappsDir, appId }, result))
      }
      return { seed: { files }, steps }
    }
  }
}

const BOTTLES = 'Library/Application Support/CrossOver/Bottles'
const PER_GAME = 'GameLibSteamBridge-440'
const LEGACY = 'GameLibSteamBridge'

/** A ready bottle (cxbottle.conf), optionally holding appmanifest_440.acf under its Steam root. */
function bottleFiles(
  name: string,
  opts: { manifest: boolean; steamRoot?: string }
): Record<string, string> {
  const steamRoot = opts.steamRoot ?? 'Program Files (x86)/Steam'
  const files: Record<string, string> = {
    [`${BOTTLES}/${name}/cxbottle.conf`]: '[Bottle]\n"Template" = "win10_64"\n',
    [`${BOTTLES}/${name}/drive_c/${steamRoot}/steam.exe`]: 'MZ'
  }
  if (opts.manifest) {
    files[
      `${BOTTLES}/${name}/drive_c/${steamRoot}/steamapps/appmanifest_440.acf`
    ] = acfText('440', 'Team Fortress 2')
  }
  return files
}

function bridgeCase(
  id: string,
  files: Record<string, string>,
  appIds: string[] = ['440']
): OracleCase {
  return {
    id,
    tag: 'none',
    platform: 'darwin',
    run: (p) => {
      const seeded = seedFiles(p, files)
      const paths = { userHome: p.home }
      const steps: GoldenStep[] = []
      for (const appId of appIds) {
        steps.push(
          recordStep(
            p,
            'findBridgeInstallBottle',
            { userHome: p.home, appId },
            findBridgeInstallBottle(paths, appId)
          )
        )
      }
      return { seed: { files: seeded }, steps }
    }
  }
}

const SECOND = 'SteamLibrary2'
const THIRD = 'Games/SteamLibrary3'

const CASES: readonly OracleCase[] = [
  // ── resolveSteamInstallTarget ────────────────────────────────────────────────────────────
  targetCase('install_location--target-primary-from-pics', 'darwin', {
    pics: picsReply('440', {
      appinfo: { config: { installdir: 'Team Fortress 2' } }
    }),
    steps: [{ appId: '440' }]
  }),
  targetCase('install_location--target-override-second-library', 'linux', {
    others: [SECOND],
    pics: picsReply('440', {
      appinfo: { config: { installdir: 'Team Fortress 2' } }
    }),
    steps: [{ appId: '440', override: (p) => abs(p, SECOND) }]
  }),
  targetCase('install_location--target-override-each-library', 'darwin', {
    others: [SECOND, THIRD],
    pics: picsReply('440', {
      appinfo: { config: { installdir: 'Team Fortress 2' } }
    }),
    steps: [
      { appId: '440', override: (p) => abs(p, STEAM_ROOT.darwin) },
      { appId: '440', override: (p) => abs(p, SECOND) },
      // A relative-segment spelling of a registered library resolves to it.
      {
        appId: '440',
        override: (p) => `${abs(p, 'Games')}/x/../SteamLibrary3/`
      },
      { appId: '440', override: () => '   ' }
    ]
  }),
  targetCase(
    'install_location--target-override-unregistered-falls-back',
    'win32',
    {
      others: [SECOND],
      pics: picsReply('440', {
        appinfo: { config: { installdir: 'Team Fortress 2' } }
      }),
      steps: [{ appId: '440', override: (p) => abs(p, 'NotALibrary') }]
    }
  ),
  targetCase('install_location--target-installdir-from-acf', 'darwin', {
    // The ACF wins over PICS and no PICS read is made (nothing is scripted).
    files: (root) => ({
      [`${root}/steamapps/appmanifest_257350.acf`]: acfText(
        '257350',
        'app_257350'
      )
    }),
    steps: [{ appId: '257350' }]
  }),
  targetCase(
    'install_location--target-installdir-from-acf-blank-uses-pics',
    'linux',
    {
      files: (root) => ({
        [`${root}/steamapps/appmanifest_440.acf`]: acfText('440', '   ')
      }),
      pics: picsReply('440', {
        appinfo: { config: { installdir: 'Team Fortress 2' } }
      }),
      steps: [{ appId: '440' }]
    }
  ),
  targetCase('install_location--target-fallback-public-only', 'darwin', {
    pics: picsReply('440', {
      missingToken: true,
      appinfo: { common: { name: 'TF2' } }
    }),
    steps: [{ appId: '440' }]
  }),
  targetCase('install_location--target-fallback-pics-blank', 'win32', {
    pics: picsReply('440', { appinfo: { config: { installdir: '' } } }),
    steps: [{ appId: '440' }]
  }),
  targetCase('install_location--target-fallback-pics-rejects', 'linux', {
    pics: () => {
      throw new Error('steamcm: anon product info timed out')
    },
    steps: [{ appId: '440' }]
  }),
  targetCase('install_location--target-non-numeric-appid', 'darwin', {
    // No PICS read for a non-numeric id; the fallback strips every unsafe character.
    steps: [{ appId: '../4 4.0' }]
  }),
  targetCase('install_location--target-unsafe-from-pics', 'darwin', {
    pics: picsReply('440', {
      appinfo: { config: { installdir: '../../etc' } }
    }),
    steps: [{ appId: '440' }]
  }),
  targetCase('install_location--target-unsafe-from-acf', 'win32', {
    files: (root) => ({
      [`${root}/steamapps/appmanifest_440.acf`]: acfText('440', '..')
    }),
    steps: [{ appId: '440' }]
  }),
  targetCase('install_location--target-no-registered-library', 'linux', {
    // libraryfolders.vdf lists only folders that do not exist: no library at all.
    missing: [SECOND],
    others: [SECOND],
    files: (root) => ({
      [`${root}/steamapps/libraryfolders.vdf`]: libraryFoldersVdf([SECOND])
    }),
    steps: [{ appId: '440' }]
  }),
  {
    id: 'install_location--target-missing-libraryfolders',
    tag: 'refresh-during-install',
    platform: 'darwin',
    run: async (p) => {
      // No libraryfolders.vdf: the library list is the unfiltered system path alone.
      p.scriptRust(
        'steamcm_anon_product_info',
        picsReply('440', {
          appinfo: { config: { installdir: 'Team Fortress 2' } }
        })
      )
      const root = STEAM_ROOT.darwin
      return {
        seed: { config: configFor(p, root).settings },
        steps: [await stepResolveTarget(p, root, '440', undefined)]
      }
    }
  },
  // ── sanitizeInstalldir and fallbackInstalldirFor ─────────────────────────────────────────
  sanitizeCase('install_location--sanitize-unsafe-traversal', [
    '..',
    '../../etc',
    'a/../..'
  ]),
  sanitizeCase('install_location--sanitize-unsafe-absolute', [
    '/etc/passwd',
    '/'
  ]),
  sanitizeCase('install_location--sanitize-unsafe-drive-qualified', [
    'C:\\Games',
    'C:foo',
    'D:'
  ]),
  sanitizeCase('install_location--sanitize-unsafe-separator', [
    'foo/bar',
    'foo\\bar'
  ]),
  sanitizeCase('install_location--sanitize-unsafe-dot-control-quote', [
    '.hidden',
    'trailing.',
    'a"b',
    'Foo\nbar',
    'nul\u0000byte',
    'del\u007fchar'
  ]),
  sanitizeCase('install_location--sanitize-empty-falls-back', [
    undefined,
    '',
    '   '
  ]),
  sanitizeCase(
    'install_location--sanitize-reserved-windows-name',
    ['CON', 'nul', 'COM1', 'LPT1.txt'],
    'none'
  ),
  sanitizeCase('install_location--sanitize-safe-names', [
    "Sid Meier's Civilization V",
    "Len's Island",
    'Half-Life 2',
    'Foo & Bar (2)',
    'Ünïcödé Gäme',
    'a..b'
  ]),
  {
    id: 'install_location--fallback-installdir-for',
    tag: 'refresh-during-install',
    platform: 'darwin',
    run: (p) => ({
      steps: ['440', 'abc', '../x', '', 'a.b/c\\d'].map((appId) =>
        recordStep(
          p,
          'fallbackInstalldirFor',
          { appId },
          fallbackInstalldirFor(appId)
        )
      )
    })
  },
  // ── resolveSteamLibraryRoot and listSteamLibraryTargets ──────────────────────────────────
  {
    id: 'install_location--library-root',
    tag: 'mac-steam-managed',
    platform: 'darwin',
    run: async (p) => {
      const root = STEAM_ROOT.darwin
      const files = seedFiles(p, seedLibraries(root, [root, SECOND]))
      const { config, settings } = configFor(p, root)
      const deps = { config, requestRustInvoke: p.requestRustInvoke }
      const steps: GoldenStep[] = []
      for (const override of [
        undefined,
        '',
        abs(p, SECOND),
        abs(p, 'Elsewhere')
      ]) {
        steps.push(
          recordStep(
            p,
            'resolveSteamLibraryRoot',
            { overridePath: override ?? null },
            await resolveSteamLibraryRoot(deps, override)
          )
        )
      }
      return { seed: { config: settings, files }, steps }
    }
  },
  ...(
    [
      ['install_location--library-targets-one', 'darwin', [], []],
      [
        'install_location--library-targets-several',
        'linux',
        [SECOND, THIRD],
        []
      ],
      [
        'install_location--library-targets-missing-folder',
        'win32',
        [SECOND, THIRD],
        [SECOND]
      ]
    ] as Array<[string, Platform, string[], string[]]>
  ).map(
    ([id, platform, others, missing]): OracleCase => ({
      id,
      tag: 'refresh-during-install',
      platform,
      run: async (p) => {
        const root = STEAM_ROOT[platform]
        const files = seedFiles(
          p,
          seedLibraries(root, [root, ...others], missing)
        )
        const { config, settings } = configFor(p, root)
        return {
          seed: { config: settings, files },
          steps: [
            recordStep(
              p,
              'listSteamLibraryTargets',
              null,
              await listSteamLibraryTargets({
                config,
                requestRustInvoke: p.requestRustInvoke
              })
            )
          ]
        }
      }
    })
  ),
  {
    id: 'install_location--library-targets-quoted-steam-path',
    tag: 'refresh-during-install',
    platform: 'linux',
    run: async (p) => {
      // A defaultSteamPath carrying single quotes reads the same libraries with the quotes removed.
      const root = STEAM_ROOT.linux
      const files = seedFiles(p, seedLibraries(root, [root, SECOND]))
      const settings = { defaultSteamPath: `'${abs(p, root)}'` }
      return {
        seed: { config: settings, files },
        steps: [
          recordStep(
            p,
            'listSteamLibraryTargets',
            null,
            await listSteamLibraryTargets({
              config: { getSettings: () => settings } as never,
              requestRustInvoke: p.requestRustInvoke
            })
          )
        ]
      }
    }
  },
  // ── ACF reads ────────────────────────────────────────────────────────────────────────────
  acfReadCase(
    'install_location--acf-installdir-present',
    'readAcfInstalldir',
    acfText('440', "Len's Island"),
    'crash-boot-reconcile'
  ),
  acfReadCase(
    'install_location--acf-installdir-absent',
    'readAcfInstalldir',
    null,
    'crash-boot-reconcile'
  ),
  acfReadCase(
    'install_location--acf-installdir-malformed',
    'readAcfInstalldir',
    // Not an AppState document, then (second app id) no file at all beside it.
    '"NotAppState"\n{\n\t"installdir"\t\t"Team Fortress 2"\n}\n',
    'crash-boot-reconcile',
    ['440', '441']
  ),
  acfReadCase(
    'install_location--acf-installdir-blank',
    'readAcfInstalldir',
    acfText('440', '  '),
    'crash-boot-reconcile'
  ),
  acfReadCase(
    'install_location--acf-installed-depots-present',
    'readAcfInstalledDepots',
    acfText('440', 'Team Fortress 2', [
      { id: '441', manifest: '7546319473850542109', size: '15832104822' },
      {
        id: '442',
        manifest: '1234567890123456789',
        size: 'n/a',
        dlcappid: '0'
      },
      { id: '443', manifest: 'not-a-gid', size: '1' },
      { id: '444', manifest: '9223372036854775807', size: '2', dlcappid: '445' }
    ]),
    'update-badge',
    ['440', 'abc']
  ),
  acfReadCase(
    'install_location--acf-installed-depots-absent',
    'readAcfInstalledDepots',
    null,
    'update-badge'
  ),
  acfReadCase(
    'install_location--acf-installed-depots-malformed',
    'readAcfInstalledDepots',
    '"NotAppState"\n{\n\t"buildid"\t\t"1"\n}\n',
    'update-badge'
  ),
  // ── Bridge-bottle facts (A5: pure file-system facts) ─────────────────────────────────────
  {
    id: 'install_location--bridge-bottle-name-for',
    tag: 'none',
    platform: 'darwin',
    run: (p) => ({
      steps: ['440', '0', 'abc', '', '44 0', '../440'].map((appId) =>
        recordStep(
          p,
          'bridgeBottleNameFor',
          { appId },
          bridgeBottleNameFor(appId)
        )
      )
    })
  },
  {
    id: 'install_location--bridge-bottle-ready',
    tag: 'none',
    platform: 'darwin',
    run: (p) => {
      const files = seedFiles(p, {
        [`${BOTTLES}/${PER_GAME}/cxbottle.conf`]: '[Bottle]\n',
        // A bottle folder without cxbottle.conf is not ready.
        [`${BOTTLES}/GameLibSteamBridge-441/drive_c/.keep`]: ''
      })
      const paths = { userHome: p.home }
      return {
        seed: { files },
        steps: [
          PER_GAME,
          'GameLibSteamBridge-441',
          LEGACY,
          '../Bottles/x',
          ' GameLibSteamBridge-440'
        ].map((bottleName) =>
          recordStep(
            p,
            'isBridgeBottleReady',
            { userHome: p.home, bottleName },
            isBridgeBottleReady(paths, bottleName)
          )
        )
      }
    }
  },
  bridgeCase('install_location--bridge-find-per-game-with-manifest', {
    ...bottleFiles(PER_GAME, { manifest: true }),
    ...bottleFiles(LEGACY, { manifest: true })
  }),
  bridgeCase('install_location--bridge-find-per-game-without-manifest', {
    // The per-game bottle is ready but empty (a failed reinstall); the legacy bottle holds the game.
    ...bottleFiles(PER_GAME, { manifest: false }),
    ...bottleFiles(LEGACY, { manifest: true })
  }),
  bridgeCase(
    'install_location--bridge-find-per-game-without-manifest-no-legacy',
    {
      ...bottleFiles(PER_GAME, { manifest: false })
    }
  ),
  bridgeCase('install_location--bridge-find-legacy-shared', {
    ...bottleFiles(LEGACY, { manifest: true })
  }),
  bridgeCase('install_location--bridge-find-program-files-layout', {
    // Steam under drive_c/Program Files/Steam (no x86 folder).
    ...bottleFiles(PER_GAME, {
      manifest: true,
      steamRoot: 'Program Files/Steam'
    })
  }),
  bridgeCase('install_location--bridge-find-no-bottle', {}, ['440', 'abc'])
]

const CASE_IDS = CASES.map((c) => c.id)

describe('steam install oracle: install_location', () => {
  const retired = retiredCases(FAMILY, [], MODE)

  beforeAll(() => {
    if (existsSync(HOST_SYSTEM_STEAM)) {
      throw new Error(
        `${HOST_SYSTEM_STEAM} exists on this host: getSteamLibraries would read the host's Steam, so this family cannot be recorded or compared here`
      )
    }
  })

  it.each(CASES.filter((c) => !retired.has(c.id)).map((c) => [c.id, c]))(
    '%s',
    async (_id, c) => {
      await withSteamInstallOracleProfile(
        async (p) => {
          const { seed, steps } = await c.run(p)
          for (const step of steps) {
            for (const call of step.rust) {
              expect(call.channel).toBe('steamcm_anon_product_info')
            }
          }
          writeOrCompareGolden(
            FAMILY,
            c.id,
            goldenCase(p, {
              family: FAMILY,
              case: c.id,
              tag: c.tag,
              seed,
              steps
            }),
            MODE
          )
        },
        { platform: c.platform }
      )
    }
  )

  it('records every platform', () => {
    expect(new Set(CASES.map((c) => c.platform))).toEqual(
      new Set(['darwin', 'linux', 'win32'])
    )
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, INSTALL_LOCATION_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, INSTALL_LOCATION_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, INSTALL_LOCATION_FLOOR)
  })
})
