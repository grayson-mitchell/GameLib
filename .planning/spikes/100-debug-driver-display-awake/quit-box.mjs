// Talks to quit-box.ps1, for quit-move.mjs and quit-uninstall.mjs, and to front.ps1, for verify-front.mjs.
import { spawn } from 'node:child_process'
import { join } from 'node:path'
import { createInterface } from 'node:readline'

/** One of the two, asked one command at a time. */
export const helper = async (pid, script = 'quit-box.ps1') => {
  const ps = spawn('powershell.exe', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', join(import.meta.dirname, script), '-GameLibPid', pid], { stdio: ['pipe', 'pipe', 'inherit'], windowsHide: true })
  const lines = createInterface({ input: ps.stdout })[Symbol.asyncIterator]()
  await lines.next()
  const ask = async (command) => {
    ps.stdin.write(`${command}\n`)
    const a = JSON.parse((await lines.next()).value)
    if (a.error) throw new Error(`${command}: ${a.error}`)
    return a
  }
  return { ask, end: () => ps.stdin.end() }
}
