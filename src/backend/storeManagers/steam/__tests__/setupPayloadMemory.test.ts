/**
 * quick 261203-nww: the bottle installer's whole-download memory, on a real filesystem. A file
 * merely present at `dest` is never trusted; only a size this memory saw a download finish is.
 * Calls run one at a time, the size is forgotten before each download, and a rejected download
 * neither leaves a size behind nor blocks the next call. Mirrors `ClientSetup::fetch_payload`
 * (261203-7fy). No spawn and no timer, so neither the fake-HOME rule nor the exit contract applies.
 */
import {
  existsSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  unlinkSync,
  writeFileSync
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { createSetupPayloadMemory } from '../setupPayloadMemory'

const WHOLE = Buffer.alloc(4096, 0x5a)

const macrotask = async () =>
  new Promise<void>((resolve) => setImmediate(resolve))

let dir: string
let dest: string

beforeEach(() => {
  dir = mkdtempSync(join(tmpdir(), 'setup-payload-'))
  dest = join(dir, 'SteamSetup.exe')
})

afterEach(() => {
  rmSync(dir, { recursive: true, force: true })
})

/** A scripted download that writes the whole payload and counts its calls. */
function wholeDownload() {
  const d = {
    calls: 0,
    run: () => {
      d.calls++
      writeFileSync(dest, WHOLE)
      return Promise.resolve()
    }
  }
  return d
}

describe('createSetupPayloadMemory', () => {
  it('261203-nww: a file already at dest before any call is downloaded again and ends whole', async () => {
    writeFileSync(dest, WHOLE.subarray(0, 100))
    const memory = createSetupPayloadMemory()
    const download = wholeDownload()

    await memory.fetchWhole(dest, download.run)

    expect(download.calls).toBe(1)
    expect(readFileSync(dest).equals(WHOLE)).toBe(true)
  })

  it('261203-nww: after a whole download an untouched file is not downloaded again', async () => {
    const memory = createSetupPayloadMemory()
    const download = wholeDownload()

    await memory.fetchWhole(dest, download.run)
    await memory.fetchWhole(dest, download.run)

    expect(download.calls).toBe(1)
  })

  it('261203-nww: a file cut, replaced by another size, or deleted since the download is downloaded again', async () => {
    const memory = createSetupPayloadMemory()
    const download = wholeDownload()
    await memory.fetchWhole(dest, download.run)

    writeFileSync(dest, WHOLE.subarray(0, 1000))
    await memory.fetchWhole(dest, download.run)
    expect(download.calls).toBe(2)

    writeFileSync(dest, Buffer.concat([WHOLE, Buffer.from('more')]))
    await memory.fetchWhole(dest, download.run)
    expect(download.calls).toBe(3)

    unlinkSync(dest)
    await memory.fetchWhole(dest, download.run)
    expect(download.calls).toBe(4)
    expect(readFileSync(dest).equals(WHOLE)).toBe(true)
  })

  it('261203-nww: a download that writes some bytes and rejects rejects the call, and the next call downloads again', async () => {
    const memory = createSetupPayloadMemory()
    const boom = new Error('ENOSPC')
    let calls = 0
    const failing = () => {
      calls++
      writeFileSync(dest, WHOLE.subarray(0, 512))
      return Promise.reject(boom)
    }

    await expect(memory.fetchWhole(dest, failing)).rejects.toBe(boom)
    expect(existsSync(dest)).toBe(true)

    const download = wholeDownload()
    await memory.fetchWhole(dest, download.run)
    expect(calls).toBe(1)
    expect(download.calls).toBe(1)
  })

  it('261203-nww: a re-download that writes exactly the remembered size and rejects leaves nothing remembered', async () => {
    const memory = createSetupPayloadMemory()
    const download = wholeDownload()
    await memory.fetchWhole(dest, download.run)

    writeFileSync(dest, WHOLE.subarray(0, 10))
    const boom = new Error('killed mid-join')
    const sameSizeThenReject = () => {
      writeFileSync(dest, Buffer.alloc(WHOLE.length, 0x00))
      return Promise.reject(boom)
    }
    await expect(memory.fetchWhole(dest, sameSizeThenReject)).rejects.toBe(boom)

    await memory.fetchWhole(dest, download.run)
    expect(download.calls).toBe(2)
    expect(readFileSync(dest).equals(WHOLE)).toBe(true)
  })

  it('261203-nww: a download that resolves but leaves no file is downloaded again next call', async () => {
    const memory = createSetupPayloadMemory()
    let calls = 0
    const noFile = () => {
      calls++
      return Promise.resolve()
    }

    await memory.fetchWhole(dest, noFile)
    await memory.fetchWhole(dest, noFile)

    expect(calls).toBe(2)
  })

  it('261203-nww: two overlapping calls share one download, never two in flight, and each sees the whole file', async () => {
    const memory = createSetupPayloadMemory()
    let calls = 0
    let inFlight = 0
    let maxInFlight = 0
    const slow = async () => {
      calls++
      inFlight++
      maxInFlight = Math.max(maxInFlight, inFlight)
      writeFileSync(dest, WHOLE.subarray(0, WHOLE.length / 2))
      await macrotask()
      writeFileSync(dest, WHOLE)
      inFlight--
    }
    const wholeAtResolve: boolean[] = []
    const call = () =>
      memory
        .fetchWhole(dest, slow)
        .then(() => wholeAtResolve.push(readFileSync(dest).equals(WHOLE)))

    await Promise.all([call(), call()])

    expect(calls).toBe(1)
    expect(maxInFlight).toBe(1)
    expect(wholeAtResolve).toEqual([true, true])
  })

  it('261203-nww: a rejected first call does not block an overlapping second call, which runs its own download', async () => {
    const memory = createSetupPayloadMemory()
    const boom = new Error('network down')
    const failing = async () => {
      await macrotask()
      throw boom
    }
    const download = wholeDownload()

    const first = memory.fetchWhole(dest, failing)
    const second = memory.fetchWhole(dest, download.run)

    await expect(first).rejects.toBe(boom)
    await expect(second).resolves.toBeUndefined()
    expect(download.calls).toBe(1)
    expect(readFileSync(dest).equals(WHOLE)).toBe(true)
  })

  it('261203-nww: construction probes nothing until the first fetchWhole', async () => {
    const sizeOf = jest.fn((path: string) =>
      existsSync(path) ? WHOLE.length : undefined
    )
    const memory = createSetupPayloadMemory({ sizeOf })
    expect(sizeOf).not.toHaveBeenCalled()

    await memory.fetchWhole(dest, wholeDownload().run)
    expect(sizeOf).toHaveBeenCalled()
  })
})
