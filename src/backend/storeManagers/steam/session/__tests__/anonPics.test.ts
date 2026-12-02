/**
 * The anonymous PICS view (Phase 90, 90-16, P-01): one lazily built view over `steamcm_anon_product_info`, and the
 * public-only entry predicate that moved here from `anonymousClient.ts`.
 */
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import * as logger from 'backend/logger'
import { createAnonymousPicsSource, isPublicOnlyEntry } from '../anonPics'

const WIRE = {
  ok: true,
  result: { apps: { 480: { appinfo: {} } }, unknownApps: [] }
}

beforeEach(() => {
  jest.spyOn(logger, 'logDebug').mockImplementation(() => undefined)
})

afterEach(() => {
  jest.restoreAllMocks()
})

describe('createAnonymousPicsSource', () => {
  it('builds nothing at creation, and one view for every get', async () => {
    const requestRustInvoke = jest.fn()
    const source = createAnonymousPicsSource({
      requestRustInvoke:
        requestRustInvoke as RustInvokeDeps['requestRustInvoke']
    })
    expect(requestRustInvoke).not.toHaveBeenCalled()
    const a = await source.get('a')
    const b = await source.get('b')
    expect(a).not.toBeNull()
    expect(b).toBe(a)
    expect(requestRustInvoke).not.toHaveBeenCalled()
  })

  it('getProductInfo is one steamcm_anon_product_info call carrying no lease, and resolves the unwrapped result', async () => {
    const requestRustInvoke = jest.fn().mockResolvedValue(WIRE)
    const source = createAnonymousPicsSource({
      requestRustInvoke:
        requestRustInvoke as RustInvokeDeps['requestRustInvoke']
    })
    const view = await source.get('reason')
    await expect(view?.getProductInfo([480], [], true)).resolves.toEqual(
      WIRE.result
    )
    expect(requestRustInvoke).toHaveBeenCalledTimes(1)
    expect(requestRustInvoke).toHaveBeenCalledWith(
      'steamcm_anon_product_info',
      [{ apps: [480], packages: [], inclTokens: true }]
    )
  })

  it('a failed op rejects with the kind named, not the args', async () => {
    const requestRustInvoke = jest
      .fn()
      .mockResolvedValue({ ok: false, kind: 'timeout' })
    const source = createAnonymousPicsSource({
      requestRustInvoke:
        requestRustInvoke as RustInvokeDeps['requestRustInvoke']
    })
    const view = await source.get('reason')
    await expect(view?.getProductInfo([480], [])).rejects.toThrow(/timeout/)
  })
})

describe('isPublicOnlyEntry', () => {
  it('is true for a withheld token half and for a public_only appinfo flag', () => {
    expect(isPublicOnlyEntry({ missingToken: true })).toBe(true)
    for (const flag of [true, 1, '1']) {
      expect(isPublicOnlyEntry({ appinfo: { public_only: flag } })).toBe(true)
    }
  })

  it('is false for a full entry and for anything that is not an object', () => {
    expect(isPublicOnlyEntry({ appinfo: { public_only: false } })).toBe(false)
    expect(isPublicOnlyEntry({ appinfo: {} })).toBe(false)
    for (const v of [null, undefined, 'x', 3]) {
      expect(isPublicOnlyEntry(v)).toBe(false)
    }
  })
})
