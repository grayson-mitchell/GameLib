// Talks to quit-box.ps1, for quit-move.mjs and quit-uninstall.mjs.
import { spawn } from 'node:child_process'
import { join } from 'node:path'
import { createInterface } from 'node:readline'

/** quit-box.ps1, asked one command at a time. */
export const helper = async (pid) => {
  const ps = spawn('powershell.exe', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', join(import.meta.dirname, 'quit-box.ps1'), '-GameLibPid', pid], { stdio: ['pipe', 'pipe', 'inherit'], windowsHide: true })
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
