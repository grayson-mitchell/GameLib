// Phase 84 plan 04: the per-target LogWriter facade. It writes no file; every assertion is on the
// frames the process-wide forwarder hands to a captured transport.

import { LOG_FLUSH_TIMEOUT_MS } from '../forwarder'

import type {
  LogFrame,
  LogFrameBatch,
  LogFrameTarget
} from 'common/types/sidecarTransport'

type LoggerIndex = typeof import('../index')
type TargetWriterModule = typeof import('../targetWriter')

interface Loaded {
  index: LoggerIndex
  LogWriter: TargetWriterModule['default']
  frames: LogFrame[]
}

/** Loads a fresh module graph; `targetWriterFirst` requires the facade before `index.ts`. */
function load(targetWriterFirst = false): Loaded {
  let index: LoggerIndex | undefined
  let mod: TargetWriterModule | undefined
  jest.isolateModules(() => {
    /* eslint-disable @typescript-eslint/no-require-imports */
    if (targetWriterFirst) {
      mod = require('../targetWriter') as TargetWriterModule
      index = require('../index') as LoggerIndex
    } else {
      index = require('../index') as LoggerIndex
      mod = require('../targetWriter') as TargetWriterModule
    }
    /* eslint-enable @typescript-eslint/no-require-imports */
  })
  if (!index || !mod) throw new Error('modules did not load')
  const frames: LogFrame[] = []
  index.bindLogTransport({
    send(frame, onWritten) {
      frames.push(frame)
      onWritten()
      return true
    },
    onReady() {
      // Never backed up.
    }
  })
  return { index, LogWriter: mod.default, frames }
}

const GAME: LogFrameTarget = {
  kind: 'game',
  appName: '480',
  runner: 'steam',
  type: 'launch'
}

function batchesFor(frames: LogFrame[], kind: string): LogFrameBatch[] {
  return frames.flatMap((f) => f.batch).filter((b) => b.target.kind === kind)
}

