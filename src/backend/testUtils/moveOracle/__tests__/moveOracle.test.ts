/**
 * The move oracle (98.2-18): drives the real `moveInstall` handler and every runner's move through each case and records, or
 * compares, the golden the Rust port (`gamelib_app::move_game`) replays. `GAMELIB_WRITE_MOVE_GOLDEN=1` records; the default
 * run compares, so a hand edit of a golden or a change in the TypeScript fails here.
 */
import type { Runner } from 'common/types'
import {
  Cancel,
  caseId,
  holdToFloor,
  Reject,
  runMoveCase,
  STEAM_APP_ID,
  writeOrCompareMoveGolden,
  type MoveCase,
  type MoveGolden,
  type MoveStack,
  type MoveStacks,
  type SteamLibrary,
  type TreeEntry
} from '../harness'

/** The fewest cases the family may hold; the Rust replay carries the same number. */
const CASE_FLOOR = 88

/**
 * One host platform's modules. `moveNative.ts` reads `process.platform` when it loads, so each platform is its own registry.
 * The routers are required here, not in the harness: the shim schedule censuses count who imports a router, and a non-test
 * file would read as a new caller.
 */
function loadStack(platform: 'darwin' | 'linux'): MoveStack {
  const real = Object.getOwnPropertyDescriptor(process, 'platform')!
  Object.defineProperty(process, 'platform', {
    ...real,
    value: platform
  })
  let stack: MoveStack | undefined
  try {
    jest.isolateModules(() => {
      /* eslint-disable @typescript-eslint/no-require-imports */
      stack = {
        registerInstallFlows: require('backend/sidecar/installFlowRegistration')
          .registerInstallFlows,
        routers: {
          legendary:
            require('backend/storeManagers/legendary/router/legendaryRouterGame')
              .LegendaryRouterGame,
          gog: require('backend/storeManagers/gog/router/gogRouterGame')
            .GogRouterGame,
          nile: require('backend/storeManagers/nile/router/nileRouterGame')
            .NileRouterGame,
          sideload:
            require('backend/storeManagers/sideload/router/sideloadRouterGame')
              .SideloadRouterGame,
          steam: require('backend/storeManagers/steam/router/steamRouter')
            .SteamRouterGame
        },
        logger: require('backend/logger'),
        i18next: require('i18next').default
      }
      /* eslint-enable @typescript-eslint/no-require-imports */
    })
  } finally {
    Object.defineProperty(process, 'platform', real)
  }
  return stack!
}

const NEW_PATH = '/gamelib-golden/new-place'

const moveOp: Partial<Record<Runner, string>> = {
  legendary: 'legendary_move_install',
  gog: 'gog_move_install',
  nile: 'nile_move_install'
}

/** The cases of a runner whose move is one Rust op. */
function storeCases(runner: 'legendary' | 'gog' | 'nile'): MoveCase[] {
  const op = moveOp[runner]!
  const one = (
    name: string,
    description: string,
    reply?: unknown,
    path = NEW_PATH
  ): MoveCase => ({
    runner,
    name,
    description,
    path,
    ...(reply === undefined ? {} : { replies: { [op]: [reply] } })
  })
  return [
    one('done', 'the store moved the game'),
    one('done-two-dot-name', 'a folder name that begins with two dots passes', {
      status: 'done'
    }),
    one('error', 'the store answered an error with its text', {
      status: 'error',
      error: 'rsync exited with code 23'
    }),
    one('error-no-text', 'the store answered an error with no text', {
      status: 'error'
    }),
    one('aborted', 'the store answered that the move was aborted', {
      status: 'abort'
    }),
    one(
      'call-rejected',
      'the move op never answered',
      new Reject(`${op}:failed`)
    ),
    one('unreadable-reply', 'the move op answered something unreadable', null)
  ].map((testCase) =>
    testCase.name === 'done-two-dot-name'
      ? { ...testCase, path: '/gamelib-golden/..hidden/games' }
      : testCase
  )
}

const rejected = (
  runner: Runner,
  name: string,
  path: string,
  description: string
): MoveCase => ({ runner, name, description, path })

