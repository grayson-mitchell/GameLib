/**
 * Phase 100 gap closure (CR-01, WR-03). These are behavioural render tests of
 * the Install-tab rows. There is no jsdom, so each row is called as a plain
 * function under a hand-rolled hook harness and its element tree is
 * inspected. Source greps could not see CR-01 (a Version row that vanished
 * when a game had no version). Plans 100-13 (Location row) and 100-14
 * (danger zone) add describe blocks here.
 */
import type { ReactElement, ReactNode } from 'react'
import 'frontend/testUtils/tauriWindow'

jest.mock('react', () => {
  const actualReact = jest.requireActual<typeof import('react')>('react')
  let slots: unknown[] = []
  let cursor = 0
  let contextValue: unknown = undefined
  // useEffect recorder: an effect is queued when its deps changed (the first
  // render counts as changed) and runs on __flushEffects, cleanup first.
  type EffectSlot = { deps?: unknown[]; cleanup?: unknown }
  let pendingEffects: Array<() => void> = []
  const { withStoreHooks } = jest.requireActual<
    typeof import('frontend/testUtils/storeHookReact')
  >('frontend/testUtils/storeHookReact')
  return withStoreHooks(actualReact, {
    useState: (initial: unknown) => {
      const idx = cursor++
      if (idx >= slots.length) slots[idx] = initial
      const setState = (value: unknown) => {
        slots[idx] =
          typeof value === 'function'
            ? (value as (prev: unknown) => unknown)(slots[idx])
            : value
      }
      return [slots[idx], setState]
    },
    useReducer: (
      reducer: (state: unknown, action: unknown) => unknown,
      initialArg: unknown,
      init?: (arg: unknown) => unknown
    ) => {
      const idx = cursor++
      if (idx >= slots.length) slots[idx] = init ? init(initialArg) : initialArg
      const dispatch = (action: unknown) => {
        slots[idx] = reducer(slots[idx], action)
      }
      return [slots[idx], dispatch]
    },
    // Memoised per deps, so a stable callback in an effect's deps stays stable.
    useCallback: (fn: unknown, deps?: unknown[]) => {
      const idx = cursor++
      const prev = slots[idx] as { fn: unknown; deps?: unknown[] } | undefined
      const same =
        prev !== undefined &&
        deps !== undefined &&
        prev.deps !== undefined &&
        deps.every((dep, i) => Object.is(dep, (prev.deps as unknown[])[i]))
      if (!same) slots[idx] = { fn, deps }
      return (slots[idx] as { fn: unknown }).fn
    },
    useContext: () => contextValue,
    useRef: (initial: unknown) => {
      const idx = cursor++
      if (idx >= slots.length) slots[idx] = { current: initial }
      return slots[idx]
    },
    useEffect: (fn: () => unknown, deps?: unknown[]) => {
      const idx = cursor++
      const first = idx >= slots.length
      if (first) slots[idx] = {} satisfies EffectSlot
      const slot = slots[idx] as EffectSlot
      const changed =
        first ||
        !deps ||
        !slot.deps ||
        deps.some((dep, i) => !Object.is(dep, (slot.deps as unknown[])[i]))
      slot.deps = deps
      if (changed) {
        pendingEffects.push(() => {
          if (typeof slot.cleanup === 'function') slot.cleanup()
          slot.cleanup = fn()
        })
      }
    },
    __flushEffects: () => {
      const queued = pendingEffects
      pendingEffects = []
      queued.forEach((run) => run())
    },
    __beginRender: () => {
      cursor = 0
    },
    // Runs every effect's cleanup, as leaving the page does.
    __unmount: () => {
      slots.forEach((slot) => {
        const cleanup = (slot as EffectSlot | undefined)?.cleanup
        if (typeof cleanup === 'function') cleanup()
      })
    },
    __resetMount: () => {
      slots = []
      pendingEffects = []
      cursor = 0
    },
    __setContext: (value: unknown) => {
      contextValue = value
    }
  } as unknown as Partial<typeof import('react')>)
})

jest.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, defaultValue?: string, options?: Record<string, string>) =>
      (defaultValue ?? key).replace(
        /\{\{(\w+)\}\}/g,
        (_match, name: string) => options?.[name] ?? ''
      )
  })
}))

// WhatsNewLink pulls GameChangeLog and sanitize-html, an ES module jest cannot
// parse. The row only places the link, so a string-typed stub is enough.
jest.mock('../WhatsNewLink', () => ({
  __esModule: true,
  default: 'WhatsNewLink'
}))

import * as React from 'react'
import type { GameInfo, Runner } from 'common/types'
import type { GameContextType } from 'frontend/types'
import { resetAllStores } from 'frontend/state/storeKit'
import useLibraryState from 'frontend/state/libraryState'
import useUiState from 'frontend/state/uiState'
import { useActionOutcomeNotice } from 'frontend/state/ActionOutcomeNotice'
import { useInstallLocationActions } from '../../../actions/useInstallLocationActions'
import type { InstallLocationActions } from '../../../actions/useInstallLocationActions'
import { installActionGates } from '../../../actions/installActionGates'
import { FactAction, FactRow } from '../FactRow'
import CloudSavesSync from '../../CloudSavesSync'
import VersionRow from '../VersionRow'
import LocationRow from '../LocationRow'
import InterruptedMoves, { InterruptedMoveRow } from '../InterruptedMoves'
import InstallTab from '..'
import DangerZone from '../DangerZone'
import SteamInstallsConfirm from '../SteamInstallsConfirm'
import { useSteamInstalls } from '../../../actions/useSteamInstalls'
import UninstallModal from 'frontend/components/UI/UninstallModal'
import { RowFailure, SwitchRow } from '../SwitchRow'
import OptInDlcRows from '../OptInDlcRows'
import IntegrationRows from '../IntegrationRows'
import RunsForMeToggle from '../../RunsForMeToggle'
import { optimisticChecked } from '../../../actions/rowAction'
import { MenuItem } from '@mui/material'
import type { SteamInstallCopy, SteamOptInDlcInfo } from 'common/types/steam'

const harness = React as unknown as {
  __flushEffects: () => void
  __beginRender: () => void
  __resetMount: () => void
  __unmount: () => void
  __setContext: (value: unknown) => void
}

type Props = Record<string, unknown> & { children?: ReactNode }

type RetryGate = { retryDisabled?: boolean; retryDisabledReason?: string }

function isElement(node: unknown): node is ReactElement<Props> {
  return typeof node === 'object' && node !== null && 'props' in node
}

function walk(node: ReactNode, out: ReactElement<Props>[] = []) {
  if (Array.isArray(node)) {
    node.forEach((n) => walk(n, out))
    return out
  }
  if (!isElement(node)) return out
  out.push(node)
  walk(node.props.children, out)
  return out
}

function textOf(node: ReactNode): string {
  if (typeof node === 'string' || typeof node === 'number') return String(node)
  if (Array.isArray(node)) return node.map(textOf).join('')
  if (isElement(node)) return textOf(node.props.children)
  return ''
}

const makeIs = (
  overrides: Partial<GameContextType['is']> = {}
): GameContextType['is'] => ({
  installing: false,
  importing: false,
  installingWinetricksPackages: false,
  installingRedist: false,
  preparingDrm: false,
  downloadingEngine: false,
  startingSteam: false,
  launching: false,
  linux: false,
  linuxNative: false,
  mac: false,
  macNative: false,
  moving: false,
  native: false,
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
  notPlayableOffline: false,
  ...overrides
})

type InstallOverrides = Partial<NonNullable<GameInfo['install']>>

function makeGame(
  runner: Runner,
  install: InstallOverrides = {},
  extra: Partial<GameInfo> = {}
): GameInfo {
  return {
    app_name: '1234',
    runner,
    title: 'Test Game',
    is_installed: true,
    install: {
      install_path: '/games/test',
      platform: 'Mac',
      ...install
    },
    ...extra
  } as unknown as GameInfo
}

function gatesFor(
  game: GameInfo,
  is: GameContextType['is'],
  steamInstallCount = 2
) {
  return installActionGates({
    is,
    runner: game.runner,
    isInstalled: Boolean(game.is_installed),
    isThirdPartyManaged: Boolean(game.thirdPartyManagedApp),
    hasWinePrefix: false,
    hasChangelog: false,
    cloudSavesAvailable: false,
    steamInstallCount
  })
}

const steamInstall = (
  source: SteamInstallCopy['source'],
  extra: Partial<SteamInstallCopy> = {}
): SteamInstallCopy => ({
  source,
  installPath: `/installs/${source}/steamapps/common/Test Game`,
  bottle: source === 'bridge' ? 'GameLibSteamBridge-1234' : null,
  folderShared: false,
  steamAsks: false,
  ...extra
})

const TWO_INSTALLS = [steamInstall('native'), steamInstall('bridge')]

interface RenderOptions {
  is?: Partial<GameContextType['is']>
  hasUpdate?: boolean
  availableVersion?: string
}

function renderVersion(game: GameInfo, opts: RenderOptions = {}) {
  const is = makeIs(opts.is)
  harness.__setContext({
    is,
    runner: game.runner,
    gameInstallInfo: opts.availableVersion
      ? { game: { version: opts.availableVersion } }
      : null
  })
  harness.__beginRender()
  return VersionRow({
    gameInfo: game,
    gates: gatesFor(game, is),
    handleUpdate: jest.fn(),
    hasUpdate: Boolean(opts.hasUpdate)
  }) as ReactElement<Props> | null
}

function factActions(tree: ReactElement<Props>) {
  return walk(tree.props.actions as ReactNode).filter(
    (el) => el.type === FactAction
  )
}

const actionLabels = (tree: ReactElement<Props>) =>
  factActions(tree).map((el) => el.props.label)

const findAction = (tree: ReactElement<Props>, label: string) =>
  factActions(tree).find((el) => el.props.label === label)

const mockApi = {
  repair: jest.fn(),
  logError: jest.fn(),
  logInfo: jest.fn(),
  requestAppSettings: jest.fn(),
  openDialog: jest.fn(),
  moveInstall: jest.fn(),
  getInterruptedMoves: jest.fn(),
  deleteMoveLeftover: jest.fn(),
  changeInstallPath: jest.fn(),
  openFolder: jest.fn(),
  steamRemoveAllCopies: jest.fn(),
  getSteamInstallCopies: jest.fn(),
  getSteamDeleteRoute: jest.fn(),
  uninstall: jest.fn(),
  getSteamOptInDlc: jest.fn(),
  updateGame: jest.fn(),
  getDefaultSavePath: jest.fn(),
  syncGOGSaves: jest.fn(),
  addShortcut: jest.fn(),
  removeShortcut: jest.fn(),
  shortcutsExists: jest.fn(),
  addToSteam: jest.fn(),
  removeFromSteam: jest.fn(),
  isAddedToSteam: jest.fn(),
  setRunsForMe: jest.fn()
}

beforeEach(() => {
  harness.__resetMount()
  Object.values(mockApi).forEach((fn) => fn.mockReset())
  mockApi.repair.mockResolvedValue({ outcome: 'clean' })
  useActionOutcomeNotice.setState({ notices: [], nextId: 1 })
  mockApi.requestAppSettings.mockResolvedValue({ defaultInstallPath: '/games' })
  mockApi.openDialog.mockResolvedValue('/new/place')
  mockApi.moveInstall.mockResolvedValue(undefined)
  mockApi.getInterruptedMoves.mockResolvedValue([])
  mockApi.deleteMoveLeftover.mockResolvedValue(true)
  mockApi.changeInstallPath.mockResolvedValue(undefined)
  mockApi.steamRemoveAllCopies.mockResolvedValue({ removed: 1, refused: 0 })
  mockApi.getSteamInstallCopies.mockResolvedValue({ copies: TWO_INSTALLS })
  mockApi.getSteamDeleteRoute.mockResolvedValue({
    delegated: false,
    gamelibDelete: true
  })
  mockApi.uninstall.mockResolvedValue(undefined)
  mockApi.updateGame.mockResolvedValue(undefined)
  useLibraryState.setState({ refresh: jest.fn().mockResolvedValue(undefined) })
  useUiState.setState({ showDialogModal: jest.fn() })
  ;(globalThis as unknown as { window: unknown }).window = { api: mockApi }
  jest.spyOn(console, 'error').mockImplementation(() => undefined)
})

afterEach(() => {
  resetAllStores()
  jest.restoreAllMocks()
})

