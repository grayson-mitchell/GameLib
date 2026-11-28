/**
 * The legendary argv oracle (91-06, D-13): `LegendaryLibraryManager.commandToArgsArray` recorded from the
 * TypeScript before any Rust argv builder exists.
 *
 * Every case is a golden `{ fn, input, argv }` under
 * `src-tauri/crates/gamelib-legendary/tests/fixtures/golden/argv/<case>.json`. `input` is the
 * `LegendaryCommand` object in the insertion order the TS call site builds it (the builder walks
 * `Object.entries`, so the order is the argv order); `argv` is what the builder answered, or `{ threw }`.
 * A property the TS leaves `undefined` is absent from the JSON, as the Rust replay treats it. The paths in
 * a case are inside the fake HOME profile and are recorded as `<HOME>`.
 *
 * `GAMELIB_WRITE_LEGENDARY_GOLDEN=1` writes the goldens; the default compares, so a hand edit of a golden
 * fails. This file is deleted with the TypeScript in 91.1; the goldens stay.
 */
import { mkdirSync, writeFileSync } from 'fs'
import { join } from 'path'
import { Path } from 'backend/schemas'
import { createTestManagerDeps } from 'backend/testUtils/testServices'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  withLegendaryOracleProfile,
  writeOrCompareGolden
} from 'backend/testUtils/legendaryOracle/harness'
import LegendaryLibraryManager from '../../library'
import {
  LegendaryAppName,
  LegendaryPlatform,
  NonEmptyString,
  PositiveInteger,
  ValidWinePrefix
} from '../../commands/base'
import type { LegendaryCommand } from '../../commands'

const SLICE = 'argv'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const ARGV_FLOOR = 93

interface CaseContext {
  /** The fake HOME of this case: every path a case names is inside it. */
  home: string
  /** A wine prefix with a `user.reg`, so `ValidWinePrefix` accepts it. */
  prefix: string
}

interface ArgvCase {
  /** The golden file name; names the TS call site it models. */
  id: string
  build: (ctx: CaseContext) => LegendaryCommand
}

const app = (name: string) => LegendaryAppName.parse(name)
const nes = (value: string) => NonEmptyString.parse(value)
const num = (value: number) => PositiveInteger.parse(value)
const platform = (value: string) => LegendaryPlatform.parse(value)
/** A command the type system would refuse (a `false` flag, an `undefined` value), recorded as the builder sees it. */
const loose = (command: object) => command as LegendaryCommand

// ---------------------------------------------------------------------------------------------
// install, update, repair (games.ts)
// ---------------------------------------------------------------------------------------------

/** games.ts install(): platform, base path, skip-dlcs, -y; the caller then adds options in this order. */
const installBase = ({ home }: CaseContext, installPlatform = 'Windows') => ({
  subcommand: 'install' as const,
  appName: app('Fortnite'),
  '--platform': platform(installPlatform),
  '--base-path': Path.parse(join(home, 'Games')),
  '--skip-dlcs': true as const,
  '-y': true as const
})

