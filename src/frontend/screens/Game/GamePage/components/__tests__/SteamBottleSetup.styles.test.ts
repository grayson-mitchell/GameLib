import fs from 'fs'
import path from 'path'

// Phase 17-10 gap closure (MACSTEAM-02) once guarded the guided-setup banner
// (.steamBottleSetupToast): it had zero CSS rules and rendered as unstyled text over the
// window. Quick 261223-ujg retired that self-positioned banner: provisioning, ready and
// error render as SteamBottleSetupNotice inside the shared NoticeStack (sketch 006: one
// region, no notice positions itself). This guard now asserts the opposite regression: the
// banner and its fixed positioning must not come back to SteamBottleSetup.scss.
//
// This repo has no scss moduleNameMapper and testEnvironment is 'node', so we do NOT import
// the component or the scss; we assert against the raw file text.
const componentDir = path.resolve(__dirname, '..')
const scssPath = path.join(componentDir, 'SteamBottleSetup.scss')
const tsxPath = path.join(componentDir, 'SteamBottleSetup.tsx')
const noticePath = path.resolve(
  __dirname,
  '../../../../../components/UI/SteamBottleSetupNotice/index.tsx'
)

const stripComments = (text: string) =>
  text.replace(/\/\*[\s\S]*?\*\//g, '').replace(/^\s*\/\/.*$/gm, '')

describe('SteamBottleSetup styling', () => {
  const scssContent = stripComments(fs.readFileSync(scssPath, 'utf-8'))
  const tsxContent = fs.readFileSync(tsxPath, 'utf-8')
  const noticeContent = fs.readFileSync(noticePath, 'utf-8')

  it('imports the co-located stylesheet from the component', () => {
    expect(tsxContent).toMatch(/import\s+['"]\.\/SteamBottleSetup\.scss['"]/)
  })

  it('keeps the consent dialog engine-label rule', () => {
    expect(scssContent).toMatch(/\.steamBottleSetupEngineLabel\s*{/)
  })

  it('declares no fixed positioning (no notice positions itself)', () => {
    expect(scssContent).not.toMatch(/position:\s*fixed/)
  })

  it('declares none of the retired banner rules', () => {
    expect(scssContent).not.toMatch(/\.steamBottleSetupToast\b/)
    expect(scssContent).not.toMatch(/\.steamBottleSetupMessage\b/)
    expect(scssContent).not.toMatch(/\.steamBottleSetupAction\b/)
    expect(scssContent).not.toMatch(/\.steamBottleSetupDismiss\b/)
  })

  it('the component no longer renders the banner', () => {
    expect(tsxContent).not.toMatch(/steamBottleSetupToast/)
  })

  it('the setup progress renders through the shared notice slot', () => {
    expect(noticeContent).toContain('renderNoticeSlot(')
  })
})
