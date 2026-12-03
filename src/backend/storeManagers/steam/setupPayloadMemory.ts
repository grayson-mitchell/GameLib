/**
 * The bottle installer's whole-download memory (quick 261203-nww).
 *
 * Remembers the size of the `SteamSetup.exe` this run finished downloading, so a re-provision
 * reuses it and anything else at the path is downloaded again first. It is memory, not a marker
 * file: a file found at the path may be what a killed run or an older build left half joined
 * (`downloadFile` joins its chunks into the final path in place), and only a download this run
 * finished is known to be whole. The Rust model is `ClientSetup::fetch_payload` in
 * `gamelib-steamsvc` (quick 261203-7fy), copied rule for rule: one call at a time, keep the file
 * only when its size is the one remembered, forget the size before each download, remember the
 * size on disk after it.
 *
 * The state lives in a `create*()` closure on the boot's one `SteamLaunchRuntime`, because the
 * module-state census forbids module state in `src/backend`. It holds no timer and no handle
 * (sidecar exit contract). Phase 96 deletes this module when it ports `provisionBottle.ts` to
 * Rust, and the port copies `fetch_payload`.
 */
import { statSync } from 'graceful-fs'

export interface SetupPayloadMemory {
  /**
   * Makes sure `dest` holds a file this memory saw downloaded whole, and calls `download` only
   * when it does not. Calls run one at a time, in call order. A rejected `download` rejects the
   * call with the same error and leaves nothing remembered.
   */
  fetchWhole(dest: string, download: () => Promise<void>): Promise<void>
}

export interface SetupPayloadMemoryDeps {
  /** Size of the regular file at `path`, or `undefined` for no file, a non-file, or an error. */
  sizeOf?: (path: string) => number | undefined
}

function regularFileSize(path: string): number | undefined {
  try {
    const stat = statSync(path, { throwIfNoEntry: false })
    return stat && stat.isFile() ? stat.size : undefined
  } catch {
    return undefined
  }
}

export function createSetupPayloadMemory(
  deps: SetupPayloadMemoryDeps = {}
): SetupPayloadMemory {
  const sizeOf = deps.sizeOf ?? regularFileSize
  let wholeSize: number | undefined
  let tail: Promise<void> = Promise.resolve()

  return {
    fetchWhole(dest, download) {
      const run = tail.then(async () => {
        if (wholeSize !== undefined && sizeOf(dest) === wholeSize) return
        wholeSize = undefined
        await download()
        wholeSize = sizeOf(dest)
      })
      tail = run.catch(() => undefined)
      return run
    }
  }
}
