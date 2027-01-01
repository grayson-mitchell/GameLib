// Windows' own list of notifications, for quit-move.mjs and verify.mjs.
import { copyFileSync, mkdtempSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'

/** The texts of the notifications that Windows itself took since `since` and whose content matches `about`, from a copy of its list. */
export const toasts = (since, about) => {
  const dir = mkdtempSync(join(tmpdir(), 'gamelib-toasts-'))
  for (const end of ['', '-wal']) copyFileSync(`${process.env.LOCALAPPDATA}/Microsoft/Windows/Notifications/wpndatabase.db${end}`, join(dir, `n.db${end}`))
  const db = new DatabaseSync(join(dir, 'n.db'))
  // ArrivalTime counts 100 ns from 1601.
  const rows = db.prepare("select cast(ArrivalTime / 10000 - 11644473600000 as real) at, cast(Payload as text) text from Notification where Type = 'toast'").all()
  db.close()
  return rows.filter((r) => r.at >= since && about.test(r.text)).map((r) => [...r.text.matchAll(/<text[^>]*>([^<]+)</g)].map((m) => m[1]).join(': '))
}
