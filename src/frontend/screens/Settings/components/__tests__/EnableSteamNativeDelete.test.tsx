import { readFileSync } from 'fs'
import { join } from 'path'
import type { ReactElement } from 'react'
import 'frontend/testUtils/tauriWindow'

jest.mock('react-i18next', () => ({ useTranslation: () => ({ t: () => '' }) }))
// CSS-importing UI components cannot load under this jest config; the test
// inspects the element tree, so inert stand-ins are enough.
jest.mock('frontend/components/UI/InfoIcon', () => ({
  __esModule: true,
  default: () => null
}))
jest.mock('frontend/components/UI', () => ({
  ToggleSwitch: () => null
}))

import { EnableSteamNativeDeleteView } from '../EnableSteamNativeDelete'
import { at } from '../../../__tests__/fixtures/indexed'

type El = ReactElement<Record<string, unknown>>
const t = (_k: string, fallback: string) => fallback

const render = (isMac: boolean, value = true, onToggle = jest.fn()) =>
  EnableSteamNativeDeleteView({ isMac, value, onToggle, t }) as El

const childrenOf = (el: El): El[] => {
  const c = el.props.children
  return (Array.isArray(c) ? c : [c]) as El[]
}

describe('EnableSteamNativeDelete (quick 261106-s3n)', () => {
  test('renders the label with an icon-only (i) help on the same row', () => {
    const el = render(true)
    expect(el.props.className).toBe('toggleRow')
    const kids = childrenOf(el)
    const toggle = at(kids, 0)
    const info = at(kids, 1)
    expect(toggle.props.htmlId).toBe('enable-steam-native-delete')
    expect(toggle.props.title).toBe('Delete Steam games directly in GameLib')
    expect(String(toggle.props.title)).not.toMatch(/experimental/i)
    expect(info.props.text).toEqual(expect.any(String))
    expect(info.props.text).not.toMatch(/^Help$/)
  })

  test('shows the value it is given', () => {
    expect(at(childrenOf(render(true, false)), 0).props.value).toBe(false)
    expect(at(childrenOf(render(true, true)), 0).props.value).toBe(true)
  })

  test('toggling calls onToggle with the negation', () => {
    const off = jest.fn()
    ;(
      at(childrenOf(render(true, true, off)), 0).props
        .handleChange as () => void
    )()
    expect(off).toHaveBeenCalledWith(false)
    const on = jest.fn()
    ;(
      at(childrenOf(render(true, false, on)), 0).props
        .handleChange as () => void
    )()
    expect(on).toHaveBeenCalledWith(true)
  })

  test('macOS and non-mac help copy differ', () => {
    const mac = at(childrenOf(render(true)), 1).props.text
    const other = at(childrenOf(render(false)), 1).props.text
    expect(mac).not.toBe(other)
    expect(mac).toMatch(/signed in/)
    expect(other).not.toMatch(/sign(ed)? ?in/i)
  })

  test('the macOS help text is unchanged', () => {
    expect(at(childrenOf(render(true)), 1).props.text).toBe(
      "Uninstalls Steam games in GameLib, without Steam's window. If Steam is running and signed in, Steam removes the game itself; otherwise GameLib deletes the game's files from your Steam library. Steam Cloud saves are not touched. When off, Steam's own uninstall window opens."
    )
  })

  // quick 261228-ue7: on Windows and Linux a running Steam client does the uninstall.
  test("the Windows and Linux help says GameLib deletes only while Steam is closed, as the catalogue's does", () => {
    const text = at(childrenOf(render(false)), 1).props.text
    expect(text).toMatch(/^While Steam is closed, GameLib asks you/)
    expect(text).toMatch(
      /While Steam is running, Steam's own uninstall window opens instead\./
    )
    const catalogue = JSON.parse(
      readFileSync(
        join(__dirname, '../../../../../../public/locales/en/translation.json'),
        'utf8'
      )
    ) as { help: Record<string, string> }
    expect(catalogue.help.steam_native_delete_other).toBe(text)
  })
})
