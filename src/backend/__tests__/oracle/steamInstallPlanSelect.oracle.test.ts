/**
 * The Steam install plan-selection oracle (Phase 90.1, D-14): the golden/plan_select family.
 *
 * Drives the real TypeScript depot selection (`depot/select.ts`), the branch depot list
 * (`depot/plan.ts` `collectBranchDepotList`), the beta branch (`depot/betaBranch.ts`), update
 * retirement (`depotRust/retire.ts`) and the raw appinfo depot order (`depot/appinfoOrder.ts`), and
 * records each call's input and result as a golden the Rust selector (90.1-09) replays. Selection is
 * pure but order-sensitive: a JavaScript object enumerates integer-like keys in ascending numeric
 * order, while a `serde_json::Value` map sorts them as strings (90.1-RESEARCH Headline 8, Pitfall 2),
 * so the order cases use depot ids `7`, `45` and `123` and record the order the TS returns.
 *
 * Every case runs in a fresh fake HOME (D-20) and no case calls Rust: each step's `rust` is `[]`
 * (the ACF and localconfig reads go through `steamfiles_*`, which the harness answers from the
 * seeded files). Sets and Maps are recorded as arrays in the order the TS iterates them.
 * `GAMELIB_WRITE_STEAMINSTALL_GOLDEN=1` records, the default compares.
 */
import { join } from 'path'
import {
  branchManifestGid,
  dlcAppIds,
  listOptInDlc,
  optInDlcOfInstalledDepots,
  selectAllDepots,
  selectDepots,
  type DepotSelectOpts,
  type OwnedSets,
  type SteamAppInfo
} from 'backend/storeManagers/steam/depot/select'
import { collectBranchDepotList } from 'backend/storeManagers/steam/depot/plan'
import {
  chooseInstallBranch,
  resolveUserBetaKey
} from 'backend/storeManagers/steam/depot/betaBranch'
import { createAppinfoOrder } from 'backend/storeManagers/steam/depot/appinfoOrder'
import { decideRetirement } from 'backend/storeManagers/steam/depotRust/retire'
import { readAcfInstalledDepots } from 'backend/storeManagers/steam/acfInstalledDepots'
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
  type SteamInstallOracleProfile
} from 'backend/testUtils/steamInstallOracle/harness'

const FAMILY = 'plan_select'
const MODE = steamInstallGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
export const PLAN_SELECT_FLOOR = 44

// ---------------------------------------------------------------------------------------------
// Plain, JSON-shaped inputs (the golden records these; the Rust replay rebuilds its sets from them)
// ---------------------------------------------------------------------------------------------

interface OwnedInput {
  apps: number[]
  depots: number[]
}

interface OptsInput {
  os: string
  arch?: string
  language?: string
  branch?: string
  enabledOptInDlc?: string[]
}

const toOwned = (o: OwnedInput): OwnedSets => ({
  apps: new Set(o.apps),
  depots: new Set(o.depots)
})

const toOpts = (o: OptsInput): DepotSelectOpts => ({
  os: o.os,
  ...(o.arch !== undefined ? { arch: o.arch } : {}),
  ...(o.language !== undefined ? { language: o.language } : {}),
  ...(o.branch !== undefined ? { branch: o.branch } : {}),
  ...(o.enabledOptInDlc !== undefined
    ? { enabledOptInDlc: new Set(o.enabledOptInDlc) }
    : {})
})

interface SelectAllInput {
  appinfo: SteamAppInfo
  /** The raw VDF depot order the steamcm product-info result carries beside the appinfo. */
  depotOrder?: string[]
  dlcInfos: Record<string, SteamAppInfo> | null
  owned: OwnedInput
  opts: OptsInput
  baseAppId: string
}

function stepSelectAll(
  p: SteamInstallOracleProfile,
  input: SelectAllInput
): GoldenStep {
  const result = selectAllDepots(
    input.appinfo,
    input.dlcInfos ?? undefined,
    toOwned(input.owned),
    toOpts(input.opts),
    input.baseAppId
  )
  return recordStep(p, 'selectAllDepots', input, result)
}

interface SelectInput {
  appinfo: SteamAppInfo
  depotOrder?: string[]
  owned: OwnedInput
  opts: OptsInput
  ownerAppId: string
  disabledOptInDlc: string[]
}

function stepSelect(
  p: SteamInstallOracleProfile,
  input: SelectInput
): GoldenStep {
  const result = selectDepots(
    input.appinfo,
    toOwned(input.owned),
    toOpts(input.opts),
    input.ownerAppId,
    new Set(input.disabledOptInDlc)
  )
  return recordStep(p, 'selectDepots', input, result)
}

/** A depot with one public manifest. */
const depot = (
  gid: string,
  size: number,
  extra: Record<string, unknown> = {}
): Record<string, unknown> => ({
  manifests: { public: { gid, size } },
  ...extra
})

/** A 19-digit synthetic manifest gid (above Number.MAX_SAFE_INTEGER, so a Number would lose it). */
const gid = (n: number): string => `9${String(n).padStart(18, '0')}`