describe('VersionRow', () => {
  it('renders Verify and an Unknown value for an installed Steam game with no version', () => {
    const tree = renderVersion(makeGame('steam'))

    expect(tree).not.toBeNull()
    const row = tree as ReactElement<Props>
    expect(actionLabels(row)).toContain('Verify')
    expect(textOf(row.props.children)).toContain('Unknown')
    expect(textOf(row.props.children)).not.toContain('up to date')
  })

  it('renders Verify and Update for an installed Legendary game with no version', () => {
    const row = renderVersion(makeGame('legendary')) as ReactElement<Props>

    expect(actionLabels(row)).toEqual(
      expect.arrayContaining(['Verify', 'Update'])
    )
  })

  it('reads "<version> · up to date" for a game with a version and no update', () => {
    const row = renderVersion(
      makeGame('legendary', { version: '1.2.3' })
    ) as ReactElement<Props>

    expect(textOf(row.props.children).trim()).toBe('1.2.3 · up to date')
  })

  it('reads Unknown plus the available version when there is no version but an update is pending', () => {
    const row = renderVersion(makeGame('legendary'), {
      hasUpdate: true,
      availableVersion: '1.3'
    }) as ReactElement<Props>

    const text = textOf(row.props.children)
    expect(text).toContain('Unknown')
    expect(text).toContain('· 1.3 available')
    expect(text).not.toContain('up to date')
  })

  it.each([
    ['not installed', makeGame('legendary', {}, { is_installed: false })],
    ['sideloaded', makeGame('sideload')],
    [
      'third-party managed',
      makeGame('legendary', {}, { thirdPartyManagedApp: 'Origin' })
    ],
    ['a browser game', makeGame('legendary', { platform: 'Browser' })]
  ])('renders no Version row for a game that is %s', (_name, game) => {
    expect(renderVersion(game)).toBeNull()
  })

  it('starts repair with the game app name and runner when Verify is clicked', async () => {
    const game = makeGame('steam')
    const row = renderVersion(game) as ReactElement<Props>
    const verify = findAction(row, 'Verify') as ReactElement<Props>

    await (verify.props.onClick as () => Promise<void>)()

    expect(mockApi.repair).toHaveBeenCalledTimes(1)
    expect(mockApi.repair).toHaveBeenCalledWith('1234', 'steam')
  })

  describe('how a Verify ended (quick 261227-hqh)', () => {
    const notices = () => useActionOutcomeNotice.getState().notices

    function press(game: GameInfo = makeGame('legendary')) {
      const row = renderVersion(game) as ReactElement<Props>
      harness.__flushEffects()
      const verify = findAction(row, 'Verify') as ReactElement<Props>
      const done = (verify.props.onClick as () => Promise<void>)()
      return { done, rerender: () => renderVersion(game) }
    }

    it.each([
      'clean',
      'repaired',
      'finished',
      'unconfirmed',
      'busy',
      'handedOffToSteam',
      'offline'
    ])('pushes one notice for %s and leaves the row idle', async (outcome) => {
      mockApi.repair.mockResolvedValue({ outcome })
      const { done, rerender } = press()
      await done

      expect(notices()).toEqual([
        { id: 1, kind: 'verify', title: 'Test Game', outcome }
      ])
      const row = rerender() as ReactElement<Props>
      expect(row.props.failure).toBeUndefined()
      expect(findAction(row, 'Verify')?.props.busy).toBe(false)
    })

    it('passes the count on and names the game by its overridden title', async () => {
      mockApi.repair.mockResolvedValue({ outcome: 'repaired', files: 2 })
      await press(
        makeGame('legendary', {}, { overrides: { title: 'My Title' } })
      ).done

      expect(notices()).toEqual([
        expect.objectContaining({ title: 'My Title', files: 2 })
      ])
    })

    it('pushes nothing for a Verify the user stopped', async () => {
      mockApi.repair.mockResolvedValue({ outcome: 'stopped' })
      const { done, rerender } = press()
      await done

      expect(notices()).toEqual([])
      expect((rerender() as ReactElement<Props>).props.failure).toBeUndefined()
    })

    it.each([
      ['a failed answer', () => Promise.resolve({ outcome: 'failed' })],
      ['a rejection', () => Promise.reject(new Error('repair blew up'))]
    ])(
      'shows %s inline with Retry while the row is on screen, and pushes nothing',
      async (_name, answer) => {
        mockApi.repair.mockImplementation(answer)
        const { done, rerender } = press()
        await done

        const row = rerender() as ReactElement<Props>
        expect(row.props.failure).toEqual(
          expect.objectContaining({
            message: 'Verify failed. Details are in the log.',
            retryLabel: 'Retry'
          })
        )
        expect(notices()).toEqual([])
      }
    )

    it.each([
      ['a failed answer', { outcome: 'failed' }, undefined],
      ['a rejection', undefined, new Error('repair blew up')]
    ])(
      'pushes one notice for %s once the row is gone',
      async (_name, result, error) => {
        let end: () => void = () => undefined
        mockApi.repair.mockImplementation(
          () =>
            new Promise((resolve, reject) => {
              end = () => (error ? reject(error) : resolve(result))
            })
        )
        const { done } = press()
        harness.__unmount()
        end()
        await done

        expect(notices()).toEqual([
          { id: 1, kind: 'verify', title: 'Test Game', outcome: 'failed' }
        ])
      }
    )

    it('pushes a notice for a failure once the page shows another game', async () => {
      let end: () => void = () => undefined
      mockApi.repair.mockImplementation(
        () =>
          new Promise((resolve) => {
            end = () => resolve({ outcome: 'failed' })
          })
      )
      const { done } = press()
      renderVersion(
        makeGame('legendary', {}, { app_name: '5678', title: 'Other' })
      )
      harness.__flushEffects()
      end()
      await done

      expect(notices()).toEqual([
        expect.objectContaining({ title: 'Test Game', outcome: 'failed' })
      ])
    })
  })

  describe('a failed Verify', () => {
    const failedRow = async (opts: RenderOptions = {}) => {
      mockApi.repair.mockRejectedValue(new Error('repair blew up'))
      const game = makeGame('steam')
      const first = renderVersion(game, opts) as ReactElement<Props>
      const verify = findAction(first, 'Verify') as ReactElement<Props>
      await (verify.props.onClick as () => Promise<void>)()
      return { game, rerender: (o: RenderOptions) => renderVersion(game, o) }
    }

    type Failure = {
      message: string
      retryDisabled?: boolean
      retryDisabledReason?: string
    }
    const failureOf = (tree: ReactElement<Props> | null) =>
      tree?.props.failure as Failure | undefined

    it('shows the fixed inline message with a live Retry and logs the error once', async () => {
      const { rerender } = await failedRow()

      const failure = failureOf(rerender({}))
      expect(failure?.message).toBe('Verify failed. Details are in the log.')
      expect(failure?.retryDisabled).toBe(false)
      expect(mockApi.logError).toHaveBeenCalledTimes(1)
    })

    it('makes Retry inert with the gate reason while a move runs', async () => {
      const { rerender } = await failedRow()

      const failure = failureOf(rerender({ is: { moving: true } }))
      expect(failure?.retryDisabled).toBe(true)
      expect(failure?.retryDisabledReason).toBe('Wait for the move to finish')
    })
  })
})

describe('Location row (CR-02)', () => {
  const MOVE_FAILED = 'Move failed. Details are in the log.'
  const TIMEOUT = 'sidecar invoke timed out: moveInstall'

  // One render pass as InstallTab composes it: context, the hook, the row.
  function renderLocation(
    game: GameInfo,
    isOverrides: RenderOptions['is'] = {}
  ) {
    const is = makeIs(isOverrides)
    harness.__setContext({ is, runner: game.runner })
    harness.__beginRender()
    const actions = useInstallLocationActions(game)
    const tree = LocationRow({
      gameInfo: game,
      gates: gatesFor(game, is),
      actions
    }) as ReactElement<Props> | null
    return { actions, tree }
  }

  const failureOf = (tree: ReactElement<Props> | null) =>
    tree?.props.failure as { message: string } | undefined

  const setStatus = (status: string) =>
    useLibraryState.setState({
      libraryStatus: [{ appName: '1234', status }]
    } as unknown as Parameters<typeof useLibraryState.setState>[0])

  it('hands a timeout over to the game status while the game still reads moving', async () => {
    const game = makeGame('legendary')
    setStatus('moving')
    mockApi.moveInstall.mockRejectedValue(TIMEOUT)
    await renderLocation(game).actions.retryMove()

    expect(renderLocation(game, { moving: true }).actions.moveFailed).toBe(
      false
    )
    expect(mockApi.logInfo).toHaveBeenCalledTimes(1)
    expect(mockApi.logError).not.toHaveBeenCalled()
  })

  it('reports the same timeout as a failure once the game no longer reads moving', async () => {
    const game = makeGame('legendary')
    mockApi.moveInstall.mockRejectedValue(TIMEOUT)
    await renderLocation(game).actions.retryMove()

    expect(renderLocation(game).actions.moveFailed).toBe(true)
  })

  it('reports a real rejection as a failure even while the game reads moving', async () => {
    const game = makeGame('legendary')
    setStatus('moving')
    mockApi.moveInstall.mockRejectedValue(new Error('rsync exited 23'))
    await renderLocation(game).actions.retryMove()

    expect(renderLocation(game).actions.moveFailed).toBe(true)
  })

  it('shows no Move failure while the game is moving, and the message once it is not', () => {
    const game = makeGame('legendary')
    const failedActions = {
      moveFailed: true,
      setFolderFailed: false
    } as unknown as InstallLocationActions
    const render = (moving: boolean) => {
      const is = makeIs({ moving })
      harness.__setContext({ is, runner: game.runner })
      harness.__beginRender()
      return LocationRow({
        gameInfo: game,
        gates: gatesFor(game, is),
        actions: failedActions
      }) as ReactElement<Props>
    }

    expect(failureOf(render(true))).toBeUndefined()
    expect(failureOf(render(false))?.message).toBe(MOVE_FAILED)
  })
  it('makes the Move failure Retry inert with the gate reason while the game plays', () => {
    const game = makeGame('legendary')
    const stub = { moveFailed: true } as unknown as InstallLocationActions
    const render = (playing: boolean) => {
      const is = makeIs({ playing })
      harness.__setContext({ is, runner: game.runner })
      harness.__beginRender()
      return LocationRow({
        gameInfo: game,
        gates: gatesFor(game, is),
        actions: stub
      }) as ReactElement<Props>
    }

    const inert = render(true).props.failure as RetryGate
    expect(inert.retryDisabled).toBe(true)
    expect(inert.retryDisabledReason).toBe('Quit the game first')
    expect((render(false).props.failure as RetryGate).retryDisabled).toBe(false)
  })

  it('carries the setFolder gate on the Set-folder failure Retry', () => {
    const game = makeGame('legendary')
    const stub = {
      moveFailed: false,
      setFolderFailed: true
    } as unknown as InstallLocationActions
    const is = makeIs({ playing: true })
    harness.__setContext({ is, runner: game.runner })
    harness.__beginRender()
    const tree = LocationRow({
      gameInfo: game,
      gates: gatesFor(game, is),
      actions: stub
    }) as ReactElement<Props>
    const gate = gatesFor(game, is).setFolder

    const failure = tree.props.failure as RetryGate
    expect(failure.retryDisabled).toBe(gate.disabled)
    expect(failure.retryDisabled).toBe(true)
  })

  it('shows a Set-folder failure right after a Move failure (WR-04)', async () => {
    const game = makeGame('legendary')
    mockApi.moveInstall.mockRejectedValue(new Error('boom'))
    await renderLocation(game).actions.retryMove()
    expect(renderLocation(game).actions.moveFailed).toBe(true)

    mockApi.changeInstallPath.mockRejectedValue(new Error('nope'))
    await renderLocation(game).actions.retrySetFolder()

    const { actions, tree } = renderLocation(game)
    expect(actions.moveFailed).toBe(false)
    expect(actions.setFolderFailed).toBe(true)
    expect(failureOf(tree)?.message).toBe(
      "Couldn't set the install folder. Details are in the log."
    )
  })

  it('clears a Set-folder failure when a Move starts (WR-04)', async () => {
    const game = makeGame('legendary')
    mockApi.changeInstallPath.mockRejectedValue(new Error('nope'))
    await renderLocation(game).actions.retrySetFolder()
    expect(renderLocation(game).actions.setFolderFailed).toBe(true)

    mockApi.moveInstall.mockRejectedValue(new Error('boom'))
    await renderLocation(game).actions.retryMove()

    const { actions } = renderLocation(game)
    expect(actions.setFolderFailed).toBe(false)
    expect(actions.moveFailed).toBe(true)
  })

  it('clears a Move failure when the install path changes (WR-04)', async () => {
    const game = makeGame('legendary')
    const mount = renderLocation(game)
    harness.__flushEffects() // the mount effect, before any failure exists
    mockApi.moveInstall.mockRejectedValue(new Error('boom'))
    await mount.actions.retryMove()
    expect(renderLocation(game).actions.moveFailed).toBe(true)
    harness.__flushEffects()
    expect(renderLocation(game).actions.moveFailed).toBe(true)

    const moved = makeGame('legendary', { install_path: '/elsewhere/test' })
    expect(renderLocation(moved).actions.moveFailed).toBe(true)
    harness.__flushEffects()

    expect(renderLocation(moved).actions.moveFailed).toBe(false)
  })
  it('keeps Open, without Move or Wrong folder, for an installed third-party-managed game (WR-02)', () => {
    const game = makeGame(
      'legendary',
      { install_path: '/games/ea' },
      { thirdPartyManagedApp: 'EA' }
    )
    const row = renderLocation(game).tree as ReactElement<Props>

    expect(row).not.toBeNull()
    expect(actionLabels(row)).toEqual(['Open'])
  })

  it('renders no Location row for an installed game with no folder at all', () => {
    const game = makeGame(
      'legendary',
      { install_path: '' },
      { folder_name: '' }
    )

    expect(renderLocation(game).tree).toBeNull()
  })

  describe('G-100-20: Move reads busy while its folder picker is open', () => {
    // Move…, then Yes in the confirmation, as the two buttons do.
    function pressMoveAndConfirm(game: GameInfo) {
      type Confirm = { buttons: Array<{ onClick: () => Promise<void> }> }
      const showDialogModal = jest.fn()
      useUiState.setState({ showDialogModal })
      const tree = renderLocation(game).tree as ReactElement<Props>
      const move = findAction(tree, 'Move…') as ReactElement<Props>
      ;(move.props.onClick as () => void)()
      const calls = showDialogModal.mock.calls as unknown as [Confirm][]
      const confirm = calls[0]![0]
      return { showDialogModal, done: confirm.buttons[0]!.onClick() }
    }

    const moveAction = (game: GameInfo) =>
      findAction(
        renderLocation(game).tree as ReactElement<Props>,
        'Move…'
      ) as ReactElement<Props>

    it('reads Moving… and ignores clicks while the picker is pending', async () => {
      const game = makeGame('legendary')
      mockApi.openDialog.mockReturnValue(new Promise(() => undefined))
      const { showDialogModal } = pressMoveAndConfirm(game)
      await new Promise((resolve) => setImmediate(resolve))
      expect(mockApi.openDialog).toHaveBeenCalledTimes(1)

      const move = moveAction(game)
      expect(move.props.busy).toBe(true)
      const button = FactAction(
        move.props as unknown as Parameters<typeof FactAction>[0]
      ) as ReactElement<Props>
      expect(textOf(button)).toBe('Moving…')
      ;(button.props.onClick as (event: unknown) => void)({})
      expect(showDialogModal).toHaveBeenCalledTimes(1)
    })

    it('is idle again, with no failure, once the picker is cancelled', async () => {
      const game = makeGame('legendary')
      mockApi.openDialog.mockResolvedValue(null)
      await pressMoveAndConfirm(game).done

      const { tree } = renderLocation(game)
      expect(moveAction(game).props.busy).toBe(false)
      expect(failureOf(tree)).toBeUndefined()
      expect(mockApi.moveInstall).not.toHaveBeenCalled()
    })
  })
})

const LEFTOVER = {
  id: '0123456789ab',
  folder: '/mnt/other/test',
  resumeInto: '/mnt/other' as string | null
}

// One render pass of the line: the list, then each of its rows.
function renderInterrupted(
  game: GameInfo,
  isOverrides: RenderOptions['is'] = {}
) {
  const is = makeIs(isOverrides)
  harness.__setContext({ is, runner: game.runner })
  harness.__beginRender()
  const list = InterruptedMoves({
    gameInfo: game,
    gates: gatesFor(game, is)
  }) as ReactElement<Props> | null
  return walk(list)
    .filter((el) => el.type === InterruptedMoveRow)
    .map(
      (el) =>
        InterruptedMoveRow(
          el.props as unknown as Parameters<typeof InterruptedMoveRow>[0]
        ) as ReactElement<Props> | null
    )
    .filter((row): row is ReactElement<Props> => row !== null)
}

