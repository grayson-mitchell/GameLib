// LIVE-CHECKS A9: no store log holds the name or id of the Amazon or Epic account, a token, or (Epic's) the Windows user name.
// Run it after signing out of Amazon and in again. It never prints a value it looks for.
// Usage: node names.mjs
import { existsSync, readFileSync, statSync } from 'node:fs'
import { userInfo } from 'node:os'
import { join } from 'node:path'
import { logFolder } from './drive.mjs'
import { check, finish } from './games.mjs'

const json = (...p) => JSON.parse(readFileSync(join(process.env.APPDATA, 'gamelib', ...p), 'utf8'))
const amazon = json('nile_store', 'config.json').userData
const epic = json('legendaryConfig', 'legendary', 'user.json')
const secret = { amazonName: amazon.name, amazonFirstName: amazon.name?.split(/\s+/)[0], amazonId: amazon.user_id, amazonToken: 'Atna|', amazonRefreshToken: 'Atnr|', epicName: epic.displayName, epicId: epic.account_id, epicToken: epic.access_token, epicRefreshToken: epic.refresh_token }
const logs = { 'runners/nile.log': secret, 'runners/legendary.log': { ...secret, windowsName: userInfo().username }, 'gamelib.log': secret }
const lines = (f) => readFileSync(join(logFolder, f), 'utf8').split(/\r?\n/)
for (const [file, wanted] of Object.entries(logs)) {
  const all = existsSync(join(logFolder, file)) ? lines(file) : []
  const found = Object.fromEntries(Object.entries(wanted).filter(([, v]) => v).map(([k, v]) => [k, all.filter((l) => l.toLowerCase().includes(v.toLowerCase())).length]).filter(([, n]) => n))
  const missing = Object.entries(wanted).filter(([, v]) => !v).map(([k]) => k)
  check(`A9 ${file} names no account`, all.length > 1 && !Object.keys(found).length && !missing.length, { lines: all.length, written: all.length && statSync(join(logFolder, file)).mtime.toTimeString().slice(0, 8), found, missing })
}
finish()
