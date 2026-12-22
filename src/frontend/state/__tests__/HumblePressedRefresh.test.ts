import { useHumblePressedRefresh } from '../HumblePressedRefresh'
import { useHumbleRefreshFailedNotice } from '../HumbleRefreshFailedNotice'

type Answer = { status: string }

const humbleSync = jest.fn<Promise<Answer>, []>()

const settle = async () => {
  for (let i = 0; i < 5; i++) await Promise.resolve()
}
const noticeSeq = () => useHumbleRefreshFailedNotice.getState().seq
const pending = () => useHumblePressedRefresh.getState().pending
const press = () => useHumblePressedRefresh.getState().press()

describe('useHumblePressedRefresh (98.5-35)', () => {
  const g = globalThis as unknown as { window?: { api?: unknown } }
  let savedWindow: typeof g.window

  beforeAll(() => {
    savedWindow = g.window
    g.window = { api: { humbleSync } }
  })
  afterAll(() => {
    g.window = savedWindow
  })
  beforeEach(() => {
    humbleSync.mockReset()
    useHumblePressedRefresh.setState({ pending: false })
    useHumbleRefreshFailedNotice.setState({ visible: false, seq: 0 })
  })

  it('starts not pending', () => {
    expect(pending()).toBe(false)
  })

  it('one press is pending until the sync answers, then clears with no notice for ok', async () => {
    let answer: (a: Answer) => void = () => undefined
    humbleSync.mockReturnValue(new Promise<Answer>((r) => (answer = r)))
    press()
    expect(pending()).toBe(true)
    expect(humbleSync).toHaveBeenCalledTimes(1)
    await settle()
    expect(pending()).toBe(true)
    answer({ status: 'ok' })
    await settle()
    expect(pending()).toBe(false)
    expect(noticeSeq()).toBe(0)
  })

  it('a second press while the first waits starts nothing and raises no second notice', async () => {
    let answer: (a: Answer) => void = () => undefined
    humbleSync.mockReturnValue(new Promise<Answer>((r) => (answer = r)))
    press()
    press()
    expect(humbleSync).toHaveBeenCalledTimes(1)
    answer({ status: 'failed' })
    await settle()
    expect(noticeSeq()).toBe(1)
    expect(pending()).toBe(false)
    // Once answered, the next press starts a sync again.
    humbleSync.mockResolvedValue({ status: 'failed' })
    press()
    await settle()
    expect(humbleSync).toHaveBeenCalledTimes(2)
    expect(noticeSeq()).toBe(2)
  })

  it.each(['failed', 'partial'])(
    '%s raises the notice and clears',
    async (status) => {
      humbleSync.mockResolvedValue({ status })
      press()
      await settle()
      expect(pending()).toBe(false)
      expect(noticeSeq()).toBe(1)
      expect(useHumbleRefreshFailedNotice.getState().visible).toBe(true)
    }
  )

  it('a rejected call ends the wait like a failed answer, handled', async () => {
    humbleSync.mockRejectedValue(new Error('channel closed'))
    press()
    await settle()
    expect(pending()).toBe(false)
    expect(noticeSeq()).toBe(1)
  })

  it('a call that throws before returning a promise ends the wait too', () => {
    humbleSync.mockImplementation(() => {
      throw new Error('no api')
    })
    press()
    expect(pending()).toBe(false)
    expect(noticeSeq()).toBe(1)
  })
})