const settle = () => new Promise((resolve) => setImmediate(resolve))

// Renders, lets the effects read, and renders what came back.
async function readLine(game: GameInfo, is: RenderOptions['is'] = {}) {
  renderInterrupted(game, is)
  harness.__flushEffects()
  await settle()
  return renderInterrupted(game, is)
}

const press = async (row: ReactElement<Props>, label: string) => {
  const action = findAction(row, label) as ReactElement<Props>
  const button = FactAction(
    action.props as unknown as Parameters<typeof FactAction>[0]
  ) as ReactElement<Props>
  ;(button.props.onClick as (event: unknown) => void)({})
  await settle()
}

describe('Interrupted move line (quick 261230-l01)', () => {
  const game = () => makeGame('legendary')

  beforeEach(() => {
    mockApi.getInterruptedMoves.mockResolvedValue([LEFTOVER])
  })

  it('stands directly under the Location row', () => {
    const installed = game()
    harness.__setContext({
      is: makeIs(),
      runner: installed.runner,
      gameSettings: null,
      gameExtraInfo: null
    })
    harness.__beginRender()
    const tab = InstallTab({
      gameInfo: installed,
      platform: 'Mac',
      handleUpdate: jest.fn(),
      hasUpdate: false
    }) as ReactElement<Props>
    const types = walk(tab).map((el) => el.type as unknown)

    expect(types.indexOf(InterruptedMoves)).toBe(types.indexOf(LocationRow) + 1)
  })

  it('names the folder and offers Finish move', async () => {
    const rows = await readLine(game())

    expect(mockApi.getInterruptedMoves).toHaveBeenCalledWith(
      '1234',
      'legendary'
    )
    expect(rows).toHaveLength(1)
    expect(textOf(rows[0]!.props.children)).toBe(
      'A move to /mnt/other/test was interrupted'
    )
    expect(rows[0]!.props.valueTitle).toBe(LEFTOVER.folder)
    expect(actionLabels(rows[0]!)).toContain('Finish move')
    expect(rows[0]!.props.failure).toBeUndefined()
  })

  it('shows one line per leftover folder', async () => {
    mockApi.getInterruptedMoves.mockResolvedValue([
      LEFTOVER,
      { id: 'ba9876543210', folder: '/mnt/third/test', resumeInto: null }
    ])

    expect(await readLine(game())).toHaveLength(2)
  })

  it('finishes into the folder the backend named, with no picker and no question', async () => {
    const [row] = await readLine(game())

    await press(row!, 'Finish move')

    expect(mockApi.moveInstall).toHaveBeenCalledWith({
      appName: '1234',
      path: '/mnt/other',
      runner: 'legendary'
    })
    expect(mockApi.openDialog).not.toHaveBeenCalled()
    expect(useUiState.getState().showDialogModal).not.toHaveBeenCalled()
  })

  it('shows no line while the game is moving', async () => {
    await readLine(game())

    expect(renderInterrupted(game(), { moving: true })).toEqual([])
    expect(renderInterrupted(game())).toHaveLength(1)
  })

  it('reads the list again when the move state or the install path changes and after Finish', async () => {
    await readLine(game())
    const reads = () => mockApi.getInterruptedMoves.mock.calls.length
    expect(reads()).toBe(1)

    await readLine(game(), { moving: true })
    expect(reads()).toBe(2)
    await readLine(game())
    expect(reads()).toBe(3)

    const moved = makeGame('legendary', { install_path: '/elsewhere/test' })
    const [row] = await readLine(moved)
    expect(reads()).toBe(4)

    await press(row!, 'Finish move')
    await readLine(moved)
    expect(reads()).toBe(5)
  })

  it('drops the line once the backend no longer lists the leftover', async () => {
    await readLine(game())
    mockApi.getInterruptedMoves.mockResolvedValue([])

    const [row] = renderInterrupted(game())
    await press(row!, 'Finish move')

    expect(await readLine(game())).toEqual([])
  })

  it('carries the Move gate on Finish', async () => {
    const [row] = await readLine(game(), { playing: true })
    const finish = findAction(row!, 'Finish move') as ReactElement<Props>

    expect(finish.props.disabled).toBe(true)
    expect(finish.props.disabledReason).toBe('Quit the game first')
    await press(row!, 'Finish move')
    expect(mockApi.moveInstall).not.toHaveBeenCalled()
  })

  it('offers no Finish when the move cannot go on', async () => {
    mockApi.getInterruptedMoves.mockResolvedValue([
      { ...LEFTOVER, resumeInto: null }
    ])

    const [row] = await readLine(game())

    expect(actionLabels(row!)).not.toContain('Finish move')
  })

  it('marks a rejected Finish failed, with a Retry that asks again', async () => {
    mockApi.moveInstall.mockRejectedValue(new Error('moveInstall:busy'))
    const [row] = await readLine(game())
    await press(row!, 'Finish move')

    const [failed] = renderInterrupted(game())
    const failure = failed!.props.failure as {
      message: string
      retryLabel: string
      onRetry: () => void
    }
    expect(failure.message).toBe(
      "Couldn't finish the move. Details are in the log."
    )
    expect(failure.retryLabel).toBe('Retry')
    failure.onRetry()
    await settle()
    expect(mockApi.moveInstall).toHaveBeenCalledTimes(2)
  })

  it('shows no line for a list that could not be read, and logs it once', async () => {
    mockApi.getInterruptedMoves.mockRejectedValue('getInterruptedMoves: panic')

    expect(await readLine(game())).toEqual([])
    expect(await readLine(game())).toEqual([])
    expect(mockApi.logError).toHaveBeenCalledTimes(1)
  })

  it('drops an answer that arrives after the game changed', async () => {
    let answer: (moves: unknown) => void = () => undefined
    mockApi.getInterruptedMoves.mockReturnValueOnce(
      new Promise((resolve) => {
        answer = resolve
      })
    )
    renderInterrupted(game())
    harness.__flushEffects()

    mockApi.getInterruptedMoves.mockResolvedValue([])
    const other = makeGame('gog', {}, { app_name: '999' })
    await readLine(other)
    answer([LEFTOVER])
    await settle()

    expect(renderInterrupted(other)).toEqual([])
  })

  it('does not show one game the line of the game before it', async () => {
    await readLine(game())

    expect(renderInterrupted(makeGame('gog', {}, { app_name: '999' }))).toEqual(
      []
    )
  })

  it('drops an answer that arrives after the page was left', async () => {
    let answer: (moves: unknown) => void = () => undefined
    mockApi.getInterruptedMoves.mockReturnValue(
      new Promise((resolve) => {
        answer = resolve
      })
    )
    renderInterrupted(game())
    harness.__flushEffects()

    harness.__unmount()
    answer([LEFTOVER])
    await settle()

    expect(renderInterrupted(game())).toEqual([])
  })
})

describe('Interrupted move list that is not one (quick 261230-l01)', () => {
  it('shows no line when the read answers nothing', async () => {
    mockApi.getInterruptedMoves.mockResolvedValue(null)

    expect(await readLine(makeGame('legendary'))).toEqual([])
  })
})

describe('Delete leftover (quick 261230-l01)', () => {
  const DELETE = 'Delete leftover'
  const FAILED = "Couldn't delete the leftover folder. Details are in the log."
  const game = () => makeGame('legendary')

  type Confirm = {
    title: string
    message: string
    buttons: Array<{ text: string; onClick?: () => void }>
  }

  let showDialogModal: jest.Mock

  beforeEach(() => {
    mockApi.getInterruptedMoves.mockResolvedValue([LEFTOVER])
    showDialogModal = jest.fn()
    useUiState.setState({ showDialogModal })
  })

  const dialog = () => showDialogModal.mock.calls.at(-1)![0] as Confirm

  // Delete leftover, then Yes, as the two buttons do.
  async function confirmDelete(row: ReactElement<Props>) {
    await press(row, DELETE)
    dialog().buttons[0]!.onClick!()
    await settle()
  }

  it('asks first, naming the folder, and calls nothing before Yes', async () => {
    const [row] = await readLine(game())

    await press(row!, DELETE)

    expect(dialog().title).toBe('Delete the leftover folder?')
    expect(dialog().message).toBe(
      "This deletes /mnt/other/test. Any of the game's files that are only there are put back into its install folder first."
    )
    expect(dialog().buttons.map((button) => button.text)).toEqual([
      'gamepage:box.yes',
      'gamepage:box.no'
    ])
    expect(dialog().buttons[1]!.onClick).toBeUndefined()
    expect(mockApi.deleteMoveLeftover).not.toHaveBeenCalled()
  })

  it('sends the id and never a path', async () => {
    const [row] = await readLine(game())

    await confirmDelete(row!)

    expect(mockApi.deleteMoveLeftover.mock.calls).toEqual([
      ['1234', 'legendary', LEFTOVER.id]
    ])
  })

  it('offers it when the move cannot be finished, behind the Move gate', async () => {
    mockApi.getInterruptedMoves.mockResolvedValue([
      { ...LEFTOVER, resumeInto: null }
    ])
    const [row] = await readLine(game())
    expect(actionLabels(row!)).toEqual([DELETE])

    const [playing] = renderInterrupted(game(), { playing: true })
    const action = findAction(playing!, DELETE) as ReactElement<Props>
    expect(action.props.disabled).toBe(true)
    expect(action.props.disabledReason).toBe('Quit the game first')
  })

  it('reads Deleting… and stays while the game reads moving, then reads the list again', async () => {
    let answer: (deleted: boolean) => void = () => undefined
    mockApi.deleteMoveLeftover.mockReturnValue(
      new Promise((resolve) => {
        answer = resolve
      })
    )
    const [row] = await readLine(game())
    await confirmDelete(row!)

    const [busy] = await readLine(game(), { moving: true })
    const action = findAction(busy!, DELETE) as ReactElement<Props>
    const button = FactAction(
      action.props as unknown as Parameters<typeof FactAction>[0]
    ) as ReactElement<Props>
    expect(textOf(button)).toBe('Deleting…')

    mockApi.getInterruptedMoves.mockResolvedValue([])
    const reads = mockApi.getInterruptedMoves.mock.calls.length
    answer(true)
    await settle()

    expect(await readLine(game())).toEqual([])
    expect(mockApi.getInterruptedMoves.mock.calls.length).toBeGreaterThan(reads)
  })

  it.each([
    ['an answer of false', () => Promise.resolve(false)],
    ['a rejection', () => Promise.reject(new Error('moveInstall:busy'))]
  ])('marks the line failed on %s, and Retry asks again', async (_, answer) => {
    mockApi.deleteMoveLeftover.mockImplementation(answer)
    const [row] = await readLine(game())
    await confirmDelete(row!)

    const [failed] = renderInterrupted(game())
    const failure = failed!.props.failure as {
      message: string
      onRetry: () => void
    }
    expect(failure.message).toBe(FAILED)

    failure.onRetry()
    expect(mockApi.deleteMoveLeftover).toHaveBeenCalledTimes(1)
    dialog().buttons[0]!.onClick!()
    await settle()
    expect(mockApi.deleteMoveLeftover).toHaveBeenCalledTimes(2)
  })

  it('drops the failure of one action when the other starts', async () => {
    const messageNow = () =>
      (renderInterrupted(game())[0]!.props.failure as { message: string })
        .message
    mockApi.moveInstall.mockRejectedValue(new Error('boom'))
    mockApi.deleteMoveLeftover.mockResolvedValue(false)
    const [row] = await readLine(game())

    await press(row!, 'Finish move')
    await confirmDelete(renderInterrupted(game())[0]!)
    expect(messageNow()).toBe(FAILED)

    await press(renderInterrupted(game())[0]!, 'Finish move')
    expect(messageNow()).toBe(
      "Couldn't finish the move. Details are in the log."
    )
  })
})

