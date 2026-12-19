/**
 * The uninstall oracle (98.2-08): drives the real `uninstallGameCallback` and the five routers' `uninstall` through each
 * case and records, or compares, the golden the Rust port (`gamelib_app::uninstall`) replays.
 * `GAMELIB_WRITE_UNINSTALL_GOLDEN=1` records; the default run compares, so a hand edit of a golden or a change in the
 * TypeScript fails here.
 */
import type { Runner } from 'common/types'
import { GogRouterGame } from 'backend/storeManagers/gog/router/gogRouterGame'
import { LegendaryRouterGame } from 'backend/storeManagers/legendary/router/legendaryRouterGame'
import { NileRouterGame } from 'backend/storeManagers/nile/router/nileRouterGame'
import { SideloadRouterGame } from 'backend/storeManagers/sideload/router/sideloadRouterGame'
import { SteamRouterGame } from 'backend/storeManagers/steam/router/steamRouter'
import {
  assertUninstallManifest,
  caseId,
  checkReply,
  DEFAULT_PREFIX,
  OWN_PREFIX,
  Reject,
  removeReply,
  runUninstallCase,
  syncUninstallManifest,
  writeOrCompareUninstallGolden,
  type AppDataFile,
  type OtherGame,
  type Routers,
  type UninstallCase,
  type UninstallGolden
} from '../harness'

/** The fewest cases the family may hold; the Rust replay carries the same number. */
const CASE_FLOOR = 94

const ALL_FILES: AppDataFile[] = ['settings', 'log', 'lastPlayLog', 'fix']
const stored = { winePrefix: OWN_PREFIX, wineCrossoverBottle: 'Shared' }
const other: OtherGame = {
  runner: 'legendary',
  appName: 'other-app',
  title: 'Other Game',
  installPath: '/gamelib-golden/games/other'
}

const runnerChannel = (runner: Runner) => `${runner}_uninstall`

/** Everything asked for, so a case that stops early shows what it left alone. */
const everything = {
  shouldRemovePrefix: true,
  shouldRemoveSetting: true,
  stored,
  files: ALL_FILES
}

function sharedCases(runner: Runner): UninstallCase[] {
  const run = runnerChannel(runner)
  const one = (
    name: string,
    fields: Omit<UninstallCase, 'runner' | 'name'>
  ): UninstallCase => ({ runner, name, others: [other], ...fields })
  return [
    one('success', { files: ALL_FILES }),
    one('remove-settings', { shouldRemoveSetting: true, files: ALL_FILES }),
    one('remove-settings-nothing-there', { shouldRemoveSetting: true }),
    one('runner-refused', {
      ...everything,
      replies: {
        [run]: [{ stdout: '', stderr: 'Refused: nope', refused: true }]
      }
    }),
    one('runner-failed', {
      ...everything,
      replies: { [run]: [{ stdout: '', stderr: 'Failed: nope', failed: true }] }
    }),
    one('runner-throws', {
      ...everything,
      replies: { [run]: [new Reject(`${run}:failed`)] }
    }),
    one('precheck-refused', {
      ...everything,
      replies: {
        safety_check_removal: [
          checkReply('no', 'nested-known-install', 'legendary:other-app')
        ]
      }
    }),
    one('prefix-removed', { shouldRemovePrefix: true, stored }),
    one('prefix-none-stored', { shouldRemovePrefix: true, stored: {} }),
    one('prefix-default-stored', {
      shouldRemovePrefix: true,
      stored: { winePrefix: DEFAULT_PREFIX }
    }),
    one('prefix-bottle-removed', {
      shouldRemovePrefix: true,
      stored,
      replies: { engine_bottle_remove_per_game: [{ outcome: 'removed' }] }
    }),
    one('prefix-removal-refused', {
      shouldRemovePrefix: true,
      stored,
      replies: {
        safety_check_removal: [
          checkReply('yes'),
          checkReply('no', 'not-a-prefix')
        ]
      }
    }),
    one('census-unreadable', { ...everything, censusUnreadable: true })
  ]
}

const extra = (
  runner: Runner,
  name: string,
  fields: Omit<UninstallCase, 'runner' | 'name'>
): UninstallCase => ({ runner, name, others: [other], ...fields })

const bottle = (reply: unknown) => ({
  shouldRemovePrefix: true,
  stored,
  replies: { engine_bottle_remove_per_game: [reply] }
})

