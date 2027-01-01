// Moves an installed game to another folder with GameLib's own Move, as its "Move…" does once a folder is picked. No setup runs.
// Usage: node move.mjs <runner> <appId> <new parent folder>
import { existsSync } from 'node:fs'
import { page, sleep, until } from './drive.mjs'
import { check, finish, logLines, markLog, notices } from './games.mjs'

const [runner, id, to] = process.argv.slice(2)
const folder = () => page(async (id, runner) => (await window.api.getGameInfo(id, runner)).install.install_path, id, runner)
markLog()
try {
  const from = await folder()
  if (!existsSync(from) || !existsSync(to) || from.toLowerCase().startsWith(to.toLowerCase())) throw new Error(`from ${from} to ${to}?`)
  const t = Date.now()
  await page((appName, runner, path) => { window.__move = null; window.api.moveInstall({ appName, path, runner }).then(() => (window.__move = 'done'), (e) => (window.__move = String(e))) }, id, runner, to)
  const { got } = await until('the move', 900, () => page(() => window.__move))
  await until('the new folder in the library', 20, async () => (await folder()) !== from).catch(() => {})
  await sleep(1500)
  const now = await folder()
  check('moved', got === 'done' && now.toLowerCase().startsWith(to.toLowerCase()) && existsSync(now) && !existsSync(from), { ms: Date.now() - t, got, from, now, oldLeft: existsSync(from), notices: await notices() })
} catch (e) {
  check('the run finished', false, { error: String(e.stack ?? e), notices: await notices().catch(() => null), log: logLines(/mov/i).slice(-5).map((l) => l.slice(0, 220)) })
}
finish()
