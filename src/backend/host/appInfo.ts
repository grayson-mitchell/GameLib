/**
 * App name, version and packaged flag (D-66.3-01). Pure: no module state.
 */

// Static import, the pattern the deleted `utils/systeminfo/heroicVersion.ts` used: `npm_package_version`
// is UNSET in the packaged SEA sidecar binary, so reading it would report '0.0.0'.
import pkgJson from '../../../package.json'

export interface AppInfo {
  name: string
  version: string
  isPackaged: boolean
}

export function resolveAppInfo(deps: {
  platform: NodeJS.Platform
  osRelease: string
  isPackaged: boolean
}): AppInfo {
  return {
    name: 'GameLib',
    version: pkgJson.version ?? '0.0.0',
    isPackaged: deps.isPackaged
  }
}