describe('Danger zone (WR-05)', () => {
  const REMOVE_ALL = 'Remove all Steam installs…'
  const REMOVE_FAILED =
    "Couldn't remove every Steam install. Details are in the log."

  // The page: the real installs hook beside the danger zone, as the tab wires
  // them. `count` is what the gate is told; `'read'` takes the hook's own.
  function DangerPage(
    game: GameInfo,
    is: GameContextType['is'],
    count: number | 'read'
  ) {
    const steamInstalls = useSteamInstalls(game, { enabled: true, busy: false })
    return DangerZone({
      gameInfo: game,
      gates: gatesFor(
        game,
        is,
        count === 'read' ? steamInstalls.installs.length : count
      ),
      steamInstalls
    }) as ReactElement<Props>
  }

  function renderDanger(
    game: GameInfo,
    isOverrides: RenderOptions['is'] = {},
    count: number | 'read' = 2
  ) {
    const is = makeIs(isOverrides)
    harness.__setContext({ is, runner: game.runner })
    harness.__beginRender()
    return DangerPage(game, is, count)
  }

  const settle = () => new Promise((resolve) => setImmediate(resolve))

  const buttonByText = (tree: ReactElement<Props>, text: string) =>
    walk(tree)
      .filter((el) => el.type === 'button')
      .find((el) => textOf(el.props.children) === text)

  const failuresOf = (tree: ReactElement<Props>) =>
    walk(tree).filter((el) => el.type === RowFailure)

  const firstFailure = (tree: ReactElement<Props>) => {
    const failure = failuresOf(tree)[0]
    if (!failure) throw new Error('expected a RowFailure in the danger zone')
    return failure
  }

  const showDialog = () =>
    useUiState.getState().showDialogModal as unknown as jest.Mock

  interface Box {
    title: string
    message: ReactElement<{ installs: SteamInstallCopy[] }>
    buttons: Array<{ text: string; onClick?: () => Promise<void> }>
  }
  const lastBox = () => showDialog().mock.calls.at(-1)?.[0] as Box

  const clickRemoveAll = (game: GameInfo) => {
    const button = buttonByText(renderDanger(game), REMOVE_ALL)
    ;(button?.props.onClick as () => void)()
  }

  // Clicks the button, then returns the dialog's Yes handler (not yet run).
  async function openRemoveAllConfirm(game: GameInfo) {
    clickRemoveAll(game)
    await settle()
    return lastBox().buttons[0]?.onClick as () => Promise<void>
  }

  const boxText = (installs: SteamInstallCopy[]) =>
    textOf(SteamInstallsConfirm({ installs }) as ReactElement<Props>)

  it('asks the list again on the click, then opens the box with that answer', async () => {
    const game = makeGame('steam')
    const three = [...TWO_INSTALLS, steamInstall('bottle')]
    mockApi.getSteamInstallCopies.mockResolvedValue({ copies: three })

    clickRemoveAll(game)
    expect(mockApi.getSteamInstallCopies).toHaveBeenCalledWith('1234')
    expect(showDialog()).not.toHaveBeenCalled()
    await settle()

    expect(showDialog()).toHaveBeenCalledTimes(1)
    expect(lastBox().title).toBe('Remove all Steam installs?')
    expect(lastBox().message.type).toBe(SteamInstallsConfirm)
    expect(lastBox().message.props.installs).toEqual(three)
  })

  it('opens one box for a double click', async () => {
    const game = makeGame('steam')
    const button = buttonByText(renderDanger(game), REMOVE_ALL)
    ;(button?.props.onClick as () => void)()
    ;(button?.props.onClick as () => void)()
    await settle()

    expect(showDialog()).toHaveBeenCalledTimes(1)
    expect(mockApi.getSteamInstallCopies).toHaveBeenCalledTimes(1)
  })

  it('opens no box when fewer than two installs are left, and the button goes', async () => {
    const game = makeGame('steam')
    renderDanger(game, {}, 'read')
    harness.__flushEffects()
    await settle()
    const button = buttonByText(renderDanger(game, {}, 'read'), REMOVE_ALL)
    mockApi.getSteamInstallCopies.mockResolvedValue({
      copies: [steamInstall('native')]
    })
    ;(button?.props.onClick as () => void)()
    await settle()

    expect(showDialog()).not.toHaveBeenCalled()
    expect(
      buttonByText(renderDanger(game, {}, 'read'), REMOVE_ALL)
    ).toBeUndefined()
  })

  it('asks the list again after a removal, after the library', async () => {
    const game = makeGame('steam')
    const order: string[] = []
    useLibraryState.setState({
      refresh: jest.fn(() => {
        order.push('library')
        return Promise.resolve()
      })
    })
    const yes = await openRemoveAllConfirm(game)
    mockApi.getSteamInstallCopies.mockImplementation(() => {
      order.push('list')
      return Promise.resolve({ copies: [] })
    })
    await yes()

    expect(order).toEqual(['library', 'list'])
  })

  it('shows an inline failure and logs once when the sweep refuses a root', async () => {
    const game = makeGame('steam')
    mockApi.steamRemoveAllCopies.mockResolvedValue({ removed: 1, refused: 1 })

    expect(showDialog()).not.toHaveBeenCalled()
    const yes = await openRemoveAllConfirm(game)
    expect(showDialog()).toHaveBeenCalledTimes(1)
    await yes()

    const failures = failuresOf(renderDanger(game))
    expect(failures).toHaveLength(1)
    expect(failures[0]?.props.message).toBe(REMOVE_FAILED)
    expect(mockApi.logError).toHaveBeenCalledTimes(1)
    expect(useLibraryState.getState().refresh).toHaveBeenCalledTimes(1)
  })

  it('shows the same failure for a sweep that answers with an error', async () => {
    const game = makeGame('steam')
    mockApi.steamRemoveAllCopies.mockResolvedValue({
      removed: 0,
      refused: 0,
      error: 'disk gone'
    })
    await (
      await openRemoveAllConfirm(game)
    )()

    expect(failuresOf(renderDanger(game))[0]?.props.message).toBe(REMOVE_FAILED)
  })

  it('shows the failure for a rejected sweep, and the awaited Yes-click does not reject', async () => {
    const game = makeGame('steam')
    mockApi.steamRemoveAllCopies.mockRejectedValue(new Error('ipc closed'))

    const yes = await openRemoveAllConfirm(game)
    await expect(yes()).resolves.toBeUndefined()

    expect(failuresOf(renderDanger(game))[0]?.props.message).toBe(REMOVE_FAILED)
    expect(mockApi.logError).toHaveBeenCalledTimes(1)
  })

  it('sends exactly the list the box showed, also when a newer one has arrived', async () => {
    const game = makeGame('steam')
    const yes = await openRemoveAllConfirm(game)
    mockApi.getSteamInstallCopies.mockResolvedValue({
      copies: [...TWO_INSTALLS, steamInstall('bottle')]
    })
    const button = buttonByText(renderDanger(game), REMOVE_ALL)
    expect(button).toBeDefined()
    await yes()

    expect(mockApi.steamRemoveAllCopies).toHaveBeenCalledTimes(1)
    expect(mockApi.steamRemoveAllCopies).toHaveBeenCalledWith(
      '1234',
      TWO_INSTALLS
    )
  })

  it.each([
    ['busy', { removed: 0, refused: 0, error: 'busy' }],
    ['game running', { removed: 0, refused: 0, error: 'game running' }],
    [
      'running check failed',
      { removed: 0, refused: 0, error: 'running check failed' }
    ],
    ['handed to Steam', { removed: 1, refused: 0, handedToSteam: true }],
    ['only a bottle left', { removed: 1, refused: 1, bottleLeft: true }]
  ])('shows no failure line for an answer of %s', async (_name, answer) => {
    const game = makeGame('steam')
    mockApi.steamRemoveAllCopies.mockResolvedValue(answer)
    await (
      await openRemoveAllConfirm(game)
    )()

    expect(failuresOf(renderDanger(game))).toHaveLength(0)
    expect(mockApi.logError).not.toHaveBeenCalled()
  })

  it.each([['sweep failed'], ['invalid appId']])(
    'shows the failure line for %s',
    async (error) => {
      const game = makeGame('steam')
      mockApi.steamRemoveAllCopies.mockResolvedValue({
        removed: 0,
        refused: 0,
        error
      })
      await (
        await openRemoveAllConfirm(game)
      )()

      expect(failuresOf(renderDanger(game))[0]?.props.message).toBe(
        REMOVE_FAILED
      )
    }
  )

  it('shows the failure line when more than the left bottle was refused', async () => {
    const game = makeGame('steam')
    mockApi.steamRemoveAllCopies.mockResolvedValue({
      removed: 0,
      refused: 2,
      bottleLeft: true
    })
    await (
      await openRemoveAllConfirm(game)
    )()

    expect(failuresOf(renderDanger(game))[0]?.props.message).toBe(REMOVE_FAILED)
  })

  it('shows no failure for a clean sweep', async () => {
    const game = makeGame('steam')
    mockApi.steamRemoveAllCopies.mockResolvedValue({ removed: 2, refused: 0 })
    await (
      await openRemoveAllConfirm(game)
    )()

    expect(failuresOf(renderDanger(game))).toHaveLength(0)
  })

  it('Retry re-opens the confirmation and never starts a second sweep (D-13)', async () => {
    const game = makeGame('steam')
    mockApi.steamRemoveAllCopies.mockResolvedValue({ removed: 0, refused: 1 })
    await (
      await openRemoveAllConfirm(game)
    )()

    const failure = firstFailure(renderDanger(game))
    ;(failure.props.onRetry as () => void)()
    await settle()

    expect(showDialog()).toHaveBeenCalledTimes(2)
    expect(mockApi.steamRemoveAllCopies).toHaveBeenCalledTimes(1)
  })

  it('Retry opens the box for one remaining install, though the button is gone', async () => {
    const game = makeGame('steam')
    mockApi.steamRemoveAllCopies.mockResolvedValue({ removed: 1, refused: 1 })
    const yes = await openRemoveAllConfirm(game)
    const left = [steamInstall('bridge')]
    mockApi.getSteamInstallCopies.mockResolvedValue({ copies: left })
    await yes()

    const tree = renderDanger(game, {}, 'read')
    expect(buttonByText(tree, REMOVE_ALL)).toBeUndefined()
    const failure = firstFailure(tree)
    expect(failure.props.retryDisabled).toBe(false)
    ;(failure.props.onRetry as () => void)()
    await settle()

    expect(showDialog()).toHaveBeenCalledTimes(2)
    expect(lastBox().message.props.installs).toEqual(left)
  })

  it('Retry clears the failure when no install is left', async () => {
    const game = makeGame('steam')
    mockApi.steamRemoveAllCopies.mockResolvedValue({ removed: 1, refused: 1 })
    await (
      await openRemoveAllConfirm(game)
    )()
    mockApi.getSteamInstallCopies.mockResolvedValue({ copies: [] })
    ;(firstFailure(renderDanger(game)).props.onRetry as () => void)()
    await settle()

    expect(showDialog()).toHaveBeenCalledTimes(1)
    expect(failuresOf(renderDanger(game))).toHaveLength(0)
  })

  it('makes the failure Retry inert with the gate reason while the game plays', async () => {
    const game = makeGame('steam')
    mockApi.steamRemoveAllCopies.mockResolvedValue({ removed: 0, refused: 1 })
    await (
      await openRemoveAllConfirm(game)
    )()

    const failure = firstFailure(renderDanger(game, { playing: true }))
    expect(failure.props.retryDisabled).toBe(true)
    expect(failure.props.retryDisabledReason).toBe('Quit the game first')
    expect(firstFailure(renderDanger(game)).props.retryDisabled).toBe(false)
  })

  it('reads "Removing Steam installs…" and aria-busy while the sweep runs', async () => {
    const game = makeGame('steam')
    mockApi.steamRemoveAllCopies.mockReturnValue(new Promise(() => undefined))
    const yes = await openRemoveAllConfirm(game)
    void yes()

    const tree = renderDanger(game)
    expect(buttonByText(tree, REMOVE_ALL)).toBeUndefined()
    const busy = buttonByText(tree, 'Removing Steam installs…')
    expect(busy?.props['aria-busy']).toBe(true)
  })

  describe('the box (quick 261230-l5r)', () => {
    const BOTTLE_GOES = 'The whole bottle'
    const SHARED = 'Another game uses this folder'
    const ASKS = 'Steam asks you to confirm this one.'

    it('names every folder, the bottle that goes, mods and what stays', () => {
      const installs = [...TWO_INSTALLS, steamInstall('bottle')]
      const text = boxText(installs)

      for (const { installPath } of installs) {
        expect(text).toContain(installPath)
      }
      expect(text).toContain('Mac Steam')
      expect(text).toContain('Steam bridge')
      expect(text).toContain('Windows Steam (CrossOver)')
      expect(text).toContain(
        'The whole bottle GameLibSteamBridge-1234 is deleted too'
      )
      expect(text).toContain('with any mods and anything else inside them')
      expect(text).toContain(
        'Copies of the game that you keep anywhere else stay.'
      )
      expect(text).not.toContain(SHARED)
      expect(text).not.toContain(ASKS)
    })

    it('claims no bottle for a GameLibSteam install or a shared bridge folder', () => {
      const text = boxText([
        steamInstall('bottle'),
        steamInstall('bridge', { bottle: null, folderShared: true })
      ])

      expect(text).not.toContain(BOTTLE_GOES)
      expect(text).toContain(SHARED)
    })

    // Steam may do the native removal, and it does not keep a shared folder back.
    it('does not promise that a shared native folder stays', () => {
      const text = boxText([
        steamInstall('native', { folderShared: true }),
        steamInstall('bridge')
      ])

      expect(text).toContain(
        "Another game uses this folder. Steam may delete this game's files, or leave the folder in place."
      )
      expect(text).not.toContain('so the folder stays')
    })

    it('says that Steam asks only for that install', () => {
      expect(
        boxText([
          steamInstall('native', { steamAsks: true }),
          steamInstall('bridge')
        ]).split(ASKS)
      ).toHaveLength(2)
    })
  })

  describe('useSteamInstalls (quick 261230-l5r)', () => {
    const IDLE = { enabled: true, busy: false }

    function InstallsProbe(game: GameInfo, options = IDLE) {
      return useSteamInstalls(game, options)
    }

    // One render; its effects and their answers run; the next render.
    async function step(game: GameInfo, options = IDLE) {
      harness.__beginRender()
      InstallsProbe(game, options)
      harness.__flushEffects()
      await settle()
      harness.__beginRender()
      return InstallsProbe(game, options)
    }

    it('asks at mount, never during render', async () => {
      harness.__beginRender()
      expect(InstallsProbe(makeGame('steam')).installs).toEqual([])
      expect(mockApi.getSteamInstallCopies).not.toHaveBeenCalled()

      harness.__resetMount()
      expect((await step(makeGame('steam'))).installs).toEqual(TWO_INSTALLS)
      expect(mockApi.getSteamInstallCopies).toHaveBeenCalledTimes(1)
      expect(mockApi.getSteamInstallCopies).toHaveBeenCalledWith('1234')
    })

    it('asks again when the install path changes and when a long action ends', async () => {
      const game = makeGame('steam')
      await step(game)
      await step(game)
      expect(mockApi.getSteamInstallCopies).toHaveBeenCalledTimes(1)

      await step(makeGame('steam', { install_path: '/games/moved' }))
      expect(mockApi.getSteamInstallCopies).toHaveBeenCalledTimes(2)

      await step(game, { enabled: true, busy: true })
      expect(mockApi.getSteamInstallCopies).toHaveBeenCalledTimes(2)
      await step(game)
      expect(mockApi.getSteamInstallCopies).toHaveBeenCalledTimes(3)
    })

    it('never asks when not enabled', async () => {
      const result = await step(makeGame('steam'), {
        enabled: false,
        busy: false
      })

      expect(result.installs).toEqual([])
      expect(mockApi.getSteamInstallCopies).not.toHaveBeenCalled()
    })

    it.each([
      ['rejected', () => Promise.reject(new Error('ipc closed'))],
      ['malformed', () => Promise.resolve({ copies: [{}] })]
    ])('gives no installs for a %s answer', async (_name, answer) => {
      mockApi.getSteamInstallCopies.mockImplementation(answer)

      expect((await step(makeGame('steam'))).installs).toEqual([])
    })

    it('drops an answer that arrives after a newer question', async () => {
      let late: (reply: unknown) => void = () => undefined
      mockApi.getSteamInstallCopies.mockReturnValueOnce(
        new Promise((resolve) => (late = resolve))
      )
      const game = makeGame('steam')
      await step(game)
      harness.__beginRender()
      await InstallsProbe(game).refresh()
      late({ copies: [steamInstall('bottle')] })
      await settle()

      harness.__beginRender()
      expect(InstallsProbe(game).installs).toEqual(TWO_INSTALLS)
    })

    it('never shows the list of another game', async () => {
      await step(makeGame('steam'))
      let late: (reply: unknown) => void = () => undefined
      mockApi.getSteamInstallCopies.mockReturnValueOnce(
        new Promise((resolve) => (late = resolve))
      )
      const other = makeGame('steam', {}, { app_name: '5678' })

      expect((await step(other)).installs).toEqual([])
      late({ copies: [steamInstall('native')] })
      await settle()
      harness.__beginRender()
      expect(InstallsProbe(other).installs).toEqual([steamInstall('native')])
    })
  })

  describe('Uninstall', () => {
    const UNINSTALL = 'Uninstall…'
    const UNINSTALL_FAILED = 'Uninstall failed. Details are in the log.'
    const DELEGATED = { delegated: true, gamelibDelete: false }

    // Pre-handled, so a caller that drops the rejection (the defect under test)
    // fails the assertions rather than crashing the jest worker.
    const rejected = (message: string) => {
      const rejection = Promise.reject(new Error(message))
      rejection.catch(() => undefined)
      return rejection
    }

    const flush = async () => {
      for (let i = 0; i < 10; i++) await Promise.resolve()
    }

    const clickUninstall = async (game: GameInfo) => {
      const button = buttonByText(renderDanger(game), UNINSTALL)
      ;(button?.props.onClick as () => void)()
      await flush()
    }

    it('shows an inline failure and logs it when the delegated Steam uninstall rejects', async () => {
      const game = makeGame('steam')
      mockApi.getSteamDeleteRoute.mockResolvedValue(DELEGATED)
      mockApi.uninstall.mockReturnValue(rejected('steam said no'))
      await clickUninstall(game)

      expect(firstFailure(renderDanger(game)).props.message).toBe(
        UNINSTALL_FAILED
      )
      expect(mockApi.logError).toHaveBeenCalledTimes(1)
      expect(
        String((mockApi.logError.mock.calls as unknown[][])[0]?.[0])
      ).toContain('uninstall failed for 1234')
    })

    it('sends one uninstall for two clicks while the route is asked', async () => {
      const game = makeGame('steam')
      let answer: (route: unknown) => void = () => undefined
      mockApi.getSteamDeleteRoute.mockReturnValue(
        new Promise((resolve) => (answer = resolve))
      )
      await clickUninstall(game)
      await clickUninstall(game)
      answer(DELEGATED)
      await flush()

      expect(mockApi.getSteamDeleteRoute).toHaveBeenCalledTimes(1)
      expect(mockApi.uninstall).toHaveBeenCalledTimes(1)
    })

    it('Retry asks the route again, so the confirmation decision is asked again (D-13)', async () => {
      const game = makeGame('steam')
      mockApi.getSteamDeleteRoute.mockResolvedValue(DELEGATED)
      mockApi.uninstall.mockReturnValue(rejected('steam said no'))
      await clickUninstall(game)
      expect(mockApi.getSteamDeleteRoute).toHaveBeenCalledTimes(1)

      const failure = firstFailure(renderDanger(game))
      ;(failure.props.onRetry as () => void)()
      await flush()

      expect(mockApi.getSteamDeleteRoute).toHaveBeenCalledTimes(2)
    })

    it('reports a rejection that comes through the confirm modal in the same row', async () => {
      const game = makeGame('legendary')
      await clickUninstall(game)

      const modal = walk(renderDanger(game)).find(
        (el) => el.type === UninstallModal
      )
      expect(modal).toBeDefined()
      const runUninstall = modal?.props.runUninstall as (
        uninstall: () => Promise<void>
      ) => Promise<void>
      await expect(
        runUninstall(() => rejected('rm failed'))
      ).resolves.toBeUndefined()

      expect(firstFailure(renderDanger(game)).props.message).toBe(
        UNINSTALL_FAILED
      )
      expect(mockApi.logError).toHaveBeenCalledTimes(1)
    })

    it('reads "Uninstalling…" with aria-busy while its own invoke runs', async () => {
      const game = makeGame('steam')
      mockApi.getSteamDeleteRoute.mockResolvedValue(DELEGATED)
      mockApi.uninstall.mockReturnValue(new Promise(() => undefined))
      await clickUninstall(game)

      const tree = renderDanger(game)
      expect(buttonByText(tree, UNINSTALL)).toBeUndefined()
      expect(buttonByText(tree, 'Uninstalling…')?.props['aria-busy']).toBe(true)
    })

    it('reads "Uninstalling…" while the game status says it is uninstalling', () => {
      const game = makeGame('steam')
      const tree = renderDanger(game, { uninstalling: true })

      const busy = buttonByText(tree, 'Uninstalling…')
      expect(busy?.props['aria-disabled']).toBe(true)
      expect(busy?.props.title).toBeUndefined()
    })
  })
})

