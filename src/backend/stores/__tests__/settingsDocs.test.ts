/**
 * The settings-document seam (Phase 85 plan 15, D-01, research Pattern 3): `readSettingsDoc`,
 * `writeSettingsDoc`, what the shell's `dropped` events do to the cells (an uninstall, or Reset GameLib), and
 * GameConfig reading on top of them (it has no write method since 98.1-06).
 *
 * Over the boot's root a per-game document is a mirror cell keyed `GamesConfig/<app>`: a write
 * through the seam is ONE `replace` frame, and GameConfig.getSettings sees it at once, before the
 * shell answers (no flag since 85-21, D-03). A caller with no root (a test) reads the file as it
 * stands and cannot write (85-23 deleted the TS writer). The Rust half (2-space bytes, the chain's
 * version, a set/delete/clear refused, a path-like app name refused) is `cargo test -p
 * gamelib-store host::doc_tests` and `cargo test --bin gamelib-shell store_frame`.
 */
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync
} from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'
import type { AppSettings } from 'common/types'
import { createGameConfigs } from '../../game_config'
import { readSettingsDoc, writeSettingsDoc } from '../settingsDocs'
import type { StoreFrame, StoreFrameSink } from '../storeFrames'
import type { StoreBootEnv } from '../storeRoot'
import { createTestStoreRoot } from '../../testUtils/testStoreRoot'
import { isStoreMirrorEvent, type StoreMirrorEvent } from '../mirrorCell'
import { sidecarInternalSendArgs } from 'common/types/ipc/sidecarInternal'

const APP = '1245620'

/** The global defaults GameConfig.readSettings destructures (only what it reads). */
const GLOBAL = {
  getSettings: () =>
    ({
      enviromentOptions: [],
      wrapperOptions: [],
      wineVersion: { bin: '/wine', name: 'wine', type: 'wine' },
      winePrefix: '/prefixes/shared',
      wineCrossoverBottle: 'GameLib',
      maxSharpness: 2,
      language: 'en'
    }) as unknown as AppSettings
}

/** A sink that records every frame and never answers: every write stays pending. */
function silentSink(frames: StoreFrame[]): StoreFrameSink {
  return { send: (frame) => frames.push(frame) }
}

let userData: string
beforeEach(() => {
  userData = mkdtempSync(join(tmpdir(), 'gamelib-settings-docs-'))
})
afterEach(() => {
  rmSync(userData, { recursive: true, force: true })
})

const gamesConfig = () => join(userData, 'GamesConfig')
const gamePath = (app = APP) => join(gamesConfig(), `${app}.json`)
const configPath = () => join(userData, 'config.json')

function paths() {
  return {
    configPath: configPath(),
    gamesConfigPath: gamesConfig(),
    sharedWinePrefix: '/prefixes/shared',
    userHome: '/home/u'
  }
}

/** A root over `userData`, its frames, and a per-game registry built on it (the boot's wiring). */
function build(
  opts: {
    silent?: boolean
    boot?: StoreBootEnv
  } = {}
) {
  const frames: StoreFrame[] = []
  const root = createTestStoreRoot(userData, {
    ...(opts.silent
      ? { frameSink: silentSink(frames) }
      : { recordFrames: frames }),
    ...(opts.boot ? { boot: opts.boot } : {})
  })
  const gameConfigs = createGameConfigs({
    config: GLOBAL,
    root,
    paths: paths()
  })
  return { root, frames, gameConfigs }
}

/** An existing global document. */
function seedGlobal() {
  writeFileSync(
    configPath(),
    JSON.stringify(
      { defaultSettings: { language: 'en' }, version: 'v2' },
      null,
      2
    )
  )
}

/** One per-game document, written through the seam. */
function writeGame(
  root: ReturnType<typeof build>['root'],
  settings: Record<string, unknown>
) {
  writeSettingsDoc(root, gamePath(), {
    [APP]: settings,
    version: 'v2',
    explicit: true
  })
}

