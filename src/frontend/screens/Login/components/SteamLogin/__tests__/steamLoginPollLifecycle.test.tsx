/**
 * @jest-environment jsdom
 */
/**
 * Phase 79 review slice C2: the Steam sign-in window's poll lifecycle, driven through the real
 * component under jsdom with fake timers.
 *
 * - C2/WR-01: a credential or guard submit that resolves after the dialog closed, or after the user
 *   left the credentials step, must not start a credential poll (nothing would ever clear it).
 * - C2/WR-02: only a guard failure that leaves the flow waiting (`wrongCode`, `failed`) resumes the
 *   poll and keeps the code input; an `expired` flow, or a poll that reports `error`, sends the user
 *   back to the credentials form. This also replaces the old source gate
 *   `steamLoginGuardRetry.test.ts` (UAT 79-A item 7) with the behavioural case below.
 * - C2/WR-05: a QR poll still in flight when its flow is restarted must not redraw the dead flow's
 *   challenge over the new code; and (C1 handoff) the 110 s auto-refresh must not restart a flow the
 *   user already approved while its finalisation runs.
 *
 * Nothing is mocked. The real `Dialog` renders (the fake `window.api` supplies `gamepadAction`), the
 * real auth store is seeded with a `jest.fn` `steamLogin`, and the drawn code is identified by matching
 * the real QR svg against reference renders of each candidate challenge.
 */
import 'frontend/testUtils/jsdomNoticeEnv'

const mockSteamLogin = jest.fn()

import { act, cleanup, fireEvent, render, screen } from '@testing-library/react'
import QRCode from 'react-qr-code'
import SteamLogin, { SIGN_IN_ENDED_MESSAGE } from '../index'
import useAuthState from 'frontend/state/authState'
import { resetAllStores } from 'frontend/state/storeKit'
import { StoreEmbedSuppressionProvider } from 'frontend/components/UI/NavShell/StoreEmbedSuppressionContext'

const renderLogin = () =>
  render(
    <StoreEmbedSuppressionProvider>
      <SteamLogin dismiss={() => undefined} />
    </StoreEmbedSuppressionProvider>
  )

const QR_LABEL = 'Steam QR code for mobile login'
const CANDIDATES = ['qr-A', 'qr-A2', 'qr-B', 'qr-C']
const referenceMarkup = new Map<string, string>()
function referenceFor(value: string): string {
  const cached = referenceMarkup.get(value)
  if (cached !== undefined) return cached
  const ref = render(
    <QRCode value={value} size={200} fgColor="#000000" bgColor="#ffffff" />
  )
  const markup = ref.container.querySelector('svg')?.innerHTML ?? ''
  ref.unmount()
  referenceMarkup.set(value, markup)
  return markup
}

// Which challenge the user is shown: the real svg matched against references.
function drawn(): string | null {
  const svg = screen.queryByRole('img', { name: QR_LABEL })
  if (!svg) return null
  const markup = svg.innerHTML
  const match = CANDIDATES.find((v) => referenceFor(v) === markup)
  if (match === undefined) {
    throw new Error(`drawn QR matches no known challenge: ${markup}`)
  }
  return match
}

type Deferred<T> = { promise: Promise<T>; resolve: (v: T) => void }
function deferred<T>(): Deferred<T> {
  let resolve!: (v: T) => void
  const promise = new Promise<T>((r) => (resolve = r))
  return { promise, resolve }
}

type Poll = {
  status: 'done' | 'waiting' | 'error'
  username?: string
  approved?: true
}
type QrPoll = Poll & { challengeUrl?: string }

const api = {
  checkSteamInstalled: jest.fn(),
  steamStartQR: jest.fn(),
  steamPollQR: jest.fn(),
  steamPollCredential: jest.fn(),
  steamStartCredentials: jest.fn(),
  steamSubmitGuard: jest.fn(),
  getSteamUserInfo: jest.fn(),
  openExternalUrl: jest.fn(),
  gamepadAction: jest.fn()
}