const INSTALL_CASES: ArgvCase[] = [
  {
    id: 'argv--install-plain',
    build: (ctx) => ({ ...installBase(ctx), '--skip-sdl': true })
  },
  {
    id: 'argv--install-max-workers',
    build: (ctx) => ({
      ...installBase(ctx),
      '--max-workers': num(8),
      '--skip-sdl': true
    })
  },
  {
    id: 'argv--install-no-https',
    build: (ctx) => ({
      ...installBase(ctx),
      '--no-https': true,
      '--skip-sdl': true
    })
  },
  {
    id: 'argv--install-max-workers-no-https',
    build: (ctx) => ({
      ...installBase(ctx),
      '--max-workers': num(4),
      '--no-https': true,
      '--skip-sdl': true
    })
  },
  {
    // sdlList in place of --skip-sdl: `--install-tag=` first, then one `--install-tag <tag>` per entry.
    id: 'argv--install-sdl-list',
    build: (ctx) => ({
      ...installBase(ctx),
      sdlList: [nes('hd_textures'), nes('sounds_en')]
    })
  },
  {
    id: 'argv--install-sdl-single-with-workers',
    build: (ctx) => ({
      ...installBase(ctx),
      '--max-workers': num(2),
      sdlList: [nes('required')]
    })
  },
  {
    // The builder tests `command.sdlList` for truthiness, and an empty array is truthy (the call site
    // guards with `sdlList?.length`, so only the builder is pinned here).
    id: 'argv--install-empty-sdl-list',
    build: (ctx) => ({ ...installBase(ctx), sdlList: [] })
  },
  {
    // games.ts install() on a `MemoryError:` retry: the same command object gains `--max-shared-memory`
    // after everything else, so it comes last.
    id: 'argv--install-memory-retry',
    build: (ctx) => ({
      ...installBase(ctx),
      '--max-workers': num(8),
      '--skip-sdl': true,
      '--max-shared-memory': num(5000)
    })
  },
  {
    id: 'argv--install-mac-platform',
    build: (ctx) => ({ ...installBase(ctx, 'Mac'), '--skip-sdl': true })
  },
  {
    id: 'argv--install-win32-platform',
    build: (ctx) => ({ ...installBase(ctx, 'Win32'), '--skip-sdl': true })
  },
  {
    id: 'argv--install-path-with-spaces',
    build: ({ home }) => ({
      subcommand: 'install',
      appName: app('Fortnite'),
      '--platform': platform('Windows'),
      '--base-path': Path.parse(join(home, 'My Games', 'Épic')),
      '--skip-dlcs': true,
      '-y': true,
      '--skip-sdl': true
    })
  },
  {
    // The builder walks the object, so a flag placed ahead of the subcommand key still follows the
    // positionals (the EOS overlay install builds `'-y'` first).
    id: 'argv--install-flag-keys-before-subcommand',
    build: ({ home }) => ({
      '-y': true,
      subcommand: 'install',
      appName: app('Fortnite'),
      '--base-path': Path.parse(join(home, 'Games'))
    })
  },
  {
    // games.ts update(): -y, then --skip-sdl, then the optional workers and https flags.
    id: 'argv--update-plain',
    build: () => ({
      subcommand: 'update',
      appName: app('Fortnite'),
      '-y': true,
      '--skip-sdl': true
    })
  },
  {
    id: 'argv--update-max-workers-no-https',
    build: () => ({
      subcommand: 'update',
      appName: app('Fortnite'),
      '-y': true,
      '--skip-sdl': true,
      '--max-workers': num(6),
      '--no-https': true
    })
  },
  {
    // games.ts repair(): the same fields as update with `repair`.
    id: 'argv--repair-plain',
    build: () => ({
      subcommand: 'repair',
      appName: app('Fortnite'),
      '-y': true,
      '--skip-sdl': true
    })
  },
  {
    id: 'argv--repair-max-workers-no-https',
    build: () => ({
      subcommand: 'repair',
      appName: app('Fortnite'),
      '-y': true,
      '--skip-sdl': true,
      '--max-workers': num(3),
      '--no-https': true
    })
  },
  {
    // `download` is an InstallCommand subcommand the switch does not list: no app name is pushed.
    id: 'argv--download-has-no-positional',
    build: () => ({
      subcommand: 'download',
      appName: app('Fortnite'),
      '-y': true
    })
  }
]

// ---------------------------------------------------------------------------------------------
// uninstall, import, move, sync-saves (games.ts, library.ts, save_sync.ts)
// ---------------------------------------------------------------------------------------------