/** An app with the given depots (keys written in the given order) and an optional public branch. */
const app = (
  depots: Array<[string, Record<string, unknown>]>,
  extra: Record<string, unknown> = {}
): SteamAppInfo => {
  const out: Record<string, unknown> = {}
  for (const [id, d] of depots) out[id] = d
  return { depots: out, ...extra } as SteamAppInfo
}

/** The depot ids an `app()` holds, as the owned-package depot set. */
const ownedAll = (...ids: number[]): OwnedInput => ({
  apps: [100],
  depots: ids
})

// ---------------------------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------------------------

const OSLIST_APP = (): SteamAppInfo =>
  app([
    ['201', depot(gid(201), 201, { config: { oslist: 'windows' } })],
    ['202', depot(gid(202), 202, { config: { oslist: 'macos' } })],
    ['203', depot(gid(203), 203, { config: { oslist: 'linux' } })],
    ['204', depot(gid(204), 204, { config: { oslist: 'windows,macos' } })],
    ['205', depot(gid(205), 205)]
  ])

const OSARCH_APP = (): SteamAppInfo =>
  app([
    ['211', depot(gid(211), 211, { config: { osarch: '32' } })],
    ['212', depot(gid(212), 212, { config: { osarch: '64' } })],
    ['213', depot(gid(213), 213)]
  ])

const LANGUAGE_APP = (): SteamAppInfo =>
  app([
    ['221', depot(gid(221), 221, { config: { language: 'english' } })],
    ['222', depot(gid(222), 222, { config: { language: 'german' } })],
    ['223', depot(gid(223), 223, { config: { language: '' } })],
    ['224', depot(gid(224), 224)]
  ])

/** Base 100 with an opt-in DLC 500 (Soundtrack, its depot 501 declared in the base app), a
 *  non-opt-in DLC 600 (depot 601) and an ordinary depot 502. */
const OPT_IN_APP = (): SteamAppInfo =>
  app([
    ['501', depot(gid(501), 5010, { config: { optionaldlc: '500' } })],
    ['502', depot(gid(502), 5020)],
    ['601', depot(gid(601), 6010, { config: { optionaldlc: '600' } })]
  ])

const OPT_IN_DLCS = (): Record<string, SteamAppInfo> => ({
  '500': {
    common: { name: 'Soundtrack' },
    extended: { optionaldlc: '1' },
    depots: {}
  },
  '600': { common: { name: 'Expansion' }, depots: {} }
})

const OPT_IN_OWNED: OwnedInput = {
  apps: [100, 500, 600],
  depots: [501, 502, 601]
}

const STEAMAPPS = 'Library/Application Support/Steam/steamapps'
const STEAM_ID64 = '76561197995867096'
const ACCOUNT_ID = '35601368'

/** An ACF with an optional BetaKey and installed depots, in the shape Steam writes. */
function acfText(
  appId: string,
  opts: {
    betaKey?: string
    depots?: Array<{ id: string; manifest: string; size: string }>
  } = {}
): string {
  const lines = [
    '"AppState"',
    '{',
    `\t"appid"\t\t"${appId}"`,
    '\t"name"\t\t"Oracle Game"',
    '\t"StateFlags"\t\t"4"',
    '\t"installdir"\t\t"Oracle Game"',
    '\t"buildid"\t\t"100"',
    '\t"InstalledDepots"',
    '\t{'
  ]
  for (const d of opts.depots ?? []) {
    lines.push(
      `\t\t"${d.id}"`,
      '\t\t{',
      `\t\t\t"manifest"\t\t"${d.manifest}"`,
      `\t\t\t"size"\t\t"${d.size}"`,
      '\t\t}'
    )
  }
  lines.push('\t}', '\t"UserConfig"', '\t{', '\t\t"language"\t\t"english"')
  if (opts.betaKey !== undefined) {
    lines.push(`\t\t"BetaKey"\t\t"${opts.betaKey}"`)
  }
  lines.push('\t}', '}', '')
  return lines.join('\n')
}

/** localconfig.vdf with one UserAppConfig entry: a hex binary-KeyValues blob carrying BetaKey. */
function localConfigText(appId: string, betaKey: string): string {
  const blob = Buffer.concat([
    Buffer.from([0x00]),
    Buffer.from('UserConfig\0'),
    Buffer.from([0x01]),
    Buffer.from('language\0english\0'),
    Buffer.from([0x01]),
    Buffer.from(`BetaKey\0${betaKey}\0`),
    Buffer.from([0x08, 0x08])
  ]).toString('hex')
  return [
    '"UserLocalConfigStore"',
    '{',
    '\t"UserAppConfig"',
    '\t{',
    `\t\t"${appId}"\t\t"${blob}"`,
    '\t}',
    '}',
    ''
  ].join('\n')
}