describe('the tracer: one per-game setting end to end', () => {
  it('a write is one replace frame on GamesConfig/<app> and GameConfig sees it before any ack', async () => {
    seedGlobal()
    const { root, frames, gameConfigs } = build({ silent: true })
    const game = gameConfigs.get(APP)
    // The first read finds no document: the defaults of a new game, and nothing written.
    expect((await game.getSettings()).disableUMU).toBe(false)
    expect(frames).toEqual([])

    writeGame(root, { maxSharpness: 7 })

    expect(frames).toHaveLength(1)
    const [frame] = frames as [StoreFrame]
    expect(frame).toMatchObject({
      kind: 'store',
      store: `GamesConfig/${APP}`,
      op: 'replace'
    })
    expect(frame.key).toBeUndefined()

    // Nothing answered the frame and nothing is on disk, yet the setting reads back (read-your-writes).
    expect(existsSync(gamePath())).toBe(false)
    expect((await game.getSettings()).maxSharpness).toBe(7)
    expect(
      readSettingsDoc(build({ silent: true }).root, gamePath())
    ).toBeUndefined()
  })

  it('the shell-side bytes are two-space JSON with no trailing newline and read back through the helper', async () => {
    seedGlobal()
    const { root, frames } = build()
    writeGame(root, { maxSharpness: 9 })

    expect(frames.map((f) => [f.store, f.op])).toEqual([
      [`GamesConfig/${APP}`, 'replace']
    ])
    const text = readFileSync(gamePath(), 'utf8')
    const doc = JSON.parse(text) as Record<string, unknown>
    expect(text).toBe(JSON.stringify(doc, null, 2))
    expect(text.endsWith('\n')).toBe(false)
    expect(text.startsWith(`{\n  "${APP}": {\n    `)).toBe(true)
    expect(doc.version).toBe('v2')

    // A fresh registry over the same root reads the document through the cell; a fresh root
    // (a later boot) reads it from disk.
    const again = createGameConfigs({
      config: GLOBAL,
      root: createTestStoreRoot(userData),
      paths: paths()
    })
    expect((await again.get(APP).getSettings()).maxSharpness).toBe(9)
  })

  it('a document the shell reported read-only at boot takes no write and sends nothing', () => {
    seedGlobal()
    const { root, frames } = build({
      silent: true,
      boot: {
        readOnly: new Map([[`GamesConfig/${APP}`, 'newer' as const]]),
        startEmpty: new Set()
      }
    })
    writeGame(root, { maxSharpness: 4 })
    expect(frames).toEqual([])
  })

  it('without a root (a test caller) a write throws: no frame, and no TS writer', () => {
    seedGlobal()
    mkdirSync(gamesConfig(), { recursive: true })
    expect(() => writeSettingsDoc({}, gamePath(), {})).toThrow(
      /needs the store root/
    )
    expect(existsSync(gamePath())).toBe(false)
  })
})

describe('readSettingsDoc / writeSettingsDoc', () => {
  it('a missing Rust-owned document reads as absent and creates no cell', () => {
    const { root } = build({ silent: true })
    expect(readSettingsDoc(root, gamePath())).toBeUndefined()
    expect(root.mirrors.peek(gamePath())).toBeUndefined()
  })

  it('a written document reads back whole before it is applied', () => {
    const { root, frames } = build({ silent: true })
    writeSettingsDoc(root, configPath(), {
      defaultSettings: { language: 'de' },
      version: 'v2'
    })
    expect(frames.map((f) => [f.store, f.op])).toEqual([
      ['settings/global', 'replace']
    ])
    expect(readSettingsDoc(root, configPath())).toEqual({
      defaultSettings: { language: 'de' },
      version: 'v2'
    })
  })

  it('a path that is not a settings document is read from the file and takes no write', () => {
    const { root, frames } = build({ silent: true })
    const elsewhere = join(userData, 'other', 'config.json')
    mkdirSync(join(userData, 'other'))
    writeFileSync(elsewhere, JSON.stringify({ version: 'v2' }))
    expect(readSettingsDoc(root, elsewhere)).toEqual({ version: 'v2' })
    expect(() => writeSettingsDoc(root, elsewhere, { version: 'v3' })).toThrow(
      /needs the store root/
    )
    expect(frames).toEqual([])
  })

  it('without a root a corrupt document throws, as the direct reads did', () => {
    const docs = {}
    mkdirSync(gamesConfig())
    writeFileSync(gamePath(), '{not json')
    expect(() => readSettingsDoc(docs, gamePath())).toThrow()
  })
})

/**
 * C-WR-01, the TS half: a reset whose removal reports `removed` drops every settings cell, so this
 * process stops serving the deleted documents and the next write, which the shell acks at rev 1
 * after it evicted the stores, is not swallowed as a no-op. A silent sink with hand-written acks
 * arms the bug: the disk sink keeps a rev counter that survives the deletion and would ack at N+1.
 */
