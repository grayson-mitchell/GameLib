/**
 * Tests from quick-260821-le0 that outlived the TypeScript they once drove: the Apple Silicon host gate and the
 * "Remove all copies" IPC seam census. The copy removal itself is Rust's (`steambridge_remove_all_copies`), and its
 * TypeScript primitives (`library/acfState.ts`, `bridgeBottleLifecycle.ts`) were deleted in 98.3-16 once no production
 * code imported them.
 */

// Plain 'fs' (not 'node:fs', not 'graceful-fs') is never mocked in this file
// — used ONLY by the IPC-seam census test below to read real source
// files off disk.
import { readFileSync as readSourceFile } from 'fs'
import { join } from 'path'

// ── backend/constants/environment mock — mutable double. Defaults to a
// confirmed Apple Silicon Mac; the dedicated host-gate describe block
// re-requires the REAL module in isolation and never touches this mock.
jest.mock('backend/constants/environment', () => ({
  isWindows: false,
  isMac: true,
  isLinux: false,
  isAppleSiliconMac: true
}))

// NOTE: no file-local `jest.mock('os', ...)` here. `jest.setupContainment.ts`
// (a global `setupFiles` entry, applied to EVERY src/backend test) already
// installs a file-registry-level mock for both the `'os'` and `'node:os'`
// specifiers (`mockOsFactory` — see that file's CR-02 docstring), because
// Node core-module exports are non-configurable getters under CJS require().
// A second, file-local `jest.mock('os', ...)` here would collide with that
// registration. Its factory forwards every export other than
// `homedir`/`userInfo` from `jest.requireActual('os')` through an object
// spread, so `cpus` on it CAN be spied with
// `jest.spyOn(jest.requireMock('os'), 'cpus')` inside `loadWithHost()`.

// ── Task 1: isAppleSiliconMac host gate ──────────────────────────────────────
describe('isAppleSiliconMac (host gate)', () => {
  /**
   * D-14 (Phase 34.18 Plan 05): the Intel-detection constant this RED-proof
   * originally pinned was removed from backend/constants/environment.ts, so
   * the RED-proof below can no longer read a real Intel-detection export off
   * the module. The unsafe negation it pins is computed LOCALLY, directly
   * from the same mocked `cpus()` model
   * string `loadWithHost` supplies to the real module — expressing the exact
   * shape `isAppleSiliconMac` must never be rewritten as (D-12): a bare
   * negation of an Intel substring match, which does not fail closed on an
   * empty/unknown CPU model.
   */
  function negatedIntelProbe(cpuModel: string | null | undefined): boolean {
    return !(cpuModel ?? '').includes('Intel')
  }

  /**
   * Re-requires backend/constants/environment in isolation with `os.cpus()`
   * / `process.platform` / `process.arch` mocked for exactly this call —
   * the module computes its exports once at load time, so each scenario
   * needs a fresh module instance.
   */
  function loadWithHost(opts: {
    platform: string
    arch: string
    cpuModel?: string | null
  }): { isAppleSiliconMac: boolean } {
    let result!: { isAppleSiliconMac: boolean }
    // Node core modules' real namespace exports are non-configurable in
    // this jest environment — `jest.spyOn` directly on `require('os')`
    // throws "Cannot redefine property: cpus" (see jest.setupContainment.ts's
    // CR-02 docstring). But `jest.requireMock('os')` here resolves to
    // containment's OWN plain-object mock (a fresh object built via
    // `{ ...jest.requireActual('os'), homedir: ..., userInfo: ... }`) —
    // ordinary object-spread properties ARE configurable, so spying on
    // THAT object's `cpus` works, without redeclaring the module mock.
    const osMock = jest.requireMock<{ cpus: () => unknown }>('os')
    const cpusSpy = jest
      .spyOn(osMock, 'cpus')
      .mockReturnValue(
        opts.cpuModel === null ? [] : [{ model: opts.cpuModel ?? '' }]
      )
    jest.isolateModules(() => {
      const originalPlatform = process.platform
      const originalArch = process.arch
      Object.defineProperty(process, 'platform', {
        value: opts.platform,
        configurable: true
      })
      Object.defineProperty(process, 'arch', {
        value: opts.arch,
        configurable: true
      })
      try {
        // requireActual (not require) is load-bearing: this test file has
        // a top-level jest.mock('backend/constants/environment', ...)
        // static double (for the Task 2 install() describe block below),
        // which would otherwise shadow every require() of this module —
        // including inside isolateModules — with the static mock instead
        // of evaluating the REAL module against the host fixture above.
        // 'os' stays mocked (via containment's setupFiles-level mock) even
        // through requireActual, since requireActual only bypasses the
        // mock for the module explicitly named — not its transitive deps.
        result = jest.requireActual('backend/constants/environment')
      } finally {
        Object.defineProperty(process, 'platform', {
          value: originalPlatform,
          configurable: true
        })
        Object.defineProperty(process, 'arch', {
          value: originalArch,
          configurable: true
        })
      }
    })
    cpusSpy.mockRestore()
    return result
  }

  it('darwin + arm64 -> true', () => {
    expect(
      loadWithHost({ platform: 'darwin', arch: 'arm64', cpuModel: 'Apple M2' })
        .isAppleSiliconMac
    ).toBe(true)
  })

  it('darwin + x64 Rosetta VirtualApple model -> true', () => {
    expect(
      loadWithHost({
        platform: 'darwin',
        arch: 'x64',
        cpuModel: 'VirtualApple @ 2.50GHz processor'
      }).isAppleSiliconMac
    ).toBe(true)
  })

  it('darwin + x64 Intel model -> false (RED-proof target case 1)', () => {
    const cpuModel = 'Intel(R) Core(TM) i7-9750H CPU @ 2.60GHz'
    const loaded = loadWithHost({ platform: 'darwin', arch: 'x64', cpuModel })
    expect(loaded.isAppleSiliconMac).toBe(false)
    // The unsafe negation gets this host right BY ACCIDENT — this is the
    // case a negated-Intel-probe implementation would get right, so it
    // alone cannot prove the positive-probe requirement; the empty-model
    // case below is the one that actually distinguishes the two
    // implementations.
    expect(negatedIntelProbe(cpuModel)).toBe(false)
  })

  it('darwin + x64 empty model string -> false, fails closed (RED-proof target case 2)', () => {
    const cpuModel = ''
    expect(
      loadWithHost({ platform: 'darwin', arch: 'x64', cpuModel })
        .isAppleSiliconMac
    ).toBe(false)
    // The unsafe negation gets this host WRONG: 'Intel'.includes('') is
    // false, so the negation is TRUE — the exact false-positive D-14 exists
    // to prevent (it would wrongly fire the destructive auto-removal).
    expect(negatedIntelProbe(cpuModel)).toBe(true)
  })

  it('darwin + x64 cpus() returning [] -> false, fails closed', () => {
    expect(
      loadWithHost({ platform: 'darwin', arch: 'x64', cpuModel: null })
        .isAppleSiliconMac
    ).toBe(false)
  })

  it('non-darwin (win32) -> false regardless of arch', () => {
    expect(
      loadWithHost({ platform: 'win32', arch: 'arm64', cpuModel: 'Apple M2' })
        .isAppleSiliconMac
    ).toBe(false)
  })

  it('non-darwin (linux) -> false regardless of arch', () => {
    expect(
      loadWithHost({ platform: 'linux', arch: 'arm64', cpuModel: 'Apple M2' })
        .isAppleSiliconMac
    ).toBe(false)
  })

  /**
   * Mandatory RED-proof (D-14, plan Task 1 hard requirement + verification
   * step 5), rewritten (Phase 34.18 Plan 05) to OUTLIVE the now-removed
   * Intel-detection constant: a negated-Intel-substring-match implementation
   * must FAIL the Intel and empty-model cases above. Proven here directly
   * by evaluating the negated expression against the same host fixtures
   * `loadWithHost` supplies to the real `isAppleSiliconMac`, so this test is
   * self-verifying without requiring a real source edit+revert — if this
   * assertion itself were ever wrong, the case above (asserting
   * isAppleSiliconMac===false) would also be wrong, and would already be
   * failing.
   */
  it('RED-proof: a negated-Intel-probe implementation gets the Intel and empty-model cases WRONG', () => {
    const intelCpuModel = 'Intel(R) Core(TM) i7-9750H CPU @ 2.60GHz'
    const intelHost = loadWithHost({
      platform: 'darwin',
      arch: 'x64',
      cpuModel: intelCpuModel
    })
    expect(negatedIntelProbe(intelCpuModel)).toBe(false) // correct (matches real impl)
    expect(intelHost.isAppleSiliconMac).toBe(false)

    // The real isAppleSiliconMac fails closed on an empty cpus() model —
    // proving a negated-Intel-probe implementation is not just wrong but
    // UNSAFE for the empty-model host this gate must protect against.
    expect(() =>
      loadWithHost({ platform: 'darwin', arch: 'x64', cpuModel: '' })
    ).not.toThrow()
    const emptyModelHost = loadWithHost({
      platform: 'darwin',
      arch: 'x64',
      cpuModel: ''
    })
    // A negated-Intel-probe for an empty model: 'Intel'.includes match on
    // '' is false, so the negation is TRUE — the WRONG answer (real
    // isAppleSiliconMac is false here, fails closed).
    expect(negatedIntelProbe('')).toBe(true)
    expect(emptyModelHost.isAppleSiliconMac).toBe(false)
  })
})

