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
  RUST_SHORTCUTS_ADD,
  RUST_SHORTCUTS_EXIST,
  RUST_SHORTCUTS_REMOVE,
  RUST_SHORTCUTS_STEAM_ADD,
  RUST_SHORTCUTS_STEAM_IS_ADDED,
  RUST_SHORTCUTS_STEAM_REMOVE
} from 'common/types/sidecarTransport'
import {
  assertShortcutsManifest,
  expectEmptyShortcutsCasesToFail,
  productionLibrary,
  runShortcutsCase,
  SHORTCUT_CHANNELS,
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
const CASE_FLOOR = 209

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

/** The one `shortcuts_*` op each channel calls. */
const OP_OF: Record<ShortcutChannel, string> = {
  shortcutsExists: RUST_SHORTCUTS_EXIST,
  addShortcut: RUST_SHORTCUTS_ADD,
  removeShortcut: RUST_SHORTCUTS_REMOVE,
  addToSteam: RUST_SHORTCUTS_STEAM_ADD,
  removeFromSteam: RUST_SHORTCUTS_STEAM_REMOVE,
  isAddedToSteam: RUST_SHORTCUTS_STEAM_IS_ADDED
}

/** What each op answers unless a case says otherwise. */
const ANSWERS: Record<string, RustScript> = {
  [RUST_SHORTCUTS_EXIST]: { answer: true },
  [RUST_SHORTCUTS_ADD]: {
    answer: { written: [], failed: [], refused: [], existsAfter: true }
  },
  [RUST_SHORTCUTS_REMOVE]: {
    answer: { removed: [], refused: [], existsAfter: false }
  },
  [RUST_SHORTCUTS_STEAM_ADD]: { answer: true },
  [RUST_SHORTCUTS_STEAM_REMOVE]: { answer: null },
  [RUST_SHORTCUTS_STEAM_IS_ADDED]: { answer: true }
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
      ...((all.rust || part.rust) && { rust: { ...all.rust, ...part.rust } })
    }),
    {}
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
    // The channel's own op and, for a GOG game, the two lookups are scripted; anything else is unscripted.
    scenario: {
      ...input,
      rust: {
        ...(runner === 'gog' && GOG_LOOKUPS),
        [OP_OF[channel]]: ANSWERS[OP_OF[channel]] as RustScript,
        ...input.rust
      }
    }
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

const steamOn: Scenario = { global: { addSteamShortcuts: true } }

/** One case of a channel, on an installed game unless `input` says otherwise. */
const caseFor =
  (channel: ShortcutChannel) =>
  (
    runner: RunnerWord,
    host: HostOs,
    name: string,
    description: string,
    input: Scenario,
    extra: unknown[] = []
  ): ShortcutsCase =>
    caseOf(channel, runner, host, name, description, input, extra)

/**
 * The GOG product icon arms of a channel that draws an icon: asked (the install ships neither file), not asked (either
 * file is there), and the lookup failing or answering nothing.
 */
function gogIconCases(
  channel: ShortcutChannel,
  host: HostOs,
  base: Scenario = {}
): ShortcutsCase[] {
  const gog = caseFor(channel)
  const on = (...parts: Scenario[]) =>
    scenario(installed('gog'), base, ...parts)
  return [
    gog('gog', host, 'icon-asked', 'the install ships no icon file', on()),
    gog(
      'gog',
      host,
      'icon-ico',
      'the install holds goggame-<id>.ico',
      on(holding('gog', GOG_ICO))
    ),
    gog(
      'gog',
      host,
      'icon-png',
      'the install holds support/icon.png',
      on(holding('gog', GOG_PNG))
    ),
    gog(
      'gog',
      host,
      'icon-lookup-fails',
      'the product API call rejects',
      on(rust(RUST_GOG_PRODUCT_API, { error: 'gog_product_api:offline' }))
    ),
    gog(
      'gog',
      host,
      'icon-answer-null',
      'the product API answers null',
      on(rust(RUST_GOG_PRODUCT_API, { answer: null }))
    ),
    gog(
      'gog',
      host,
      'icon-no-image',
      'the product API answers no icon',
      on(rust(RUST_GOG_PRODUCT_API, { answer: { status: 200, data: {} } }))
    ),
    gog(
      'gog',
      host,
      'no-install-path',
      'an entry with no install path',
      scenario(installed('gog', { installPath: false }), base)
    )
  ]
}