async function stepResolveBetaKey(
  p: SteamInstallOracleProfile,
  appId: string,
  withIdentity: boolean
): Promise<GoldenStep> {
  const args = {
    appId,
    steamappsDir: join(p.home, ...STEAMAPPS.split('/')),
    ...(withIdentity
      ? {
          steamRoot: join(p.home, 'Library', 'Application Support', 'Steam'),
          steamId64: STEAM_ID64
        }
      : {})
  }
  const result = await resolveUserBetaKey(p.rustDeps, args)
  return recordStep(p, 'resolveUserBetaKey', args, result)
}

interface RetireInput {
  appId: string
  /** `oldGidByDepot` as [depotId, gid] pairs, in Map order. */
  oldGidByDepot: Array<[string, string]>
  refs: {
    depots: Array<{ depotId: string }>
    skippedDepots: string[]
    branchDepotIds: string[]
    fetchedDlcAppIds: string[]
    branchDepotListComplete: boolean
  }
  /** `acfDlcOwner` as [depotId, dlcAppId] pairs. */
  acfDlcOwner: Array<[string, string]>
  disabledOptInDepots?: Array<{ depotId: string; ownerAppId: string }>
}

function stepRetire(
  p: SteamInstallOracleProfile,
  input: RetireInput
): GoldenStep {
  const result = decideRetirement({
    appId: input.appId,
    oldGidByDepot: new Map(input.oldGidByDepot),
    refs: input.refs as never,
    acfDlcOwner: new Map(input.acfDlcOwner),
    ...(input.disabledOptInDepots
      ? { disabledOptInDepots: input.disabledOptInDepots }
      : {})
  })
  return recordStep(p, 'decideRetirement', input, result)
}

/** The refs of a complete branch list where depot 11 is selected (a base for each retire case). */
const RETIRE_REFS = (over: Partial<RetireInput['refs']> = {}) => ({
  depots: [{ depotId: '11' }],
  skippedDepots: [],
  branchDepotIds: ['11'],
  fetchedDlcAppIds: [],
  branchDepotListComplete: true,
  ...over
})

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

type CaseResult = { seed?: Partial<GoldenSeed>; steps: GoldenStep[] }

interface OracleCase {
  id: string
  tag: GateTag
  run(p: SteamInstallOracleProfile): Promise<CaseResult> | CaseResult
}

/** One selectAllDepots step over a base app with no DLC infos. */
const selectCase = (
  id: string,
  appinfo: () => SteamAppInfo,
  owned: OwnedInput,
  opts: OptsInput,
  tag: GateTag = 'refresh-during-install'
): OracleCase => ({
  id,
  tag,
  run: (p) => ({
    steps: [
      stepSelectAll(p, {
        appinfo: appinfo(),
        dlcInfos: null,
        owned,
        opts,
        baseAppId: '100'
      })
    ]
  })
})

