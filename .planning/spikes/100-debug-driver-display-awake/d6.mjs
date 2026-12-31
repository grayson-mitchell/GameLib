// LIVE-CHECKS D6: one display block with two games running, still one after the first ends, none after the second.
// Every block count comes from `pmset`, not from GameLib. Usage: node d6.mjs <appId> <appId>
import { execFileSync } from 'node:child_process'
import { go, page, sleep, until, displayBlocks } from './drive.mjs'

const [a, b] = process.argv.slice(2)
const t0 = Date.now()
const results = []
const log = (o) => console.log(JSON.stringify({ s: ((Date.now() - t0) / 1000).toFixed(1), ...o }))
const main = () => page(() => document.querySelector('button.mainBtn')?.innerText.trim() ?? '')
const open = async (id) => {
  await go(`#/gamepage/steam/${id}`)
  await until(`page of ${id}`, 15, async () => (await page((i) => location.hash.endsWith(i), id)) && (await main()))
  await sleep(1000)
}
const press = (want) =>
  page((want) => {
    const el = document.querySelector('button.mainBtn')
    if (!el || el.disabled || !new RegExp(want, 'i').test(el.innerText)) throw `main button is "${el?.innerText}"`
    el.click()
  }, want)
const processes = (id) => {
  const dir = { 48000: 'common/Limbo/', 40700: 'common/Machinarium/' }[id]
  return execFileSync('ps', ['-axo', 'pid=,command='], { encoding: 'utf8' }).split('\n').filter((l) => l.includes(dir)).length
}
const expectBlocks = async (when, want, running) => {
  await sleep(3000)
  const got = displayBlocks()
  // The count means nothing unless exactly these games are alive.
  const alive = [a, b].filter((id) => processes(id) > 0)
  const pass = got.length === want && String(alive) === String(running)
  results.push(pass)
  log({ check: when, want, got: got.length, alive, pass, lines: got })
}
const notices = () => page(() => [...document.querySelectorAll('.noticeStack, [role=dialog]')].map((x) => x.innerText).join('\n'))
const start = async (id) => {
  await open(id)
  const before = await notices()
  await press('^play')
  const { ms } = await until(`${id} running`, 90, async () => {
    const [button, now] = [await main(), await notices()]
    if (processes(id) > 0 && /stop|playing/i.test(button)) return true
    // GameLib refused, so waiting longer is pointless.
    if (/^play now/i.test(button) && now !== before) throw new Error(`refused: ${now}`)
  })
  log({ started: id, ms, button: await main() })
}
const stop = async (id) => {
  await open(id)
  await press('stop|playing')
  const { ms } = await until(`${id} ended`, 45, async () => processes(id) === 0 && /^play/i.test(await main()))
  log({ stopped: id, ms })
}

try {
  if (processes(a) || processes(b)) throw new Error('a game is already running')
  await expectBlocks('before', 0, [])
  await start(a)
  await expectBlocks('first game', 1, [a])
  await start(b)
  await expectBlocks('both games', 1, [a, b])
  await stop(a)
  await expectBlocks('second game only', 1, [b])
  await stop(b)
  await expectBlocks('after', 0, [])
} catch (e) {
  results.push(false)
  log({ error: String(e), button: await main().catch(() => null), blocks: displayBlocks() })
  for (const id of [a, b]) if (processes(id)) await stop(id).catch(() => log({ stillRunning: id }))
}
const pass = results.length === 5 && results.every(Boolean)
log({ verdict: pass ? 'pass' : 'fail' })
process.exit(pass ? 0 : 1)