function addShortcutCases(): ShortcutsCase[] {
  const add = caseFor('addShortcut')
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
    ),
    ...gogIconCases('addShortcut', 'darwin'),
    ...gogIconCases('addShortcut', 'win32', steamOn),
    add(
      'gog',
      'linux',
      'icon-lookup-fails',
      'the product API call rejects',
      scenario(
        installed('gog'),
        rust(RUST_GOG_PRODUCT_API, { error: 'gog_product_api:offline' })
      )
    ),
    add(
      'gog',
      'win32',
      'executable-fails',
      'the executable lookup rejects',
      scenario(
        installed('gog'),
        rust(RUST_GOG_EXECUTABLE, { error: 'No primary play task' })
      )
    ),
    add(
      'gog',
      'win32',
      'both-lookups-fail',
      'both GOG lookups reject',
      scenario(
        installed('gog'),
        steamOn,
        rust(RUST_GOG_EXECUTABLE, { error: 'No primary play task' }),
        rust(RUST_GOG_PRODUCT_API, { error: 'gog_product_api:offline' })
      )
    ),
    add(
      'legendary',
      'darwin',
      'dlc',
      'a DLC',
      scenario(installed('legendary', { isDlc: true }))
    ),
    add(
      'legendary',
      'darwin',
      'all-art',
      'an entry with a square, a cover and a logo',
      scenario(
        installed('legendary', {
          art: {
            art_square: 'https://art.test/square.jpg',
            art_cover: 'https://art.test/cover.jpg',
            art_logo: 'https://art.test/logo.png'
          }
        })
      )
    ),
    add(
      'legendary',
      'darwin',
      'null-art',
      'an entry whose logo is null and that has no cover',
      scenario(
        installed('legendary', {
          art: { art_square: 'https://art.test/square.jpg', art_logo: null }
        })
      )
    ),
    add(
      'legendary',
      'darwin',
      'settings-all-on',
      'every shortcut setting on',
      scenario(installed('legendary'), {
        global: {
          addStartMenuShortcuts: true,
          addSteamShortcuts: true
        }
      })
    ),
    add(
      'legendary',
      'darwin',
      'settings-all-off',
      'every shortcut setting off',
      scenario(installed('legendary'), {
        global: { addDesktopShortcuts: false }
      })
    ),
    add(
      'legendary',
      'darwin',
      'settings-unset',
      'a config.json holding none of the four shortcut settings',
      scenario(installed('legendary'), {
        global: {
          addDesktopShortcuts: null,
          addStartMenuShortcuts: null,
          addSteamShortcuts: null,
          defaultSteamPath: null
        }
      })
    ),
    add(
      'legendary',
      'darwin',
      'exists-after-false',
      'Rust answers that no shortcut is on disk',
      scenario(
        installed('legendary'),
        rust(RUST_SHORTCUTS_ADD, {
          answer: { written: [], failed: [], refused: [], existsAfter: false }
        })
      )
    ),
    add(
      'legendary',
      'darwin',
      'answer-not-an-object',
      'Rust answers something that is not an outcome',
      scenario(
        installed('legendary'),
        rust(RUST_SHORTCUTS_ADD, { answer: null })
      )
    ),
    add(
      'legendary',
      'darwin',
      'rust-rejects',
      'the add op rejects',
      scenario(
        installed('legendary'),
        rust(RUST_SHORTCUTS_ADD, { error: 'shortcuts_add:failed' })
      )
    )
  ]
}

function shortcutsExistsCases(): ShortcutsCase[] {
  const exists = caseFor('shortcutsExists')
  return [
    ...commonCases('shortcutsExists'),
    exists(
      'gog',
      'win32',
      'not-there',
      'Rust answers no',
      scenario(installed('gog'), rust(RUST_SHORTCUTS_EXIST, { answer: false }))
    ),
    exists(
      'legendary',
      'darwin',
      'rust-rejects',
      'the exists op rejects',
      scenario(
        installed('legendary'),
        rust(RUST_SHORTCUTS_EXIST, { error: 'shortcuts_exist:bad-args' })
      )
    )
  ]
}

function removeShortcutCases(): ShortcutsCase[] {
  const remove = caseFor('removeShortcut')
  return [
    ...commonCases('removeShortcut'),
    remove(
      'gog',
      'win32',
      'steam-shortcuts-on',
      'a remove looks nothing up',
      scenario(installed('gog'), steamOn)
    ),
    remove(
      'legendary',
      'darwin',
      'still-there',
      'Rust answers that a shortcut is still on disk',
      scenario(
        installed('legendary'),
        rust(RUST_SHORTCUTS_REMOVE, {
          answer: { removed: [], refused: [], existsAfter: true }
        })
      )
    ),
    remove(
      'legendary',
      'darwin',
      'rust-rejects',
      'the remove op rejects',
      scenario(
        installed('legendary'),
        rust(RUST_SHORTCUTS_REMOVE, { error: 'shortcuts_remove:failed' })
      )
    )
  ]
}

