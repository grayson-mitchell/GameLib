/**
 * The shortcut resolvers that survive 98.1-15: the store managers' `addShortcuts`, `removeShortcuts` and
 * `removeNonSteamGame` (Phase 94 Plan 22, 86 D-24). Each gathers the inputs from the `Game` it is given (its info,
 * the settings, a GOG store executable and product icon) as `const` declarations and makes exactly one
 * `requestRustInvoke` call. The renderer's six channels are native (`shortcuts_native.rs`, held to the TypeScript's
 * behaviour by its golden replay); this suite pins what the remaining TypeScript sends.
 */
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'
import {
  RUST_SHORTCUTS_ADD,
  RUST_SHORTCUTS_REMOVE,
  RUST_SHORTCUTS_STEAM_REMOVE
} from 'common/types/sidecarTransport'
import {
  addShortcuts,
  removeNonSteamGame,
  removeShortcuts,
  type ShortcutResolverDeps
} from 'backend/humbleshortcuts/shortcuts'
import type { Game } from 'common/types/game_manager'

type Call = [channel: string, args: unknown[]]

interface Rig {
  deps: ShortcutResolverDeps
  calls: Call[]
  lookups: string[]
  productApi: jest.Mock
  getExecutable: jest.Mock
}

const SETTINGS = {
  addDesktopShortcuts: true,
  addStartMenuShortcuts: false,
  addSteamShortcuts: false,
  defaultSteamPath: '/steam'
}

function rig(options: { settings?: Record<string, unknown> } = {}): Rig {
  const calls: Call[] = []
  const lookups: string[] = []
  const getGame = (appName: string) => {
    lookups.push(appName)
    return { getGameInfo: () => ({}) }
  }
  const productApi = jest.fn(async () => ({
    data: { images: { icon: '//images.gog.test/i.png' } }
  }))
  const getExecutable = jest.fn(() => 'C:\\Games\\g1\\game.exe')
  const libraryManagers = {
    legendary: { getGame },
    sideload: { getGame },
    steam: { getGame },
    nile: { getGame },
    gog: { getGame, getProductApi: productApi, getExecutable }
  }
  const deps = {
    libraryManagers,
    config: { getSettings: () => ({ ...SETTINGS, ...options.settings }) },
    requestRustInvoke: ((channel: string, args: unknown[]) => {
      calls.push([channel, args])
      return Promise.resolve(true)
    }) as never
  } as unknown as ShortcutResolverDeps
  return { deps, calls, lookups, productApi, getExecutable }
}

/** Runs `body` with `process.platform` set to `platform`, restoring it afterwards. */
async function onPlatform(
  platform: NodeJS.Platform,
  body: () => Promise<void>
): Promise<void> {
  const original = Object.getOwnPropertyDescriptor(process, 'platform')
  Object.defineProperty(process, 'platform', { value: platform })
  try {
    await body()
  } finally {
    if (original) Object.defineProperty(process, 'platform', original)
  }
}

const legendaryInfo = {
  app_name: 'AppName',
  runner: 'legendary',
  title: 'Plain Game',
  art_square: 'https://art.test/square.jpg',
  art_cover: 'https://art.test/cover.jpg',
  install: {
    is_dlc: false,
    install_path: '/games/plain',
    executable: 'bin/plain'
  }
}

const sent = (rigged: Rig): Record<string, unknown> => {
  expect(rigged.calls).toHaveLength(1)
  const [, args] = rigged.calls[0] as Call
  return JSON.parse(JSON.stringify(args))[0] as Record<string, unknown>
}

const game = (info: Record<string, unknown>) =>
  ({ getGameInfo: () => info }) as unknown as Game

