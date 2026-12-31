// Client of src-tauri/src/dev_drive.rs. `page(fn, ...args)` runs an async function in GameLib's page and returns its value.
import net from 'node:net'
import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { homedir } from 'node:os'

const port = Number(process.env.GAMELIB_DRIVE_PORT)
const token = process.env.GAMELIB_DRIVE_TOKEN
export const windows = process.platform === 'win32'
export const logFolder = windows ? `${process.env.LOCALAPPDATA}/GameLib/logs` : `${homedir()}/Library/Logs/GameLib`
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
/** The programs running from a game's folder, one line each, with their arguments. `folder` is a part of their path, with
 * forward slashes. On Windows only the path is searched, so a shell that names the folder does not count. */
export const running = (folder) => {
  const lines =
    windows
      ? execFileSync(
          'powershell.exe',
          ['-NoProfile', '-NonInteractive', '-Command', 'Get-CimInstance Win32_Process | Where-Object ExecutablePath | ForEach-Object { "$($_.ProcessId) $($_.ExecutablePath)`t$($_.CommandLine -replace "\\s+", " ")" }'],
          { encoding: 'utf8', windowsHide: true }
        ).replaceAll('\\', '/')
      : execFileSync('ps', ['-axo', 'pid=,command='], { encoding: 'utf8' })
  return lines.split(/\r?\n/).filter((l) => l.split('\t')[0].toLowerCase().includes(folder.toLowerCase()))
}

// `powercfg /requests` needs administrator rights, so on Windows powercfg.mjs reads it and this waits for a reading that
// began after the question.
const windowsDisplayBlocks = async () => {
  const asked = Date.now()
  const { got } = await until('a reading from powercfg.mjs', 15, () => {
    try {
      const reading = JSON.parse(readFileSync(process.env.GAMELIB_POWERCFG_FILE, 'utf8').replace(/^\uFEFF/, ''))
      return reading.began >= asked && reading
    } catch (e) {
      // Not written yet, or being replaced at this moment.
      if (['ENOENT', 'EBUSY', 'EPERM', 'EACCES'].includes(e.code) || e instanceof SyntaxError) return null
      throw e
    }
  })
  const lines = got.lines.map((l) => l.trim())
  const [from, to] = [lines.indexOf('DISPLAY:'), lines.indexOf('SYSTEM:')]
  if (from < 0 || to < from) throw new Error(`powercfg gave no list: ${lines.join(' ')}`)
  // Without the folders, which name the user.
  return lines.slice(from + 1, to).filter((l) => /^\[.*gamelib-shell\.exe/i.test(l)).map((l) => l.replace(/\\Device\\.*\\/, ''))
}

/** GameLib's own display assertions, from the system itself. */
export const displayBlocks = async () =>
  windows
    ? windowsDisplayBlocks()
    : execFileSync('pmset', ['-g', 'assertions'], { encoding: 'utf8' })
        .split('\n')
        .filter((l) => /gamelib/i.test(l) && l.includes('PreventUserIdleDisplaySleep'))
        .map((l) => l.trim())
