import { readFileSync } from 'fs'
import { join } from 'path'

const source = readFileSync(join(__dirname, '..', 'index.tsx'), 'utf8')
const tabsSource = readFileSync(join(__dirname, '..', 'tabs.ts'), 'utf8')
const locale = JSON.parse(
  readFileSync(
    join(
      __dirname,
      '..',
      '..',
      '..',
      '..',
      '..',
      '..',
      '..',
      'public/locales/en/gamelib.json'
    ),
    'utf8'
  )
)

function slice(startMarker: string): string {
  const start = source.indexOf(startMarker)
  expect(start).toBeGreaterThan(-1)
  const end = source.indexOf('</TabPanel>', start)
  expect(end).toBeGreaterThan(start)
  return source.slice(start, end)
}

function count(haystack: string, needle: string): number {
  return haystack.split(needle).length - 1
}

const runTags = [
  '<LaunchOptionSelector />',
  '<LauncherArgs />',
  '<PreferedLanguage />',
  '<OfflineMode />',
  '<ShowFPS />',
  '<Mangohud />',
  '<GameMode />',
  '<NvidiaPrime />',
  '<LaunchWithoutSteam />',
  '<SteamOverlayOverride />'
]

const advancedTags = [
  '<AlternativeExe />',
  '<ScriptsCard />',
  '<WrappersTable />',
  '<EnvVariablesTable />',
  '<VerboseLogs />',
  '<IgnoreGameUpdates />',
  '<PreferSystemLibs />',
  '<BattlEyeRuntime />',
  '<EacRuntime />'
]

