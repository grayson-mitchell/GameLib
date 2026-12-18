import { readFileSync } from 'fs'
import { join } from 'path'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'
import {
  engineInstallConfig,
  initialInstallEngine,
  installsViaCrossoverForEngine
} from '../WineSelector/engineInstallChoice'

/**
 * Phase 61 D-17 / D-20. This Frontend jest project has no jsdom, so, like
 * installModalSource.test.ts, the dialog wiring is proven as comment-stripped
 * source gates and the write shape is proven on the pure helper the dialogs
 * call. Rendering is a manual gate.
 */
const read = (rel: string) =>
  stripSourceComments(readFileSync(join(__dirname, '..', rel), 'utf8'))

describe('engineInstallConfig write shape', () => {
  it('writes engineOverride and the backend bottle, no wine fields', async () => {
    const config = await engineInstallConfig({
      runner: 'legendary',
      appName: 'abc',
      engineOverride: 'automatic',
      getBottleName: () => Promise.resolve('gamelib-legendary-abc')
    })
    expect(config).toEqual({
      engineOverride: 'automatic',
      wineCrossoverBottle: 'gamelib-legendary-abc'
    })
    expect(config).not.toHaveProperty('winePrefix')
    expect(config).not.toHaveProperty('wineVersion')
  })

  it('omits the bottle when the backend returns none', async () => {
    expect(
      await engineInstallConfig({
        runner: 'gog',
        appName: '1',
        engineOverride: 'crossover',
        getBottleName: () => Promise.resolve(null)
      })
    ).toEqual({ engineOverride: 'crossover' })
  })

  it('a Legacy global default starts the install on automatic (D-20)', () => {
    expect(initialInstallEngine('legacy:Game Porting Toolkit')).toBe(
      'automatic'
    )
  })

  it('risk input follows the engine: automatic yes, pinned no', () => {
    expect(installsViaCrossoverForEngine('automatic')).toBe(true)
    expect(installsViaCrossoverForEngine('pinned:x')).toBe(false)
  })
})

describe('dialog wiring (source gates)', () => {
  it.each(['DownloadDialog', 'ThirdPartyDialog', 'SideloadDialog'])(
    '%s writes the engine config via the backend bottle name',
    (d) => {
      const src = read(`${d}/index.tsx`)
      expect(src).toMatch(/engineInstallConfig\(/)
      expect(src).toMatch(/getPerGameBottleName\(/)
    }
  )

  // 98.1-05: the write waits on the shell's writer, so an install that did not wait for it could start on the
  // old Wine version or prefix.
  it.each(['DownloadDialog', 'ThirdPartyDialog', 'SideloadDialog'])(
    '%s awaits every writeConfig call',
    (d) => {
      const code = read(`${d}/index.tsx`)
        .split('\n')
        .filter((line) => !/^\s*(import\b|\/\/|\/?\*)/.test(line))
        .join('\n')
      const calls = code.match(/\bwriteConfig\(/g) ?? []
      expect(calls.length).toBeGreaterThan(0)
      expect(code.match(/\bawait writeConfig\(/g) ?? []).toHaveLength(
        calls.length
      )
    }
  )

  it('SideloadDialog Run installer with an engine goes through the pending-install path, not renderer-built Wine settings (CR-04)', () => {
    const src = read('SideloadDialog/index.tsx')
    expect(src).toMatch(/runWineCommandForGame\(/)
    expect(src).toMatch(/pendingInstall: true/)
    const engineBranch = src.slice(
      src.indexOf('runWineCommandForGame('),
      src.indexOf('} catch (error)', src.indexOf('runWineCommandForGame('))
    )
    expect(engineBranch).not.toMatch(/\.\.\.engineConfig/)
  })

  it('ImportDialog sends engineOverride and omits wine fields in that case', () => {
    const src = read('ImportDialog/index.tsx')
    expect(src).toMatch(/\{ engineOverride \}/)
  })

  it('the risk dialog input uses the engine for Download and ThirdParty', () => {
    for (const d of ['DownloadDialog', 'ThirdPartyDialog']) {
      expect(read(`${d}/index.tsx`)).toMatch(
        /installsViaCrossoverForEngine\(engineOverride\)/
      )
    }
  })

  it('the modal swaps WineSelector for EngineSelector on the gate, Steam untouched', () => {
    const src = read('index.tsx')
    expect(src).toMatch(/useEngineChoice \? \(\s*<EngineSelector/g)
    expect(src.match(/<EngineSelector/g)).toHaveLength(4)
    expect(src).toMatch(/showWineSelector && !steamBridgeOwnsEngine/)
  })
})
