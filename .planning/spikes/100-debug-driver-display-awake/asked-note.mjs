// LIVE-CHECKS F21: the note under a Steam game's launch arguments, that Steam may ask about them, comes and goes with the
// argument and with "Launch without Steam". Done in the game's own settings dialog.
// Usage: node asked-note.mjs <appId> [argument]   leaves the switch on and the argument set, for a person to press Play
//        node asked-note.mjs <appId> clear        takes both away again
import { page, sleep, until } from './drive.mjs'
import { check, finish, open } from './games.mjs'

const [id, value = '-gamelib-test'] = process.argv.slice(2)
const note = () => page(() => [...document.querySelectorAll('[role=note]')].filter((x) => x.offsetParent).map((x) => x.innerText.trim()).join(' || '))
const type = (text) => page((text) => {
  const el = document.querySelector('#launcherArgs')
  el.focus()
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(el, text)
  el.dispatchEvent(new Event('input', { bubbles: true }))
  el.blur()
}, text)
const turn = (on) => page((on) => { const el = document.querySelector('#launchWithoutSteam'); if (el.checked !== on) el.click() }, on)
const saved = () => page(async (id) => { const s = await window.api.requestGameSettings(id); return { args: s.launcherArgs ?? '', withoutSteam: !!s.launchWithoutSteam } }, id)
const step = async (name, want) => { await sleep(1500); const text = await note(); check(name, /ask/i.test(text) === want, { note: text, ...(await saved()) }) }
await open(id)
if (!(await page(() => !!document.querySelector('#launcherArgs')))) await page(() => document.querySelector('button.settings-icon').click())
await until('the settings', 10, () => page(() => !!document.querySelector('#launcherArgs') && !!document.querySelector('#launchWithoutSteam')))
if (value === 'clear') {
  await type('')
  await turn(false)
  await step('F21 put back', false)
} else {
  await type(value)
  await step('F21 no note with Launch without Steam off', false)
  await turn(true)
  await step('F21 a note with an argument', true)
  await type('')
  await step('F21 gone without one', false)
  await type(value)
  await step('F21 back with one', true)
}
finish()