// The component's poll interval. One synchronous step per act lets each poll
// reply land before the next tick. `advanceTimersByTimeAsync` waits a real
// millisecond or more per fired timer under jsdom, and MUI's FocusTrap fires
// every 50 ms.
const POLL_MS = 2000

async function advance(ms: number) {
  for (let left = ms; left > 0; left -= POLL_MS) {
    await act(async () => {
      jest.advanceTimersByTime(Math.min(left, POLL_MS))
      await Promise.resolve()
    })
  }
}

async function flush() {
  await act(async () => {
    await Promise.resolve()
    await Promise.resolve()
  })
}

beforeEach(() => {
  jest.useFakeTimers()
  Object.assign(window, { api })
  api.checkSteamInstalled.mockResolvedValue(true)
  api.steamStartQR.mockResolvedValue({ status: 'done', challengeUrl: 'qr-A' })
  api.steamPollQR.mockResolvedValue({ status: 'waiting' } as QrPoll)
  api.steamPollCredential.mockResolvedValue({ status: 'waiting' } as Poll)
  api.steamStartCredentials.mockResolvedValue({ status: 'guard_required' })
  api.getSteamUserInfo.mockResolvedValue({ username: 'gaben' })
  mockSteamLogin.mockResolvedValue('done')
  useAuthState.setState({ steamLogin: mockSteamLogin })
})

afterEach(() => {
  cleanup()
  resetAllStores()
  jest.useRealTimers()
})

type StartReply = {
  status: 'done' | 'guard_required' | 'error'
  canApprove?: boolean
  codeType?: 'email' | 'device'
}

async function mountAfterStart(reply: StartReply) {
  api.steamStartCredentials.mockResolvedValueOnce(reply)
  const view = renderLogin()
  await flush()
  fireEvent.click(screen.getByRole('tab', { name: 'Username & Password' }))
  fireEvent.change(screen.getByLabelText('Username'), {
    target: { value: 'gaben' }
  })
  fireEvent.change(screen.getByLabelText('Password'), {
    target: { value: 'hunter2' }
  })
  fireEvent.click(screen.getByRole('button', { name: 'Sign In to Steam' }))
  await flush()
  return view
}

async function mountOnGuardStep() {
  const view = await mountAfterStart({ status: 'guard_required' })
  fireEvent.change(
    screen.getByLabelText('Steam Guard code (letters or digits)'),
    {
      target: { value: 'ABCDE' }
    }
  )
  return view
}