const LIFECYCLE_CASES: ArgvCase[] = [
  {
    id: 'argv--uninstall',
    build: () => ({
      subcommand: 'uninstall',
      appName: app('Fortnite'),
      '-y': true
    })
  },
  {
    // games.ts forceUninstall().
    id: 'argv--force-uninstall-keep-files',
    build: () => ({
      subcommand: 'uninstall',
      appName: app('Fortnite'),
      '-y': true,
      '--keep-files': true
    })
  },
  {
    // games.ts importGame(): the directory follows the app name.
    id: 'argv--import-windows',
    build: ({ home }) => ({
      subcommand: 'import',
      appName: app('Fortnite'),
      installationDirectory: Path.parse(join(home, 'Games', 'Fortnite')),
      '--with-dlcs': true,
      '--platform': platform('Windows')
    })
  },
  {
    id: 'argv--import-mac-path-with-spaces',
    build: ({ home }) => ({
      subcommand: 'import',
      appName: app('Fortnite'),
      installationDirectory: Path.parse(
        join(home, 'Applications', 'Some Game')
      ),
      '--with-dlcs': true,
      '--platform': platform('Mac')
    })
  },
  {
    // library.ts changeGameInstallPath(): the base path follows the app name.
    id: 'argv--move-skip-move',
    build: ({ home }) => ({
      subcommand: 'move',
      appName: app('Fortnite'),
      newBasePath: Path.parse(join(home, 'Games2')),
      '--skip-move': true
    })
  },
  // games.ts syncSaves(arg, path): `[arg]: true` for each flag the settings page offers, then the
  // save path and -y.
  ...(
    [
      '--skip-upload',
      '--skip-download',
      '--force-download',
      '--force-upload'
    ] as const
  ).map(
    (arg): ArgvCase => ({
      id: `argv--sync-saves${arg.slice(1)}`,
      build: ({ home }) =>
        loose({
          subcommand: 'sync-saves',
          appName: app('Fortnite'),
          [arg]: true,
          '--save-path': Path.parse(join(home, 'Saves')),
          '-y': true
        })
    })
  ),
  {
    // save_sync.ts: computing the default save path, no -y and no --save-path.
    id: 'argv--sync-saves-accept-path',
    build: () => ({
      subcommand: 'sync-saves',
      appName: app('Fortnite'),
      '--skip-upload': true,
      '--skip-download': true,
      '--accept-path': true
    })
  }
]

// ---------------------------------------------------------------------------------------------
// list, info, status, auth, cleanup, version
// ---------------------------------------------------------------------------------------------

const READ_CASES: ArgvCase[] = [
  {
    // library.ts refreshLegendary().
    id: 'argv--list-third-party',
    build: () => ({ subcommand: 'list', '--third-party': true })
  },
  {
    // library.ts getInstallInfo(): --json then --platform, then --offline when Epic is offline.
    id: 'argv--info-json-platform',
    build: () => ({
      subcommand: 'info',
      appName: app('Fortnite'),
      '--json': true,
      '--platform': platform('Windows')
    })
  },
  {
    id: 'argv--info-json-platform-offline',
    build: () => ({
      subcommand: 'info',
      appName: app('Fortnite'),
      '--json': true,
      '--platform': platform('Mac'),
      '--offline': true
    })
  },
  {
    // signInProbe/runnerProbes.ts.
    id: 'argv--status-json',
    build: () => ({ subcommand: 'status', '--json': true })
  },
  {
    // eos_overlay.ts updateInfo(): a bare status.
    id: 'argv--status-bare',
    build: () => ({ subcommand: 'status' })
  },
  {
    id: 'argv--status-offline-json',
    build: () => ({ subcommand: 'status', '--offline': true, '--json': true })
  },
  {
    id: 'argv--status-offline',
    build: () => ({ subcommand: 'status', '--offline': true })
  },
  {
    // user.ts login().
    id: 'argv--auth-code',
    build: () => ({ subcommand: 'auth', '--code': nes('0123456789abcdef') })
  },
  {
    // user.ts logout().
    id: 'argv--auth-delete',
    build: () => ({ subcommand: 'auth', '--delete': true })
  },
  {
    // utils.ts startLegendaryCleanup().
    id: 'argv--cleanup',
    build: () => ({ subcommand: 'cleanup' })
  },
  {
    id: 'argv--cleanup-keep-manifests',
    build: () => ({ subcommand: 'cleanup', '--keep-manifests': true })
  },
  {
    // helperBinaries/index.ts getLegendaryVersion(): no subcommand at all.
    id: 'argv--version-no-subcommand',
    build: () => ({ subcommand: undefined, '--version': true })
  }
]

// ---------------------------------------------------------------------------------------------
// eos-overlay and egl-sync (eos_overlay.ts, library.ts)
// ---------------------------------------------------------------------------------------------