describe('LogWriter facade over the forwarder', () => {
  it('a disabled writer sends nothing', async () => {
    const { index, LogWriter, frames } = load()
    const w = new LogWriter(GAME, true)
    await w.writeString('dropped\n')
    await w.logInfo('dropped too')
    await index.flushLogForwarder()
    expect(batchesFor(frames, 'game')).toEqual([])
  })

  it('forceLog on a disabled writer is sent and claims the rotation', async () => {
    const { index, LogWriter, frames } = load()
    const w = new LogWriter(GAME, true)
    await w.writeString('hidden\n')
    await w.writeString('forced\n', true)
    await w.writeString('hidden again\n')
    await index.flushLogForwarder()
    expect(batchesFor(frames, 'game')).toEqual([
      { target: GAME, rotate: true, entries: [{ raw: 'forced\n' }] }
    ])
  })

  it('the first accepted entry carries rotate, later ones do not, even in one tick', async () => {
    const { index, LogWriter, frames } = load()
    const w = new LogWriter(GAME, false)
    // Neither call is awaited before the next: the claim is made before any await.
    const a = w.writeString('one\n')
    const b = w.writeString('two\n')
    void w.logInfo('three')
    await Promise.all([a, b])
    await index.flushLogForwarder()
    const batches = batchesFor(frames, 'game')
    expect(batches).toHaveLength(1)
    expect(batches[0]?.rotate).toBe(true)
    expect(batches[0]?.entries).toHaveLength(3)
    expect(batches[0]?.entries.slice(0, 2)).toEqual([
      { raw: 'one\n' },
      { raw: 'two\n' }
    ])
  })

  it('a second instance on the same target carries rotate again', async () => {
    const { index, LogWriter, frames } = load()
    await new LogWriter(GAME, false).writeString('first instance\n')
    await new LogWriter(GAME, false).writeString('second instance\n')
    await index.flushLogForwarder()
    const batches = batchesFor(frames, 'game')
    expect(batches.map((b) => b.rotate)).toEqual([true, true])
  })

  it('keeps raw chunks as separate entries, unaltered (D-06, D-15)', async () => {
    const { index, LogWriter, frames } = load()
    const w = new LogWriter(GAME, false)
    const chunks = ['a\r\n', '  \n', 'no newline', 'é世界\n']
    for (const c of chunks) await w.writeString(c)
    await index.flushLogForwarder()
    expect(batchesFor(frames, 'game')[0]?.entries).toEqual(
      chunks.map((raw) => ({ raw }))
    )
  })

  it('close sends the End of log raw then every write rejects', async () => {
    const { index, LogWriter, frames } = load()
    const w = new LogWriter(GAME, false)
    await w.writeString('output\n')
    await w.close()
    await index.flushLogForwarder()
    expect(batchesFor(frames, 'game')[0]?.entries).toEqual([
      { raw: 'output\n' },
      { raw: '============= End of log =============' }
    ])
    await expect(w.writeString('late\n')).rejects.toThrow(/after it was closed/)
    await expect(w.logInfo('late')).rejects.toThrow(/after it was closed/)
  })

  it('close on a disabled writer sends nothing', async () => {
    const { index, LogWriter, frames } = load()
    const w = new LogWriter(GAME, true)
    await w.close()
    await index.flushLogForwarder()
    expect(batchesFor(frames, 'game')).toEqual([])
  })

  it('a general target never carries rotate', async () => {
    const { index, LogWriter, frames } = load()
    const w = new LogWriter({ kind: 'general' }, false)
    await w.writeString('x\n')
    await w.logInfo('y')
    await index.flushLogForwarder()
    const batches = batchesFor(frames, 'general')
    expect(batches.length).toBeGreaterThan(0)
    for (const b of batches) expect(b.rotate).toBe(false)
  })

  it('structured lines carry the level, the option prefix and the target', async () => {
    const { index, LogWriter, frames } = load()
    const w = new LogWriter({ kind: 'runner', runner: 'nile' }, false)
    await w.logError('boom', { prefix: 'Nile' as never })
    await w.logWarning('careful', 'Backend' as never)
    await index.flushLogForwarder()
    const [batch] = batchesFor(frames, 'runner')
    expect(batch?.target).toEqual({ kind: 'runner', runner: 'nile' })
    expect(batch?.rotate).toBe(true)
    const lines = (batch?.entries ?? []).map((e) =>
      'line' in e ? [e.line.level, e.line.prefix, e.line.msg] : e
    )
    expect(lines).toEqual([
      ['ERROR', 'Nile', 'boom'],
      ['WARNING', 'Backend', 'careful']
    ])
  })

  it('a Promise message keeps the writer order', async () => {
    const { index, LogWriter, frames } = load()
    const w = new LogWriter({ kind: 'gogRedist' }, false)
    let release: (v: string) => void = () => undefined
    const slow = new Promise<string>((resolve) => {
      release = resolve
    })
    const first = w.writeString(slow)
    const second = w.writeString('second\n')
    release('first\n')
    await Promise.all([first, second])
    await index.flushLogForwarder()
    expect(batchesFor(frames, 'gogRedist')[0]?.entries).toEqual([
      { raw: 'first\n' },
      { raw: 'second\n' }
    ])
  })

  it('refuses an appName Rust would reject: one general WARNING, nothing sent', async () => {
    const { index, LogWriter, frames } = load()
    const bad = ['', 'a'.repeat(256), 'a/b', 'a\\b', 'a\0b', '..', 'x..y']
    for (const appName of bad) {
      const w = new LogWriter({ ...GAME, appName } as LogFrameTarget, false)
      await w.writeString('x\n')
      await w.logInfo('x')
      await w.close()
    }
    await index.flushLogForwarder()
    expect(batchesFor(frames, 'game')).toEqual([])
    const general = batchesFor(frames, 'general').flatMap((b) => b.entries)
    const warnings = general.filter(
      (e) =>
        'line' in e &&
        e.line.level === 'WARNING' &&
        e.line.msg === 'log target refused: invalid appName'
    )
    expect(warnings).toHaveLength(bad.length)
  })

  it('refuses a runner Rust would reject: one general WARNING, nothing sent (WR-01)', async () => {
    const { index, LogWriter, frames } = load()
    const w = new LogWriter({ kind: 'runner', runner: 'bogus' }, false)
    await w.writeString('x\n')
    await w.logInfo('x')
    await index.flushLogForwarder()
    expect(batchesFor(frames, 'runner')).toEqual([])
    const general = batchesFor(frames, 'general').flatMap((b) => b.entries)
    const warnings = general.filter(
      (e) =>
        'line' in e &&
        e.line.level === 'WARNING' &&
        e.line.msg.includes('log target refused: invalid runner')
    )
    expect(warnings).toHaveLength(1)
  })

  it('a rejected Promise write passes its rotate claim to the next write (WR-05)', async () => {
    const { index, LogWriter, frames } = load()
    const w = new LogWriter(GAME, false)
    await expect(w.writeString(Promise.reject(new Error('x')))).rejects.toThrow(
      'x'
    )
    await w.writeString('next\n')
    await index.flushLogForwarder()
    expect(batchesFor(frames, 'game')).toEqual([
      { target: GAME, rotate: true, entries: [{ raw: 'next\n' }] }
    ])
  })

  it('a Promise message that rejects keeps later writes behind it, so the owed rotation precedes them (WR-08)', async () => {
    const { index, LogWriter, frames } = load()
    const w = new LogWriter(GAME, false)
    let rejectSlow: (reason: Error) => void = () => undefined
    const slow = new Promise<string>((_, reject) => {
      rejectSlow = reject
    })
    // The writer's first call claims the rotation on a Promise message that has not settled yet.
    const first = w.logError(slow)
    // A later write for the same target must not overtake it: if it were queued now with
    // `rotate: false`, the owed rotation would land on a LATER entry and move this line away.
    const second = w.writeString('current session line\n')
    rejectSlow(new Error('never produced'))
    await Promise.all([first, second])
    await w.writeString('later line\n')
    await index.flushLogForwarder()
    const batches = batchesFor(frames, 'game')
    expect(batches.map((b) => b.rotate)).toEqual([true])
    expect(batches.flatMap((b) => b.entries)).toEqual([
      { raw: 'current session line\n' },
      { raw: 'later line\n' }
    ])
  })

  it('a Promise message in a structured call keeps the writer order (WR-08)', async () => {
    const { index, LogWriter, frames } = load()
    const w = new LogWriter(GAME, false)
    let release: (v: string) => void = () => undefined
    const slow = new Promise<string>((resolve) => {
      release = resolve
    })
    const first = w.logInfo(slow)
    const second = w.writeString('after\n')
    release('before')
    await Promise.all([first, second])
    await index.flushLogForwarder()
    const batches = batchesFor(frames, 'game')
    expect(batches.map((b) => b.rotate)).toEqual([true])
    const entries = batches.flatMap((b) => b.entries)
    expect(entries).toHaveLength(2)
    expect(entries[0]).toMatchObject({ line: { level: 'INFO', msg: 'before' } })
    expect(entries[1]).toEqual({ raw: 'after\n' })
  })

  describe('flush waits for the writer-held Promise messages (WR-09)', () => {
    /** True once `promise` has settled, checked after a few real macrotask turns. */
    async function settledAfterTurns(promise: Promise<void>): Promise<boolean> {
      let settled = false
      void promise.then(() => {
        settled = true
      })
      for (let i = 0; i < 5; i += 1) {
        await new Promise<void>((resolve) => setImmediate(resolve))
      }
      return settled
    }

    it('a flush during a pending structured Promise message waits for it and for the write queued behind it', async () => {
      const { index, LogWriter, frames } = load()
      const w = new LogWriter(GAME, false)
      let release: (v: string) => void = () => undefined
      const slow = new Promise<string>((resolve) => {
        release = resolve
      })
      void w.logInfo(slow)
      void w.writeString('queued behind\n')
      const flushing = index.flushLogForwarder()
      expect(await settledAfterTurns(flushing)).toBe(false)
      release('slow line')
      await flushing
      const entries = batchesFor(frames, 'game').flatMap((b) => b.entries)
      expect(entries).toHaveLength(2)
      expect(entries[0]).toMatchObject({
        line: { level: 'INFO', msg: 'slow line' }
      })
      expect(entries[1]).toEqual({ raw: 'queued behind\n' })
    })

    it('a flush during a pending writeString(promise) waits for it and for the write queued behind it', async () => {
      const { index, LogWriter, frames } = load()
      const w = new LogWriter(GAME, false)
      let release: (v: string) => void = () => undefined
      const slow = new Promise<string>((resolve) => {
        release = resolve
      })
      void w.writeString(slow)
      void w.logInfo('queued behind')
      const flushing = index.flushLogForwarder()
      expect(await settledAfterTurns(flushing)).toBe(false)
      release('slow chunk\n')
      await flushing
      const entries = batchesFor(frames, 'game').flatMap((b) => b.entries)
      expect(entries).toHaveLength(2)
      expect(entries[0]).toEqual({ raw: 'slow chunk\n' })
      expect(entries[1]).toMatchObject({ line: { msg: 'queued behind' } })
    })

    it('a flush still resolves within its bound when the Promise message never settles', async () => {
      jest.useFakeTimers()
      try {
        const { index, LogWriter, frames } = load()
        const w = new LogWriter(GAME, false)
        void w.logInfo(new Promise<string>(() => undefined))
        void w.logInfo('stuck behind')
        // Another writer's line is still handed to the transport.
        void new LogWriter({ kind: 'runner', runner: 'steam' }, false).logInfo(
          'other writer'
        )
        let flushed = false
        const flushing = index.flushLogForwarder().then(() => {
          flushed = true
        })
        await jest.advanceTimersByTimeAsync(LOG_FLUSH_TIMEOUT_MS - 1)
        expect(flushed).toBe(false)
        await jest.advanceTimersByTimeAsync(2)
        await flushing
        expect(flushed).toBe(true)
        expect(batchesFor(frames, 'runner')).toHaveLength(1)
        expect(batchesFor(frames, 'game')).toEqual([])
      } finally {
        jest.useRealTimers()
      }
    })
  })

  describe('timestamps are taken at the call, not when the chain reaches the line (WR-10, D-12)', () => {
    afterEach(() => {
      jest.useRealTimers()
    })

    it('a Promise message and a line behind it keep their call-time ts and tz', async () => {
      // The offset source is pinned to a DST end (New York, 2026-11-01 06:00Z: -240 before, -300
      // after) so the window below straddles an offset change in any host zone, and a tz taken at
      // settle time instead of call time fails (IN-12).
      const dstEnd = Date.parse('2026-11-01T06:00:00Z')
      const offset = jest
        .spyOn(Date.prototype, 'getTimezoneOffset')
        .mockImplementation(function (this: Date) {
          return this.getTime() < dstEnd ? 240 : 300
        })
      try {
        jest.useFakeTimers({ now: dstEnd - 10_000 })
        const { index, LogWriter, frames } = load()
        const w = new LogWriter(GAME, false)
        let release: (v: string) => void = () => undefined
        const slow = new Promise<string>((resolve) => {
          release = resolve
        })
        const promiseCall = Date.now()
        void w.logInfo(slow)
        jest.setSystemTime(promiseCall + 5_000)
        const behindCall = Date.now()
        void w.logWarning('logged behind the promise')
        jest.setSystemTime(promiseCall + 30_000)
        // The settle-time offset differs from both call-time offsets.
        expect(-new Date(Date.now()).getTimezoneOffset()).toBe(-300)
        release('slow line')
        await index.flushLogForwarder()
        const entries = batchesFor(frames, 'game').flatMap((b) => b.entries)
        expect(entries).toHaveLength(2)
        expect(entries[0]).toMatchObject({
          line: { ts: promiseCall, tz: -240, msg: 'slow line' }
        })
        expect(entries[1]).toMatchObject({
          line: { ts: behindCall, tz: -240, msg: 'logged behind the promise' }
        })
      } finally {
        offset.mockRestore()
      }
    })

    it('a Promise message that is already queued behind another keeps its own call time too', async () => {
      jest.useFakeTimers({ now: new Date(2026, 10, 20, 13, 5, 9) })
      const { index, LogWriter, frames } = load()
      const w = new LogWriter(GAME, false)
      let releaseFirst: (v: string) => void = () => undefined
      const first = new Promise<string>((resolve) => {
        releaseFirst = resolve
      })
      void w.logInfo(first)
      jest.setSystemTime(Date.now() + 5_000)
      const secondCall = Date.now()
      void w.logInfo(Promise.resolve('second'))
      jest.setSystemTime(secondCall + 20_000)
      releaseFirst('first')
      await index.flushLogForwarder()
      const entries = batchesFor(frames, 'game').flatMap((b) => b.entries)
      expect(entries[1]).toMatchObject({
        line: { ts: secondCall, msg: 'second' }
      })
    })
  })

  it('accepts a 255-byte appName and one with spaces', async () => {
    const { index, LogWriter, frames } = load()
    await new LogWriter(
      { ...GAME, appName: 'a'.repeat(255) } as LogFrameTarget,
      false
    ).writeString('x\n')
    await new LogWriter(
      { ...GAME, appName: 'Game Name' } as LogFrameTarget,
      false
    ).writeString('x\n')
    await index.flushLogForwarder()
    expect(batchesFor(frames, 'game')).toHaveLength(2)
  })

  it('requiring the facade before index.ts still works (no load-time call)', async () => {
    const { index, LogWriter, frames } = load(true)
    await new LogWriter(GAME, false).writeString('x\n')
    await index.flushLogForwarder()
    expect(batchesFor(frames, 'game')).toHaveLength(1)
  })
  // 88.2-16 (D-02, D-30): a runner call hands its writers to Rust, and the TS facade stays the only rotator.
  describe('rotationOwed and rotationClaimed (88.3-08, D-29)', () => {
    it('a facade whose rotation is not owed never sends rotate: true, and never claims one', async () => {
      const { index, LogWriter, frames } = load()
      const w = new LogWriter(GAME, false, { rotationOwed: false })
      expect(w.rotationClaimed).toBe(false)
      await w.writeString('raw\n')
      await w.logInfo('structured')
      await w.logError(['an', 'error'])
      await index.flushLogForwarder()
      const batches = batchesFor(frames, 'game')
      expect(batches.length).toBeGreaterThan(0)
      for (const b of batches) expect(b.rotate).toBe(false)
      expect(w.rotationClaimed).toBe(false)
    })

    it('a facade whose rotation is owed claims it on its first accepted entry, once', async () => {
      const { index, LogWriter, frames } = load()
      const w = new LogWriter(GAME, false, { rotationOwed: true })
      expect(w.rotationClaimed).toBe(false)
      await w.logInfo('first')
      expect(w.rotationClaimed).toBe(true)
      await w.logInfo('second')
      await index.flushLogForwarder()
      const rotates = batchesFor(frames, 'game').map((b) => b.rotate)
      expect(rotates.filter(Boolean)).toHaveLength(1)
      expect(rotates[0]).toBe(true)
    })

    it('a claimed rotation handed back to the forwarder is no longer reported as claimed (WR-09)', async () => {
      const { index, LogWriter } = load()
      const writeStringFirst = new LogWriter(GAME, false, {
        rotationOwed: true
      })
      await expect(
        writeStringFirst.writeString(Promise.reject(new Error('x')))
      ).rejects.toThrow('x')
      expect(writeStringFirst.rotationClaimed).toBe(false)
      const structuredFirst = new LogWriter(
        { ...GAME, appName: 'Other Game' } as LogFrameTarget,
        false,
        { rotationOwed: true }
      )
      await structuredFirst.logInfo(Promise.reject(new Error('y')))
      await index.flushLogForwarder()
      expect(structuredFirst.rotationClaimed).toBe(false)
    })

    it('a hand-off facade whose claimed rotation is lost reports it unclaimed and leaves none owed to the forwarder, so the file rotates once (WR-14)', async () => {
      const { index, LogWriter, frames } = load()
      const facade = index.gameLogWriterFromHandOff({
        target: GAME,
        disabled: false,
        rotate: true
      })
      await expect(
        facade.writeString(Promise.reject(new Error('lost')))
      ).rejects.toThrow('lost')
      // What the `launch` hook reports to the funnel: not rotated here, so Rust rotates once.
      expect(facade.rotationClaimed).toBe(false)
      // Another TS writer of the same target (the manager's other facade, the forwarder's own callers) writes next.
      const other = new LogWriter(GAME, false, { rotationOwed: false })
      await other.logInfo('after the loss')
      await index.flushLogForwarder()
      const rotates = batchesFor(frames, 'game').filter((b) => b.rotate)
      expect(rotates).toEqual([])
    })

    it('a hand-off facade whose claimed rotation is lost still rotates once on its own next entry, and reports it claimed (WR-14)', async () => {
      const { index, frames } = load()
      const facade = index.gameLogWriterFromHandOff({
        target: GAME,
        disabled: false,
        rotate: true
      })
      await expect(
        facade.writeString(Promise.reject(new Error('lost')))
      ).rejects.toThrow('lost')
      expect(facade.rotationClaimed).toBe(false)
      await facade.logInfo('next')
      await facade.logInfo('after')
      await index.flushLogForwarder()
      expect(facade.rotationClaimed).toBe(true)
      expect(batchesFor(frames, 'game').filter((b) => b.rotate)).toHaveLength(1)
    })

    it('an ordinary writer whose claimed rotation is lost still owes it to the forwarder (WR-05)', async () => {
      const { index, LogWriter, frames } = load()
      const w = new LogWriter(GAME, false)
      await expect(
        w.writeString(Promise.reject(new Error('lost')))
      ).rejects.toThrow('lost')
      const other = new LogWriter(GAME, false, { rotationOwed: false })
      await other.logInfo('carries the owed rotation')
      await index.flushLogForwarder()
      expect(batchesFor(frames, 'game').filter((b) => b.rotate)).toHaveLength(1)
    })

    it('a facade that writes nothing leaves the rotation unclaimed', async () => {
      const { LogWriter } = load()
      const w = new LogWriter(GAME, false, { rotationOwed: true })
      expect(w.rotationClaimed).toBe(false)
    })

    it('a disabled facade with the rotation owed sends nothing and claims nothing; a forced write claims it', async () => {
      const { index, LogWriter, frames } = load()
      const w = new LogWriter(GAME, true, { rotationOwed: true })
      await w.logWarning('hidden')
      await w.writeString('hidden\n')
      await index.flushLogForwarder()
      expect(batchesFor(frames, 'game')).toEqual([])
      expect(w.rotationClaimed).toBe(false)
      await w.logWarning('forced', { forceLog: true })
      await index.flushLogForwarder()
      expect(w.rotationClaimed).toBe(true)
      expect(batchesFor(frames, 'game')[0]?.rotate).toBe(true)
    })

    it('the default is the old rule: owed for a game target, never for the general one', async () => {
      const { LogWriter } = load()
      const game = new LogWriter(GAME, false)
      await game.logInfo('x')
      expect(game.rotationClaimed).toBe(true)
      const general = new LogWriter({ kind: 'general' }, false)
      await general.logInfo('x')
      expect(general.rotationClaimed).toBe(false)
    })

    it('gameLogWriterFromHandOff takes the target and the switch from the hand-off and owes exactly its rotate', async () => {
      const { index, frames } = load()
      const owed = index.gameLogWriterFromHandOff({
        target: GAME,
        disabled: false,
        rotate: true
      })
      const spent = index.gameLogWriterFromHandOff({
        target: GAME,
        disabled: false,
        rotate: false
      })
      const off = index.gameLogWriterFromHandOff({
        target: GAME,
        disabled: true,
        rotate: false
      })
      expect(owed.target).toEqual(GAME)
      await spent.logInfo('spent')
      await off.logInfo('off')
      await index.flushLogForwarder()
      expect(batchesFor(frames, 'game')).toHaveLength(1)
      expect(batchesFor(frames, 'game')[0]?.rotate).toBe(false)
      expect(spent.rotationClaimed).toBe(false)
      await owed.logInfo('owed')
      expect(owed.rotationClaimed).toBe(true)
    })
  })

  describe('handOff', () => {
    it('answers the target and the disabled flag, claiming the owed rotation once', async () => {
      const { index, LogWriter, frames } = load()
      const w = new LogWriter(GAME, false)
      expect(w.handOff()).toEqual({
        target: GAME,
        disabled: false,
        rotate: true
      })
      expect(w.handOff()).toEqual({
        target: GAME,
        disabled: false,
        rotate: false
      })
      // The hand-off spent the rotation: a later write carries none.
      await w.writeString('after\n')
      await index.flushLogForwarder()
      for (const b of batchesFor(frames, 'game')) expect(b.rotate).toBe(false)
    })

    it('does not claim a rotation a write already took', async () => {
      const { LogWriter } = load()
      const w = new LogWriter(GAME, false)
      await w.writeString('first\n')
      expect(w.handOff()).toMatchObject({ rotate: false })
    })

    it('a general target never rotates', () => {
      const { LogWriter } = load()
      expect(new LogWriter({ kind: 'general' }, false).handOff()).toEqual({
        target: { kind: 'general' },
        disabled: false,
        rotate: false
      })
    })

    it('a disabled writer is handed off disabled and keeps its rotation owed', () => {
      const { LogWriter } = load()
      const w = new LogWriter(GAME, true)
      expect(w.handOff()).toEqual({
        target: GAME,
        disabled: true,
        rotate: false
      })
      expect(w.handOff()).toMatchObject({ rotate: false })
    })

    it('answers null for a refused writer and for a closed one', async () => {
      const { LogWriter } = load()
      expect(
        new LogWriter({ kind: 'runner', runner: 'bogus' }, false).handOff()
      ).toBeNull()
      const closed = new LogWriter(GAME, false)
      await closed.close()
      expect(closed.handOff()).toBeNull()
    })
  })
})
