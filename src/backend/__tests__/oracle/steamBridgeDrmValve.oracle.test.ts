/**
 * The Valve client oracle (Phase 97.1-06, D-09, STM-05): the `drm_valve` golden family the Rust
 * `drm::valve_client::ensure_valve_client` is held to (record before port, 95 D-03). It drives the real `createValveClient`
 * (`bridge/drm/valveClient.ts`) over a fake HOME, with its network (`fetchText`, `fetchToFile`) scripted by
 * `steamBridgeOracle/drmRig.ts` and the committed fixtures of its own unit test: a live capture of Valve's
 * `steam_client_win64` manifest and four tiny `bins_win64` zips (regular, hostile, symlink, missing a DLL). No request
 * reaches the network (T-97.1-18).
 *
 * The TypeScript really runs `/usr/bin/unzip` over the fixture zips (its listing and its extraction). Those spawns are NOT
 * recorded: the Rust reads the zip in process (`gamelib_depot::container::zip_listing` and `unzip_entry_named`), so there is
 * no `unzip` call to hold it to, only the tree the extraction leaves. Cases need the real `unzip`, so they run where
 * `/usr/bin/unzip` exists and are skipped elsewhere (the goldens are recorded on macOS).
 *
 * A step records `{ op, input, result, rust, files, tree }`:
 * - `ensure_valve_client`: `input` is `{ appFolder }`; `result` is the step answer, `{ status: 'ok', clientDir,
 *   manifestVersion, dlls, source }` (`source` is `cache` or `download`) or `{ status: 'error', step, cause }`. `rust` is the
 *   network in order: `{ channel: 'valve_net_get' | 'valve_net_download', args: [url, maxBytes], reply | reject }`. A reply is
 *   `{ text, padBytes? }` (the manifest text, then `padBytes` spaces) for a get and `{ fixture, truncate? }` (the package
 *   fixture, without its last `truncate` bytes) for a download; a `reject` is the fixed code word the production streamer
 *   answers (the rig also answers `oversize` itself when a reply is larger than the cap asked for). The destination of a
 *   download is not recorded (a random `.partial-` directory). `tree` is the manifest of what is under the fake HOME's
 *   `Library`;
 * - `edit_file`: `input` is `{ path, text }` (a `<HOME>`-relative path), `result` is `null`: the case writes `text` to a file
 *   the client left (a DLL edited behind its back).
 *
 * The manifest parse of the TypeScript is a Rust hop (`steamfiles_parse_valve_manifest`); here it is answered by a stand-in of
 * the real parse's size cap and bins_win64 field read, the way `valveClient.test.ts` stubs it. The Rust calls the real parse
 * in process (`gamelib_steamfiles::readers::parse_valve_manifest`), which `gamelib-steamfiles` holds to the TypeScript itself.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the default
 * run recomputes and compares byte for byte.
 */
import { createHash } from 'crypto'
import { existsSync, readFileSync, statSync, writeFileSync } from 'fs'
import { join } from 'path'
import { createAbortRegistry } from 'backend/utils/aborthandler/aborthandler'
import { createRealRunner } from 'backend/testUtils/realRunner'
import { RUST_STEAMFILES_PARSE_VALVE_MANIFEST } from 'common/types/sidecarTransport'
import { createValveClient } from 'backend/storeManagers/steam/bridge/drm/valveClient'
import { stubRustSteamFiles } from 'backend/storeManagers/steam/localFiles/__tests__/fixtures/stubRustSteamFiles'
import type { ValveManifestResult } from 'backend/storeManagers/steam/localFiles/steamFilesTypes'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  seedFiles,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'
import { bottlesManifest } from 'backend/testUtils/steamBridgeOracle/fixtureTrees'
import {
  createValveRig,
  type ValveNetReply
} from 'backend/testUtils/steamBridgeOracle/drmRig'

jest.mock('backend/logger', () => ({
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: new Proxy({}, { get: (_target, key) => String(key) })
}))

const FAMILY = 'drm_valve'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the
 * floor.
 */
const DRM_VALVE_FLOOR = 18

const ID = (name: string): string => `${FAMILY}--${name}`

const FIXTURES = join(
  __dirname,
  '..',
  '..',
  'storeManagers',
  'steam',
  'bridge',
  'drm',
  '__tests__',
  'fixtures'
)
const MANIFEST = readFileSync(join(FIXTURES, 'steam_client_win64.vdf'), 'utf8')

const APP_FOLDER = 'Library/Application Support/GameLib'
const VALVE_ROOT = `${APP_FOLDER}/steam-bridge/drm/valve-client`

const sha256 = (b: Buffer): string =>
  createHash('sha256').update(b).digest('hex')

/** The manifest's package file name for a case: forty hex digits, as the unit test builds it. */
const PACKAGE_FILE = `bins_win64.zip.${'ab'.repeat(20)}`

