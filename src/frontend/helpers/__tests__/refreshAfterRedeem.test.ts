/**
 * @jest-environment jsdom
 */
import useLibraryState from '../../state/libraryState'
import { refreshLibraryAfterRedeem } from '../refreshAfterRedeem'

jest.mock('../../state/libraryState', () => ({
  __esModule: true,
  default: { getState: jest.fn() }
}))

describe('refreshLibraryAfterRedeem', () => {
  const refreshLibrary = jest.fn()
  let steamLibrary: unknown[]

  beforeEach(() => {
    jest.useFakeTimers()
    steamLibrary = []
    refreshLibrary.mockReset().mockResolvedValue(undefined)
    jest
      .spyOn(useLibraryState, 'getState')
      .mockImplementation(() => ({ steamLibrary, refreshLibrary }) as never)
  })
  afterEach(() => {
    jest.useRealTimers()
  })

  it('stops retrying once the Steam library has grown', async () => {
    refreshLibrary
      .mockResolvedValueOnce(undefined)
      .mockImplementationOnce(() => {
        steamLibrary = [{}]
        return Promise.resolve()
      })
    await refreshLibraryAfterRedeem([10, 10, 10])
    await jest.advanceTimersByTimeAsync(100)
    expect(refreshLibrary).toHaveBeenCalledTimes(2)
    expect(refreshLibrary).toHaveBeenCalledWith({
      library: 'steam',
      origin: 'redeem-steam-key'
    })
  })

  it('gives up after the bounded retries when nothing is added', async () => {
    await refreshLibraryAfterRedeem([10, 10])
    await jest.advanceTimersByTimeAsync(100)
    expect(refreshLibrary).toHaveBeenCalledTimes(3)
  })
})