describe('the shell drops a document it deleted itself (98.2-10)', () => {
  // The exact payload `uninstall_native` sends after its guarded removal of the settings.
  const dropped = {
    store: `GamesConfig/${APP}`,
    rev: 0,
    op: 'dropped'
  } as const

  it('is a storeMirrorEvent the channel schema and the sidecar both take', () => {
    expect(
      sidecarInternalSendArgs.storeMirrorEvent.safeParse([dropped]).success
    ).toBe(true)
    expect(isStoreMirrorEvent(dropped)).toBe(true)
  })

  it('no cell serves the removed document afterwards', () => {
    seedGlobal()
    const { root } = build()
    writeGame(root, { maxSharpness: 3 })
    rmSync(gamePath())
    // The shell's own eviction tells this process nothing: the cell still answers.
    expect(readSettingsDoc(root, gamePath())).toBeDefined()

    expect(root.mirrors.applyEvent(dropped)).toBe(true)

    expect(root.mirrors.peek(gamePath())).toBeUndefined()
    expect(readSettingsDoc(root, gamePath())).toBeUndefined()
    // a repeat, or one for a document never read, finds no cell
    expect(root.mirrors.applyEvent(dropped)).toBe(false)
  })
})

/**
 * Reset GameLib (98.2-24, research A3): the shell removes `config.json` and `GamesConfig/`, then sends one `dropped` event
 * per removed document (`reset_native`, whose test holds the payloads).
 */
describe('after a reset no settings cell serves a removed document (C-WR-01)', () => {
  const OTHER = '2050650'
  const dropped = (store: string) => ({ store, rev: 0, op: 'dropped' }) as const
  const DROPPED = [
    dropped('settings/global'),
    dropped(`GamesConfig/${APP}`),
    dropped(`GamesConfig/${OTHER}`)
  ]

  const ack = (
    root: ReturnType<typeof build>['root'],
    frame: StoreFrame,
    rev: number
  ) =>
    root.mirrors.applyEvent({
      store: frame.store,
      rev,
      op: 'applied',
      originSeq: frame.seq
    } as StoreMirrorEvent)

  it('drops the global and every per-game cell; a write acked at rev 1 afterwards stays visible', () => {
    mkdirSync(gamesConfig())
    writeFileSync(configPath(), '{"version":"v2"}')
    writeFileSync(gamePath(), '{}')
    writeFileSync(gamePath(OTHER), '{}')
    const { root, frames } = build({ silent: true })
    const docs = [configPath(), gamePath(), gamePath(OTHER)]
    for (const path of docs) {
      const before = frames.length
      writeSettingsDoc(root, path, { marker: path })
      ack(root, frames[before] as StoreFrame, 3)
      expect(root.mirrors.peek(path)?.baseRev).toBe(3)
    }
    rmSync(configPath())
    rmSync(gamesConfig(), { recursive: true })

    for (const event of DROPPED) {
      expect(
        sidecarInternalSendArgs.storeMirrorEvent.safeParse([event]).success
      ).toBe(true)
      expect(root.mirrors.applyEvent(event)).toBe(true)
    }

    for (const path of docs) {
      expect(root.mirrors.peek(path)).toBeUndefined()
      expect(readSettingsDoc(root, path)).toBeUndefined()
    }

    // The shell restarted the evicted store's revs, so the next write is acked at rev 1.
    mkdirSync(gamesConfig())
    const fresh = { maxSharpness: 9 }
    writeSettingsDoc(root, gamePath(), fresh)
    const frame = frames[frames.length - 1] as StoreFrame
    expect(frame.store).toBe(`GamesConfig/${APP}`)
    expect(frame.op).toBe('replace')
    expect(ack(root, frame, 1)).toBe(true)
    expect(readSettingsDoc(root, gamePath())).toEqual(fresh)
    const cell = root.mirrors.peek(gamePath())
    expect(cell?.baseRev).toBe(1)
    expect(cell?.pendingCount).toBe(0)
  })

  it('a write still unanswered at the drop is not replayed: the eviction answer routes nowhere', () => {
    seedGlobal()
    const { root, frames } = build({ silent: true })
    writeSettingsDoc(root, configPath(), { marker: 'old' })
    rmSync(configPath())

    expect(root.mirrors.applyEvent(dropped('settings/global'))).toBe(true)
    const sent = frames.length

    expect(
      root.mirrors.applyEvent({
        store: 'settings/global',
        rev: 0,
        op: 'refused',
        originSeq: (frames[sent - 1] as StoreFrame).seq,
        reason: 'evicted'
      })
    ).toBe(false)
    expect(readSettingsDoc(root, configPath())).toBeUndefined()
    expect(frames).toHaveLength(sent)
  })
})
