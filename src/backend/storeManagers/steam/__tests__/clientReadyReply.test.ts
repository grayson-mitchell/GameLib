import { readClientReady } from '../clientReadyReply'

// The normalizer of the install-time native-client gate's reply
// (`steamsvc_ensure_client_ready`). Quick 261204-vzf gave a non-numeric appId
// its own status, `invalid-app-id`; the normalizer must keep it rather than
// fold it back into `needs-install`, the word a status-only reader defers on.
const UNUSABLE = {
  status: 'needs-install',
  ready: false,
  error: 'The Steam client check returned an unusable reply'
}

describe('readClientReady', () => {
  it('keeps an invalid-app-id reply and its error text (261204-vzf)', async () => {
    const reply = {
      status: 'invalid-app-id',
      ready: false,
      error: 'Invalid appId: "abc"'
    }
    await expect(readClientReady(Promise.resolve(reply))).resolves.toEqual(
      reply
    )
  })

  it('keeps an invalid-app-id reply with no error, adding none (261204-vzf)', async () => {
    const result = await readClientReady(
      Promise.resolve({ status: 'invalid-app-id', ready: false })
    )
    expect(result).toEqual({ status: 'invalid-app-id', ready: false })
    expect(result).not.toHaveProperty('error')
  })

  it('keeps a needs-install reply unchanged', async () => {
    await expect(
      readClientReady(
        Promise.resolve({ status: 'needs-install', ready: false })
      )
    ).resolves.toEqual({ status: 'needs-install', ready: false })
  })

  it('keeps a needs-launch reply unchanged', async () => {
    await expect(
      readClientReady(Promise.resolve({ status: 'needs-launch', ready: false }))
    ).resolves.toEqual({ status: 'needs-launch', ready: false })
  })

  it('answers ready for a ready reply', async () => {
    await expect(
      readClientReady(Promise.resolve({ status: 'ready', ready: true }))
    ).resolves.toEqual({ status: 'ready', ready: true })
  })

  it('folds an unknown status word into a needs-install refusal carrying an error', async () => {
    await expect(
      readClientReady(Promise.resolve({ status: 'bogus', ready: false }))
    ).resolves.toEqual(UNUSABLE)
  })

  it('answers a rejected reply with the same refusal, never rejecting', async () => {
    await expect(
      readClientReady(Promise.reject(new Error('x')))
    ).resolves.toEqual(UNUSABLE)
  })
})