const EOS_CASES: ArgvCase[] = [
  {
    // eos_overlay.ts install(), the size probe: no -y.
    id: 'argv--eos-install-size-probe',
    build: ({ home }) => ({
      subcommand: 'eos-overlay',
      action: 'install',
      '--path': Path.parse(join(home, 'tools', 'eos_overlay'))
    })
  },
  {
    // The real install: `'-y'` is the first key.
    id: 'argv--eos-install-yes',
    build: ({ home }) => ({
      '-y': true,
      subcommand: 'eos-overlay',
      action: 'install',
      '--path': Path.parse(join(home, 'tools', 'eos_overlay'))
    })
  },
  {
    id: 'argv--eos-remove-yes',
    build: () => ({ '-y': true, subcommand: 'eos-overlay', action: 'remove' })
  },
  {
    id: 'argv--eos-enable',
    build: () => ({ subcommand: 'eos-overlay', action: 'enable' })
  },
  {
    id: 'argv--eos-enable-prefix',
    build: ({ prefix }) => ({
      subcommand: 'eos-overlay',
      action: 'enable',
      '--prefix': ValidWinePrefix.parse(prefix)
    })
  },
  {
    id: 'argv--eos-disable',
    build: () => ({ subcommand: 'eos-overlay', action: 'disable' })
  },
  {
    id: 'argv--eos-disable-prefix',
    build: ({ prefix }) => ({
      subcommand: 'eos-overlay',
      action: 'disable',
      '--prefix': ValidWinePrefix.parse(prefix)
    })
  },
  {
    id: 'argv--eos-info',
    build: () => ({ subcommand: 'eos-overlay', action: 'info' })
  },
  {
    id: 'argv--eos-info-prefix',
    build: ({ prefix }) => ({
      subcommand: 'eos-overlay',
      action: 'info',
      '--prefix': ValidWinePrefix.parse(prefix)
    })
  },
  {
    // The action is a positional the switch emits, whatever the action (here `update`, unused by the TS).
    id: 'argv--eos-update-app-bottle',
    build: () => ({
      subcommand: 'eos-overlay',
      action: 'update',
      '--app': app('Fortnite'),
      '--bottle': nes('GameLib Bottle')
    })
  },
  {
    // library.ts toggleGamesSync('unlink').
    id: 'argv--egl-sync-unlink',
    build: () => ({ subcommand: 'egl-sync', '-y': true, '--unlink': true })
  },
  {
    // toggleGamesSync(prefix) on macOS and Linux.
    id: 'argv--egl-sync-enable-wine-prefix',
    build: ({ prefix }) => ({
      subcommand: 'egl-sync',
      '-y': true,
      '--enable-sync': true,
      '--egl-wine-prefix': Path.parse(prefix)
    })
  },
  {
    // toggleGamesSync on Windows: no prefix.
    id: 'argv--egl-sync-enable-windows',
    build: () => ({ subcommand: 'egl-sync', '-y': true, '--enable-sync': true })
  }
]

// ---------------------------------------------------------------------------------------------
// launch (games.ts launch(), runnerLaunchArgv.ts)
// ---------------------------------------------------------------------------------------------

const launchWith = (fields: object, appName = 'Fortnite'): LegendaryCommand =>
  loose({ subcommand: 'launch', appName: app(appName), ...fields })

