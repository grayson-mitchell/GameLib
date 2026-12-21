import { resolveAppInfo } from '../appInfo'
import pkgJson from '../../../../package.json'

describe('resolveAppInfo', () => {
  it('returns name, version and packaged flag', () => {
    const info = resolveAppInfo({
      platform: 'darwin',
      osRelease: '24.0.0',
      isPackaged: true
    })
    expect(info.name).toBe('GameLib')
    expect(info.version).toBe(pkgJson.version ?? '0.0.0')
    expect(info.isPackaged).toBe(true)
  })
})
