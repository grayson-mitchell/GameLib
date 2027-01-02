/**
 * Quick 270102-fij: the switch to GameLib's patched legendary. With the five
 * digests of meta/legendary/release.json pinned, downloadLegendary takes its assets from
 * this repository's release and checks each before writing; with none pinned
 * it takes upstream's.
 *
 * meta/legendary/release.json is replaced by a pinned one here, so these tests say
 * the same thing before and after the real file is pinned. child_process,
 * fs/promises' writes and global fetch are mocked: no network, nothing under
 * public/bin.
 */
import { createHash } from 'crypto'
import { EventEmitter } from 'events'
import { readFileSync } from 'fs'
import { tmpdir } from 'os'
import { join, resolve } from 'path'

// Named `mock*` so the hoisted jest.mock factory below may use them.
const mockAssetNames = [
  'legendary_linux_x64',
  'legendary_linux_arm64',
  'legendary_windows_x64.exe',
  'legendary_windows_arm64.exe',
  'legendary_macOS_arm64_onedir.tar.gz'
]
const FIXTURE = Buffer.from('PATCHED-NILE-BYTES')
const mockFixtureDigest =
  '75fd8da58e432d677a4e6cf4ff2286a90936cc1bd691beb17bf9440bfbdd33b1'

jest.mock('child_process', () => ({ spawn: jest.fn() }))

jest.mock('fs/promises', () => ({
  chmod: jest.fn(),
  mkdir: jest.fn(),
  readFile: jest.fn(),
  rm: jest.fn(),
  stat: jest.fn(),
  writeFile: jest.fn()
}))

jest.mock('../legendary/release.json', () => ({
  upstream: { repo: 'legendary-gl/legendary', tag: '0.21.0', commit: '0' },
  version: '0.21.0-gamelib.9',
  runId: '9',
  digests: Object.fromEntries(
    mockAssetNames.map((name) => [name, mockFixtureDigest])
  )
}))

import { spawn } from 'child_process'
import { chmod, readFile, stat, writeFile } from 'fs/promises'

import {
  compareDownloadedTags,
  downloadLegendary,
  storeDownloadedTags
} from '../downloadHelperBinaries'
import {
  downloadTags,
  RELEASE_TAGS,
  resolvePatchedLegendary
} from '../releaseTags'

const RELEASE_URL =
  'https://github.com/grayson-mitchell/GameLib/releases/download/legendary-0.21.0-gamelib.9'
const ARCHIVE = 'legendary_macOS_arm64_onedir.tar.gz'
const FLAT_PATHS = {
  legendary_linux_x64: join('public', 'bin', 'x64', 'linux', 'legendary'),
  legendary_linux_arm64: join('public', 'bin', 'arm64', 'linux', 'legendary'),
  'legendary_windows_x64.exe': join(
    'public',
    'bin',
    'x64',
    'win32',
    'legendary.exe'
  ),
  'legendary_windows_arm64.exe': join(
    'public',
    'bin',
    'arm64',
    'win32',
    'legendary.exe'
  )
}

const sha256 = (buffer: Buffer) =>
  createHash('sha256').update(buffer).digest('hex')

const mockedSpawn = spawn as unknown as jest.Mock
const mockedChmod = chmod as jest.Mock
const mockedReadFile = readFile as jest.Mock
const mockedStat = stat as jest.Mock
const mockedWriteFile = writeFile as jest.Mock
const mockedFetch = jest.fn()

;(global as unknown as { fetch: jest.Mock }).fetch = mockedFetch

/** Every fetch succeeds; the asset named `wrong` gets other bytes. */
function serveAssets(wrong?: string) {
  mockedFetch.mockImplementation(async (url: string) => {
    const body =
      wrong && url.endsWith(`/${wrong}`) ? Buffer.from('OTHER') : FIXTURE
    return {
      status: 200,
      arrayBuffer: async () =>
        body.buffer.slice(body.byteOffset, body.byteOffset + body.byteLength)
    }
  })
}

/** tar lists a safe archive, and extracts it. */
function serveTar() {
  mockedSpawn.mockImplementation((_command: string, args: string[]) => {
    const child = Object.assign(new EventEmitter(), {
      stdout: new EventEmitter(),
      stderr: new EventEmitter()
    })
    process.nextTick(() => {
      if (args[0] === '-tzf') {
        child.stdout.emit(
          'data',
          Buffer.from('legendary/\nlegendary/legendary\n')
        )
      }
      child.emit('close', 0)
    })
    return child
  })
}

const fetchedUrls = () =>
  mockedFetch.mock.calls.map((call) => call[0] as string).sort()

const writtenPaths = () =>
  mockedWriteFile.mock.calls.map((call) => call[0] as string).sort()

/** Lets the downloads that outlive a rejected Promise.all finish. */
const settle = () => new Promise((done) => setImmediate(done))

const RUNNER_TARGET_ENV = 'GAMELIB_RUNNER_TARGET_PLATFORM'
let previousTarget: string | undefined

beforeEach(() => {
  previousTarget = process.env[RUNNER_TARGET_ENV]
  process.env[RUNNER_TARGET_ENV] = 'win32'
  mockedStat.mockResolvedValue({ mode: 0o755 })
  jest.spyOn(console, 'log').mockImplementation(() => undefined)
})

afterEach(() => {
  if (previousTarget === undefined) delete process.env[RUNNER_TARGET_ENV]
  else process.env[RUNNER_TARGET_ENV] = previousTarget
})

