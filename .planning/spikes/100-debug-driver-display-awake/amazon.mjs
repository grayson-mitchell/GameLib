// LIVE-CHECKS I5 on Windows: play, uninstall and install an Amazon game, and read what GameLib shows and what nile logs.
// Usage: node amazon.mjs play | stop | uninstall | install <app id> <folder of the game>
// `uninstall` REALLY DELETES the game, `install` downloads it again into the folder that holds it.
import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { go, logFolder, page, running, sleep, until } from './drive.mjs'
import { check, finish, log, logLines, main, markLog, notices } from './games.mjs'

const [part, id, folder] = process.argv.slice(2)
if (!id || !folder) throw new Error('give the app id and the folder')
const LIST = join(process.env.APPDATA, 'gamelib', 'nile_config', 'nile', 'installed.json')
const nileLists = () => JSON.parse(readFileSync(LIST, 'utf8')).map((g) => g.id)
const nileLog = () => readFileSync(join(logFolder, 'runners', 'nile.log'), 'utf8')
const files = () => (existsSync(folder) ? readdirSync(folder, { recursive: true, withFileTypes: true }).filter((e) => e.isFile()).map((e) => join(e.parentPath, e.name)) : [])
const size = () => files().reduce((n, f) => n + statSync(f).size, 0)
const alive = () => running(folder.replaceAll('\\', '/') + '/')
/** What nile wrote since `from`: how its runs ended, and each line that tells of an error. */
const nileSaid = (from) => {
  const fresh = nileLog().slice(from).split(/\r?\n/)
  return {
    runs: fresh.filter((l) => /Command ended/.test(l)).map((l) => l.replace(/^.*Command ended with /, '').replace(/"[^"]*[\\/]([^"\\/]*\.exe)/, '"$1').slice(0, 140)),
    errors: fresh.filter((l) => /\bERROR\b|\bCRITICAL\b|Traceback|exit code [1-9]/i.test(l)).map((l) => l.slice(0, 220)),
  }
}
const openPage = async () => {
  await go(`#/gamepage/nile/${id}`)
  await until('the page', 20, async () => (await page((i) => location.hash.endsWith(i), id)) && (await main()))
  await sleep(1000)
}
const press = (selector, text) =>
  page((selector, text) => {
    const el = [...document.querySelectorAll(selector)].find((x) => x.offsetParent && !x.disabled && new RegExp(text, 'i').test(x.innerText.trim()))
    if (!el) throw `no "${text}"`
    el.click()
  }, selector, text)

const parts = {
  play: async () => {
    await openPage()
    const from = nileLog().length
    markLog()
    await press('button.mainBtn', '^play')
    const { ms } = await until('the game', 150, async () => alive().length && /stop|playing/i.test(await main()))
    await sleep(8000)
    check('I5 the game runs and GameLib shows it', alive().length && /stop|playing/i.test(await main()), { ms, button: await main(), programs: alive().map((l) => l.split('\t')[0].split('/').pop()), notices: await notices(), ...nileSaid(from) })
  },
  stop: async () => {
    const from = nileLog().length
    if (alive().length) await press('button.mainBtn', 'stop|playing')
    await until('the end', 60, async () => !alive().length && /^play/i.test(await main()))
    await sleep(2000)
    check('I5 ended, and Play is back', !alive().length, { button: await main(), notices: await notices(), ...nileSaid(from) })
  },
  uninstall: async () => {
    if (alive().length) throw new Error('the game runs')
    await openPage()
    log({ before: { files: files().length, bytes: size(), listed: nileLists().includes(id) } })
    const others = readdirSync(dirname(folder)).filter((n) => join(dirname(folder), n) !== folder).join('|')
    const from = nileLog().length
    await press('[role=tab]', '^install')
    await sleep(500)
    await press('.dangerButton', '^uninstall')
    const { got: box } = await until('the box', 10, () => page(() => {
      const d = [...document.querySelectorAll('[role=dialog], dialog')].find((x) => /uninstall/i.test(x.innerText))
      const yes = [...(d?.querySelectorAll('button') ?? [])].find((b) => /^(yes|uninstall)/i.test(b.innerText.trim()))
      return yes && !yes.disabled && d.innerText.replace(/\s*\n\s*/g, ' | ')
    }))
    await sleep(800)
    await press('[role=dialog] button, dialog button', '^(yes|uninstall)')
    const { ms } = await until('the uninstall', 120, async () => !files().length && !nileLists().includes(id) && /^install/i.test(await main()))
    await sleep(2000)
    check('I5 uninstalled', !files().length && !nileLists().includes(id), { ms, box, folderLeft: existsSync(folder), button: await main(), notices: await notices(), othersSame: readdirSync(dirname(folder)).filter((n) => join(dirname(folder), n) !== folder).join('|') === others, ...nileSaid(from) })
  },
  install: async () => {
    if (files().length) throw new Error('the folder is not empty')
    await openPage()
    const from = nileLog().length
    markLog()
    await press('button.mainBtn', '^install')
    const base = dirname(folder)
    const { got: dialog } = await until('the install dialog', 60, () => page((base) => {
      const d = [...document.querySelectorAll('[role=dialog], dialog')].find((e) => e.offsetParent || e.open)
      const b = [...(d?.querySelectorAll('button') ?? [])].find((b) => /^install$/i.test(b.innerText.trim()))
      return b && !b.disabled && /free of [\d.]+ [GT]iB/.test(d.innerText) && document.querySelector('#setinstallpath').value.replaceAll('/', '\\') === base ? (b.click(), d.innerText.replace(/\s*\n\s*/g, ' | ')) : null
    }, base))
    log({ dialog })
    await sleep(2000)
    await go('#/download-manager')
    const seen = []
    await until('the install', 3000, async () => {
      const row = await page(() => document.querySelector('.downloadHero, [class*=ownloadHero]')?.innerText.replace(/\s*\n\s*/g, ' | ') ?? '')
      const last = seen.at(-1)
      if (row && row !== last?.row && (!last || Date.now() - last.t > 15000)) {
        seen.push({ t: Date.now(), row })
        log({ row: row.slice(0, 260), onDisk: size() })
      }
      await sleep(1000)
      return nileLists().includes(id) && (await page((i) => window.api.getGameInfo(i, 'nile').then((g) => !!g?.is_installed), id))
    })
    await openPage()
    check('I5 installed', /^play/i.test(await main()), { files: files().length, bytes: size(), button: await main(), notices: await notices(), ...nileSaid(from) })
  },
}
try {
  await parts[part]()
} catch (e) {
  check('the run finished', false, { error: String(e), button: await main().catch(() => null), notices: await notices().catch(() => null), log: logLines(/nile|amazon|ERROR/i).slice(-8).map((l) => l.slice(0, 220)) })
}
finish()
