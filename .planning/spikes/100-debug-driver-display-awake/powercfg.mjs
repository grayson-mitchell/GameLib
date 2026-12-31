// Windows only: reads `powercfg /requests` every second into GAMELIB_POWERCFG_FILE for drive.mjs. That command needs
// administrator rights, so this asks for them once. The elevated part runs nothing else, and ends when this script is
// stopped with Ctrl+C or killed, or after 15 minutes. Usage: node powercfg.mjs
import { spawnSync } from 'node:child_process'
import { rmSync } from 'node:fs'
import { resolve } from 'node:path'

const file = resolve(process.env.GAMELIB_POWERCFG_FILE)
const quote = (s) => `'${s.replaceAll("'", "''")}'`
rmSync(file, { force: true })
// The commands travel in the command line, not in a script file that another program could change before the prompt.
const encode = (script) => Buffer.from(script, 'utf16le').toString('base64')
const loop = `
$file = ${quote(file)}
$end = (Get-Date).AddMinutes(15)
while ((Get-Date) -lt $end -and (Get-Process -Id ${process.pid} -ErrorAction SilentlyContinue)) {
  $began = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
  $lines = @(& "$env:SystemRoot\\System32\\powercfg.exe" /requests | ForEach-Object { "$_" })
  [IO.File]::WriteAllText("$file.new", (ConvertTo-Json -Compress @{ began = $began; lines = $lines }))
  Move-Item -Force "$file.new" $file -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 1
}
Remove-Item -Force $file, "$file.new" -ErrorAction SilentlyContinue`
const args = `-NoProfile -NonInteractive -WindowStyle Hidden -EncodedCommand ${encode(loop)}`
const { status } = spawnSync(
  'powershell.exe',
  ['-NoProfile', '-NonInteractive', '-EncodedCommand', encode(`$ErrorActionPreference = 'Stop'; Start-Process powershell.exe -Verb RunAs -WindowStyle Hidden -ArgumentList ${quote(args)}`)],
  { stdio: ['ignore', 'inherit', 'ignore'], windowsHide: true }
)
if (status !== 0) {
  console.error('the permission was not given')
  process.exit(1)
}
console.log('reading powercfg; stop this script to end it')
setTimeout(() => process.exit(0), 15 * 60_000)