const NON_STEAM_EXTRAS: UninstallCase[] = [
  extra('legendary', 'everything', everything),
  extra('legendary', 'settings-unreadable', {
    ...everything,
    stored: 'unreadable'
  }),
  extra('legendary', 'precheck-unknown-census', {
    ...everything,
    censusUnreadable: true,
    replies: {
      safety_check_removal: [checkReply('unknown', 'known-installs-unreadable')]
    }
  }),
  extra('legendary', 'precheck-rejected', {
    ...everything,
    replies: { safety_check_removal: [new Reject('safety:failed')] }
  }),
  extra('legendary', 'prefix-removal-refused-at-delete', {
    shouldRemovePrefix: true,
    stored,
    replies: {
      safety_remove_tree: [removeReply('refused', 'no', 'is-protected-root')]
    }
  }),
  extra('legendary', 'prefix-removal-failed', {
    ...everything,
    replies: {
      safety_remove_tree: [removeReply('failed', 'no', 'delete-failed')]
    }
  }),
  extra('legendary', 'prefix-removal-rejected', {
    shouldRemovePrefix: true,
    stored,
    replies: { safety_remove_tree: [new Reject('safety:failed')] }
  }),
  extra('legendary', 'bottle-rejected', bottle(new Reject('engine:failed'))),
  extra(
    'gog',
    'bottle-refused-other',
    bottle({
      outcome: 'refused',
      reason: 'nested-known-install',
      otherKey: 'legendary:other-app'
    })
  ),
  extra(
    'gog',
    'bottle-refused-unknown-word',
    bottle({ outcome: 'refused', reason: 'brand-new-word' })
  ),
  extra(
    'nile',
    'bottle-failed',
    bottle({ outcome: 'failed', reason: 'still-present' })
  ),
  extra('nile', 'bottle-unreadable', bottle({ outcome: 'exploded' })),
  extra('legendary', 'settings-removal-refused', {
    shouldRemoveSetting: true,
    files: ALL_FILES,
    replies: {
      safety_check_removal: [checkReply('no', 'is-protected-root')]
    }
  }),
  extra('legendary', 'settings-removal-failed', {
    shouldRemoveSetting: true,
    files: ALL_FILES,
    replies: { safety_remove_tree: [new Reject('safety:failed')] }
  }),
  extra('legendary', 'settings-only-log-present', {
    shouldRemoveSetting: true,
    files: ['log']
  }),
  extra('legendary', 'traversal-app-name', {
    appName: '../escape',
    shouldRemoveSetting: true,
    files: ALL_FILES,
    replies: {
      safety_check_removal: [
        checkReply('no', 'outside-trust-root'),
        checkReply('no', 'outside-trust-root')
      ]
    }
  }),
  extra('gog', 'fix-file-refused', {
    files: ['fix'],
    replies: { safety_check_removal: [checkReply('no', 'is-trust-root')] }
  }),
  extra('legendary', 'runner-error', {
    ...everything,
    replies: {
      legendary_uninstall: [{ stdout: '', stderr: 'x', error: 'run failed' }]
    }
  }),
  extra('legendary', 'runner-abort', {
    ...everything,
    replies: {
      legendary_uninstall: [{ stdout: '', stderr: '', abort: true }]
    }
  }),
  extra('nile', 'runner-error', {
    ...everything,
    replies: {
      nile_uninstall: [{ stdout: '', stderr: 'x', error: 'run failed' }]
    }
  }),
  extra('nile', 'runner-abort', {
    ...everything,
    replies: { nile_uninstall: [{ stdout: '', stderr: '', abort: true }] }
  }),
  extra('legendary', 'shortcuts-remove-throws', {
    ...everything,
    replies: { shortcuts_remove: [new Reject('shortcuts:failed')] }
  }),
  extra('gog', 'shortcuts-remove-throws', {
    ...everything,
    replies: { shortcuts_remove: [new Reject('shortcuts:failed')] }
  }),
  extra('gog', 'steam-shortcut-remove-throws', {
    ...everything,
    replies: { shortcuts_steam_remove: [new Reject('shortcuts:failed')] }
  }),
  extra('nile', 'both-post-steps-throw', {
    ...everything,
    replies: {
      shortcuts_remove: [new Reject('shortcuts:failed')],
      shortcuts_steam_remove: [new Reject('shortcuts:failed')]
    }
  })
]

const steam = (
  name: string,
  fields: Omit<UninstallCase, 'runner' | 'name'> = {}
): UninstallCase => ({ runner: 'steam', name, others: [other], ...fields })