// A source-level assertion (not just a passing behavioral test) that the
// channel string is wired into all THREE surviving seam files this repo requires for
// any IPC handler (installFormIpc.ts's own persistBottleWineVersion is the
// established precedent) — comment-only occurrences (e.g. a stray mention in
// a docstring) do not count, so this cannot be satisfied by documenting the
// feature without registering it.
describe('steamRemoveAllCopies IPC seam census (Task 3)', () => {
  // Phase 35 Plan 14 deleted `src/backend/main.ts`, so the seam census is THREE files, not
  // four. The count is re-derived here rather than left stale: a census whose stated number
  // no longer matches its list is exactly how this repo has previously lost coverage in the
  // OTHER direction -- the list shrinks, the number does not, and nobody notices which seam
  // stopped being checked. The three surviving seams are the type declaration, the Rust
  // router entry and the preload invoker, which is the full path a channel now travels.
  // 98.3-03 (2026-12-21): the channel is native -- `steamAuth.ts` -> `native.ts` and the
  // sidecar registration -> `native_router.rs`.
  const SEAM_FILES = [
    'src/common/types/ipc/native.ts',
    'src-tauri/src/native_router.rs',
    'src/preload/api/steam.ts'
  ]

  it('the steamRemoveAllCopies channel string appears in non-comment code in all three surviving IPC seam files', () => {
    const repoRoot = join(__dirname, '..', '..', '..', '..', '..')

    for (const relPath of SEAM_FILES) {
      const contents = readSourceFile(join(repoRoot, relPath), 'utf-8')
      const codeOnly = contents
        .split('\n')
        .filter((line) => {
          const trimmed = line.trim()
          return !trimmed.startsWith('//') && !trimmed.startsWith('*')
        })
        .join('\n')

      expect(codeOnly).toEqual(expect.stringContaining('steamRemoveAllCopies'))
    }
  })
})
