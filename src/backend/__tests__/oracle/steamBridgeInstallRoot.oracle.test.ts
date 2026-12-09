/**
 * The bridge install-root oracle (Phase 95.2-03, D-14): the vectors the Rust twin
 * `gamelib_steambridge::install::root::resolve_bridge_game_install_root` is held to.
 *
 * Drives the real `resolveBridgeGameInstallRoot` (`bridgeInstallState.ts`) on a fresh fake HOME with the
 * bottle override, the call shape of a fresh install (the install already knows the bottle it just placed
 * files into), and the real `resolveBridgeMode` (`steamclientLayerMode.ts`, the twin
 * `install::root::resolve_bridge_mode`), and records what they answered into
 * `src-tauri/crates/gamelib-steambridge/tests/fixtures/install_root/vectors.json`:
 *
 *   rootVectors  [{ name, bottleName, exe, answer }]   `answer` is a path or null (undefined)
 *   modeVectors  [{ drmWrapper, cegMarkers, answer }]  `drmWrapper`/`cegMarkers` null is undefined
 *   deltas       [{ name, reason, rustAnswer }]        a vector the Rust answers differently, on purpose
 *   count        the vectors recorded in the file (both lists)
 *   floor        the vectors the recorder is held to (this test carries the same number)
 *
 * Every path under the profile is spelled `<HOME>` in the file, so it never carries a path of the machine
 * that recorded it (T-95.2-06). No answer is typed by hand: each one is what the live TypeScript returned.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records the file from the TypeScript (write mode exists here, never
 * from Rust); the default run recomputes it and asserts it equals the committed file byte for byte, so a
 * hand edit of a vector fails.
 *
 * Kept until the TypeScript functions go (96, 97).
 */
