// LIVE-CHECKS F8 on Windows: start Steam games with "Launch without Steam" on, and write down what GameLib does when a game closes
// at once, or has Steam start it again. The setting is put back, and the games are asked to close.
// Usage: node needs-steam.mjs <appId> ...
import { execFileSync } from 'node:child_process'
import { page, running, sleep } from './drive.mjs'
import { check, finish, log, logLines, main, markLog, notices, open, press, set } from './games.mjs'

const steamRuns = () => execFileSync('tasklist', ['/FI', 'IMAGENAME eq steam.exe', '/NH'], { encoding: 'utf8' }).includes('steam.exe')
const setting = (id) => page(async (id) => (await window.api.requestGameSettings(id)).launchWithoutSteam ?? false, id)
for (const id of process.argv.slice(2)) {
  let folder
  const was = await setting(id)
  const alive = () => running(folder).map((l) => ({ pid: l.split(' ')[0], name: l.split('\t')[0].split('/').pop() }))
  try {
    folder = `${(await page((id) => window.api.getGameInfo(id, 'steam').then((g) => g.install.install_path), id)).replaceAll('\\', '/')}/`
    if (alive().length) throw new Error('the game runs already')
    await set(id, { launchWithoutSteam: true })
    await open(id)
    const steamBefore = steamRuns()
    markLog()
    await press('^play')
    const t0 = Date.now()
    const seen = []
    let last = ''
    while (Date.now() - t0 < 45000) {
      const now = { button: await main(), notices: (await notices()).replace(/\s*\n\s*/g, ' | '), game: alive().map((p) => `${p.pid} ${p.name}`), steam: steamRuns() }
      if (JSON.stringify(now) !== last) seen.push({ ms: Date.now() - t0, ...now })
      last = JSON.stringify(now)
      await sleep(300)
    }
    const after = await setting(id)
    const lines = logLines(new RegExp(`${id}|launch process|offer|without Steam`, 'i')).filter((l) => !/BLANKPROBE|Connectivity/.test(l)).map((l) => l.slice(30, 260))
    log({ id, steamBefore, settingAfter: after, seen, lines })
  } catch (e) {
    check(`the run of ${id} finished`, false, { error: String(e), button: await main().catch(() => null), notices: await notices().catch(() => null) })
  } finally {
    for (const p of folder ? alive() : []) try { execFileSync('taskkill', ['/PID', p.pid], { stdio: 'ignore' }) } catch {}
    await sleep(6000)
    const left = folder ? alive() : []
    if (left.length) log({ id, stillRunning: left })
    await set(id, { launchWithoutSteam: was })
  }
}
check('all runs are written down', true)
finish()
