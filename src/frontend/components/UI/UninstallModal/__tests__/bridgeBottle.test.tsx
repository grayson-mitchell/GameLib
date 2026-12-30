/**
 * @jest-environment jsdom
 */
/**
 * quick 261231-cdj: the uninstall box of a Steam bridge game says what else is in the bottle, or that it could
 * not check, and sends back the report it showed. The box and everything in it are real.
 */
import 'frontend/testUtils/jsdomNoticeEnv'

// No module is mocked: the stores, i18n and routing are real.
import { use as registerI18nPlugin } from 'i18next'
import { initReactI18next } from 'react-i18next'
import { MemoryRouter } from 'react-router-dom'
import { act, cleanup, fireEvent, render } from '@testing-library/react'
import UninstallModal from '../index'
import SteamInstallsConfirm from 'frontend/screens/Game/GamePage/components/InstallTab/SteamInstallsConfirm'
import type { BridgeBottleContents, SteamInstallCopy } from 'common/types/steam'
import { resetAllStores } from 'frontend/state/storeKit'

void registerI18nPlugin(initReactI18next).init({
  lng: 'en',
  resources: {},
  initImmediate: false
})

const api = {
  storeNew: jest.fn(),
  storeGet: jest.fn(),
  storeSet: jest.fn(),
  getGameInfo: jest.fn(),
  isNative: jest.fn(),
  getGameSettings: jest.fn(),
  requestGameSettings: jest.fn(),
  getPerGameBottleName: jest.fn(),
  getSteamDeleteRoute: jest.fn(),
  uninstall: jest.fn(),
  logError: jest.fn(),
  gamepadAction: jest.fn()
}

const BOTTLE = 'GameLibSteamBridge-440'
const SAVES = 'Saves kept inside the bottle are deleted.'
const STAYS = 'The bottle and everything else in it stay.'
const NOT_DELETED_LATER = 'GameLib does not delete it later. It is here:'
const BOTTLE_PATH = `~/Library/Application Support/CrossOver/Bottles/${BOTTLE}`
const whereItStays = () =>
  document.querySelector('.bridgeBottleChoice__path')?.textContent ?? null
const HOLDS_MORE = `The bottle ${BOTTLE} holds more than the game:`
const NOT_CHECKED = `GameLib couldn't check everything in the bottle ${BOTTLE}.`

const route = (bridgeBottle: unknown) => ({
  gamelibDelete: false,
  delegated: false,
  bridgeBottle
})
const bridge = (found: string[], complete = true) =>
  route({ name: BOTTLE, contents: { found, complete } })

beforeEach(() => {
  api.storeGet.mockImplementation(
    (_name: string, _key: string, dflt?: unknown) => dflt
  )
  api.getGameInfo.mockResolvedValue({
    title: 'Game One',
    install: { platform: 'windows' }
  })
  api.isNative.mockResolvedValue(false)
  api.getGameSettings.mockResolvedValue({ winePrefix: '/p' })
  api.requestGameSettings.mockResolvedValue({ winePrefix: '/p' })
  api.getSteamDeleteRoute.mockResolvedValue(bridge([]))
  api.uninstall.mockResolvedValue(undefined)
  Object.assign(window, { api, platform: 'darwin' })
})

afterEach(() => {
  cleanup()
  resetAllStores()
})

const settle = async () =>
  act(async () => new Promise((resolve) => setTimeout(resolve, 0)))

async function open({ isDlc = false } = {}) {
  render(
    <MemoryRouter>
      <UninstallModal
        appName="440"
        runner="steam"
        isDlc={isDlc}
        onClose={jest.fn()}
      />
    </MemoryRouter>
  )
  await settle()
}

const text = () => document.body.textContent ?? ''

async function accept() {
  const yes = [...document.querySelectorAll('button')].find(
    (node) => node.textContent === 'box.yes'
  )
  fireEvent.click(yes!)
  await settle()
}

const toggle = () =>
  document.getElementById('removeBridgeBottle') as HTMLInputElement

const listed = () =>
  [...document.querySelectorAll('.bridgeBottleChoice li')].map(
    (item) => item.textContent
  )