/** The fixture manifest text with its `bins_win64` node describing the zip `zipName`. */
function manifestFor(
  zipName: string,
  tweak: { size?: number; sha2?: string } = {}
): string {
  const zip = readFileSync(join(FIXTURES, zipName))
  const start = MANIFEST.indexOf('"bins_win64"')
  const head = MANIFEST.slice(0, start)
  const tail = MANIFEST.slice(start)
    .replace(/("size"\s+)"[^"]*"/, `$1"${tweak.size ?? zip.length}"`)
    .replace(/("file"\s+)"[^"]*"/, `$1"${PACKAGE_FILE}"`)
    .replace(/("sha2"\s+)"[^"]*"/, `$1"${tweak.sha2 ?? sha256(zip)}"`)
  return head + tail
}

/** A fetch step: the replies of the text and the file calls, in order, as the case scripts them. */
interface EnsureStep {
  kind: 'ensure'
  /** The app folder as the caller names it; the fake HOME's own `GameLib` folder when absent. */
  appFolder?: string
  get?: ValveNetReply[]
  download?: ValveNetReply[]
}

interface EditStep {
  kind: 'edit'
  /** HOME-relative, the file the client wrote. */
  path: string
  text: string
}

type ValveStep = EnsureStep | EditStep

interface ValveCase {
  id: string
  tag?: GateTag
  /** Files under the fake HOME before the first step. */
  seed?: Record<string, string>
  steps: ValveStep[]
}

/** The cold fetch of one fixture zip on the first base: the manifest, then the package. */
function coldFetch(zip: string): EnsureStep {
  return {
    kind: 'ensure',
    get: [{ text: manifestFor(zip) }],
    download: [{ fixture: zip }]
  }
}

const FIXTURE = 'bins_win64.fixture.zip'
const FIXTURE_LENGTH = readFileSync(join(FIXTURES, FIXTURE)).length

/** A package that fails on every base, whatever the fixture. */
const ALL_BASES_REJECT = (...words: string[]): ValveNetReply[] =>
  words.map((reject) => ({ reject }))

const CASES: ValveCase[] = [
  {
    id: ID('cold-fetch-on-the-first-base'),
    steps: [coldFetch(FIXTURE)]
  },
  {
    id: ID('a-verified-cache-makes-no-network-call'),
    steps: [coldFetch(FIXTURE), { kind: 'ensure' }]
  },
  {
    id: ID('a-cached-dll-that-changed-is-fetched-again'),
    steps: [
      coldFetch(FIXTURE),
      {
        kind: 'edit',
        path: `${VALVE_ROOT}/1792618285/tier0_s64.dll`,
        text: 'tampered'
      },
      coldFetch(FIXTURE)
    ]
  },
  {
    id: ID('base-one-fails-and-base-two-serves'),
    steps: [
      {
        kind: 'ensure',
        get: [{ reject: 'connect' }, { text: manifestFor(FIXTURE) }],
        download: [{ fixture: FIXTURE }]
      }
    ]
  },
  {
    id: ID('a-redirect-is-a-failed-base'),
    steps: [
      {
        kind: 'ensure',
        get: [
          { reject: 'status' },
          { reject: 'status' },
          { text: manifestFor(FIXTURE) }
        ],
        download: [{ fixture: FIXTURE }]
      }
    ]
  },
  {
    id: ID('every-base-fails-for-the-manifest'),
    steps: [
      {
        kind: 'ensure',
        get: ALL_BASES_REJECT('timeout', 'connect', 'request')
      }
    ]
  },
  {
    id: ID('the-package-falls-back-to-the-next-base'),
    steps: [
      {
        kind: 'ensure',
        get: [{ text: manifestFor(FIXTURE) }],
        download: [{ reject: 'request' }, { fixture: FIXTURE }]
      }
    ]
  },
  {
    id: ID('every-base-fails-for-the-package'),
    steps: [
      {
        kind: 'ensure',
        get: [{ text: manifestFor(FIXTURE) }],
        download: ALL_BASES_REJECT('timeout', 'connect', 'status')
      }
    ]
  },
  {
    id: ID('a-manifest-over-512-kib-is-refused-on-every-base'),
    steps: [
      {
        kind: 'ensure',
        get: [0, 1, 2].map(() => ({
          text: manifestFor(FIXTURE),
          padBytes: 512 * 1024
        }))
      }
    ]
  },
  {
    id: ID('a-package-larger-than-the-manifest-size-is-refused'),
    steps: [
      {
        kind: 'ensure',
        get: [{ text: manifestFor(FIXTURE, { size: FIXTURE_LENGTH - 1 }) }],
        download: [0, 1, 2].map(() => ({ fixture: FIXTURE }))
      }
    ]
  },
  {
    id: ID('a-package-one-byte-short-is-refused'),
    steps: [
      {
        kind: 'ensure',
        get: [{ text: manifestFor(FIXTURE) }],
        download: [{ fixture: FIXTURE, truncate: 1 }]
      }
    ]
  },
  {
    id: ID('a-package-with-the-wrong-sha256-is-refused'),
    steps: [
      {
        kind: 'ensure',
        get: [{ text: manifestFor(FIXTURE, { sha2: 'a'.repeat(64) }) }],
        download: [{ fixture: FIXTURE }]
      }
    ]
  },
  {
    id: ID('the-hostile-zip-extracts-only-the-three-names'),
    steps: [coldFetch('bins_win64.hostile.fixture.zip')]
  },
  {
    id: ID('a-symlink-entry-is-refused'),
    steps: [coldFetch('bins_win64.symlink.fixture.zip')]
  },
  {
    id: ID('a-package-missing-a-dll-is-refused'),
    steps: [coldFetch('bins_win64.missing.fixture.zip')]
  },
  {
    id: ID('an-older-version-is-pruned-after-a-fresh-fetch'),
    seed: {
      [`${VALVE_ROOT}/1000/steamclient64.dll`]: 'old',
      [`${VALVE_ROOT}/1000/valve-client.json`]: '{}',
      [`${VALVE_ROOT}/999/readme`]: 'older still'
    },
    steps: [coldFetch(FIXTURE)]
  },
  {
    id: ID('a-manifest-with-no-win64-root-is-refused'),
    steps: [
      {
        kind: 'ensure',
        get: [{ text: '"win32"\n{\n\t"version"\t\t"1"\n}\n' }]
      }
    ]
  },
  {
    id: ID('a-relative-app-folder-is-refused'),
    steps: [{ kind: 'ensure', appFolder: 'GameLib' }]
  }
]