describe('C2/WR-01: a submit that resolves after its attempt ended starts no poll', () => {
  it('a rejected guard code after the dialog closed does not leak a credential poll', async () => {
    const view = await mountOnGuardStep()
    const submit = deferred<{ status: 'done' | 'error'; reason?: string }>()
    api.steamSubmitGuard.mockReturnValueOnce(submit.promise)
    fireEvent.click(screen.getByRole('button', { name: 'Verify Code' }))
    await flush()

    view.unmount()
    submit.resolve({ status: 'error', reason: 'wrongCode' })
    await flush()
    api.steamPollCredential.mockClear()
    await advance(10_000)

    expect(api.steamPollCredential).not.toHaveBeenCalled()
  })

  it('a rejected guard code after switching to the QR tab does not start a credential poll', async () => {
    await mountOnGuardStep()
    const submit = deferred<{ status: 'done' | 'error'; reason?: string }>()
    api.steamSubmitGuard.mockReturnValueOnce(submit.promise)
    fireEvent.click(screen.getByRole('button', { name: 'Verify Code' }))
    await flush()

    fireEvent.click(screen.getByRole('tab', { name: 'QR Code' }))
    submit.resolve({ status: 'error', reason: 'wrongCode' })
    await flush()
    api.steamPollCredential.mockClear()
    await advance(10_000)

    expect(api.steamPollCredential).not.toHaveBeenCalled()
  })

  it('a guard_required start after the dialog closed does not start a credential poll', async () => {
    renderLogin()
    await flush()
    fireEvent.click(screen.getByRole('tab', { name: 'Username & Password' }))
    fireEvent.change(screen.getByLabelText('Username'), {
      target: { value: 'gaben' }
    })
    fireEvent.change(screen.getByLabelText('Password'), {
      target: { value: 'hunter2' }
    })
    const start = deferred<{ status: 'guard_required' }>()
    api.steamStartCredentials.mockReturnValueOnce(start.promise)
    fireEvent.click(screen.getByRole('button', { name: 'Sign In to Steam' }))
    await flush()

    cleanup()
    start.resolve({ status: 'guard_required' })
    await flush()
    await advance(10_000)

    expect(api.steamPollCredential).not.toHaveBeenCalled()
  })

  it('a rejected guard code while the dialog stays open still resumes the poll (UAT 79-A item 7)', async () => {
    await mountOnGuardStep()
    api.steamSubmitGuard.mockResolvedValueOnce({
      status: 'error',
      reason: 'wrongCode'
    })
    fireEvent.click(screen.getByRole('button', { name: 'Verify Code' }))
    await flush()
    api.steamPollCredential.mockClear()
    await advance(2_000)

    expect(api.steamPollCredential).toHaveBeenCalledTimes(1)
  })

  it('overlapping credential ticks that both see the username sign in once', async () => {
    await mountOnGuardStep()
    const first = deferred<Poll>()
    const second = deferred<Poll>()
    api.steamPollCredential
      .mockReturnValueOnce(first.promise)
      .mockReturnValueOnce(second.promise)
    await advance(4_000)
    expect(api.steamPollCredential).toHaveBeenCalledTimes(2)

    first.resolve({ status: 'done', username: 'gaben' })
    second.resolve({ status: 'done', username: 'gaben' })
    await flush()
    await flush()

    expect(mockSteamLogin).toHaveBeenCalledTimes(1)
  })
})

describe('C2/WR-02: a guard failure retries only while the flow is alive', () => {
  async function submitWith(result: { status: 'error'; reason: string }) {
    await mountOnGuardStep()
    api.steamSubmitGuard.mockResolvedValueOnce(result)
    fireEvent.click(screen.getByRole('button', { name: 'Verify Code' }))
    await flush()
    api.steamPollCredential.mockClear()
  }

  it('a wrong code keeps the code input, says so and resumes the poll', async () => {
    await submitWith({ status: 'error', reason: 'wrongCode' })
    expect(screen.getByRole('alert').textContent).toMatch(/Incorrect code/)
    expect(
      screen.getByLabelText('Steam Guard code (letters or digits)')
    ).toBeTruthy()
    await advance(2_000)
    expect(api.steamPollCredential).toHaveBeenCalledTimes(1)
  })

  it('a failed submit keeps the code input without calling the code wrong', async () => {
    await submitWith({ status: 'error', reason: 'failed' })
    expect(screen.getByRole('alert').textContent).not.toMatch(/Incorrect code/)
    expect(
      screen.getByLabelText('Steam Guard code (letters or digits)')
    ).toBeTruthy()
    await advance(2_000)
    expect(api.steamPollCredential).toHaveBeenCalledTimes(1)
  })

  it('an expired flow returns to the credentials form and stops polling', async () => {
    await submitWith({ status: 'error', reason: 'expired' })
    expect(screen.getByRole('alert').textContent).toBe(SIGN_IN_ENDED_MESSAGE)
    expect(
      screen.queryByLabelText('Steam Guard code (letters or digits)')
    ).toBeNull()
    expect(screen.getByLabelText('Username')).toBeTruthy()
    await advance(10_000)
    expect(api.steamPollCredential).not.toHaveBeenCalled()
  })

  it('a poll that reports error returns to the credentials form', async () => {
    await mountOnGuardStep()
    api.steamPollCredential.mockResolvedValueOnce({ status: 'error' })
    await advance(2_000)
    expect(screen.getByRole('alert').textContent).toBe(SIGN_IN_ENDED_MESSAGE)
    expect(
      screen.queryByLabelText('Steam Guard code (letters or digits)')
    ).toBeNull()
    api.steamPollCredential.mockClear()
    await advance(10_000)
    expect(api.steamPollCredential).not.toHaveBeenCalled()
  })
})

