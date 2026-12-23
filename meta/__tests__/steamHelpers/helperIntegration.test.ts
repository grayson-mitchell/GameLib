/**
 * The C helper's own integration suite (Phase 51 Plan 01 tracer, extended through Phases 53-58 and
 * quick tasks): the REAL `native/steam-bridge/helper/bridge_helper.c`, compiled with clang (the exact
 * `buildHelperCompileArgv()` invocation `pnpm build-steam-bridge` runs, redirected to a throwaway output
 * path), spawned directly by this file and spoken to over its loopback socket. It proves what a mock
 * of either side never could: the per-appId `steam_appid.txt`, two concurrent helpers on two OS-assigned
 * ports, the identity-only LISTEN line, the pinned-dylib lines, the connection table and auth, the raw
 * WHOAMI reason bytes (0x03, 0x04), and a helper ending when its parent dies.
 *
 * Phase 96-18 (D-02): the suite no longer goes through the production TypeScript helper (deleted in
 * 96-21). `spawnCompiledHelper` below reproduces the argv, per-app state dir and secret hand-off that
 * the launch spawn used; the frame codec is the test-only `meta/testUtils/steamBridgeHelperWire`
 * (held to the recorded `helper_protocol` goldens by its own test). What a WHOAMI reason means for a
 * launch (hold, wait, "Steam not signed in", offline by choice) is the Rust launch machine's, proven by
 * `golden_helper_ready` and `helper_real`; this file asserts the raw bytes the C helper answers.
 *
 * Darwin only (Mach-O clang compile + the helper's macOS-only `resolve_dylib_path()` assumptions) --
 * skipped elsewhere with an explicit reason in the describe title rather than silently vanishing.
 *
 * Fake-HOME isolation (gamelib-conventions, CLAUDE.md two-profile rule): the clang compiles and every
 * helper spawn use `createFakeHomeProfile()`'s env, plus only the per-spawn `GAMELIB_BRIDGE_SECRET`
 * (and, in the WHOAMI block, the fake libsteam_api's own state variable). `node:child_process` builds a
 * child's environment from the REAL host `process.env`, never the jest sandbox's, so the profile env
 * is handed explicitly rather than assumed.
 */
import { randomBytes, createHash } from 'node:crypto'
import { execFileSync, spawn, type ChildProcess } from 'node:child_process'
import {
  chmodSync,
  copyFileSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  symlinkSync,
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
  HELLO_ROLE_PROBE,
  encodeControl,
  encodeHello,
  encodeRequest,
  decodeResponse,
  CONTROL_ORDINAL,
  CONTROL_SLOT,
  STATUS_ERR,
  STATUS_OK,
  WHOAMI_ERR_REASON_NOT_SIGNED_IN,
  WHOAMI_ERR_REASON_NOT_LOGGED_ON
} from '../../testUtils/steamBridgeHelperWire'
import { at } from '../fixtures/indexed'
import { buildHelperCompileArgv } from '../../buildSteamBridgeShims'

const REPO_ROOT = resolve(__dirname, '..', '..', '..')
const HELPER_SOURCE_PATH = join(
  REPO_ROOT,
  'native',
  'steam-bridge',
  'helper',
  'bridge_helper.c'
)

// The old D-03/D-04 fixed shared port -- a real per-appId helper must
// NEVER bind this port again (D-51-01).
const FORMER_SHARED_PORT = 54550

const AVERNUM_APP_ID = '206060'
const HOARD_APP_ID = '63000'

const IS_DARWIN = process.platform === 'darwin'
const describeDarwinOnly = IS_DARWIN ? describe : describe.skip

// WR-03: the per-launch secret the directly-spawned helpers receive via env.
const TEST_SECRET = 'c0ffee'.repeat(10) + 'abcd'
const WRONG_SECRET = '0123456789abcdef'.repeat(4)

// quick 261027-k51: REPORT_CB_DISPATCH argBlob {i32 iCallback, u32 ndispatched, u32 held}.
function cbDispatchBlob(id: number, ndispatched: number, held: number) {
  const b = Buffer.alloc(12)
  b.writeInt32LE(id, 0)
  b.writeUInt32LE(ndispatched, 4)
  b.writeUInt32LE(held, 8)
  return b
}

// quick 261106-qvp: REPORT_CB_REGISTER argBlob {i32 iCallback, u32 path}.
function cbRegisterBlob(id: number, path: number) {
  const b = Buffer.alloc(8)
  b.writeInt32LE(id, 0)
  b.writeUInt32LE(path, 4)
  return b
}

// quick 261027-jgs: REPORT_STUB_CALL argBlob {u32 kind, u32 slot, u32 vlen, u32 mlen, ver, method}.
function stubCallBlob(
  kind: number,
  slot: number,
  ver: string,
  method: string
): Buffer {
  const b = Buffer.alloc(16)
  b.writeUInt32LE(kind, 0)
  b.writeUInt32LE(slot, 4)
  b.writeUInt32LE(Buffer.byteLength(ver), 8)
  b.writeUInt32LE(Buffer.byteLength(method), 12)
  return Buffer.concat([b, Buffer.from(ver), Buffer.from(method)])
}

/**
 * Resolves once `port` refuses a connection (the helper has really
 * exited), or rejects after a bounded number of attempts -- never an
 * unbounded recursive/polling wait.
 */
async function expectPortEventuallyClosed(port: number): Promise<void> {
  const MAX_ATTEMPTS = 20
  const RETRY_MS = 200

  for (let attempt = 0; attempt < MAX_ATTEMPTS; attempt++) {
    const closed = await new Promise<boolean>((resolvePromise) => {
      const socket = new Socket()
      socket.once('error', () => {
        socket.destroy()
        resolvePromise(true)
      })
      socket.once('connect', () => {
        socket.destroy()
        resolvePromise(false)
      })
      socket.connect(port, '127.0.0.1')
    })
    if (closed) return
    await new Promise((r) => setTimeout(r, RETRY_MS))
  }
  throw new Error(`port ${port} never closed after helper teardown`)
}

/**
 * Opens a short-lived raw socket to `port` and sends one CONTROL HELLO
 * request carrying `secret`, returning the decoded status byte.
 */
function sendControlHello(port: number, secret: string): Promise<number> {
  return new Promise((resolvePromise, rejectPromise) => {
    const socket = new Socket()
    let received = Buffer.alloc(0)
    const timeout = setTimeout(() => {
      socket.destroy()
      rejectPromise(new Error('CONTROL HELLO timed out'))
    }, 2000)

    socket.once('error', (error) => {
      clearTimeout(timeout)
      rejectPromise(error)
    })

    socket.connect(port, '127.0.0.1', () => {
      socket.write(encodeHello(1, secret))
    })

    socket.on('data', (chunk: Buffer) => {
      received = Buffer.concat([received, chunk])
      try {
        const decoded = decodeResponse(received)
        clearTimeout(timeout)
        socket.destroy()
        resolvePromise(decoded.status)
      } catch {
        // Truncated -- wait for more bytes.
      }
    })
  })
}

/**
 * Sends one request frame over an ALREADY-OPEN, already-connected socket
 * and resolves with the decoded response -- unlike `sendControlHello`
 * above (which opens and tears down its own short-lived socket per call),
 * this reuses the SAME connection across multiple calls so a test can
 * prove the helper's `gl_serve_forever()` poll loop really does keep
 * serving sequential frames after an error response (R2's own acceptance
 * bar: >=2 sequential requests over one persistent connection).
 */
function sendFrameOnSocket(
  socket: Socket,
  frame: Buffer
): Promise<{ status: number; retBlob: Buffer }> {
  return new Promise((resolvePromise, rejectPromise) => {
    let received = Buffer.alloc(0)
    const timeout = setTimeout(() => {
      socket.off('data', onData)
      rejectPromise(new Error('frame response timed out'))
    }, 2000)

    const onData = (chunk: Buffer) => {
      received = Buffer.concat([received, chunk])
      try {
        const decoded = decodeResponse(received)
        clearTimeout(timeout)
        socket.off('data', onData)
        resolvePromise(decoded)
      } catch {
        // Truncated -- wait for more bytes.
      }
    }
    socket.on('data', onData)
    socket.write(frame)
  })
}

/** A helper spawned by `spawnCompiledHelper`: its process, the port its own LISTEN line announced, and what it said. */
interface CompiledHelper {
  child: ChildProcess
  appId: string
  port: number
  /** The per-spawn secret handed over env, as the launch spawn did. */
  secret: string
  /** Complete stderr lines so far (live: it grows as the helper writes). */
  stderrLines: string[]
  /** Everything the helper has written to stderr so far, partial last line included. */
  stderr: () => string
  /** The per-app staging directory the helper ran in (holds its `steam_appid.txt`). */
  stateDir: string
}

const LISTEN_LINE = /LISTEN 127\.0\.0\.1:(\d+) appid=(\d+)/
const MIN_EPHEMERAL_PORT = 1024
const MAX_PORT = 65535

/** Every helper this file spawned that has not exited yet; `afterAll` kills what is left. */
const liveHelpers = new Set<ChildProcess>()

/**
 * Spawns the compiled `bridge_helper.c` for `appId` the way the launch spawn did: argv
 * `--appid <id> --port 0` (or, identity-only, `--appid 480 --port 0 --identity-only --report-appid <id>`)
 * plus `--steam-api-dylib <path>` when handed a pinned dylib; cwd a per-appId staging dir under the
 * profile (the identity-only fallback gets its own `identity` subdirectory so its `steam_appid.txt`
 * never collides); env the fake-HOME profile's plus the per-spawn secret (a fresh 64-hex value, never
 * argv). Resolves once the helper's OWN LISTEN line arrives -- appid-matched (480 for identity-only) and
 * with a port in the registered range -- or rejects, bounded, with the stderr so far.
 */
async function spawnCompiledHelper(
  bin: string,
  profile: FakeHomeProfile,
  appId: string,
  options: {
    identityOnly?: boolean
    steamApiDylib?: string
    /** The fake libsteam_api's sign-in state variable (WHOAMI block only). */
    fakeSteamState?: string
  } = {}
): Promise<CompiledHelper> {
  const identityOnly = options.identityOnly ?? false
  const stateRoot = join(profile.root, 'steam-bridge-helper-state', appId)
  const stateDir = identityOnly ? join(stateRoot, 'identity') : stateRoot
  mkdirSync(stateDir, { recursive: true, mode: 0o700 })
  const listenAppId = identityOnly ? '480' : appId
  const secret = randomBytes(32).toString('hex')
  const args = [
    ...(identityOnly
      ? [
          '--appid',
          '480',
          '--port',
          '0',
          '--identity-only',
          '--report-appid',
          appId
        ]
      : ['--appid', appId, '--port', '0']),
    ...(options.steamApiDylib
      ? ['--steam-api-dylib', options.steamApiDylib]
      : [])
  ]
  const child = spawn(bin, args, {
    cwd: stateDir,
    stdio: ['ignore', 'pipe', 'pipe'],
    env: {
      ...profile.childEnv(),
      [BRIDGE_SECRET_ENV]: secret,
      ...(options.fakeSteamState === undefined
        ? {}
        : { GL_FAKE_STEAM_STATE: options.fakeSteamState })
    }
  })
  liveHelpers.add(child)
  child.once('exit', () => liveHelpers.delete(child))
  // The helper's stdout is not asserted on; drain it so a full pipe never stalls the helper.
  child.stdout?.resume()

  let text = ''
  const stderrLines: string[] = []
  let carry = ''
  child.stderr?.on('data', (data: Buffer) => {
    text += data.toString()
    const parts = (carry + data.toString()).split('\n')
    carry = parts.pop() ?? ''
    stderrLines.push(...parts)
  })
  child.stderr?.on('close', () => {
    if (carry !== '') stderrLines.push(carry)
    carry = ''
  })

  const port = await new Promise<number>((resolvePromise, rejectPromise) => {
    const fail = (why: string) => {
      clearTimeout(timeout)
      clearInterval(poll)
      child.kill()
      rejectPromise(new Error(`${why} -- stderr so far: ${text}`))
    }
    const timeout = setTimeout(() => fail('no LISTEN line within 8s'), 8000)
    const poll = setInterval(() => {
      for (const line of stderrLines) {
        const m = LISTEN_LINE.exec(line)
        if (!m || m[2] !== listenAppId) continue
        const found = Number(m[1])
        if (
          !Number.isInteger(found) ||
          found < MIN_EPHEMERAL_PORT ||
          found > MAX_PORT
        ) {
          continue
        }
        clearTimeout(timeout)
        clearInterval(poll)
        resolvePromise(found)
        return
      }
    }, 25)
    child.once('exit', (code, signal) =>
      fail(`helper exited before LISTEN (code=${code} signal=${signal})`)
    )
  })

  return {
    child,
    appId,
    port,
    secret,
    stderrLines,
    stderr: () => text,
    stateDir
  }
}

/** Stops `helper` and resolves once its process has exited (SIGKILL after a bounded wait). */
async function stopCompiledHelper(helper: CompiledHelper): Promise<void> {
  const { child } = helper
  if (child.exitCode !== null || child.signalCode !== null) return
  await new Promise<void>((resolvePromise) => {
    const force = setTimeout(() => child.kill('SIGKILL'), 3000)
    child.once('exit', () => {
      clearTimeout(force)
      resolvePromise()
    })
    child.kill()
  })
}

/** Resolves with the first stderr line of `helper` matching `pattern`, or rejects after `timeoutMs`. */
async function waitForStderrLine(
  helper: CompiledHelper,
  pattern: RegExp,
  timeoutMs = 8000
): Promise<string> {
  const deadline = Date.now() + timeoutMs
  for (;;) {
    const found =
      helper.stderrLines.find((l) => pattern.test(l)) ??
      pattern.exec(helper.stderr())?.[0]
    if (found !== undefined) return found
    if (Date.now() > deadline) {
      throw new Error(
        `no stderr line matching ${String(pattern)} within ${timeoutMs}ms -- stderr: ${helper.stderr()}`
      )
    }
    await new Promise((r) => setTimeout(r, 25))
  }
}

/** Opens a socket to `helper`'s port. */
async function connectTo(helper: CompiledHelper): Promise<Socket> {
  const socket = new Socket()
  await new Promise<void>((resolvePromise, rejectPromise) => {
    socket.once('error', rejectPromise)
    socket.connect(helper.port, '127.0.0.1', () => resolvePromise())
  })
  return socket
}

