/**
 * The download queue's channels are the Rust shell's (93-17, D-10): the `downloads` slice of
 * `nativeChannels.json`. Their behaviour is tested in `downloads_dispatch.rs` and the
 * `gamelib-downloads` crate. What is pinned here is the sidecar's half: none of the seven is
 * registered on it, so each channel has one owner and there is no fallback.
 */
import { readFileSync, readdirSync } from 'fs'
import { join } from 'path'

import { stripSourceComments as stripComments } from 'backend/testUtils/stripSourceComments'

const CHANNELS = [
  'install',
  'updateGame',
  'getDMQueueInformation',
  'removeFromDMQueue',
  'pauseCurrentDownload',
  'resumeCurrentDownload',
  'cancelDownload'
]

const sidecarDir = join(__dirname, '..')
const sources = readdirSync(sidecarDir)
  .filter((file) => file.endsWith('.ts'))
  .map((file) => ({
    file,
    code: stripComments(readFileSync(join(sidecarDir, file), 'utf-8'))
  }))

describe('download-queue channels', () => {
  const manifest = JSON.parse(
    readFileSync(
      join(__dirname, '../../../common/types/ipc/nativeChannels.json'),
      'utf-8'
    )
  ) as { channels: Record<string, { slice: string }> }

  it('the native downloads slice is exactly the seven channels', () => {
    const owned = Object.entries(manifest.channels)
      .filter(([, spec]) => spec.slice === 'downloads')
      .map(([name]) => name)
    expect(owned.sort()).toEqual([...CHANNELS].sort())
  })

  it.each(CHANNELS)('%s is registered by no sidecar module', (channel) => {
    const registration = new RegExp(
      `\\.(?:handle|on|once)\\(\\s*['"\`]${channel}['"\`]`
    )
    const owners = sources
      .filter(({ code }) => registration.test(code))
      .map(({ file }) => file)
    expect(owners).toEqual([])
  })

  it('the registration pattern finds a channel the sidecar does register', () => {
    const owners = sources.filter(({ code }) =>
      // 98.2-11: the control was `uninstall`, native now. 98.2-22: then `checkGameUpdates`, native now; `health` is the
      // sidecar's for as long as the sidecar runs.
      /\.(?:handle|on|once)\(\s*['"`]health['"`]/.test(code)
    )
    expect(owners.map(({ file }) => file)).toContain('handlers.ts')
  })

  it('REQ-32-08 source gate: no file under src/backend/sidecar/ imports the real electron module', () => {
    for (const { code } of sources) {
      expect(code).not.toMatch(/from ['"]electron['"]/)
      expect(code).not.toMatch(/require\(['"]electron['"]\)/)
    }
  })
})
