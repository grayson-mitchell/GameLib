/**
 * Phase 99-16 (RET-02, RET-03). Covers `meta/noNodeInPackage.cjs`, the inspection of an unpacked
 * release package for a Node runtime or the sidecar.
 *
 * Fake-HOME rule: the script reads no profile, but every spawn under `meta/` runs under
 * createFakeHomeProfile().childEnv().
 */
import { spawnSync } from 'node:child_process'
import {
  chmodSync,
  mkdirSync,
  mkdtempSync,
  rmSync,
  symlinkSync,
  writeFileSync
} from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'

import {
  createFakeHomeProfile,
  type FakeHomeProfile
} from '../testUtils/fakeHomeProfile'

const SCRIPT = join(__dirname, '..', 'noNodeInPackage.cjs')

// Spelled out here, not imported from the script, so a needle dropped or mistyped there fails.
const NEEDLES = [
  'NODE_SEA_FUSE_fce680ab2cc467b6e072b8b5df1996b2',
  'node_module_register',
  'https://nodejs.org/download/release/'
] as const

/** Stand-in program bytes around the needles, to prove none of them reaches the output. */
const NEIGHBOUR = 'neighbouring-binary-bytes'

const posixOnly = process.platform === 'win32' ? test.skip : test

let dir: string
let profile: FakeHomeProfile

beforeEach(() => {
  dir = mkdtempSync(join(tmpdir(), 'gamelib-no-node-'))
  profile = createFakeHomeProfile({ prefix: 'gamelib-no-node-home-' })
})

afterEach(() => {
  rmSync(dir, { recursive: true, force: true })
  profile.dispose()
})

function file(relative: string, strings: readonly string[] = []): string {
  const path = join(dir, relative)
  const parts = strings.map((text) => `\0${NEIGHBOUR}${text}${NEIGHBOUR}\0`)
  mkdirSync(dirname(path), { recursive: true })
  writeFileSync(
    path,
    Buffer.from(`\x7fELF${NEIGHBOUR}${parts.join('')}`, 'latin1')
  )
  return path
}

/** A clean unpacked package of three files. */
function cleanTree(name = 'tree'): string {
  file(`${name}/Contents/MacOS/gamelib-shell`, ['gamelib-sidecar'])
  file(`${name}/Contents/Resources/public/nodes.json`)
  file(`${name}/Contents/Info.plist`, ['__GAMELIB_SIDECAR_READY__'])
  return join(dir, name)
}

function control(needles: readonly string[] = NEEDLES): string {
  return file('control/node', needles)
}

function run(...args: string[]) {
  const result = spawnSync(process.execPath, [SCRIPT, ...args], {
    env: profile.childEnv(),
    encoding: 'utf8'
  })
  return {
    status: result.status,
    output: `${result.stdout}${result.stderr}`
  }
}

function inspect(tree: string, minFiles = 3, controlFile = control()) {
  return run(
    '--tree',
    tree,
    '--min-files',
    String(minFiles),
    '--control',
    controlFile
  )
}

