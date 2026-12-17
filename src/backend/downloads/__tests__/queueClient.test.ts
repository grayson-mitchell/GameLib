import { createTsQueueClient, type TsQueue } from '../queueClient'
import type { DMQueueElement } from 'common/types'

function fakeQueue(over: Partial<TsQueue> = {}) {
  return {
    addToQueue: jest.fn(() => Promise.resolve()),
    getQueueInformation: jest.fn<
      ReturnType<TsQueue['getQueueInformation']>,
      []
    >(() => ({ elements: [], finished: [], state: 'idle' })),
    isRunning: jest.fn(() => false),
    ...over
  }
}

const element = {
  params: { appName: 'game-1', runner: 'gog' }
} as unknown as DMQueueElement

describe('createTsQueueClient', () => {
  it('info() resolves what the queue answers', async () => {
    const answer = {
      elements: [element],
      finished: [],
      state: 'running' as const
    }
    const client = createTsQueueClient(
      fakeQueue({ getQueueInformation: () => answer })
    )
    await expect(client.info()).resolves.toBe(answer)
  })

  it('info() rejects when the queue read throws', async () => {
    const client = createTsQueueClient(
      fakeQueue({
        getQueueInformation: () => {
          throw new Error('unreadable')
        }
      })
    )
    await expect(client.info()).rejects.toThrow('unreadable')
  })

  it('enqueue() resolves only after addToQueue has resolved', async () => {
    let release: () => void = () => {}
    const addToQueue = jest.fn(
      () => new Promise<void>((resolve) => (release = resolve))
    )
    const client = createTsQueueClient(fakeQueue({ addToQueue }))

    let settled = false
    const pending = client.enqueue(element).then(() => {
      settled = true
    })
    await new Promise((resolve) => setImmediate(resolve))
    expect(addToQueue).toHaveBeenCalledWith(element)
    expect(settled).toBe(false)

    release()
    await pending
    expect(settled).toBe(true)
  })

  it('enqueue() rejects when addToQueue rejects', async () => {
    const client = createTsQueueClient(
      fakeQueue({ addToQueue: () => Promise.reject(new Error('full')) })
    )
    await expect(client.enqueue(element)).rejects.toThrow('full')
  })

  it.each([true, false])('isRunning() resolves %s', async (running) => {
    const client = createTsQueueClient(fakeQueue({ isRunning: () => running }))
    await expect(client.isRunning()).resolves.toBe(running)
  })

  it('markQuitting() resolves and touches nothing on the queue', async () => {
    const queue = fakeQueue()
    await expect(
      createTsQueueClient(queue).markQuitting()
    ).resolves.toBeUndefined()
    expect(queue.addToQueue).not.toHaveBeenCalled()
    expect(queue.getQueueInformation).not.toHaveBeenCalled()
    expect(queue.isRunning).not.toHaveBeenCalled()
  })
})
