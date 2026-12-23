/**
 * Data gates over the bundled `bridge-allowlist.json` and the known-fix files that go with it. Rust reads both
 * (`gamelib-steamlaunch` routing, `gamelib-steamsvc` refresh inputs); these pin the curation rules Rust does not
 * check. The TS reader (`allowlist.ts`) was deleted in 98.5-09 and its schema tests went with it.
 */
import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

// Real AppIDs (confirmed against the Steam store API, cross-referenced
// against the spike READMEs' developer names -- Spiderweb Software /
// Avernum 6, Big Sandwich Games / HOARD). Avernum 6 (206060) replaced
// Avernum 4 (206020) in the acceptance set: Avernum 4 does not run under
// CrossOver, so it can never pass the bridge on macOS (24-10 Gate 3).
const AVERNUM_6_APP_ID = '206060'
const HOARD_APP_ID = '63000'
const repoRoot = join(__dirname, '..', '..')
const fixesDir = join(repoRoot, 'public', 'fixes')
const allowlistPath = join(
  repoRoot,
  'src-tauri/crates/gamelib-steamlaunch/data/bridge-allowlist.json'
)

interface SeedEntry {
  appId: string
  title: string
  note?: string
  playVerified?: { evidence: string; date: string }
}

const readAllowlist = (): { version: number; seed: SeedEntry[] } =>
  JSON.parse(readFileSync(allowlistPath, 'utf-8'))

/** Seed membership, the one lookup the shipped routing does on this file. */
const isSeeded = (appId: string): boolean =>
  readAllowlist().seed.some((entry) => entry.appId === appId)

