// LIVE-CHECKS C9 on Windows: a person starts, pauses and resumes an update in Steam, quits Steam and starts it again. This writes down the
// row on GameLib's Downloads page next to Steam's own log and the manifest. It only reads, but opens that page first.
// Usage: node client-update.mjs <appId> <part of the game's name> <minutes>
import { existsSync, readFileSync, statSync } from 'node:fs'
import { go, page, sleep } from './drive.mjs'
import { log } from './games.mjs'

const [id, name, minutes] = process.argv.slice(2)
const steam = 'C:/Program Files (x86)/Steam'
const steamLog = `${steam}/logs/content_log.txt`
const manifest = [...readFileSync(`${steam}/steamapps/libraryfolders.vdf`, 'utf8').matchAll(/"path"\s+"([^"]+)"/g)]
  .map((m) => `${m[1].replaceAll('\\\\', '/')}/steamapps/appmanifest_${id}.acf`)
  .find((f) => existsSync(f))
const field = (k) => readFileSync(manifest, 'utf8').match(new RegExp(`"${k}"\\s+"(\\d+)"`))?.[1]
let size = statSync(steamLog).size
const steamSays = () => {
  const text = readFileSync(steamLog)
  const fresh = text.length < size ? text : text.subarray(size)
  size = text.length
  return fresh.toString('utf8').split(/\r?\n/).filter((l) => l.includes(`AppID ${id}`) || /Client version|shutdown/i.test(l)).map((l) => l.slice(0, 200))
}
await go('#/download-manager')
let last = {}
for (const end = Date.now() + Number(minutes ?? 10) * 60000; Date.now() < end; await sleep(400)) {
  const of = (k) => Number(field(k))
  const now = {
    manifest: { flags: of('StateFlags'), downloaded: of('BytesDownloaded'), toDownload: of('BytesToDownload'), staged: of('BytesStaged'), toStage: of('BytesToStage') },
    ...(await page((name) => {
      const text = (x) => x?.innerText.replace(/\s*\n\s*/g, ' | ').slice(0, 200) ?? null
      const has = (x) => x.innerText.includes(name)
      return {
        route: location.hash,
        row: text([...document.querySelectorAll('.steamManagedItem')].find(has)),
      }
    }, name).catch((e) => ({ error: String(e) }))),
  }
  const changed = Object.fromEntries(Object.entries(now).filter(([k, v]) => JSON.stringify(v) !== JSON.stringify(last[k])))
  const said = steamSays()
  if (Object.keys(changed).length || said.length) log({ at: new Date().toTimeString().slice(0, 8), ...changed, ...(said.length && { steam: said }) })
  last = now
}
