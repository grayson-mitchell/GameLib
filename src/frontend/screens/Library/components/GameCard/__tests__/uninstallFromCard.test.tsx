/**
 * @jest-environment jsdom
 */
/**
 * Uninstall in the library card's menu (quick 261228-ue7). GameLib's box always opens, also when Steam's own
 * window asks after it (quick 261231-g7a). The card, the menu and the box are real.
 */
import 'frontend/testUtils/jsdomNoticeEnv'

// No module is mocked: the stores, i18n and routing are real.
import { use as registerI18nPlugin } from 'i18next'
import { initReactI18next } from 'react-i18next'
import { MemoryRouter } from 'react-router-dom'
import { act, cleanup, fireEvent, render } from '@testing-library/react'
import GameCard from '../index'
import { resetAllStores } from 'frontend/state/storeKit'
import type { GameInfo, Runner } from 'common/types'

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
  gamepadAction: jest.fn(),
  isGameAvailable: jest.fn()
}

const DELEGATED = { gamelibDelete: false, delegated: true }
const STEAM_ASKS = 'Steam asks you to confirm next.'
const GAMELIB_DELETES = { gamelibDelete: true, delegated: false }

beforeEach(() => {
  api.storeGet.mockImplementation(
    (_name: string, _key: string, dflt?: unknown) => dflt
  )
  api.getGameInfo.mockResolvedValue(null)
  api.isGameAvailable.mockResolvedValue(true)
  api.isNative.mockResolvedValue(true)
  api.getSteamDeleteRoute.mockResolvedValue(DELEGATED)
  api.uninstall.mockResolvedValue(undefined)
  Object.assign(window, { api })
})

afterEach(() => {
  cleanup()
  resetAllStores()
})

const game = (runner: Runner): GameInfo =>
  ({
    app_name: '440',
    runner,
    title: 'Game One',
    art_cover: '',
    art_square: '',
    is_installed: true,
    install: { platform: 'windows' }
  }) as GameInfo

const settle = async () =>
  act(async () => new Promise((resolve) => setTimeout(resolve, 0)))

/** Renders the card, opens its right-click menu and picks Uninstall. */
async function uninstallFromMenu(
  runner: Runner,
  read: GameInfo | null = game(runner)
) {
  const gameInfo = game(runner)
  api.getGameInfo.mockResolvedValue(read)
  render(
    <MemoryRouter>
      <GameCard
        buttonClick={jest.fn()}
        hasUpdate={false}
        isRecent={false}
        justPlayed={false}
        gameInfo={gameInfo}
      />
    </MemoryRouter>
  )
  await settle()
  await pickUninstall()
}

async function pickUninstall() {
  fireEvent.contextMenu(document.querySelector('[data-app-name="440"]')!)
  const item = [...document.querySelectorAll('[role="menuitem"]')].find(
    (node) => node.textContent === 'button.uninstall'
  )
  expect(item).toBeDefined()
  fireEvent.click(item!)
  await settle()
}

const button = (label: string) =>
  [...document.querySelectorAll('button')].find(
    (node) => node.textContent === label
  )

const boxIsOpen = () => button('box.yes') !== undefined

async function accept() {
  fireEvent.click(button('box.yes')!)
  await settle()
}

describe('Uninstall in the library card menu', () => {
  it('asks first when Steam will ask next, and does not confirm a delete by GameLib', async () => {
    await uninstallFromMenu('steam')

    expect(boxIsOpen()).toBe(true)
    expect(document.body.textContent).toContain(STEAM_ASKS)
    expect(api.uninstall).not.toHaveBeenCalled()

    await accept()

    expect(api.uninstall.mock.calls).toEqual([
      ['440', 'steam', false, true, false]
    ])
  })

  it('keeps the settings when the tick is off', async () => {
    await uninstallFromMenu('steam')
    fireEvent.click(document.getElementById('uninstallsettingCheckbox')!)
    await accept()

    expect(api.uninstall.mock.calls).toEqual([
      ['440', 'steam', false, false, false]
    ])
  })

  it('does not confirm a delete when Steam will ask but the game cannot be read', async () => {
    await uninstallFromMenu('steam', null)
    expect(document.body.textContent).toContain(STEAM_ASKS)
    await accept()

    expect(api.uninstall.mock.calls[0][4]).toBe(false)
  })

  it('asks first when GameLib will delete, and confirms only when accepted', async () => {
    api.getSteamDeleteRoute.mockResolvedValue(GAMELIB_DELETES)

    await uninstallFromMenu('steam')

    expect(boxIsOpen()).toBe(true)
    expect(document.body.textContent).not.toContain(STEAM_ASKS)
    expect(api.uninstall).not.toHaveBeenCalled()

    await accept()

    expect(api.uninstall.mock.calls).toEqual([
      ['440', 'steam', false, true, true]
    ])
  })

  it('takes a Yes only once the box knows who deletes the files', async () => {
    let answer: (route: unknown) => void = () => undefined
    api.getSteamDeleteRoute.mockReturnValue(
      new Promise((resolve) => (answer = resolve))
    )

    await uninstallFromMenu('steam')
    expect(button('box.yes')!.disabled).toBe(true)
    await accept()
    expect(api.uninstall).not.toHaveBeenCalled()

    answer(GAMELIB_DELETES)
    await settle()
    expect(document.body.textContent).toContain('This deletes its files')
    await accept()
    expect(api.uninstall).toHaveBeenCalledTimes(1)
  })

  it('still takes a Yes when the box cannot read the game', async () => {
    api.getSteamDeleteRoute.mockResolvedValue(GAMELIB_DELETES)
    await uninstallFromMenu('steam', null)

    expect(button('box.yes')!.disabled).toBe(false)
  })

  it('asks first when the route query fails', async () => {
    api.getSteamDeleteRoute.mockRejectedValue(new Error('invalid args'))

    await uninstallFromMenu('steam')

    expect(boxIsOpen()).toBe(true)
    expect(api.uninstall).not.toHaveBeenCalled()
  })

  it('asks first for a game of another store, and asks no route', async () => {
    await uninstallFromMenu('gog')

    expect(boxIsOpen()).toBe(true)
    expect(api.getSteamDeleteRoute).not.toHaveBeenCalled()
    expect(api.uninstall).not.toHaveBeenCalled()
  })

  it('logs an uninstall that is rejected', async () => {
    api.uninstall.mockRejectedValue(new Error('BUSY'))

    await uninstallFromMenu('steam')
    await accept()

    expect(api.uninstall).toHaveBeenCalledTimes(1)
    expect(api.logError).toHaveBeenCalledTimes(1)
    expect(api.logError.mock.calls[0][0]).toContain(
      'uninstall failed for 440: Error: BUSY'
    )
  })
})
