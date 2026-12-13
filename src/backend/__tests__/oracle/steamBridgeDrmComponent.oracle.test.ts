/**
 * The `lsteamclient` component oracle (Phase 97.1-07, D-09, STM-05): the `drm_component` golden family the Rust
 * `drm::component::ensure_component` is held to (record before port, 95 D-03). It drives the real
 * `createSteamclientLayerInstall` (`bridge/drm/steamclientLayerInstall.ts`) over a fake HOME, with its archive fetch and its one
 * `codesign --remove-signature` scripted by `steamBridgeOracle/drmRig.ts` and a synthetic catalogue entry injected through
 * `lookupEntry`, as its own unit test does. No request reaches the network and no process is spawned (T-97.1-18).
 *
 * The archives are tiny synthetic `.tar.gz` files (six files of `synthetic <name>`), built by `buildOverlayTarGz` and committed
 * under `src-tauri/crates/gamelib-steambridge/tests/fixtures/component/`. Both the recorder and the Rust replay read the same
 * committed bytes, so the golden holds a fixture name, never an archive, and a gzip that differs between Node versions cannot
 * move a pin. `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` rebuilds them with the goldens.
 *
 * A step records `{ op, input, result, rust, files, spawns, tree }`:
 * - `ensure_component`: `input` is `{ appFolder, crossoverBuild, entry }` (`entry` is the synthetic catalogue entry the case
 *   injected, or `null` for a build the catalogue does not pin); `result` is the step answer, `{ status: 'ok', componentId,
 *   componentDir, crossoverBuild, files, source }` (`source` is `cache` or `download`) or `{ status: 'error', step, cause }`.
 *   `rust` is the archive fetch: `{ channel: 'component_fetch', args: [url, maxBytes], reply | reject }`. `spawns` is the
 *   codesign run: `{ argv: ['/usr/bin/codesign', '--remove-signature', '<...>/.partial-<RANDOM>/lsteamclient.so'], timeoutMs,
 *   reply }`, the reply carrying an `effect` when the run changed the file. `tree` is the manifest of what is under the fake
 *   HOME's `Library`;
 * - `edit_file`: `input` is `{ path, text }` (a `<HOME>`-relative path), `result` is `null`: the case writes `text` to a file
 *   the component left (a file edited behind its back, or an extra one).
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the default
 * run recomputes and compares byte for byte.
 */
import { createHash } from 'crypto'
import { mkdirSync, readFileSync, writeFileSync } from 'fs'
import { join } from 'path'
import { buildOverlayTarGz } from 'backend/launchrust/knownFixTwins'
import { createAbortRegistry } from 'backend/utils/aborthandler/aborthandler'
import { createScriptedRunner } from 'backend/testUtils/scriptedRunner'
import {
  lookupSteamclientLayer,
  type SteamclientLayerCatalogueEntry
} from 'common/steamclientLayerCatalogue'
import { createSteamclientLayerInstall } from 'backend/storeManagers/steam/bridge/drm/steamclientLayerInstall'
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
import {
  bottlesManifest,
  type BottlesManifestEntry
} from 'backend/testUtils/steamBridgeOracle/fixtureTrees'
import {
  createComponentRig,
  seedCloneTree,
  toolReply,
  type CloneTreeSeed,
  type ComponentCodesignEffect,
  type ComponentFetchReply
} from 'backend/testUtils/steamBridgeOracle/drmRig'
import type { RunToolResult } from 'common/types/engine'

jest.mock('backend/logger', () => ({
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: new Proxy({}, { get: (_target, key) => String(key) })
}))

const FAMILY = 'drm_component'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the
 * floor.
 */
const DRM_COMPONENT_FLOOR = 25

const ID = (name: string): string => `${FAMILY}--${name}`

const BUILD = '26.3.0.39832'
const COMPONENT_ID = `steamclient-layer-cx${BUILD}`

const FIXTURES = join(
  __dirname,
  '..',
  '..',
  '..',
  '..',
  'src-tauri',
  'crates',
  'gamelib-steambridge',
  'tests',
  'fixtures',
  'component'
)

const APP_FOLDER = 'Library/Application Support/GameLib'
const COMPONENT_ROOT = `${APP_FOLDER}/steam-bridge/drm/component`
const COMPONENT_DIR = `${COMPONENT_ROOT}/${COMPONENT_ID}`

const sha = (b: Buffer): string => createHash('sha256').update(b).digest('hex')

// ---------------------------------------------------------------------------------------------
// The synthetic component
// ---------------------------------------------------------------------------------------------