/** The route answers that the bridge removes from, with the bridge op's reply. */
const bridge = (
  name: string,
  reply: unknown,
  fields: Omit<UninstallCase, 'runner' | 'name' | 'replies'> = {},
  replies: Record<string, unknown[]> = {}
): UninstallCase =>
  steam(name, {
    shouldRemoveSetting: true,
    files: ALL_FILES,
    ...fields,
    replies: {
      steamlaunch_uninstall: [
        { route: 'bridge', bottle: 'GameLibSteamBridge-999000111' }
      ],
      steambridge_uninstall: [reply],
      ...replies
    }
  })

const route = (result: unknown) => ({
  replies: { steamlaunch_uninstall: [{ result }] }
})

const STEAM_CASES: UninstallCase[] = [
  steam('success', { files: ALL_FILES }),
  steam('remove-settings', { shouldRemoveSetting: true, files: ALL_FILES }),
  steam('prefix-requested', everything),
  steam('census-unreadable', { censusUnreadable: true }),
  steam('result-refused', {
    ...everything,
    ...route({ stdout: '', stderr: 'no known root', refused: true })
  }),
  steam('result-failed', {
    ...everything,
    ...route({ stdout: '', stderr: 'delete-failed', failed: true })
  }),
  steam('route-throws', {
    ...everything,
    replies: {
      steamlaunch_uninstall: [new Reject('steamlaunch_uninstall:failed')]
    }
  }),
  bridge('bridge-removed', { outcome: 'removed' }),
  bridge('bridge-absent', { outcome: 'absent' }),
  bridge(
    'bridge-removed-census-unreadable',
    { outcome: 'removed' },
    {
      censusUnreadable: true
    }
  ),
  bridge('bridge-refused', { outcome: 'refused', reason: 'in-use' }),
  bridge('bridge-refused-other', {
    outcome: 'refused',
    reason: 'nested-known-install',
    otherKey: 'legendary:other-app'
  }),
  bridge('bridge-error', { outcome: 'error', error: 'cxbottle failed' }),
  bridge(
    'bridge-error-seq-unreadable',
    { outcome: 'error', error: 'cxbottle failed' },
    {},
    { steampoll_next_notice_seq: [new Reject('steampoll:unreachable')] }
  ),
  bridge('bridge-unreadable', { outcome: 'exploded' }),
  bridge(
    'bridge-observe-failed',
    new Reject('steambridge_uninstall:observe-failed')
  ),
  bridge('bridge-rejected', new Reject('steambridge:shutting-down'))
]

const CASES: UninstallCase[] = [
  ...(['legendary', 'gog', 'nile', 'sideload'] as const).flatMap(sharedCases),
  ...NON_STEAM_EXTRAS,
  ...STEAM_CASES
]

const ROUTERS: Routers = {
  legendary: LegendaryRouterGame,
  gog: GogRouterGame,
  nile: NileRouterGame,
  sideload: SideloadRouterGame,
  steam: SteamRouterGame
}

const ids = CASES.map(caseId)
const recorded = new Map<string, UninstallGolden>()

const rustCalls = (id: string): string[] =>
  (recorded.get(id)?.effects ?? []).flatMap((effect) =>
    typeof effect.rust === 'string' ? [effect.rust] : []
  )

describe('uninstall oracle', () => {
  beforeAll(() => syncUninstallManifest(ids, CASE_FLOOR))

  it.each(CASES.map((testCase) => [caseId(testCase), testCase] as const))(
    '%s',
    async (id, testCase) => {
      const golden = await runUninstallCase(testCase, ROUTERS)
      recorded.set(id, golden)
      expect(golden.answer).toBeNull()
      writeOrCompareUninstallGolden(id, golden)
    }
  )

  it('holds one golden per case, at or above the floor', () => {
    assertUninstallManifest(ids, CASE_FLOOR)
  })

  it('removes nothing after a prefix pre-check refusal, and runs no uninstall (T-98.2-20)', () => {
    for (const runner of ['legendary', 'gog', 'nile', 'sideload']) {
      expect(rustCalls(`${runner}--precheck-refused`)).toEqual([
        'safety_check_removal'
      ])
    }
  })

  it('a Steam uninstall never asks about a prefix or a bottle of its own', () => {
    expect(rustCalls('steam--prefix-requested')).not.toContain(
      'engine_bottle_remove_per_game'
    )
  })
})
