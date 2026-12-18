import {
  createTestManagers,
  createTestServices,
  createTestStores
} from '../testServices'
import type { Game } from 'common/types/game_manager'

describe('createTestManagers', () => {
  it('throws a named error for an unscripted manager method', () => {
    const managers = createTestManagers()
    expect(() => managers.library.steam.getGame('1')).toThrow(
      'unscripted manager call: steam.getGame'
    )
  })

  it('uses an override verbatim', () => {
    const game = { id: 'g' } as unknown as Game
    const managers = createTestManagers({
      library: { gog: { getGame: () => game } }
    })
    expect(managers.library.gog.getGame('x')).toBe(game)
  })

  it('has empty launchHooks per runner and throwing autoUpdate/initAll', () => {
    const managers = createTestManagers()
    expect(managers.launchHooks.nile).toEqual({})
    expect(managers.launchHooks.sideload).toEqual({})
    expect(() => managers.autoUpdate('gog', [])).toThrow('unscripted')
    expect(() => managers.initAll()).toThrow('unscripted')
  })

  it('keeps an awaited fake safe (no then)', async () => {
    const managers = createTestManagers()
    await expect(Promise.resolve(managers.library.gog)).resolves.toBe(
      managers.library.gog
    )
  })
})

describe('createTestStores', () => {
  it('returns an overridden family verbatim', () => {
    const kvs = { configStore: {} } as never
    const stores = createTestStores({ kvs })
    expect(stores.kvs).toBe(kvs)
  })

  it('does not resolve a family until it is read', () => {
    const stores = createTestStores()
    // 19 -> 18 at Phase 84 plan 84-06 (2026-11-21): the `logger` family was deleted.
    // 18 -> 17 at Phase 85 plan 85-21 (2026-11-22): the `migration` family was deleted (D-06).
    // 17 -> 16 at Phase 86 plan 86-11 (2026-11-23): the `gameOverrides` family was deleted.
    // 16 -> 15 at Phase 86 plan 86-17 (2026-11-23): the `storeSearch` family was deleted.
    // 15 -> 13 at Phase 86 plan 86-24 (2026-11-23): the `crossoverIndex` and `wikiGameInfo` families were deleted.
    // 13 -> 12 at Phase 87 plan 87-37 (2026-11-24): the `wineManager` family was deleted (Rust owns the store).
    // 12 -> 11 at Phase 87 plan 87-56c (2026-11-24): the `engine` family was deleted (Rust owns the engine state and its notices).
    // 11 -> 10 at Phase 88.1 plan 88.1-18 (2026-11-26): the `systemInfo` family was deleted (Rust owns system information and its pci.ids caches).
    // 10 -> 7 at Phase 92.3 plan 92.3-20 (2026-12-17): the `humble`, `gog` and `legendary` families were deleted (Rust owns the account config files).
    // 7 -> 6 at Phase 93 plan 93-21 (2026-12-17): the `downloadManager` family was deleted (Rust owns the queue and its store).
    // 6 -> 5 at Phase 98.1 plan 98.1-10 (2026-12-19): the `runsForMe` family was deleted (the record is Rust's).
    expect(Object.keys(stores)).toHaveLength(5)
    const desc = Object.getOwnPropertyDescriptor(stores, 'steam')
    expect(typeof desc?.get).toBe('function')
  })
})

describe('createTestServices', () => {
  it('throws unscripted for launcher, command runner, spawnAsync and quit', () => {
    const services = createTestServices()
    expect(() =>
      (services.launcher.launchEventCallback as unknown as () => void)()
    ).toThrow('unscripted launcher call: launchEventCallback')
    expect(() =>
      (services.commandRunner.callRunner as unknown as () => void)()
    ).toThrow('unscripted command runner call: callRunner')
    expect(() => services.spawnAsync('x', [])).toThrow('unscripted spawnAsync')
    expect(() => services.quit.handleExit()).toThrow('unscripted quit')
  })

  it('takes overrides by reference', () => {
    const managers = createTestManagers()
    expect(createTestServices({ managers }).managers).toBe(managers)
  })
})
