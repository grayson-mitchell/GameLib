/**
 * The game page tab bar sits above its panel in the `.extraInfo` flex column. `overflow-x: auto`
 * makes the bar a scroll container, so its automatic minimum height is 0 and a tall panel (50
 * achievements) shrank it from 56px to 6px, leaving no tab to click. Source-text only: this
 * project has no layout engine in Jest, so it pins the two declarations that prevent that.
 */
import { readFileSync } from 'fs'
import { join } from 'path'

const css = readFileSync(join(__dirname, '..', 'index.css'), 'utf-8').replace(
  /\/\*[\s\S]*?\*\//g,
  ''
)

describe('game page tab bar', () => {
  it('does not shrink when the tab content is taller than the card', () => {
    const rule = /^\.extraInfoTabs \{([^{}]*)/m.exec(css)?.[1]
    expect(rule).toMatch(/(?:^|[;\s])flex:\s*none;/)
  })

  it('leaves the scrolling to the panel below it', () => {
    expect(css).toMatch(/& > div:last-child \{\s*overflow-y: auto;/)
  })
})