function addToSteamCases(): ShortcutsCase[] {
  const add = caseFor('addToSteam')
  return [
    ...commonCases('addToSteam'),
    ...gogIconCases('addToSteam', 'darwin'),
    add(
      'gog',
      'linux',
      'icon-lookup-fails',
      'the product API call rejects',
      scenario(
        installed('gog'),
        rust(RUST_GOG_PRODUCT_API, { error: 'gog_product_api:offline' })
      )
    ),
    ...gogIconCases('addToSteam', 'win32'),
    add(
      'legendary',
      'darwin',
      'not-added',
      'Rust answers no',
      scenario(
        installed('legendary'),
        rust(RUST_SHORTCUTS_STEAM_ADD, { answer: false })
      )
    ),
    add(
      'legendary',
      'darwin',
      'answer-not-a-boolean',
      'Rust answers something that is not true',
      scenario(
        installed('legendary'),
        rust(RUST_SHORTCUTS_STEAM_ADD, { answer: 'yes' })
      )
    ),
    add(
      'legendary',
      'darwin',
      'rust-rejects',
      'the Add to Steam op rejects',
      scenario(
        installed('legendary'),
        rust(RUST_SHORTCUTS_STEAM_ADD, { error: 'shortcuts_steam_add:failed' })
      )
    )
  ]
}

function removeFromSteamCases(): ShortcutsCase[] {
  const remove = caseFor('removeFromSteam')
  return [
    ...commonCases('removeFromSteam'),
    remove(
      'gog',
      'win32',
      'steam-shortcuts-on',
      'a remove looks nothing up',
      scenario(installed('gog'), steamOn)
    ),
    remove(
      'legendary',
      'darwin',
      'answer-ignored',
      'Rust answers something the handle drops',
      scenario(
        installed('legendary'),
        rust(RUST_SHORTCUTS_STEAM_REMOVE, { answer: true })
      )
    ),
    remove(
      'legendary',
      'darwin',
      'rust-rejects',
      'the remove op rejects',
      scenario(
        installed('legendary'),
        rust(RUST_SHORTCUTS_STEAM_REMOVE, {
          error: 'shortcuts_steam_remove:failed'
        })
      )
    )
  ]
}

function isAddedToSteamCases(): ShortcutsCase[] {
  const isAdded = caseFor('isAddedToSteam')
  return [
    ...commonCases('isAddedToSteam'),
    isAdded(
      'gog',
      'win32',
      'steam-shortcuts-on',
      'a check looks nothing up',
      scenario(installed('gog'), steamOn)
    ),
    isAdded(
      'legendary',
      'darwin',
      'not-added',
      'Rust answers no',
      scenario(
        installed('legendary'),
        rust(RUST_SHORTCUTS_STEAM_IS_ADDED, { answer: false })
      )
    ),
    isAdded(
      'legendary',
      'darwin',
      'rust-rejects',
      'the check op rejects',
      scenario(
        installed('legendary'),
        rust(RUST_SHORTCUTS_STEAM_IS_ADDED, {
          error: 'shortcuts_steam_is_added:failed'
        })
      )
    )
  ]
}

const CASES: ShortcutsCase[] = [
  ...shortcutsExistsCases(),
  ...addShortcutCases(),
  ...removeShortcutCases(),
  ...addToSteamCases(),
  ...removeFromSteamCases(),
  ...isAddedToSteamCases()
]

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
      name: String(name).replace(/_(\w)/g, (_, c: string) => c.toUpperCase()),
      optional: String(type).startsWith('Option<')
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

/** The descriptions of the two common cases whose game has no title. */
const TITLELESS = ['a library entry with no title', 'a game no library holds']

const register: RegisterResolvers = (ipc, services) =>
  registerShortcutsResolvers({
    ipc,
    managers: services.managers,
    config: services.config,
    requestRustInvoke: services.host.requestRustInvoke
  })

const recorded: ShortcutsGolden[] = []