describe('C2/WR-05: QR flow restarts', () => {
  async function mountOnQr() {
    renderLogin()
    await flush()
    await flush()
    expect(drawn()).toBe('qr-A')
  }

  it('a poll in flight across the 110 s auto-refresh does not redraw the dead challenge', async () => {
    await mountOnQr()
    const stale = deferred<QrPoll>()
    await advance(108_000)
    // The tick at 110 000 ms is still waiting for the backend when the refresh, due at the same
    // instant, restarts the flow.
    api.steamPollQR.mockReturnValueOnce(stale.promise)
    api.steamStartQR.mockResolvedValueOnce({
      status: 'done',
      challengeUrl: 'qr-B'
    })
    await advance(2_000)
    await flush()
    expect(api.steamStartQR).toHaveBeenCalledTimes(2)
    expect(drawn()).toBe('qr-B')

    // The old flow's backend slot rotated before it was dropped: the stale reply carries that code.
    stale.resolve({ status: 'waiting', challengeUrl: 'qr-A2' })
    await flush()
    expect(drawn()).toBe('qr-B')
  })

  it('an approved flow is not restarted by the auto-refresh while finalisation runs', async () => {
    await mountOnQr()
    await advance(100_000)
    api.steamPollQR.mockResolvedValue({
      status: 'waiting',
      approved: true
    } as QrPoll)
    await advance(2_000)
    expect(screen.getByText('QR scanned. Completing sign-in...')).toBeTruthy()

    await advance(20_000) // past the 110 s refresh deadline
    expect(api.steamStartQR).toHaveBeenCalledTimes(1)

    api.steamPollQR.mockResolvedValue({ status: 'done', username: 'gaben' })
    await advance(2_000)
    await flush()
    expect(mockSteamLogin).toHaveBeenCalledWith({
      status: 'done',
      username: 'gaben'
    })
  })

  it('a sign-in that fails after the approval starts a fresh code and never signs in', async () => {
    await mountOnQr()
    api.steamPollQR.mockResolvedValue({
      status: 'waiting',
      approved: true
    } as QrPoll)
    await advance(2_000)
    expect(screen.getByText('QR scanned. Completing sign-in...')).toBeTruthy()

    // The finalise failed (a token the store would not keep): the flow is over.
    api.steamStartQR.mockResolvedValueOnce({
      status: 'done',
      challengeUrl: 'qr-B'
    })
    api.steamPollQR.mockResolvedValue({ status: 'error' } as QrPoll)
    await advance(2_000)
    await flush()
    expect(api.steamStartQR).toHaveBeenCalledTimes(2)
    expect(drawn()).toBe('qr-B')
    expect(screen.queryByText('QR scanned. Completing sign-in...')).toBeNull()
    expect(mockSteamLogin).not.toHaveBeenCalled()
  })

  it('overlapping QR ticks that both see the username sign in once', async () => {
    await mountOnQr()
    const first = deferred<QrPoll>()
    const second = deferred<QrPoll>()
    api.steamPollQR
      .mockReturnValueOnce(first.promise)
      .mockReturnValueOnce(second.promise)
    await advance(4_000)
    first.resolve({ status: 'done', username: 'gaben' })
    second.resolve({ status: 'done', username: 'gaben' })
    await flush()
    await flush()
    expect(mockSteamLogin).toHaveBeenCalledTimes(1)
  })

  it('a QR start that resolves after switching to the credentials tab starts no QR poll', async () => {
    await mountOnQr()
    const start = deferred<{ status: 'done'; challengeUrl: string }>()
    api.steamStartQR.mockReturnValueOnce(start.promise)
    await advance(110_000) // the auto-refresh starts a new flow
    fireEvent.click(screen.getByRole('tab', { name: 'Username & Password' }))
    start.resolve({ status: 'done', challengeUrl: 'qr-B' })
    await flush()
    api.steamPollQR.mockClear()
    await advance(10_000)
    expect(api.steamPollQR).not.toHaveBeenCalled()
  })
})

