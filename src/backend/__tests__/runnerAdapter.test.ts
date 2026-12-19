/**
 * The commandRunner-shaped adapter over the command transport (Phase 88.2, 88.2-16, D-02). The transport is a fake
 * `requestRustInvoke`; the listener, the stream table and the log writer are the real ones, so what is proved is the order
 * a caller sees: the flush before the invoke, the output frames before the reply, and each writer handed off once.
 */
import { rustInvokeArgs } from 'common/types/ipc/rustInvoke'
import { RUST_LAUNCH_WINE_COMMAND } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { createIpcRegistry } from 'backend/sidecar/ipcRegistry'
import { createRunnerStreams } from 'backend/runnerStream'
import {
  registerRunnerOutputListener,
  runnerKill
} from 'backend/launchrust/runner'
import LogWriter from 'backend/logger/targetWriter'
import type { CommandRunner } from 'backend/services/types'
import type { GameSettings } from 'common/types'
import type { LogFrameTarget } from 'common/types/sidecarTransport'

import { createRunnerAdapter, settleWineCommandResult } from '../runnerAdapter'
const GAME_TARGET: LogFrameTarget = {
  kind: 'game',
  appName: 'Fortnite',
  runner: 'legendary',
  type: 'install'
}

interface Rig {
  adapter: ReturnType<typeof createRunnerAdapter>
  events: string[]
  invokes: Array<{ channel: string; args: unknown[] }>
  streams: ReturnType<typeof createRunnerStreams>
}

/**
 * `behaviour` runs in place of the Rust call: it is handed the call's `streamId` and a `send` that delivers a frame
 * through the real listener, as the shell does ahead of the reply, and answers what the reply is.
 */
function rig(
  behaviour: (
    streamId: string | undefined,
    send: (channel: string, ...args: unknown[]) => void
  ) => unknown = () => ({ stdout: '', stderr: '' })
): Rig {
  const events: string[] = []
  const invokes: Rig['invokes'] = []
  const deps = {
    requestRustInvoke: ((channel: string, args: unknown[]) => {
      events.push('invoke')
      invokes.push({ channel, args })
      const [request] = args as [{ streamId?: string }]
      return Promise.resolve(behaviour(request.streamId, send))
    }) as unknown as RustInvokeDeps['requestRustInvoke']
  }
  const streams = createRunnerStreams({
    kill: (streamId) => runnerKill(deps, streamId)
  })
  const ipc = createIpcRegistry()
  registerRunnerOutputListener(ipc, streams)
  function send(channel: string, ...args: unknown[]) {
    for (const listener of ipc.getListeners(channel))
      listener(undefined, ...args)
  }
  const adapter = createRunnerAdapter({
    ...deps,
    streams,
    flushLogs: () =>
      new Promise<void>((resolve) => {
        // Resolves on a later turn, so an invoke sent without waiting would be seen first.
        setTimeout(() => {
          events.push('flushed')
          resolve()
        }, 5)
      })
  })
  return { adapter, events, invokes, streams }
}

/** The `index`th call the fake transport got. */
function invokeAt(r: Rig, index: number): { channel: string; args: unknown[] } {
  const invoke = r.invokes[index]
  if (!invoke) throw new Error(`no call ${index}`)
  return invoke
}

const WINE_SETTINGS = {
  winePrefix: '/prefix',
  wineVersion: { bin: '/wine/bin/wine', name: 'Wine', type: 'wine' },
  verboseLogs: true,
  beforeLaunchScriptPath: '/scripts/before.sh',
  afterLaunchScriptPath: '/scripts/after.sh'
} as unknown as GameSettings

