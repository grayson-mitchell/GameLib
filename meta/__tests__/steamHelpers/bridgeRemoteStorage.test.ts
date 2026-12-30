/**
 * quick 261230-vn4: Steam Cloud for bridged games, end to end on the host. The game-side chunking
 * of the generated Windows shim (cut out of `generateShimC` and compiled natively, see
 * `fixtures/remote_storage_shim_host.c`) talks over a real socket to the REAL compiled
 * `bridge_helper.c`, which loads an in-repo mock `libsteam_api.dylib`
 * (`fixtures/mock_steam_api_cloud.c`) through its pinned-dylib path. A save can be destroyed here,
 * so these pin that without `--cloud ready` nothing is forwarded, and that a write reaches Steam
 * once, whole, or not at all.
 *
 * Every compile and spawn runs under a fake HOME with a per-run secret; the mock never talks to
 * Steam and no test reaches the real client. The real-profile arm is a live bridged game, owed to
 * a person: it is not run by this file.
 */
import { createHash, randomBytes } from 'node:crypto'
import { execFileSync, spawn, type ChildProcess } from 'node:child_process'
import {
  chmodSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync
} from 'node:fs'
import { Socket } from 'node:net'
import { join, resolve } from 'node:path'

import {
  createFakeHomeProfile,
  type FakeHomeProfile
} from '../../testUtils/fakeHomeProfile'
import {
  BRIDGE_SECRET_ENV,
  STATUS_ERR,
  STATUS_OK,
  decodeResponse,
  encodeHello,
  encodeRequest
} from '../../testUtils/steamBridgeHelperWire'
import { buildHelperCompileArgv } from '../../buildSteamBridgeShims'
import { generateShimC, REMOTE_STORAGE_LOCAL_C } from '../../gen_vtables'
import { defined } from '../fixtures/indexed'

const REPO_ROOT = resolve(__dirname, '..', '..', '..')
const FIXTURES = join(__dirname, '..', 'fixtures')
const SDK_DIR = join(REPO_ROOT, 'meta', 'sdk')
const describeDarwinOnly =
  process.platform === 'darwin' ? describe : describe.skip

interface Manifest {
  interface: string
  family: string
  ordinal: number
  methods: { name: string; slot: number }[]
}

function loadManifest(version: string): Manifest {
  return JSON.parse(
    readFileSync(
      join(SDK_DIR, `isteamremotestorage${version}.manifest.json`),
      'utf8'
    )
  ) as Manifest
}

const V016 = loadManifest('016')

function slotOf(name: string): number {
  return defined(
    V016.methods.find((m) => m.name === name),
    name
  ).slot
}

/** One function of the generated shim, from its signature to its closing brace. */
function cut(source: string, signature: string): string {
  const start = source.indexOf(signature)
  expect(start).toBeGreaterThan(-1)
  return source.slice(start, source.indexOf('\n}', start) + 3)
}

function fnv(bytes: Buffer): string {
  const prime = BigInt('1099511628211')
  let h = BigInt('1469598103934665603')
  for (const b of bytes) h = BigInt.asUintN(64, (h ^ BigInt(b)) * prime)
  return h.toString(16).padStart(16, '0')
}

/** The same bytes the host harness writes. */
function pattern(n: number, seed: number): Buffer {
  const out = Buffer.alloc(n)
  for (let i = 0; i < n; i++) out[i] = (i * 131 + seed + (i >> 9)) & 0xff
  return out
}

const BIG = 200000