import {
  mkdirSync,
  readFileSync,
  realpathSync,
  writeFileSync,
  existsSync
} from 'node:fs'
import { join } from 'node:path'
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import {
  normalisePaths,
  steamBridgeGoldenMode,
  withSteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'
import { getBottleSteamappsDir } from 'backend/storeManagers/steam/bottle'
import { resolveBridgeGameInstallRoot } from 'backend/storeManagers/steam/bridgeInstallState'
import {
  resolveBridgeMode,
  type BridgeMode
} from 'backend/storeManagers/steam/bridge/drm/steamclientLayerMode'
import type { SteamGameHandle } from 'backend/storeManagers/steam/router/steamGameHandle'

const FIXTURE_DIR = join(
  __dirname,
  '..',
  '..',
  '..',
  '..',
  'src-tauri',
  'crates',
  'gamelib-steambridge',
  'tests',
  'fixtures',
  'install_root'
)
const VECTORS_FILE = join(FIXTURE_DIR, 'vectors.json')

/**
 * The floors the test itself carries (82 D-05): lowering the file's `floor` alone cannot weaken them.
 * The Rust replay carries the same numbers.
 */
const INSTALL_ROOT_VECTOR_FLOOR = 18
const BRIDGE_MODE_VECTOR_FLOOR = 12

/** The one documented delta: why the Rust answers a relative exe path differently. */
const RELATIVE_EXE_REASON =
  "the TS resolved a relative exe against the sidecar's working directory; the Rust refuses it"

const BOTTLE = 'GameLibSteamBridge-1234'
const SIBLING_BOTTLE = 'GameLibSteamBridge-12345'
const OTHER_BOTTLE = 'GameLibSteamBridge-999'

interface RootVector {
  name: string
  bottleName: string
  exe: string
  answer: string | null
}

interface ModeVector {
  /** `null` is `undefined`: the exe was not read or did not parse. */
  drmWrapper: 'steamstub' | 'none' | null
  /** `null` is `undefined`: no marker list was passed. */
  cegMarkers: string[] | null
  answer: BridgeMode
}

interface Delta {
  name: string
  reason: string
  rustAnswer: string | null
}

interface VectorsFile {
  count: number
  floor: number
  rootVectors: RootVector[]
  modeVectors: ModeVector[]
  deltas: Delta[]
}

interface RootCase {
  name: string
  bottleName: string
  /** The exe, built from the bottle's own `common` directory by the case. */
  exe: (commonOf: (bottleName: string) => string) => string
}

/** The inputs: every exe is built from a bottle's own `steamapps/common`, never typed as a full path. */
const ROOT_CASES: RootCase[] = [
  {
    name: 'two-levels-under-common-dir',
    bottleName: BOTTLE,
    exe: (c) => `${c(BOTTLE)}/SyntheticGame/bin/win64/Game.exe`
  },
  {
    name: 'directly-in-common-dir',
    bottleName: BOTTLE,
    exe: (c) => `${c(BOTTLE)}/SyntheticGame/Game.exe`
  },
  {
    name: 'exactly-common',
    bottleName: BOTTLE,
    exe: (c) => c(BOTTLE)
  },
  {
    name: 'common-with-trailing-separator',
    bottleName: BOTTLE,
    exe: (c) => `${c(BOTTLE)}/`
  },
  {
    name: 'a-file-directly-in-common',
    bottleName: BOTTLE,
    exe: (c) => `${c(BOTTLE)}/Game.exe`
  },
  {
    name: 'dotdot-escapes-to-steamapps',
    bottleName: BOTTLE,
    exe: (c) => `${c(BOTTLE)}/../Game.exe`
  },
  {
    name: 'dotdot-escapes-the-bottle',
    bottleName: BOTTLE,
    exe: (c) => `${c(BOTTLE)}/../../../../../../../../Game.exe`
  },
  {
    name: 'sibling-bottle-whose-name-extends-this-one',
    bottleName: BOTTLE,
    exe: (c) => `${c(SIBLING_BOTTLE)}/SyntheticGame/Game.exe`
  },
  {
    name: 'this-bottle-whose-name-is-a-prefix-of-the-exes',
    bottleName: SIBLING_BOTTLE,
    exe: (c) => `${c(BOTTLE)}/SyntheticGame/Game.exe`
  },
  {
    name: 'a-different-bottle',
    bottleName: BOTTLE,
    exe: (c) => `${c(OTHER_BOTTLE)}/SyntheticGame/Game.exe`
  },
  {
    name: 'trailing-separator-on-the-exe',
    bottleName: BOTTLE,
    exe: (c) => `${c(BOTTLE)}/SyntheticGame/bin/`
  },
  {
    name: 'dot-segments-that-stay-inside',
    bottleName: BOTTLE,
    exe: (c) => `${c(BOTTLE)}/./SyntheticGame/./bin/../Game.exe`
  },
  {
    name: 'dotdot-that-switches-the-first-segment',
    bottleName: BOTTLE,
    exe: (c) => `${c(BOTTLE)}/SyntheticGame/../OtherGame/Game.exe`
  },
  {
    name: 'unicode-and-spaces-in-the-installdir',
    bottleName: BOTTLE,
    exe: (c) => `${c(BOTTLE)}/Spiel Gäme 日本語/bin/Game.exe`
  },
  {
    name: 'case-differing-common',
    bottleName: BOTTLE,
    exe: (c) =>
      `${c(BOTTLE).replace(/common$/, 'Common')}/SyntheticGame/Game.exe`
  },
  {
    name: 'installdir-named-with-leading-dots',
    bottleName: BOTTLE,
    exe: (c) => `${c(BOTTLE)}/..Synthetic/Game.exe`
  },
  {
    name: 'an-absolute-exe-elsewhere',
    bottleName: BOTTLE,
    exe: () => '/usr/bin/true'
  },
  {
    name: 'relative-exe-resolved-against-the-working-directory',
    bottleName: BOTTLE,
    exe: () => 'SyntheticGame/bin/Game.exe'
  }
]

/** The case whose exe is relative: the TS resolves it against the working directory, the Rust refuses it. */
const RELATIVE_EXE_CASE = 'relative-exe-resolved-against-the-working-directory'

async function recordRootVectors(): Promise<RootVector[]> {
  return withSteamBridgeOracleProfile((profile) => {
    const viewOf = (home: string) => {
      const paths = { userHome: home }
      return {
        handle: {
          appId: '1000000',
          deps: { paths }
        } as unknown as SteamGameHandle,
        commonOf: (bottleName: string): string =>
          `${getBottleSteamappsDir(paths, bottleName)}/common`
      }
    }
    const view = viewOf(profile.home)
    const out: RootVector[] = []
    for (const c of ROOT_CASES) {
      let exe: string
      let answer: string | undefined
      if (c.name === RELATIVE_EXE_CASE) {
        // A relative exe resolves against the working directory. The sidecar stands in the bottle's
        // `common`, so the TypeScript answers a real install root, which the Rust refuses (the documented
        // delta). node resolves against the real path of the working directory, so this one case runs over
        // the real path of the profile (`/private/var/...` on macOS), which `normalisePaths` also spells
        // `<HOME>`.
        const real = viewOf(realpathSync(profile.home))
        const common = real.commonOf(c.bottleName)
        mkdirSync(common, { recursive: true })
        exe = c.exe(real.commonOf)
        const before = process.cwd()
        process.chdir(common)
        try {
          answer = resolveBridgeGameInstallRoot(real.handle, exe, c.bottleName)
        } finally {
          process.chdir(before)
        }
      } else {
        exe = c.exe(view.commonOf)
        answer = resolveBridgeGameInstallRoot(view.handle, exe, c.bottleName)
      }
      out.push(
        normalisePaths(
          {
            name: c.name,
            bottleName: c.bottleName,
            exe,
            answer: answer ?? null
          },
          profile.home
        )
      )
    }
    return out
  })
}

/** The wrapper values `resolveBridgeMode` is asked about: `null` is `undefined` (the exe was not read). */
const WRAPPERS: ModeVector['drmWrapper'][] = ['steamstub', 'none', null]

/** The marker lists: `null` is `undefined` (none passed), then empty, one and two markers. */
const MARKERS: ModeVector['cegMarkers'][] = [
  null,
  [],
  ['steam_drmp.dll'],
  ['steam_drmp.dll', 'steamclient64.dll']
]

function recordModeVectors(): ModeVector[] {
  const out: ModeVector[] = []
  for (const drmWrapper of WRAPPERS) {
    for (const cegMarkers of MARKERS) {
      out.push({
        drmWrapper,
        cegMarkers,
        answer: resolveBridgeMode(
          drmWrapper ?? undefined,
          cegMarkers ?? undefined
        )
      })
    }
  }
  return out
}

function buildFile(
  rootVectors: RootVector[],
  modeVectors: ModeVector[]
): VectorsFile {
  const deltas: Delta[] = [
    { name: RELATIVE_EXE_CASE, reason: RELATIVE_EXE_REASON, rustAnswer: null }
  ]
  return {
    count: rootVectors.length + modeVectors.length,
    floor: INSTALL_ROOT_VECTOR_FLOOR + BRIDGE_MODE_VECTOR_FLOOR,
    rootVectors,
    modeVectors,
    deltas
  }
}

describe('steamBridgeInstallRoot oracle (95.2-03)', () => {
  it('records or compares the install-root and bridge-mode vectors against the live TypeScript', async () => {
    const file = buildFile(await recordRootVectors(), recordModeVectors())
    assertAtOrAboveFloor(
      'install_root root vectors',
      file.rootVectors.length,
      INSTALL_ROOT_VECTOR_FLOOR
    )
    assertAtOrAboveFloor(
      'install_root mode vectors',
      file.modeVectors.length,
      BRIDGE_MODE_VECTOR_FLOOR
    )
    expect(file.count).toBe(file.floor)

    const text = `${JSON.stringify(file, null, 2)}\n`
    if (steamBridgeGoldenMode() === 'write') {
      mkdirSync(FIXTURE_DIR, { recursive: true })
      writeFileSync(VECTORS_FILE, text)
      return
    }
    if (!existsSync(VECTORS_FILE)) {
      throw new Error(
        'install_root/vectors.json is missing, record it with GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1'
      )
    }
    expect(text).toBe(readFileSync(VECTORS_FILE, 'utf8'))
  })

  it('answers a real install root for the one delta vector, and the sibling-prefix vector answers none', async () => {
    const vectors = await recordRootVectors()
    const relative = vectors.find((v) => v.name === RELATIVE_EXE_CASE)
    expect(relative?.answer).not.toBeNull()
    const sibling = vectors.find((v) =>
      v.name.startsWith('sibling-bottle-whose-name-extends')
    )
    expect(sibling?.answer).toBeNull()
  })
})
