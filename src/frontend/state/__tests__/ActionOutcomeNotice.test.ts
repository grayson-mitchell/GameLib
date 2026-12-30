import type { VerifyResult } from 'common/types'
import {
  pushVerifyOutcome,
  pushWineInstallFailure,
  useActionOutcomeNotice
} from '../ActionOutcomeNotice'

const notices = () => useActionOutcomeNotice.getState().notices

const verified = (appName: string, title = 'Trash Goblin') =>
  ({ appName, runner: 'gog', title }) as const
const GOBLIN = verified('1234')

beforeEach(() => {
  useActionOutcomeNotice.setState({ notices: [], nextId: 1 })
})

describe('ActionOutcomeNotice store', () => {
  it.each<VerifyResult['outcome']>([
    'clean',
    'repaired',
    'finished',
    'unconfirmed',
    'failed',
    'busy',
    'handedOffToSteam',
    'offline'
  ])('queues a Verify that ended %s', (outcome) => {
    pushVerifyOutcome(GOBLIN, { outcome })
    expect(notices()).toEqual([{ id: 1, kind: 'verify', ...GOBLIN, outcome }])
  })

  it('keeps the count of repaired files', () => {
    pushVerifyOutcome(GOBLIN, { outcome: 'repaired', files: 3 })
    expect(notices()).toEqual([
      expect.objectContaining({ outcome: 'repaired', files: 3 })
    ])
  })

  it('queues nothing for a Verify the user stopped', () => {
    pushVerifyOutcome(GOBLIN, { outcome: 'stopped' })
    expect(notices()).toEqual([])
  })

  it('replaces an earlier Verify notice of the same game only', () => {
    pushWineInstallFailure('Wine-GE-9')
    pushVerifyOutcome(GOBLIN, { outcome: 'failed' })
    pushVerifyOutcome(verified('5678', 'Other'), { outcome: 'failed' })
    pushVerifyOutcome(GOBLIN, { outcome: 'clean' })

    expect(notices()).toEqual([
      { id: 1, kind: 'wineInstall', version: 'Wine-GE-9' },
      expect.objectContaining({ id: 3, appName: '5678', outcome: 'failed' }),
      { id: 4, kind: 'verify', ...GOBLIN, outcome: 'clean' }
    ])
  })

  it('keeps apart two games that share a title or an app name', () => {
    pushVerifyOutcome(GOBLIN, { outcome: 'failed' })
    pushVerifyOutcome(verified('5678'), { outcome: 'clean' })
    pushVerifyOutcome({ ...GOBLIN, runner: 'steam' }, { outcome: 'clean' })

    expect(notices()).toHaveLength(3)
  })

  it('keeps the earlier notice when the next Verify is stopped', () => {
    pushVerifyOutcome(GOBLIN, { outcome: 'failed' })
    pushVerifyOutcome(GOBLIN, { outcome: 'stopped' })

    expect(notices()).toEqual([
      expect.objectContaining({ id: 1, outcome: 'failed' })
    ])
  })

  it('queues a failed Wine install with and without its step', () => {
    pushWineInstallFailure('Proton-CachyOS-latest', 'unpack')
    pushWineInstallFailure('Wine-GE-9')
    expect(notices()).toEqual([
      {
        id: 1,
        kind: 'wineInstall',
        version: 'Proton-CachyOS-latest',
        step: 'unpack'
      },
      { id: 2, kind: 'wineInstall', version: 'Wine-GE-9' }
    ])
  })

  it('dismisses one notice only', () => {
    pushVerifyOutcome(verified('1', 'A'), { outcome: 'clean' })
    pushVerifyOutcome(verified('2', 'B'), { outcome: 'clean' })
    useActionOutcomeNotice.getState().dismiss(1)
    expect(notices()).toEqual([expect.objectContaining({ title: 'B', id: 2 })])
  })

  it('keeps five, dropping the oldest', () => {
    for (const title of ['1', '2', '3', '4', '5', '6']) {
      pushVerifyOutcome(verified(title, title), { outcome: 'clean' })
    }
    expect(notices().map((n) => (n.kind === 'verify' ? n.title : ''))).toEqual([
      '2',
      '3',
      '4',
      '5',
      '6'
    ])
  })
})