describe('QR -> credentials -> QR tab round-trip', () => {
  const toTab = (name: 'QR Code' | 'Username & Password') =>
    fireEvent.click(screen.getByRole('tab', { name }))

  async function mountOnQr() {
    renderLogin()
    await flush()
    await flush()
    expect(drawn()).toBe('qr-A')
  }

  it('returning to the QR tab starts a fresh flow, draws its code and polls it', async () => {
    await mountOnQr()
    api.steamStartQR.mockResolvedValueOnce({
      status: 'done',
      challengeUrl: 'qr-B'
    })
    toTab('Username & Password')
    toTab('QR Code')
    await flush()
    await flush()

    expect(api.steamStartQR).toHaveBeenCalledTimes(2)
    expect(drawn()).toBe('qr-B')

    // The new flow is live: it is polled, and its approval signs in.
    api.steamPollQR.mockClear()
    api.steamPollQR.mockResolvedValue({ status: 'done', username: 'gaben' })
    await advance(2_000)
    await flush()
    expect(api.steamPollQR).toHaveBeenCalled()
    expect(mockSteamLogin).toHaveBeenCalledWith({
      status: 'done',
      username: 'gaben'
    })
  })

  it('returning to the QR tab from the Steam Guard step starts a fresh flow', async () => {
    await mountOnGuardStep()
    api.steamStartQR.mockResolvedValueOnce({
      status: 'done',
      challengeUrl: 'qr-B'
    })
    toTab('QR Code')
    await flush()
    await flush()

    expect(api.steamStartQR).toHaveBeenCalledTimes(2)
    expect(drawn()).toBe('qr-B')
  })

  it('a start from before the round-trip cannot draw over the fresh flow', async () => {
    await mountOnQr()
    const stale = deferred<{ status: 'done'; challengeUrl: string }>()
    api.steamStartQR
      .mockReturnValueOnce(stale.promise)
      .mockResolvedValueOnce({ status: 'done', challengeUrl: 'qr-C' })
    await advance(110_000) // the auto-refresh starts flow B; its start is still in flight
    toTab('Username & Password')
    toTab('QR Code')
    await flush()
    await flush()
    expect(drawn()).toBe('qr-C')

    stale.resolve({ status: 'done', challengeUrl: 'qr-B' })
    await flush()
    expect(drawn()).toBe('qr-C')
  })
})

describe('credentials approval does not flip back to the credentials form', () => {
  it('stays on the approved state while finalisation runs, then signs in once', async () => {
    await mountOnGuardStep()
    api.steamPollCredential.mockResolvedValueOnce({
      status: 'waiting',
      approved: true
    } as Poll)
    await advance(2_000)

    expect(screen.queryByLabelText('Username')).toBeNull()
    expect(screen.queryByLabelText('Password')).toBeNull()
    expect(
      screen.queryByLabelText('Steam Guard code (letters or digits)')
    ).toBeNull()
    expect(screen.getByText('Approved. Completing sign-in...')).toBeTruthy()
    expect(screen.queryByText(/QR scanned/)).toBeNull()

    api.steamPollCredential.mockResolvedValueOnce({
      status: 'done',
      username: 'gaben'
    } as Poll)
    await advance(2_000)
    await flush()
    expect(mockSteamLogin).toHaveBeenCalledTimes(1)
    expect(mockSteamLogin).toHaveBeenCalledWith({
      status: 'done',
      username: 'gaben'
    })
    expect(screen.queryByLabelText('Username')).toBeNull()
  })

  it('a sign-in that fails after the approval returns to the form and never signs in', async () => {
    await mountOnGuardStep()
    api.steamPollCredential.mockResolvedValueOnce({
      status: 'waiting',
      approved: true
    } as Poll)
    await advance(2_000)
    expect(screen.getByText('Approved. Completing sign-in...')).toBeTruthy()

    api.steamPollCredential.mockResolvedValueOnce({ status: 'error' } as Poll)
    await advance(2_000)
    expect(screen.getByRole('alert').textContent).toBe(SIGN_IN_ENDED_MESSAGE)
    expect(screen.getByLabelText('Username')).toBeTruthy()
    expect(screen.queryByText('Approved. Completing sign-in...')).toBeNull()
    expect(mockSteamLogin).not.toHaveBeenCalled()
  })
})

