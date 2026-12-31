// Client of src-tauri/src/dev_drive.rs. `page(fn, ...args)` runs an async function in GameLib's page and returns its value.
import net from 'node:net'
import { execFileSync } from 'node:child_process'

const port = Number(process.env.GAMELIB_DRIVE_PORT)
const token = process.env.GAMELIB_DRIVE_TOKEN
export const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

export const raw = (script) =>
  new Promise((resolve, reject) => {
    const s = net.connect(port, '127.0.0.1')
    let out = ''
    s.setTimeout(15000, () => s.destroy(new Error('no answer')))
    s.on('data', (d) => (out += d)).on('error', reject).on('end', () => resolve(out))
    s.end(`${token}\n${script}`)
  })

let n = 0
export async function page(fn, ...args) {
  const key = `r${Date.now()}_${n++}`
  await raw(
    `(()=>{const d=(window.__drive??={});(async()=>(${fn})(...${JSON.stringify(args)}))().then(v=>d.${key}={v:v??null},e=>d.${key}={e:String(e)});return 1})()`
  )
  for (let i = 0; i < 100; i++) {
    const text = await raw(`JSON.stringify(window.__drive?.${key}??null)`)
    let got = text ? JSON.parse(text) : null
    if (typeof got === 'string') got = JSON.parse(got)
    if (got?.e) throw new Error(got.e)
    if (got) return got.v
    await sleep(100)
  }
  throw new Error('the page did not answer in 10 s')
}

export async function until(what, seconds, test) {
  const start = Date.now()
  for (;;) {
    const got = await test()
    if (got) return { got, ms: Date.now() - start }
    if (Date.now() - start > seconds * 1000) throw new Error(`timed out after ${seconds} s: ${what}`)
    await sleep(500)
  }
}

export const go = (hash) => page((h) => void (location.hash = h), hash)
export const buttons = () =>
  page(() => [...document.querySelectorAll('button')].filter((b) => b.offsetParent).map((b) => ({ text: b.innerText.trim(), label: b.ariaLabel, title: b.title, cls: b.className, off: b.disabled })))
/** GameLib's own display assertions, from macOS itself. */
export const displayBlocks = () =>
  execFileSync('pmset', ['-g', 'assertions'], { encoding: 'utf8' })
    .split('\n')
    .filter((l) => /gamelib/i.test(l) && l.includes('PreventUserIdleDisplaySleep'))
    .map((l) => l.trim())
