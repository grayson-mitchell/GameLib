/**
 * The renderer's view of a verdict (`toView`). The bridge arm of the verdict and its v4 cache record were deleted in
 * 97.3-09: Rust computes them (`gamelib-steamlaunch`, replayed by its `golden_direct_launch`).
 */
import { toView } from '../directLaunchVerdictCore'

describe('toView', () => {
  test('drops the launch plan', () => {
    expect(
      toView({
        applies: true,
        kind: 'bridge',
        warning: 'steam-api',
        launch: { args: ['-x'] }
      })
    ).toEqual({ applies: true, kind: 'bridge', warning: 'steam-api' })
    expect(toView({ applies: false, reason: 'steam-drm' })).toEqual({
      applies: false,
      reason: 'steam-drm'
    })
  })
})