const OTHER_CASES: MoveCase[] = [
  {
    runner: 'sideload',
    name: 'not-implemented',
    description: 'a sideloaded game has no move',
    path: NEW_PATH
  },
  rejected('gog', 'rejected-relative', 'games/moved', 'a relative path'),
  rejected('gog', 'rejected-dot-segment', '/games/../etc', 'a .. segment'),
  rejected('gog', 'rejected-blank', '   ', 'a blank path'),
  rejected('gog', 'rejected-nul-byte', '/games/\u0000moved', 'a NUL byte'),
  rejected(
    'gog',
    'rejected-relative-dot-segment',
    '../games',
    'relative is said before the .. segment'
  ),
  rejected(
    'gog',
    'rejected-backslash-dot-segment',
    '/games\\..\\etc',
    'backslashes count as separators'
  ),
  rejected('legendary', 'rejected-relative', 'moved', 'a relative path'),
  rejected('nile', 'rejected-dot-segment', '/games/..', 'a .. segment'),
  rejected('sideload', 'rejected-relative', 'moved', 'a relative path'),
  rejected('steam', 'rejected-dot-segment', '/games/../etc', 'a .. segment')
]

const CURRENT = '<HOME>/Steam/steamapps/common/Alpha'
const IN_LIB_B = '<HOME>/LibB/steamapps/common/Alpha'
const ACF = `appmanifest_${STEAM_APP_ID}.acf`

const library = (name: string, isPrimary = false): SteamLibrary => ({
  path: `<HOME>/${name}`,
  steamappsDir: `<HOME>/${name}/steamapps`,
  isPrimary
})

const LIBRARIES: SteamLibrary[] = [library('Steam', true), library('LibB')]

const BASE_TREE: TreeEntry[] = [
  { dir: CURRENT },
  { file: `<HOME>/Steam/steamapps/${ACF}` },
  { dir: '<HOME>/LibB/steamapps/common' }
]

const BRIDGE_BOTTLE = `<HOME>/home/Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-${STEAM_APP_ID}`

interface SteamFields extends Omit<
  Partial<MoveCase>,
  'runner' | 'name' | 'tree'
> {
  /** Extra entries on top of the two libraries and the installed game. */
  tree?: TreeEntry[]
}

function steam(
  name: string,
  description: string,
  fields: SteamFields = {}
): MoveCase {
  const { tree, path, ...rest } = fields
  return {
    runner: 'steam',
    name,
    description,
    path: path ?? '<HOME>/LibB',
    libraries: LIBRARIES,
    reconciledPath: IN_LIB_B,
    ...rest,
    tree: [...BASE_TREE, ...(tree ?? [])]
  }
}

/** A move into a new folder, which Steam first adds as a library. */
const intoNewFolder = (fields: SteamFields = {}): SteamFields => ({
  path: '<HOME>/Fresh',
  tree: [{ dir: '<HOME>/Fresh' }],
  reconciledPath: '<HOME>/Fresh/steamapps/common/Alpha',
  ...fields
})

const helper = (reply: unknown) => ({
  replies: { steaminstall_helper_request: [reply] }
})

const refused = (reason: string) => helper({ kind: 'refused', reason })

const settled = (installState: number | null) =>
  helper({
    kind: 'ok',
    tracked: true,
    finished: true,
    installState,
    folderIndex: 1
  })

const notSettled = {
  kind: 'not-settled',
  reason: 'verify-pending',
  installState: 4,
  folderIndex: 1,
  nudged: true
}

const LONG = `<HOME>/${'a'.repeat(130)}/${'b'.repeat(130)}`

