/**
 * Phase 61-15 (T-61-45), 87-52: source census of the settings reads on every store manager's launch and
 * stop paths. A read that skips the overlay would launch (or shut down) the wrong Wine, so this
 * fails the build instead.
 *
 * 87-56c: moved here unchanged in what it asserts from `src/backend/engine/__tests__` when that directory was
 * deleted; only the path root of `read` changed (it still reads the same files).
 */
import { readFileSync } from 'fs'
import { join } from 'path'

const read = (rel: string) =>
  readFileSync(join(__dirname, '..', 'storeManagers', rel), 'utf8')

/** Text of the first `{ ... }` after `marker`, by brace matching. */
function bodyOf(source: string, marker: string): string {
  const start = source.indexOf(marker)
  if (start < 0) throw new Error(`marker not found: ${marker}`)
  const open = source.indexOf('{', source.indexOf(')', start))
  let depth = 0
  for (let i = open; i < source.length; i++) {
    if (source[i] === '{') depth++
    else if (source[i] === '}' && --depth === 0) {
      return source.slice(open, i + 1)
    }
  }
  throw new Error(`unbalanced body for: ${marker}`)
}

const READ = /(?:this\.getSettings|getAppSettings)\(/g
// 87-52: the overlay is Rust's registry, read through the async shim `launchSettingsFor(deps, key, stored)`.
const WRAPPED =
  /launchSettingsFor\(\s*(?:this\.)?deps,\s*engineKeyFor\((?:[^()]|\(\))*\),\s*await (?:this\.getSettings|getAppSettings)\(/g

function expectAllWrapped(body: string): number {
  const reads = body.match(READ) ?? []
  const wrapped = body.match(WRAPPED) ?? []
  expect(wrapped).toHaveLength(reads.length)
  return reads.length
}

describe('store manager launch-path overlay census', () => {
  const managers: Array<[string, string[]]> = [
    // Epic's launch is Rust's funnel (91.1); the router's `stop` is the one TypeScript launch-path body left (91.2-14).
    ['legendary/router/legendaryRouterGame.ts', ['async stop(']],
    ['gog/games.ts', ['async launch(', 'async stop(']],
    ['nile/games.ts', ['async launch(', 'async stop(']],
    ['sideload/games.ts', ['async stop(']],
    ['storeManagerCommon/games.ts', ['export async function launchGame(']]
  ]

  it.each(managers)(
    '%s reads settings through launchSettingsFor( in each launch-path body',
    (file, markers) => {
      const source = read(file)
      for (const marker of markers) {
        const reads = expectAllWrapped(bodyOf(source, marker))
        expect(reads).toBeGreaterThanOrEqual(1)
      }
    }
  )

  it('sideload launch delegates to launchGame, which is wrapped', () => {
    expect(bodyOf(read('sideload/games.ts'), 'async launch(')).toContain(
      'launchGame('
    )
  })

  it('storeManagerCommon keeps the browser targetExe read on stored settings', () => {
    const body = bodyOf(
      read('storeManagerCommon/games.ts'),
      'export async function launchGame('
    )
    expect(body).toMatch(/gameConfigs\s*\.get\(appName\)\s*\.getSettings\(\)/)
  })

  it.each([
    ['legendary', 'legendary/router/legendaryRouterGame.ts'],
    ['gog', 'gog/games.ts'],
    ['nile', 'nile/games.ts'],
    ['sideload', 'sideload/games.ts']
  ])(
    '%s getSettings() itself stays on stored values (Settings screen, Pitfall 4)',
    (_name, file) => {
      const body = bodyOf(read(file), 'async getSettings(')
      expect(body).not.toContain('getLaunchSettings')
    }
  )

  it('every remaining gog read outside launch/stop is annotated as install/metadata', () => {
    const source = read('gog/games.ts')
    const lines = source.split('\n')
    lines.forEach((line, i) => {
      if (!/await this\.getSettings\(\)/.test(line)) return
      const prev = lines[i - 1] ?? ''
      const inWrapper = prev.includes('engineKeyFor(')
      const inGetSettings = /^\s*\(await GameConfig/.test(line)
      const annotated = prev.includes('overlay census:')
      // launch/stop reads are wrapped (engineKeyFor on the previous line); getSettings() itself is excluded
      expect(inWrapper || annotated || inGetSettings).toBe(true)
    })
  })
})