describe('bridgeAllowlist (loaded from the bundled bridge-allowlist.json)', () => {
  test('every seed entry has a numeric appId and a title, and playVerified carries evidence and an ISO date', () => {
    const { seed } = readAllowlist()

    expect(seed.length).toBeGreaterThan(0)
    for (const entry of seed) {
      expect(entry.appId).toMatch(/^\d+$/)
      expect(entry.title).toBeTruthy()
      if (entry.playVerified) {
        expect(entry.playVerified.evidence).toBeTruthy()
        expect(entry.playVerified.date).toMatch(/^\d{4}-\d{2}-\d{2}$/)
      }
    }
  })

  test('the bundled bridge-allowlist.json is version 2 with no knownBad key (list retired, quick 261205-ugd)', () => {
    const raw = readFileSync(allowlistPath, 'utf-8')
    const parsed = JSON.parse(raw)

    expect(parsed.version).toBe(2)
    expect('knownBad' in parsed).toBe(false)
  })

  // Evidence: quick 261027-n77 live gate (2026-10-27): the shipped gst-libav
  // overlay downloaded, GST_PLUGIN_PATH applied, main menu reached.
  test('Unclaimed World (284100) ships its gst-libav overlay profile, which makes it run (quick 261027-n77 live gate)', () => {
    const profile = readFileSync(
      join(fixesDir, '284100-steam.profile.json'),
      'utf-8'
    )
    expect(profile).toMatch(/gst-libav/)
  })

  // Evidence: 261026-ng9 SUMMARY "Live retest: packaged debug build" (2026-10-26):
  // reached the menu, ran 97 s, `GINIT ... ok=1`.
  test('HOARD (63000) ships its bundled known-fix profile, which makes it run (quick 261026-ng9 packaged retest)', () => {
    const profile = JSON.parse(
      readFileSync(
        join(fixesDir, `${HOARD_APP_ID}-steam.profile.json`),
        'utf-8'
      )
    )
    expect(profile.title).toBe('HOARD')
  })

  test('ELEX (411300) is seeded, its note citing the UserStatsReceived_t fix (quick 261027-k51)', () => {
    const parsed = JSON.parse(readFileSync(allowlistPath, 'utf-8'))
    expect(isSeeded('411300')).toBe(true)
    const elex = parsed.seed.find(
      (e: { appId: string }) => e.appId === '411300'
    )
    expect(elex.note).toMatch(/261027-k51/)
  })

  test('The Age of Decadence (230070) is seeded and play-verified, citing 51-UAT item 18 (D-51-14 anchor)', () => {
    const parsed = JSON.parse(readFileSync(allowlistPath, 'utf-8'))
    const aod = parsed.seed.find((e: { appId: string }) => e.appId === '230070')
    expect(aod.playVerified.evidence).toMatch(/51-UAT item 18/)
    expect(aod.playVerified.date).toBe('2026-10-23')
    expect(isSeeded('230070')).toBe(true)
  })

  // XCOM's CEG routing now lives in its known-fix file (drm "ceg", quick
  // 261027-gtd), so the allowlist no longer carries it and the evidence moved there.
  test('XCOM (200510) is not seeded; its known-fix drm "ceg" carries the 51-UAT item 17 evidence', () => {
    expect(isSeeded('200510')).toBe(false)
    const fix = JSON.parse(
      readFileSync(join(fixesDir, '200510-steam.json'), 'utf-8')
    )
    expect(fix.drm).toBe('ceg')
    expect(fix.notes.drm).toMatch(/51-UAT item 17/)
  })

  test('every seed playVerified record cites a UAT item; Avernum 6 has one, Avernum 5 does not', () => {
    const parsed = JSON.parse(readFileSync(allowlistPath, 'utf-8'))
    for (const e of parsed.seed as {
      playVerified?: { evidence: string }
    }[]) {
      if (e.playVerified) {
        expect(e.playVerified.evidence).toContain('UAT')
      }
    }
    const byId = (id: string) =>
      parsed.seed.find((e: { appId: string }) => e.appId === id)
    expect(byId('206060').playVerified.date).toBe('2026-10-22')
    expect(byId('206040').playVerified).toBeUndefined()
  })

  test('every seed entry carries a real evidence note (51-19)', () => {
    // A note is the only record of WHY a title is on the list. 653d9685b
    // shipped both seed notes as `<<ccr:…>>` placeholders unnoticed, so a
    // placeholder is rejected too, not just an empty string.
    const raw = readFileSync(allowlistPath, 'utf-8')
    const parsed = JSON.parse(raw)
    const entries: { appId: string; note?: string }[] = parsed.seed

    for (const entry of entries) {
      expect(entry.note?.trim()).toBeTruthy()
      expect(entry.note).not.toMatch(/<<ccr:/)
    }
  })

  // `loadPlayVerified` answers an empty set for a missing file without an error, so a wrong path there
  // would pass the census silently. Read the path out of its source and require it to hold records.
  test('the allowlist path inside meta/bridgeCensus.ts exists and yields a non-empty play-verified set', () => {
    const source = readFileSync(join(repoRoot, 'meta/bridgeCensus.ts'), 'utf-8')
    const censusPath =
      /function loadPlayVerified\b[^]*?process\.cwd\(\),\s*'([^']+)'/.exec(
        source
      )?.[1]
    expect(censusPath).toBeDefined()

    const absolute = join(repoRoot, censusPath as string)
    expect(existsSync(absolute)).toBe(true)
    const parsed: { seed: SeedEntry[] } = JSON.parse(
      readFileSync(absolute, 'utf-8')
    )
    expect(parsed.seed.filter((e) => e.playVerified).length).toBeGreaterThan(0)
  })

  test('Avernum 6 is seeded (acceptance-set title)', () => {
    expect(isSeeded(AVERNUM_6_APP_ID)).toBe(true)
  })

  // HOARD (63000) was removed from the allowlist 2026-07-21: it imports 8 bare
  // interface accessors (SteamUser/Utils/Friends/Apps/Matchmaking/Networking/
  // RemoteStorage/UserStats) but the shim+helper cover only ISteamUser+ISteamFriends,
  // so it crashes on the first unimplemented accessor (SteamUtils). Deferred pending
  // multi-interface bridge coverage (24-UAT D-UAT-24-09). Not offered as a bridge title.
  test('HOARD is not seeded (deferred — bridge lacks its interfaces, D-UAT-24-09)', () => {
    expect(isSeeded(HOARD_APP_ID)).toBe(false)
  })
})
