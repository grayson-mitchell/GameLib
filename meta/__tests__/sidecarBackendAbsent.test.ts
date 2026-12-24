/**
 * The absence gate for the trees Phase 98.5 and Phase 99 deleted (RET-01, ROADMAP SC4): `src/backend` is empty.
 *
 * It lives in the Meta project because the Backend jest project went with the
 * tree, and a deleted tree must still not come back after that.
 */
import { execFileSync } from 'node:child_process'
import { existsSync } from 'node:fs'
import path from 'node:path'

const REPO_ROOT = path.resolve(__dirname, '..', '..')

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

/** Every tracked path under `src/backend`, tests included: a deleted tree coming back. */
function backendFiles(lsFiles: readonly string[]): string[] {
  return lsFiles.filter((file) => file.startsWith('src/backend/'))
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
  test('a planted file under src/backend is reported, tests included', () => {
    const planted = [
      'src/backend/sidecar/bootstrap.ts',
      'src/backend/planted.test.ts',
      'src/backend/bridge/allowlist.json',
      'src/common/types.ts'
    ]
    expect(backendFiles(planted)).toEqual([
      'src/backend/sidecar/bootstrap.ts',
      'src/backend/planted.test.ts',
      'src/backend/bridge/allowlist.json'
    ])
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
  test('git ls-files src/backend is empty', () => {
    expect(backendFiles(gitLsFiles('src/backend'))).toEqual([])
  })

  test.each(DELETED_FILES)('%s does not exist', (file) => {
    expect(existsSync(path.join(REPO_ROOT, file))).toBe(false)
  })

  test('no SC4 module name is tracked under src/', () => {
    const listing = gitLsFiles('src')
    expect(revivedModules(listing)).toEqual([])
  })
})