const CASE_IDS = CASES.map((c) => c.id)

// The unzip integration needs the real `unzip`: the cases run where it exists.
const HAVE_UNZIP = existsSync('/usr/bin/unzip')

const realRunner = createRealRunner()
const aborts = createAbortRegistry()
afterAll(() => realRunner.dispose())

/** The stand-in for the Rust manifest parse: its size cap, then the `bins_win64` fields. */
const manifestStub = stubRustSteamFiles({
  [RUST_STEAMFILES_PARSE_VALVE_MANIFEST]: ({ path }): ValveManifestResult => {
    const bytes = statSync(path).size
    if (bytes > 512 * 1024) {
      return { ok: false, reason: 'manifest too large', pkg: null }
    }
    const text = readFileSync(path, 'utf8')
    const field = (name: string) =>
      new RegExp(`"bins_win64"[\\s\\S]*?"${name}"\\s+"([^"]*)"`).exec(text)?.[1]
    const version = /"version"\s+"([0-9]+)"/.exec(text)?.[1]
    const file = field('file')
    const sha2 = field('sha2')
    const size = field('size')
    if (!file || !sha2 || !size || !version) {
      return { ok: false, reason: 'no win64 root', pkg: null }
    }
    return {
      ok: true,
      reason: null,
      pkg: { manifestVersion: version, file, sha2, size: Number(size) }
    }
  }
})

async function runCase(
  p: SteamBridgeOracleProfile,
  def: ValveCase
): Promise<{
  seed: { config: null; files: Record<string, string> }
  steps: GoldenStep[]
}> {
  const files = seedFiles(p, def.seed ?? {})
  const appFolder = join(p.home, APP_FOLDER)
  const { ensureValveClient } = createValveClient({
    runner: realRunner.runner,
    aborts,
    requestRustInvoke: manifestStub.requestRustInvoke as never
  })
  const steps: GoldenStep[] = []
  for (const step of def.steps) {
    if (step.kind === 'edit') {
      writeFileSync(join(p.home, step.path), step.text)
      steps.push(
        recordStep(
          p,
          'edit_file',
          { path: `<HOME>/${step.path}`, text: step.text },
          null
        )
      )
      continue
    }
    const folder = step.appFolder ?? appFolder
    const rig = createValveRig(p, FIXTURES)
    for (const reply of step.get ?? []) rig.script('get', reply)
    for (const reply of step.download ?? []) rig.script('download', reply)
    const result = await ensureValveClient(
      { appFolder: folder },
      { fetchText: rig.fetchText, fetchToFile: rig.fetchToFile }
    )
    rig.finish()
    steps.push({
      ...recordStep(p, 'ensure_valve_client', { appFolder: folder }, result),
      tree: bottlesManifest(p.home).filter((e) => /^Library(\/|$)/.test(e.path))
    })
  }
  return { seed: { config: null, files }, steps }
}

const itCase = HAVE_UNZIP ? it.each : it.skip.each

describe('steam bridge oracle: drm_valve', () => {
  itCase(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile(async (p) => {
      const { seed, steps } = await runCase(p, def)
      const recorded = JSON.stringify(steps)
      expect(recorded).not.toContain('/Users/')
      expect(recorded).not.toContain('.partial-')
      expect(steps.length).toBeGreaterThan(0)
      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, {
          family: FAMILY,
          case: def.id,
          tag: def.tag ?? 'none',
          seed: { config: null, library: null, stores: {}, files: seed.files },
          steps
        }),
        MODE
      )
    })
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, DRM_VALVE_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, DRM_VALVE_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, DRM_VALVE_FLOOR)
  })

  it('names every case once', () => {
    expect(new Set(CASE_IDS).size).toBe(CASE_IDS.length)
  })
})
