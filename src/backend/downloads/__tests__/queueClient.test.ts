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

  it.each([true, false])('isRunning() resolves %s', async (running) => {
    const { queue, requestRustInvoke } = client(() => Promise.resolve(running))
    await expect(queue.isRunning()).resolves.toBe(running)
    expect(requestRustInvoke).toHaveBeenCalledWith('downloads_is_running', [])
  })

  it('isRunning() rejects an answer that is not a boolean', async () => {
    const { queue } = client(() => Promise.resolve('yes'))
    await expect(queue.isRunning()).rejects.toThrow('unexpected answer shape')
  })

  it('markQuitting() calls downloads_mark_quitting with no argument', async () => {
    const { queue, requestRustInvoke } = client(() => Promise.resolve(null))
    await expect(queue.markQuitting()).resolves.toBeUndefined()
    expect(requestRustInvoke).toHaveBeenCalledWith(
      'downloads_mark_quitting',
      []
    )
  })

  it('markQuitting() rejects when the op rejects', async () => {
    const { queue } = client(() =>
      Promise.reject(new Error('downloads_mark_quitting:not-ready'))
    )
    await expect(queue.markQuitting()).rejects.toThrow('not-ready')
  })
})