describe('downloadLegendary with digests pinned', () => {
  it('takes the four flat assets from this repository and none from upstream', async () => {
    serveAssets()

    await downloadLegendary()

    expect(fetchedUrls()).toEqual(
      Object.keys(FLAT_PATHS)
        .map((name) => `${RELEASE_URL}/${name}`)
        .sort()
    )
    expect(writtenPaths()).toEqual(Object.values(FLAT_PATHS).sort())
    for (const call of mockedWriteFile.mock.calls) {
      expect(call[1]).toEqual(FIXTURE)
    }
    expect(mockedChmod.mock.calls.sort()).toEqual(
      [
        [FLAT_PATHS.legendary_linux_arm64, '755'],
        [FLAT_PATHS.legendary_linux_x64, '755']
      ].sort()
    )
    expect(mockedSpawn).not.toHaveBeenCalled()
  })

  it('on a darwin target also extracts the onedir archive of the same release', async () => {
    process.env[RUNNER_TARGET_ENV] = 'darwin'
    serveAssets()
    serveTar()

    await downloadLegendary()

    expect(fetchedUrls()).toEqual(
      mockAssetNames.map((name) => `${RELEASE_URL}/${name}`).sort()
    )
    expect(writtenPaths()).toContain(join(tmpdir(), ARCHIVE))
    expect(mockedSpawn.mock.calls.map((call) => call[1])).toEqual([
      ['-tzf', ARCHIVE],
      [
        '-xzf',
        ARCHIVE,
        '-C',
        resolve('public/bin/arm64/darwin').split('\\').join('/')
      ]
    ])
  })

  it.each([
    ['legendary_linux_x64', 'win32', FLAT_PATHS.legendary_linux_x64],
    [ARCHIVE, 'darwin', join(tmpdir(), ARCHIVE)]
  ])(
    'refuses %s with a wrong digest and writes nothing of it',
    async (asset, target, path) => {
      process.env[RUNNER_TARGET_ENV] = target
      serveAssets(asset)
      serveTar()

      const error = await downloadLegendary().then(
        () => undefined,
        (reason: Error) => reason
      )
      await settle()

      expect(error?.message).toContain(asset)
      expect(error?.message).toContain(sha256(FIXTURE))
      expect(error?.message).toContain(sha256(Buffer.from('OTHER')))
      expect(writtenPaths()).not.toContain(path)
      expect(mockedSpawn).not.toHaveBeenCalled()
    }
  )
})

describe('.release_tags with digests pinned', () => {
  it('a tree with upstream legendary downloads legendary again', async () => {
    mockedReadFile.mockResolvedValue(
      JSON.stringify({ ...downloadTags(), legendary: RELEASE_TAGS.legendary })
    )

    expect(await compareDownloadedTags()).toEqual(['legendary'])
  })

  it('a tree with the patched legendary downloads nothing', async () => {
    mockedReadFile.mockResolvedValue(
      JSON.stringify({ ...downloadTags(), legendary: '0.21.0-gamelib.9' })
    )

    expect(await compareDownloadedTags()).toEqual([])
  })

  it('stores the patched version', async () => {
    await storeDownloadedTags()

    expect(
      JSON.parse(mockedWriteFile.mock.calls[0]?.[1] as string)
    ).toHaveProperty('legendary', '0.21.0-gamelib.9')
  })
})

describe('resolvePatchedLegendary', () => {
  const release = (digests: Array<string | null>) => ({
    version: '0.21.0-gamelib.2',
    digests: Object.fromEntries(
      mockAssetNames.map((name, index) => [name, digests[index] ?? null])
    )
  })
  const hex = 'a'.repeat(64)

  it('is null with five null digests', () => {
    expect(
      resolvePatchedLegendary(release([null, null, null, null, null]))
    ).toBeNull()
  })

  it('names the version, release tag and digests with five digests', () => {
    const pinned = release([hex, hex, hex, hex, hex])

    expect(resolvePatchedLegendary(pinned)).toEqual({
      version: '0.21.0-gamelib.2',
      releaseTag: 'legendary-0.21.0-gamelib.2',
      digests: pinned.digests
    })
  })

  it.each([
    ['some null and some not', [hex, hex, hex, hex, null]],
    ['a short digest', [hex, hex, hex, hex, 'a'.repeat(63)]],
    ['a digest that is not hex', [hex, hex, hex, hex, 'g'.repeat(64)]]
  ])('throws for %s', (_name, digests) => {
    expect(() => resolvePatchedLegendary(release(digests))).toThrow(
      'meta/legendary/release.json'
    )
  })

  it('downloadTags(null, null, null) is RELEASE_TAGS', () => {
    expect(downloadTags(null, null, null)).toEqual(RELEASE_TAGS)
    expect(Object.keys(downloadTags())).toEqual(Object.keys(RELEASE_TAGS))
  })
})

describe('the committed meta/legendary/release.json', () => {
  const real = jest.requireActual<{
    upstream: { tag: string }
    version: string
    digests: Record<string, string | null>
  }>('../legendary/release.json')

  it('names the five assets', () => {
    expect(Object.keys(real.digests)).toEqual(mockAssetNames)
  })

  it('is a patch of the upstream version GameLib pins', () => {
    expect(real.upstream.tag).toBe(RELEASE_TAGS.legendary)
    expect(real.version).toMatch(
      new RegExp(
        `^${RELEASE_TAGS.legendary.replace(/\./g, '\\.')}-gamelib\\.\\d+$`
      )
    )
  })

  it('names the version the patch gives legendary', () => {
    const patch = readFileSync(
      join(__dirname, '..', 'legendary', 'resume-downloads.patch'),
      'utf-8'
    )

    // the version stays three numbers, for legendary's own update check
    const [version, gamelib] = real.version.split('-')
    expect(patch).toContain(`+__version__ = '${version}'\n`)
    expect(patch).toContain(`, ${gamelib}'\n`)
  })
})
