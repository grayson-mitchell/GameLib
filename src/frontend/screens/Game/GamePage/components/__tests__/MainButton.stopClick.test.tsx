/**
 * quick 261220-gsz: a double-click on Stop relaunched the game, because the
 * same button re-rendered as an enabled Play once the stop landed. While
 * `stopping` is set the play button stays disabled across that flip, so a
 * browser never dispatches the second click.
 *
 * Same no-jsdom pattern as MainButton.steamStarting.test.tsx.
 */
import type { ReactElement, ReactNode } from 'react'
import { GameInfo } from 'common/types'

let mockIs: Record<string, boolean>

jest.mock('react', () => ({
  ...jest.requireActual<typeof import('react')>('react'),
  useContext: () => ({ is: mockIs, statusContext: undefined })
}))

jest.mock('react-i18next', () => {
  const { faithfulReactI18next } = jest.requireActual<
    typeof import('./faithfulTranslate')
  >('./faithfulTranslate')
  return faithfulReactI18next()
})

jest.mock('frontend/hooks/useSetting', () => ({
  __esModule: true,
  default: () => [true, jest.fn()]
}))

jest.mock('frontend/state/InstallGameModal', () => ({
  openInstallGameModal: jest.fn(),
  openSteamInstallOptions: jest.fn()
}))

jest.mock('frontend/components/UI/Dropdown', () => ({
  __esModule: true,
  default: jest.fn()
}))

import MainButton from '../MainButton'

type ElementProps = {
  children?: ReactNode
  className?: string
  disabled?: boolean
  onClick?: () => Promise<void>
}

/** Every element in the tree, depth first. */
function elements(node: unknown): ReactElement<ElementProps>[] {
  if (node === null || node === undefined || typeof node !== 'object') return []
  if (Array.isArray(node)) return node.flatMap(elements)
  const el = node as ReactElement<ElementProps>
  if (!el.props) return []
  return [el, ...elements(el.props.children)]
}

const hasClass = (el: ReactElement<ElementProps>, name: string) =>
  (el.props.className ?? '').split(/\s+/).includes(name)

/** The `mainBtn` button under `div.playButtons`. */
function playButton(tree: ReactElement): ReactElement<ElementProps> {
  const wrapper = elements(tree).filter((el) => hasClass(el, 'playButtons'))
  expect(wrapper).toHaveLength(1)
  const buttons = elements(wrapper[0]).filter(
    (el) => el.type === 'button' && hasClass(el, 'mainBtn')
  )
  expect(buttons).toHaveLength(1)
  const [button] = buttons
  if (!button) throw new Error('no play button in the tree')
  return button
}

const hasAltPlay = (tree: ReactElement) =>
  elements(tree).some((el) => hasClass(el, 'altPlay'))

const gameInfo = {
  app_name: '1207658924',
  runner: 'gog',
  title: 'The Witcher',
  is_installed: true,
  art_cover: '',
  art_square: '',
  install: {},
  canRunOffline: true,
  cloud_save_enabled: false,
  namespace: '',
  save_folder: '',
  folder_name: ''
} as unknown as GameInfo

const baseIs = {
  installing: false,
  importing: false,
  installingWinetricksPackages: false,
  installingRedist: false,
  launching: false,
  linux: false,
  linuxNative: false,
  mac: false,
  macNative: false,
  native: false,
  moving: false,
  notAvailable: false,
  notInstallable: false,
  notSupportedGame: false,
  playing: false,
  queued: false,
  reparing: false,
  sideloaded: false,
  settingUpBottle: false,
  syncing: false,
  uninstalling: false,
  updating: false,
  win: false,
  notPlayableOffline: false
}

function render(
  stopping: boolean | undefined,
  handlePlay: (info: GameInfo) => Promise<void> = async () => {}
): ReactElement {
  const noop = async () => {}
  return MainButton({
    gameInfo,
    handlePlay,
    handleInstall: noop as never,
    stopping
  }) as ReactElement
}

describe('MainButton across the Stop to Play flip (quick 261220-gsz)', () => {
  it('disables the button as soon as Stop is clicked, while still running', () => {
    mockIs = { ...baseIs, playing: true }
    const tree = render(true)
    expect(playButton(tree).props.disabled).toBe(true)
    expect(hasAltPlay(tree)).toBe(false)
  })

  it('stays disabled once the status flipped and the button would read Play', () => {
    mockIs = { ...baseIs, playing: false }
    const tree = render(true)
    expect(playButton(tree).props.disabled).toBe(true)
    expect(hasAltPlay(tree)).toBe(false)
  })

  it('leaves Stop clickable once, before any click', () => {
    mockIs = { ...baseIs, playing: true }
    expect(playButton(render(undefined)).props.disabled).toBe(false)
  })

  it('leaves Play enabled and wired when nothing is stopping', async () => {
    mockIs = { ...baseIs, playing: false }
    const handlePlay = jest.fn(async () => {})
    const button = playButton(render(false, handlePlay))
    expect(button.props.disabled).toBe(false)
    await button.props.onClick?.()
    expect(handlePlay).toHaveBeenCalledTimes(1)
    expect(handlePlay).toHaveBeenCalledWith(gameInfo)
  })
})
