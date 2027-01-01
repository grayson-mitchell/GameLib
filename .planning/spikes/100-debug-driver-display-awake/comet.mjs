// LIVE-CHECKS G5 on Windows: a GOG game runs with Comet beside it, and no log holds the account that Comet is handed.
// It presses Play, waits, and presses Stop, so use a game that loses nothing in its main menu. It never prints a value it looks for.
// Usage: node comet.mjs <appId>    an installed GOG game, signed in to GOG
import { execFileSync } from 'node:child_process'
import { existsSync, readFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { go, logFolder, page, running, sleep, until } from './drive.mjs'
import { check, finish, logLines, main, markLog, notices, press } from './games.mjs'

const [id] = process.argv.slice(2)
const GALAXY = '46899977096215655'
const store = (name) => JSON.parse(readFileSync(join(process.env.APPDATA, 'gamelib', 'gog_store', name), 'utf8'))
const comets = () => [...execFileSync('tasklist', ['/FI', 'IMAGENAME eq comet.exe', '/NH', '/FO', 'CSV'], { encoding: 'utf8' }).matchAll(/"comet\.exe","(\d+)"/g)].length
const FLAGS = ['access-token', 'refresh-token', 'user-id', 'username']
try {
  const game = await page(async (id) => { const g = await window.api.getGameInfo(id, 'gog'); return { title: g?.title, folder: g?.install?.install_path } }, id)
  const processes = () => running(resolve(game.folder).replaceAll('\\', '/') + '/')
  if (processes().length || comets()) throw new Error('the game or a Comet runs already')
  await go(`#/gamepage/gog/${id}`)
  await until('the page', 20, async () => (await page((id) => location.hash.endsWith(id), id)) && /^play/i.test(await main()))
  await sleep(1500)
  markLog()
  await press('^play')
  const { ms } = await until('the game and Comet', 60, async () => processes().length && comets() && /stop|playing/i.test(await main()))
  await sleep(12000)
  const during = { ms, game: processes().length, comet: comets(), button: await main() }
  await press('stop|playing')
  await until('the end of both', 60, async () => !processes().length && !comets() && /^play/i.test(await main()))
  await sleep(2000)
  const told = logLines(/Comet/).map((l) => l.slice(0, 90))
  check('G5 Comet runs beside the game and ends with it', during.game && during.comet === 1 && told.some((l) => /Launching Comet/.test(l)) && told.some((l) => /Killing Comet/.test(l)), { title: game.title, during, told, notices: await notices() })

  const command = logLines(/--access-token/).at(-1) ?? ''
  const flags = Object.fromEntries(FLAGS.map((f) => [f, command.match(new RegExp(`--${f}[=\\s"',]+(<redacted>)?`))?.[1] ?? 'NOT REDACTED']))
  check('G5 <redacted> after the four flags of Comet', FLAGS.every((f) => flags[f] === '<redacted>'), flags)

  // The logs as they are now, each with how often it holds a real value.
  const auth = store('auth.json')[GALAXY]
  const user = store('config.json').userData
  const secret = { accessToken: auth.access_token, refreshToken: auth.refresh_token, userId: auth.user_id, accountId: user.userId, galaxyId: user.galaxyUserId, username: user.username }
  const files = ['gamelib.log', 'runners/comet.log', 'runners/gog.log', `games/${id}_gog/launch.log`].filter((f) => existsSync(join(logFolder, f)))
  const found = files.flatMap((f) => { const text = readFileSync(join(logFolder, f), 'utf8'); return Object.entries(secret).filter(([, v]) => v && text.includes(v)).map(([name, v]) => `${f}: ${name} x${text.split(v).length - 1}`) })
  const looked = Object.entries(secret).filter(([, v]) => v).map(([name, v]) => `${name} (${String(v).length} characters)`)
  check('G5 no log holds a token, an id or the name of the account', files.length === 4 && looked.length === 6 && !found.length, { files, looked, found })
} catch (e) {
  check('the run finished', false, { error: String(e.stack ?? e), button: await main().catch(() => null), notices: await notices().catch(() => null), comet: comets() })
}
finish()