describe('approval-first Steam Guard', () => {
  const CODE = 'Steam Guard code (letters or digits)'

  it('approve + device code leads with approval, then reveals the code form on request', async () => {
    await mountAfterStart({
      status: 'guard_required',
      canApprove: true,
      codeType: 'device'
    })
    expect(
      screen.getByText('Approve this sign-in in the Steam Mobile app.')
    ).toBeTruthy()
    expect(screen.queryByLabelText(CODE)).toBeNull()

    api.steamPollCredential.mockClear()
    await advance(2_000)
    expect(api.steamPollCredential).toHaveBeenCalledTimes(1)

    fireEvent.click(
      screen.getByRole('button', { name: 'Enter a code instead' })
    )
    expect(screen.getByLabelText(CODE)).toBeTruthy()
    expect(
      screen.getByText('Enter the code from your Steam Mobile app.')
    ).toBeTruthy()
    api.steamPollCredential.mockClear()
    await advance(2_000)
    expect(api.steamPollCredential).toHaveBeenCalledTimes(1)
  })

  it('approve only shows no code option, and Back to Credentials stops the poll', async () => {
    await mountAfterStart({ status: 'guard_required', canApprove: true })
    expect(
      screen.getByText('Approve this sign-in in the Steam Mobile app.')
    ).toBeTruthy()
    expect(
      screen.queryByRole('button', { name: 'Enter a code instead' })
    ).toBeNull()
    expect(screen.queryByLabelText(CODE)).toBeNull()

    fireEvent.click(screen.getByRole('button', { name: 'Back to Credentials' }))
    expect(screen.getByLabelText('Username')).toBeTruthy()
    api.steamPollCredential.mockClear()
    await advance(10_000)
    expect(api.steamPollCredential).not.toHaveBeenCalled()
  })

  it('email code only shows the email copy and no approval', async () => {
    await mountAfterStart({
      status: 'guard_required',
      canApprove: false,
      codeType: 'email'
    })
    expect(screen.getByLabelText(CODE)).toBeTruthy()
    expect(
      screen.getByText('Check your email for a Steam Guard code.')
    ).toBeTruthy()
    expect(screen.queryByText(/Approve this sign-in/)).toBeNull()
    expect(
      screen.queryByRole('button', { name: 'Enter a code instead' })
    ).toBeNull()
  })

  it('device code only shows the Mobile app copy', async () => {
    await mountAfterStart({
      status: 'guard_required',
      canApprove: false,
      codeType: 'device'
    })
    expect(screen.getByLabelText(CODE)).toBeTruthy()
    expect(
      screen.getByText('Enter the code from your Steam Mobile app.')
    ).toBeTruthy()
    expect(screen.queryByText(/Approve this sign-in/)).toBeNull()
  })

  it('approving from the approval view shows the approved state', async () => {
    await mountAfterStart({ status: 'guard_required', canApprove: true })
    api.steamPollCredential.mockResolvedValueOnce({
      status: 'waiting',
      approved: true
    } as Poll)
    await advance(2_000)
    expect(screen.getByText('Approved. Completing sign-in...')).toBeTruthy()
    expect(screen.queryByLabelText('Username')).toBeNull()
  })
})

describe('QR reference markup', () => {
  it('is pairwise distinct across candidates, so drawn() can never match vacuously', () => {
    const markups = CANDIDATES.map(referenceFor)
    expect(markups.every((m) => m.length > 0)).toBe(true)
    expect(new Set(markups).size).toBe(CANDIDATES.length)
  })
})
