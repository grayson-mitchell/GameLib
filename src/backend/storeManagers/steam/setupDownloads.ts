// quick 261027-tot: first-run Steam setup payload downloads (native Steam
// client installer; SteamSetup.exe for the CrossOver bottle) are not
// DM-queue work, so they report progress through their own one-way push,
// `steamSetupDownloadProgress`, which the Downloads view renders as a
// "Setup" section. The payload is {kind,state,bytes,percent} only -- the
// url and destination path are never emitted.
//
// No timer here: downloadFile already throttles its progressCallback to 1/s,
// so this adds no handle (sidecar exit contract).

import { downloadFile } from 'backend/utils'
import type { SteamSetupDownloadKind } from 'common/types/steam'
import type { SendFrontendMessage } from '../../host/frontendMessage'

const clampPercent = (n: number): number => {
  if (!Number.isFinite(n)) return 0
  return Math.min(100, Math.max(0, Math.round(n)))
}

/**
 * Downloads `opts.url` to `opts.dest`, reporting progress as `steamSetupDownloadProgress`.
 *
 * Contract: a resolved call means `dest` holds the whole file. A rejected call, or one the process
 * dies in, can leave a cut file at `dest`, because `downloadFile` joins its chunks into `dest` in
 * place. So a caller never trusts a file merely because it is at `dest`: `provisionBottle` goes
 * through the boot's `SetupPayloadMemory` (quick 261203-nww).
 */
export async function downloadSetupPayload(
  deps: { sendFrontendMessage: SendFrontendMessage },
  kind: SteamSetupDownloadKind,
  opts: { url: string; dest: string }
): Promise<void> {
  let lastBytes = 0
  deps.sendFrontendMessage('steamSetupDownloadProgress', {
    kind,
    state: 'running',
    bytes: 0,
    percent: 0
  })
  try {
    await downloadFile({
      url: opts.url,
      dest: opts.dest,
      progressCallback: (bytes, _speed, percentage) => {
        lastBytes = bytes
        deps.sendFrontendMessage('steamSetupDownloadProgress', {
          kind,
          state: 'running',
          bytes,
          percent: clampPercent(percentage)
        })
      }
    })
  } catch (error) {
    deps.sendFrontendMessage('steamSetupDownloadProgress', {
      kind,
      state: 'error',
      bytes: lastBytes,
      percent: 0
    })
    throw error
  }
  deps.sendFrontendMessage('steamSetupDownloadProgress', {
    kind,
    state: 'done',
    bytes: lastBytes,
    percent: 100
  })
}