const STEAM_CASES: MoveCase[] = [
  steam('bridge-install', 'a bridge game is not moved', {
    tree: [
      { file: `${BRIDGE_BOTTLE}/cxbottle.conf` },
      {
        file: `${BRIDGE_BOTTLE}/drive_c/Program Files (x86)/Steam/steamapps/${ACF}`
      }
    ]
  }),
  steam('not-listed', 'no native manifest names the game', {
    replies: { steampoll_acf_read_update: [null] }
  }),
  steam('acf-read-rejected', 'the manifest read never answered', {
    replies: {
      steampoll_acf_read_update: [
        new Reject('steampoll_acf_read_update:failed')
      ]
    }
  }),
  steam('not-macos', 'only a Mac moves a Steam game', { platform: 'linux' }),
  steam('game-running', 'the game is running', {
    replies: { steampoll_read_running_app_id: [Number(STEAM_APP_ID)] }
  }),
  steam('other-game-running', 'another game is running', {
    replies: { steampoll_read_running_app_id: [440] }
  }),
  steam('running-read-rejected', 'the running-app read never answered', {
    replies: {
      steampoll_read_running_app_id: [
        new Reject('steampoll_read_running_app_id:failed')
      ]
    }
  }),
  steam('library-list-rejected', "Steam's library list cannot be read", {
    replies: {
      steaminstall_library_targets: [
        new Reject('steaminstall_library_targets:failed')
      ]
    }
  }),
  steam(
    'library-list-unreadable',
    'a malformed library list reads as no libraries, so the folder is a new one',
    {
      replies: { steaminstall_library_targets: [[{ path: 1 }]] }
    }
  ),
  steam('already-there', 'the picked library holds the game now', {
    path: '<HOME>/Steam'
  }),
  steam('target-missing', 'the folder does not exist', {
    path: '<HOME>/Nowhere'
  }),
  steam('target-is-a-file', 'the path is a file', {
    path: '<HOME>/plain',
    tree: [{ file: '<HOME>/plain' }]
  }),
  steam('target-read-only', 'the folder is not writable', {
    path: '<HOME>/Locked',
    tree: [{ dir: '<HOME>/Locked' }, { readOnly: '<HOME>/Locked' }]
  }),
  steam('target-too-long', 'the path is over what Steam can hold', {
    path: LONG,
    tree: [{ dir: LONG }]
  }),
  steam('target-inside-current-install', 'a folder inside the game', {
    path: `${CURRENT}/inner`,
    tree: [{ dir: `${CURRENT}/inner` }]
  }),
  steam('target-is-current-install', "the game's own folder", {
    path: CURRENT
  }),
  steam(
    'target-linked-into-current-install',
    'a link that resolves inside the game',
    {
      path: '<HOME>/alias',
      tree: [
        { dir: `${CURRENT}/inner` },
        { link: '<HOME>/alias', to: `${CURRENT}/inner` }
      ]
    }
  ),
  steam('target-contains-current-install', 'a folder that holds the game', {
    path: '<HOME>'
  }),
  steam('target-inside-a-library', 'a folder inside a Steam library', {
    path: '<HOME>/LibB/games',
    tree: [{ dir: '<HOME>/LibB/games' }]
  }),
  steam('target-contains-a-library', 'a folder that holds a Steam library', {
    path: '<HOME>/Parent',
    tree: [{ dir: '<HOME>/Parent/LibC/steamapps' }],
    libraries: [...LIBRARIES, library('Parent/LibC')]
  }),
  steam('copy-folder-in-library', 'the library already holds the folder', {
    tree: [{ dir: IN_LIB_B }]
  }),
  steam('copy-manifest-in-library', 'the library already holds the manifest', {
    tree: [{ file: `<HOME>/LibB/steamapps/${ACF}` }]
  }),
  steam(
    'copy-in-new-folder',
    'a new folder already holds a copy',
    intoNewFolder({
      tree: [{ dir: '<HOME>/Fresh/steamapps/common/Alpha' }]
    })
  ),
  steam('moved-to-library-root', 'the library root is picked'),
  steam('moved-to-library-steamapps', 'its steamapps folder is picked', {
    path: '<HOME>/LibB/steamapps'
  }),
  steam('moved-to-library-common', 'its common folder is picked', {
    path: '<HOME>/LibB/steamapps/common'
  }),
  steam('moved-to-linked-library', 'a link that resolves to a library', {
    path: '<HOME>/lib-alias',
    tree: [{ link: '<HOME>/lib-alias', to: '<HOME>/LibB' }]
  }),
  steam(
    'moved-to-new-folder',
    'Steam adds the folder as a library and moves into it',
    intoNewFolder(
      helper({
        kind: 'ok',
        tracked: true,
        finished: true,
        installState: 4,
        folderIndex: 2,
        addedLibrary: true
      })
    )
  ),
  steam('moved-no-recorded-path', 'the library entry holds no install path', {
    installPath: null
  }),
  steam(
    'moved-no-install-state',
    'Steam reports no install state',
    settled(null)
  ),
  steam('files-missing', 'Steam reports missing files', settled(0x24)),
  steam('files-corrupt', 'Steam reports corrupt files', settled(0x84)),
  steam('new-path-not-read', 'the reconcile does not find the new path', {
    reconciledPath: null
  }),
  steam('reconcile-rejected', 'the reconcile never answered', {
    replies: {
      steamlib_reconcile: [new Reject('steamlib_reconcile:failed')]
    }
  }),
  steam('not-settled', 'the file check has not finished', helper(notSettled)),
  steam(
    'not-settled-added-library',
    'the file check has not finished in an added library',
    intoNewFolder(helper({ ...notSettled, addedLibrary: true }))
  ),
  steam(
    'unconfirmed-untracked',
    'Steam never tracked the move',
    helper({
      kind: 'ok',
      tracked: false,
      finished: false,
      installState: null,
      folderIndex: 1
    })
  ),
  steam(
    'unconfirmed-wait-cap',
    'the wait ended before the move did',
    helper({
      kind: 'ok',
      tracked: true,
      finished: false,
      installState: 4,
      folderIndex: 1,
      reason: 'wait-cap'
    })
  ),
  steam(
    'refused-already-in-folder',
    'Steam says it is already there',
    refused('already-in-folder')
  ),
  steam(
    'refused-not-installed',
    'Steam does not hold the game',
    refused('not-installed')
  ),
  steam(
    'refused-inside-library',
    'inside one of the live libraries',
    refused('inside-library')
  ),
  steam(
    'refused-contains-library',
    'holds one of the live libraries',
    refused('contains-library')
  ),
  steam(
    'refused-library-not-directory',
    'the helper finds no folder',
    refused('library-not-directory')
  ),
  steam(
    'refused-path-too-long',
    'the helper finds the path too long',
    refused('path-too-long')
  ),
  steam(
    'refused-add-library',
    'Steam will not add the library',
    intoNewFolder(refused('add-library-refused'))
  ),
  steam(
    'refused-add-library-unverified',
    'the added library is not confirmed',
    intoNewFolder(refused('add-library-unverified'))
  ),
  steam('refused-other', 'any other refusal', refused('disk-full')),
  steam(
    'steam-error',
    'Steam answered an error code',
    helper({ kind: 'error', stage: 'move', code: 5 })
  ),
  steam(
    'steam-error-added-library',
    'an error after the library was added',
    intoNewFolder(
      helper({ kind: 'error', stage: 'move', code: 5, addedLibrary: true })
    )
  ),
  steam('cancelled', 'the move is cancelled while Steam is asked', {
    replies: {
      steaminstall_helper_request: [
        new Cancel('steaminstall_helper_request:cancelled')
      ]
    }
  }),
  steam(
    'unavailable-library-not-registered',
    'Steam does not list the library',
    helper({ kind: 'unavailable', reason: 'library-not-registered' })
  ),
  steam(
    'unavailable-add-library-method',
    'this Steam cannot add a library',
    intoNewFolder(
      helper({
        kind: 'unavailable',
        reason: 'method-unverified:AddLibraryFolder'
      })
    )
  ),
  steam(
    'unavailable-no-steam',
    'Steam is not reachable',
    helper({ kind: 'unavailable', reason: 'steam-not-running' })
  ),
  steam('helper-rejected', 'the helper request never answered', {
    replies: {
      steaminstall_helper_request: [
        new Reject('steaminstall_helper_request:failed')
      ]
    }
  }),
  steam(
    'helper-unreadable',
    'the helper answered something unreadable',
    helper({ kind: 'ok' })
  ),
  steam('thrown', 'the move fails with an exception', { registryThrows: true })
]

