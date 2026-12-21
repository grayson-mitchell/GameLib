import { createRustQueueClient } from '../queueClient'
import type { RequestRustInvoke } from 'backend/host'
import type { DMQueueElement } from 'common/types'

function client(answer: () => Promise<unknown>) {
  const requestRustInvoke = jest.fn(answer)
  return {
    requestRustInvoke,
    queue: createRustQueueClient({
      requestRustInvoke: requestRustInvoke as unknown as RequestRustInvoke
    })
  }
}

const element = {
  params: { appName: 'game-1', runner: 'gog' }
} as unknown as DMQueueElement

describe('createRustQueueClient', () => {
  it('enqueue() sends the element as the one argument of downloads_enqueue', async () => {
    const { queue, requestRustInvoke } = client(() => Promise.resolve(null))
    await expect(queue.enqueue(element)).resolves.toBeUndefined()
    expect(requestRustInvoke).toHaveBeenCalledWith('downloads_enqueue', [
      element
    ])
  })

  it('enqueue() resolves only after the op has answered', async () => {
    let release: (value: unknown) => void = () => {}
    const { queue } = client(
      () => new Promise<unknown>((resolve) => (release = resolve))
    )
    let settled = false
    const pending = queue.enqueue(element).then(() => {
      settled = true
    })
    await new Promise((resolve) => setImmediate(resolve))
    expect(settled).toBe(false)

    release(null)
    await pending
    expect(settled).toBe(true)
  })

  it('enqueue() rejects when the op rejects', async () => {
    const { queue } = client(() =>
      Promise.reject(new Error('downloads_enqueue:busy'))
    )
    await expect(queue.enqueue(element)).rejects.toThrow(
      'downloads_enqueue:busy'
    )
  })

  it('info() resolves what downloads_info answers', async () => {
    const answer = { elements: [element], finished: [], state: 'running' }
    const { queue, requestRustInvoke } = client(() => Promise.resolve(answer))
    await expect(queue.info()).resolves.toEqual(answer)
    expect(requestRustInvoke).toHaveBeenCalledWith('downloads_info', [])
  })

  it.each([
    null,
    'idle',
    { elements: [], finished: [] },
    { elements: [], finished: [], state: 'stopped' },
    { elements: {}, finished: [], state: 'idle' }
  ])('info() rejects the answer %p', async (answer) => {
    const { queue } = client(() => Promise.resolve(answer))
    await expect(queue.info()).rejects.toThrow('unexpected answer shape')
  })
})
