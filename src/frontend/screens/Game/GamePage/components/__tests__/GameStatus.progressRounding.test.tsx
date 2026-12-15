/**
 * quick/261207-h4c: the game-page status line shows a whole-number percent and
 * a whole-number MB/MiB amount while a game installs, updates or repairs.
 *
 * Same no-jsdom pattern as GameStatus.redistSpinner.test.tsx: react's
 * useContext and react-i18next are mocked so GameStatus can be invoked as a
 * plain function and its returned element tree searched.
 */
import type { ReactElement } from 'react'
import { GameInfo, InstallProgress } from 'common/types'

let mockContext: {
  runner: string
  is: Record<string, boolean>
  statusContext?: string
} = { runner: 'legendary', is: {} }

jest.mock('react', () => ({
  ...jest.requireActual<typeof import('react')>('react'),
  useContext: () => mockContext
}))

jest.mock('react-i18next', () => {
  const { faithfulReactI18next } = jest.requireActual<
    typeof import('./faithfulTranslate')
  >('./faithfulTranslate')
  return faithfulReactI18next()
})

jest.mock('frontend/state/BottleLaunchWaiting', () => ({
  ...jest.requireActual<typeof import('frontend/state/BottleLaunchWaiting')>(
    'frontend/state/BottleLaunchWaiting'
  ),
  useBottleLaunchWaiting: () => undefined
}))

jest.mock('@mui/material', () => ({
  LinearProgress: 'progress',
  CircularProgress: 'spinner'
}))
jest.mock('frontend/helpers', () => ({ getProgress: () => 0 }))

jest.mock('../SteamUpdateInfo', () => ({
  __esModule: true,
  default: () => null
}))

import GameStatus from '../GameStatus'

function collectText(node: unknown): string {
  if (node === null || node === undefined || typeof node === 'boolean')
    return ''
  if (typeof node === 'string' || typeof node === 'number') return String(node)
  if (Array.isArray(node)) return node.map(collectText).join(' ')
  const el = node as ReactElement
  if (el.props && 'children' in el.props) {
    return collectText((el.props as { children: unknown }).children)
  }
  return ''
}

function render(
  runner: string,
  progress: InstallProgress,
  isInstalled = false
): string {
  const gameInfo = {
    app_name: 'game',
    runner,
    is_installed: isInstalled
  } as unknown as GameInfo
  return collectText(
    GameStatus({
      gameInfo,
      progress,
      handleUpdate: () => undefined,
      hasUpdate: false
    }) as ReactElement
  )
}

describe('GameStatus whole-number progress (quick/261207-h4c)', () => {
  it('rounds the install line for the no-space MB shape', () => {
    mockContext = { runner: 'legendary', is: { installing: true } }
    const text = render('legendary', {
      percent: 42.57,
      bytes: '123.45MB',
      eta: '00:01:02'
    })
    expect(text).toContain('Installing 42% [123MB]')
    expect(text).not.toContain('42.57')
    expect(text).not.toContain('123.45')
  })

  it('rounds the install line for the steam MiB shape', () => {
    mockContext = { runner: 'steam', is: { installing: true } }
    const text = render('steam', {
      percent: 42.57,
      bytes: '123.45 MiB',
      eta: ''
    })
    expect(text).toContain('42% [123 MiB]')
  })

  it('rounds the repairing line', () => {
    mockContext = { runner: 'legendary', is: { reparing: true } }
    const text = render('legendary', { percent: 42.57, bytes: '', eta: '' })
    expect(text).toContain('Repairing Game, please wait 42%')
    expect(text).not.toContain('42.57')
  })

  // 95.3-23 (G-95.3-21-D): the repair reset sends a zero percent, which must read as the
  // indeterminate "..." and not as "0%" (and not as a stale 100%).
  it('reads a zero repairing percent as the indeterminate "..."', () => {
    mockContext = { runner: 'steam', is: { reparing: true } }
    const text = render('steam', { percent: 0, bytes: '0.00MB', eta: '' })
    expect(text).toContain('Repairing Game, please wait ...')
    expect(text).not.toContain('0%')
  })

  it('rounds the update-verifying line', () => {
    mockContext = { runner: 'legendary', is: { updating: true } }
    const text = render(
      'legendary',
      { percent: 42.57, bytes: '123.45MB', eta: 'verifying' },
      true
    )
    expect(text).toContain('Repairing Game, please wait: 42 [123MB]')
    expect(text).not.toContain('42.57')
    expect(text).not.toContain('123.45')
  })

  it('rounds the updating line', () => {
    mockContext = { runner: 'legendary', is: { updating: true } }
    const text = render(
      'legendary',
      { percent: 42.57, bytes: '123.45MB', eta: '00:01:02' },
      true
    )
    expect(text).toContain('Updating Game 42% [123MB]')
  })
})
