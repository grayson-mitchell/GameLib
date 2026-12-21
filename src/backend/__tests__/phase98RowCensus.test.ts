/**
 * 98-13 (SC3, T-98-39): the Phase 98 row census, the 96.4 and 97 shape. Phase 98 ported the settings, store, game and app
 * channels to Rust and deleted the sidecar TypeScript each one orphaned, and re-dated every surviving schedule row by its last
 * caller (98.1 to 98.5, or later), so no row of any schedule is still dated `98`. A row is counted as the 96.4 census counts
 * one: any property whose value is exactly 98, directly or as a `??` default, own-line or inline. `98.1` to `98.5`, `980` and
 * `99` are not. Comment lines are skipped.
 *
 * Every `*ShimSchedule.test.ts`, `*PortComplete.test.ts` and `storeMirrorSchedule.test.ts` under `src/backend/__tests__` is
 * read (discovered, not listed, so a new schedule is held to it too). What stays is a file's planted detector fixture;
 * `PHASE_98_FIXTURES` is that allowance, and a file not named allows none.
 */
import { readdirSync, readFileSync } from 'fs'
import { join } from 'path'

const DIR = __dirname
const REL_DIR = 'src/backend/__tests__'

const PHASE_98_ROW = /(?:^|[\s{(,])[\w$]+['"]?: (?:[^\n]*?\?\? )?98(?![\d.])/

/** The schedule and port-complete files: the same set whose rows the 96.4 and 97 censuses read, plus any a later plan adds. */
const CENSUS_FILE =
  /(?:ShimSchedule\.test\.ts|PortComplete\.test\.ts)$|^storeMirrorSchedule\.test\.ts$/

/** The 98 rows in a schedule's text, own-line or inline, comment lines excluded. */
function phase98Rows(text: string): number {
  return text.split('\n').filter((line) => {
    const t = line.trimStart()
    if (t.startsWith('//') || t.startsWith('*') || t.startsWith('/*')) {
      return false
    }
    return PHASE_98_ROW.test(line)
  }).length
}

/**
 * Each census file's planted `98` literals; a file not named here allows none.
 */
const PHASE_98_FIXTURES: Readonly<Record<string, number>> = {
  // The 97 census's negative fixture (97.3-18): `'    deletedBy: 97.1,\n    deletedBy: 97.2\n    deletedBy: 98\n'` must read 0 under
  // the 97 regex, so the literal must stay 98 to prove that regex rejects it. Every other 98 self-test fixture 98-02 and 98-03
  // had was re-dated to a legal sub-phase (their SUMMARYs), so none other is allowed.
  'src/backend/__tests__/steamLaunchPortComplete.test.ts': 1
}

describe('phase 98 row census (98-13, SC3)', () => {
  const files = readdirSync(DIR)
    .filter((f) => CENSUS_FILE.test(f))
    .sort()
  const texts = files.map((f) => ({
    f,
    text: readFileSync(join(DIR, f), 'utf8')
  }))
  const ownLineRows = (text: string): number =>
    (text.match(/^\s+deletedBy: \d/gm) ?? []).length

  it('anti-vacuity: the census reads the schedule files, they hold rows, and every allowance names a census file', () => {
    // 98.4-08 (2026-12-21): 35 -> 33, `sideloadShimSchedule.test.ts` and `steamLaunchShimSchedule.test.ts` are deleted (their schedules held no row once
    // the router pair, the Steam router and the launch shims went).
    // 35 files at 98-13, 12 of them holding own-line `deletedBy` rows (276 in all); a moved or emptied schedule reads fewer.
    expect(files.length).toBeGreaterThanOrEqual(33)
    const withRows = texts.filter(({ text }) => ownLineRows(text) > 0).length
    // 12 -> 10 (98.4-08, 2026-12-21): the deleted sideload and steam launch schedules held own-line `deletedBy` rows.
    expect(withRows).toBeGreaterThanOrEqual(10)
    const total = texts.reduce((n, { text }) => n + ownLineRows(text), 0)
    // 200 -> 198 at 98.3-07 (2026-12-21): the hand-off, router update and update driver rows left the two Steam
    // schedules with their code; measured 198.
    // 198 -> 192 at 98.3-08 (2026-12-21): the TS verify's six rows left the two Steam schedules with their code (the Heroic
    // repair shim rows are not in this census's count); measured 192.
    // 192 -> 179 at 98.3-10 (2026-12-21): the TS Stop's rows left the schedules with their code; measured 179.
    // 98.3-12 (2026-12-21): 179 -> 176, the TS 32-bit recovery is deleted with its tests; measured 176.
    // 98.3-13 (2026-12-21): 176 -> 136, the TS bridge install route's rows left the four schedules with their code; measured 136.
    // 98.3-14 (2026-12-21): 136 -> 124, the lease half of the session shim and the two Steam sign-in listeners left the services schedule with their code; measured 124.
    // 98.3-16 (2026-12-21): 124 -> 123, the `removeBridgeBottle` row left the engine schedule with `enginewine/bottles.ts`; measured 123.
    // 98.4-06 (2026-12-21): 123 -> 116, seven rows left the schedules with their code (`trackedKillAll`, `gamesRunning`, `gamesList`,
    // `steambridgeHelperHosting`, `parseHelperHostingReply`, `releaseForShutdown`, `registerProcessShortcut`); measured 116.
    // 98.4-08 (2026-12-21): 116 -> 93, the store routers' rows, the router and member-read rows, the steamlaunch shim and parser rows and
    // the three router-called library shims left the schedules with their code, and two whole schedules (sideload, steam launch) are deleted;
    // measured 93.
    // 98.4-09 (2026-12-21): 93 -> 92, the `announceReadoptedGames` row left the launch schedule with `launchrust/funnel.ts`; measured 92.
    // 98.4-10 (2026-12-21): 92 -> 87, the five login-window seam rows left the humble-shortcuts schedule; measured 87.
    // 98.4-11 (2026-12-21): 87 -> 83, the `anticheatStatus`, `anticheatDownload`, `wineReleasesInfoReady` and `legendaryIsLoggedIn` rows left their schedules; measured 83.
    expect(total).toBeGreaterThanOrEqual(83)
    for (const f of Object.keys(PHASE_98_FIXTURES)) {
      expect({
        f,
        listed: files.map((x) => `${REL_DIR}/${x}`).includes(f)
      }).toEqual({
        f,
        listed: true
      })
    }
  })

  it('no schedule row is dated 98 in any form: each file holds its planted fixtures and nothing more', () => {
    expect(
      texts.map(({ f, text }) => ({ f, rows: phase98Rows(text) }))
    ).toEqual(
      texts.map(({ f }) => ({
        f,
        rows: PHASE_98_FIXTURES[`${REL_DIR}/${f}`] ?? 0
      }))
    )
  })

  it('self-test: every row form of 98 is counted', () => {
    expect(phase98Rows('    deletedBy: 98,\n')).toBe(1)
    expect(phase98Rows('    deletedBy: 98\n')).toBe(1)
    expect(phase98Rows("  { name: 'x', usedBy: 98 },\n")).toBe(1)
    expect(phase98Rows('    name: 98,\n')).toBe(1)
    expect(
      phase98Rows('      deletedBy: NOTICE_DELETED_BY[name] ?? 98\n')
    ).toBe(1)
    expect(phase98Rows('[row({ deletedBy: 98 })]')).toBe(1)
    expect(phase98Rows('    deletedBy: 98,\n    name: 98,\n')).toBe(2)
  })

  it('self-test: 98.1 to 98.5, 980, 99, comments and why-strings are not counted', () => {
    expect(
      phase98Rows(
        '    deletedBy: 98.1,\n    deletedBy: 98.2\n    deletedBy: 98.5\n'
      )
    ).toBe(0)
    expect(phase98Rows('    deletedBy: 980,\n    deletedBy: 99\n')).toBe(0)
    expect(phase98Rows('    // re-dated 97 -> 98\n')).toBe(0)
    expect(phase98Rows(' * moved to 98\n')).toBe(0)
    expect(phase98Rows("    why: 'reads it until 98',\n")).toBe(0)
  })

  it('self-test: a planted 98 row in a real schedule is caught, in both forms', () => {
    const real = texts.find((t) => t.f === 'steamServicesShimSchedule.test.ts')
    expect(real).toBeDefined()
    const text = real?.text ?? ''
    const ownLine = `${text}\n  {\n    name: 'late',\n    deletedBy: 98\n  },\n`
    const inline = `${text}\nconst late = [row({ deletedBy: 98 })]\n`
    expect(phase98Rows(ownLine)).toBe(phase98Rows(text) + 1)
    expect(phase98Rows(inline)).toBe(phase98Rows(text) + 1)
  })
})