const LAUNCH_CASES: ArgvCase[] = [
  {
    // No launcher args and no game arguments: extraArguments is the empty string the helper always sets.
    id: 'argv--launch-plain',
    build: () => launchWith({ extraArguments: '' })
  },
  {
    id: 'argv--launch-wine',
    build: ({ home }) =>
      launchWith({
        extraArguments: '',
        '--wine': Path.parse(join(home, 'wine', 'bin', 'wine64')),
        '--wrapper': nes('gamemoderun')
      })
  },
  {
    // getWineFlags() for proton.
    id: 'argv--launch-no-wine-wrapper',
    build: ({ home }) =>
      launchWith({
        extraArguments: '',
        '--no-wine': true,
        '--wrapper': nes(`"${join(home, 'umu-run')}"`)
      })
  },
  {
    // Every flag the TS adds, in the order games.ts adds them.
    id: 'argv--launch-every-ts-flag',
    build: ({ home }) =>
      launchWith({
        extraArguments: '-windowed',
        gameArguments: ['-fullscreen=0'],
        '--wine': Path.parse(join(home, 'wine', 'bin', 'wine64')),
        '--wrapper': nes('gamemoderun'),
        '--skip-version-check': true,
        '--language': nes('de'),
        '--override-exe': Path.parse(
          join(home, 'Games', 'Fortnite', 'alt.exe')
        ),
        '--offline': true,
        '--origin': true,
        '--ubisoft': true
      })
  },
  {
    id: 'argv--launch-skip-version-check',
    build: () =>
      launchWith({ extraArguments: '', '--skip-version-check': true })
  },
  {
    id: 'argv--launch-language',
    build: () => launchWith({ extraArguments: '', '--language': nes('fr') })
  },
  {
    id: 'argv--launch-override-exe',
    build: ({ home }) =>
      launchWith({
        extraArguments: '',
        '--override-exe': Path.parse(join(home, 'Games', 'alt.exe'))
      })
  },
  {
    id: 'argv--launch-offline',
    build: () => launchWith({ extraArguments: '', '--offline': true })
  },
  {
    id: 'argv--launch-origin',
    build: () =>
      launchWith(
        { extraArguments: '', '--origin': true },
        'Origin.OFR.50.0001234'
      )
  },
  {
    id: 'argv--launch-ubisoft',
    build: () =>
      launchWith({ extraArguments: '', '--ubisoft': true }, 'ubisoft-app')
  },
  {
    // The flags the capture tool and later plans use that the TS types carry.
    id: 'argv--launch-dry-run-json',
    build: () =>
      launchWith({ extraArguments: '', '--dry-run': true, '--json': true })
  },
  {
    id: 'argv--launch-crossover-flags',
    build: ({ home }) =>
      launchWith({
        extraArguments: '',
        '--crossover': true,
        '--crossover-app': Path.parse(
          join(home, 'Applications', 'CrossOver.app')
        ),
        '--crossover-bottle': nes('Epic')
      })
  },
  // extraArguments goes through npm shlex.split.
  ...(
    [
      ['plain-words', '-windowed -nosplash'],
      ['double-quoted', '-name "Player One" -x'],
      ['single-quoted', "-name 'Player One' -x"],
      ['nested-quotes', `-opt "a 'b c' d" -z`],
      ['escaped-space', '-path /a\\ b/c'],
      ['hash-comment', '-a #-b -c'],
      ['hash-inside-word', '-a b#c'],
      ['unterminated-double-quote', '-a "b c'],
      ['unterminated-single-quote', "-a 'b c"],
      ['empty-string', ''],
      ['whitespace-only', '   \t  '],
      ['equals-and-dashes', '--foo=bar -- -baz'],
      ['adjacent-quotes', `-a "b"'c'd`]
    ] as const
  ).map(
    ([name, extraArguments]): ArgvCase => ({
      id: `argv--launch-extra-${name}`,
      build: () => launchWith({ extraArguments })
    })
  ),
  {
    // games.ts: `gameArguments` go last, after `--`, one argv entry each, never re-split.
    id: 'argv--launch-game-arguments',
    build: () =>
      launchWith({
        extraArguments: '',
        gameArguments: ['-a', 'b c', '--wrapper', 'x']
      })
  },
  {
    id: 'argv--launch-game-arguments-after-options',
    build: ({ home }) =>
      launchWith({
        extraArguments: '-windowed',
        gameArguments: ['--override-exe', '/evil.exe'],
        '--wine': Path.parse(join(home, 'wine', 'bin', 'wine64')),
        '--skip-version-check': true,
        '--offline': true
      })
  },
  {
    // An empty array adds no `--`.
    id: 'argv--launch-empty-game-arguments',
    build: () => launchWith({ extraArguments: '', gameArguments: [] })
  },
  {
    id: 'argv--launch-game-arguments-empty-entries',
    build: () =>
      launchWith({ extraArguments: '', gameArguments: ['', ' ', "it's"] })
  },
  {
    // A dlc launch uses the dlc app name.
    id: 'argv--launch-dlc-app-name',
    build: () =>
      launchWith({ extraArguments: '' }, 'a5ee1a2e3b7c4d45b2a4a1a8d6b5f1c0')
  }
]

// ---------------------------------------------------------------------------------------------
// builder semantics
// ---------------------------------------------------------------------------------------------

