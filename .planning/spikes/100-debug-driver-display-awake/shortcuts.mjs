// LIVE-CHECKS G3 on Windows: the page of a GOG game stays while the game runs, and its shortcuts get the game's own icon.
// Usage: node shortcuts.mjs page <appId>    plays the game for about half a minute, so use one that loses nothing in its main menu
//        node shortcuts.mjs add <appId>     turns its shortcuts on with the page's switch and reads them; a person looks at the icon
import { execFileSync } from 'node:child_process'
import { resolve } from 'node:path'
import { go, page, running, sleep, until } from './drive.mjs'
import { check, finish, logLines, main, markLog, notices, press } from './games.mjs'

const [part, id] = process.argv.slice(2)
const open = async (want) => {
  await go(`#/gamepage/gog/${id}`)
  await until('the page', 20, async () => (await page((id) => location.hash.endsWith(id), id)) && want.test(await main()))
}
const links = (title) => JSON.parse(execFileSync('powershell.exe', ['-NoProfile', '-Command', `$s = New-Object -ComObject WScript.Shell; $a = foreach ($d in [Environment]::GetFolderPath('Desktop'), [Environment]::GetFolderPath('Programs')) { Get-ChildItem -LiteralPath $d -Recurse -Filter '*.lnk' | Where-Object BaseName -like '*${title.replaceAll("'", "''")}*' | ForEach-Object { $l = $s.CreateShortcut($_.FullName); @{ where = (Split-Path $d -Leaf); name = $_.Name; icon = (Split-Path $l.IconLocation -Leaf); there = (Test-Path -LiteralPath ($l.IconLocation -replace ',-?\\d+$', '')) } } }; ConvertTo-Json @($a) -Compress`], { encoding: 'utf8', windowsHide: true }) || '[]')
const toggle = () => page(() => { const b = [...document.querySelectorAll('input[type=checkbox], [role=switch]')].find((x) => /shortcut/i.test(x.closest('.fact, label, .settingSetting, [class*=ow]')?.innerText ?? x.ariaLabel ?? '') && !/steam/i.test(x.closest('.fact, label, .settingSetting, [class*=ow]')?.innerText ?? '')); return b && { on: b.checked ?? b.ariaChecked === 'true', off: b.disabled, text: b.closest('.fact, label, .settingSetting, [class*=ow]')?.innerText.replace(/\s*\n\s*/g, ' | ').slice(0, 120) } })
try {
  const game = await page(async (id) => { const g = await window.api.getGameInfo(id, 'gog'); return { title: g?.title, folder: g?.install?.install_path } }, id)
  const processes = () => running(resolve(game.folder).replaceAll('\\', '/') + '/')
  if (part === 'page') {
    await open(/^play/i)
    await sleep(1500)
    markLog()
    await press('^play')
    await until('the game', 60, async () => processes().length && /stop|playing/i.test(await main()))
    await go('#/')
    await sleep(3000)
    await open(/./)
    const seen = new Set()
    for (const t = Date.now(); Date.now() - t < 20000; await sleep(500)) seen.add(await page((id, title) => `${location.hash.endsWith(id) ? 'its page' : location.hash}, ${document.body.innerText.toLowerCase().includes(title.toLowerCase()) ? 'title shown' : 'NO TITLE'}, button ${document.querySelector('button.mainBtn')?.innerText.trim() ?? 'NONE'}`, id, game.title))
    const alive = processes().length
    const shown = await notices()
    await press('stop|playing')
    await until('the end', 60, async () => !processes().length && /^play/i.test(await main()))
    check('G3 the page stays while the game runs', alive && seen.size === 1 && /^its page, title shown, button (stop|playing)/i.test([...seen][0]), { title: game.title, alive, seen: [...seen], notices: shown, errors: logLines(/ERROR/).map((l) => l.slice(11, 200)).slice(0, 5) })
  } else if (part === 'add') {
    if (links(game.title).length) throw new Error('it has shortcuts already')
    await open(/^play/i)
    await sleep(1500)
    await page(() => [...document.querySelectorAll('[role=tab]')].find((x) => /^install/i.test(x.innerText.trim())).click())
    const before = (await until('the switch', 15, async () => { const s = await toggle(); return s && !s.off && s })).got
    await page((text) => { const b = [...document.querySelectorAll('input[type=checkbox], [role=switch]')].find((x) => x.closest('.fact, label, .settingSetting, [class*=ow]')?.innerText.replace(/\s*\n\s*/g, ' | ').slice(0, 120) === text); b.click() }, before.text)
    const made = (await until('the shortcuts', 20, () => { const l = links(game.title); return l.length && l })).got
    await sleep(1500)
    check('G3 the shortcuts name the game\'s own icon', made.length === 2 && made.every((l) => l.there && l.icon.startsWith(`goggame-${id}.ico`)), { switch: before, now: await toggle(), made, notices: await notices() })
  } else throw new Error('see the usage at the top')
} catch (e) {
  check('the run finished', false, { error: String(e.stack ?? e), button: await main().catch(() => null), switches: await page(() => [...document.querySelectorAll('input[type=checkbox], [role=switch]')].map((x) => x.parentElement?.parentElement?.innerText?.slice(0, 80))).catch(() => null) })
}
finish()