const NAMES = [
  'LICENSE.lsteamclient',
  'NOTICE',
  `detour-cx${BUILD}.bin`,
  'lsteamclient.dll',
  'lsteamclient.so',
  'steam.exe'
]

const LICENCES: Record<
  string,
  'licence-text' | 'Steamworks-SDK-License' | 'GPL-3.0' | 'BSD-3-Clause'
> = {
  'LICENSE.lsteamclient': 'licence-text',
  NOTICE: 'licence-text',
  [`detour-cx${BUILD}.bin`]: 'GPL-3.0',
  'lsteamclient.dll': 'Steamworks-SDK-License',
  'lsteamclient.so': 'Steamworks-SDK-License',
  'steam.exe': 'BSD-3-Clause'
}

const DATA = (name: string): Buffer => Buffer.from(`synthetic ${name}`)

interface ArchiveSpec {
  /** Replaces the bytes of these files. */
  replace?: Record<string, Buffer>
  /** Adds these files. */
  add?: Record<string, Buffer>
  /** Leaves these files out. */
  drop?: string[]
}

/** The five archives the cases fetch, by fixture file name. */
const ARCHIVES: Record<string, ArchiveSpec> = {
  'component-good.tar.gz': {},
  // steam.exe is two bytes shorter than its pin: the strict reader refuses the entry.
  'component-steam-exe-shorter.tar.gz': {
    replace: { 'steam.exe': Buffer.from('different bytes!!') }
  },
  // steam.exe has its pinned length and other bytes: only the extracted files' hash can tell.
  'component-steam-exe-same-size.tar.gz': {
    replace: { 'steam.exe': Buffer.from('synthetic steam.EXE') }
  },
  'component-extra-entry.tar.gz': { add: { 'extra.dll': Buffer.from('x') } },
  'component-missing-entry.tar.gz': { drop: ['NOTICE'] }
}

function buildArchive(spec: ArchiveSpec): Buffer {
  const files = NAMES.filter((n) => !spec.drop?.includes(n)).map((path) => ({
    path,
    data: spec.replace?.[path] ?? DATA(path)
  }))
  for (const [path, data] of Object.entries(spec.add ?? {})) {
    files.push({ path, data })
  }
  return buildOverlayTarGz(files)
}

/** The committed archive bytes: rebuilt first in write mode, read as committed otherwise. */
const ARCHIVE_BYTES: Record<string, Buffer> = {}
if (MODE === 'write') mkdirSync(FIXTURES, { recursive: true })
for (const [name, spec] of Object.entries(ARCHIVES)) {
  if (MODE === 'write') writeFileSync(join(FIXTURES, name), buildArchive(spec))
  ARCHIVE_BYTES[name] = readFileSync(join(FIXTURES, name))
}
const archiveBytes = (name: string): Buffer => {
  const bytes = ARCHIVE_BYTES[name]
  if (bytes === undefined) throw new Error(`no archive fixture ${name}`)
  return bytes
}

/** The catalogue entry whose archive is `archive`, its six files pinned to the good bytes. */
function entryFor(
  archive: string,
  over: Partial<SteamclientLayerCatalogueEntry> = {}
): SteamclientLayerCatalogueEntry {
  const base = lookupSteamclientLayer(BUILD)
  if (!base) throw new Error('the catalogue pins no 26.3.0.39832 build')
  const bytes = archiveBytes(archive)
  return {
    ...base,
    files: NAMES.map((path) => ({
      path,
      sha256: sha(DATA(path)),
      size: DATA(path).length,
      licence: LICENCES[path] ?? 'licence-text'
    })),
    archiveSha256: sha(bytes),
    archiveSize: bytes.length,
    ...over
  }
}

// ---------------------------------------------------------------------------------------------
// The cases
// ---------------------------------------------------------------------------------------------

/** One codesign answer, and what it does to the `.so` first. */
interface CodesignScript {
  reply: RunToolResult
  effect?: ComponentCodesignEffect
}

/** An `ensure_component` step: the entry, the fetch replies and the codesign replies, in order, as the case scripts them. */
interface EnsureStep {
  kind: 'ensure'
  /** The app folder as the caller names it; the fake HOME's own `GameLib` folder when absent. */
  appFolder?: string
  /** The CrossOver build asked for; `26.3.0.39832` when absent. */
  build?: string
  /** The catalogue entry (`null`: the catalogue pins nothing for the build); the good archive's own when absent. */
  entry?: SteamclientLayerCatalogueEntry | null
  fetch?: ComponentFetchReply[]
  codesign?: CodesignScript[]
}

