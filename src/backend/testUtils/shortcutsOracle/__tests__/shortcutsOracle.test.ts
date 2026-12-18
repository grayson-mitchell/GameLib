/**
 * The shortcuts oracle (98.1-03): records what the TypeScript does for the shortcut channels, from the real resolvers,
 * `shortcutInputs` and library managers, so 98.1-15 can build the Rust input builder against the goldens after the
 * TypeScript is gone. `GAMELIB_WRITE_SHORTCUTS_GOLDEN=1` writes; the default compares.
 */
import { readFileSync } from 'fs'
import { homedir, tmpdir } from 'os'
import { join } from 'path'
import { registerShortcutsResolvers } from 'backend/sidecar/shortcutsResolvers'
import { GogRouterLibrary } from 'backend/storeManagers/gog/router/gogRouterLibrary'
import { LegendaryRouterLibrary } from 'backend/storeManagers/legendary/router/legendaryRouterLibrary'
import { NileRouterLibrary } from 'backend/storeManagers/nile/router/nileRouterLibrary'
import { SideloadRouterLibrary } from 'backend/storeManagers/sideload/router/sideloadRouterLibrary'
import SteamLibraryManager from 'backend/storeManagers/steam/library'
import {
  RUST_GOG_EXECUTABLE,
  RUST_GOG_PRODUCT_API,
  RUST_SHORTCUTS_ADD
} from 'common/types/sidecarTransport'
import {
  assertShortcutsManifest,
  expectEmptyShortcutsCasesToFail,
  productionLibrary,
  runShortcutsCase,
  syncShortcutsManifest,
  writeOrCompareShortcutsGolden,
  type HostOs,
  type RegisterResolvers,
  type RunnerWord,
  type RustScript,
  type Scenario,
  type ShortcutChannel,
  type ShortcutsCase,
  type ShortcutsGolden
} from '../harness'

/** The fewest cases the family may hold: lowering the manifest's floor alone cannot weaken this. */
const CASE_FLOOR = 40

// ── Scripted inputs ──────────────────────────────────────────────────────────

const RUNNERS: RunnerWord[] = ['legendary', 'gog', 'nile', 'sideload', 'steam']

const HOSTS: HostOs[] = ['darwin', 'linux', 'win32']

const APPS: Record<RunnerWord, string> = {
  legendary: 'Quail',
  gog: '1207658930',
  nile: 'amzn1.adg.product.abc123',
  sideload: 'sideloadapp1',
  steam: '220'
}

const folderOf = (runner: RunnerWord): string => `{root}/games/${runner}`

interface InstalledOptions {
  /** `false`: the library entry has no title. */
  title?: false
  /** `false`: the library entry has no install path. */
  installPath?: false
  isDlc?: boolean
  /** The entry's art fields; the default carries a square and a cover. */
  art?: Record<string, string | null>
}

/** One installed library entry of the runner, in the shape its Rust owner feeds the mirror or store. */
function installed(
  runner: RunnerWord,
  options: InstalledOptions = {}
): Scenario {
  const appName = APPS[runner]
  const folder = folderOf(runner)
  const isDlc = options.isDlc === true
  const entry = {
    app_name: appName,
    runner,
    ...(options.title !== false && { title: `Oracle ${runner}` }),
    folder_name: `Oracle ${runner}`,
    ...(options.art ?? {
      art_square: 'https://art.test/square.jpg',
      art_cover: 'https://art.test/cover.jpg'
    }),
    is_installed: true,
    install: {
      platform: 'Windows',
      executable: 'bin/game.exe',
      is_dlc: isDlc,
      ...(options.installPath !== false && { install_path: folder })
    }
  }
  switch (runner) {
    case 'legendary':
      return { legendary: [entry] }
    case 'gog':
      return { gog: [entry] }
    case 'nile':
      return { nile: [entry] }
    case 'sideload':
      // `gamelib-sideload`'s `build_entry`: an executable and no `install_path`.
      return {
        sideload: [
          {
            ...entry,
            folder_name: folder,
            install: {
              executable: `${folder}/game.exe`,
              platform: 'Windows',
              is_dlc: isDlc
            }
          }
        ]
      }
    case 'steam':
      return {
        steam: {
          library: [entry],
          metadata: {
            [appName]: {
              platformsCaptured: true,
              is_windows_native: true,
              is_mac_native: false
            }
          }
        }
      }
  }
}

/** Puts files into the runner's install folder. */
const holding = (runner: RunnerWord, ...files: string[]): Scenario => ({
  tree: files.map((file) => ({
    path: `${folderOf(runner)}/${file}`,
    type: 'file'
  }))
})

const GOG_ICO = `goggame-${APPS.gog}.ico`
const GOG_PNG = 'support/icon.png'

const GOG_LOOKUPS: Record<string, RustScript> = {
  [RUST_GOG_EXECUTABLE]: { answer: `${folderOf('gog')}/bin/store.exe` },
  [RUST_GOG_PRODUCT_API]: {
    answer: {
      status: 200,
      data: { images: { icon: '//images.gog.test/i.png' } }
    }
  }
}

