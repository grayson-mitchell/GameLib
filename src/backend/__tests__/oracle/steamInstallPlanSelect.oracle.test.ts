/**
 * The Steam install plan-selection oracle (Phase 90.1, D-14): the golden/plan_select family.
 *
 * Drives the real TypeScript depot selection (`depot/select.ts`), and records each call's input and
 * result as a golden the Rust selector (90.1-09) replays. Depot selection is pure but order-sensitive:
 * a JavaScript object enumerates integer-like keys in ascending numeric order, while a
 * `serde_json::Value` map sorts them as strings (90.1-RESEARCH Headline 8, Pitfall 2), so the order
 * cases use depot ids `7`, `45` and `123` and record the order the TS returns.
 *
 * Every case runs in a fresh fake HOME (D-20) and no case calls Rust: each step's `rust` is `[]`.
 * `GAMELIB_WRITE_STEAMINSTALL_GOLDEN=1` records, the default compares.
 */
import { selectAllDepots } from 'backend/storeManagers/steam/depot/select'
import type {
  DepotSelectOpts,
  OwnedSets,
  SteamAppInfo
} from 'backend/storeManagers/steam/depot/select'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  retiredCases,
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
export const PLAN_SELECT_FLOOR = 1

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

/** A depot with one public manifest. */
const depot = (
  gid: string,
  size: number,
  extra: Record<string, unknown> = {}
): Record<string, unknown> => ({
  manifests: { public: { gid, size } },
  ...extra
})

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

interface OracleCase {
  id: string
  tag: GateTag
  run(p: SteamInstallOracleProfile):
    | Promise<{ seed?: Partial<GoldenSeed>; steps: GoldenStep[] }>
    | {
        seed?: Partial<GoldenSeed>
        steps: GoldenStep[]
      }
}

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