interface EditStep {
  kind: 'edit'
  /** HOME-relative, the file the component left. */
  path: string
  text: string
}

type ComponentStep = EnsureStep | EditStep

interface ComponentCase {
  id: string
  tag?: GateTag
  /** Files under the fake HOME before the first step. */
  seed?: Record<string, string>
  /** A tree the case needs that text files cannot say (a link). */
  tree?: (home: string) => CloneTreeSeed
  steps: ComponentStep[]
}

const GOOD = 'component-good.tar.gz'
const OK: CodesignScript = { reply: toolReply.ok() }

/** The install of the good archive: one fetch, one unsign. */
const fresh = (over: Partial<EnsureStep> = {}): EnsureStep => ({
  kind: 'ensure',
  fetch: [{ archive: GOOD }],
  codesign: [OK],
  ...over
})

const editFile = (name: string, text: string): EditStep => ({
  kind: 'edit',
  path: `${COMPONENT_DIR}/${name}`,
  text
})

/** A fetch of one archive whose entry pins the archive as given, then the unsign. */
const failing = (
  archive: string,
  over: Partial<SteamclientLayerCatalogueEntry> = {}
): EnsureStep => ({
  kind: 'ensure',
  entry: entryFor(archive, over),
  fetch: [{ archive }],
  codesign: []
})

const CASES: ComponentCase[] = [
  {
    id: ID('fresh-install'),
    steps: [fresh()]
  },
  {
    id: ID('a-verified-cache-needs-no-fetch-and-no-tool'),
    steps: [fresh(), { kind: 'ensure' }]
  },
  {
    id: ID('a-cached-file-that-changed-is-fetched-again'),
    steps: [fresh(), editFile('steam.exe', 'tampered bytes'), fresh()]
  },
  {
    id: ID('a-cached-so-that-changed-is-fetched-again'),
    steps: [fresh(), editFile('lsteamclient.so', 'tampered bytes'), fresh()]
  },
  {
    id: ID('a-cached-dir-with-an-extra-file-is-fetched-again'),
    steps: [fresh(), editFile('x.dll', 'extra'), fresh()]
  },
  {
    id: ID('a-cached-file-of-the-right-size-and-other-bytes-is-fetched-again'),
    steps: [fresh(), editFile('steam.exe', 'synthetic steam.EXE'), fresh()]
  },
  {
    id: ID('no-catalogue-entry-for-the-build'),
    steps: [{ kind: 'ensure', entry: null }]
  },
  {
    id: ID('a-fetch-that-fails-installs-nothing'),
    steps: [
      { kind: 'ensure', fetch: [{ reject: 'status' }] },
      { kind: 'ensure', fetch: [{ reject: 'network' }] },
      { kind: 'ensure', fetch: [{ reject: 'oversize' }] }
    ]
  },
  {
    id: ID('an-archive-one-byte-larger-than-its-pin-is-refused'),
    steps: [failing(GOOD, { archiveSize: archiveBytes(GOOD).length + 1 })]
  },
  {
    id: ID('an-archive-with-the-wrong-sha256-is-refused'),
    steps: [failing(GOOD, { archiveSha256: sha(Buffer.from('not it')) })]
  },
  {
    id: ID('an-archive-with-an-unexpected-entry-is-refused'),
    steps: [failing('component-extra-entry.tar.gz')]
  },
  {
    id: ID('an-archive-entry-of-the-wrong-size-is-refused'),
    steps: [failing('component-steam-exe-shorter.tar.gz')]
  },
  {
    id: ID('an-archive-missing-an-entry-is-refused'),
    steps: [failing('component-missing-entry.tar.gz')]
  },
  {
    id: ID('an-archive-entry-of-other-bytes-fails-the-extracted-check'),
    steps: [failing('component-steam-exe-same-size.tar.gz')]
  },
  {
    id: ID('codesign-exiting-non-zero-fails-closed'),
    steps: [fresh({ codesign: [{ reply: toolReply.failed(1) }] })]
  },
  {
    id: ID('codesign-timing-out-fails-closed'),
    steps: [fresh({ codesign: [{ reply: toolReply.timedOut() }] })]
  },
  {
    id: ID('codesign-that-did-not-run-fails-closed'),
    steps: [
      fresh({
        codesign: [
          {
            reply: {
              code: null,
              stdout: '',
              stderr: '',
              timedOut: false,
              aborted: false
            }
          }
        ]
      })
    ]
  },
  {
    id: ID('a-so-that-changes-under-the-unsign-fails-closed'),
    steps: [
      fresh({ codesign: [{ reply: toolReply.ok(), effect: 'append-so' }] })
    ]
  },
  {
    id: ID('a-failed-install-leaves-nothing-and-the-next-one-installs'),
    steps: [fresh({ codesign: [{ reply: toolReply.failed(1) }] }), fresh()]
  },
  {
    id: ID('an-entry-for-another-repository-is-refused-before-any-fetch'),
    steps: [
      {
        kind: 'ensure',
        entry: (() => {
          const base = entryFor(GOOD)
          return {
            ...base,
            release: { ...base.release, repo: 'evil/GameLib' }
          }
        })()
      }
    ]
  },
  {
    id: ID('an-entry-for-another-component-id-is-refused-before-any-fetch'),
    steps: [
      {
        kind: 'ensure',
        entry: entryFor(GOOD, { id: 'steamclient-layer-cx1.2.3' })
      }
    ]
  },
  {
    id: ID('an-entry-without-a-notice-is-refused-before-any-fetch'),
    steps: [
      {
        kind: 'ensure',
        entry: (() => {
          const base = entryFor(GOOD)
          return {
            ...base,
            files: base.files.filter((f) => f.path !== 'NOTICE')
          }
        })()
      }
    ]
  },
  {
    id: ID('a-build-that-is-not-a-crossover-build-is-refused'),
    steps: [{ kind: 'ensure', build: '26.3' }]
  },
  {
    id: ID('a-relative-app-folder-is-refused'),
    steps: [{ kind: 'ensure', appFolder: 'GameLib' }]
  },
  {
    id: ID('a-linked-component-root-is-refused'),
    tree: (home) => ({
      dirs: ['elsewhere'],
      links: { [COMPONENT_ROOT]: join(home, 'elsewhere') }
    }),
    steps: [fresh({ fetch: [], codesign: [] })]
  }
]