const CASES: MoveCase[] = [
  ...storeCases('legendary'),
  ...storeCases('gog'),
  ...storeCases('nile'),
  ...OTHER_CASES,
  ...STEAM_CASES
]

describe('move oracle', () => {
  let stacks: MoveStacks
  const recorded = new Map<string, MoveGolden>()

  beforeAll(() => {
    stacks = { darwin: loadStack('darwin'), linux: loadStack('linux') }
  })

  it.each(CASES.map((one) => [caseId(one), one] as const))(
    '%s',
    async (id, one) => {
      const golden = await runMoveCase(one, stacks)
      recorded.set(id, golden)
      writeOrCompareMoveGolden(id, golden)
    }
  )

  const errorOf = (id: string): string | undefined => {
    const dialog = recorded
      .get(id)!
      .effects.find((effect) => effect['frontend'] === 'showDialog')
    return dialog?.['message'] as string | undefined
  }

  it('the fakes answer in shapes the TypeScript takes: a move reaches its own refusal or done', () => {
    expect(errorOf('steam--moved-to-library-root')).toBeUndefined()
    expect(errorOf('steam--moved-to-new-folder')).toBeUndefined()
    expect(errorOf('steam--target-read-only')).toContain("can't write to")
    expect(errorOf('steam--target-too-long')).toContain('too long for Steam')
    expect(errorOf('steam--bridge-install')).toContain('bridge games')
    expect(errorOf('steam--thrown')).toContain('the abort registry failed')
    expect(errorOf('gog--error')).toContain('rsync exited with code 23')
  })

  it('holds the family to its floor', () => {
    holdToFloor(CASES.map(caseId), CASE_FLOOR)
  })
})