describe('the uninstall box of a Steam bridge game', () => {
  it('shows only the saves line for a bottle that holds nothing else', async () => {
    await open()

    expect(toggle().checked).toBe(true)
    expect(toggle().getAttribute('aria-label')).toBe(
      `Remove this game's bottle: ${BOTTLE}`
    )
    expect(text()).toContain(SAVES)
    expect(text()).not.toContain(STAYS)
    expect(text()).not.toContain(HOLDS_MORE)
    expect(text()).not.toContain(NOT_CHECKED)
    expect(listed()).toEqual([])
  })

  it('names every folder found, each as plain text', async () => {
    const found = ['drive_c/<b>Foo</b>', 'drive_c/Games']
    api.getSteamDeleteRoute.mockResolvedValue(bridge(found))

    await open()

    expect(text()).toContain(HOLDS_MORE)
    expect(listed()).toEqual(found)
    expect(document.querySelector('.bridgeBottleChoice b')).toBeNull()
    expect(toggle().checked).toBe(false)
    expect(text()).toContain(STAYS)
    expect(text()).not.toContain(SAVES)
    expect(text()).not.toContain(NOT_CHECKED)
    // WR-05: where the bottle is on disk, and no application that the user may not have.
    expect(text()).toContain(NOT_DELETED_LATER)
    expect(whereItStays()).toBe(BOTTLE_PATH)
    expect(text()).not.toContain('delete the bottle in CrossOver')
  })

  it.each([
    ['incomplete', () => Promise.resolve(bridge([], false))],
    ['rejected', () => Promise.reject(new Error('invalid args'))],
    ['malformed', () => Promise.resolve(route({ name: BOTTLE }))],
    [
      'without the member',
      () => Promise.resolve({ gamelibDelete: false, delegated: false })
    ]
  ])('says it could not check after a reply that is %s', async (_n, reply) => {
    api.getSteamDeleteRoute.mockImplementation(reply)

    await open()

    expect(text()).toContain(NOT_CHECKED)
    expect(toggle().checked).toBe(false)
    expect(text()).toContain(STAYS)
    expect(text()).not.toContain(SAVES)
  })

  it('still names the bottle when the box cannot read the game', async () => {
    api.getGameInfo.mockResolvedValue(null)
    api.getSteamDeleteRoute.mockResolvedValue(bridge(['drive_c/Games']))

    await open()

    expect(listed()).toEqual(['drive_c/Games'])
    expect(toggle().checked).toBe(false)
  })

  it('sends the report it showed as the sixth argument', async () => {
    api.getSteamDeleteRoute.mockResolvedValue(bridge(['drive_c/Games'], false))

    await open()
    await accept()

    expect(api.uninstall.mock.calls).toEqual([
      [
        '440',
        'steam',
        false,
        true,
        true,
        { contents: { found: ['drive_c/Games'], complete: false }, keep: true }
      ]
    ])
  })

  it.each([
    ['deletes a clean bottle', bridge([]), 0, false],
    ['keeps a clean bottle when turned off', bridge([]), 1, true],
    ['keeps a bottle with more in it', bridge(['drive_c/Games']), 0, true],
    ['deletes it when turned on', bridge(['drive_c/Games']), 1, false]
  ])('%s', async (_n, reply, clicks, keep) => {
    api.getSteamDeleteRoute.mockResolvedValue(reply)

    await open()
    for (let click = 0; click < clicks; click++) {
      fireEvent.click(toggle())
    }

    expect(toggle().checked).toBe(!keep)
    expect(text().includes(STAYS)).toBe(keep)
    expect(text().includes(SAVES)).toBe(!keep)
    await accept()
    expect(api.uninstall.mock.calls[0][5]).toMatchObject({ keep })
  })

  it.each([
    ['a native game', 'darwin', route(null)],
    ['a failed query off macOS', 'linux', undefined]
  ])('shows none of it for %s', async (_n, platform, reply) => {
    Object.assign(window, { platform })
    api.getSteamDeleteRoute.mockResolvedValue(reply)

    await open()
    expect(document.querySelector('.bridgeBottleChoice')).toBeNull()
    await accept()

    expect(api.uninstall.mock.calls).toEqual([
      ['440', 'steam', false, true, true]
    ])
  })

  it('asks no route and shows none of it for a DLC', async () => {
    await open({ isDlc: true })

    expect(api.getSteamDeleteRoute).not.toHaveBeenCalled()
    expect(document.querySelector('.bridgeBottleChoice')).toBeNull()
  })
})

// The other box that deletes a bridge bottle shows the same findings and offers the same choice.
describe('the "Remove all Steam installs" box', () => {
  const GOES = `The whole bottle ${BOTTLE} is deleted too`
  const install = (
    source: SteamInstallCopy['source'],
    bottleContents: BridgeBottleContents | null = null
  ): SteamInstallCopy => ({
    source,
    installPath: `/installs/${source}/steamapps/common/G`,
    bottle: bottleContents ? BOTTLE : null,
    bottleContents,
    folderShared: false,
    steamAsks: false
  })

  const box = (contents: BridgeBottleContents | null) => {
    const onRemoveBottleChange = jest.fn()
    render(
      <SteamInstallsConfirm
        installs={[install('native'), install('bridge', contents)]}
        onRemoveBottleChange={onRemoveBottleChange}
      />
    )
    return onRemoveBottleChange
  }

  it('says once that a clean bottle goes, saves included', () => {
    box({ found: [], complete: true })

    expect(toggle().checked).toBe(true)
    expect(text()).toContain(GOES)
    expect(text()).not.toContain(SAVES)
    expect(text()).not.toContain(STAYS)
  })

  it('names what else is there, preselects keeping, and reports a change', () => {
    const change = box({ found: ['drive_c/Games'], complete: true })

    expect(listed().filter((item) => item === 'drive_c/Games')).toHaveLength(1)
    expect(text()).toContain(HOLDS_MORE)
    expect(toggle().checked).toBe(false)
    expect(text()).toContain(STAYS)
    expect(text()).not.toContain(GOES)

    fireEvent.click(toggle())

    expect(toggle().checked).toBe(true)
    expect(change).toHaveBeenLastCalledWith(true)
    expect(text()).toContain(GOES)
    expect(text()).not.toContain(STAYS)
  })

  it('says that it could not check', () => {
    box({ found: [], complete: false })

    expect(text()).toContain(NOT_CHECKED)
    expect(toggle().checked).toBe(false)
  })

  it('offers no choice for an install without a bottle', () => {
    const change = box(null)

    expect(document.querySelector('.bridgeBottleChoice')).toBeNull()
    expect(change).not.toHaveBeenCalled()
  })
})