/** What each op answers unless a case says otherwise. */
const ANSWERS: Record<string, RustScript> = {
  [RUST_SHORTCUTS_ADD]: {
    answer: { written: [], failed: [], refused: [], existsAfter: true }
  }
}

/** Merges scenario parts; the settings, the scripts and the tree add up, a later part's library entries win. */
function scenario(...parts: Scenario[]): Scenario {
  return parts.reduce<Scenario>(
    (all, part) => ({
      ...all,
      ...part,
      ...((all.global || part.global) && {
        global: { ...all.global, ...part.global }
      }),
      ...((all.tree || part.tree) && {
        tree: [...(all.tree ?? []), ...(part.tree ?? [])]
      }),
      rust: { ...all.rust, ...part.rust }
    }),
    { rust: { ...GOG_LOOKUPS, ...ANSWERS } }
  )
}

const rust = (op: string, script: RustScript): Scenario => ({
  rust: { [op]: script }
})

/** A case: the renderer's args are the app name, the runner and whatever `extra` adds. */
function caseOf(
  channel: ShortcutChannel,
  runner: RunnerWord,
  host: HostOs,
  name: string,
  description: string,
  input: Scenario,
  extra: unknown[] = []
): ShortcutsCase {
  return {
    id: `${runner}-${host}-${name}`,
    description,
    channel,
    runner,
    host,
    args: [APPS[runner], runner, ...extra],
    scenario: input
  }
}

/** The cases every channel has: each runner installed on each host, without a title, and in no library. */
function commonCases(channel: ShortcutChannel): ShortcutsCase[] {
  return RUNNERS.flatMap((runner) => [
    ...HOSTS.map((host) =>
      caseOf(
        channel,
        runner,
        host,
        'installed',
        'an installed game',
        scenario(installed(runner))
      )
    ),
    caseOf(
      channel,
      runner,
      'darwin',
      'untitled',
      'a library entry with no title',
      scenario(installed(runner, { title: false }))
    ),
    caseOf(
      channel,
      runner,
      'win32',
      'absent',
      'a game no library holds',
      scenario()
    )
  ])
}

function addShortcutCases(): ShortcutsCase[] {
  const add = (
    runner: RunnerWord,
    host: HostOs,
    name: string,
    description: string,
    input: Scenario,
    extra: unknown[] = []
  ) => caseOf('addShortcut', runner, host, name, description, input, extra)
  const steamOn: Scenario = { global: { addSteamShortcuts: true } }
  return [
    ...commonCases('addShortcut'),
    add(
      'legendary',
      'darwin',
      'from-menu',
      'the renderer passes fromMenu',
      scenario(installed('legendary')),
      [true]
    ),
    add(
      'legendary',
      'win32',
      'steam-shortcuts-on',
      'no GOG lookup for another store',
      scenario(installed('legendary'), steamOn)
    ),
    add(
      'steam',
      'win32',
      'steam-shortcuts-on',
      'a Steam game cannot be added to Steam',
      scenario(installed('steam'), steamOn)
    ),
    add(
      'gog',
      'win32',
      'steam-shortcuts-on',
      'both GOG lookups',
      scenario(installed('gog'), steamOn)
    )
  ]
}

const CASES: ShortcutsCase[] = [...addShortcutCases()]

// ── The Rust request shape ───────────────────────────────────────────────────

/** The wire fields of a `gamelib-shortcuts` request struct, read from `game.rs`. */
function rustFields(struct: string): { all: string[]; required: string[] } {
  const source = readFileSync(
    join(
      __dirname,
      '../../../../../src-tauri/crates/gamelib-shortcuts/src/game.rs'
    ),
    'utf8'
  )
  const body = new RegExp(`pub struct ${struct} \\{([\\s\\S]*?)\\n\\}`).exec(
    source
  )?.[1]
  if (!body) throw new Error(`no struct ${struct} in game.rs`)
  const fields = [...body.matchAll(/^\s*pub (\w+): (.+),$/gm)].map(
    ([, name, type]) => ({
      name: name.replace(/_(\w)/g, (_, c: string) => c.toUpperCase()),
      optional: type.startsWith('Option<')
    })
  )
  return {
    all: fields.map((f) => f.name),
    required: fields.filter((f) => !f.optional).map((f) => f.name)
  }
}

/**
 * A sideload or Steam game no library holds answers the `{}` sentinel, so the TS sends a game with no `appName` and no
 * `runner`, which Rust refuses as bad args. Recorded as it is.
 */
const hasNoIdentity = (golden: ShortcutsGolden): boolean =>
  golden.description === 'a game no library holds' &&
  (golden.runner === 'sideload' || golden.runner === 'steam')

interface Request {
  game?: Record<string, unknown>
  settings?: Record<string, unknown>
}

const requestsOf = (
  golden: ShortcutsGolden,
  op: string
): Array<Record<string, unknown>> =>
  golden.effects.flatMap((effect) =>
    'rust' in effect && effect.rust === op
      ? [effect.args[0] as Record<string, unknown>]
      : []
  )

