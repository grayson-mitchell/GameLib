/**
 * @jest-environment jsdom
 *
 * The status line puts "What's new" right after "(Click to Update)", so the link brings its own separator there, and
 * none when the game has no changelog.
 */
import 'frontend/testUtils/jsdomNoticeEnv'
import { cleanup, render } from '@testing-library/react'
import type { ContextType } from 'react'
import GameContext from '../../../../GameContext'
import WhatsNewLink from '../WhatsNewLink'

jest.mock('../../../../GameChangeLog', () => ({
  __esModule: true,
  default: () => null
}))

const text = (changelog: string | undefined, lead?: string) =>
  render(
    <GameContext.Provider
      value={
        {
          gameInfo: { title: 'Racine' },
          gameExtraInfo: { changelog }
        } as unknown as ContextType<typeof GameContext>
      }
    >
      <WhatsNewLink lead={lead} />
    </GameContext.Provider>
  ).container.textContent

afterEach(cleanup)

describe('WhatsNewLink', () => {
  it('shows the lead before the link only when there is a changelog', () => {
    expect(text('<p>1.0.7</p>', ' · ')).toBe(" · What's new")
    expect(text('<p>1.0.7</p>')).toBe("What's new")
    expect(text(undefined, ' · ')).toBe('')
  })
})