describe('OptInDlcRows (quick 261122-rgi)', () => {
  const dlc = (appId: string, installed: boolean, owned: boolean | null) => ({
    appId,
    name: `DLC ${appId}`,
    bytes: 1024 ** 3,
    owned,
    installed
  })
  const answer = (
    manage: SteamOptInDlcInfo['manage'],
    entries: SteamOptInDlcInfo['entries']
  ): SteamOptInDlcInfo => ({ manage, entries })

  const settle = () => new Promise((resolve) => setImmediate(resolve))

  function render(game: GameInfo, isOverrides: RenderOptions['is'] = {}) {
    harness.__setContext({ is: makeIs(isOverrides), runner: game.runner })
    harness.__beginRender()
    return OptInDlcRows({
      gameInfo: game,
      gates: gatesFor(game, makeIs(isOverrides))
    }) as ReactElement<Props> | null
  }

  // First render queues the read; flush runs it; settle lets it resolve; render shows it.
  async function mount(game: GameInfo, isOverrides: RenderOptions['is'] = {}) {
    render(game, isOverrides)
    harness.__flushEffects()
    await settle()
    return render(game, isOverrides)
  }

  // Renders with the given game status and lets its effects and any re-read run.
  async function step(game: GameInfo, isOverrides: RenderOptions['is'] = {}) {
    render(game, isOverrides)
    harness.__flushEffects()
    await settle()
    return render(game, isOverrides)
  }

  const rowsOf = (tree: ReactElement<Props> | null) =>
    tree ? walk(tree).filter((el) => el.type === SwitchRow) : []
  // A SwitchRow carries its failure as a prop, so read it there (the row is not expanded here).
  const failuresOf = (tree: ReactElement<Props> | null) =>
    rowsOf(tree).flatMap((row) =>
      row.props.failure
        ? [{ props: row.props.failure as Record<string, unknown> }]
        : []
    )
  const lastUpdate = () =>
    mockApi.updateGame.mock.calls.at(-1)?.[0] as {
      steamOptInDlc: string[]
    }

  it('261122-rgi: renders nothing for a non-Steam runner, a not-installed game, a null answer or no shown entries', async () => {
    mockApi.getSteamOptInDlc.mockResolvedValue(
      answer('gamelib', [dlc('1', false, true)])
    )
    expect(await mount(makeGame('gog'))).toBeNull()
    expect(mockApi.getSteamOptInDlc).not.toHaveBeenCalled()

    harness.__resetMount()
    expect(
      await mount(makeGame('steam', {}, { is_installed: false }))
    ).toBeNull()

    harness.__resetMount()
    mockApi.getSteamOptInDlc.mockResolvedValue(null)
    expect(await mount(makeGame('steam'))).toBeNull()

    harness.__resetMount()
    mockApi.getSteamOptInDlc.mockResolvedValue(
      answer('gamelib', [dlc('1', false, false)])
    )
    expect(await mount(makeGame('steam'))).toBeNull()
  })

  it('261122-rgi: a rejected read logs the appName and renders nothing', async () => {
    mockApi.getSteamOptInDlc.mockRejectedValue(new Error('ipc closed'))
    expect(await mount(makeGame('steam'))).toBeNull()
    expect(mockApi.logError).toHaveBeenCalledTimes(1)
  })

  it('261122-rgi: renders the Optional content group with a row per owned or unknown entry, checked = installed', async () => {
    mockApi.getSteamOptInDlc.mockResolvedValue(
      answer('gamelib', [
        dlc('1', true, true),
        dlc('2', false, null),
        dlc('3', false, false)
      ])
    )
    const tree = await mount(makeGame('steam'))
    const rows = rowsOf(tree)
    expect(rows.map((r) => r.props.label)).toEqual(['DLC 1', 'DLC 2'])
    expect(rows.map((r) => r.props.checked)).toEqual([true, false])
    expect(textOf(tree)).toContain('Optional content')
    expect(rows[0]?.props.description).toBe('1 GiB')
  })

  it('261122-rgi: a Steam-managed copy shows disabled rows with the Steam reason and never dispatches', async () => {
    mockApi.getSteamOptInDlc.mockResolvedValue(
      answer('steam', [dlc('1', false, true)])
    )
    const row = rowsOf(await mount(makeGame('steam')))[0]
    expect(row?.props.disabled).toBe(true)
    expect(String(row?.props.disabledReason)).toContain('Properties')
    ;(row?.props.onToggle as () => void)()
    expect(mockApi.updateGame).not.toHaveBeenCalled()
  })

  it('261122-rgi: switching on sends the installed opt-in ids plus the row; switching off sends them minus the row', async () => {
    const game = makeGame('steam')
    mockApi.getSteamOptInDlc.mockResolvedValue(
      answer('gamelib', [dlc('1', true, true), dlc('2', false, true)])
    )
    const tree = await mount(game)
    ;(rowsOf(tree)[1]?.props.onToggle as () => void)()
    expect(mockApi.updateGame).toHaveBeenCalledTimes(1)
    expect(lastUpdate().steamOptInDlc).toEqual(['1', '2'])

    harness.__resetMount()
    const tree2 = await mount(game)
    ;(rowsOf(tree2)[0]?.props.onToggle as () => void)()
    expect(lastUpdate().steamOptInDlc).toEqual([])
  })

  it('261122-rgi: the row is busy with Adding until the game leaves its busy status, then the re-read shows it on', async () => {
    const game = makeGame('steam')
    mockApi.getSteamOptInDlc.mockResolvedValueOnce(
      answer('gamelib', [dlc('1', false, true), dlc('2', false, true)])
    )
    const tree = await mount(game)
    ;(rowsOf(tree)[0]?.props.onToggle as () => void)()

    let after = await step(game, { queued: true })
    const row = rowsOf(after)[0]
    expect(row?.props.busy).toBe(true)
    expect(row?.props.busyLabel).toBe('Adding…')
    expect(row?.props.checked).toBe(false)
    // the other row is held while one change runs
    expect(rowsOf(after)[1]?.props.disabled).toBe(true)

    after = await step(game, { updating: true })
    expect(rowsOf(after)[0]?.props.busy).toBe(true)
    expect(mockApi.getSteamOptInDlc).toHaveBeenCalledTimes(1)

    mockApi.getSteamOptInDlc.mockResolvedValueOnce(
      answer('gamelib', [dlc('1', true, true), dlc('2', false, true)])
    )
    after = await step(game)
    expect(mockApi.getSteamOptInDlc).toHaveBeenCalledTimes(2)
    expect(rowsOf(after)[0]?.props.checked).toBe(true)
    expect(rowsOf(after)[0]?.props.busy).toBeFalsy()
    expect(failuresOf(after)).toHaveLength(0)
  })

  it('261122-rgi: switching off reads Removing', async () => {
    const game = makeGame('steam')
    mockApi.getSteamOptInDlc.mockResolvedValueOnce(
      answer('gamelib', [dlc('1', true, true)])
    )
    const tree = await mount(game)
    ;(rowsOf(tree)[0]?.props.onToggle as () => void)()
    const after = await step(game, { updating: true })
    expect(rowsOf(after)[0]?.props.busyLabel).toBe('Removing…')
  })

  it('261122-rgi: a re-read that does not show the wanted state shows the inline failure, and Retry repeats the same change', async () => {
    const game = makeGame('steam')
    const same = answer('gamelib', [dlc('1', false, null)])
    mockApi.getSteamOptInDlc.mockResolvedValue(same)
    const tree = await mount(game)
    ;(rowsOf(tree)[0]?.props.onToggle as () => void)()
    await step(game, { updating: true })
    const after = await step(game)

    const failures = failuresOf(after)
    expect(failures).toHaveLength(1)
    expect(failures[0]?.props.message).toBe(
      "Couldn't change DLC 1. Details are in the log."
    )
    expect(rowsOf(after)[0]?.props.checked).toBe(false)

    mockApi.updateGame.mockClear()
    ;(failures[0]?.props.onRetry as () => void)()
    expect(lastUpdate().steamOptInDlc).toEqual(['1'])
  })

  it('261122-rgi: a rejected dispatch fails the row at once', async () => {
    const game = makeGame('steam')
    mockApi.getSteamOptInDlc.mockResolvedValue(
      answer('gamelib', [dlc('1', false, true)])
    )
    mockApi.updateGame.mockRejectedValue(new Error('ipc closed'))
    const tree = await mount(game)
    ;(rowsOf(tree)[0]?.props.onToggle as () => void)()
    await settle()
    const after = render(game)
    expect(failuresOf(after)).toHaveLength(1)
    expect(rowsOf(after)[0]?.props.busy).toBeFalsy()
    expect(mockApi.logError).toHaveBeenCalledTimes(1)
  })

  it('261122-rgi: every row is held while the game is busy for another reason', async () => {
    mockApi.getSteamOptInDlc.mockResolvedValue(
      answer('gamelib', [dlc('1', false, true)])
    )
    const row = rowsOf(await mount(makeGame('steam'), { updating: true }))[0]
    expect(row?.props.disabled).toBe(true)
    expect(String(row?.props.disabledReason)).toContain('Wait for')
  })

  describe('WR-09: the rows wait for whatever else has the install', () => {
    const oneOff = () =>
      answer('gamelib', [dlc('1', false, true), dlc('2', true, true)])

    it.each([
      ['moving', 'Wait for the move to finish'],
      ['reparing', 'Wait for the verify to finish'],
      ['uninstalling', 'Wait for the uninstall to finish'],
      ['syncing', 'Wait for the save sync to finish'],
      ['launching', 'Wait for the game to start'],
      ['playing', 'Quit the game first']
    ] as const)(
      'is.%s disables every switch and dispatches nothing',
      async (flag, reason) => {
        mockApi.getSteamOptInDlc.mockResolvedValue(oneOff())
        const rows = rowsOf(await mount(makeGame('steam'), { [flag]: true }))
        expect(rows).toHaveLength(2)
        for (const row of rows) {
          expect(row.props.disabled).toBe(true)
          expect(row.props.disabledReason).toBe(reason)
          ;(row.props.onToggle as () => void)()
        }
        expect(mockApi.updateGame).not.toHaveBeenCalled()
      }
    )

    it('the Retry of a failed change follows the same gate and reason', async () => {
      const game = makeGame('steam')
      mockApi.getSteamOptInDlc.mockResolvedValue(oneOff())
      mockApi.updateGame.mockRejectedValue(new Error('ipc closed'))
      const tree = await mount(game)
      ;(rowsOf(tree)[0]?.props.onToggle as () => void)()
      await settle()
      mockApi.updateGame.mockClear()

      const failure = failuresOf(render(game, { playing: true }))[0]
      expect(failure?.props.retryDisabled).toBe(true)
      expect(failure?.props.retryDisabledReason).toBe('Quit the game first')
      ;(failure?.props.onRetry as () => void)()
      expect(mockApi.updateGame).not.toHaveBeenCalled()
    })

    it('the row being changed stays busy, not disabled, while its own update is queued and runs', async () => {
      const game = makeGame('steam')
      mockApi.getSteamOptInDlc.mockResolvedValue(oneOff())
      const tree = await mount(game)
      ;(rowsOf(tree)[0]?.props.onToggle as () => void)()

      for (const flag of ['queued', 'updating'] as const) {
        const rows = rowsOf(await step(game, { [flag]: true }))
        expect(rows[0]?.props.busy).toBe(true)
        expect(rows[0]?.props.disabled).toBe(false)
        expect(rows[1]?.props.disabled).toBe(true)
        expect(String(rows[1]?.props.disabledReason)).toContain('Wait for')
      }
    })

    it('a Steam-managed copy keeps its Steam reason, also while the game is playing', async () => {
      mockApi.getSteamOptInDlc.mockResolvedValue(
        answer('steam', [dlc('1', false, true)])
      )
      const row = rowsOf(await mount(makeGame('steam'), { playing: true }))[0]
      expect(row?.props.disabled).toBe(true)
      expect(String(row?.props.disabledReason)).toContain('Properties')
    })
  })

  const two = (first = false, second = false) =>
    answer('gamelib', [dlc('1', first, true), dlc('2', second, true)])
  const UNCHECKED_1 =
    "Couldn't check whether DLC 1 changed. Details are in the log."
  const UNCHECKED_2 =
    "Couldn't check whether DLC 2 changed. Details are in the log."
  const FAILED_1 = "Couldn't change DLC 1. Details are in the log."
  const FAILED_2 = "Couldn't change DLC 2. Details are in the log."

  const messagesOf = (tree: ReactElement<Props> | null) =>
    failuresOf(tree).map((f) => f.props.message)
  const failureOfRow = (tree: ReactElement<Props> | null, index: number) =>
    rowsOf(tree)[index]?.props.failure as Record<string, unknown> | undefined
  const toggle = (tree: ReactElement<Props> | null, index: number) =>
    (rowsOf(tree)[index]?.props.onToggle as () => void)()
  const retry = (tree: ReactElement<Props> | null, index: number) =>
    (failureOfRow(tree, index)?.onRetry as () => void)()

  /** Switches one row, runs the queued update to its end and re-reads `reread`. */
  async function changeThenRead(
    game: GameInfo,
    tree: ReactElement<Props> | null,
    index: number,
    reread: SteamOptInDlcInfo | null | Error
  ) {
    toggle(tree, index)
    await step(game, { updating: true })
    if (reread instanceof Error) {
      mockApi.getSteamOptInDlc.mockRejectedValue(reread)
    } else {
      mockApi.getSteamOptInDlc.mockResolvedValue(reread)
    }
    return step(game)
  }

  /** DLC 1 switched, and what is installed could not be read afterwards. */
  async function uncheckedDlc1(game: GameInfo, before = two()) {
    mockApi.getSteamOptInDlc.mockResolvedValue(before)
    return changeThenRead(game, await mount(game), 0, null)
  }

  describe('WR-10: a change that cannot be checked', () => {
    it.each([
      ['answers null', null],
      ['rejects', new Error('ipc closed')]
    ] as const)(
      'keeps the group and says so in the row when the re-read %s',
      async (_case, reread) => {
        const game = makeGame('steam')
        mockApi.getSteamOptInDlc.mockResolvedValue(two())
        const after = await changeThenRead(game, await mount(game), 0, reread)

        expect(rowsOf(after)).toHaveLength(2)
        expect(messagesOf(after)).toEqual([UNCHECKED_1])
        expect(failureOfRow(after, 0)?.message).toBe(UNCHECKED_1)
        expect(rowsOf(after)[0]?.props.busy).toBeFalsy()
        expect(mockApi.logError).toHaveBeenCalled()
      }
    )

    it('Retry only reads again, and a read that shows the change clears the failure', async () => {
      const game = makeGame('steam')
      const after = await uncheckedDlc1(game)
      mockApi.updateGame.mockClear()
      mockApi.getSteamOptInDlc.mockClear()

      mockApi.getSteamOptInDlc.mockResolvedValue(two(true))
      retry(after, 0)
      const settled = await step(game)

      expect(mockApi.getSteamOptInDlc).toHaveBeenCalledTimes(1)
      expect(mockApi.updateGame).not.toHaveBeenCalled()
      expect(rowsOf(settled)[0]?.props.checked).toBe(true)
      expect(messagesOf(settled)).toEqual([])
    })

    it('a read that shows no change makes it a failure whose Retry repeats the change', async () => {
      const game = makeGame('steam')
      const after = await uncheckedDlc1(game)
      mockApi.getSteamOptInDlc.mockResolvedValue(two())
      retry(after, 0)
      const settled = await step(game)

      expect(messagesOf(settled)).toEqual([FAILED_1])
      mockApi.updateGame.mockClear()
      retry(settled, 0)
      expect(lastUpdate().steamOptInDlc).toEqual(['1'])
    })

    it('changing another DLC keeps the unchecked one in the set', async () => {
      const game = makeGame('steam')
      toggle(await uncheckedDlc1(game), 1)
      expect([...lastUpdate().steamOptInDlc].sort()).toEqual(['1', '2'])
    })

    it('an unchecked removal stays removed when another DLC is changed', async () => {
      const game = makeGame('steam')
      toggle(await uncheckedDlc1(game, two(true)), 1)
      expect(lastUpdate().steamOptInDlc).toEqual(['2'])
    })

    it('keeps one failure per unchecked DLC, also while another change runs', async () => {
      const game = makeGame('steam')
      const after = await uncheckedDlc1(game)
      toggle(after, 1)
      const running = await step(game, { updating: true })

      expect(messagesOf(running)).toEqual([UNCHECKED_1])
      expect(failureOfRow(running, 0)?.retryDisabled).toBe(true)
      expect(failureOfRow(running, 0)?.retryDisabledReason).toBeTruthy()

      mockApi.getSteamOptInDlc.mockResolvedValue(null)
      const both = await step(game)
      expect(messagesOf(both)).toEqual([UNCHECKED_1, UNCHECKED_2])
      expect(failureOfRow(both, 0)?.retryDisabled).toBeFalsy()
      expect(failureOfRow(both, 1)?.retryDisabled).toBeFalsy()

      // One read answers for every DLC.
      mockApi.getSteamOptInDlc.mockResolvedValue(two(true, false))
      retry(both, 0)
      const settled = await step(game)
      expect(rowsOf(settled)[0]?.props.checked).toBe(true)
      expect(failureOfRow(settled, 0)).toBeUndefined()
      expect(messagesOf(settled)).toEqual([FAILED_2])
    })

    it('a rejected dispatch for another DLC leaves the unchecked one alone', async () => {
      const game = makeGame('steam')
      const after = await uncheckedDlc1(game)
      mockApi.updateGame.mockRejectedValue(new Error('ipc closed'))
      toggle(after, 1)
      await settle()
      expect(messagesOf(render(game))).toEqual([UNCHECKED_1, FAILED_2])
    })

    it('a rejected dispatch for the unchecked DLC leaves it unchecked and in the set', async () => {
      const game = makeGame('steam')
      const after = await uncheckedDlc1(game)
      mockApi.updateGame.mockRejectedValue(new Error('ipc closed'))
      toggle(after, 0)
      await settle()
      const rejected = render(game)
      expect(messagesOf(rejected)).toEqual([UNCHECKED_1])

      toggle(rejected, 1)
      expect([...lastUpdate().steamOptInDlc].sort()).toEqual(['1', '2'])
    })

    it('after any answer, the next change uses that answer alone', async () => {
      const game = makeGame('steam')
      const after = await uncheckedDlc1(game)
      mockApi.getSteamOptInDlc.mockResolvedValue(two())
      retry(after, 0)
      toggle(await step(game), 1)
      expect(lastUpdate().steamOptInDlc).toEqual(['2'])
    })
  })

  describe('WR-11: no row stays busy for ever', () => {
    const breakTheLog = () =>
      mockApi.logError.mockImplementation(() => {
        throw new Error('log down')
      })

    const expectSettled = (
      tree: ReactElement<Props> | null,
      message: string
    ) => {
      expect(messagesOf(tree)).toEqual([message])
      expect(rowsOf(tree)[0]?.props.busy).toBeFalsy()
      expect(rowsOf(tree)[1]?.props.disabled).toBe(false)
    }

    it('a throwing log call does not stop a rejected dispatch from settling', async () => {
      const game = makeGame('steam')
      mockApi.getSteamOptInDlc.mockResolvedValue(two())
      mockApi.updateGame.mockRejectedValue(new Error('ipc closed'))
      const tree = await mount(game)
      breakTheLog()
      toggle(tree, 0)
      await settle()
      expectSettled(render(game), FAILED_1)
    })

    it('a throwing log call does not stop a null re-read from settling', async () => {
      const game = makeGame('steam')
      mockApi.getSteamOptInDlc.mockResolvedValue(two())
      const tree = await mount(game)
      breakTheLog()
      expectSettled(await changeThenRead(game, tree, 0, null), UNCHECKED_1)
    })

    describe('a change whose busy status is never seen', () => {
      beforeEach(() => {
        jest.useFakeTimers({ doNotFake: ['setImmediate'] })
      })
      afterEach(() => {
        jest.useRealTimers()
      })

      // The first step lets the dispatch resolve, the second runs its effects.
      async function sendWithoutStatus(game: GameInfo) {
        mockApi.getSteamOptInDlc.mockResolvedValue(two())
        toggle(await mount(game), 0)
        await step(game)
        mockApi.getSteamOptInDlc.mockResolvedValue(two(true))
        return step(game)
      }

      it('is checked after 10 seconds, and not before', async () => {
        const game = makeGame('steam')
        await sendWithoutStatus(game)

        jest.advanceTimersByTime(9_999)
        const waiting = await step(game)
        expect(rowsOf(waiting)[0]?.props.busy).toBe(true)
        expect(mockApi.getSteamOptInDlc).toHaveBeenCalledTimes(1)

        jest.advanceTimersByTime(1)
        const settled = await step(game)
        expect(mockApi.getSteamOptInDlc).toHaveBeenCalledTimes(2)
        expect(rowsOf(settled)[0]?.props.busy).toBeFalsy()
        expect(rowsOf(settled)[0]?.props.checked).toBe(true)
        expect(messagesOf(settled)).toEqual([])
      })

      it('does not start the 10 seconds while the dispatch is in flight', async () => {
        const game = makeGame('steam')
        mockApi.updateGame.mockReturnValue(new Promise(() => undefined))
        await sendWithoutStatus(game)

        jest.advanceTimersByTime(60_000)
        const waiting = await step(game)
        expect(rowsOf(waiting)[0]?.props.busy).toBe(true)
        expect(mockApi.getSteamOptInDlc).toHaveBeenCalledTimes(1)
        expect(jest.getTimerCount()).toBe(0)
      })

      it('clears the timer on unmount', async () => {
        await sendWithoutStatus(makeGame('steam'))
        expect(jest.getTimerCount()).toBe(1)
        harness.__unmount()
        expect(jest.getTimerCount()).toBe(0)
      })
    })

    describe('a dispatch that answers after its change has settled', () => {
      /** DLC 1 settles with its dispatch still open; then DLC 2 is sent and stays in flight. */
      async function secondChangeInFlight(game: GameInfo) {
        const first = {
          resolve: () => undefined as void,
          reject: (_error: Error) => undefined as void
        }
        mockApi.updateGame
          .mockReturnValueOnce(
            new Promise<void>((resolve, reject) => {
              first.resolve = resolve
              first.reject = reject
            })
          )
          .mockReturnValue(new Promise(() => undefined))
        mockApi.getSteamOptInDlc.mockResolvedValue(two())
        const tree = await mount(game)
        toggle(await changeThenRead(game, tree, 0, two(true)), 1)
        await step(game)
        return first
      }

      it('a late rejection leaves the current change busy', async () => {
        const game = makeGame('steam')
        const first = await secondChangeInFlight(game)
        first.reject(new Error('ipc closed'))
        await settle()
        expect(rowsOf(render(game))[1]?.props.busy).toBe(true)
      })

      it('a late resolution does not start the 10 seconds for the current change', async () => {
        jest.useFakeTimers({ doNotFake: ['setImmediate'] })
        try {
          const game = makeGame('steam')
          const first = await secondChangeInFlight(game)
          first.resolve()
          await settle()
          await step(game)
          expect(jest.getTimerCount()).toBe(0)
        } finally {
          jest.useRealTimers()
        }
      })
    })
  })
})