describe('Run + Advanced settings tabs (quick 261104-unp)', () => {
  test('no Other tab remains', () => {
    for (const gone of [
      "index={'other'}",
      'value="other"',
      'settings.navbar.other',
      'showOtherTab',
      'isMacNativeStatsOverlayTitle'
    ]) {
      expect(source).not.toContain(gone)
    }
  })

  test('Run tab and panel are unconditional', () => {
    // 261121-dzl: tabs are mapped from settingsTabOrder, where run is always present.
    expect(source).toContain("t('gamelib:settings.navbar.run', 'Run')")
    expect(tabsSource).toMatch(/order\.push\('run'\)/)
    const runPushes = tabsSource.split("order.push('run')").length - 1
    expect(runPushes).toBe(2)
    expect(tabsSource).toContain("if (runFirst) order.push('run')")
    expect(tabsSource).toContain("if (!runFirst) order.push('run')")

    const panel = source.indexOf("<TabPanel value={value} index={'run'}>")
    expect(panel).toBeGreaterThan(-1)
    const beforePanel = source.slice(
      Math.max(
        source.lastIndexOf('/>', panel - 1),
        source.lastIndexOf('>', panel - 1)
      ) + 1,
      panel
    )
    expect(beforePanel).not.toContain('&&')
  })

  test('settingsTabOrder is called with runFirst: isMacEngineGame (261121-dzl)', () => {
    expect(source).toMatch(/settingsTabOrder\(\{\s*runFirst: isMacEngineGame/)
  })

  test('Run panel order is strict inside the Launch card', () => {
    const run = slice("index={'run'}>")
    expect(run).toContain("'gamelib:settings.cards.launch'")
    let last = -1
    for (const tag of runTags) {
      const at = run.indexOf(tag)
      expect(at).toBeGreaterThan(last)
      last = at
    }
  })

  test('the Steam card is gated by the store and holds both Steam controls', () => {
    const run = slice("index={'run'}>")
    const gate = run.indexOf('{isSteamTitle && (')
    expect(gate).toBeGreaterThan(-1)
    const steam = run.slice(gate)
    expect(steam).toContain("'gamelib:settings.cards.steam'")
    expect(steam.indexOf('<LaunchWithoutSteam />')).toBeGreaterThan(-1)
    expect(steam.indexOf('<SteamOverlayOverride />')).toBeGreaterThan(
      steam.indexOf('<LaunchWithoutSteam />')
    )
    // The inner components carry no gate of their own any more.
    expect(run).not.toContain('isMacSteamTitle && <')
    expect(run).not.toContain('isSteamTitle && <')
  })

  test('the Steam card shows on every system and never as an empty card', () => {
    expect(source).toContain(
      "const isSteamTitle = !isDefault && isStore(gameInfo?.runner, 'steam')"
    )
    const scss = readFileSync(join(__dirname, '..', 'index.scss'), 'utf8')
    expect(scss).toContain(
      '&:not(:has(> :not(.settingsCard__title))) {\n      display: none;'
    )
  })

  test('Run panel keeps its gates', () => {
    const run = slice("index={'run'}>")
    expect(run).toContain('showStatsOverlay && <ShowFPS />')
    for (const tag of ['<PreferedLanguage />', '<OfflineMode />']) {
      const guard = run.indexOf('!isSideloaded')
      expect(guard).toBeGreaterThan(-1)
      const before = run.slice(0, run.indexOf(tag))
      expect(before).toContain('!isSideloaded')
    }
  })

  test('Advanced panel holds the plumbing and none of the Run components', () => {
    const advanced = slice("index={'advanced'}>")
    for (const tag of advancedTags) {
      if (tag === '<PreferSystemLibs />') {
        expect(advanced).toContain('isLinux && <PreferSystemLibs />')
      } else {
        expect(advanced).toContain(tag)
      }
    }
    expect(
      advanced.slice(0, advanced.indexOf('<IgnoreGameUpdates />'))
    ).toContain('!isSideloaded')
    expect(advanced).toMatch(/\{!isNative &&\s*\(/)
    for (const tag of runTags) {
      expect(advanced).not.toContain(tag)
    }
  })

  test('the Launch target card renders only where the Alternative executable is offered (quick 261128-r52)', () => {
    const advanced = slice("index={'advanced'}>")
    const gate = advanced.indexOf('offersAlternativeExe(')
    expect(gate).toBeGreaterThan(-1)
    expect(gate).toBeLessThan(
      advanced.indexOf("'gamelib:settings.cards.launchTarget'")
    )
    expect(count(advanced, '<AlternativeExe />')).toBe(1)
  })

  test('each moved component tag appears exactly once', () => {
    for (const tag of [...runTags, ...advancedTags]) {
      expect(count(source, tag)).toBe(1)
    }
  })

  test('stats overlay gate keeps the 261104-uas allow-list and excludes steam', () => {
    const start = source.indexOf('const showStatsOverlay =')
    expect(start).toBeGreaterThan(-1)
    const expr = source.slice(start, source.indexOf('\n\n', start))
    for (const part of [
      '!isWin',
      '!isNative',
      'isMac',
      '!isBrowserGame',
      "'legendary'",
      "'gog'",
      "'nile'",
      "'sideload'"
    ]) {
      expect(expr).toContain(part)
    }
    expect(expr).not.toContain('steam')
  })

  test('starting tab is Wine or Run only', () => {
    const start = tabsSource.indexOf('export function getStartingTab')
    const end = tabsSource.indexOf('export function settingsTabOrder')
    expect(start).toBeGreaterThan(-1)
    expect(end).toBeGreaterThan(start)
    const fn = tabsSource.slice(start, end)
    expect(fn).toContain("'run'")
    expect(fn).toContain("'wine'")
    expect(fn).not.toContain("'advanced'")
    expect(fn).not.toContain("'other'")
  })

  test('a saved other tab falls back to run', () => {
    expect(tabsSource).toMatch(
      /export function initialSettingsTab[\s\S]*stored === 'other' \? 'run'/
    )
  })

  test('catalogue carries the Run label', () => {
    expect(locale.settings.navbar.run).toBe('Run')
  })
})
