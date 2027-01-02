// LIVE-CHECKS I13 on Windows: a GOG game is uninstalled within moments of its page opening, while GameLib still reads its details.
// Usage: node uninstall-early.mjs install <appId> [runner]    installs it in the default folder; a person answers Windows' question
//        node uninstall-early.mjs forget <appId>     with GameLib CLOSED: takes the game's saved details out (GameLib reads them again)
//        node uninstall-early.mjs early <appId>      after a fresh start. REALLY DELETES the game; Windows may ask for permission
// For Amazon (I12) see amazon.mjs.
import { execFileSync } from 'node:child_process'
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { go, page, sleep, until } from './drive.mjs'
import { check, finish, log, logLines, main, markLog, notices } from './games.mjs'

const [part, id, runner = 'gog'] = process.argv.slice(2)
if (!/^\w+$/.test(id ?? '')) throw new Error('see the usage at the top')
const CACHE = join(process.env.APPDATA, 'gamelib', 'store_cache', 'gog_install_info.json')
const info = () => page(async (id, runner) => { const g = await window.api.getGameInfo(id, runner); return { title: g.title, installed: !!g.is_installed, folder: g.install?.install_path } }, id, runner)
const files = (dir) => (existsSync(dir) ? readdirSync(dir, { recursive: true, withFileTypes: true }).filter((e) => e.isFile()).length : 0)
const lines = () => logLines(new RegExp(`${id}|\\[Gog\\]|uninstall`, 'i')).filter((l) => !/Progress for|presence/.test(l)).map((l) => l.slice(0, 200))
const parts = {
  install: async () => {
    markLog()
    await go(`#/gamepage/${runner}/${id}`)
    await until('the page', 20, async () => (await page((i) => location.hash.endsWith(i), id)) && /^install/i.test(await main()))
    await sleep(1500)
    await page(() => document.querySelector('button.mainBtn').click())
    const { got } = await until('the install dialog', 60, () => page(() => {
      const d = [...document.querySelectorAll('[role=dialog], dialog')].find((e) => e.offsetParent || e.open)
      const b = [...(d?.querySelectorAll('button') ?? [])].find((b) => /^install$/i.test(b.innerText.trim()))
      return b && !b.disabled && /free of [\d.]+ [GT]iB/.test(d.innerText) ? (b.click(), d.innerText.replace(/\s*\n\s*/g, ' | ').slice(0, 300)) : null
    }))
    log({ dialog: got })
    const { ms } = await until('the install', 3600, async () => (await info()).installed && !(await page(async (id) => (await window.api.getDMQueueInformation()).elements.some((e) => e.params.appName === id), id)))
    const g = await info()
    check('installed', files(g.folder) > 0, { ms, ...g, files: files(g.folder), notices: await notices() })
  },
  forget: async () => {
    if (/gamelib-shell/i.test(execFileSync('tasklist', ['/FI', 'IMAGENAME eq gamelib-shell.exe'], { encoding: 'utf8' }))) throw new Error('GameLib is open')
    const all = JSON.parse(readFileSync(CACHE, 'utf8'))
    const gone = []
    for (const o of [all, all.__timestamp ?? {}]) for (const k of Object.keys(o)) if (k.startsWith(`${id}_`)) { delete o[k]; gone.push(k) }
    writeFileSync(CACHE, JSON.stringify(all, null, '\t'))
    log({ forgot: gone })
  },
  early: async () => {
    const g = await info()
    if (!g.installed) throw new Error('not installed')
    log({ before: { ...g, files: files(g.folder) } })
    markLog()
    // All in the page, so that no time goes by between the steps.
    const steps = await page(async (i) => {
      const t0 = performance.now()
      const at = {}
      const click = async (name, find) => {
        for (;;) {
          const el = find()
          if (el && !el.disabled) return (at[name] = Math.round(performance.now() - t0)), el.click()
          if (performance.now() - t0 > 9000) throw `no ${name}; done: ${JSON.stringify(at)}`
          await new Promise((r) => setTimeout(r, 20))
        }
      }
      const seen = (selector, text) => [...document.querySelectorAll(selector)].find((x) => x.offsetParent && text.test(x.innerText.trim()))
      location.hash = `#/gamepage/gog/${i}`
      await click('tab', () => location.hash.endsWith(i) && seen('[role=tab]', /^install/i))
      await click('uninstall', () => seen('.dangerButton', /^uninstall/i))
      await click('confirm', () => seen('[role=dialog] button, dialog button', /^(yes|uninstall)/i))
      return at
    }, id)
    log({ steps })
    const said = []
    const done = await until('the uninstall', 300, async () => {
      const n = await notices()
      if (n && n !== said.at(-1)) said.push(n)
      if (/uninstall failed/i.test(n)) throw new Error('Uninstall failed')
      return !(await info()).installed && /^install/i.test(await main())
    }).catch((e) => ({ error: String(e) }))
    await sleep(3000)
    const text = lines()
    const read = text.findIndex((l) => /gogdl\.exe.* info /.test(l)) // With saved details nothing is being read, and the run proves nothing.
    check('I13 uninstalled while the page loads', read >= 0 && !done.error && !files(g.folder), { ...done, read: read >= 0, notices: said, filesLeft: files(g.folder), folderLeft: existsSync(g.folder), button: await main(), log: text.slice(0, 16) })
  },
}
try {
  await parts[part]()
} catch (e) {
  check('the run finished', false, { error: String(e.stack ?? e), notices: await notices().catch(() => null), log: lines().slice(-8) })
}
if (part !== 'forget') finish()