const SEMANTICS_CASES: ArgvCase[] = [
  {
    // `false` is skipped, never emitted as a bare flag.
    id: 'argv--semantics-false-flag-skipped',
    build: () =>
      loose({
        subcommand: 'uninstall',
        appName: app('Fortnite'),
        '-y': true,
        '--keep-files': false
      })
  },
  {
    id: 'argv--semantics-undefined-skipped',
    build: () =>
      loose({
        subcommand: 'install',
        appName: app('Fortnite'),
        '--max-workers': undefined,
        '--no-https': undefined,
        '-y': true
      })
  },
  {
    id: 'argv--semantics-empty-string-and-zero-skipped',
    build: () =>
      loose({
        subcommand: 'launch',
        appName: app('Fortnite'),
        extraArguments: '',
        '--language': '',
        '--max-workers': 0
      })
  },
  {
    id: 'argv--semantics-number-stringified',
    build: () =>
      loose({
        subcommand: 'install',
        appName: app('Fortnite'),
        '--max-workers': num(16),
        '--dl-timeout': num(30),
        '--max-shared-memory': num(5000)
      })
  },
  {
    // The base flags `-v`, `-J` and `-A` sit with the other dash keys, in insertion order.
    id: 'argv--semantics-base-flags',
    build: () => ({
      subcommand: 'list',
      '-v': true,
      '-J': true,
      '-A': num(30),
      '--third-party': true
    })
  },
  {
    id: 'argv--semantics-base-flags-before-subcommand',
    build: () => ({
      '-A': num(15),
      '-J': true,
      subcommand: 'status',
      '--json': true
    })
  },
  {
    id: 'argv--semantics-long-base-flags',
    build: () => ({
      subcommand: 'list',
      '--debug': true,
      '--pretty-json': true,
      '--api-timeout': num(60),
      '--yes': true
    })
  },
  {
    // Non-dash properties other than the ones the switch reads are not emitted.
    id: 'argv--semantics-non-dash-keys-ignored',
    build: () =>
      loose({
        subcommand: 'status',
        appName: 'ignored-for-status',
        extraArguments: 'ignored too',
        '--json': true
      })
  },
  {
    id: 'argv--semantics-no-subcommand-no-flags',
    build: () => ({ subcommand: undefined })
  },
  {
    id: 'argv--semantics-app-name-with-unicode-and-spaces',
    build: () => ({
      subcommand: 'info',
      appName: app('Ünï cödé app'),
      '--json': true
    })
  },
  {
    // The URI and URL options carry a value through toString().
    id: 'argv--semantics-manifest-and-base-url',
    build: () =>
      loose({
        subcommand: 'install',
        appName: app('Fortnite'),
        '--manifest': 'https://example.invalid/m.manifest',
        '--base-url': 'https://cdn.example.invalid/',
        '--preferred-cdn': nes('cloudflare.epicgamescdn.com')
      })
  }
]

const CASES: readonly ArgvCase[] = [
  ...INSTALL_CASES,
  ...LIFECYCLE_CASES,
  ...READ_CASES,
  ...EOS_CASES,
  ...LAUNCH_CASES,
  ...SEMANTICS_CASES
]

/** A recorded output: the argv, or the error the builder threw. */
function record(run: () => string[]): { argv: string[] } | { threw: string } {
  try {
    return { argv: run() }
  } catch (error) {
    const e = error as Error
    return { threw: `${e.name}: ${e.message}` }
  }
}

describe('legendary argv oracle: commandToArgsArray', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await withLegendaryOracleProfile((profile) => {
      const prefix = join(profile.home, 'prefix')
      mkdirSync(prefix, { recursive: true })
      writeFileSync(join(prefix, 'user.reg'), '')
      const manager = new LegendaryLibraryManager(
        createTestManagerDeps({ paths: profile.paths })
      )
      const input = c.build({ home: profile.home, prefix })
      const recorded = record(() => manager.commandToArgsArray(input))
      writeOrCompareGolden(
        SLICE,
        c.id,
        profile.normaliseValue({
          fn: 'commandToArgsArray',
          input,
          ...recorded
        })
      )
    })
  })

  it('has the vacuous-pass guards', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(SLICE, ids, ARGV_FLOOR)
    assertManifest(SLICE, ids, ARGV_FLOOR)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(SLICE, ARGV_FLOOR)
  })
})