// ── The tests ────────────────────────────────────────────────────────────────

const register: RegisterResolvers = (ipc, services) =>
  registerShortcutsResolvers({
    ipc,
    managers: services.managers,
    config: services.config,
    requestRustInvoke: services.host.requestRustInvoke
  })

const recorded: ShortcutsGolden[] = []

describe('the shortcuts oracle (98.1-03)', () => {
  it('records over the five production library managers', () => {
    const library = productionLibrary()
    expect(library.gog).toBeInstanceOf(GogRouterLibrary)
    expect(library.legendary).toBeInstanceOf(LegendaryRouterLibrary)
    expect(library.nile).toBeInstanceOf(NileRouterLibrary)
    expect(library.sideload).toBeInstanceOf(SideloadRouterLibrary)
    expect(library.steam).toBeInstanceOf(SteamLibraryManager)
  })

  it.each(CASES.map((c) => [`${c.channel}/${c.id}`, c] as const))(
    '%s',
    async (_name, testCase) => {
      const golden = await runShortcutsCase(testCase, register)
      recorded.push(golden)
      writeOrCompareShortcutsGolden(testCase, golden)
    }
  )

  it('sent addShortcut as one shortcuts_add with notify true and answered existsAfter', () => {
    const adds = recorded.filter((g) => g.channel === 'addShortcut')
    expect(adds.length).toBeGreaterThan(0)
    for (const golden of adds) {
      const requests = requestsOf(golden, RUST_SHORTCUTS_ADD)
      expect(requests).toHaveLength(1)
      expect(requests[0].notify).toBe(true)
      expect(golden.reply).toEqual({ value: true })
    }
  })

  it('asked the GOG executable only for a GOG add on Windows', () => {
    for (const golden of recorded) {
      const expected =
        golden.channel === 'addShortcut' &&
        golden.runner === 'gog' &&
        golden.host === 'win32'
          ? 1
          : 0
      expect([
        golden.channel,
        golden.description,
        requestsOf(golden, RUST_GOG_EXECUTABLE).length
      ]).toEqual([golden.channel, golden.description, expected])
    }
  })

  it('sent an empty title for a game without one', () => {
    const untitled = recorded.filter((g) =>
      ['a library entry with no title', 'a game no library holds'].includes(
        g.description
      )
    )
    expect(untitled.length).toBeGreaterThan(0)
    for (const golden of untitled) {
      for (const request of requestsOf(golden, RUST_SHORTCUTS_ADD)) {
        expect((request as Request).game?.title).toBe('')
      }
    }
  })

  it('sent requests of exactly the ShortcutGame and ShortcutSettings field sets', () => {
    const game = rustFields('ShortcutGame')
    const settings = rustFields('ShortcutSettings')
    expect(game.all).toContain('gogProductIcon')
    expect(game.required).toContain('canAddSteamShortcut')
    let checked = 0
    for (const golden of recorded) {
      for (const effect of golden.effects) {
        if (!('rust' in effect) || !effect.rust.startsWith('shortcuts_')) {
          continue
        }
        const request = effect.args[0] as Request
        if (request.game) {
          checked += 1
          const keys = Object.keys(request.game)
          expect(keys.filter((k) => !game.all.includes(k))).toEqual([])
          expect(game.required.filter((k) => !keys.includes(k))).toEqual(
            hasNoIdentity(golden) ? ['appName', 'runner'] : []
          )
        }
        if (request.settings) {
          const keys = Object.keys(request.settings)
          expect(keys.filter((k) => !settings.all.includes(k))).toEqual([])
          expect(settings.required.filter((k) => !keys.includes(k))).toEqual([])
        }
      }
    }
    expect(checked).toBeGreaterThan(0)
  })

  it('scripted every Rust call a case made and recorded no host path or unknown log line', () => {
    expect(recorded.length).toBe(CASES.length)
    const unscripted = recorded.flatMap((golden) =>
      golden.effects.flatMap((effect) =>
        'rust' in effect && !golden.scenario.rust?.[effect.rust]
          ? [`${golden.channel} ${golden.description}: ${effect.rust}`]
          : []
      )
    )
    expect(unscripted).toEqual([])
    const unknown = recorded.flatMap((golden) =>
      golden.logs.filter((line) => line.category.startsWith('other'))
    )
    expect(unknown).toEqual([])
    const text = JSON.stringify(recorded)
    for (const hostPath of [homedir(), tmpdir(), process.cwd()]) {
      expect(text).not.toContain(JSON.stringify(hostPath).slice(1, -1))
    }
  })

  it('holds one golden per case, above the floor', () => {
    syncShortcutsManifest(CASES, CASE_FLOOR)
    assertShortcutsManifest(CASES, CASE_FLOOR)
  })

  it('fails an empty case list', () => {
    expectEmptyShortcutsCasesToFail(CASE_FLOOR)
  })
})