describe('createRunnerAdapter.runWineCommand', () => {
  it('leaves the caller commandParts, wrappers and options untouched', async () => {
    const r = rig(() => ({ stdout: 'ok', stderr: '', code: 0 }))
    const commandParts = ['cmd', '/c', 'echo', 'x']
    const wrappers = ['gamemoderun', 'mangohud']
    const options = {
      env: { ZED: '1', GONE: undefined },
      wrappers,
      trackKey: 'key-1'
    }
    const snapshot = JSON.stringify({ commandParts, wrappers, options })
    const result = await r.adapter.runWineCommand({
      gameSettings: WINE_SETTINGS,
      commandParts,
      options
    })
    expect(result).toEqual({ stdout: 'ok', stderr: '', code: 0 })
    expect(JSON.stringify({ commandParts, wrappers, options })).toBe(snapshot)
    expect(commandParts).toEqual(['cmd', '/c', 'echo', 'x'])
    expect(wrappers).toEqual(['gamemoderun', 'mangohud'])

    const { channel, args } = invokeAt(r, 0)
    expect(channel).toBe(RUST_LAUNCH_WINE_COMMAND)
    const parsed = rustInvokeArgs[RUST_LAUNCH_WINE_COMMAND].parse(args)
    expect(parsed[0]).toMatchObject({
      commandParts: ['cmd', '/c', 'echo', 'x'],
      options: { env: { ZED: '1' }, wrappers, trackKey: 'key-1' },
      spawnClass: 'helper'
    })
    // A copy, never the caller's own list.
    const sent = (args[0] as { commandParts: string[] }).commandParts
    expect(sent).not.toBe(commandParts)
    expect(parsed[0]).not.toHaveProperty('streamId')
    expect(parsed[0]).not.toHaveProperty('observe')
  })

  // The TS runner deleted in 88.2-24 (686537757) took the first wrapper out of the caller's own list as the spawned
  // binary, so a launch retried with the same prepared options ran without that wrapper and raised no error. This pins
  // that the second call still sees the whole list and that each wire request carries a copy of it. The todo is
  // 2026-11-27-run-wine-command-shifts-the-first-wrapper.
  it('sends the whole wrappers list on every call when a caller reuses one prepared options object', async () => {
    const r = rig(() => ({ stdout: 'ok', stderr: '', code: 0 }))
    const commandParts = ['cmd', '/c', 'echo', 'x']
    const wrappers = ['gamemoderun', 'mangohud']
    const options = { wrappers, trackKey: 'key-1' }
    const first = await r.adapter.runWineCommand({
      gameSettings: WINE_SETTINGS,
      commandParts,
      options
    })
    const second = await r.adapter.runWineCommand({
      gameSettings: WINE_SETTINGS,
      commandParts,
      options
    })
    expect(first).toEqual({ stdout: 'ok', stderr: '', code: 0 })
    expect(second).toEqual({ stdout: 'ok', stderr: '', code: 0 })

    const sent: unknown[] = []
    for (const index of [0, 1]) {
      const { channel, args } = invokeAt(r, index)
      expect(channel).toBe(RUST_LAUNCH_WINE_COMMAND)
      const parsed = rustInvokeArgs[RUST_LAUNCH_WINE_COMMAND].parse(args)
      expect(parsed[0].options?.wrappers).toEqual(['gamemoderun', 'mangohud'])
      const raw = (args[0] as { options: { wrappers: string[] } }).options
        .wrappers
      expect(raw).not.toBe(wrappers)
      sent.push(raw)
    }
    expect(sent[0]).not.toBe(sent[1])

    expect(wrappers).toEqual(['gamemoderun', 'mangohud'])
    expect(options.wrappers).toBe(wrappers)
  })

  it('sends the flags, the wrapper-less options as absent and the game spawn class', async () => {
    const r = rig(() => ({ stdout: '', stderr: '' }))
    await r.adapter.runWineCommand({
      commandParts: ['winecfg'],
      wait: true,
      protonVerb: 'runinprefix',
      installFolderName: 'Folder',
      gameInstallPath: '/games/x',
      startFolder: '/games/x',
      skipPrefixCheckIKnowWhatImDoing: true,
      ignoreLogging: true,
      resolveOnExit: true,
      options: { spawnClass: 'game', logMessagePrefix: 'Launching' }
    })
    const [request] = invokeAt(r, 0).args as [Record<string, unknown>]
    expect(request).toEqual({
      commandParts: ['winecfg'],
      wait: true,
      protonVerb: 'runinprefix',
      installFolderName: 'Folder',
      gameInstallPath: '/games/x',
      startFolder: '/games/x',
      skipPrefixCheckIKnowWhatImDoing: true,
      ignoreLogging: true,
      resolveOnExit: true,
      logMessagePrefix: 'Launching',
      logTargets: [],
      spawnClass: 'game'
    })
    expect(() =>
      rustInvokeArgs[RUST_LAUNCH_WINE_COMMAND].parse([request])
    ).not.toThrow()
  })

  it('delivers the output frames to onOutput in order and the spawn to onSpawn, before the call resolves', async () => {
    const r = rig((streamId, send) => {
      send('runnerSpawned', { streamId, pid: 77 })
      send('runnerOutput', { streamId, seq: 1, pipe: 'stderr', chunk: 'two' })
      send('runnerOutput', { streamId, seq: 0, pipe: 'stdout', chunk: 'one' })
      return { stdout: 'one', stderr: 'two', code: 0 }
    })
    const seen: string[] = []
    const spawned: Array<number | undefined> = []
    await r.adapter.runWineCommand({
      commandParts: ['x'],
      onSpawn: (child) => spawned.push(child.pid),
      options: { onOutput: (chunk) => seen.push(chunk) }
    })
    expect(seen).toEqual(['one', 'two'])
    expect(spawned).toEqual([77])
    const [request] = invokeAt(r, 0).args as [
      { streamId?: string; observe?: boolean }
    ]
    expect(request.streamId).toBe('runner-stream-1')
    expect(request.observe).toBe(true)
    expect(r.streams.size()).toBe(0)
  })

  it('flushes the logs, then hands each caller writer off once and no other writer', async () => {
    const r = rig(() => ({ stdout: '', stderr: '' }))
    const writer = new LogWriter(GAME_TARGET, false)
    await r.adapter.runWineCommand({
      commandParts: ['x'],
      options: { logWriters: [writer] }
    })
    expect(r.events).toEqual(['flushed', 'invoke'])
    const [request] = invokeAt(r, 0).args as [{ logTargets: unknown }]
    expect(request.logTargets).toEqual([
      { target: GAME_TARGET, disabled: false, rotate: true }
    ])

    // A second call hands the same writer off with its rotation spent.
    await r.adapter.runWineCommand({
      commandParts: ['x'],
      options: { logWriters: [writer] }
    })
    expect(
      (invokeAt(r, 1).args[0] as { logTargets: unknown }).logTargets
    ).toEqual([{ target: GAME_TARGET, disabled: false, rotate: false }])
  })

  it('does not hand off a closed writer', async () => {
    const r = rig()
    const closed = new LogWriter(GAME_TARGET, false)
    await closed.close()
    await r.adapter.runWineCommand({
      commandParts: ['x'],
      options: { logWriters: [closed] }
    })
    const [request] = invokeAt(r, 0).args as [{ logTargets: unknown }]
    expect(request.logTargets).toEqual([])
  })

  it('answers a refused wine without a code, closes the stream and rejects a call that could not be made', async () => {
    const refused = rig(() => ({ stdout: '', stderr: 'Invalid wine' }))
    expect(
      await refused.adapter.runWineCommand({ commandParts: ['x'] })
    ).toEqual({ stdout: '', stderr: 'Invalid wine' })

    const down = rig(() => {
      throw new Error('launch_wine_command:not-ready')
    })
    await expect(
      down.adapter.runWineCommand({
        commandParts: ['x'],
        options: { onOutput: () => undefined }
      })
    ).rejects.toThrow('launch_wine_command:not-ready')
    expect(down.streams.size()).toBe(0)
  })

  it('is assignable to the CommandRunner type every manager takes', () => {
    const r = rig()
    const asRunner: CommandRunner = r.adapter
    expect(Object.keys(asRunner)).toEqual(['runWineCommand'])
  })
})

describe('settleWineCommandResult', () => {
  it('hands on a result with a code, a null code or none', () => {
    for (const reply of [
      { stdout: '', stderr: '', code: 0 },
      { stdout: '', stderr: '', code: null },
      { stdout: '', stderr: 'Invalid wine' }
    ]) {
      expect(settleWineCommandResult(reply)).toBe(reply)
    }
  })

  it.each([
    null,
    'x',
    {},
    { stdout: 'a' },
    { stdout: 'a', stderr: 'b', code: 'zero' }
  ])('refuses %j', (reply) => {
    expect(() => settleWineCommandResult(reply)).toThrow('not a command result')
  })
})