const CASE_IDS = CASES.map((c) => c.id)

const aborts = createAbortRegistry()
// Every case supplies `runCodesign`, so the instance's own runner is never reached.
const { ensureSteamclientLayerComponent } = createSteamclientLayerInstall({
  runner: createScriptedRunner([]),
  aborts
})

async function runCase(
  p: SteamBridgeOracleProfile,
  def: ComponentCase
): Promise<{
  seed: {
    config: Record<string, unknown> | null
    files: Record<string, string>
  }
  steps: GoldenStep[]
}> {
  let seed: {
    config: Record<string, unknown> | null
    files: Record<string, string>
  } = {
    config: null,
    files: seedFiles(p, def.seed ?? {})
  }
  if (def.tree) {
    const record = seedCloneTree(p, def.tree(p.home))
    seed = { config: record.config, files: { ...seed.files, ...record.files } }
  }
  const appFolder = join(p.home, APP_FOLDER)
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
    const build = step.build ?? BUILD
    const entry = step.entry === undefined ? entryFor(GOOD) : step.entry
    const rig = createComponentRig(p, FIXTURES)
    for (const reply of step.fetch ?? []) rig.scriptFetch(reply)
    for (const run of step.codesign ?? []) {
      rig.scriptCodesign(run.reply, run.effect)
    }
    const result = await ensureSteamclientLayerComponent(
      { appFolder: folder, crossoverBuild: build },
      {
        lookupEntry: () => entry ?? undefined,
        fetchArchive: rig.fetchArchive,
        runCodesign: rig.runCodesign
      }
    )
    rig.finish()
    const tree: BottlesManifestEntry[] = bottlesManifest(p.home).filter((e) =>
      /^Library(\/|$)/.test(e.path)
    )
    steps.push({
      ...recordStep(
        p,
        'ensure_component',
        { appFolder: folder, crossoverBuild: build, entry },
        result
      ),
      tree
    })
  }
  return { seed, steps }
}

describe('steam bridge oracle: drm_component', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile(async (p) => {
      const { seed, steps } = await runCase(p, def)
      const recorded = JSON.stringify(steps)
      expect(recorded).not.toContain('/Users/')
      expect(recorded).not.toMatch(/\.partial-(?!<RANDOM>)/)
      expect(steps.length).toBeGreaterThan(0)
      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, {
          family: FAMILY,
          case: def.id,
          tag: def.tag ?? 'none',
          seed: {
            config: seed.config,
            library: null,
            stores: {},
            files: seed.files
          },
          steps
        }),
        MODE
      )
    })
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, DRM_COMPONENT_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, DRM_COMPONENT_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, DRM_COMPONENT_FLOOR)
  })

  it('names every case once', () => {
    expect(new Set(CASE_IDS).size).toBe(CASE_IDS.length)
  })
})