describe('meta/noNodeInPackage.cjs', () => {
  test('a clean tree exits 0 and states the file count and total bytes', () => {
    // The sidecar's name and ready line inside a program are not needles (v0.15.6 shells hold both).
    const { status, output } = inspect(cleanTree())

    expect(status).toBe(0)
    expect(output).toMatch(
      /^inspected files=3 bytes=\d+ findings=0 result=clean$/m
    )
    expect(output).not.toContain('FOUND')
    expect(output).not.toContain(NEIGHBOUR)
  })

  test.each([
    ['gamelib-sidecar', 'gamelib-sidecar*'],
    ['GameLib-Sidecar-aarch64-apple-darwin', 'gamelib-sidecar*'],
    ['node', 'node'],
    ['Node.exe', 'node.exe'],
    ['keytar.NODE', '*.node'],
    ['libnode.127.dylib', 'libnode*']
  ])('a file named %s is reported by name', (name, pattern) => {
    const tree = cleanTree()
    const planted = file(`tree/Contents/Resources/${name}`)

    const { status, output } = inspect(tree)

    expect(status).toBe(1)
    expect(output).toContain(`FOUND name=${pattern} file=${planted}`)
    expect(output).toMatch(/findings=1 result=found$/m)
  })

  test.each(NEEDLES)(
    'a file holding %s is reported by content, without the surrounding bytes',
    (needle) => {
      const tree = cleanTree()
      const planted = file('tree/Contents/Resources/helper', [needle, needle])

      const { status, output } = inspect(tree)

      expect(status).toBe(1)
      expect(output).toContain(`FOUND needle=${needle} count=2 file=${planted}`)
      expect(output).not.toContain(NEIGHBOUR)
    }
  )

  test('a tree with fewer files than the minimum proves nothing', () => {
    const { status, output } = inspect(cleanTree(), 4)

    expect(status).toBe(2)
    expect(output).toContain('holds 3 files, fewer than 4')
    expect(output).toMatch(/result=nothing-proven$/m)
  })

  test('the minimum holds for each tree, so a full one cannot cover for an empty one', () => {
    const full = cleanTree()
    const empty = join(dir, 'empty')
    mkdirSync(empty)

    const { status, output } = run(
      '--tree',
      full,
      empty,
      '--min-files',
      '2',
      '--control',
      control()
    )

    expect(status).toBe(2)
    expect(output).toContain(`tree ${empty} holds 0 files`)
  })

  test('every tree is inspected, not only the first', () => {
    const clean = cleanTree()
    const dirty = cleanTree('dirty')
    const planted = file('dirty/node')

    const { status, output } = run(
      '--tree',
      clean,
      dirty,
      '--min-files',
      '3',
      '--control',
      control()
    )

    expect(status).toBe(1)
    expect(output).toContain(`FOUND name=node file=${planted}`)
  })

  test.each(NEEDLES)(
    'a control without %s proves nothing and exits 2',
    (gone) => {
      const without = control(NEEDLES.filter((needle) => needle !== gone))

      const { status, output } = inspect(cleanTree(), 3, without)

      expect(status).toBe(2)
      expect(output).toContain(`does not hold ${gone}`)
    }
  )

  test('a finding exits 1 even when the control proves nothing', () => {
    const tree = cleanTree()
    file('tree/node')

    const { status } = inspect(tree, 100, join(dir, 'no-such-control'))

    expect(status).toBe(1)
  })

  test('an empty control proves nothing', () => {
    const empty = join(dir, 'empty-control')
    writeFileSync(empty, '')

    const { status, output } = inspect(cleanTree(), 3, empty)

    expect(status).toBe(2)
    expect(output).toContain(`the control ${empty} does not hold`)
  })

  test('a missing control proves nothing', () => {
    const missing = join(dir, 'no-such-control')

    const { status, output } = inspect(cleanTree(), 3, missing)

    expect(status).toBe(2)
    expect(output).toContain(`cannot read the control ${missing}: ENOENT`)
  })

  test('an empty file in a tree is fine', () => {
    const tree = cleanTree()
    writeFileSync(join(tree, 'empty'), '')

    expect(inspect(tree).status).toBe(0)
  })

  test('a tree that cannot be read proves nothing', () => {
    const { status, output } = inspect(join(dir, 'no-such-tree'))

    expect(status).toBe(2)
    expect(output).toContain('cannot read')
  })

  posixOnly('a file that cannot be read proves nothing', () => {
    const tree = cleanTree()
    const locked = file('tree/locked')
    chmodSync(locked, 0o000)

    const { status, output } = inspect(tree)

    expect(status).toBe(2)
    expect(output).toContain(`cannot read ${locked}: EACCES`)
  })

  posixOnly('a link to a sidecar outside the tree is not followed', () => {
    const tree = cleanTree()
    file('outside/gamelib-sidecar', NEEDLES)
    symlinkSync(join(dir, 'outside'), join(tree, 'Applications'))
    symlinkSync(join(dir, 'outside', 'gamelib-sidecar'), join(tree, 'shortcut'))

    const { status, output } = inspect(tree)

    expect(status).toBe(0)
    expect(output).toMatch(/files=3 /)
    expect(output).not.toContain('FOUND')
  })

  // The default control is the Node that runs the script. A shared build (Homebrew) keeps its
  // program in libnode, so this fails there if the script reads the launcher instead.
  test('without --control the running Node proves the needles', () => {
    const { status, output } = run('--tree', cleanTree(), '--min-files', '3')

    expect(output).not.toContain('does not hold')
    expect(status).toBe(0)
  })

  test.each([
    [[]],
    [['--tree', '.']],
    [['--min-files', '1']],
    [['--tree', '.', '--min-files', '0']],
    [['--tree', '.', '--min-files', 'many']],
    [['--tree', '.', '--min-files', '1', '--control']],
    [['--tree', '.', '--min-files', '1', '--unknown', 'x']],
    [['.', '--min-files', '1']]
  ])('bad usage %j exits 2 with the usage line', (args) => {
    const { status, output } = run(...args)

    expect(status).toBe(2)
    expect(output).toContain('usage: node meta/noNodeInPackage.cjs')
  })
})