const CASES: readonly OracleCase[] = [
  {
    id: 'plan_select--base-depots-numeric-order',
    tag: 'refresh-during-install',
    run: (p) => {
      // Written 123, 7, 45: the raw VDF order the steamcm result carries as `depotOrder`. A JS object
      // enumerates the integer-like keys as 7, 45, 123, and that is the order the TS selects in.
      const depots: Record<string, unknown> = {}
      depots['123'] = depot('1230000000000000001', 3000)
      depots['7'] = depot('7000000000000000001', 1000)
      depots['45'] = depot('4500000000000000001', 2000)
      depots.branches = { public: { buildid: '100' } }
      return {
        steps: [
          stepSelectAll(p, {
            appinfo: { depots } as SteamAppInfo,
            depotOrder: ['123', '7', '45'],
            dlcInfos: null,
            owned: { apps: [100], depots: [7, 45, 123] },
            opts: { os: 'windows' },
            baseAppId: '100'
          })
        ]
      }
    }
  },
  {
    id: 'plan_select--select-depots-numeric-order',
    tag: 'refresh-during-install',
    run: (p) => ({
      steps: [
        stepSelect(p, {
          appinfo: app([
            ['123', depot(gid(123), 3)],
            ['7', depot(gid(7), 1)],
            ['45', depot(gid(45), 2)]
          ]),
          depotOrder: ['123', '7', '45'],
          owned: ownedAll(7, 45, 123),
          opts: { os: 'windows' },
          ownerAppId: '100',
          disabledOptInDlc: []
        })
      ]
    })
  },
  {
    id: 'plan_select--appinfo-order-raw',
    tag: 'refresh-during-install',
    run: async (p) => {
      // The raw VDF order survives only through `depotOrder`; numbers become strings, and an
      // order with a non-numeric id is not recorded at all.
      const order = createAppinfoOrder()
      const result = {
        apps: {
          '100': {
            appinfo: app([
              ['123', depot(gid(123), 3)],
              ['7', depot(gid(7), 1)],
              ['45', depot(gid(45), 2)]
            ]),
            depotOrder: ['123', '7', '45']
          },
          '200': { appinfo: {}, depotOrder: [45, 7] },
          '300': { appinfo: {}, depotOrder: ['7', 'branches'] }
        }
      }
      await order.withAppInfoOrderCapture({}, () => Promise.resolve(result))
      const steps = [recordStep(p, 'withAppInfoOrderCapture', result, null)]
      for (const appId of ['100', '200', '300', '400']) {
        steps.push(
          recordStep(
            p,
            'getAppInfoDepotOrder',
            { appId },
            order.getAppInfoDepotOrder(appId)
          )
        )
      }
      return { steps }
    }
  },
  selectCase(
    'plan_select--oslist-windows',
    OSLIST_APP,
    ownedAll(201, 202, 203, 204, 205),
    { os: 'windows' }
  ),
  selectCase(
    'plan_select--oslist-macos',
    OSLIST_APP,
    ownedAll(201, 202, 203, 204, 205),
    { os: 'macos' }
  ),
  selectCase(
    'plan_select--oslist-linux',
    OSLIST_APP,
    ownedAll(201, 202, 203, 204, 205),
    { os: 'linux' }
  ),
  selectCase(
    'plan_select--osarch-64-default',
    OSARCH_APP,
    ownedAll(211, 212, 213),
    { os: 'windows' }
  ),
  selectCase('plan_select--osarch-32', OSARCH_APP, ownedAll(211, 212, 213), {
    os: 'windows',
    arch: '32'
  }),
  selectCase(
    'plan_select--language-english-default',
    LANGUAGE_APP,
    ownedAll(221, 222, 223, 224),
    { os: 'windows' }
  ),
  selectCase(
    'plan_select--language-german',
    LANGUAGE_APP,
    ownedAll(221, 222, 223, 224),
    { os: 'windows', language: 'german' }
  ),
  selectCase(
    'plan_select--realm',
    () =>
      app([
        ['231', depot(gid(231), 231, { config: { realm: 'steamchina' } })],
        ['232', depot(gid(232), 232, { config: { realm: 'steamglobal' } })],
        [
          '233',
          depot(gid(233), 233, { config: { realm: 'steamglobal,steamchina' } })
        ],
        ['234', depot(gid(234), 234)]
      ]),
    ownedAll(231, 232, 233, 234),
    { os: 'windows' }
  ),
  selectCase(
    'plan_select--steamdeck',
    () =>
      app([
        ['241', depot(gid(241), 241, { config: { steamdeck: '1' } })],
        ['242', depot(gid(242), 242, { config: { steamdeck: 1 } })],
        ['243', depot(gid(243), 243, { config: { steamdeck: '0' } })],
        ['244', depot(gid(244), 244)]
      ]),
    ownedAll(241, 242, 243, 244),
    { os: 'windows' }
  ),
  selectCase(
    'plan_select--ownership-channels',
    () =>
      app([
        // Owned directly through a package's depotids.
        ['251', depot(gid(251), 251)],
        // Not owned through either channel.
        ['252', depot(gid(252), 252)],
        // Owned through its DLC app (dlcappid), not listed in any package.
        ['253', depot(gid(253), 253, { dlcappid: '260' })],
        // Its DLC app is not owned.
        ['254', depot(gid(254), 254, { dlcappid: '261' })]
      ]),
    { apps: [100, 260], depots: [251] },
    { os: 'windows' }
  ),
  {
    id: 'plan_select--base-and-dlc-apps',
    tag: 'refresh-during-install',
    run: (p) => {
      // DLC infos written 300 then 200: JS enumerates them 200, 300. Depot 101 is declared again in
      // DLC 200 and keeps its base owner.
      const dlcInfos: Record<string, SteamAppInfo> = {}
      dlcInfos['300'] = app([['301', depot(gid(301), 301)]])
      dlcInfos['200'] = app([
        ['201', depot(gid(201), 201)],
        ['101', depot(gid(1101), 1101)]
      ])
      return {
        steps: [
          stepSelectAll(p, {
            appinfo: app(
              [
                ['101', depot(gid(101), 101)],
                ['102', depot(gid(102), 102, { dlcappid: '200' })],
                // A shared redistributable: sharedinstall, no manifests of its own.
                ['103', { depotfromapp: '228980', sharedinstall: '1' }],
                // depotfromapp alone is ordinary content (D-UAT-14).
                ['104', depot(gid(104), 104, { depotfromapp: '372530' })],
                // No manifest on the branch.
                ['105', { config: { oslist: 'windows' } }],
                ['hasdepotsindlc', '1' as never],
                ['branches', { public: { buildid: '100' } }]
              ],
              { extended: { listofdlc: '200,300' } }
            ),
            dlcInfos,
            owned: {
              apps: [100, 200, 300],
              depots: [101, 103, 104, 105, 201, 301]
            },
            opts: { os: 'windows' },
            baseAppId: '100'
          })
        ]
      }
    }
  },
  selectCase(
    'plan_select--sharedinstall-zero-string-skips',
    () =>
      app([
        ['271', depot(gid(271), 271, { sharedinstall: '0' })],
        ['272', depot(gid(272), 272, { sharedinstall: 0 })],
        ['273', depot(gid(273), 273)]
      ]),
    ownedAll(271, 272, 273),
    { os: 'windows' }
  ),
  {
    id: 'plan_select--beta-branch-manifests',
    tag: 'update-badge',
    run: (p) => ({
      steps: [
        stepSelectAll(p, {
          appinfo: app([
            [
              '281',
              {
                manifests: {
                  public: { gid: gid(2810), size: 10 },
                  beta: { gid: gid(2811), size: 11 }
                }
              }
            ],
            ['282', depot(gid(2820), 20)],
            ['283', { manifests: { beta: gid(2831) } }]
          ]),
          dlcInfos: null,
          owned: ownedAll(281, 282, 283),
          opts: { os: 'windows', branch: 'beta' },
          baseAppId: '100'
        })
      ]
    })
  },
  {
    id: 'plan_select--opt-in-dlc-off',
    tag: 'refresh-during-install',
    run: (p) => ({
      steps: [
        stepSelectAll(p, {
          appinfo: OPT_IN_APP(),
          dlcInfos: OPT_IN_DLCS(),
          owned: OPT_IN_OWNED,
          opts: { os: 'windows' },
          baseAppId: '100'
        })
      ]
    })
  },
  {
    id: 'plan_select--opt-in-dlc-on',
    tag: 'refresh-during-install',
    run: (p) => ({
      steps: [
        stepSelectAll(p, {
          appinfo: OPT_IN_APP(),
          dlcInfos: OPT_IN_DLCS(),
          owned: OPT_IN_OWNED,
          opts: { os: 'windows', enabledOptInDlc: ['500'] },
          baseAppId: '100'
        })
      ]
    })
  },
  {
    id: 'plan_select--opt-in-dlc-installed-derived',
    tag: 'refresh-during-install',
    run: async (p) => {
      const files = seedFiles(p, {
        [`${STEAMAPPS}/appmanifest_100.acf`]: acfText('100', {
          depots: [
            { id: '501', manifest: gid(501), size: '5010' },
            { id: '502', manifest: gid(502), size: '5020' }
          ]
        })
      })
      const steamappsDir = join(p.home, ...STEAMAPPS.split('/'))
      const installed = await readAcfInstalledDepots(
        p.rustDeps,
        steamappsDir,
        '100'
      )
      const steps = [
        recordStep(
          p,
          'readAcfInstalledDepots',
          { steamappsDir, appId: '100' },
          installed
        )
      ]
      const installedIds = (installed?.installedDepots ?? []).map(
        (d) => d.depotId
      )
      const enabled = [
        ...optInDlcOfInstalledDepots(OPT_IN_APP(), OPT_IN_DLCS(), installedIds)
      ]
      steps.push(
        recordStep(
          p,
          'optInDlcOfInstalledDepots',
          {
            appinfo: OPT_IN_APP(),
            dlcInfos: OPT_IN_DLCS(),
            installedDepotIds: installedIds
          },
          enabled
        ),
        stepSelectAll(p, {
          appinfo: OPT_IN_APP(),
          dlcInfos: OPT_IN_DLCS(),
          owned: OPT_IN_OWNED,
          opts: { os: 'windows', enabledOptInDlc: enabled },
          baseAppId: '100'
        })
      )
      return { seed: { files }, steps }
    }
  },
  {
    id: 'plan_select--list-opt-in-dlc',
    tag: 'refresh-during-install',
    run: (p) => {
      const appinfo = app([
        ['501', depot(gid(501), 5010, { config: { optionaldlc: '500' } })],
        [
          '511',
          depot(gid(511), 5110, {
            config: { optionaldlc: '510', oslist: 'macos' }
          })
        ],
        ['601', depot(gid(601), 6010, { config: { optionaldlc: '600' } })]
      ])
      const dlcInfos: Record<string, SteamAppInfo> = {
        // Opt-in, two depots (one in the base app, one in its own entry).
        '500': app(
          [['503', depot(gid(503), 5030, { config: { optionaldlc: '500' } })]],
          { common: { name: '  Soundtrack  ' }, extended: { optionaldlc: '1' } }
        ),
        // Opt-in, its only depot is macOS-only: not listed for windows.
        '510': app([], {
          common: { name: 'Mac Extras' },
          extended: { optionaldlc: '1' }
        }),
        // Opt-in with no name: named `DLC <id>`.
        '520': app(
          [['521', depot(gid(521), 5210, { config: { optionaldlc: '520' } })]],
          { common: { name: '   ' }, extended: { optionaldlc: '1' } }
        ),
        // Not opt-in.
        '600': app([], { common: { name: 'Expansion' } })
      }
      const input = {
        appinfo,
        dlcInfos,
        baseAppId: '100',
        opts: { os: 'windows' }
      }
      return {
        steps: [
          recordStep(
            p,
            'listOptInDlc',
            input,
            listOptInDlc(appinfo, dlcInfos, '100', { os: 'windows' })
          )
        ]
      }
    }
  },
  {
    id: 'plan_select--list-opt-in-dlc-beta-branch',
    tag: 'update-badge',
    run: (p) => {
      const appinfo = app([
        [
          '501',
          {
            manifests: {
              public: { gid: gid(5010), size: 10 },
              beta: { gid: gid(5011), size: 11 }
            },
            config: { optionaldlc: '500' }
          }
        ],
        ['502', depot(gid(5020), 20, { config: { optionaldlc: '500' } })]
      ])
      const dlcInfos: Record<string, SteamAppInfo> = {
        '500': app([], {
          common: { name: 'Soundtrack' },
          extended: { optionaldlc: 1 }
        })
      }
      const opts = { os: 'windows', branch: 'beta' }
      return {
        steps: [
          recordStep(
            p,
            'listOptInDlc',
            { appinfo, dlcInfos, baseAppId: '100', opts },
            listOptInDlc(appinfo, dlcInfos, '100', opts)
          )
        ]
      }
    }
  },
  {
    id: 'plan_select--dlc-app-ids',
    tag: 'refresh-during-install',
    run: (p) => {
      const inputs: Array<SteamAppInfo | null> = [
        { extended: { listofdlc: '300,20,1000' } },
        { extended: { listofdlc: '20, 30,' } },
        { extended: { listofdlc: '' } },
        {},
        null
      ]
      return {
        steps: inputs.map((appinfo) =>
          recordStep(
            p,
            'dlcAppIds',
            { appinfo },
            dlcAppIds(appinfo ?? undefined)
          )
        )
      }
    }
  },
  {
    id: 'plan_select--dlc-app-ids-non-numeric-token',
    tag: 'refresh-during-install',
    run: (p) => {
      // A non-numeric token becomes NaN, which the golden records as null.
      const appinfo: SteamAppInfo = { extended: { listofdlc: '10,abc' } }
      return {
        steps: [recordStep(p, 'dlcAppIds', { appinfo }, dlcAppIds(appinfo))]
      }
    }
  },
  {
    id: 'plan_select--branch-manifest-gid-present',
    tag: 'update-badge',
    run: (p) => {
      const cases: Array<{ depot: Record<string, unknown>; branch: string }> = [
        {
          depot: {
            manifests: { public: { gid: gid(1) }, beta: { gid: gid(2) } }
          },
          branch: 'beta'
        },
        {
          depot: { manifests: { public: gid(3), beta: gid(4) } },
          branch: 'beta'
        },
        { depot: { manifests: { public: { gid: gid(5) } } }, branch: 'public' }
      ]
      return {
        steps: cases.map((c) =>
          recordStep(
            p,
            'branchManifestGid',
            c,
            branchManifestGid(c.depot, c.branch, '1')
          )
        )
      }
    }
  },
  {
    id: 'plan_select--branch-manifest-gid-public-fallback',
    tag: 'update-badge',
    run: (p) => {
      const cases: Array<{
        depot: Record<string, unknown> | null
        branch: string
      }> = [
        { depot: { manifests: { public: { gid: gid(6) } } }, branch: 'beta' },
        { depot: { manifests: { public: gid(7), beta: {} } }, branch: 'beta' },
        { depot: { manifests: { beta: { gid: gid(8) } } }, branch: 'public' },
        { depot: { manifests: {} }, branch: 'beta' },
        { depot: null, branch: 'beta' }
      ]
      return {
        steps: cases.map((c) =>
          recordStep(
            p,
            'branchManifestGid',
            c,
            branchManifestGid(c.depot ?? undefined, c.branch, '1')
          )
        )
      }
    }
  },
  {
    id: 'plan_select--collect-branch-depot-list-complete',
    tag: 'update-badge',
    run: (p) => {
      const appinfo = app(
        [
          ['123', depot(gid(123), 1)],
          ['7', depot(gid(7), 1)],
          ['8', { manifests: { beta: { gid: gid(8) } } }],
          ['branches', { public: {} }]
        ],
        { extended: { listofdlc: '200' } }
      )
      const dlcInfos = {
        '200': app([
          ['45', depot(gid(45), 1)],
          ['7', depot(gid(77), 1)]
        ])
      }
      return {
        steps: ['public', 'beta'].map((branch) =>
          recordStep(
            p,
            'collectBranchDepotList',
            { appinfo, dlcInfos, branch },
            collectBranchDepotList(appinfo, dlcInfos, branch)
          )
        )
      }
    }
  },
  {
    id: 'plan_select--collect-branch-depot-list-incomplete',
    tag: 'update-badge',
    run: (p) => {
      // A listed DLC app with no fetched entry, then a base app with no numeric depot.
      const missingDlc = app([['10', depot(gid(10), 1)]], {
        extended: { listofdlc: '200,300' }
      })
      const noBase = app([['branches', { public: {} }]])
      const dlcInfos = { '200': app([['20', depot(gid(20), 1)]]) }
      return {
        steps: [
          recordStep(
            p,
            'collectBranchDepotList',
            { appinfo: missingDlc, dlcInfos, branch: 'public' },
            collectBranchDepotList(missingDlc, dlcInfos, 'public')
          ),
          recordStep(
            p,
            'collectBranchDepotList',
            { appinfo: noBase, dlcInfos: {}, branch: 'public' },
            collectBranchDepotList(noBase, {}, 'public')
          )
        ]
      }
    }
  },
  {
    id: 'plan_select--choose-install-branch-present',
    tag: 'update-badge',
    run: (p) => {
      const cases = [
        {
          appinfo: { depots: { branches: { beta: { buildid: '2' } } } },
          requested: 'beta'
        },
        {
          appinfo: { depots: { branches: { beta: { pwdrequired: '0' } } } },
          requested: 'beta'
        },
        { appinfo: { depots: { branches: {} } }, requested: 'public' }
      ]
      return {
        steps: cases.map((c) =>
          recordStep(
            p,
            'chooseInstallBranch',
            { ...c, appId: '100' },
            chooseInstallBranch(c.appinfo, c.requested, '100')
          )
        )
      }
    }
  },
  {
    id: 'plan_select--choose-install-branch-falls-back-to-public',
    tag: 'update-badge',
    run: (p) => {
      const cases: Array<{ appinfo: unknown; requested: string }> = [
        {
          appinfo: { depots: { branches: { public: {} } } },
          requested: 'beta'
        },
        {
          appinfo: { depots: { branches: { beta: { pwdrequired: '1' } } } },
          requested: 'beta'
        },
        {
          appinfo: { depots: { branches: { beta: { pwdrequired: 1 } } } },
          requested: 'beta'
        },
        {
          appinfo: { depots: { branches: { beta: { pwdrequired: true } } } },
          requested: 'beta'
        },
        { appinfo: {}, requested: 'beta' },
        { appinfo: null, requested: 'beta' }
      ]
      return {
        steps: cases.map((c) =>
          recordStep(
            p,
            'chooseInstallBranch',
            { ...c, appId: '100' },
            chooseInstallBranch(c.appinfo, c.requested, '100')
          )
        )
      }
    }
  },
  {
    id: 'plan_select--beta-key-from-acf',
    tag: 'update-badge',
    run: async (p) => {
      const files = seedFiles(p, {
        [`${STEAMAPPS}/appmanifest_333300.acf`]: acfText('333300', {
          betaKey: 'release-101'
        }),
        [`Library/Application Support/Steam/userdata/${ACCOUNT_ID}/config/localconfig.vdf`]:
          localConfigText('333300', 'from-local')
      })
      return {
        seed: { files },
        steps: [await stepResolveBetaKey(p, '333300', true)]
      }
    }
  },
  {
    id: 'plan_select--beta-key-from-localconfig',
    tag: 'update-badge',
    run: async (p) => {
      const files = seedFiles(p, {
        [`${STEAMAPPS}/appmanifest_333300.acf`]: acfText('333300'),
        [`Library/Application Support/Steam/userdata/${ACCOUNT_ID}/config/localconfig.vdf`]:
          localConfigText('333300', 'from-local')
      })
      return {
        seed: { files },
        steps: [
          await stepResolveBetaKey(p, '333300', true),
          // Without a SteamID64 the localconfig leg is never read.
          await stepResolveBetaKey(p, '333300', false)
        ]
      }
    }
  },
  {
    id: 'plan_select--beta-key-invalid-is-public',
    tag: 'update-badge',
    run: async (p) => {
      const files = seedFiles(p, {
        [`${STEAMAPPS}/appmanifest_333300.acf`]: acfText('333300', {
          betaKey: 'not a branch'
        }),
        [`${STEAMAPPS}/appmanifest_333301.acf`]: acfText('333301'),
        [`Library/Application Support/Steam/userdata/${ACCOUNT_ID}/config/localconfig.vdf`]:
          localConfigText('333301', 'bad$key')
      })
      return {
        seed: { files },
        steps: [
          await stepResolveBetaKey(p, '333300', true),
          await stepResolveBetaKey(p, '333301', true)
        ]
      }
    }
  },
  {
    id: 'plan_select--beta-key-absent-is-public',
    tag: 'update-badge',
    run: async (p) => ({
      // No ACF and no localconfig at all.
      steps: [await stepResolveBetaKey(p, '333300', true)]
    })
  },
  {
    id: 'plan_select--retire-kept-selected',
    tag: 'update-badge',
    run: (p) => ({
      steps: [
        stepRetire(p, {
          appId: '10',
          oldGidByDepot: [['11', gid(11)]],
          refs: RETIRE_REFS(),
          acfDlcOwner: []
        })
      ]
    })
  },
  {
    id: 'plan_select--retire-kept-skipped',
    tag: 'update-badge',
    run: (p) => ({
      steps: [
        stepRetire(p, {
          appId: '10',
          oldGidByDepot: [['12', gid(12)]],
          refs: RETIRE_REFS({ skippedDepots: ['12'] }),
          acfDlcOwner: []
        })
      ]
    })
  },
  {
    id: 'plan_select--retire-kept-list-incomplete',
    tag: 'update-badge',
    run: (p) => ({
      steps: [
        stepRetire(p, {
          appId: '10',
          oldGidByDepot: [['13', gid(13)]],
          refs: RETIRE_REFS({ branchDepotListComplete: false }),
          acfDlcOwner: []
        })
      ]
    })
  },
  {
    id: 'plan_select--retire-kept-still-on-branch',
    tag: 'update-badge',
    run: (p) => ({
      steps: [
        stepRetire(p, {
          appId: '10',
          oldGidByDepot: [['14', gid(14)]],
          refs: RETIRE_REFS({ branchDepotIds: ['11', '14'] }),
          acfDlcOwner: []
        })
      ]
    })
  },
  {
    id: 'plan_select--retire-kept-dlc-not-fetched',
    tag: 'update-badge',
    run: (p) => ({
      steps: [
        stepRetire(p, {
          appId: '10',
          oldGidByDepot: [['15', gid(15)]],
          refs: RETIRE_REFS(),
          acfDlcOwner: [['15', '500']]
        })
      ]
    })
  },
  {
    id: 'plan_select--retire-gone-depots',
    tag: 'update-badge',
    run: (p) => ({
      steps: [
        stepRetire(p, {
          appId: '10',
          // Map order 17, 16, 11: the decision lists follow it.
          oldGidByDepot: [
            ['17', gid(17)],
            ['16', gid(16)],
            ['11', gid(11)]
          ],
          refs: RETIRE_REFS({ fetchedDlcAppIds: ['500'] }),
          acfDlcOwner: [['17', '500']]
        })
      ]
    })
  },
  {
    id: 'plan_select--retire-disabled-opt-in',
    tag: 'update-badge',
    run: (p) => ({
      steps: [
        stepRetire(p, {
          appId: '10',
          oldGidByDepot: [
            ['18', gid(18)],
            ['19', gid(19)]
          ],
          // Both still on the branch; 19 is even in the skipped list. The switched-off opt-in DLC
          // depots go anyway, keyed under the listed owner.
          refs: RETIRE_REFS({
            branchDepotIds: ['11', '18', '19'],
            skippedDepots: ['19']
          }),
          acfDlcOwner: [['18', '500']],
          disabledOptInDepots: [
            { depotId: '18', ownerAppId: '10' },
            { depotId: '19', ownerAppId: '500' }
          ]
        })
      ]
    })
  },
  {
    id: 'plan_select--select-depots-disabled-opt-in',
    tag: 'refresh-during-install',
    run: (p) => ({
      steps: [
        stepSelect(p, {
          appinfo: OPT_IN_APP(),
          owned: OPT_IN_OWNED,
          opts: { os: 'windows' },
          ownerAppId: '100',
          disabledOptInDlc: ['500', '600']
        })
      ]
    })
  },
  {
    id: 'plan_select--select-depots-non-numeric-keys',
    tag: 'refresh-during-install',
    run: (p) => ({
      steps: [
        stepSelect(p, {
          appinfo: app([
            ['branches', { public: { buildid: '1' } }],
            ['baselanguages', 'english' as never],
            ['291', depot(gid(291), 291)],
            ['0x12', depot(gid(292), 292)]
          ]),
          owned: ownedAll(291, 18),
          opts: { os: 'windows' },
          ownerAppId: '100',
          disabledOptInDlc: []
        })
      ]
    })
  },
  {
    id: 'plan_select--bottle-windows-on-mac',
    tag: 'mac-steam-managed',
    run: (p) => ({
      // The bottle path selects with a Windows OS filter on a macOS host; the host never decides.
      steps: [
        stepSelectAll(p, {
          appinfo: OSLIST_APP(),
          dlcInfos: null,
          owned: ownedAll(201, 202, 203, 204, 205),
          opts: {
            os: 'windows',
            arch: '64',
            language: 'english',
            branch: 'public'
          },
          baseAppId: '100'
        })
      ]
    })
  },
  {
    id: 'plan_select--empty-app',
    tag: 'none',
    run: (p) => ({
      steps: [
        stepSelectAll(p, {
          appinfo: {},
          dlcInfos: {},
          owned: { apps: [], depots: [] },
          opts: { os: 'windows' },
          baseAppId: '100'
        })
      ]
    })
  }
]

const CASE_IDS = CASES.map((c) => c.id)

describe('steam install oracle: plan_select', () => {
  const retired = retiredCases(FAMILY, [], MODE)

  it.each(CASES.filter((c) => !retired.has(c.id)).map((c) => [c.id, c]))(
    '%s',
    async (_id, c) => {
      await withSteamInstallOracleProfile(async (p) => {
        const { seed, steps } = await c.run(p)
        for (const step of steps) expect(step.rust).toEqual([])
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
      })
    }
  )

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, PLAN_SELECT_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, PLAN_SELECT_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, PLAN_SELECT_FLOOR)
  })
})
