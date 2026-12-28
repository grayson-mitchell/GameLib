import type { VerifyResult } from 'common/types'
import {
  pushVerifyOutcome,
  pushWineInstallFailure,
  useActionOutcomeNotice
} from '../ActionOutcomeNotice'

const notices = () => useActionOutcomeNotice.getState().notices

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
    pushVerifyOutcome('Trash Goblin', { outcome })
    expect(notices()).toEqual([
      { id: 1, kind: 'verify', title: 'Trash Goblin', outcome }
    ])
  })

  it('keeps the count of repaired files', () => {
    pushVerifyOutcome('Trash Goblin', { outcome: 'repaired', files: 3 })
    expect(notices()).toEqual([
      expect.objectContaining({ outcome: 'repaired', files: 3 })
    ])
  })

  it('queues nothing for a Verify the user stopped', () => {
    pushVerifyOutcome('Trash Goblin', { outcome: 'stopped' })
    expect(notices()).toEqual([])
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
    pushVerifyOutcome('A', { outcome: 'clean' })
    pushVerifyOutcome('B', { outcome: 'clean' })
    useActionOutcomeNotice.getState().dismiss(1)
    expect(notices()).toEqual([expect.objectContaining({ title: 'B', id: 2 })])
  })

  it('keeps five, dropping the oldest', () => {
    for (const title of ['1', '2', '3', '4', '5', '6']) {
      pushVerifyOutcome(title, { outcome: 'clean' })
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