describeDarwinOnly(
  'bridged ISteamRemoteStorage (real helper + generated shim code + mock libsteam_api -- darwin only, skipped elsewhere: Mach-O clang compile)',
  () => {
    let profile: FakeHomeProfile
    let helper: string
    let host: string
    let dylib: string
    let calls: string
    const running = new Set<ChildProcess>()

    beforeAll(() => {
      profile = createFakeHomeProfile({ prefix: 'gamelib-remotestorage-home-' })
      const buildDir = mkdtempSync(join(profile.root, 'build-'))
      const env = profile.childEnv()
      calls = join(profile.root, 'mock-rs-calls.txt')

      const { command, args } = buildHelperCompileArgv()
      const archFlag = defined(args[args.indexOf('-arch') + 1], 'arch')

      const dylibDir = join(buildDir, 'dylib')
      mkdirSync(dylibDir, { mode: 0o700 })
      dylib = join(dylibDir, 'libsteam_api.dylib')
      execFileSync(
        'clang',
        [
          '-dynamiclib',
          '-arch',
          archFlag,
          '-o',
          dylib,
          join(FIXTURES, 'mock_steam_api_cloud.c')
        ],
        { env, stdio: 'pipe' }
      )

      helper = join(buildDir, 'steam-bridge-helper')
      const customArgs = [...args]
      const outputFlagIndex = customArgs.indexOf('-o')
      customArgs[outputFlagIndex + 1] = helper
      customArgs.splice(
        outputFlagIndex,
        0,
        `-DGAMELIB_STEAM_API_PIN_SHA256="${createHash('sha256').update(readFileSync(dylib)).digest('hex')}"`
      )
      execFileSync(command, customArgs, {
        cwd: REPO_ROOT,
        env,
        stdio: 'pipe'
      })
      chmodSync(helper, 0o755)

      // The host build of the shim's storage code and transport.
      const shim = generateShimC([loadManifest('016')] as unknown as Parameters<
        typeof generateShimC
      >[0])
      writeFileSync(
        join(buildDir, 'rs_transport.inc'),
        [
          cut(shim, 'static int bridge_handshake('),
          cut(shim, 'static int bridge_transact_once('),
          cut(shim, 'static int bridge_transact_locked(')
        ].join('\n')
      )
      writeFileSync(join(buildDir, 'rs_local.inc'), REMOTE_STORAGE_LOCAL_C)
      writeFileSync(
        join(buildDir, 'rs_ids.h'),
        V016.methods
          .map((m) => `#define RS_${m.name} ${V016.ordinal}, ${m.slot}\n`)
          .join('')
      )
      host = join(buildDir, 'remote-storage-host')
      execFileSync(
        'clang',
        [
          '-Wall',
          '-Wno-unused-function',
          '-arch',
          archFlag,
          '-I',
          buildDir,
          '-o',
          host,
          join(FIXTURES, 'remote_storage_shim_host.c')
        ],
        { env, stdio: 'pipe' }
      )
    }, 120000)

    afterAll(() => {
      for (const child of running) child.kill('SIGKILL')
      profile.dispose()
    })

    interface Helper {
      child: ChildProcess
      port: number
      secret: string
      stderr: () => string
    }

    /** Starts the helper on the mock dylib and waits for its READY line. */
    async function start(extra: string[]): Promise<Helper> {
      rmSync(calls, { force: true })
      const stage = mkdtempSync(join(profile.root, 'run-'))
      const secret = randomBytes(32).toString('hex')
      const child = spawn(
        helper,
        ['--appid', '400', '--port', '0', '--steam-api-dylib', dylib, ...extra],
        {
          cwd: stage,
          stdio: ['ignore', 'ignore', 'pipe'],
          env: { ...profile.childEnv(), [BRIDGE_SECRET_ENV]: secret }
        }
      )
      running.add(child)
      child.once('exit', () => running.delete(child))
      let stderr = ''
      const port = await new Promise<number>((resolvePort, reject) => {
        const timeout = setTimeout(
          () => reject(new Error(`no READY line: ${stderr}`)),
          10000
        )
        child.stderr?.on('data', (data: Buffer) => {
          stderr += data.toString()
          const listen = /LISTEN 127\.0\.0\.1:(\d+)/.exec(stderr)
          if (listen && /READY {2}init=/.test(stderr)) {
            clearTimeout(timeout)
            resolvePort(Number(listen[1]))
          }
        })
      })
      expect(stderr).toContain('READY  init=ok')
      return { child, port, secret, stderr: () => stderr }
    }

    async function stop(h: Helper): Promise<void> {
      if (h.child.exitCode !== null || h.child.signalCode !== null) return
      await new Promise<void>((done) => {
        h.child.once('exit', () => done())
        h.child.kill('SIGKILL')
      })
    }

    /** Runs one host scenario; resolves with its stdout lines. */
    async function scenario(
      h: Helper,
      name: string,
      env: Record<string, string> = {}
    ): Promise<string[]> {
      const child = spawn(host, [String(h.port), name], {
        stdio: ['ignore', 'pipe', 'pipe'],
        env: {
          ...profile.childEnv(),
          [BRIDGE_SECRET_ENV]: h.secret,
          ...env
        }
      })
      running.add(child)
      let out = ''
      let err = ''
      child.stdout?.on('data', (d: Buffer) => (out += d.toString()))
      child.stderr?.on('data', (d: Buffer) => (err += d.toString()))
      const code = await new Promise<number | null>((done) =>
        child.once('close', done)
      )
      running.delete(child)
      expect({ code, err }).toEqual({ code: 0, err: '' })
      return out.split('\n').filter(Boolean)
    }

    const steamCalls = (): string[] =>
      existsSync(calls)
        ? readFileSync(calls, 'utf8').split('\n').filter(Boolean)
        : []
    const methodsCalled = (): string[] =>
      steamCalls().map((l) => l.split(' ')[0] as string)

    function connect(h: Helper): Promise<Socket> {
      const socket = new Socket()
      return new Promise((done, reject) => {
        socket.once('error', reject)
        socket.connect(h.port, '127.0.0.1', () => done(socket))
      })
    }

    function send(socket: Socket, frame: Buffer) {
      return new Promise<{ status: number; retBlob: Buffer }>(
        (done, reject) => {
          let received = Buffer.alloc(0)
          const timeout = setTimeout(
            () => reject(new Error('no response')),
            3000
          )
          const onData = (chunk: Buffer) => {
            received = Buffer.concat([received, chunk])
            try {
              const decoded = decodeResponse(received)
              clearTimeout(timeout)
              socket.off('data', onData)
              done(decoded)
            } catch {
              // partial frame
            }
          }
          socket.on('data', onData)
          socket.write(frame)
        }
      )
    }

    async function authed(h: Helper): Promise<Socket> {
      const socket = await connect(h)
      expect((await send(socket, encodeHello(1, h.secret))).status).toBe(
        STATUS_OK
      )
      return socket
    }

    const u32 = (v: number) => {
      const b = Buffer.alloc(4)
      b.writeUInt32LE(v >>> 0)
      return b
    }
    const str = (s: string) =>
      Buffer.concat([u32(Buffer.byteLength(s)), Buffer.from(s)])

    /** One whole-file write chunk, as the shim encodes it. */
    const chunk = (
      token: number,
      total: number,
      offset: number,
      name: string,
      bytes: Buffer
    ) =>
      encodeRequest(
        7,
        V016.ordinal,
        slotOf('FileWrite'),
        Buffer.concat([
          u32(token),
          u32(total),
          u32(offset),
          str(name),
          u32(bytes.length),
          bytes
        ])
      )

    describe('gate (D-04)', () => {
      it.each([
        ['absent', []],
        ['another value', ['--cloud', 'yes']],
        ['off after ready', ['--cloud', 'ready', '--cloud', 'off']]
      ])(
        'with --cloud %s every method answers like the stub and nothing reaches Steam',
        async (_name, extra) => {
          const h = await start(extra)
          try {
            expect(h.stderr()).toContain('CLOUD  gate=off')
            expect(await scenario(h, 'roundtrip')).toEqual([
              'write=0',
              'read=0 same=0 tail=1',
              'short=0 same=0 tail=1',
              'absent=0 untouched=1'
            ])
            expect(await scenario(h, 'stream')).toEqual([
              'open=0 chunks=000 close=0',
              'read=0 same=0'
            ])
            expect(await scenario(h, 'async')).toEqual([
              'writeHandle=0 id=0 failed=1 cub=0',
              expect.stringMatching(/^readHandle=0 /),
              expect.stringMatching(/^complete=0 /),
              'again=0'
            ])
            expect(await scenario(h, 'info')).toEqual([
              'name= size=-7',
              'still=',
              'huge=[] size=-7',
              'neg=[] size=-7',
              'change= -7 -7',
              'quota64=0 7 7',
              'quota32=0 7 7 untouched=1',
              'quotaNull=0'
            ])
            // Every generically wired method, with a plausible request.
            const socket = await authed(h)
            for (const m of V016.methods) {
              const res = await send(
                socket,
                encodeRequest(
                  9,
                  V016.ordinal,
                  m.slot,
                  Buffer.concat([str('slot-a'), u32(1)])
                )
              )
              expect([m.name, res.status]).toEqual([m.name, STATUS_ERR])
            }
            socket.destroy()
            expect(steamCalls()).toEqual([])
          } finally {
            await stop(h)
          }
        },
        60000
      )
    })

    describe('with --cloud ready', () => {
      let h: Helper
      beforeEach(async () => {
        h = await start(['--cloud', 'ready'])
      }, 30000)
      afterEach(async () => {
        await stop(h)
      })

      it('round-trips 200 KB byte-identical, with one write and one read on the Steam side', async () => {
        expect(await scenario(h, 'roundtrip')).toEqual([
          'write=1',
          `read=${BIG} same=1 tail=1`,
          'short=100 same=1 tail=1',
          'absent=0 untouched=1'
        ])
        const hash = fnv(pattern(BIG, 7))
        expect(steamCalls()).toEqual([
          `FileWrite len=${BIG} hash=${hash}`,
          `FileRead len=${BIG} hash=${hash}`,
          `FileRead len=100 hash=${fnv(pattern(100, 7))}`,
          'FileRead len=0 hash=0000000000000000'
        ])
        expect(h.stderr()).not.toContain('slot-a')
      })

      it.each([1, 2, 4])(
        'writes nothing when frame %i of 4 is lost',
        async (n) => {
          expect(
            await scenario(h, 'write', { GL_DROP_FRAME: String(n) })
          ).toEqual(['write=0'])
          expect(steamCalls()).toEqual([])
        }
      )

      it('refuses chunks that are skipped, renamed, resized or continued on another connection, and writes nothing', async () => {
        const a = Buffer.alloc(100, 1)
        const first = await authed(h)
        const expectRefused = async (socket: Socket, frame: Buffer) =>
          expect((await send(socket, frame)).status).toBe(STATUS_ERR)
        const expectStaged = async (socket: Socket, token: number) => {
          const res = await send(socket, chunk(token, 300, 0, 'slot-a', a))
          expect([res.status, [...res.retBlob]]).toEqual([STATUS_OK, [0]])
        }
        // no first chunk
        await expectRefused(first, chunk(1, 300, 100, 'slot-a', a))
        // a skipped chunk, then the right one after the stage was freed
        await expectStaged(first, 2)
        await expectRefused(first, chunk(2, 300, 200, 'slot-a', a))
        await expectRefused(first, chunk(2, 300, 100, 'slot-a', a))
        // another name, total or token
        await expectStaged(first, 3)
        await expectRefused(first, chunk(3, 300, 100, 'slot-b', a))
        await expectStaged(first, 4)
        await expectRefused(first, chunk(4, 301, 100, 'slot-a', a))
        await expectStaged(first, 5)
        await expectRefused(first, chunk(6, 300, 100, 'slot-a', a))
        // more bytes than the total
        await expectStaged(first, 7)
        await expectRefused(
          first,
          chunk(7, 300, 100, 'slot-a', Buffer.alloc(201))
        )
        // zero and over-cap totals, an empty chunk, no name
        await expectRefused(first, chunk(8, 0, 0, 'slot-a', a))
        await expectRefused(
          first,
          chunk(9, 100 * 1024 * 1024 + 1, 0, 'slot-a', a)
        )
        await expectRefused(first, chunk(10, 300, 0, 'slot-a', Buffer.alloc(0)))
        await expectRefused(first, chunk(11, 100, 0, '', a))
        // a stage dies with its connection
        await expectStaged(first, 12)
        first.destroy()
        const second = await authed(h)
        await expectRefused(second, chunk(12, 300, 100, 'slot-a', a))
        await expectRefused(second, chunk(12, 300, 200, 'slot-a', a))
        second.destroy()
        expect(steamCalls()).toEqual([])
      })

      it('restarts a read whose connection dropped half way, instead of answering an empty save', async () => {
        const lines = await scenario(h, 'roundtrip', { GL_CUT_READ: '3' })
        expect(lines[1]).toBe(`read=${BIG} same=1 tail=1`)
        // Two whole snapshots: the bytes never mix two reads.
        const hash = fnv(pattern(BIG, 7))
        expect(steamCalls().slice(1, 3)).toEqual([
          `FileRead len=${BIG} hash=${hash}`,
          `FileRead len=${BIG} hash=${hash}`
        ])
      })

      it('serves no second read chunk once the connection is gone', async () => {
        expect(await scenario(h, 'lostread')).toEqual([
          'write=1',
          'first=1 second=0'
        ])
      })

      it('completes FileWriteAsync and FileReadAsync with Windows-sized results, the bytes identical', async () => {
        expect(await scenario(h, 'async')).toEqual([
          'writeHandle=1 id=1331 failed=0 cub=4',
          `readHandle=1 id=1332 failed=0 cub=24 echo=1 offset=1000 got=${BIG - 1000}`,
          'complete=1 same=1',
          'again=0'
        ])
        expect(methodsCalled()).toEqual([
          'FileWriteAsync',
          'FileReadAsync',
          'FileReadAsyncComplete'
        ])
        expect(steamCalls()[0]).toBe(
          `FileWriteAsync len=${BIG} hash=${fnv(pattern(BIG, 7))}`
        )
      })

      it('commits a complete write stream', async () => {
        expect(await scenario(h, 'stream')).toEqual([
          'open=1 chunks=101 close=1',
          `read=${BIG} same=1`
        ])
        expect(methodsCalled()).toContain('FileWriteStreamClose')
        expect(methodsCalled()).not.toContain('FileWriteStreamCancel')
      })

      it('keeps a stream across the helper closing an idle connection', async () => {
        expect(await scenario(h, 'idle')).toEqual([
          'open=1 chunks=101 close=1',
          `read=${BIG} same=1`
        ])
      }, 30000)

      it('cancels a stream that was given a refused chunk, and never closes it', async () => {
        expect(await scenario(h, 'streambad')).toEqual([
          'chunks=100 close=0',
          'negative=0',
          'cancel=1',
          'closedTwice=0'
        ])
        expect(methodsCalled()).not.toContain('FileWriteStreamClose')
        expect(
          methodsCalled().filter((m) => m === 'FileWriteStreamCancel')
        ).toHaveLength(2)
      })

      it('cancels a stream that was never given a byte, so no empty file is written', async () => {
        expect(await scenario(h, 'streamempty')).toEqual(['chunk=0 close=0'])
        expect(methodsCalled()).toEqual([
          'FileWriteStreamOpen',
          'FileWriteStreamCancel'
        ])
      })

      it.each([2, 3, 5])(
        'cancels, never closes, when storage frame %i of a stream is lost',
        async (n) => {
          // 1 open, 2-5 chunk frames, then close.
          expect(
            await scenario(h, 'streamdrop', { GL_DROP_FRAME: String(n) })
          ).toEqual(['chunk=0 close=0'])
          expect(methodsCalled()).not.toContain('FileWriteStreamClose')
          expect(methodsCalled()).toContain('FileWriteStreamCancel')
        }
      )

      it('sends no NULL, empty, over-long, zero or negative argument to Steam', async () => {
        expect(await scenario(h, 'badargs')).toEqual([
          'accepted=0',
          'streamNull=1'
        ])
        expect(steamCalls()).toEqual([])
      })

      it('keeps returned names valid, refuses an over-long one and narrows the quota for int32 games', async () => {
        expect(await scenario(h, 'info')).toEqual([
          'name=name-0 size=1000',
          'still=name-0',
          'huge=[] size=-7',
          'neg=[] size=-7',
          'change=changed-0 2 1',
          'quota64=1 5000000000 1000',
          'quota32=1 2147483647 1000 untouched=1',
          'quotaNull=1'
        ])
      })

      it('forwards the scalar methods, and refuses a NULL or empty name for each that takes one', async () => {
        const socket = await authed(h)
        const call = (name: string, args: Buffer) =>
          send(socket, encodeRequest(9, V016.ordinal, slotOf(name), args))
        const named = [
          'FileForget',
          'FileDelete',
          'FileExists',
          'FilePersisted',
          'GetFileSize',
          'GetFileTimestamp',
          'GetSyncPlatforms',
          'SetSyncPlatforms'
        ]
        const tail = (name: string) =>
          name === 'SetSyncPlatforms' ? u32(1) : Buffer.alloc(0)
        for (const name of named) {
          for (const bad of [u32(0xffffffff), u32(0), u32(4097)]) {
            const res = await call(name, Buffer.concat([bad, tail(name)]))
            expect([name, res.status]).toEqual([name, STATUS_ERR])
          }
        }
        expect(steamCalls()).toEqual([])
        for (const name of named) {
          const res = await call(
            name,
            Buffer.concat([str('slot-a'), tail(name)])
          )
          expect([name, res.status]).toEqual([name, STATUS_OK])
        }
        const noArgs = [
          'GetFileCount',
          'IsCloudEnabledForAccount',
          'IsCloudEnabledForApp',
          'GetLocalFileChangeCount',
          'BeginFileWriteBatch',
          'EndFileWriteBatch'
        ]
        for (const name of noArgs) {
          const res = await call(name, Buffer.alloc(0))
          expect([name, res.status]).toEqual([name, STATUS_OK])
        }
        expect(methodsCalled()).toEqual([...named, ...noArgs])
        // Left as stubs: nothing to dispatch to.
        for (const name of ['SetCloudEnabledForApp', 'FileShare', 'UGCRead']) {
          expect((await call(name, str('slot-a'))).status).toBe(STATUS_ERR)
        }
        socket.destroy()
      })
    })
  }
)