describe('the store managers resolvers (same signature, notify false)', () => {
  it('addShortcuts reads the Game it is given, passes fromMenu and notify false, and never looks the game up', async () => {
    const rigged = rig()
    await addShortcuts(rigged.deps, game(legendaryInfo), true)
    expect(rigged.lookups).toEqual([])
    const [channel] = rigged.calls[0] as Call
    expect(channel).toBe(RUST_SHORTCUTS_ADD)
    expect(sent(rigged)).toMatchObject({
      game: { appName: 'AppName', title: 'Plain Game' },
      fromMenu: true,
      notify: false
    })
  })

  it('addShortcuts rejects with what Rust rejects, so a partial failure reaches its caller', async () => {
    const rigged = rig()
    rigged.deps.requestRustInvoke = (() =>
      Promise.reject(
        new Error('Could not write shortcuts: /d/Plain Game.lnk: denied')
      )) as never
    await expect(
      addShortcuts(rigged.deps, game(legendaryInfo))
    ).rejects.toThrow('Could not write shortcuts: /d/Plain Game.lnk: denied')
  })

  it('addShortcuts reads the game before its first await, as the TS did', async () => {
    const rigged = rig()
    let read = false
    const late = {
      getGameInfo: () => {
        read = true
        return legendaryInfo
      }
    } as unknown as Game
    const pending = addShortcuts(rigged.deps, late)
    expect(read).toBe(true)
    await pending
  })

  it('removeShortcuts and removeNonSteamGame send their own channel with notify false and the Steam path', async () => {
    const remove = rig()
    await removeShortcuts(remove.deps, game(legendaryInfo))
    expect((remove.calls[0] as Call)[0]).toBe(RUST_SHORTCUTS_REMOVE)
    expect(sent(remove)).toMatchObject({
      game: { appName: 'AppName' },
      notify: false
    })

    const steam = rig()
    await removeNonSteamGame(steam.deps, game(legendaryInfo))
    expect((steam.calls[0] as Call)[0]).toBe(RUST_SHORTCUTS_STEAM_REMOVE)
    expect(sent(steam)).toMatchObject({
      game: { appName: 'AppName' },
      settings: { defaultSteamPath: '/steam' }
    })
  })
})

describe('the GOG lookups of an input', () => {
  const gog = (install: Record<string, unknown>) =>
    game({ ...legendaryInfo, runner: 'gog', app_name: 'g1', install })

  it('off Windows an add asks the product API for its icon only when the install ships none', async () => {
    const root = mkdtempSync(join(tmpdir(), 'gamelib-shortcuts-resolver-'))
    try {
      const withIco = join(root, 'ico')
      const withPng = join(root, 'png')
      mkdirSync(withIco)
      mkdirSync(join(withPng, 'support'), { recursive: true })
      writeFileSync(join(withIco, 'goggame-g1.ico'), '')
      writeFileSync(join(withPng, 'support', 'icon.png'), '')
      await onPlatform('linux', async () => {
        for (const [install_path, calls] of [
          [join(root, 'none'), 1],
          [withIco, 0],
          [withPng, 0]
        ] as const) {
          const rigged = rig()
          await addShortcuts(rigged.deps, gog({ install_path }))
          expect(rigged.productApi).toHaveBeenCalledTimes(calls)
          expect(rigged.getExecutable).not.toHaveBeenCalled()
        }
      })
    } finally {
      rmSync(root, { recursive: true, force: true })
    }
  })

  it('a failed product API call is no icon, never a failed add', async () => {
    await onPlatform('darwin', async () => {
      const rigged = rig()
      rigged.productApi.mockRejectedValueOnce(new Error('offline'))
      await expect(addShortcuts(rigged.deps, gog({}))).resolves.toBe(true)
      expect(sent(rigged).game).not.toHaveProperty('gogProductIcon')
    })
  })

  it('on Windows an add sends the library manager executable, and asks the icon API only with Add to Steam on', async () => {
    await onPlatform('win32', async () => {
      const plain = rig()
      await addShortcuts(plain.deps, gog({}))
      expect(plain.getExecutable).toHaveBeenCalledWith('g1')
      expect(plain.productApi).not.toHaveBeenCalled()
      expect(sent(plain).game).toMatchObject({
        gogExecutable: 'C:\\Games\\g1\\game.exe'
      })
      const withSteam = rig({ settings: { addSteamShortcuts: true } })
      await addShortcuts(withSteam.deps, gog({}))
      expect(withSteam.productApi).toHaveBeenCalledTimes(1)
    })
  })

  it('a GOG game with no metadata sends no executable instead of failing the add', async () => {
    await onPlatform('win32', async () => {
      const rigged = rig()
      rigged.getExecutable.mockImplementation(() => {
        throw new Error('No game metadata, cannot get executable')
      })
      await addShortcuts(rigged.deps, gog({}))
      expect(sent(rigged).game).not.toHaveProperty('gogExecutable')
    })
  })

  it('a removal looks neither up', async () => {
    const rigged = rig()
    await removeShortcuts(rigged.deps, gog({}))
    await removeNonSteamGame(rigged.deps, gog({}))
    expect(rigged.productApi).not.toHaveBeenCalled()
    expect(rigged.getExecutable).not.toHaveBeenCalled()
  })
})