const NOT_FOUND_TEXT =
  "GameLib couldn't find this game's saves folder. Set one in ⚙ → Cloud Saves Sync."
const LOOKUP_FAILED_TEXT =
  "Looking for this game's saves folder failed. Details are in the log."

describe('Cloud saves (G-100-8)', () => {
  const NEEDS_FOLDER = 'Set a saves folder in ⚙ → Cloud Saves Sync first.'
  const OPEN = 'Open saves folder'
  const SYNC_NOW = 'Sync now ▾'
  const FOUND = [{ name: 'saves', location: '/s' }]

  // One object answers every useContext: GameContext and SettingsContext fields.
  let settings: Record<string, unknown>
  let setSetting: jest.Mock

  beforeEach(() => {
    settings = { gogSaves: [], savesPath: '', autoSyncSaves: false }
    setSetting = jest.fn((key: string, value: unknown) => {
      settings[key] = value
    })
  })

  const cloudGame = () => makeGame('gog', {}, { cloud_save_enabled: true })

  function provide(game: GameInfo, isOverrides: RenderOptions['is'] = {}) {
    const is = makeIs(isOverrides)
    harness.__setContext({
      gameSettings: {},
      is,
      runner: game.runner,
      getSetting: (key: string, fallback: unknown) => settings[key] ?? fallback,
      setSetting
    })
    return is
  }

  function renderCloud(isOverrides: RenderOptions['is'] = {}) {
    const game = cloudGame()
    const is = provide(game, isOverrides)
    harness.__beginRender()
    return CloudSavesSync({
      gameInfo: game,
      gates: installActionGates({
        is,
        runner: game.runner,
        isInstalled: true,
        isThirdPartyManaged: false,
        hasWinePrefix: false,
        hasChangelog: false,
        cloudSavesAvailable: true,
        steamInstallCount: 0
      })
    }) as ReactElement<Props>
  }

  const factRowOf = (tree: ReactElement<Props>) =>
    walk(tree).find((el) => el.type === FactRow) as ReactElement<Props>

  const cloudAction = (label: string) =>
    findAction(factRowOf(renderCloud()), label) as ReactElement<Props>

  const click = async (action: ReactElement<Props>) =>
    (action.props.onClick as (event?: unknown) => unknown)()

  const expectBothNeedFolder = () => {
    for (const label of [SYNC_NOW, OPEN]) {
      const action = cloudAction(label)
      expect(action.props.disabled).toBe(true)
      expect(action.props.disabledReason).toBe(NEEDS_FOLDER)
    }
  }

  it('leaves Sync now and Open saves folder enabled before any lookup', () => {
    expect(cloudAction(SYNC_NOW).props.disabled).toBeFalsy()
    expect(cloudAction(OPEN).props.disabled).toBeFalsy()
    expect(mockApi.getDefaultSavePath).not.toHaveBeenCalled()
  })

  it('Open saves folder looks the folder up, saves it and opens it', async () => {
    mockApi.getDefaultSavePath.mockResolvedValue(FOUND)

    await click(cloudAction(OPEN))

    expect(mockApi.getDefaultSavePath).toHaveBeenCalledWith('1234', 'gog', [])
    expect(mockApi.openFolder).toHaveBeenCalledWith('/s')
    expect(setSetting).toHaveBeenCalledWith('gogSaves', FOUND)
  })

  it('disables both only once a lookup finds no folder', async () => {
    mockApi.getDefaultSavePath.mockResolvedValue([])

    await click(cloudAction(OPEN))

    expectBothNeedFolder()
    expect(mockApi.openFolder).not.toHaveBeenCalled()
    expect(setSetting).not.toHaveBeenCalled()
  })

  const LOOKUP_FAILED = LOOKUP_FAILED_TEXT

  const expectBothUsable = () => {
    for (const label of [SYNC_NOW, OPEN]) {
      expect(cloudAction(label).props.disabled).toBeFalsy()
    }
  }

  /** Presses the real button the row's FactAction renders. */
  const press = (action: ReactElement<Props>) => {
    const button = FactAction(
      action.props as unknown as Parameters<typeof FactAction>[0]
    ) as ReactElement<Props>
    ;(button.props.onClick as (event: unknown) => void)({
      currentTarget: null
    })
  }

  it('says a rejected lookup failed, greys nothing out, logs it and lets nothing escape (WR-14)', async () => {
    mockApi.getDefaultSavePath.mockRejectedValue(new Error('offline'))

    await expect(click(cloudAction(OPEN))).resolves.toBeUndefined()

    expect(mockApi.logError).toHaveBeenCalledWith(
      expect.stringContaining('getDefaultSavePath failed for 1234')
    )
    expectBothUsable()
    expect(cloudFailure()?.message).toBe(LOOKUP_FAILED)
  })

  it('Retry after a failed lookup opens the folder once and clears the failure', async () => {
    mockApi.getDefaultSavePath.mockRejectedValue(new Error('offline'))
    await click(cloudAction(OPEN))
    mockApi.getDefaultSavePath.mockResolvedValue(FOUND)

    cloudFailure()?.onRetry()
    await settle()

    expect(mockApi.openFolder).toHaveBeenCalledTimes(1)
    expect(mockApi.openFolder).toHaveBeenCalledWith('/s')
    expect(cloudFailure()).toBeUndefined()
  })

  it('a sync whose lookup rejects runs no sync and reports the lookup (WR-14)', async () => {
    mockApi.getDefaultSavePath.mockRejectedValue(new Error('offline'))

    await choose(DOWNLOAD)

    expect(mockApi.syncGOGSaves).not.toHaveBeenCalled()
    expect(cloudFailure()?.message).toBe(LOOKUP_FAILED)
  })

  it('reports no sync failure when no sync ran, once a folder is set (WR-14)', async () => {
    mockApi.getDefaultSavePath.mockResolvedValue([])
    await choose(DOWNLOAD)

    settings.gogSaves = [{ name: 'saves', location: '/k' }]

    expect(cloudFailure()).toBeUndefined()
  })

  it('reads busy while finding the folder and opens it once, however often it is pressed (WR-13)', async () => {
    let answer: (value: unknown) => void = () => undefined
    mockApi.getDefaultSavePath.mockReturnValue(
      new Promise((resolve) => (answer = resolve))
    )

    press(cloudAction(OPEN))
    const pending = cloudAction(OPEN)
    press(cloudAction(OPEN))
    press(cloudAction(OPEN))
    answer(FOUND)
    await settle()

    expect(mockApi.openFolder).toHaveBeenCalledTimes(1)
    expect(pending.props.busy).toBe(true)
    expect(pending.props.busyLabel).toBe('Finding saves folder…')
  })

  it('tells a lookup that errored from one that found nothing, in turn (WR-14)', async () => {
    mockApi.getDefaultSavePath.mockResolvedValue([])
    await click(cloudAction(OPEN))
    expectBothNeedFolder()

    mockApi.getDefaultSavePath.mockRejectedValue(new Error('offline'))
    cloudFailure()?.onRetry()
    await settle()

    expectBothUsable()
    expect(cloudFailure()?.message).toBe(LOOKUP_FAILED)
  })

  it('opens a saved folder with no lookup', async () => {
    settings.gogSaves = [{ name: 'saves', location: '/k' }]

    await click(cloudAction(OPEN))

    expect(mockApi.openFolder).toHaveBeenCalledWith('/k')
    expect(mockApi.getDefaultSavePath).not.toHaveBeenCalled()
  })

  const NOT_FOUND = NOT_FOUND_TEXT
  const DOWNLOAD = 'setting.manualsync.download'
  const FORCE_UPLOAD = 'setting.manualsync.forceupload'

  const settle = () => new Promise((resolve) => setImmediate(resolve))

  async function choose(command: string) {
    const item = walk(renderCloud()).find(
      (el) => el.type === MenuItem && textOf(el) === command
    ) as ReactElement<Props>
    await click(item)
  }

  type Failure = RetryGate & { message: string; onRetry: () => void }
  const cloudFailure = (isOverrides: RenderOptions['is'] = {}) =>
    factRowOf(renderCloud(isOverrides)).props.failure as Failure | undefined

  it('Download looks the folder up, saves it and syncs it', async () => {
    mockApi.getDefaultSavePath.mockResolvedValue(FOUND)

    await choose(DOWNLOAD)

    expect(mockApi.syncGOGSaves).toHaveBeenCalledWith(
      FOUND,
      '1234',
      '--skip-upload'
    )
    expect(setSetting).toHaveBeenCalledWith('gogSaves', FOUND)
    expect(cloudFailure()).toBeUndefined()
  })

  it('never syncs an empty folder list, and says no folder was found', async () => {
    mockApi.getDefaultSavePath.mockResolvedValue([])

    await choose(DOWNLOAD)

    expect(mockApi.syncGOGSaves).not.toHaveBeenCalled()
    expect(cloudFailure()?.message).toBe(NOT_FOUND)
    expect(cloudAction(SYNC_NOW).props.disabled).toBe(true)
  })

  it('Retry repeats the command that found no folder', async () => {
    mockApi.getDefaultSavePath.mockResolvedValue([])
    await choose(DOWNLOAD)
    mockApi.getDefaultSavePath.mockResolvedValue(FOUND)

    cloudFailure()?.onRetry()
    await settle()

    expect(mockApi.syncGOGSaves).toHaveBeenCalledTimes(1)
    expect(mockApi.syncGOGSaves).toHaveBeenCalledWith(
      FOUND,
      '1234',
      '--skip-upload'
    )
    expect(cloudFailure()).toBeUndefined()
  })

  it('Retry repeats Open saves folder after Open found no folder', async () => {
    mockApi.getDefaultSavePath.mockResolvedValue([])
    await click(cloudAction(OPEN))
    expect(cloudFailure()?.message).toBe(NOT_FOUND)
    mockApi.getDefaultSavePath.mockResolvedValue(FOUND)

    cloudFailure()?.onRetry()
    await settle()

    expect(mockApi.openFolder).toHaveBeenCalledWith('/s')
    expect(mockApi.syncGOGSaves).not.toHaveBeenCalled()
  })

  it('hides Retry while the retried lookup runs', async () => {
    mockApi.getDefaultSavePath.mockResolvedValue([])
    await choose(DOWNLOAD)
    let answer: (value: unknown) => void = () => undefined
    mockApi.getDefaultSavePath.mockReturnValue(
      new Promise((resolve) => (answer = resolve))
    )

    cloudFailure()?.onRetry()

    expect(cloudFailure()).toBeUndefined()
    answer(FOUND)
    await settle()
  })

  it('makes a sync Retry inert while a move runs (D-11)', async () => {
    mockApi.getDefaultSavePath.mockResolvedValue([])
    await choose(DOWNLOAD)

    expect(cloudFailure({ moving: true })?.retryDisabled).toBe(true)
    expect(cloudFailure()?.retryDisabled).toBe(false)
  })

  it('asks before a forced upload, and only then looks up and syncs (T-100-14)', async () => {
    mockApi.getDefaultSavePath.mockResolvedValue(FOUND)

    await choose(FORCE_UPLOAD)

    const showDialogModal = useUiState.getState()
      .showDialogModal as unknown as jest.Mock
    expect(showDialogModal).toHaveBeenCalledTimes(1)
    expect(mockApi.getDefaultSavePath).not.toHaveBeenCalled()
    expect(mockApi.syncGOGSaves).not.toHaveBeenCalled()

    const [dialog] = showDialogModal.mock.calls[0] as [
      { buttons: Array<{ onClick: () => unknown }> }
    ]
    await dialog.buttons[0]!.onClick()
    expect(mockApi.syncGOGSaves).toHaveBeenCalledWith(
      FOUND,
      '1234',
      '--force-upload'
    )
  })

  const SYNC_FAILED = 'Syncing saves failed. Details are in the log.'

  /** A saved folder, and a Download that reached gogdl and failed there. */
  async function failedDownload() {
    settings.gogSaves = [{ name: 'saves', location: '/k' }]
    mockApi.syncGOGSaves.mockRejectedValue(new Error('gogdl failed'))
    await choose(DOWNLOAD)
    expect(cloudFailure()?.message).toBe(SYNC_FAILED)
  }

  /** The real button the failure's RowFailure renders. */
  const retryButton = (failure: Failure) =>
    walk(
      RowFailure(
        failure as unknown as Parameters<typeof RowFailure>[0]
      ) as ReactElement<Props>
    ).find((el) => el.type === 'button') as ReactElement<Props>

  it.each<[string, RenderOptions['is'], string]>([
    ['the game runs', { playing: true }, 'Quit the game first'],
    ['a move runs', { moving: true }, 'Wait for the move to finish']
  ])(
    'makes the Retry of a failed sync inert while %s (CR-03)',
    async (_name, is, reason) => {
      await failedDownload()

      const failure = cloudFailure(is) as Failure
      expect(failure.retryDisabled).toBe(true)
      expect(failure.retryDisabledReason).toBe(reason)

      const button = retryButton(failure)
      expect(button.props['aria-disabled']).toBe(true)
      ;(button.props.onClick as () => void)()
      await settle()
      expect(mockApi.syncGOGSaves).toHaveBeenCalledTimes(1)
    }
  )

  it('keeps the Retry of a failed sync live once nothing conflicts', async () => {
    await failedDownload()
    cloudFailure({ playing: true })

    const button = retryButton(cloudFailure() as Failure)
    expect(button.props['aria-disabled']).toBeUndefined()
    ;(button.props.onClick as () => void)()
    await settle()

    expect(mockApi.syncGOGSaves).toHaveBeenCalledTimes(2)
  })

  it('still repeats the failed sync after the saves folder was opened (WR-12)', async () => {
    await failedDownload()

    const opening = click(cloudAction(OPEN))
    expect(cloudFailure()?.message).toBe(SYNC_FAILED)
    await opening
    expect(mockApi.openFolder).toHaveBeenCalledWith('/k')

    expect(cloudFailure()?.message).toBe(SYNC_FAILED)
    cloudFailure()?.onRetry()
    await settle()

    expect(mockApi.syncGOGSaves).toHaveBeenCalledTimes(2)
    expect(mockApi.syncGOGSaves).toHaveBeenLastCalledWith(
      [{ name: 'saves', location: '/k' }],
      '1234',
      '--skip-upload'
    )
  })

  it('asks again before retrying a forced upload that failed (T-100-14)', async () => {
    settings.gogSaves = [{ name: 'saves', location: '/k' }]
    mockApi.syncGOGSaves.mockRejectedValue(new Error('gogdl failed'))
    const showDialogModal = useUiState.getState()
      .showDialogModal as unknown as jest.Mock
    const confirm = async () => {
      const [dialog] = showDialogModal.mock.lastCall as [
        { buttons: Array<{ onClick: () => unknown }> }
      ]
      await dialog.buttons[0]!.onClick()
    }
    await choose(FORCE_UPLOAD)
    await confirm()

    cloudFailure()?.onRetry()

    expect(showDialogModal).toHaveBeenCalledTimes(2)
    expect(mockApi.syncGOGSaves).toHaveBeenCalledTimes(1)
    await confirm()
    expect(mockApi.syncGOGSaves).toHaveBeenCalledTimes(2)
  })

  it('runs one lookup at a time for a game, however often it is asked', async () => {
    let answer: (value: unknown) => void = () => undefined
    mockApi.getDefaultSavePath.mockReturnValue(
      new Promise((resolve) => (answer = resolve))
    )

    const first = click(cloudAction(OPEN))
    const second = click(cloudAction(OPEN))
    answer(FOUND)
    await Promise.all([first, second])

    expect(mockApi.getDefaultSavePath).toHaveBeenCalledTimes(1)
  })

  describe('Auto-sync saves switch', () => {
    const FINDING = 'Finding saves folder…'

    function autoSyncRow() {
      const game = cloudGame()
      provide(game)
      harness.__beginRender()
      const tree = IntegrationRows({
        gameInfo: game,
        platform: 'linux'
      }) as ReactElement<Props>
      return walk(tree).find(
        (el) => el.type === SwitchRow && el.props.id === 'installTabAutoSync'
      ) as ReactElement<Props>
    }

    const toggle = () => (autoSyncRow().props.onToggle as () => unknown)()

    const rowFailure = () => autoSyncRow().props.failure as Failure | undefined

    it('is enabled before any lookup', () => {
      expect(autoSyncRow().props.disabled).toBeFalsy()
      expect(rowFailure()).toBeUndefined()
      expect(mockApi.getDefaultSavePath).not.toHaveBeenCalled()
    })

    it('moves at once, reads busy while looking, then stays on', async () => {
      let answer: (value: unknown) => void = () => undefined
      mockApi.getDefaultSavePath.mockReturnValue(
        new Promise((resolve) => (answer = resolve))
      )

      void toggle()

      expect(setSetting).toHaveBeenCalledWith('autoSyncSaves', true)
      expect(autoSyncRow().props.checked).toBe(true)
      expect(autoSyncRow().props.busy).toBe(true)
      expect(autoSyncRow().props.busyLabel).toBe(FINDING)

      answer(FOUND)
      await settle()

      expect(setSetting).toHaveBeenCalledWith('gogSaves', FOUND)
      expect(autoSyncRow().props.checked).toBe(true)
      expect(autoSyncRow().props.busy).toBeFalsy()
      expect(rowFailure()).toBeUndefined()
    })

    it('snaps back off when no folder is found, and Retry turns it on', async () => {
      mockApi.getDefaultSavePath.mockResolvedValue([])

      await toggle()

      expect(setSetting.mock.calls).toEqual([
        ['autoSyncSaves', true],
        ['autoSyncSaves', false]
      ])
      const row = autoSyncRow()
      expect(row.props.checked).toBe(false)
      expect(row.props.disabled).toBe(true)
      expect(row.props.disabledReason).toBe(NEEDS_FOLDER)
      expect(rowFailure()?.message).toBe(NOT_FOUND)

      mockApi.getDefaultSavePath.mockResolvedValue(FOUND)
      rowFailure()?.onRetry()
      await settle()

      expect(autoSyncRow().props.checked).toBe(true)
      expect(autoSyncRow().props.disabled).toBeFalsy()
      expect(rowFailure()).toBeUndefined()
    })

    it('turns off with no lookup', async () => {
      settings.autoSyncSaves = true

      await toggle()

      expect(setSetting.mock.calls).toEqual([['autoSyncSaves', false]])
      expect(mockApi.getDefaultSavePath).not.toHaveBeenCalled()
    })

    const turnedOff = () =>
      setSetting.mock.calls.filter(
        ([key, value]) => key === 'autoSyncSaves' && value === false
      )

    it('goes back off after a lookup that errored, without greying the switch (WR-14)', async () => {
      mockApi.getDefaultSavePath.mockRejectedValue(new Error('offline'))

      await toggle()

      expect(setSetting.mock.calls).toEqual([
        ['autoSyncSaves', true],
        ['autoSyncSaves', false]
      ])
      expect(autoSyncRow().props.disabled).toBeFalsy()
      expect(rowFailure()?.message).toBe(LOOKUP_FAILED)

      harness.__resetMount()
      expect(cloudFailure()).toBeUndefined()
    })

    it('Retry after a lookup that errored turns it on once the folder is found', async () => {
      mockApi.getDefaultSavePath.mockRejectedValue(new Error('offline'))
      await toggle()
      mockApi.getDefaultSavePath.mockResolvedValue(FOUND)

      rowFailure()?.onRetry()
      await settle()

      expect(autoSyncRow().props.checked).toBe(true)
      expect(setSetting).toHaveBeenCalledWith('gogSaves', FOUND)
      expect(rowFailure()).toBeUndefined()
    })

    it.each<[string, () => void, string]>([
      [
        'errors',
        () =>
          mockApi.getDefaultSavePath.mockRejectedValue(new Error('offline')),
        LOOKUP_FAILED_TEXT
      ],
      [
        'finds nothing',
        () => mockApi.getDefaultSavePath.mockResolvedValue([]),
        NOT_FOUND_TEXT
      ]
    ])(
      'Retry never turns off a setting switched on elsewhere, when the lookup %s (WR-14)',
      async (_name, answer, message) => {
        mockApi.getDefaultSavePath.mockRejectedValue(new Error('offline'))
        await toggle()
        settings.autoSyncSaves = true
        setSetting.mockClear()
        mockApi.getDefaultSavePath.mockClear()
        answer()

        rowFailure()?.onRetry()
        await settle()

        expect(mockApi.getDefaultSavePath).toHaveBeenCalledTimes(1)
        expect(turnedOff()).toEqual([])
        expect(autoSyncRow().props.checked).toBe(true)
        expect(autoSyncRow().props.disabled).toBeFalsy()
        expect(rowFailure()?.message).toBe(message)
      }
    )

    it('can always be switched off, even after a lookup found nothing (WR-14)', async () => {
      settings.autoSyncSaves = true
      mockApi.getDefaultSavePath.mockResolvedValue([])
      await click(cloudAction(OPEN))
      harness.__resetMount()
      mockApi.getDefaultSavePath.mockClear()

      expect(autoSyncRow().props.disabled).toBeFalsy()
      expect(autoSyncRow().props.disabledReason).toBeUndefined()
      await toggle()

      expect(setSetting.mock.calls).toEqual([['autoSyncSaves', false]])
      expect(mockApi.getDefaultSavePath).not.toHaveBeenCalled()
    })

    it("a Cloud saves Retry of this switch's miss that errors says so there", async () => {
      mockApi.getDefaultSavePath.mockResolvedValue([])
      await toggle()
      harness.__resetMount()
      expect(cloudFailure()?.message).toBe(NOT_FOUND)

      mockApi.getDefaultSavePath.mockRejectedValue(new Error('offline'))
      cloudFailure()?.onRetry()
      await settle()

      expect(cloudFailure()?.message).toBe(LOOKUP_FAILED)
    })

    it('disables after a Cloud saves lookup found nothing, without a failure of its own', async () => {
      mockApi.getDefaultSavePath.mockResolvedValue([])
      await click(cloudAction(OPEN))
      harness.__resetMount()

      expect(autoSyncRow().props.disabled).toBe(true)
      expect(autoSyncRow().props.disabledReason).toBe(NEEDS_FOLDER)
      expect(rowFailure()).toBeUndefined()
    })
  })
})

