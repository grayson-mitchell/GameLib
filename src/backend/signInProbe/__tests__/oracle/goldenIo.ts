/**
 * The golden read/write helpers of the Phase 92.2 sign-in probe oracles (92.2-05, D-13, D-22).
 *
 * Kept as a small module of its own, in the shape of the GOG oracle's `writeOrCompareGolden`, `syncManifest` and
 * empty-cases check, so this plan does not depend on the nile harness (92.2-04 runs beside it in wave 2). Not a test
 * file (`jest.config.js` matches `*.test.ts` only); both oracle files import it.
 *
 * `GAMELIB_WRITE_SIGNIN_GOLDEN=1` is the only write switch. No expectation is typed by hand: write mode records what
 * the TypeScript did, and the default mode asserts the committed text equals what the TypeScript does now.
 *
 * Layout, per family: `<root>/golden/<family>/<case>.json` and `<root>/golden/<family>/MANIFEST.json` (`{ count, floor }`).
 * The `gamelib-signin` crate does not exist yet (92.2-08 creates it), so its fixtures folder is created by the first
 * write; the nile classify family lives in `gamelib-nile`'s fixtures.
 */
import {
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync
} from 'fs'
import { dirname, join } from 'path'
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'

const REPO_ROOT = join(__dirname, '..', '..', '..', '..', '..')
const CRATES = join(REPO_ROOT, 'src-tauri', 'crates')

/** Where the `gamelib-signin` goldens live (the verdict, epochs, outcomes and pass families). */
export const SIGNIN_FIXTURES_ROOT = join(
  CRATES,
  'gamelib-signin',
  'tests',
  'fixtures'
)
/** Where the nile classify goldens live. */
export const NILE_FIXTURES_ROOT = join(
  CRATES,
  'gamelib-nile',
  'tests',
  'fixtures'
)

export type GoldenMode = 'write' | 'compare'

export interface GoldenOptions {
  mode?: GoldenMode
  /** The fixtures root; the family folder is `<root>/golden/<family>`. */
  root: string
}

export function goldenMode(options?: { mode?: GoldenMode }): GoldenMode {
  if (options?.mode) return options.mode
  return process.env.GAMELIB_WRITE_SIGNIN_GOLDEN === '1' ? 'write' : 'compare'
}

const json = (value: unknown): string => `${JSON.stringify(value, null, 2)}\n`

const goldenDir = (family: string, options: GoldenOptions): string =>
  join(options.root, 'golden', family)

function assertCaseId(caseId: string): void {
  if (!/^[A-Za-z0-9][A-Za-z0-9._-]*$/.test(caseId)) {
    throw new Error(
      `golden case id ${JSON.stringify(caseId)} is not a plain name`
    )
  }
}

/**
 * Write mode: writes `<family>/<caseId>.json` from `value`. Compare mode: asserts the committed file holds exactly the
 * same text, so a hand edit of a golden (or a change in the TypeScript) fails.
 */
export function writeOrCompareGolden(
  family: string,
  caseId: string,
  value: unknown,
  options: GoldenOptions
): void {
  assertCaseId(caseId)
  const file = join(goldenDir(family, options), `${caseId}.json`)
  const text = json(value)
  if (goldenMode(options) === 'write') {
    mkdirSync(dirname(file), { recursive: true })
    writeFileSync(file, text)
    return
  }
  if (!existsSync(file)) {
    throw new Error(
      `${family}/${caseId}: golden is missing, record it with GAMELIB_WRITE_SIGNIN_GOLDEN=1`
    )
  }
  expect(text).toBe(readFileSync(file, 'utf8'))
}

interface Manifest {
  count: number
  floor: number
}

function readManifest(family: string, options: GoldenOptions): Manifest | null {
  const file = join(goldenDir(family, options), 'MANIFEST.json')
  if (!existsSync(file)) return null
  return JSON.parse(readFileSync(file, 'utf8')) as Manifest
}

/** The golden case ids on disk for `family`, sorted (the MANIFEST excluded). */
function committedCaseIds(family: string, options: GoldenOptions): string[] {
  const dir = goldenDir(family, options)
  if (!existsSync(dir)) return []
  return readdirSync(dir)
    .filter((name) => name.endsWith('.json') && name !== 'MANIFEST.json')
    .map((name) => name.slice(0, -'.json'.length))
    .sort()
}

/**
 * Write mode: records `{ count, floor }` for the family and removes goldens no case produces any more. The floor is the
 * one already committed (never lowered by a rewrite) or, for a new family, `defaultFloor`. Compare mode does nothing.
 */
export function syncManifest(
  family: string,
  caseIds: readonly string[],
  defaultFloor: number,
  options: GoldenOptions
): void {
  if (goldenMode(options) !== 'write') return
  const existing = readManifest(family, options)
  const manifest: Manifest = {
    count: caseIds.length,
    floor: Math.max(existing?.floor ?? 0, defaultFloor)
  }
  const dir = goldenDir(family, options)
  mkdirSync(dir, { recursive: true })
  writeFileSync(join(dir, 'MANIFEST.json'), json(manifest))
  const keep = new Set(caseIds)
  for (const id of committedCaseIds(family, options)) {
    if (!keep.has(id)) rmSync(join(dir, `${id}.json`))
  }
}

/**
 * The vacuous-pass guard: the case list is at or above the floor the test itself carries (`minFloor`, so lowering the
 * JSON alone cannot weaken it), the committed MANIFEST agrees (`count` equals the cases, `floor` is not below
 * `minFloor`) and the family folder holds exactly one golden per case. Compare mode only for the on-disk checks.
 */
export function assertManifest(
  family: string,
  caseIds: readonly string[],
  minFloor: number,
  options: GoldenOptions
): void {
  assertAtOrAboveFloor(`${family} oracle cases`, caseIds.length, minFloor)
  expect(new Set(caseIds).size).toBe(caseIds.length)
  // A case-insensitive disk (Windows, default macOS) would fold two such goldens into one file.
  expect(new Set(caseIds.map((id) => id.toLowerCase())).size).toBe(
    caseIds.length
  )
  if (goldenMode(options) !== 'compare') return
  const manifest = readManifest(family, options)
  if (!manifest) throw new Error(`${family}: MANIFEST.json is missing`)
  assertAtOrAboveFloor(
    `${family} oracle manifest floor`,
    manifest.floor,
    minFloor
  )
  expect(manifest.count).toBe(caseIds.length)
  expect(committedCaseIds(family, options)).toEqual([...caseIds].sort())
}

/** Test-only: an empty case list must fail the floor guard. Each oracle family calls it. */
export function expectEmptyCasesToFail(
  family: string,
  minFloor: number,
  options: GoldenOptions
): void {
  expect(() =>
    assertManifest(family, [], minFloor, { ...options, mode: 'compare' })
  ).toThrow(/below the floor|at or above/)
}
