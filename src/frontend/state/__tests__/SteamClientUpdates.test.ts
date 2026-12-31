/**
 * @jest-environment jsdom
 */
/**
 * The store of the updates the Steam client runs by itself (quick 261231-gjo): written only by the
 * `steamClientUpdates` push, and the update badge of a finished one goes with it.
 */
import 'frontend/testUtils/jsdomNoticeEnv'
import type { IpcRendererEvent } from 'common/types/hostTypes'
import type { SteamClientUpdatesPayload } from 'common/types/steam'
import {
  handleSteamClientUpdatesSignal,
  useSteamClientUpdates
} from '../SteamClientUpdates'
import { resetAllStores } from '../storeKit'
import useLibraryState from '../libraryState'

const send = (payload: unknown) =>
  handleSteamClientUpdatesSignal(
    {} as IpcRendererEvent,
    payload as SteamClientUpdatesPayload
  )
const stored = () => useSteamClientUpdates.getState().updates
const badges = () => useLibraryState.getState().gameUpdates

const refreshLibrary = jest.fn()

const row = { appName: '43160', percent: 40, bytes: '1 GiB' }
const other = { appName: '238320', percent: 0 }

beforeEach(() => {
  ;(window as unknown as { api: unknown }).api = {
    logError: () => undefined,
    logInfo: () => undefined,
    storeNew: () => undefined,
    storeHas: () => false,
    storeGet: (_store: string, _key: string, dflt?: unknown) => dflt,
    storeSet: () => undefined,
    refreshLibrary
  }
  window.localStorage.clear()
  useSteamClientUpdates.setState({ updates: [] })
})

afterEach(() => resetAllStores())

describe('handleSteamClientUpdatesSignal', () => {
  it('replaces the list with each snapshot and clears it with an empty one', () => {
    send({ updates: [row, other], finished: [] })
    expect(stored()).toEqual([row, other])

    send({ updates: [{ ...other, percent: 7 }], finished: [] })
    expect(stored()).toEqual([{ ...other, percent: 7 }])

    send({ updates: [], finished: [] })
    expect(stored()).toEqual([])
  })

  it('takes the update badge of each finished app and no other, with no library refresh', () => {
    useLibraryState.setState({ gameUpdates: ['43160', '238320', '41900'] })

    send({ updates: [], finished: ['43160', '238320'] })

    expect(badges()).toEqual(['41900'])
    expect(refreshLibrary).not.toHaveBeenCalled()
  })

  it.each([
    ['nothing', undefined],
    ['null', null],
    ['a string', 'x'],
    ['no updates list', { finished: ['43160'] }],
    ['no finished list', { updates: [] }],
    ['updates that is no list', { updates: {}, finished: ['43160'] }],
    ['finished that is no list', { updates: [], finished: '43160' }]
  ])('changes nothing for %s', (_name, payload) => {
    send({ updates: [row], finished: [] })
    useLibraryState.setState({ gameUpdates: ['43160'] })

    send(payload)

    expect(stored()).toEqual([row])
    expect(badges()).toEqual(['43160'])
  })

  it('leaves out a wrong entry and keeps the others', () => {
    send({
      updates: [
        null,
        { appName: 'abc', percent: 1 },
        { appName: '12345678901', percent: 1 },
        { appName: 5, percent: 1 },
        { appName: '1', percent: '2' },
        { appName: '2', percent: Number.NaN },
        row
      ],
      finished: []
    })

    expect(stored()).toEqual([row])
  })
})
