/** 79-22: depot host handlers (CF-06 no tokens; typed CM failures to the crate). */
jest.mock('backend/logger', () => ({
  logWarning: jest.fn(),
  logError: jest.fn(),
  logInfo: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: new Proxy({}, { get: (_t, p) => String(p) })
}))

import { createTestAppRuntime } from 'backend/testUtils/testAppRuntime'
import { createTestHostServices } from '../../testUtils/testHostServices'
import { defined } from 'backend/testUtils/indexed'
import { logWarning } from 'backend/logger'
import { registerDepotHostFlows } from '../depotHostRegistration'
import { createIpcRegistry } from '../ipcRegistry'
import { createDepotJobRegistry } from '../../storeManagers/steam/depotRust/jobRegistry'
import { requestCodeRefresher } from '../../storeManagers/steam/depotRust/install'
import type { SteamCmClient } from '../../storeManagers/steam/session/leaseClient'

const ipc = createIpcRegistry()
const depotJobs = createDepotJobRegistry({
  ...createTestHostServices(),
  appRuntime: createTestAppRuntime()
})
beforeAll(() => {
  registerDepotHostFlows({ ipc, depotJobs })
})
beforeEach(() => jest.clearAllMocks())

const invoke = async (channel: string, payload: unknown): Promise<unknown> =>
  await defined(ipc.getHandler(channel), channel)({}, payload)

function registerJob(
  getManifestRequestCode: SteamCmClient['getManifestRequestCode']
) {
  const client = { getManifestRequestCode } as unknown as SteamCmClient
  const dispose = depotJobs.registerActiveDepotJob('job1', {
    appId: '480',
    refreshRequestCode: requestCodeRefresher(client, new Map(), '480'),
    onEvent: jest.fn()
  })
  return { dispose }
}

const codeReq = { jobId: 'job1', appId: '480', depotId: '481', manifestId: '9' }

function cmError(kind: string, eresult?: number) {
  return Object.assign(new Error(`steamcm failed: ${kind}`), {
    steamcmKind: kind,
    ...(eresult === undefined ? {} : { eresult })
  })
}

describe('cm=rust depot host handlers', () => {
  it('depotCdnToken answers ""', async () => {
    const { dispose } = registerJob(jest.fn())
    expect(
      await invoke('depotCdnToken', {
        jobId: 'job1',
        appId: '480',
        depotId: '481',
        host: 'cdn.example',
        force: true
      })
    ).toBe('')
    expect(logWarning).not.toHaveBeenCalled()
    dispose()
  })

  it('replies the decimal string from the lease client', async () => {
    const get = jest.fn(() => Promise.resolve({ requestCode: '12345' }))
    const { dispose } = registerJob(get)
    expect(await invoke('depotManifestRequestCode', codeReq)).toBe('12345')
    expect(get).toHaveBeenCalledWith(480, 481, '9', 'public')
    dispose()
  })

  it('replies null when Steam gave no code', async () => {
    const { dispose } = registerJob(() => Promise.resolve({ requestCode: '0' }))
    expect(await invoke('depotManifestRequestCode', codeReq)).toBeNull()
    dispose()
  })

  it('maps eresult 40 to {eresult: 40}', async () => {
    const { dispose } = registerJob(() =>
      Promise.reject(cmError('eresult', 40))
    )
    expect(await invoke('depotManifestRequestCode', codeReq)).toEqual({
      eresult: 40
    })
    dispose()
  })

  it.each(['timeout', 'network'])(
    'maps steamcmKind %s to {unavailable}',
    async (kind) => {
      const { dispose } = registerJob(() => Promise.reject(cmError(kind)))
      expect(await invoke('depotManifestRequestCode', codeReq)).toEqual({
        unavailable: kind
      })
      dispose()
    }
  )

  it('maps steamcmKind leaseUnknown (signed out) to the crate not_signed_in reason (C2/WR-03)', async () => {
    const { dispose } = registerJob(() =>
      Promise.reject(cmError('leaseUnknown'))
    )
    expect(await invoke('depotManifestRequestCode', codeReq)).toEqual({
      unavailable: 'not_signed_in'
    })
    dispose()
  })

  it('logs channel, jobId and error name only', async () => {
    const { dispose } = registerJob(() => Promise.reject(cmError('timeout')))
    await invoke('depotManifestRequestCode', codeReq)
    const line = String((logWarning as jest.Mock).mock.calls[0]?.[0])
    expect(line).toBe('depotManifestRequestCode failed for job job1 (Error)')
    dispose()
  })
})