const goldensOf = (channel: ShortcutChannel): ShortcutsGolden[] => {
  const goldens = recorded.filter((g) => g.channel === channel)
  expect(goldens.length).toBeGreaterThan(0)
  return goldens
}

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

  it('made exactly one shortcuts call per case, on its own channel’s op', () => {
    for (const golden of recorded) {
      const ops = golden.effects.flatMap((effect) =>
        'rust' in effect && effect.rust.startsWith('shortcuts_')
          ? [effect.rust]
          : []
      )
      expect(ops).toEqual([OP_OF[golden.channel]])
      expect(
        golden.effects.filter((effect) => !('rust' in effect))
      ).toStrictEqual([])
    }
  })

  it('sent the title alone for shortcutsExists', () => {
    for (const golden of goldensOf('shortcutsExists')) {
      expect(golden.effects).toHaveLength(1)
      const [request] = requestsOf(golden, RUST_SHORTCUTS_EXIST)
      // The renderer's own app name and runner, whatever the library holds.
      expect([request?.appName, request?.runner]).toEqual(golden.args)
      // No title key for a library entry without one; the `{}` sentinel of sideload and Steam has none
      // either, while the Epic, GOG and Amazon sentinels carry `title: ''`.
      const noKey =
        golden.description === 'a library entry with no title' ||
        hasNoIdentity(golden)
      expect(Object.keys(request ?? {})).toEqual(
        noKey ? ['appName', 'runner'] : ['appName', 'runner', 'title']
      )
      if (golden.description === 'a game no library holds' && !noKey) {
        expect(request?.title).toBe('')
      }
    }
  })

  it('shaped each reply as the channel does', () => {
    for (const golden of recorded) {
      const op = OP_OF[golden.channel]
      const script = golden.scenario.rust?.[op]
      if (!script || 'error' in script) {
        expect(golden.reply).toEqual({ threw: script?.error })
        continue
      }
      const { answer } = script
      const expected = {
        shortcutsExists: { value: answer },
        addShortcut: {
          value: (answer as { existsAfter?: unknown })?.existsAfter === true
        },
        removeShortcut: {
          value: (answer as { existsAfter?: unknown })?.existsAfter === true
        },
        addToSteam: { value: answer === true },
        removeFromSteam: { nothing: true },
        isAddedToSteam: { value: answer === true }
      }[golden.channel]
      expect([golden.channel, golden.description, golden.reply]).toEqual([
        golden.channel,
        golden.description,
        expected
      ])
    }
  })

  it('sent notify true on add and remove, and no settings on remove', () => {
    for (const golden of goldensOf('addShortcut')) {
      expect(requestsOf(golden, RUST_SHORTCUTS_ADD)[0]?.notify).toBe(true)
    }
    for (const golden of goldensOf('removeShortcut')) {
      const [request] = requestsOf(golden, RUST_SHORTCUTS_REMOVE)
      expect(Object.keys(request ?? {})).toEqual(['game', 'notify'])
      expect(request?.notify).toBe(true)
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

  it('asked the GOG icon only for a GOG game whose icon is drawn and not shipped', () => {
    for (const golden of recorded) {
      const drawn =
        golden.channel === 'addToSteam' ||
        (golden.channel === 'addShortcut' &&
          (golden.host !== 'win32' ||
            golden.scenario.global?.addSteamShortcuts === true))
      const shipped = (golden.scenario.tree ?? []).length > 0
      const asked = golden.effects.filter(
        (effect) => 'rust' in effect && effect.rust === RUST_GOG_PRODUCT_API
      ).length
      expect([golden.channel, golden.description, asked]).toEqual([
        golden.channel,
        golden.description,
        golden.runner === 'gog' && drawn && !shipped ? 1 : 0
      ])
    }
  })

  it('warned and went on when a GOG lookup failed', () => {
    let failed = 0
    for (const golden of recorded) {
      for (const [op, category, field] of [
        [RUST_GOG_EXECUTABLE, 'gog-executable-lookup-failed', 'gogExecutable'],
        [
          RUST_GOG_PRODUCT_API,
          'gog-product-icon-lookup-failed',
          'gogProductIcon'
        ]
      ] as const) {
        const script = golden.scenario.rust?.[op]
        const asked = golden.effects.some(
          (effect) => 'rust' in effect && effect.rust === op
        )
        if (!asked || !script || !('error' in script)) continue
        failed += 1
        expect(golden.logs).toContainEqual({ level: 'warning', category })
        const [request] = requestsOf(golden, OP_OF[golden.channel])
        expect((request as Request).game).not.toHaveProperty(field)
        expect(golden.reply).not.toHaveProperty('threw')
      }
    }
    expect(failed).toBeGreaterThan(0)
  })

  it('told Rust a Steam game cannot be added to Steam', () => {
    const steam = recorded.filter((g) => g.runner === 'steam')
    expect(steam.length).toBeGreaterThan(0)
    for (const golden of steam) {
      const [request] = requestsOf(golden, OP_OF[golden.channel])
      const game = (request as Request).game
      if (game) expect(game.canAddSteamShortcut).toBe(false)
    }
  })

  it('sent an empty title for a game without one', () => {
    const untitled = recorded.filter(
      (g) =>
        g.channel !== 'shortcutsExists' && TITLELESS.includes(g.description)
    )
    expect(untitled.length).toBeGreaterThan(0)
    for (const golden of untitled) {
      const [request] = requestsOf(golden, OP_OF[golden.channel])
      expect((request as Request).game?.title).toBe('')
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

  it('holds one golden per case, above the floor, for all six channels', () => {
    expect(
      SHORTCUT_CHANNELS.filter((c) => !CASES.some((x) => x.channel === c))
    ).toEqual([])
    syncShortcutsManifest(CASES, CASE_FLOOR)
    assertShortcutsManifest(CASES, CASE_FLOOR)
  })

  it('fails an empty case list', () => {
    expectEmptyShortcutsCasesToFail(CASE_FLOOR)
  })
})
