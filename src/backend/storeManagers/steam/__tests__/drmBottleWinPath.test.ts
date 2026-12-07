import { drmBottleWinPath } from '../gameDrmLaunch'

// Quick 261204-9n7's case for drmBottleWinPath lived in games.test.ts, which Phase 90.2 deleted
// (90.2-25); 90.2-28 merged the quick task and keeps the case here.
describe('drmBottleWinPath', () => {
  it('keeps a folder named like ..x inside drive_c (quick 261204-9n7)', () => {
    expect(drmBottleWinPath('/b/x', '/b/x/drive_c/..x/g.exe')).toBe(
      'C:\\..x\\g.exe'
    )
    expect(drmBottleWinPath('/b/x', '/b/x/drive_c/../g.exe')).toBeNull()
  })
})