describeDarwinOnly(
  'helperIntegration (real compiled bridge_helper.c -- darwin only, skipped elsewhere: Mach-O clang compile + macOS-only dylib resolution)',
  () => {
    let profile: FakeHomeProfile
    let compiledHelperPath: string

    beforeAll(() => {
      profile = createFakeHomeProfile({
        prefix: 'gamelib-helperIntegration-home-'
      })

      const buildDir = mkdtempSync(join(profile.root, 'helper-build-'))
      compiledHelperPath = join(buildDir, 'steam-bridge-helper')

      const { command, args } = buildHelperCompileArgv()
      const outputFlagIndex = args.indexOf('-o')
      const customArgs = [...args]
      customArgs[outputFlagIndex + 1] = compiledHelperPath

      execFileSync(command, customArgs, {
        cwd: REPO_ROOT,
        env: profile.childEnv(),
        stdio: 'pipe'
      })
      chmodSync(compiledHelperPath, 0o755)
    }, 30000)

    // WR-03: spreads the fake-HOME env and adds one non-home var -- not a
    // hand-rolled home/config/state env literal.
    const authedEnv = (): NodeJS.ProcessEnv => ({
      ...profile.childEnv(),
      [BRIDGE_SECRET_ENV]: TEST_SECRET
    })

    // Authenticates an open socket (HELLO with the launch secret).
    const authenticate = async (socket: Socket, id = 9000) => {
      const res = await sendFrameOnSocket(socket, encodeHello(id, TEST_SECRET))
      expect(res.status).toBe(STATUS_OK)
    }

    afterAll(() => {
      for (const child of liveHelpers) child.kill('SIGKILL')
      liveHelpers.clear()
      profile?.dispose()
    })

    test('two per-appId helpers: real AppID file, distinct ephemeral ports, HELLO round-trip, clean teardown (D-51-01/D-51-03)', async () => {
      const first = await spawnCompiledHelper(
        compiledHelperPath,
        profile,
        AVERNUM_APP_ID
      )
      expect(first.port).not.toBe(FORMER_SHARED_PORT)

      // Under the fake HOME there is no Steam dylib: the helper reaches READY
      // without a live session (never init=ok).
      expect(
        await waitForStderrLine(
          first,
          new RegExp(
            `READY {2}init=(failed|dylib-missing) appid=${AVERNUM_APP_ID}`
          )
        )
      ).toContain(`appid=${AVERNUM_APP_ID}`)

      const appIdFile = join(first.stateDir, 'steam_appid.txt')
      expect(readFileSync(appIdFile, 'utf-8')).toBe(AVERNUM_APP_ID)

      // D-51-03: a second helper for a different appId, concurrently alive
      // alongside the first -- no lock, no refusal.
      const second = await spawnCompiledHelper(
        compiledHelperPath,
        profile,
        HOARD_APP_ID
      )
      expect(second.port).not.toBe(first.port)
      expect(second.port).not.toBe(FORMER_SHARED_PORT)
      expect(
        readFileSync(join(second.stateDir, 'steam_appid.txt'), 'utf-8')
      ).toBe(HOARD_APP_ID)

      // WR-03: a HELLO with a wrong secret is refused; the helper's own
      // per-spawn secret authenticates and the HELLO round-trip answers
      // STATUS_OK, after which WHOAMI is served but not-inited.
      expect(await sendControlHello(first.port, WRONG_SECRET)).toBe(STATUS_ERR)
      expect(await sendControlHello(first.port, first.secret)).toBe(STATUS_OK)
      const socket = await connectTo(first)
      try {
        expect(
          (await sendFrameOnSocket(socket, encodeHello(1, first.secret))).status
        ).toBe(STATUS_OK)
        const whoami = await sendFrameOnSocket(
          socket,
          encodeControl(2, 'whoami')
        )
        expect(whoami.status).toBe(STATUS_ERR)
        expect(whoami.retBlob).toHaveLength(0)
      } finally {
        socket.destroy()
      }

      await stopCompiledHelper(first)
      await stopCompiledHelper(second)

      await expectPortEventuallyClosed(first.port)
      await expectPortEventuallyClosed(second.port)
    }, 30000)

    // 51-10 Task 2, D-51-04: the compiled helper spawned with the
    // identity-only argv (--identity-only --report-appid) really does print
    // mode=identity-only on its own LISTEN line, and writes the 480
    // steam_appid.txt into its own `identity` staging directory.
    test('--identity-only --report-appid prints mode=identity-only on the LISTEN line (D-51-04)', async () => {
      const helper = await spawnCompiledHelper(
        compiledHelperPath,
        profile,
        AVERNUM_APP_ID,
        { identityOnly: true }
      )
      try {
        const listenLine = await waitForStderrLine(helper, /LISTEN .*$/)
        expect(listenLine).toContain('mode=identity-only')
        expect(listenLine).toContain('appid=480')
        expect(
          readFileSync(join(helper.stateDir, 'steam_appid.txt'), 'utf-8')
        ).toBe('480')
      } finally {
        await stopCompiledHelper(helper)
      }
    }, 10000)

    // T-51-23/T-51-25: an unknown (ordinal, slot) pair -- here a made-up
    // ordinal no manifest declares -- answers STATUS_ERR, and the SAME
    // persistent connection keeps serving a next frame afterward (R2's own
    // acceptance bar: >=2 sequential requests over one connection, never a
    // close-on-error). Asserted unauthenticated (refused before it is even
    // looked up) and authenticated (refused as unknown).
    test('an unknown ordinal frame answers STATUS_ERR and keeps the connection open for the next frame', async () => {
      const THIRD_APP_ID = '400'
      const helper = await spawnCompiledHelper(
        compiledHelperPath,
        profile,
        THIRD_APP_ID
      )
      const { port } = helper

      try {
        const socket = await connectTo(helper)

        try {
          const UNKNOWN_ORDINAL = 9999
          const unknownOrdinalFrame = encodeRequest(1, UNKNOWN_ORDINAL, 0)
          const first = await sendFrameOnSocket(socket, unknownOrdinalFrame)
          expect(first.status).toBe(STATUS_ERR)

          // The SAME connection, a SECOND frame (CONTROL HEALTH -- always
          // answerable, unauthenticated) -- proves the connection was never
          // closed after the error response above.
          const second = await sendFrameOnSocket(
            socket,
            encodeControl(2, 'health')
          )
          expect(second.status).toBe(STATUS_OK)

          // The authenticated direct-spawn round trip: HELLO with the
          // helper's own secret, then the unknown ordinal is still refused
          // and the connection still serves.
          expect(
            (await sendFrameOnSocket(socket, encodeHello(3, helper.secret)))
              .status
          ).toBe(STATUS_OK)
          expect(
            (
              await sendFrameOnSocket(
                socket,
                encodeRequest(4, UNKNOWN_ORDINAL, 0)
              )
            ).status
          ).toBe(STATUS_ERR)
          expect(
            (await sendFrameOnSocket(socket, encodeControl(5, 'health'))).status
          ).toBe(STATUS_OK)
        } finally {
          socket.destroy()
        }
      } finally {
        await stopCompiledHelper(helper)
        await expectPortEventuallyClosed(port)
      }
    }, 30000)

    // D-20 (56-14): CONTROL slot 3 was Phase 52's interface probe. The handler
    // is gone, so the helper refuses it like any unknown slot and writes no FWD
    // line. A live FWD CreateInterface line can now only come from an old build.
    test('retired CONTROL slot 3 answers STATUS_ERR and logs no FWD line (D-20)', async () => {
      const stageDir = mkdtempSync(join(profile.root, 'retired-slot-3-'))
      const child = spawn(
        compiledHelperPath,
        ['--appid', '480', '--port', '0'],
        {
          cwd: stageDir,
          stdio: ['ignore', 'pipe', 'pipe'],
          env: authedEnv()
        }
      )
      let stderr = ''
      child.stderr?.on('data', (data: Buffer) => {
        stderr += data.toString()
      })

      // Well-formed name blob: 4-byte LE length + ascii, as the old slot took.
      const nameFrame = (requestId: number, name: string) => {
        const bytes = Buffer.from(name, 'ascii')
        const len = Buffer.alloc(4)
        len.writeUInt32LE(bytes.length, 0)
        return encodeRequest(
          requestId,
          CONTROL_ORDINAL,
          3,
          Buffer.concat([len, bytes])
        )
      }

      try {
        const port = await new Promise<number>((resolvePromise, reject) => {
          const timeout = setTimeout(
            () => reject(new Error(`no LISTEN line -- stderr: ${stderr}`)),
            5000
          )
          const poll = setInterval(() => {
            const m = /LISTEN 127\.0\.0\.1:(\d+)/.exec(stderr)
            if (m) {
              clearInterval(poll)
              clearTimeout(timeout)
              resolvePromise(Number(m[1]))
            }
          }, 25)
        })

        const connect = async () => {
          const socket = new Socket()
          await new Promise<void>((res, rej) => {
            socket.once('error', rej)
            socket.connect(port, '127.0.0.1', () => res())
          })
          return socket
        }

        const socket = await connect()
        await authenticate(socket)
        try {
          const retired = await sendFrameOnSocket(
            socket,
            nameFrame(1, 'SteamClient017')
          )
          expect(retired.status).toBe(STATUS_ERR)

          // Unknown CONTROL slot (9 and 10 became real in quick k51, 11 in
          // 58-07, 12 in 58-20; 13 is reserved by 58-19, so probe 14).
          const unknownSlot = await sendFrameOnSocket(
            socket,
            encodeRequest(2, CONTROL_ORDINAL, 14)
          )
          expect(unknownSlot.status).toBe(STATUS_ERR)
        } finally {
          socket.destroy()
        }

        // The helper did not crash: a fresh connection still gets HEALTH.
        const fresh = await connect()
        try {
          const health = await sendFrameOnSocket(
            fresh,
            encodeControl(3, 'health')
          )
          expect(health.status).toBe(STATUS_OK)
        } finally {
          fresh.destroy()
        }

        expect(stderr).not.toMatch(/FWD CreateInterface/)
      } finally {
        child.kill()
      }
    }, 15000)

    // 53-06 (D-53-07, T-53-22/23): CONTROL REPORT_VERSION logs a NOVER line
    // naming the unserved flat version, rejects malformed lengths silently,
    // sanitises control characters, answers pre-init and never logs CALL.
    test('REPORT_VERSION logs NOVER, rejects malformed frames without logging, sanitises, never logs CALL', async () => {
      const stageDir = mkdtempSync(join(profile.root, 'report-version-'))
      const child = spawn(
        compiledHelperPath,
        ['--appid', '480', '--port', '0'],
        {
          cwd: stageDir,
          stdio: ['ignore', 'pipe', 'pipe'],
          env: authedEnv()
        }
      )
      let stderr = ''
      child.stderr?.on('data', (data: Buffer) => {
        stderr += data.toString()
      })

      const verFrame = (
        requestId: number,
        bytes: Buffer,
        declared?: number
      ) => {
        const len = Buffer.alloc(4)
        len.writeUInt32LE(declared ?? bytes.length, 0)
        return encodeRequest(
          requestId,
          CONTROL_ORDINAL,
          CONTROL_SLOT.reportVersion,
          Buffer.concat([len, bytes])
        )
      }

      try {
        const port = await new Promise<number>((resolvePromise, reject) => {
          const timeout = setTimeout(
            () => reject(new Error(`no LISTEN line -- stderr: ${stderr}`)),
            5000
          )
          const poll = setInterval(() => {
            const m = /LISTEN 127\.0\.0\.1:(\d+)/.exec(stderr)
            if (m) {
              clearInterval(poll)
              clearTimeout(timeout)
              resolvePromise(Number(m[1]))
            }
          }, 25)
        })

        const socket = new Socket()
        await new Promise<void>((res, rej) => {
          socket.once('error', rej)
          socket.connect(port, '127.0.0.1', () => res())
        })
        await authenticate(socket)
        try {
          const ok = await sendFrameOnSocket(
            socket,
            verFrame(1, Buffer.from('SteamUser024', 'ascii'))
          )
          expect(ok.status).toBe(STATUS_OK)

          // stderr is a different pipe from the reply socket, so this report's line can land after
          // its reply: wait for it before marking where the malformed frames start.
          for (let i = 0; i < 200 && !stderr.includes('ver=SteamUser024'); i++)
            await new Promise((r) => setTimeout(r, 10))
          expect(stderr).toMatch(/NOVER .*ver=SteamUser024/)

          const before = stderr.length
          expect(
            (await sendFrameOnSocket(socket, verFrame(2, Buffer.alloc(0))))
              .status
          ).toBe(STATUS_ERR)
          expect(
            (
              await sendFrameOnSocket(
                socket,
                verFrame(3, Buffer.alloc(129, 0x41))
              )
            ).status
          ).toBe(STATUS_ERR)
          expect(
            (
              await sendFrameOnSocket(
                socket,
                verFrame(4, Buffer.from('abc', 'ascii'), 50)
              )
            ).status
          ).toBe(STATUS_ERR)
          expect(
            (
              await sendFrameOnSocket(
                socket,
                encodeRequest(
                  5,
                  CONTROL_ORDINAL,
                  CONTROL_SLOT.reportVersion,
                  Buffer.from([1, 2])
                )
              )
            ).status
          ).toBe(STATUS_ERR)
          await new Promise((r) => setTimeout(r, 100))
          expect(stderr.slice(before)).not.toMatch(/NOVER/)

          const dirty = await sendFrameOnSocket(
            socket,
            verFrame(6, Buffer.from('Bad\nFAKE\x01Line', 'latin1'))
          )
          expect(dirty.status).toBe(STATUS_OK)
        } finally {
          socket.destroy()
        }

        await new Promise((r) => setTimeout(r, 100))
        expect(stderr).toMatch(
          /NOVER {2}flat lookup ver=SteamUser024 served=no/
        )
        expect(stderr).toMatch(
          /NOVER {2}flat lookup ver=Bad\?FAKE\?Line served=no/
        )
        expect(stderr).not.toMatch(/Bad\n/)
        expect(stderr).not.toMatch(/CALL/)
      } finally {
        child.kill()
      }
    }, 15000)

    // 53-13 WR-06 (T-53-47): the helper caps logged NOVER lines at 16 per
    // process whatever a peer sends; further frames still answer STATUS_OK.
    test('REPORT_VERSION logs at most 16 NOVER lines and still answers STATUS_OK', async () => {
      const stageDir = mkdtempSync(join(profile.root, 'nover-cap-'))
      const child = spawn(
        compiledHelperPath,
        ['--appid', '480', '--port', '0'],
        {
          cwd: stageDir,
          stdio: ['ignore', 'pipe', 'pipe'],
          env: authedEnv()
        }
      )
      let stderr = ''
      child.stderr?.on('data', (data: Buffer) => {
        stderr += data.toString()
      })
      try {
        const port = await new Promise<number>((resolvePromise, reject) => {
          const timeout = setTimeout(
            () => reject(new Error(`no LISTEN line -- stderr: ${stderr}`)),
            5000
          )
          const poll = setInterval(() => {
            const m = /LISTEN 127\.0\.0\.1:(\d+)/.exec(stderr)
            if (m) {
              clearInterval(poll)
              clearTimeout(timeout)
              resolvePromise(Number(m[1]))
            }
          }, 25)
        })
        const socket = new Socket()
        await new Promise<void>((res, rej) => {
          socket.once('error', rej)
          socket.connect(port, '127.0.0.1', () => res())
        })
        await authenticate(socket)
        try {
          for (let i = 0; i < 20; i++) {
            const bytes = Buffer.from(`SteamFake${i}`, 'ascii')
            const len = Buffer.alloc(4)
            len.writeUInt32LE(bytes.length, 0)
            const res = await sendFrameOnSocket(
              socket,
              encodeRequest(
                i + 1,
                CONTROL_ORDINAL,
                CONTROL_SLOT.reportVersion,
                Buffer.concat([len, bytes])
              )
            )
            expect(res.status).toBe(STATUS_OK)
          }
        } finally {
          socket.destroy()
        }
        await new Promise((r) => setTimeout(r, 100))
        expect(stderr.match(/NOVER {2}flat lookup ver=/g)).toHaveLength(16)
      } finally {
        child.kill()
      }
    }, 15000)

    // quick 261025-kax (D-53-15, T-kax-01/03/04): CONTROL REPORT_INIT logs a
    // GINIT line for the game's own SteamAPI_Init, answers pre-init, rejects
    // malformed frames without logging, caps at 8, never logs CALL or INIT.
    test('REPORT_INIT logs GINIT, rejects malformed frames, caps at 8, never logs CALL or INIT', async () => {
      const stageDir = mkdtempSync(join(profile.root, 'report-init-'))
      const child = spawn(
        compiledHelperPath,
        ['--appid', '480', '--port', '0'],
        {
          cwd: stageDir,
          stdio: ['ignore', 'pipe', 'pipe'],
          env: authedEnv()
        }
      )
      let stderr = ''
      child.stderr?.on('data', (data: Buffer) => {
        stderr += data.toString()
      })
      const initFrame = (requestId: number, fn: number, ret: number) => {
        const b = Buffer.alloc(8)
        b.writeUInt32LE(fn, 0)
        b.writeInt32LE(ret, 4)
        return encodeRequest(
          requestId,
          CONTROL_ORDINAL,
          CONTROL_SLOT.reportInit,
          b
        )
      }
      try {
        const port = await new Promise<number>((resolvePromise, reject) => {
          const timeout = setTimeout(
            () => reject(new Error(`no LISTEN line -- stderr: ${stderr}`)),
            5000
          )
          const poll = setInterval(() => {
            const m = /LISTEN 127\.0\.0\.1:(\d+)/.exec(stderr)
            if (m) {
              clearInterval(poll)
              clearTimeout(timeout)
              resolvePromise(Number(m[1]))
            }
          }, 25)
        })
        const socket = new Socket()
        await new Promise<void>((res, rej) => {
          socket.once('error', rej)
          socket.connect(port, '127.0.0.1', () => res())
        })
        await authenticate(socket)
        // The helper's own startup init logs INIT; only frames sent from here
        // on must add none.
        const afterStartup = stderr.length
        try {
          expect(
            (await sendFrameOnSocket(socket, initFrame(1, 0, 1))).status
          ).toBe(STATUS_OK)
          expect(
            (await sendFrameOnSocket(socket, initFrame(2, 1, 0))).status
          ).toBe(STATUS_OK)
          expect(
            (await sendFrameOnSocket(socket, initFrame(3, 1, 2))).status
          ).toBe(STATUS_OK)
          await new Promise((r) => setTimeout(r, 100))
          // WR-02: the helper's READY marker follows LISTEN and precedes accept
          // (a frame is only answered once accept runs).
          expect(stderr).toMatch(
            /READY {2}init=(ok|failed|dylib-missing) appid=\d+\n/
          )
          expect(stderr.indexOf('READY  init=')).toBeGreaterThan(
            stderr.indexOf('LISTEN 127.0.0.1:')
          )
          expect(stderr).toMatch(
            /GINIT {2}fn=SteamAPI_Init ret=1 ok=1 session=0\n/
          )
          expect(stderr).toMatch(
            /GINIT {2}fn=SteamInternal_SteamAPI_Init ret=0 ok=1 session=0\n/
          )
          expect(stderr).toMatch(
            /GINIT {2}fn=SteamInternal_SteamAPI_Init ret=2 ok=0 session=0\n/
          )

          const before = stderr.length
          expect(
            (await sendFrameOnSocket(socket, initFrame(4, 4, 1))).status
          ).toBe(STATUS_ERR)
          expect(
            (
              await sendFrameOnSocket(
                socket,
                encodeRequest(
                  5,
                  CONTROL_ORDINAL,
                  CONTROL_SLOT.reportInit,
                  Buffer.from([1, 2, 3, 4])
                )
              )
            ).status
          ).toBe(STATUS_ERR)
          expect(
            (
              await sendFrameOnSocket(
                socket,
                encodeRequest(
                  6,
                  CONTROL_ORDINAL,
                  CONTROL_SLOT.reportInit,
                  Buffer.alloc(0)
                )
              )
            ).status
          ).toBe(STATUS_ERR)
          await new Promise((r) => setTimeout(r, 100))
          expect(stderr.slice(before)).not.toMatch(/GINIT/)

          for (let i = 0; i < 12; i++) {
            const res = await sendFrameOnSocket(socket, initFrame(10 + i, 0, 1))
            expect(res.status).toBe(STATUS_OK)
          }
        } finally {
          socket.destroy()
        }
        await new Promise((r) => setTimeout(r, 100))
        expect(stderr.match(/GINIT {2}fn=/g)).toHaveLength(8)
        expect(stderr).not.toMatch(/CALL/)
        expect(stderr.slice(afterStartup)).not.toMatch(/ INIT /)
      } finally {
        child.kill()
      }
    }, 15000)

    // quick 261027-ijs: CONTROL REPORT_NULL_SRET (slot 7) logs NULLSRET for the
    // first call of a per-version x64 sret null-object slot.
    test('REPORT_NULL_SRET logs NULLSRET, rejects malformed frames, sanitises, caps at 64, never logs CALL', async () => {
      const stageDir = mkdtempSync(join(profile.root, 'report-nullsret-'))
      const child = spawn(
        compiledHelperPath,
        ['--appid', '480', '--port', '0'],
        {
          cwd: stageDir,
          stdio: ['ignore', 'pipe', 'pipe'],
          env: authedEnv()
        }
      )
      let stderr = ''
      child.stderr?.on('data', (data: Buffer) => {
        stderr += data.toString()
      })
      const rawFrame = (
        requestId: number,
        slot: number,
        size: number,
        vlen: number,
        ver: Buffer
      ) => {
        const b = Buffer.alloc(12)
        b.writeUInt32LE(slot, 0)
        b.writeUInt32LE(size, 4)
        b.writeUInt32LE(vlen, 8)
        return encodeRequest(
          requestId,
          CONTROL_ORDINAL,
          CONTROL_SLOT.reportNullSret,
          Buffer.concat([b, ver])
        )
      }
      const frame = (
        requestId: number,
        slot: number,
        size: number,
        v: string
      ) => rawFrame(requestId, slot, size, Buffer.byteLength(v), Buffer.from(v))
      try {
        const port = await new Promise<number>((resolvePromise, reject) => {
          const timeout = setTimeout(
            () => reject(new Error(`no LISTEN line -- stderr: ${stderr}`)),
            5000
          )
          const poll = setInterval(() => {
            const m = /LISTEN 127\.0\.0\.1:(\d+)/.exec(stderr)
            if (m) {
              clearInterval(poll)
              clearTimeout(timeout)
              resolvePromise(Number(m[1]))
            }
          }, 25)
        })
        const socket = new Socket()
        await new Promise<void>((res, rej) => {
          socket.once('error', rej)
          socket.connect(port, '127.0.0.1', () => res())
        })
        await authenticate(socket)
        try {
          expect(
            (
              await sendFrameOnSocket(
                socket,
                frame(1, 12, 16, 'SteamController003')
              )
            ).status
          ).toBe(STATUS_OK)
          await new Promise((r) => setTimeout(r, 100))
          expect(stderr).toMatch(
            /NULLSRET SteamController003 slot=12 size=16\n/
          )

          const before = stderr.length
          const bad = [
            // argLen < 12
            encodeRequest(
              2,
              CONTROL_ORDINAL,
              CONTROL_SLOT.reportNullSret,
              Buffer.alloc(8)
            ),
            rawFrame(3, 1, 16, 0, Buffer.alloc(0)),
            rawFrame(4, 1, 16, 129, Buffer.alloc(129, 0x41)),
            // vlen larger than the bytes supplied
            rawFrame(5, 1, 16, 10, Buffer.from('abc')),
            frame(6, 256, 16, 'Bad'),
            frame(7, 1, 0, 'Bad'),
            frame(8, 1, 4097, 'Bad')
          ]
          for (const f of bad) {
            expect((await sendFrameOnSocket(socket, f)).status).toBe(STATUS_ERR)
          }
          await new Promise((r) => setTimeout(r, 100))
          expect(stderr.slice(before)).not.toMatch(/NULLSRET/)

          // Control bytes in the version never reach the log raw.
          expect(
            (await sendFrameOnSocket(socket, frame(9, 3, 8, 'Evil\nFAKE  x')))
              .status
          ).toBe(STATUS_OK)
          await new Promise((r) => setTimeout(r, 100))
          expect(stderr).toMatch(/NULLSRET Evil\?FAKE {2}x slot=3 size=8\n/)
          expect(stderr).not.toContain('Evil\nFAKE')

          for (let i = 0; i < 80; i++) {
            const res = await sendFrameOnSocket(
              socket,
              frame(20 + i, 5, 8, 'V')
            )
            expect(res.status).toBe(STATUS_OK)
          }
        } finally {
          socket.destroy()
        }
        await new Promise((r) => setTimeout(r, 100))
        expect(stderr.match(/NULLSRET /g)).toHaveLength(64)
        expect(stderr).not.toMatch(/CALL/)
      } finally {
        child.kill()
      }
    }, 20000)

    // quick 261027-jgs: CONTROL REPORT_STUB_CALL (slot 8) logs STUBCALL for the
    // first call of each locally-answered method / x64 null-object slot.
    test('REPORT_STUB_CALL logs STUBCALL, rejects malformed frames, sanitises, caps at 256 with one cap line, never logs CALL', async () => {
      const STUBCALL_MAX = 256
      const stageDir = mkdtempSync(join(profile.root, 'report-stubcall-'))
      const child = spawn(
        compiledHelperPath,
        ['--appid', '480', '--port', '0'],
        {
          cwd: stageDir,
          stdio: ['ignore', 'pipe', 'pipe'],
          env: authedEnv()
        }
      )
      let stderr = ''
      child.stderr?.on('data', (data: Buffer) => {
        stderr += data.toString()
      })
      const rawBlob = (
        kind: number,
        slot: number,
        vlen: number,
        mlen: number,
        tail: Buffer
      ) => {
        const b = Buffer.alloc(16)
        b.writeUInt32LE(kind, 0)
        b.writeUInt32LE(slot, 4)
        b.writeUInt32LE(vlen, 8)
        b.writeUInt32LE(mlen, 12)
        return Buffer.concat([b, tail])
      }
      const req = (id: number, blob: Buffer) =>
        encodeRequest(id, CONTROL_ORDINAL, CONTROL_SLOT.reportStubCall, blob)
      const frame = (
        id: number,
        kind: number,
        slot: number,
        ver: string,
        method: string
      ) => req(id, stubCallBlob(kind, slot, ver, method))
      try {
        const port = await new Promise<number>((resolvePromise, reject) => {
          const timeout = setTimeout(
            () => reject(new Error(`no LISTEN line -- stderr: ${stderr}`)),
            5000
          )
          const poll = setInterval(() => {
            const m = /LISTEN 127\.0\.0\.1:(\d+)/.exec(stderr)
            if (m) {
              clearInterval(poll)
              clearTimeout(timeout)
              resolvePromise(Number(m[1]))
            }
          }, 25)
        })
        const socket = new Socket()
        await new Promise<void>((res, rej) => {
          socket.once('error', rej)
          socket.connect(port, '127.0.0.1', () => res())
        })
        await authenticate(socket)
        try {
          const V = 'STEAMAPPS_INTERFACE_VERSION008'
          for (const [i, kind, name] of [
            [1, 0, 'stub'],
            [2, 1, 'fallback'],
            [3, 2, 'offpath']
          ] as const) {
            expect(
              (
                await sendFrameOnSocket(
                  socket,
                  frame(i, kind, 4, V, 'GetDLCCount')
                )
              ).status
            ).toBe(STATUS_OK)
            await new Promise((r) => setTimeout(r, 50))
            expect(stderr).toContain(
              ` STUBCALL ${V}.GetDLCCount slot=4 kind=${name}\n`
            )
          }
          expect(
            (
              await sendFrameOnSocket(
                socket,
                frame(4, 3, 12, 'STEAMREMOTESTORAGE_INTERFACE_VERSION014', '')
              )
            ).status
          ).toBe(STATUS_OK)
          await new Promise((r) => setTimeout(r, 50))
          expect(stderr).toMatch(
            /STUBCALL STEAMREMOTESTORAGE_INTERFACE_VERSION014 slot=12 kind=null\n/
          )

          const before = stderr.length
          const ok = Buffer.from('Ver')
          const meth = Buffer.from('Meth')
          const bad = [
            req(10, Buffer.alloc(15)),
            req(11, rawBlob(4, 1, 3, 4, Buffer.concat([ok, meth]))),
            req(12, rawBlob(0, 256, 3, 4, Buffer.concat([ok, meth]))),
            req(13, rawBlob(0, 1, 0, 4, meth)),
            req(
              14,
              rawBlob(
                0,
                1,
                129,
                4,
                Buffer.concat([Buffer.alloc(129, 0x41), meth])
              )
            ),
            req(
              15,
              rawBlob(
                0,
                1,
                3,
                129,
                Buffer.concat([ok, Buffer.alloc(129, 0x41)])
              )
            ),
            // vlen + mlen larger than the bytes supplied
            req(
              16,
              rawBlob(0, 1, 3, 10, Buffer.concat([ok, Buffer.from('ab')]))
            ),
            // kind 3 must have an empty method
            req(17, rawBlob(3, 1, 3, 4, Buffer.concat([ok, meth]))),
            // kind 0-2 must carry a method
            req(18, rawBlob(0, 1, 3, 0, ok)),
            req(19, rawBlob(2, 1, 3, 0, ok))
          ]
          for (const f of bad) {
            expect((await sendFrameOnSocket(socket, f)).status).toBe(STATUS_ERR)
          }
          await new Promise((r) => setTimeout(r, 100))
          expect(stderr.slice(before)).not.toMatch(/STUBCALL/)

          // Control bytes never reach the log raw.
          expect(
            (
              await sendFrameOnSocket(
                socket,
                frame(30, 0, 3, 'Evil\nFAKE  x', 'Me\nth')
              )
            ).status
          ).toBe(STATUS_OK)
          await new Promise((r) => setTimeout(r, 100))
          expect(stderr).toMatch(
            /STUBCALL Evil\?FAKE {2}x\.Me\?th slot=3 kind=stub\n/
          )
          expect(stderr).not.toContain('Evil\nFAKE')

          for (let i = 0; i < STUBCALL_MAX + 5; i++) {
            const res = await sendFrameOnSocket(
              socket,
              frame(100 + i, 0, 5, 'V', 'M')
            )
            expect(res.status).toBe(STATUS_OK)
          }
        } finally {
          socket.destroy()
        }
        await new Promise((r) => setTimeout(r, 100))
        const lines = stderr.split('\n').filter((l) => /STUBCALL /.test(l))
        expect(lines).toHaveLength(STUBCALL_MAX + 1)
        expect(lines[lines.length - 1]).toMatch(
          /STUBCALL cap of 256 reached; later first calls are not logged$/
        )
        expect(stderr).not.toMatch(/\] CALL /)
      } finally {
        child.kill()
      }
    }, 30000)

    // Phase 55 (55-03, P55-5): CONTROL DRAIN (slot 6) answers OK count 0 with
    // no Steam, rejects args, and fabricates nothing.
    test('DRAIN answers OK count 0 when not inited, rejects args, and fabricates nothing (P55-5)', async () => {
      const stageDir = mkdtempSync(join(profile.root, 'drain-'))
      const child = spawn(
        compiledHelperPath,
        ['--appid', '480', '--port', '0'],
        {
          cwd: stageDir,
          stdio: ['ignore', 'pipe', 'pipe'],
          env: authedEnv()
        }
      )
      let stderr = ''
      child.stderr?.on('data', (data: Buffer) => {
        stderr += data.toString()
      })
      try {
        const port = await new Promise<number>((resolvePromise, reject) => {
          const timeout = setTimeout(
            () => reject(new Error(`no LISTEN line -- stderr: ${stderr}`)),
            5000
          )
          const poll = setInterval(() => {
            const m = /LISTEN 127\.0\.0\.1:(\d+)/.exec(stderr)
            if (m) {
              clearInterval(poll)
              clearTimeout(timeout)
              resolvePromise(Number(m[1]))
            }
          }, 25)
        })
        const socket = new Socket()
        await new Promise<void>((res, rej) => {
          socket.once('error', rej)
          socket.connect(port, '127.0.0.1', () => res())
        })
        await authenticate(socket)
        try {
          for (const id of [1, 2]) {
            const res = await sendFrameOnSocket(
              socket,
              encodeRequest(id, CONTROL_ORDINAL, CONTROL_SLOT.drainCallbacks)
            )
            expect(res.status).toBe(STATUS_OK)
            expect(Buffer.from(res.retBlob).equals(Buffer.alloc(4))).toBe(true)
          }
          const withArgs = await sendFrameOnSocket(
            socket,
            encodeRequest(
              3,
              CONTROL_ORDINAL,
              CONTROL_SLOT.drainCallbacks,
              Buffer.from([1])
            )
          )
          expect(withArgs.status).toBe(STATUS_ERR)
          const health = await sendFrameOnSocket(
            socket,
            encodeRequest(4, CONTROL_ORDINAL, CONTROL_SLOT.health)
          )
          expect(health.status).toBe(STATUS_OK)
          const slot7 = await sendFrameOnSocket(
            socket,
            encodeRequest(5, CONTROL_ORDINAL, 7)
          )
          expect(slot7.status).toBe(STATUS_ERR)
        } finally {
          socket.destroy()
        }
        await new Promise((r) => setTimeout(r, 100))
        expect(stderr).not.toMatch(/CBQ/)
      } finally {
        child.kill()
      }
    }, 15000)

    // ── Phase 55 WR-03: per-connection authentication ─────────────────────
    // Real compiled helper, spawned with a known secret in env (or none).
    const startAuthHelper = async (prefix: string, env: NodeJS.ProcessEnv) => {
      const stageDir = mkdtempSync(join(profile.root, prefix))
      const child = spawn(
        compiledHelperPath,
        ['--appid', '480', '--port', '0'],
        { cwd: stageDir, stdio: ['ignore', 'pipe', 'pipe'], env }
      )
      let stderr = ''
      child.stderr?.on('data', (data: Buffer) => {
        stderr += data.toString()
      })
      const port = await new Promise<number>((resolvePromise, reject) => {
        const timeout = setTimeout(
          () => reject(new Error(`no LISTEN line -- stderr: ${stderr}`)),
          5000
        )
        const poll = setInterval(() => {
          const m = /LISTEN 127\.0\.0\.1:(\d+)/.exec(stderr)
          if (m) {
            clearInterval(poll)
            clearTimeout(timeout)
            resolvePromise(Number(m[1]))
          }
        }, 25)
      })
      const connect = async () => {
        const socket = new Socket()
        await new Promise<void>((res, rej) => {
          socket.once('error', rej)
          socket.connect(port, '127.0.0.1', () => res())
        })
        return socket
      }
      return { child, port, connect, getStderr: () => stderr }
    }
    const settle = () => new Promise((r) => setTimeout(r, 150))
    const drainFrame = (id: number) =>
      encodeRequest(id, CONTROL_ORDINAL, CONTROL_SLOT.drainCallbacks)

    test('WR-03: an unauthenticated socket gets HEALTH only -- DRAIN and every other slot/ordinal is refused, connection stays open, no CALL/NOVER/GINIT/FWD', async () => {
      const h = await startAuthHelper('wr03-unauth-', authedEnv())
      try {
        const socket = await h.connect()
        const before = h.getStderr().length
        try {
          expect(
            (await sendFrameOnSocket(socket, encodeControl(1, 'health'))).status
          ).toBe(STATUS_OK)
          const drain = await sendFrameOnSocket(socket, drainFrame(2))
          expect(drain.status).toBe(STATUS_ERR)
          expect(drain.retBlob).toHaveLength(0)
          expect(
            (await sendFrameOnSocket(socket, encodeControl(3, 'whoami'))).status
          ).toBe(STATUS_ERR)
          const nameBlob = Buffer.concat([
            Buffer.from([4, 0, 0, 0]),
            Buffer.from('abcd')
          ])
          const nullSretBlob = Buffer.concat([
            Buffer.from([1, 0, 0, 0, 16, 0, 0, 0, 4, 0, 0, 0]),
            Buffer.from('abcd')
          ])
          for (const [id, slot, blob] of [
            [5, CONTROL_SLOT.reportVersion, nameBlob],
            [6, CONTROL_SLOT.reportInit, Buffer.alloc(8)],
            [9, CONTROL_SLOT.reportNullSret, nullSretBlob],
            [10, CONTROL_SLOT.reportStubCall, stubCallBlob(0, 4, 'abcd', 'M')],
            [11, CONTROL_SLOT.requestCurrentStats, Buffer.alloc(0)],
            [12, CONTROL_SLOT.reportCbDispatch, cbDispatchBlob(1101, 1, 0)],
            [13, CONTROL_SLOT.drainCallResults, Buffer.alloc(0)],
            [14, CONTROL_SLOT.drainServerEvents, Buffer.alloc(0)]
          ] as const) {
            expect(
              (
                await sendFrameOnSocket(
                  socket,
                  encodeRequest(id, CONTROL_ORDINAL, slot, blob)
                )
              ).status
            ).toBe(STATUS_ERR)
          }
          expect(
            (await sendFrameOnSocket(socket, encodeRequest(7, 0, 0))).status
          ).toBe(STATUS_ERR)
          // Still open and still serving HEALTH.
          expect(
            (await sendFrameOnSocket(socket, encodeControl(8, 'health'))).status
          ).toBe(STATUS_OK)
        } finally {
          socket.destroy()
        }
        await settle()
        const added = h.getStderr().slice(before)
        expect(added).not.toMatch(
          /CALL|NOVER|GINIT|FWD|NULLSRET|STUBCALL|STATS|CBDISP/
        )
        expect(added).toMatch(/AUTH {1,}refused/)
        expect(h.getStderr()).not.toContain(TEST_SECRET)
      } finally {
        h.child.kill()
      }
    }, 15000)

    // quick 261027-k51: CONTROL REQUEST_CURRENT_STATS (slot 9) and
    // REPORT_CB_DISPATCH (slot 10). The live 1101 path (a real Steam session
    // yielding UserStatsReceived_t, RequestUserStats, the repack and the
    // CBDISP report) needs a signed-in Steam and is proven by the operator
    // run, not here; this covers the wire contract with no session.
    test('REQUEST_CURRENT_STATS (slot 9): refused unauthenticated, rejects args, logs STATS session=0, caps at 32 plus one cap line, never logs CALL', async () => {
      const h = await startAuthHelper('k51-stats-', authedEnv())
      try {
        const socket = await h.connect()
        const req = (id: number, blob = Buffer.alloc(0)) =>
          encodeRequest(
            id,
            CONTROL_ORDINAL,
            CONTROL_SLOT.requestCurrentStats,
            blob
          )
        try {
          const refused = await sendFrameOnSocket(socket, req(1))
          expect(refused.status).toBe(STATUS_ERR)
          expect(refused.retBlob).toHaveLength(0)
          await authenticate(socket)
          const before = h.getStderr().length
          expect(
            (await sendFrameOnSocket(socket, req(2, Buffer.from([1])))).status
          ).toBe(STATUS_ERR)
          await settle()
          expect(h.getStderr().slice(before)).not.toMatch(/STATS/)
          const ok = await sendFrameOnSocket(socket, req(3))
          expect(ok.status).toBe(STATUS_OK)
          expect(ok.retBlob).toHaveLength(0)
          await settle()
          expect(h.getStderr()).toMatch(/ STATS {2,}request session=0\n/)
          for (let i = 0; i < 40; i++) {
            expect((await sendFrameOnSocket(socket, req(10 + i))).status).toBe(
              STATUS_OK
            )
          }
        } finally {
          socket.destroy()
        }
        await settle()
        const lines = h
          .getStderr()
          .split('\n')
          .filter((l) => / STATS /.test(l))
        expect(lines).toHaveLength(33)
        expect(lines[32]).toMatch(/STATS {2,}cap of 32 reached/)
        expect(h.getStderr()).not.toMatch(/\] CALL /)
      } finally {
        h.child.kill()
      }
    }, 30000)

    test('REPORT_CB_REGISTER (slot 15): refused unauthenticated, rejects malformed frames silently, logs CBREG once per id, manual-dispatch once, caps at 32, never logs CALL', async () => {
      const h = await startAuthHelper('qvp-cbreg-', authedEnv())
      try {
        const socket = await h.connect()
        const req = (id: number, blob: Buffer) =>
          encodeRequest(
            id,
            CONTROL_ORDINAL,
            CONTROL_SLOT.reportCbRegister,
            blob
          )
        try {
          expect(
            (await sendFrameOnSocket(socket, req(1, cbRegisterBlob(1298, 0))))
              .status
          ).toBe(STATUS_ERR)
          await authenticate(socket)
          const before = h.getStderr().length
          const bad = [
            req(2, Buffer.alloc(0)),
            req(3, Buffer.alloc(7)),
            req(4, Buffer.alloc(9)),
            req(5, cbRegisterBlob(0, 0)),
            req(6, cbRegisterBlob(-5, 0)),
            req(7, cbRegisterBlob(1298, 2)),
            req(8, cbRegisterBlob(7, 1))
          ]
          for (const f of bad) {
            expect((await sendFrameOnSocket(socket, f)).status).toBe(STATUS_ERR)
          }
          await settle()
          expect(h.getStderr().slice(before)).not.toMatch(/CBREG/)
          // A listed id is silent.
          expect(
            (await sendFrameOnSocket(socket, req(9, cbRegisterBlob(1101, 0))))
              .status
          ).toBe(STATUS_OK)
          await settle()
          expect(h.getStderr().slice(before)).not.toMatch(/CBREG/)
          for (const rid of [10, 11]) {
            expect(
              (
                await sendFrameOnSocket(
                  socket,
                  req(rid, cbRegisterBlob(1298, 0))
                )
              ).status
            ).toBe(STATUS_OK)
          }
          for (const rid of [12, 13]) {
            expect(
              (await sendFrameOnSocket(socket, req(rid, cbRegisterBlob(0, 1))))
                .status
            ).toBe(STATUS_OK)
          }
          for (let i = 0; i < 40; i++) {
            expect(
              (
                await sendFrameOnSocket(
                  socket,
                  req(100 + i, cbRegisterBlob(5000 + i, 0))
                )
              ).status
            ).toBe(STATUS_OK)
          }
        } finally {
          socket.destroy()
        }
        await settle()
        const log = h.getStderr()
        expect(
          log.match(/ CBREG +iCallback=1298 role=game path=register\n/g) ?? []
        ).toHaveLength(1)
        expect(
          log.match(
            / CBREG +role=game path=manual-dispatch registration=unobservable\n/g
          ) ?? []
        ).toHaveLength(1)
        // 1298 took one of the 32 table slots; the cap is on distinct ids.
        expect(
          log.match(/CBREG +iCallback=\d+ role=game path=register/g)
        ).toHaveLength(32)
        expect(log).not.toMatch(/\] CALL /)
      } finally {
        h.child.kill()
      }
    }, 30000)

    test('REPORT_CB_DISPATCH (slot 10): refused unauthenticated, rejects malformed frames without logging, logs CBDISP, caps at 32 plus one cap line, never logs CALL', async () => {
      const h = await startAuthHelper('k51-cbdisp-', authedEnv())
      try {
        const socket = await h.connect()
        const req = (id: number, blob: Buffer) =>
          encodeRequest(
            id,
            CONTROL_ORDINAL,
            CONTROL_SLOT.reportCbDispatch,
            blob
          )
        try {
          expect(
            (
              await sendFrameOnSocket(
                socket,
                req(1, cbDispatchBlob(1101, 1, 0))
              )
            ).status
          ).toBe(STATUS_ERR)
          await authenticate(socket)
          const before = h.getStderr().length
          const bad = [
            req(2, Buffer.alloc(0)),
            req(3, Buffer.alloc(11)),
            req(4, Buffer.alloc(13)),
            req(5, cbDispatchBlob(163, 1, 0)),
            req(6, cbDispatchBlob(0, 1, 0)),
            req(7, cbDispatchBlob(1101, 1, 2)),
            req(8, cbDispatchBlob(1101, 513, 0)),
            req(12, cbDispatchBlob(513, 1, 3)),
            req(13, cbDispatchBlob(513, 2, 2))
          ]
          for (const f of bad) {
            expect((await sendFrameOnSocket(socket, f)).status).toBe(STATUS_ERR)
          }
          await settle()
          expect(h.getStderr().slice(before)).not.toMatch(/CBDISP/)
          expect(
            (
              await sendFrameOnSocket(
                socket,
                req(9, cbDispatchBlob(1101, 1, 0))
              )
            ).status
          ).toBe(STATUS_OK)
          expect(
            (
              await sendFrameOnSocket(
                socket,
                req(10, cbDispatchBlob(1101, 0, 1))
              )
            ).status
          ).toBe(STATUS_OK)
          expect(
            (
              await sendFrameOnSocket(
                socket,
                req(11, cbDispatchBlob(168, 2, 0))
              )
            ).status
          ).toBe(STATUS_OK)
          await settle()
          const log = h.getStderr()
          expect(log).toMatch(/ CBDISP iCallback=1101 targets=1 held=0\n/)
          expect(log).toMatch(/ CBDISP iCallback=1101 targets=0 held=1\n/)
          expect(log).toMatch(/ CBDISP iCallback=168 targets=2 held=0\n/)
          expect(
            (
              await sendFrameOnSocket(
                socket,
                req(14, cbDispatchBlob(513, 1, 2))
              )
            ).status
          ).toBe(STATUS_OK)
          await settle()
          expect(h.getStderr()).toMatch(
            / CBDISP iCallback=513 targets=1 src=callresult\n/
          )
          for (let i = 0; i < 40; i++) {
            expect(
              (
                await sendFrameOnSocket(
                  socket,
                  req(100 + i, cbDispatchBlob(1101, 1, 0))
                )
              ).status
            ).toBe(STATUS_OK)
          }
          // The budget is per id: 168 is still logged after 1101 hit its cap.
          expect(
            (
              await sendFrameOnSocket(
                socket,
                req(200, cbDispatchBlob(168, 2, 0))
              )
            ).status
          ).toBe(STATUS_OK)
        } finally {
          socket.destroy()
        }
        await settle()
        const lines = h
          .getStderr()
          .split('\n')
          .filter((l) => / CBDISP /.test(l))
        expect(
          lines.filter((l) => /CBDISP iCallback=1101 /.test(l))
        ).toHaveLength(4)
        expect(
          lines.filter((l) => /CBDISP cap reached iCallback=1101/.test(l))
        ).toHaveLength(1)
        expect(
          lines.filter((l) => /CBDISP iCallback=168 /.test(l))
        ).toHaveLength(2)
        expect(h.getStderr()).not.toMatch(/\] CALL /)
      } finally {
        h.child.kill()
      }
    }, 30000)

    test('58-07 DRAIN_CALL_RESULTS (slot 11): refused unauthenticated, argLen 0 only, empty reply when idle, slot 10 takes call-result ids, NET/CBQ formats carry no %s', async () => {
      const h = await startAuthHelper('p58-cr-', authedEnv())
      try {
        const socket = await h.connect()
        const slot11 = (id: number, blob = Buffer.alloc(0)) =>
          encodeRequest(
            id,
            CONTROL_ORDINAL,
            CONTROL_SLOT.drainCallResults,
            blob
          )
        const slot10 = (id: number, cb: number) =>
          encodeRequest(
            id,
            CONTROL_ORDINAL,
            CONTROL_SLOT.reportCbDispatch,
            cbDispatchBlob(cb, 1, 0)
          )
        try {
          expect((await sendFrameOnSocket(socket, slot11(1))).status).toBe(
            STATUS_ERR
          )
          await authenticate(socket)
          const idle = await sendFrameOnSocket(socket, slot11(2))
          expect(idle.status).toBe(STATUS_OK)
          expect(Buffer.from(idle.retBlob).equals(Buffer.alloc(4))).toBe(true)
          expect(
            (await sendFrameOnSocket(socket, slot11(3, Buffer.alloc(4)))).status
          ).toBe(STATUS_ERR)
          expect((await sendFrameOnSocket(socket, slot10(4, 513))).status).toBe(
            STATUS_OK
          )
          expect((await sendFrameOnSocket(socket, slot10(5, 504))).status).toBe(
            STATUS_OK
          )
          expect(
            (await sendFrameOnSocket(socket, slot10(6, 9999))).status
          ).toBe(STATUS_ERR)
        } finally {
          socket.destroy()
        }
      } finally {
        h.child.kill()
      }
    }, 30000)

    test('58-20 DRAIN_SERVER_EVENTS (slot 12): refused before HELLO, argLen 0 only, [u32 0] when idle, unknown slot 14 refused', async () => {
      const h = await startAuthHelper('p58-mms-', authedEnv())
      try {
        const socket = await h.connect()
        const slot12 = (id: number, blob = Buffer.alloc(0)) =>
          encodeRequest(
            id,
            CONTROL_ORDINAL,
            CONTROL_SLOT.drainServerEvents,
            blob
          )
        try {
          expect((await sendFrameOnSocket(socket, slot12(1))).status).toBe(
            STATUS_ERR
          )
          await authenticate(socket)
          const idle = await sendFrameOnSocket(socket, slot12(2))
          expect(idle.status).toBe(STATUS_OK)
          expect(Buffer.from(idle.retBlob).equals(Buffer.alloc(4))).toBe(true)
          expect(
            (await sendFrameOnSocket(socket, slot12(3, Buffer.alloc(4)))).status
          ).toBe(STATUS_ERR)
          expect(
            (
              await sendFrameOnSocket(
                socket,
                encodeRequest(4, CONTROL_ORDINAL, 14)
              )
            ).status
          ).toBe(STATUS_ERR)
        } finally {
          socket.destroy()
        }
      } finally {
        h.child.kill()
      }
    }, 30000)

    test('58-20 source pins: slot 12 is defined, never sleeps or logs, and no gl_mms_* function accepts a Windows pointer', () => {
      const raw = readFileSync(HELPER_SOURCE_PATH, 'utf8')
      const src = raw
        .replace(/\/\*[\s\S]*?\*\//g, '')
        .replace(/^\s*\/\/.*$/gm, '')
      expect(raw).toContain('#define CONTROL_SLOT_DRAIN_SERVER_EVENTS 12')
      const start = src.indexOf('slot == CONTROL_SLOT_DRAIN_SERVER_EVENTS')
      const end = src.indexOf(
        'send_response(fd, requestId, STATUS_ERR, NULL, 0); // unknown control slot'
      )
      expect(start).toBeGreaterThan(-1)
      expect(end).toBeGreaterThan(start)
      const handler = src.slice(start, end)
      expect(handler).not.toContain('usleep')
      expect(handler).not.toContain('logts')
      expect(handler).toContain('argLen != 0')
      // The custom request functions decode integers and fixed string slots only.
      const mmsStart = src.indexOf('int gl_mms_request_list(')
      const mmsEnd = src.indexOf('static void sanitize_ver')
      expect(mmsStart).toBeGreaterThan(-1)
      expect(mmsEnd).toBeGreaterThan(mmsStart)
      const mms = src.slice(mmsStart, mmsEnd)
      for (const m of mms.matchAll(/memcpy\(&(\w+), args/g)) {
        expect(mms).toMatch(
          new RegExp(`(?:uint32_t|int32_t|uint64_t)[^;]*\\b${m[1]}\\b`)
        )
      }
      expect(mms).not.toMatch(
        /\(void \*\)args|\(uintptr_t\)args|\*\(void \*\*\)/
      )
      // A decoded handle reaches Mac Steam only after the issued-handle check.
      const det = mms.slice(mms.indexOf('int gl_mms_get_server_details('))
      expect(det.indexOf('gl_mms_is_issued(h)')).toBeGreaterThan(-1)
      expect(det.indexOf('gl_mms_is_issued(h)')).toBeLessThan(
        det.indexOf('(uintptr_t)h')
      )
      // The ring holds identities: no mms code path formats with %s or logs.
      expect(src.slice(src.indexOf('Phase 58 (58-20)'), mmsEnd)).not.toMatch(
        /logts/
      )
    })

    test('58-07 source pins: NET and CBQ log formats are literal with no %s, slot 11 is defined, the unlisted observation is wired', () => {
      const raw = readFileSync(HELPER_SOURCE_PATH, 'utf8')
      const src = raw
        .replace(/\/\*[\s\S]*?\*\//g, '')
        .replace(/^\s*\/\/.*$/gm, '')
      expect(raw).toContain('#define CONTROL_SLOT_DRAIN_CALL_RESULTS 11')
      const calls = [...src.matchAll(/logts(?:_f)?\("(?:NET|CBQ)",[^;]*;/g)]
      expect(calls.length).toBeGreaterThan(0)
      for (const call of calls) {
        expect(call[0]).not.toMatch(/%s|%p|%llu|%lx/)
        // The NET emitter assembles `msg` (and the per-pair cap note `cap`) from closed literal word tables.
        expect(call[0]).toMatch(
          /^logts(?:_f)?\("(?:NET|CBQ)", (?:"|(?:msg|cap)\);$)/
        )
      }
      expect(src).toContain(
        'CBQ", "unlisted iCallback=%d action=drop callresult=1 cub=%d"'
      )
      expect(src).toContain(
        'CBQ", "unlisted iCallback=%d action=drop callresult=0 cub=%d"'
      )
      expect(src).not.toMatch(/action=drop"/)
      expect(src).toContain('CBQ", "callresult iCallback=%d failed=%d cub=%u"')
      expect(src).toContain('CBQ", "callresult iCallback=%d action=drained"')
      expect(src).toContain('gl_cr_allowed_size(did)')
    })

    test('k51 source pins: 1101 routed to gl_stats_on_observed before the generic offer, GetAPICallResult only under the pending-handle check and before FreeLastCallback, no SteamID/gameID in log formats', () => {
      const raw = readFileSync(HELPER_SOURCE_PATH, 'utf8')
      const src = raw
        .replace(/\/\*[\s\S]*?\*\//g, '')
        .replace(/^\s*\/\/.*$/gm, '')
      expect(raw).toContain('#define CONTROL_SLOT_REQUEST_CURRENT_STATS 9')
      expect(raw).toContain('#define CONTROL_SLOT_REPORT_CB_DISPATCH 10')
      const pumpAt = src.indexOf('static void gl_manual_pump_into_ring(void) {')
      const pump = src.slice(pumpAt, src.indexOf('\n}\n', pumpAt))
      const observedAt = pump.indexOf('gl_stats_on_observed(')
      const genericAt = pump.indexOf('gl_cbq_offer(')
      expect(observedAt).toBeGreaterThan(-1)
      expect(genericAt).toBeGreaterThan(observedAt)
      expect(pump.indexOf('GL_CBQ_ID_USER_STATS_RECEIVED')).toBeLessThan(
        observedAt
      )
      const getResAt = pump.indexOf('g_md_get_api_call_result(')
      expect(getResAt).toBeGreaterThan(-1)
      // 58-07: a second fetch exists, only for a handle gl_cr_track recorded.
      const crGetAt = pump.indexOf('g_md_get_api_call_result(', getResAt + 1)
      expect(crGetAt).toBeGreaterThan(getResAt)
      expect(pump.indexOf('g_md_get_api_call_result(', crGetAt + 1)).toBe(-1)
      expect(pump.slice(getResAt, crGetAt)).toMatch(/gl_cr_lookup|crId/)
      expect(crGetAt).toBeLessThan(pump.indexOf('g_md_free_last('))
      expect(pump.slice(0, getResAt)).toMatch(/g_stats\.pending_call/)
      expect(pump.slice(0, getResAt)).toMatch(/m_hAsyncCall/)
      expect(getResAt).toBeLessThan(pump.indexOf('g_md_free_last('))
      const newCalls = [
        ...src.matchAll(/logts(?:_f)?\("(?:STATS|CBDISP|CBQ)",[^;]*;/g)
      ]
      expect(newCalls.length).toBeGreaterThan(0)
      for (const call of newCalls) {
        expect(call[0]).not.toMatch(
          /%s|%x|%02x|%p|%llu|%lld|%lx|%ll|steamid|gameid|m_nGameID|m_steamID|pending_call|GetSteamID/i
        )
      }
      expect(src).not.toMatch(
        /logts(?:_f)?\([^;]*(?:GetSteamID|pending_call)[^;]*;/
      )
    })

    test('WR-03: wrong / empty HELLO is refused and DRAIN stays refused; a matching HELLO authenticates; a later wrong HELLO de-authenticates (D-D)', async () => {
      const h = await startAuthHelper('wr03-hello-', authedEnv())
      try {
        const socket = await h.connect()
        try {
          expect(
            (await sendFrameOnSocket(socket, encodeHello(1, WRONG_SECRET)))
              .status
          ).toBe(STATUS_ERR)
          expect((await sendFrameOnSocket(socket, drainFrame(2))).status).toBe(
            STATUS_ERR
          )
          expect(
            (await sendFrameOnSocket(socket, encodeControl(3, 'hello'))).status
          ).toBe(STATUS_ERR)

          expect(
            (await sendFrameOnSocket(socket, encodeHello(4, TEST_SECRET)))
              .status
          ).toBe(STATUS_OK)
          const drain = await sendFrameOnSocket(socket, drainFrame(5))
          expect(drain.status).toBe(STATUS_OK)
          // Not inited (fake HOME): P55-5 shape, a zero count.
          expect(Buffer.from(drain.retBlob).equals(Buffer.alloc(4))).toBe(true)

          expect(
            (await sendFrameOnSocket(socket, encodeHello(6, WRONG_SECRET)))
              .status
          ).toBe(STATUS_ERR)
          expect((await sendFrameOnSocket(socket, drainFrame(7))).status).toBe(
            STATUS_ERR
          )
        } finally {
          socket.destroy()
        }
      } finally {
        h.child.kill()
      }
    }, 15000)

    test('WR-03: a matching reconnect on a NEW socket re-authenticates and still drains (the ring is bound to the launch secret, not the socket)', async () => {
      const h = await startAuthHelper('wr03-reconnect-', authedEnv())
      try {
        const first = await h.connect()
        await authenticate(first)
        first.destroy()
        await settle()

        const second = await h.connect()
        try {
          // Fresh socket starts unauthenticated.
          expect((await sendFrameOnSocket(second, drainFrame(1))).status).toBe(
            STATUS_ERR
          )
          await authenticate(second, 2)
          expect((await sendFrameOnSocket(second, drainFrame(3))).status).toBe(
            STATUS_OK
          )
        } finally {
          second.destroy()
        }
      } finally {
        h.child.kill()
      }
    }, 15000)

    test('WR-03: probe-role HELLO authenticates without logging `shim attached`; a role-less HELLO logs it exactly once per connection', async () => {
      const h = await startAuthHelper('wr03-role-', authedEnv())
      try {
        const probe = await h.connect()
        try {
          expect(
            (
              await sendFrameOnSocket(
                probe,
                encodeHello(1, TEST_SECRET, HELLO_ROLE_PROBE)
              )
            ).status
          ).toBe(STATUS_OK)
          expect((await sendFrameOnSocket(probe, drainFrame(2))).status).toBe(
            STATUS_OK
          )
        } finally {
          probe.destroy()
        }
        await settle()
        expect(h.getStderr()).not.toMatch(/HELLO {2}shim attached/)

        const shim = await h.connect()
        try {
          await authenticate(shim, 1)
          await authenticate(shim, 2)
        } finally {
          shim.destroy()
        }
        await settle()
        expect(h.getStderr().match(/HELLO {2}shim attached/g)).toHaveLength(1)
      } finally {
        h.child.kill()
      }
    }, 15000)

    test('WR-03 / OD-6: a helper without a valid env secret fails closed -- AUTH no-secret line, HELLO and DRAIN both refused', async () => {
      const h = await startAuthHelper('wr03-nosecret-', profile.childEnv())
      try {
        const socket = await h.connect()
        try {
          expect(
            (await sendFrameOnSocket(socket, encodeHello(1, TEST_SECRET)))
              .status
          ).toBe(STATUS_ERR)
          expect((await sendFrameOnSocket(socket, drainFrame(2))).status).toBe(
            STATUS_ERR
          )
        } finally {
          socket.destroy()
        }
        expect(h.getStderr()).toMatch(/AUTH {1,}no valid secret in env/)
      } finally {
        h.child.kill()
      }

      // A malformed (uppercase) env secret is also treated as no secret.
      const bad = await startAuthHelper('wr03-badsecret-', {
        ...profile.childEnv(),
        [BRIDGE_SECRET_ENV]: TEST_SECRET.toUpperCase()
      })
      try {
        expect(bad.getStderr()).toMatch(/AUTH {1,}no valid secret in env/)
      } finally {
        bad.child.kill()
      }
    }, 15000)

    test('WR-03: at most 16 `AUTH refused` lines however many frames are refused', async () => {
      const h = await startAuthHelper('wr03-cap-', authedEnv())
      try {
        const socket = await h.connect()
        try {
          for (let i = 0; i < 30; i++) {
            expect(
              (await sendFrameOnSocket(socket, drainFrame(i + 1))).status
            ).toBe(STATUS_ERR)
          }
        } finally {
          socket.destroy()
        }
        await settle()
        expect(h.getStderr().match(/AUTH {1,}refused/g)).toHaveLength(16)
      } finally {
        h.child.kill()
      }
    }, 20000)

    // ── 58-35: the helper serves several connections at once ──────────────
    const timedFrame = async (socket: Socket, frame: Buffer) => {
      const t0 = Date.now()
      const res = await sendFrameOnSocket(socket, frame)
      return { res, ms: Date.now() - t0 }
    }
    const waitClose = (socket: Socket) =>
      new Promise<number>((resolvePromise) => {
        const t0 = Date.now()
        socket.once('close', () => resolvePromise(Date.now() - t0))
        socket.resume()
      })

    test('58-35: held shim connection -- a second connection gets control round trips answered within 1000 ms while the shim stays open', async () => {
      const h = await startAuthHelper('p58-35-held-', authedEnv())
      const socks: Socket[] = []
      try {
        const shim = await h.connect()
        socks.push(shim)
        await authenticate(shim, 1)
        await settle()
        expect(h.getStderr()).toMatch(/HELLO {2}shim attached/)
        const control = await h.connect()
        socks.push(control)
        const hello = await timedFrame(
          control,
          encodeHello(2, TEST_SECRET, HELLO_ROLE_PROBE)
        )
        expect(hello.res.status).toBe(STATUS_OK)
        expect(hello.ms).toBeLessThan(1000)
        const health1 = await timedFrame(
          control,
          encodeRequest(3, CONTROL_ORDINAL, CONTROL_SLOT.health)
        )
        expect(health1.ms).toBeLessThan(1000)
        const health2 = await timedFrame(
          control,
          encodeRequest(5, CONTROL_ORDINAL, CONTROL_SLOT.health)
        )
        expect(health2.ms).toBeLessThan(1000)
        expect((await sendFrameOnSocket(shim, drainFrame(4))).status).toBe(
          STATUS_OK
        )
      } finally {
        socks.forEach((s) => s.destroy())
        h.child.kill()
      }
    }, 15000)

    test('58-35: auth isolation -- an unauthenticated or wrong-secret second socket is refused and never de-authenticates the shim', async () => {
      const h = await startAuthHelper('p58-35-iso-', authedEnv())
      const socks: Socket[] = []
      try {
        const shim = await h.connect()
        socks.push(shim)
        await authenticate(shim, 1)
        const noHello = await h.connect()
        socks.push(noHello)
        expect((await sendFrameOnSocket(noHello, drainFrame(2))).status).toBe(
          STATUS_ERR
        )
        const bad = await h.connect()
        socks.push(bad)
        expect(
          (await sendFrameOnSocket(bad, encodeHello(3, WRONG_SECRET))).status
        ).toBe(STATUS_ERR)
        expect((await sendFrameOnSocket(shim, drainFrame(4))).status).toBe(
          STATUS_OK
        )
        const probe = await h.connect()
        socks.push(probe)
        await sendFrameOnSocket(
          probe,
          encodeHello(5, TEST_SECRET, HELLO_ROLE_PROBE)
        )
        await settle()
        expect(h.getStderr().match(/HELLO {2}shim attached/g)).toHaveLength(1)
      } finally {
        socks.forEach((s) => s.destroy())
        h.child.kill()
      }
    }, 15000)

    test('58-35: interleaving -- two authenticated sockets each receive exactly their own responses, in order', async () => {
      const h = await startAuthHelper('p58-35-inter-', authedEnv())
      const socks: Socket[] = []
      try {
        const a = await h.connect()
        const b = await h.connect()
        socks.push(a, b)
        await authenticate(a, 100)
        await authenticate(b, 200)
        for (let i = 0; i < 5; i++) {
          const [ra, rb] = await Promise.all([
            sendFrameOnSocket(a, drainFrame(101 + i)),
            sendFrameOnSocket(b, drainFrame(201 + i))
          ])
          expect(ra.status).toBe(STATUS_OK)
          expect(rb.status).toBe(STATUS_OK)
        }
      } finally {
        socks.forEach((s) => s.destroy())
        h.child.kill()
      }
    }, 15000)

    test('58-35: a stalled partial frame on one connection never blocks another, and is closed after RECV_TIMEOUT_SECONDS', async () => {
      const h = await startAuthHelper('p58-35-stall-', authedEnv())
      const socks: Socket[] = []
      try {
        const shim = await h.connect()
        const stall = await h.connect()
        socks.push(shim, stall)
        await authenticate(shim, 1)
        stall.write(Buffer.from([0x10, 0x00]))
        const stallWrote = Date.now()
        const closed = waitClose(stall)
        for (let i = 0; i < 3; i++) {
          const r = await timedFrame(shim, drainFrame(10 + i))
          expect(r.res.status).toBe(STATUS_OK)
          expect(r.ms).toBeLessThan(500)
          await new Promise((res) => setTimeout(res, 600))
        }
        await closed
        expect(Date.now() - stallWrote).toBeLessThan(7000)
      } finally {
        socks.forEach((s) => s.destroy())
        h.child.kill()
      }
    }, 20000)

    test('58-35: an idle authenticated connection is closed by the helper 4-7 s after its last frame (old SO_RCVTIMEO cadence)', async () => {
      const h = await startAuthHelper('p58-35-idle-', authedEnv())
      try {
        const sock = await h.connect()
        try {
          await authenticate(sock, 1)
          const ms = await waitClose(sock)
          expect(ms).toBeGreaterThanOrEqual(4000)
          expect(ms).toBeLessThanOrEqual(7000)
        } finally {
          sock.destroy()
        }
      } finally {
        h.child.kill()
      }
    }, 20000)

    test('58 WR-02: a full table evicts its oldest unauthenticated slot for a new connection, the authenticated one stays served', async () => {
      const h = await startAuthHelper('p58-35-cap-', authedEnv())
      const socks: Socket[] = []
      try {
        for (let i = 0; i < 16; i++) socks.push(await h.connect())
        await authenticate(at(socks, 0), 1)
        const evicted = waitClose(at(socks, 1))
        const extra = await h.connect()
        socks.push(extra)
        expect(await evicted).toBeLessThan(1000)
        await authenticate(extra, 3)
        expect(
          (await sendFrameOnSocket(at(socks, 0), drainFrame(2))).status
        ).toBe(STATUS_OK)
        expect(h.getStderr()).not.toMatch(/connection table full/)
      } finally {
        socks.forEach((s) => s.destroy())
        h.child.kill()
      }
    }, 20000)

    test('58-35: connection cap -- with every slot authenticated the 17th connection is closed at once, the first stays served, one `connection table full` line', async () => {
      const h = await startAuthHelper('p58-35-capauth-', authedEnv())
      const socks: Socket[] = []
      try {
        for (let i = 0; i < 16; i++) {
          const s = await h.connect()
          socks.push(s)
          await authenticate(s, 100 + i)
        }
        const extra = await h.connect()
        socks.push(extra)
        const ms = await waitClose(extra)
        expect(ms).toBeLessThan(1000)
        expect(
          (await sendFrameOnSocket(at(socks, 0), drainFrame(2))).status
        ).toBe(STATUS_OK)
        expect(h.getStderr().match(/connection table full/g)).toHaveLength(1)
      } finally {
        socks.forEach((s) => s.destroy())
        h.child.kill()
      }
    }, 20000)

    test('58 WR-02: a connection trickling bytes without HELLO is closed 4-7 s after accept, not kept alive by each byte', async () => {
      const h = await startAuthHelper('p58-wr02-trickle-', authedEnv())
      const sock = await h.connect()
      const frame = Buffer.alloc(4)
      frame.writeUInt32LE(100, 0)
      let i = 0
      const tick = setInterval(() => {
        if (sock.destroyed) return
        if (i < frame.length) sock.write(frame.subarray(i, i + 1))
        else sock.write(Buffer.from([0]))
        i++
      }, 1000)
      try {
        const ms = await waitClose(sock)
        expect(ms).toBeGreaterThanOrEqual(4000)
        expect(ms).toBeLessThanOrEqual(7000)
      } finally {
        clearInterval(tick)
        sock.destroy()
        h.child.kill()
      }
    }, 20000)

    test('58-35 source pins: single-threaded poll loop, non-blocking reads, bounded table, accepted fd made blocking again', () => {
      const raw = readFileSync(HELPER_SOURCE_PATH, 'utf8')
      const src = raw
        .replace(/\/\*[\s\S]*?\*\//g, '')
        .replace(/^\s*\/\/.*$/gm, '')
      expect(raw).toContain('#define GL_MAX_CONNS 16')
      expect(src).toContain('MSG_DONTWAIT')
      // 78 WR-03: pin the setsockopt calls and the applied constant, not bare
      // tokens a getsockopt or a commented-out #define would also satisfy.
      expect(src).toMatch(/#define GL_SEND_TIMEOUT_USEC 250000\b/)
      expect(src).toMatch(/\.tv_usec\s*=\s*GL_SEND_TIMEOUT_USEC/)
      expect(src).toMatch(/setsockopt\([^;]*SO_SNDTIMEO/)
      expect(src).toMatch(/setsockopt\([^;]*SO_SNDBUF/)
      expect(src).toContain('& ~O_NONBLOCK')
      expect(src).toMatch(/\bpoll\(/)
      expect(src).not.toMatch(/pthread_create|\bfork\(/)
      expect(src).not.toMatch(/setsockopt\([^)]*SO_RCVTIMEO/)
    })

    const psEnvOf = (pid: number | undefined): string =>
      execFileSync('/bin/ps', ['eww', '-o', 'command=', '-p', String(pid)], {
        env: profile.childEnv(),
        encoding: 'utf8'
      })

    test('WR-03: the env secret is scrubbed from the startup block -- ps eww shows no hex value after GAMELIB_BRIDGE_SECRET=', async () => {
      const h = await startAuthHelper('wr03-ps-', authedEnv())
      try {
        const out = psEnvOf(h.child.pid)
        // Non-vacuity: ps really printed this process's env block.
        expect(out).toContain(`HOME=${profile.childEnv().HOME}`)
        expect(out).not.toContain(TEST_SECRET)
        expect(out).not.toMatch(/GAMELIB_BRIDGE_SECRET=[0-9a-fA-F]/)
        // The copy into g_secret happened before the scrub.
        const socket = await h.connect()
        try {
          await authenticate(socket)
        } finally {
          socket.destroy()
        }
      } finally {
        h.child.kill()
      }
    }, 15000)

    test('WR-03: a malformed longer-than-64 env secret is scrubbed over its full strlen too', async () => {
      const h = await startAuthHelper('wr03-ps-long-', {
        ...profile.childEnv(),
        [BRIDGE_SECRET_ENV]: TEST_SECRET + 'ABCDEF'
      })
      try {
        const out = psEnvOf(h.child.pid)
        expect(out).toContain(`HOME=${profile.childEnv().HOME}`)
        expect(out).not.toContain('ABCDEF')
        expect(out).not.toContain(TEST_SECRET.slice(0, 16))
        expect(out).not.toMatch(/GAMELIB_BRIDGE_SECRET=[0-9a-fA-F]/)
      } finally {
        h.child.kill()
      }
    }, 15000)

    test('WR-03 source pin: the env secret is copied, then overwritten through a volatile pointer, then unset', () => {
      const src = readFileSync(HELPER_SOURCE_PATH, 'utf8')
        .replace(/\/\*[\s\S]*?\*\//g, '')
        .replace(/^\s*\/\/.*$/gm, '')
      const copy = src.indexOf('memcpy(g_secret, envSecret')
      const scrub = src.indexOf('volatile char')
      const unset = src.indexOf('unsetenv(BRIDGE_SECRET_ENV)')
      expect(copy).toBeGreaterThan(-1)
      expect(scrub).toBeGreaterThan(copy)
      expect(unset).toBeGreaterThan(scrub)
    })

    test('WR-03 source pins: the ring is never cleared on accept/close; the secret is unset after loading and never logged', () => {
      const src = readFileSync(HELPER_SOURCE_PATH, 'utf8')
        .replace(/\/\*[\s\S]*?\*\//g, '')
        .replace(/^\s*\/\/.*$/gm, '')
      expect(src).not.toMatch(/gl_cbq_(secure_zero|zero_entry)\(&g_cbq/)
      expect(src).not.toMatch(/memset\(&g_cbq/)
      expect(src).toContain('unsetenv(BRIDGE_SECRET_ENV)')
      expect(src).not.toMatch(/logts[_f]*\([^;]*g_secret\b[^;]*;/)
    })

    test('DRAIN source pins: slot 6, no sleep in handler, integer-only CBQ log (P55-5)', () => {
      const raw = readFileSync(HELPER_SOURCE_PATH, 'utf8')
      const src = raw
        .replace(/\/\*[\s\S]*?\*\//g, '')
        .replace(/^\s*\/\/.*$/gm, '')
      expect(raw).toContain('#define CONTROL_SLOT_DRAIN_CALLBACKS 6')
      expect(raw).toContain('#include "gamelib_cbqueue.h"')
      const start = src.indexOf('slot == CONTROL_SLOT_DRAIN_CALLBACKS')
      const end = src.indexOf('// unknown control slot')
      expect(start).toBeGreaterThan(-1)
      expect(end).toBeGreaterThan(start)
      const handler = src.slice(start, end)
      expect(handler).not.toContain('usleep')
      expect(handler).not.toContain('RunCB(')
      const cbqCalls = [...src.matchAll(/logts(?:_f)?\("CBQ",[^;]*;/g)]
      expect(cbqCalls.length).toBeGreaterThan(0)
      for (const call of cbqCalls) {
        const fmt = /"[^"]*"/g
        const strings = [...call[0].matchAll(fmt)].slice(1).map((m) => m[0])
        for (const f of strings) {
          expect(f).not.toMatch(/%s|%x|%02x|%p/)
        }
      }
      expect(src).not.toContain('m_rgubTicket')
      const pumpAt = src.indexOf('static void pump_callbacks')
      const pumpBody = src.slice(pumpAt, src.indexOf('\n}\n', pumpAt))
      const runAt = pumpBody.indexOf('RunCB()')
      expect(runAt).toBeGreaterThan(-1)
      expect(pumpBody.slice(0, runAt)).toMatch(/g_manual_dispatch/)
      expect(pumpBody.slice(0, runAt)).toMatch(/else/)
    })

    // 53-13 WR-04: source pin -- the CALL trace sits after bridge_dispatch and
    // is guarded by STATUS_OK, so a failed call is never trace evidence.
    test('source pin: CALL is logged after bridge_dispatch, guarded by STATUS_OK', () => {
      const src = readFileSync(HELPER_SOURCE_PATH, 'utf8')
        .replace(/\/\*[\s\S]*?\*\//g, '')
        .replace(/^\s*\/\/.*$/gm, '')
      const dispatchAt = src.lastIndexOf('bridge_dispatch(')
      const callAt = src.indexOf('logts("CALL"')
      expect(dispatchAt).toBeGreaterThan(-1)
      expect(callAt).toBeGreaterThan(dispatchAt)
      expect(src).toContain('status == STATUS_OK && ci >= 0')
    })

    // 58-13 (T-58-41): ReadP2PPacket request = [u32 cap][u32 cubDest][i32 chan].
    // With no Steam session every dispatch is STATUS_ERR, so this proves the
    // arg-decode bounds: an oversized cubDest and a truncated blob are both
    // answered (never a crash) and the helper keeps serving afterwards.
    test('58-13: ReadP2PPacket with cubDest 70000 or a truncated argBlob is answered STATUS_ERR and the helper stays up', async () => {
      const h = await startAuthHelper('p58-13-read-', authedEnv())
      try {
        const socket = await h.connect()
        try {
          await authenticate(socket)
          const NETWORKING_006_ORDINAL = 23
          const READ_P2P_SLOT = 2
          const ok = Buffer.alloc(12)
          ok.writeUInt32LE(61440, 0)
          ok.writeUInt32LE(70000, 4)
          ok.writeInt32LE(0, 8)
          for (const [id, blob] of [
            [1, ok],
            [2, ok.subarray(0, 7)],
            [3, Buffer.alloc(0)]
          ] as const) {
            const res = await sendFrameOnSocket(
              socket,
              encodeRequest(
                id,
                NETWORKING_006_ORDINAL,
                READ_P2P_SLOT,
                Buffer.from(blob)
              )
            )
            expect(res.status).toBe(STATUS_ERR)
          }
          expect(
            (await sendFrameOnSocket(socket, encodeControl(9, 'health'))).status
          ).toBe(STATUS_OK)
        } finally {
          socket.destroy()
        }
      } finally {
        h.child.kill()
      }
    }, 15000)

    test('58-13 source pin: gl_net_read_p2p_packet probes IsP2PPacketAvailable before ReadP2PPacket and compares against 61440', () => {
      const src = readFileSync(HELPER_SOURCE_PATH, 'utf8')
        .replace(/\/\*[\s\S]*?\*\//g, '')
        .replace(/^\s*\/\/.*$/gm, '')
      const start = src.indexOf('int gl_net_read_p2p_packet(')
      const end = src.indexOf('int gl_net_get_p2p_session_state(')
      expect(start).toBeGreaterThan(-1)
      expect(end).toBeGreaterThan(start)
      const body = src.slice(start, end)
      const probe = body.indexOf('_IsP2PPacketAvailable(self')
      const read = body.indexOf('_ReadP2PPacket(self')
      expect(probe).toBeGreaterThan(-1)
      expect(read).toBeGreaterThan(probe)
      expect(body).toMatch(/GL_P2P_MAX_READ/)
      expect(src).toContain('#define GL_P2P_MAX_READ 61440u')
      expect(body).toContain('GL_NET_KIND_OVERSIZE')
    })

    test('WR-07 source pin: the 1202 fallback logs fixed lines only, is paired per report, and every table fails closed', () => {
      const raw = readFileSync(HELPER_SOURCE_PATH, 'utf8')
      const src = raw
        .replace(/\/\*[\s\S]*?\*\//g, '')
        .replace(/^\s*\/\/.*$/gm, '')
      expect(src).toContain('logts("CBQ", "p2p-accept src=helper")')
      expect(src).toContain('#define GL_P2P_SERVED_MAX 32')
      expect(src).toContain('#define GL_P2P_SENT_MAX 64')
      expect(src).toContain('#define GL_P2P_LOBBY_MAX 4')
      expect(src).not.toContain('g_p2p_last_remote')
      expect(src).not.toContain('g_p2p_accepted')
      expect(src).not.toMatch(/logts(?:_f)?\("(NET|CBQ)",[^;]*%s/)
      const fb = src.slice(src.indexOf('static void gl_p2p_fallback_accept'))
      expect(fb.slice(0, fb.indexOf('\n}\n'))).not.toMatch(/logts_f/)
      const drain = src.slice(src.indexOf('CONTROL_SLOT_DRAIN_CALLBACKS) {'))
      const served = drain.indexOf('gl_p2p_note_served(')
      expect(served).toBeGreaterThan(-1)
      expect(served).toBeLessThan(drain.indexOf('gl_cbq_secure_zero(out'))
      expect(src).toContain('gl_p2p_on_report(')
      expect(src).toContain('gl_p2p_note_call(ci, argBlob, argLen)')
    })

    const strippedHelper = (): string =>
      readFileSync(HELPER_SOURCE_PATH, 'utf8')
        .replace(/\/\*[\s\S]*?\*\//g, '')
        .replace(/^\s*\/\/.*$/gm, '')

    // 58-15 (T-58-48, T-58-51): the carry queue holds copies, and every Mac
    // message is Released inside the call that received it.
    test('58-15 source pin: gl_net_receive_messages Releases each Mac message in the same call and the carry queue holds only copied records', () => {
      const src = strippedHelper()
      const rec = src.slice(
        src.indexOf('typedef struct {\n  uint8_t *rec;'),
        src.indexOf('} gl_nets_rec;')
      )
      expect(rec).toContain('uint8_t *rec;')
      expect(rec).toContain('uint32_t size;')
      expect(rec).not.toMatch(/void \*|msg/)
      const start = src.indexOf('static int gl_nets_receive(')
      const end = src.indexOf('int gl_net_receive_messages(')
      expect(start).toBeGreaterThan(-1)
      expect(end).toBeGreaterThan(start)
      const body = src.slice(start, end)
      const recvAt = body.indexOf('got = fn[which](')
      const loop = body.slice(recvAt, body.indexOf('memcpy(resp, &n, 4);'))
      // the oversize/invalid branch and the normal path each Release the message
      expect(loop.match(/gl_nets_release\(\(void \*\)m\);/g)).toHaveLength(2)
      // only a malloc'd copy is queued, never the Mac message
      expect(loop).toContain('gl_nets_queue_push(slot, copy, size);')
      expect(loop).not.toMatch(/gl_nets_queue_push\(slot, \(?m\b/)
      // the release is the last statement of the loop body
      const lastRelease = loop.lastIndexOf('gl_nets_release((void *)m);')
      expect(loop.slice(lastRelease)).toMatch(/^[^;]*;\s*}\s*}\s*$/)
      expect(src).toContain('dlsym(g_dylib_handle, name)')
      expect(body).toContain('ReceiveMessagesOnConnection')
      expect(body).toContain('ReceiveMessagesOnPollGroup')
    })

    test('58-15 source pin: the carry queue is 256 records x 32 handles, the batch is min(nMaxMessages, 64) and the oversize line is logged on drop', () => {
      const src = strippedHelper()
      expect(src).toContain('#define GL_NETS_QUEUE_RECORDS 256')
      expect(src).toContain('#define GL_NETS_QUEUE_HANDLES 32')
      expect(src).toContain('#define GL_NETS_BATCH_MAX 64')
      expect(src).toContain('#define GL_NETS_RECORDS_MAX 61440u')
      expect(src).toContain(
        'int want = nMax - n > GL_NETS_BATCH_MAX ? GL_NETS_BATCH_MAX : (int)(nMax - n);'
      )
      const drop = src.slice(
        src.indexOf('static void gl_nets_queue_drop_oldest('),
        src.indexOf('static void gl_nets_queue_push(')
      )
      expect(drop).toContain('gl_net_evidence(1, GL_NET_KIND_OVERSIZE')
      expect(drop).toContain('GL_NET_IFACE_SOCKETS')
      expect(src).toContain(
        'gl_net_evidence(1, GL_NET_KIND_RECV, iface, 0, (uint32_t)n'
      )
    })

    test('58-15 source pin: gl_net_sockets_open refuses option type 5 and ids 201-207 and length-checks every kept option', () => {
      const src = strippedHelper()
      const start = src.indexOf('int gl_net_sockets_open(')
      expect(start).toBeGreaterThan(-1)
      const body = src.slice(start)
      const refuse = body.indexOf('type == 5 || (e >= 201 && e <= 207)')
      const lenCheck = body.indexOf('len > argLen - off')
      const firstRead = body.indexOf('memcpy(cfg[i] + 8')
      expect(refuse).toBeGreaterThan(-1)
      expect(lenCheck).toBeGreaterThan(refuse)
      expect(firstRead).toBeGreaterThan(lenCheck)
      expect(body).toContain('if (argLen - off < 12u) return 1;')
      expect(body).toContain('if (off != argLen) return 1;')
      expect(body).toContain('if (nKept > GL_NETS_OPEN_OPTIONS_MAX) return 1;')
      expect(body).toContain('if (op > 3) return 1;')
    })

    test('58-15 source pin: connection-info path is logged from m_nFlags & 16 only', () => {
      const src = strippedHelper()
      expect(src).toContain('#define GL_NETS_INFO_OFF_FLAGS 440')
      expect(src).toContain('#define GL_NETS_INFO_FLAG_RELAYED 16')
      const fn = src.slice(src.indexOf('void gl_net_conn_info_path('))
      const body = fn.slice(0, fn.indexOf('\n}\n'))
      expect(body).toContain('(flags & GL_NETS_INFO_FLAG_RELAYED) != 0')
      expect(body).toContain('GL_NET_KIND_PATH')
      expect(src).not.toMatch(/logts(?:_f)?\("(NET|CBQ)",[^;]*%s/)
    })

    // 58-15: with no Steam session every dispatch is STATUS_ERR, so these prove
    // the helper survives a malformed Sockets013 blob (an unknown op byte, a
    // truncated receive request, nMaxMessages far past the cap) and keeps serving.
    test('58-15: an authenticated Sockets013 open with an unknown op byte, and a receive with nMaxMessages 100000 or a truncated blob, are answered STATUS_ERR and the helper stays up', async () => {
      const h = await startAuthHelper('p58-15-sockets-', authedEnv())
      try {
        const socket = await h.connect()
        try {
          await authenticate(socket)
          const SOCKETS_013_ORDINAL = 70
          const OPEN_SLOTS = [0, 1, 2, 3]
          const RECEIVE_CONN_SLOT = 14
          const RECEIVE_PG_SLOT = 27
          const unknownOp = Buffer.alloc(40)
          unknownOp[0] = 9
          const hugeMax = Buffer.alloc(8)
          hugeMax.writeUInt32LE(7, 0)
          hugeMax.writeInt32LE(100000, 4)
          let id = 1
          const frames: Array<[number, Buffer]> = [
            ...OPEN_SLOTS.map((slot): [number, Buffer] => [slot, unknownOp]),
            [RECEIVE_CONN_SLOT, hugeMax],
            [RECEIVE_PG_SLOT, hugeMax],
            [RECEIVE_CONN_SLOT, hugeMax.subarray(0, 5)],
            [RECEIVE_PG_SLOT, Buffer.alloc(0)]
          ]
          for (const [slot, blob] of frames) {
            const res = await sendFrameOnSocket(
              socket,
              encodeRequest(id++, SOCKETS_013_ORDINAL, slot, Buffer.from(blob))
            )
            expect(res.status).toBe(STATUS_ERR)
          }
          expect(
            (await sendFrameOnSocket(socket, encodeControl(99, 'health')))
              .status
          ).toBe(STATUS_OK)
        } finally {
          socket.destroy()
        }
      } finally {
        h.child.kill()
      }
    }, 15000)

    // 58-16 (T-58-52, T-58-53, T-58-54)
    test('58-16 source pin: the channel receive shares gl_nets_receive, keys its carry queue with a distinct kind (2) and logs iface=Messages', () => {
      const src = strippedHelper()
      const ch = src.slice(src.indexOf('int gl_net_receive_messages_ch('))
      expect(ch.slice(0, ch.indexOf('\n}\n'))).toContain(
        'gl_nets_receive(2, self'
      )
      const body = src.slice(
        src.indexOf('static int gl_nets_receive('),
        src.indexOf('int gl_net_receive_messages(')
      )
      expect(body).toContain(
        'SteamAPI_ISteamNetworkingMessages_ReceiveMessagesOnChannel'
      )
      expect(body).toContain('which == 2 ? GL_NET_IFACE_MESSAGES')
      // CR-01 (58-26): the else arm names Sockets and never self-references
      expect(body).toContain('GL_NET_IFACE_MESSAGES : GL_NET_IFACE_SOCKETS')
      expect(body).not.toMatch(/const int iface = [^;]*: iface;/)
      expect(body).toContain('gl_nets_queue_find(which, handle, 0)')
      expect(src).toContain('s->which == 2 ? GL_NET_IFACE_MESSAGES')
    })

    test('58-16 source pin: gl_net_session_info logs path from m_nFlags & 16 under iface=Messages and never auto-accepts a session', () => {
      const src = strippedHelper()
      const fn = src.slice(src.indexOf('int gl_net_session_info('))
      const body = fn.slice(0, fn.indexOf('\n}\n'))
      expect(body).toContain('(flags & GL_NETS_INFO_FLAG_RELAYED) != 0')
      expect(body).toContain('GL_NET_KIND_PATH, GL_NET_IFACE_MESSAGES')
      expect(body).toContain('argLen != 137')
      expect(src).not.toContain(
        'ISteamNetworkingMessages_AcceptSessionWithUser'
      )
      expect(src).not.toMatch(/logts(?:_f)?\("(NET|CBQ)",[^;]*%s/)
    })

    test('58-16: an authenticated Messages002 ReceiveMessagesOnChannel with nMaxMessages 100000 or a truncated blob, and a short GetSessionConnectionInfo blob, are answered STATUS_ERR and the helper stays up', async () => {
      const h = await startAuthHelper('p58-16-messages-', authedEnv())
      try {
        const socket = await h.connect()
        try {
          await authenticate(socket)
          const MESSAGES_002_ORDINAL = 72
          const RECEIVE_SLOT = 1
          const SESSION_INFO_SLOT = 5
          const hugeMax = Buffer.alloc(8)
          hugeMax.writeInt32LE(3, 0)
          hugeMax.writeInt32LE(100000, 4)
          let id = 1
          const frames: Array<[number, Buffer]> = [
            [RECEIVE_SLOT, hugeMax],
            [RECEIVE_SLOT, hugeMax.subarray(0, 5)],
            [SESSION_INFO_SLOT, Buffer.alloc(10)]
          ]
          for (const [slot, blob] of frames) {
            const res = await sendFrameOnSocket(
              socket,
              encodeRequest(id++, MESSAGES_002_ORDINAL, slot, Buffer.from(blob))
            )
            expect(res.status).toBe(STATUS_ERR)
          }
          expect(
            (await sendFrameOnSocket(socket, encodeControl(99, 'health')))
              .status
          ).toBe(STATUS_OK)
        } finally {
          socket.destroy()
        }
      } finally {
        h.child.kill()
      }
    }, 15000)

    // quick 261117-ubb: the pinned libsteam_api.dylib hand-off. A second helper is compiled with
    // the pin overridden (-DGAMELIB_STEAM_API_PIN_SHA256) to the sha of a tiny test dylib, so the
    // real validator, the real argv parse and the real PIN line are all exercised without the
    // Valve dylib. Every clang run and spawn uses the fake-HOME profile's env.
    describe('--steam-api-dylib pin (quick 261117-ubb)', () => {
      let testPinHelperPath: string
      let testDylibPath: string

      const sha256Of = (path: string) =>
        createHash('sha256').update(readFileSync(path)).digest('hex')

      beforeAll(() => {
        const buildDir = mkdtempSync(join(profile.root, 'pin-build-'))
        const { command, args } = buildHelperCompileArgv()
        const archFlag = args[args.indexOf('-arch') + 1] as string

        const dylibSource = join(buildDir, 'test_steam_api.c')
        writeFileSync(
          dylibSource,
          [
            'int SteamAPI_InitFlat(char *err) { err[0] = 0; return 1; }',
            'void SteamAPI_RunCallbacks(void) {}'
          ].join('\n')
        )
        const dylibDir = join(buildDir, 'dylib')
        mkdirSync(dylibDir, { mode: 0o700 })
        testDylibPath = join(dylibDir, 'libsteam_api.dylib')
        execFileSync(
          'clang',
          ['-dynamiclib', '-arch', archFlag, '-o', testDylibPath, dylibSource],
          { env: profile.childEnv(), stdio: 'pipe' }
        )

        const outputFlagIndex = args.indexOf('-o')
        const customArgs = [...args]
        testPinHelperPath = join(buildDir, 'steam-bridge-helper-testpin')
        customArgs[outputFlagIndex + 1] = testPinHelperPath
        customArgs.splice(
          outputFlagIndex,
          0,
          `-DGAMELIB_STEAM_API_PIN_SHA256="${sha256Of(testDylibPath)}"`
        )
        execFileSync(command, customArgs, {
          cwd: REPO_ROOT,
          env: profile.childEnv(),
          stdio: 'pipe'
        })
        chmodSync(testPinHelperPath, 0o755)
      }, 60000)

      /** Spawns `helperPath` directly, waits for its PIN line, kills it. */
      const pinLineFor = async (
        helperPath: string,
        extraArgs: string[],
        cwd?: string
      ): Promise<string> => {
        const stageDir = mkdtempSync(join(profile.root, 'pin-run-'))
        const child = spawn(
          helperPath,
          ['--appid', AVERNUM_APP_ID, '--port', '0', ...extraArgs],
          {
            cwd: cwd ?? stageDir,
            stdio: ['ignore', 'pipe', 'pipe'],
            env: profile.childEnv()
          }
        )
        try {
          return await new Promise<string>((resolvePromise, rejectPromise) => {
            let stderr = ''
            const timeout = setTimeout(() => {
              rejectPromise(
                new Error(`no PIN line within timeout -- stderr: ${stderr}`)
              )
            }, 8000)
            child.stderr?.on('data', (data: Buffer) => {
              stderr += data.toString()
              const match = /\] PIN .*$/m.exec(stderr)
              if (match) {
                clearTimeout(timeout)
                resolvePromise(match[0])
              }
            })
          })
        } finally {
          child.kill()
        }
      }

      test('a handed dylib that hashes to the compiled-in pin is loaded: source=pinned loaded=1', async () => {
        const line = await pinLineFor(testPinHelperPath, [
          '--steam-api-dylib',
          testDylibPath
        ])
        expect(line).toContain('PIN    source=pinned')
        expect(line).toContain(`sha256=${sha256Of(testDylibPath)}`)
        expect(line).toContain(`dylib=${testDylibPath}`)
        expect(line).toContain('loaded=1')
      }, 15000)

      test('the production-pinned helper refuses a file that is not its pin: sha256-mismatch', async () => {
        const line = await pinLineFor(compiledHelperPath, [
          '--steam-api-dylib',
          testDylibPath
        ])
        expect(line).toContain('source=UNPINNED reason=sha256-mismatch')
        expect(line).not.toContain(`dylib=${testDylibPath}`)
      }, 15000)

      test('no flag is UNPINNED with reason no-flag', async () => {
        const line = await pinLineFor(testPinHelperPath, [])
        expect(line).toContain('source=UNPINNED reason=no-flag')
      }, 15000)

      test('a relative path is refused: invalid-path', async () => {
        const line = await pinLineFor(
          testPinHelperPath,
          ['--steam-api-dylib', 'libsteam_api.dylib'],
          join(testDylibPath, '..')
        )
        expect(line).toContain('source=UNPINNED reason=invalid-path')
      }, 15000)

      test('a symlink to the pinned file is refused (O_NOFOLLOW): open-failed', async () => {
        const linkDir = mkdtempSync(join(profile.root, 'pin-link-'))
        const link = join(linkDir, 'libsteam_api.dylib')
        symlinkSync(testDylibPath, link)
        const line = await pinLineFor(testPinHelperPath, [
          '--steam-api-dylib',
          link
        ])
        expect(line).toContain('source=UNPINNED reason=open-failed')
      }, 15000)

      test('a group-writable copy is refused: unsafe-owner-or-mode', async () => {
        const copyDir = mkdtempSync(join(profile.root, 'pin-mode-'))
        const copy = join(copyDir, 'libsteam_api.dylib')
        copyFileSync(testDylibPath, copy)
        chmodSync(copy, 0o664)
        const line = await pinLineFor(testPinHelperPath, [
          '--steam-api-dylib',
          copy
        ])
        expect(line).toContain('source=UNPINNED reason=unsafe-owner-or-mode')
      }, 15000)

      test('the full helper AND the identity-only 480 fallback both load the pinned dylib when handed it', async () => {
        const PIN_APP_ID = '411300'
        const full = await spawnCompiledHelper(
          testPinHelperPath,
          profile,
          PIN_APP_ID,
          { steamApiDylib: testDylibPath }
        )
        const identity = await spawnCompiledHelper(
          testPinHelperPath,
          profile,
          PIN_APP_ID,
          { identityOnly: true, steamApiDylib: testDylibPath }
        )
        try {
          for (const helper of [full, identity]) {
            const line = await waitForStderrLine(helper, /\] PIN .*$/)
            expect(line).toContain('PIN    source=pinned')
            expect(line).toContain(`sha256=${sha256Of(testDylibPath)}`)
            expect(line).toContain(`dylib=${testDylibPath}`)
            expect(line).toContain('loaded=1')
          }
          // The fake dylib's InitFlat fails, so neither reaches init=ok.
          const fullReady = await waitForStderrLine(full, /READY {2}init=.*$/)
          const identityReady = await waitForStderrLine(
            identity,
            /READY {2}init=.*$/
          )
          expect(fullReady).toContain(`appid=${PIN_APP_ID}`)
          expect(identityReady).toContain('appid=480')
          expect(fullReady).not.toContain('init=ok')
          expect(identityReady).not.toContain('init=ok')
        } finally {
          await stopCompiledHelper(full)
          await stopCompiledHelper(identity)
        }
      }, 40000)
    })

    // Bridged launch while Mac Steam is signed out. Steam parked at its sign-in screen lets
    // SteamAPI_InitFlat connect (261105-ord gate item 6), so the helper reaches READY init=ok and
    // WHOAMI used to answer STATUS_OK with an account-0 SteamID. A fake libsteam_api whose
    // sign-in state is picked by an env var drives the REAL compiled WHOAMI handler through the
    // four states Steam can be in. The helper is built with the pin overridden to the fake's
    // sha, like the 261117-ubb block above, so the real validator and argv path run.
    describe('WHOAMI sign-in state (fake libsteam_api, bridged launch while Steam is signed out)', () => {
      let signInHelperPath: string
      let signInDylibPath: string

      // CSteamID: universe 1 << 56, type individual 1 << 52, instance 1 << 32 (desktop), then the
      // account id in the low 32 bits. The signed-out Steam answers the base id with account 0.
      const BASE_ID = '0x0110000100000000ULL'
      const FAKE_STEAM_API_SOURCE = [
        '#include <stdint.h>',
        '#include <stdlib.h>',
        '#include <string.h>',
        // signedout: BLoggedOn 0, account 0. signedout-nil: BLoggedOn 0, id 0 outright.
        // online: BLoggedOn 1, account set. offline: BLoggedOn 0 but the account is kept
        // (Steam offline mode, or briefly off the network).
        'static const char *st(void) { const char *s = getenv("GL_FAKE_STEAM_STATE"); return s ? s : "online"; }',
        'int SteamAPI_InitFlat(char *err) { err[0] = 0; return 0; }',
        'void SteamAPI_RunCallbacks(void) {}',
        'static int dummy;',
        'void *SteamAPI_SteamUser_v023(void) { return &dummy; }',
        'int SteamAPI_ISteamUser_BLoggedOn(void *self) {',
        '  (void)self;',
        // The flat bool return leaves the upper register bits undefined; the helper masks to 8 bits.
        '  return strcmp(st(), "online") == 0 ? (int)0xabcdef01 : (int)0xabcdef00;',
        '}',
        'uint64_t SteamAPI_ISteamUser_GetSteamID(void *self) {',
        '  (void)self;',
        '  if (strcmp(st(), "signedout-nil") == 0) return 0;',
        `  if (strcmp(st(), "signedout") == 0) return ${BASE_ID};`,
        `  return ${BASE_ID} | 35601368ULL;`,
        '}'
      ].join('\n')

      const sha256Of = (path: string) =>
        createHash('sha256').update(readFileSync(path)).digest('hex')

      beforeAll(() => {
        const buildDir = mkdtempSync(join(profile.root, 'signin-build-'))
        const { command, args } = buildHelperCompileArgv()
        const archFlag = args[args.indexOf('-arch') + 1] as string

        const dylibSource = join(buildDir, 'fake_steam_api.c')
        writeFileSync(dylibSource, FAKE_STEAM_API_SOURCE)
        const dylibDir = join(buildDir, 'dylib')
        mkdirSync(dylibDir, { mode: 0o700 })
        signInDylibPath = join(dylibDir, 'libsteam_api.dylib')
        execFileSync(
          'clang',
          [
            '-dynamiclib',
            '-arch',
            archFlag,
            '-o',
            signInDylibPath,
            dylibSource
          ],
          { env: profile.childEnv(), stdio: 'pipe' }
        )

        const outputFlagIndex = args.indexOf('-o')
        const customArgs = [...args]
        signInHelperPath = join(buildDir, 'steam-bridge-helper-signin')
        customArgs[outputFlagIndex + 1] = signInHelperPath
        customArgs.splice(
          outputFlagIndex,
          0,
          `-DGAMELIB_STEAM_API_PIN_SHA256="${sha256Of(signInDylibPath)}"`
        )
        execFileSync(command, customArgs, {
          cwd: REPO_ROOT,
          env: profile.childEnv(),
          stdio: 'pipe'
        })
        chmodSync(signInHelperPath, 0o755)
      }, 60000)

      /** Spawns the helper against the fake dylib in `state`, authenticates a probe-role
       * connection and answers CONTROL WHOAMI `times` times on it. */
      const whoamiFor = async (state: string, times = 1) => {
        const helper = await spawnCompiledHelper(
          signInHelperPath,
          profile,
          AVERNUM_APP_ID,
          { steamApiDylib: signInDylibPath, fakeSteamState: state }
        )
        try {
          const socket = await connectTo(helper)
          try {
            const hello = await sendFrameOnSocket(
              socket,
              encodeHello(1, helper.secret, HELLO_ROLE_PROBE)
            )
            expect(hello.status).toBe(STATUS_OK)
            const replies: { status: number; retBlob: Buffer }[] = []
            for (let i = 0; i < times; i++) {
              replies.push(
                await sendFrameOnSocket(socket, encodeControl(2 + i, 'whoami'))
              )
            }
            return {
              whoami: at(replies, 0),
              replies,
              stderr: helper.stderr
            }
          } finally {
            socket.destroy()
          }
        } finally {
          await stopCompiledHelper(helper)
        }
      }

      test.each([
        ['signedout', 'Steam at its sign-in screen: BLoggedOn 0, account 0'],
        ['signedout-nil', 'a nil SteamID and BLoggedOn 0']
      ])(
        '%s (%s): WHOAMI answers STATUS_ERR with the one-byte not-signed-in reason, and logs flags only',
        async (state) => {
          const { whoami, stderr } = await whoamiFor(state)
          expect(whoami.status).toBe(STATUS_ERR)
          expect([...whoami.retBlob]).toEqual([WHOAMI_ERR_REASON_NOT_SIGNED_IN])
          expect(stderr()).toContain('INIT   user loggedOn=0 accountPresent=0')
          // Never the SteamID (V7): neither the base id nor any 17-digit Steam64.
          expect(stderr()).not.toMatch(/7656119\d{10}/)
          expect(stderr()).not.toContain('76561197960265728')
        },
        20000
      )

      test('online: WHOAMI answers STATUS_OK with the 8 raw SteamID bytes (account 35601368)', async () => {
        const { whoami, stderr } = await whoamiFor('online')
        expect(whoami.status).toBe(STATUS_OK)
        expect(whoami.retBlob).toHaveLength(8)
        // Low 32 bits = the account id, high 32 bits = universe/type/instance.
        expect(whoami.retBlob.readUInt32LE(0)).toBe(35601368)
        expect(whoami.retBlob.readUInt32LE(4)).toBe(0x01100001)
        expect(stderr()).toContain('INIT   user loggedOn=1 accountPresent=1')
      }, 20000)

      test('account kept, BLoggedOn 0 (offline mode, or kicked by "Logged In Elsewhere"): WHOAMI answers STATUS_ERR with the one-byte not-logged-on reason', async () => {
        // Round 3: the kicked sign-in screen measured live on 2026-11-21 reads
        // exactly like offline mode, so the helper leaves the call to the backend.
        const { whoami, stderr } = await whoamiFor('offline')
        expect(whoami.status).toBe(STATUS_ERR)
        expect([...whoami.retBlob]).toEqual([WHOAMI_ERR_REASON_NOT_LOGGED_ON])
        expect(stderr()).toContain('INIT   user loggedOn=0 accountPresent=1')
        expect(stderr()).not.toMatch(/7656119\d{10}/)
      }, 20000)

      // What these bytes MEAN for a launch (the hold, the wait budget, the one steam-not-signed-in
      // setup message, "offline by choice" read from loginusers.vdf) is the Rust launch machine's,
      // proven by `golden_helper_ready` and `helper_real`. The C helper's side is the raw reply, so
      // each case asserts the bytes the machine decides from, polled repeatedly the way a hold polls.
      describe('the raw WHOAMI bytes a launch decides from', () => {
        const POLLS = 3
        const readyOk = /READY {2}init=ok appid=206060/

        test('a signed-out Steam holds the launch, never reports ready: WHOAMI stays STATUS_ERR with the not-signed-in byte on every poll, never a SteamID', async () => {
          const { replies, stderr } = await whoamiFor('signedout', POLLS)
          expect(replies).toHaveLength(POLLS)
          for (const reply of replies) {
            expect(reply.status).toBe(STATUS_ERR)
            expect([...reply.retBlob]).toEqual([
              WHOAMI_ERR_REASON_NOT_SIGNED_IN
            ])
          }
          // InitFlat connected (a signed-out Steam still lets it), which is why the byte is needed.
          expect(stderr()).toMatch(readyOk)
        }, 40000)

        test('account kept but not logged on, NOT offline by choice ("Logged In Elsewhere"): WHOAMI answers the not-logged-on byte on every poll', async () => {
          const { replies, stderr } = await whoamiFor('offline', POLLS)
          for (const reply of replies) {
            expect(reply.status).toBe(STATUS_ERR)
            expect([...reply.retBlob]).toEqual([
              WHOAMI_ERR_REASON_NOT_LOGGED_ON
            ])
          }
          expect(stderr()).toMatch(readyOk)
        }, 40000)

        test('account kept but not logged on, offline by choice: the helper cannot tell it from a kick and answers the same not-logged-on byte, never the signed-out one', async () => {
          const { whoami } = await whoamiFor('offline')
          expect(whoami.status).toBe(STATUS_ERR)
          expect([...whoami.retBlob]).toEqual([WHOAMI_ERR_REASON_NOT_LOGGED_ON])
          expect([...whoami.retBlob]).not.toEqual([
            WHOAMI_ERR_REASON_NOT_SIGNED_IN
          ])
        }, 40000)

        test('a signed-in Steam is ready on the first poll: READY init=ok and WHOAMI answers STATUS_OK with the 8 raw SteamID bytes', async () => {
          const { replies, stderr } = await whoamiFor('online', POLLS)
          for (const reply of replies) {
            expect(reply.status).toBe(STATUS_OK)
            expect(reply.retBlob).toHaveLength(8)
          }
          expect(stderr()).toMatch(readyOk)
        }, 40000)
      })
    })

    // Debug helper-orphan-on-parent-kill. Every teardown this suite (and the backend) has --
    // child.kill(), registry.shutdownAll(), the registry's process 'exit' listener -- runs
    // inside the spawning process, so a parent killed by a bare SIGTERM/SIGKILL used to leave
    // its helper reparented to launchd and listening forever (stdin is never read, and
    // spawns use stdin 'ignore'). The helper now watches its parent itself (kqueue
    // EVFILT_PROC / NOTE_EXIT, getppid() at start). The parent here is a throwaway `sh`
    // between jest and the helper, so killing it never touches the test runner.
    describe('parent death ends the helper (debug helper-orphan-on-parent-kill)', () => {
      const isAlive = (pid: number) => {
        try {
          process.kill(pid, 0)
          return true
        } catch {
          return false
        }
      }

      const waitUntil = async (
        predicate: () => boolean,
        timeoutMs: number
      ): Promise<boolean> => {
        const deadline = Date.now() + timeoutMs
        while (Date.now() < deadline) {
          if (predicate()) return true
          await new Promise((r) => setTimeout(r, 50))
        }
        return predicate()
      }

      const readStderr = (stageDir: string) => {
        try {
          return readFileSync(join(stageDir, 'stderr.log'), 'utf-8')
        } catch {
          return ''
        }
      }

      // Runs `script` under `sh -c` with the compiled helper's path and argv as "$0" "$@",
      // and returns what it printed on its first line (the pids it chose to report).
      const runShell = async (script: string, stageDir: string) => {
        const shell = spawn(
          '/bin/sh',
          [
            '-c',
            script,
            compiledHelperPath,
            '--appid',
            AVERNUM_APP_ID,
            '--port',
            '0'
          ],
          {
            cwd: stageDir,
            stdio: ['ignore', 'pipe', 'ignore'],
            env: authedEnv()
          }
        )
        const line = await new Promise<string>((resolvePromise, reject) => {
          let out = ''
          const timeout = setTimeout(
            () => reject(new Error(`shell reported no pids -- out: ${out}`)),
            5000
          )
          shell.stdout?.on('data', (data: Buffer) => {
            out += data.toString()
            if (out.includes('\n')) {
              clearTimeout(timeout)
              resolvePromise(out.trim())
            }
          })
        })
        shell.stdout?.destroy()
        return { shell, line }
      }

      test('SIGKILL of the spawning process ends a serving helper', async () => {
        const stageDir = mkdtempSync(join(profile.root, 'parent-death-'))
        // The helper's stderr goes to a file so the test can see it reach READY without holding
        // a pipe open; sh prints "<its own pid> <the helper's pid>" and then waits on it.
        const { shell, line } = await runShell(
          '"$0" "$@" >/dev/null 2>stderr.log & echo "$$ $!"; wait',
          stageDir
        )
        const [shellPid, helperPid] = line.split(' ').map(Number) as [
          number,
          number
        ]
        try {
          expect(shellPid).toBe(shell.pid)
          expect(
            await waitUntil(() => /READY /.test(readStderr(stageDir)), 8000)
          ).toBe(true)
          expect(isAlive(helperPid)).toBe(true)
          // The helper really is the shell's child, so the kill below is what orphans it.
          expect(
            execFileSync('ps', ['-o', 'ppid=', '-p', String(helperPid)], {
              env: profile.childEnv(),
              encoding: 'utf-8'
            }).trim()
          ).toBe(String(shellPid))

          process.kill(shellPid, 'SIGKILL')

          expect(await waitUntil(() => !isAlive(helperPid), 5000)).toBe(true)
          expect(readStderr(stageDir)).toContain(
            `PARENT parent pid=${shellPid} is gone`
          )
        } finally {
          // A failing assertion must not itself leak the orphan this test is about.
          if (isAlive(helperPid)) process.kill(helperPid, 'SIGKILL')
          if (isAlive(shellPid)) process.kill(shellPid, 'SIGKILL')
        }
      }, 20000)

      test('a helper started already reparented to launchd (ppid 1) exits before it serves', async () => {
        const stageDir = mkdtempSync(join(profile.root, 'parent-gone-'))
        // The outer sh exits at once; the background subshell is reparented to launchd and
        // only then exec()s the helper, so the helper is born with ppid 1.
        const { line } = await runShell(
          '( sleep 1; exec "$0" "$@" >/dev/null 2>stderr.log ) & echo "$!"',
          stageDir
        )
        const helperPid = Number(line)
        try {
          expect(
            await waitUntil(() => readStderr(stageDir).includes('PARENT'), 8000)
          ).toBe(true)
          expect(await waitUntil(() => !isAlive(helperPid), 5000)).toBe(true)
          const stderr = readStderr(stageDir)
          expect(stderr).toContain('PARENT parent pid=1 is gone')
          expect(stderr).not.toMatch(/LISTEN |READY /)
        } finally {
          if (isAlive(helperPid)) process.kill(helperPid, 'SIGKILL')
        }
      }, 20000)
    })
  }
)
