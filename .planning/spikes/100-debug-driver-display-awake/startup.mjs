// LIVE-CHECKS A1 and A2 on Windows and macOS, read from the logs of the start that is running now.
// A1 needs a start with the Steam app closed: while it runs, GameLib asks Steam about no registered game, and then
// `pics=ok` only says that nothing was read. Usage: node startup.mjs [A1|A2 ...], within some minutes of the start
import { existsSync, readFileSync, statSync } from 'node:fs'
import { homedir, userInfo } from 'node:os'
import { sleep } from './drive.mjs'

const win = process.platform === 'win32'
const logs = win ? `${process.env.LOCALAPPDATA}/GameLib/logs` : `${homedir()}/Library/Logs/GameLib`
const data = win ? `${process.env.APPDATA}/gamelib` : `${homedir()}/Library/Application Support/gamelib`
const wanted = (row) => process.argv.length < 3 || process.argv.includes(row)
const results = []
const check = (name, pass, seen) => (results.push(!!pass), console.log(JSON.stringify({ check: name, pass: !!pass, seen })))
const lines = (file) => readFileSync(file, 'utf8').split(/\r?\n/).filter(Boolean)
const json = (file) => (existsSync(file) ? JSON.parse(readFileSync(file, 'utf8')) : {})
const wait = async (seconds, test) => {
  for (const end = Date.now() + seconds * 1000; Date.now() < end; await sleep(1000)) if (test()) return
}

if (wanted('A1')) {
  const log = `${logs}/gamelib.log`
  const found = () => lines(log).filter((l) => l.includes('Steam: update check'))
  await wait(50, () => found().length)
  const [first] = found()
  const before = first ? lines(log).slice(0, lines(log).indexOf(first)) : []
  const read = before.some((l) => l.includes('CM logon mode=anonymous reason=product-info'))
  const failed = lines(log).filter((l) => /CM connect step=.*failed/.test(l))
  check('A1: Steam was asked and answered', first?.endsWith('pics=ok') && read, { line: first, read, failed })
}

if (wanted('A2')) {
  const epic = json(`${data}/legendaryConfig/legendary/user.json`)
  const amazon = json(`${data}/nile_config/nile/current_user.json`)
  check('A2: signed in to Epic and Amazon', epic.account_id && amazon.user_id)
  // The values themselves are never printed.
  const secrets = { epicName: epic.displayName, epicId: epic.account_id, amazonName: amazon.name, amazonId: amazon.user_id, user: userInfo().username }
  const today = new Date().toDateString()
  for (const name of ['legendary.log', 'nile.log']) {
    const file = `${logs}/runners/${name}`
    const count = (re) => lines(file).filter((l) => re.test(l)).length
    // "Running command: ...", "Sign-in probe: ...", "Checking for game updates: ..."
    const started = new RegExp(`^\\([\\d:]+\\) \\[\\w+\\]:\\s+[A-Z][\\w -]+: .*${name.replace('.log', '')}`)
    const ended = /^\([\d:]+\) \[\w+\]:\s+Command ended with exit code \d+ /
    await wait(20, () => existsSync(file) && count(started) && count(started) === count(ended))
    const text = readFileSync(file, 'utf8').toLowerCase()
    // The time of the first line, because Windows gives a new file the creation time of the one it replaces.
    const began = new Date(`${today} ${lines(file)[0].slice(1, 9)}`).getTime()
    const seen = {
      commands: count(started),
      ended: count(ended),
      otherLines: lines(file).filter((l) => !started.test(l) && !ended.test(l)).length,
      leaks: Object.keys(secrets).filter((k) => secrets[k] && text.includes(String(secrets[k]).toLowerCase())),
      today: statSync(file).mtime.toDateString() === today,
      old: existsSync(`${file}.old`) && statSync(`${file}.old`).mtimeMs < began
    }
    check(`A2: ${name}`, seen.commands && seen.commands === seen.ended && !seen.otherLines && !seen.leaks.length && seen.today && seen.old, seen)
  }
}
const pass = results.length > 0 && results.every(Boolean)
console.log(JSON.stringify({ verdict: pass ? 'pass' : 'fail' }))
process.exit(pass ? 0 : 1)
