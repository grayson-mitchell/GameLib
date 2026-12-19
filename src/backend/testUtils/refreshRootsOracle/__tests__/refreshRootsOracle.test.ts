/**
 * The refresh-roots oracle (98.2-14): drives the real TypeScript roots builder through each case and records, or compares,
 * the golden the Rust port (`steam_refresh_facts`) replays. `GAMELIB_WRITE_REFRESH_ROOTS_GOLDEN=1` records; the default
 * run compares, so a hand edit of a golden or a change in the TypeScript fails here. It goes with the builder.
 */
import * as environment from 'backend/constants/environment'
import * as logger from 'backend/logger'
import {
  assertRefreshRootsManifest,
  runRefreshRootsCase,
  syncRefreshRootsManifest,
  writeOrCompareRefreshRootsGolden,
  type RefreshRootsCase
} from '../harness'

const BOTTLES = 'Library/Application Support/CrossOver/Bottles'
const STEAM = 'Library/Application Support/Steam'
const X86 = 'drive_c/Program Files (x86)/Steam'
const PLAIN = 'drive_c/Program Files/Steam'

const conf = (bottle: string): string => `${BOTTLES}/${bottle}/cxbottle.conf`
const steamapps = (bottle: string, root = X86): string =>
  `${BOTTLES}/${bottle}/${root}/steamapps`

const CASES: RefreshRootsCase[] = [
  {
    id: 'linux-steam-root-only',
    description:
      'off macOS only the native root is sent, whatever bottles exist, and its quotes are stripped',
    platform: 'linux',
    tree: {
      dirs: [`${STEAM}/steamapps`],
      files: [conf('GameLibSteam'), conf('GameLibSteamBridge-570')]
    },
    defaultSteamPath: `'<HOME>/${STEAM}'`,
    bottleConfig: {},
    libraryIds: ['570'],
    unresolvable: []
  },
  {
    id: 'mac-no-bottle',
    description:
      'no provisioned Steam bottle and no ready bridge bottle: a bottle directory without cxbottle.conf is neither',
    platform: 'darwin',
    tree: {
      dirs: [
        `${STEAM}/steamapps`,
        steamapps('GameLibSteam'),
        steamapps('GameLibSteamBridge-570')
      ],
      files: []
    },
    defaultSteamPath: `<HOME>/${STEAM}`,
    bottleConfig: {},
    libraryIds: ['570'],
    unresolvable: []
  },
  {
    id: 'mac-bottle-no-bridge',
    description:
      'the provisioned default bottle; the retired shared bridge bottle and a non-numeric one are no bridge bottle',
    platform: 'darwin',
    tree: {
      dirs: [steamapps('GameLibSteam')],
      files: [
        conf('GameLibSteam'),
        `${BOTTLES}/GameLibSteam/${X86}/steam.exe`,
        conf('GameLibSteamBridge'),
        conf('GameLibSteamBridge-abc')
      ]
    },
    defaultSteamPath: `<HOME>/${STEAM}`,
    bottleConfig: {},
    libraryIds: ['570'],
    unresolvable: []
  },
  {
    id: 'mac-bottle-names-differ',
    description:
      'provisioned is read for bottleName, the steamapps root for wineCrossoverBottle, here under the 32-bit layout',
    platform: 'darwin',
    tree: {
      dirs: [steamapps('Renamed', PLAIN)],
      files: [conf('Provisioned')]
    },
    defaultSteamPath: `<HOME>/${STEAM}`,
    bottleConfig: {
      bottleName: 'Provisioned',
      wineCrossoverBottle: 'Renamed'
    },
    libraryIds: [],
    unresolvable: []
  },
  {
    id: 'mac-bottle-name-not-provisioned',
    description:
      'a stored bottleName that was never created leaves the bottle root null, whatever wineCrossoverBottle holds',
    platform: 'darwin',
    tree: {
      dirs: [steamapps('GameLibSteam')],
      files: [conf('GameLibSteam')]
    },
    defaultSteamPath: `<HOME>/${STEAM}`,
    bottleConfig: { bottleName: 'Missing' },
    libraryIds: [],
    unresolvable: []
  },
  {
    id: 'mac-two-bridge-bottles',
    description:
      'two ready bridge bottles by ascending appId; candidates from the library, the bottle suffixes and the manifests; a non-numeric and an 11-digit id ignored; an unresolvable root is null',
    platform: 'darwin',
    tree: {
      dirs: [steamapps('GameLibSteamBridge-570')],
      files: [
        conf('GameLibSteam'),
        conf('GameLibSteamBridge-570'),
        conf('GameLibSteamBridge-30'),
        `${steamapps('GameLibSteamBridge-570')}/appmanifest_77.acf`,
        `${steamapps('GameLibSteamBridge-570')}/appmanifest_12345678901.acf`,
        `${steamapps('GameLibSteamBridge-570')}/appmanifest_abc.acf`,
        `${steamapps('GameLibSteamBridge-570')}/appmanifest_88.acf.tmp`,
        `${steamapps('GameLibSteamBridge-570')}/notes.txt`
      ]
    },
    defaultSteamPath: `<HOME>/${STEAM}`,
    bottleConfig: {},
    libraryIds: ['10', '20', '12345678901', 'abc'],
    unresolvable: ['20']
  },
  {
    id: 'mac-bridge-long-suffix',
    description:
      'a bridge bottle with an 11-digit suffix is listed but its suffix is no candidate; with no other id the map is empty',
    platform: 'darwin',
    tree: {
      dirs: [],
      files: [conf('GameLibSteamBridge-12345678901')]
    },
    defaultSteamPath: `<HOME>/${STEAM}`,
    bottleConfig: {},
    libraryIds: [],
    unresolvable: []
  }
]

const FLOOR = 7

beforeEach(() => {
  jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
  jest.spyOn(logger, 'logInfo').mockImplementation(() => undefined)
})

afterEach(() => {
  jest.restoreAllMocks()
})

afterAll(() => {
  syncRefreshRootsManifest(
    CASES.map((c) => c.id),
    FLOOR
  )
})

test.each(CASES)('$id: $description', async (testCase) => {
  jest.replaceProperty(environment, 'isMac', testCase.platform === 'darwin')
  writeOrCompareRefreshRootsGolden(
    testCase.id,
    await runRefreshRootsCase(testCase)
  )
})

test('the committed goldens are exactly the cases', () => {
  assertRefreshRootsManifest(
    CASES.map((c) => c.id),
    FLOOR
  )
})