describe('Switch rows (D-24)', () => {
  const ADDING = 'Adding…'
  const SHORTCUTS_FAILED =
    "Couldn't update the shortcuts. Details are in the log."

  const settle = () => new Promise((resolve) => setImmediate(resolve))

  /** A promise the test answers when it chooses. */
  function deferred() {
    let resolve: (value: unknown) => void = () => undefined
    const promise = new Promise((done) => (resolve = done))
    return { promise, resolve }
  }

  type Failure = { message: string }

  // One object answers every useContext: GameContext and SettingsContext fields.
  function integrationRow(game: GameInfo, id: string) {
    harness.__setContext({
      gameSettings: {},
      is: makeIs(),
      runner: game.runner,
      getSetting: (_key: string, fallback: unknown) => fallback,
      setSetting: jest.fn()
    })
    harness.__beginRender()
    const tree = IntegrationRows({
      gameInfo: game,
      platform: 'linux'
    }) as ReactElement<Props>
    return walk(tree).find(
      (el) => el.type === SwitchRow && el.props.id === id
    ) as ReactElement<Props>
  }

  const press = (row: ReactElement<Props>) =>
    (row.props.onToggle as () => unknown)()

  const failureOf = (row: ReactElement<Props>) =>
    row.props.failure as Failure | undefined

  it.each<[boolean, boolean | null, boolean]>([
    [false, null, false],
    [true, null, true],
    [false, true, true],
    [true, false, false]
  ])('optimisticChecked(%s, %s) is %s', (confirmed, pending, expected) => {
    expect(optimisticChecked(confirmed, pending)).toBe(expected)
  })

  describe('shortcuts row', () => {
    const shortcutsRow = () =>
      integrationRow(makeGame('legendary'), 'installTabShortcuts')

    it('moves at once, reads Adding… while pending, then stays on', async () => {
      const answer = deferred()
      mockApi.addShortcut.mockReturnValue(answer.promise)

      press(shortcutsRow())
      await settle()

      expect(shortcutsRow().props.checked).toBe(true)
      expect(shortcutsRow().props.busy).toBe(true)
      expect(shortcutsRow().props.busyLabel).toBe(ADDING)

      answer.resolve(true)
      await settle()

      expect(shortcutsRow().props.checked).toBe(true)
      expect(shortcutsRow().props.busy).toBeFalsy()
      expect(failureOf(shortcutsRow())).toBeUndefined()
    })

    it('snaps back with the failure when the answer contradicts the request', async () => {
      mockApi.addShortcut.mockResolvedValue(false)

      press(shortcutsRow())
      await settle()

      expect(shortcutsRow().props.checked).toBe(false)
      expect(failureOf(shortcutsRow())?.message).toBe(SHORTCUTS_FAILED)
    })
  })

  describe('Show in Steam row', () => {
    const STEAM_FAILED =
      "Couldn't update the Steam shortcut. Details are in the log."
    const steamRow = () =>
      integrationRow(makeGame('gog'), 'installTabShowInSteam')

    it('moves at once and reads Adding… while pending', async () => {
      const answer = deferred()
      mockApi.addToSteam.mockReturnValue(answer.promise)

      press(steamRow())
      await settle()

      expect(steamRow().props.checked).toBe(true)
      expect(steamRow().props.busy).toBe(true)
      expect(steamRow().props.busyLabel).toBe(ADDING)

      answer.resolve(true)
      await settle()

      expect(steamRow().props.checked).toBe(true)
      expect(steamRow().props.busy).toBeFalsy()
      expect(failureOf(steamRow())).toBeUndefined()
    })

    it('snaps back with the failure when the add answers false', async () => {
      mockApi.addToSteam.mockResolvedValue(false)

      press(steamRow())
      await settle()

      expect(steamRow().props.checked).toBe(false)
      expect(failureOf(steamRow())?.message).toBe(STEAM_FAILED)
    })

    it('re-reads Steam after a timeout instead of failing', async () => {
      mockApi.addToSteam.mockRejectedValue(
        'sidecar invoke timed out: addToSteam'
      )
      mockApi.isAddedToSteam.mockResolvedValue(true)

      press(steamRow())
      await settle()

      expect(mockApi.isAddedToSteam).toHaveBeenCalledWith('1234', 'gog')
      expect(steamRow().props.checked).toBe(true)
      expect(steamRow().props.busy).toBeFalsy()
      expect(failureOf(steamRow())).toBeUndefined()
      expect(mockApi.logError).not.toHaveBeenCalled()
    })

    it('a timeout whose re-read rejects is logged, and no failure shows', async () => {
      mockApi.addToSteam.mockRejectedValue(
        'sidecar invoke timed out: addToSteam'
      )
      mockApi.isAddedToSteam.mockRejectedValue(new Error('transport down'))

      press(steamRow())
      await settle()

      expect(mockApi.logError).toHaveBeenCalledWith(
        expect.stringContaining('isAddedToSteam failed for 1234')
      )
      expect(steamRow().props.checked).toBe(false)
      expect(failureOf(steamRow())).toBeUndefined()
    })
  })

  describe('Runs for me row', () => {
    const TURNING_ON = 'Turning on…'
    const TURNING_OFF = 'Turning off…'
    const RUNS_FAILED = "Couldn't save Runs for me. Details are in the log."
    const KEY = '1234_legendary'

    const setSlice = (runsForMe: Record<string, string>) =>
      useLibraryState.setState({
        runsForMe
      } as unknown as Parameters<typeof useLibraryState.setState>[0])

    beforeEach(() => {
      useUiState.setState({ platform: 'darwin' })
      setSlice({})
    })

    function runsRow() {
      harness.__beginRender()
      return RunsForMeToggle({
        gameInfo: makeGame('legendary', {}, { is_mac_native: false })
      }) as ReactElement<Props>
    }

    it('moves at once, reads Turning on… while pending, then stays on', async () => {
      const answer = deferred()
      mockApi.setRunsForMe.mockReturnValue(answer.promise)

      press(runsRow())
      await settle()

      expect(mockApi.setRunsForMe).toHaveBeenCalledWith({
        appName: '1234',
        runner: 'legendary',
        on: true
      })
      expect(runsRow().props.checked).toBe(true)
      expect(runsRow().props.busy).toBe(true)
      expect(runsRow().props.busyLabel).toBe(TURNING_ON)

      answer.resolve({ [KEY]: 'user-on' })
      await settle()

      expect(runsRow().props.checked).toBe(true)
      expect(runsRow().props.busy).toBeFalsy()
      expect(failureOf(runsRow())).toBeUndefined()
    })

    it('reads Turning off… and shows off while turning off', async () => {
      setSlice({ [KEY]: 'user-on' })
      const answer = deferred()
      mockApi.setRunsForMe.mockReturnValue(answer.promise)

      press(runsRow())
      await settle()

      expect(runsRow().props.checked).toBe(false)
      expect(runsRow().props.busyLabel).toBe(TURNING_OFF)

      // The backend pushes runsForMeChanged before it answers.
      setSlice({ [KEY]: 'user-off' })

      expect(runsRow().props.checked).toBe(false)
      expect(runsRow().props.busy).toBe(true)
      expect(runsRow().props.busyLabel).toBe(TURNING_OFF)

      answer.resolve({ [KEY]: 'user-off' })
      await settle()

      expect(runsRow().props.checked).toBe(false)
      expect(runsRow().props.busy).toBeFalsy()
    })

    it('snaps back with the failure when the write is rejected', async () => {
      mockApi.setRunsForMe.mockRejectedValue(new Error('disk full'))

      press(runsRow())
      await settle()

      expect(runsRow().props.checked).toBe(false)
      expect(failureOf(runsRow())?.message).toBe(RUNS_FAILED)
    })

    it('hands a timeout to the slice: no failure, not busy', async () => {
      mockApi.setRunsForMe.mockRejectedValue(
        'sidecar invoke timed out: setRunsForMe'
      )

      press(runsRow())
      await settle()

      expect(runsRow().props.checked).toBe(false)
      expect(runsRow().props.busy).toBeFalsy()
      expect(failureOf(runsRow())).toBeUndefined()
      expect(mockApi.logError).not.toHaveBeenCalled()
    })
  })
})
