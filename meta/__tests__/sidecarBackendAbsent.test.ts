/**
 * The absence gate for the trees Phase 98.5 deleted (RET-01, ROADMAP SC4).
 *
 * It lives in the Meta project because Phase 99 deletes the Backend jest
 * project, and a deleted tree must still not come back after that.
 */
import { execFileSync } from 'node:child_process'
import { existsSync, readFileSync } from 'node:fs'
import path from 'node:path'

import { stripSourceComments } from '../../src/backend/testUtils/stripSourceComments'

const REPO_ROOT = path.resolve(__dirname, '..', '..')

/**
 * The `## KEEP` list of `98.5-deletion-census.md`: every code file under
 * `src/backend` that is not a test. Phase 99 relocates the helpers the Meta
 * project still imports (such as `censusFloor`, `infoPortGate` and
 * `steamBridgeHelperWire`) and empties this list when it deletes `src/backend`.
 */
const SURVIVORS: readonly string[] = [
  // reached from a production root outside src/backend
  'src/backend/logger/constants.ts',
  'src/backend/logger/forwarder.ts',
  'src/backend/logger/index.ts',
  'src/backend/logger/stringifyLogValue.ts',
  'src/backend/logger/targetWriter.ts',
  'src/backend/logger/types.ts',
  'src/backend/scanners/scanTypes.ts',
  'src/backend/schemas.ts',
  'src/backend/storeManagers/steam/localFiles/steamFilesTypes.ts',
  'src/backend/testUtils/fakeHomeProfile.ts',
  'src/backend/testUtils/stripSourceComments.ts',
  'src/backend/testUtils/tauriShellSource.ts',
  // pure testUtils helpers a surviving test imports
  'src/backend/testUtils/censusFloor.ts',
  'src/backend/testUtils/gameInfoFixtures.ts',
  'src/backend/testUtils/indexed.ts',
  'src/backend/testUtils/infoPortGate.ts',
  'src/backend/testUtils/ipcDomainParse.ts',
  'src/backend/testUtils/ipcRegistrationScan.ts',
  'src/backend/testUtils/ipcSchemaFixtures.ts',
  'src/backend/testUtils/portSliceGate.ts',
  'src/backend/testUtils/rawRecursiveDeletes.ts',
  'src/backend/testUtils/roadmapPhases.ts',
  'src/backend/testUtils/rustQuoteBalance.ts',
  'src/backend/testUtils/steamBridgeHelperWire.ts',
  'src/backend/testUtils/storeSchemaVersions.ts',
  'src/backend/testUtils/humbleFixtureScan/literalScan.ts',
  // the Backend jest project itself
  'src/backend/jest.config.js',
  'src/backend/jest.globalSetup.js',
  'src/backend/jest.setupContainment.ts'
]

const DELETED_FILES: readonly string[] = [
  'src/common/types/ipc/rustInvoke.ts',
  'src-tauri/src/sidecar.rs',
  'src-tauri/src/rust_dispatch.rs',
  'src-tauri/src/sidecar_served_ledger.rs'
]

const DELETED_MODULE_NAMES: readonly string[] = [
  'processGuards',
  'legacyZoomDataCleanup',
  'nativeImageShim',
  'quitHandler',
  'protocol',
  'bootstrap'
]

function backendProductionFiles(lsFiles: readonly string[]): string[] {
  return lsFiles.filter(
    (file) =>
      file.startsWith('src/backend/') &&
      /\.(ts|tsx|cjs|js)$/.test(file) &&
      !file.includes('/__tests__/') &&
      !file.includes('.test.')
  )
}

/** Production files that no SURVIVORS entry names: a deleted tree coming back. */
function unexpectedBackendFiles(lsFiles: readonly string[]): string[] {
  return backendProductionFiles(lsFiles).filter(
    (file) => !SURVIVORS.includes(file)
  )
}

/** SURVIVORS entries the tree no longer tracks: the list must shrink with it. */
function staleSurvivors(lsFiles: readonly string[]): string[] {
  const tracked = new Set(lsFiles)
  return SURVIVORS.filter((file) => !tracked.has(file))
}

function importsAnything(source: string): boolean {
  return /\bimport\b|\brequire\s*\(/.test(stripSourceComments(source))
}

function revivedModules(lsFiles: readonly string[]): string[] {
  return lsFiles.filter(
    (file) =>
      file.startsWith('src/') &&
      DELETED_MODULE_NAMES.some((name) => path.basename(file) === `${name}.ts`)
  )
}

function gitLsFiles(root: string): string[] {
  return execFileSync('git', ['ls-files', root], {
    cwd: REPO_ROOT,
    encoding: 'utf8'
  })
    .split('\n')
    .filter(Boolean)
}

describe('the detectors', () => {
  test('a planted production file is reported and a planted test is not', () => {
    const planted = [
      ...SURVIVORS,
      'src/backend/sidecar/bootstrap.ts',
      'src/backend/sidecar/__tests__/planted.test.ts',
      'src/backend/planted.test.ts',
      'src/backend/bridge/allowlist.json'
    ]
    expect(unexpectedBackendFiles(planted)).toEqual([
      'src/backend/sidecar/bootstrap.ts'
    ])
  })

  test('a SURVIVORS entry missing from the listing is reported', () => {
    const planted = SURVIVORS.filter((file) => file !== SURVIVORS[0])
    expect(staleSurvivors(planted)).toEqual([SURVIVORS[0]])
  })

  test('a planted import or require fails and a commented one passes', () => {
    expect(importsAnything("import fs from 'fs'\n")).toBe(true)
    expect(importsAnything("const fs = require('fs')\n")).toBe(true)
    expect(importsAnything("await import('./bootstrap')\n")).toBe(true)
    expect(
      importsAnything(
        "// import fs from 'fs'\n/* require('fs') */\nexport {}\n"
      )
    ).toBe(false)
  })

  test('a planted SC4 module name is reported', () => {
    expect(
      revivedModules([
        'src/backend/sidecar/processGuards.ts',
        'src/sidecar/bootstrap.ts',
        'src/common/types/protocol.d.ts'
      ])
    ).toEqual([
      'src/backend/sidecar/processGuards.ts',
      'src/sidecar/bootstrap.ts'
    ])
  })
})

describe('the live tree', () => {
  const backendListing = gitLsFiles('src/backend')

  test('src/backend holds no production file outside SURVIVORS', () => {
    expect(unexpectedBackendFiles(backendListing)).toEqual([])
  })

  test('every SURVIVORS entry is tracked', () => {
    expect(staleSurvivors(backendListing)).toEqual([])
  })

  test('the sidecar stub imports nothing', () => {
    const source = readFileSync(
      path.join(REPO_ROOT, 'src/sidecar/index.ts'),
      'utf8'
    )
    expect(source).toContain('__GAMELIB_SIDECAR_READY__')
    expect(importsAnything(source)).toBe(false)
  })

  test.each(DELETED_FILES)('%s does not exist', (file) => {
    expect(existsSync(path.join(REPO_ROOT, file))).toBe(false)
  })

  test('no SC4 module name is tracked under src/', () => {
    const listing = gitLsFiles('src')
    expect(listing).toContain('src/sidecar/index.ts')
    expect(revivedModules(listing)).toEqual([])
  })
})
