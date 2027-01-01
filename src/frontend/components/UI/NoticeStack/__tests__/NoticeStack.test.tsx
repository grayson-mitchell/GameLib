/**
 * @jest-environment jsdom
 */
import 'frontend/testUtils/jsdomNoticeEnv'
import type { ReactElement } from 'react'
import { cleanup, render } from '@testing-library/react'

// The real notice modules are loaded; the AppNoticeStack test checks
// element-type identity only, so no notice renders.
import SteamEngineLaunchNotice from 'frontend/components/UI/SteamEngineLaunchNotice'
import SteamBottleSetupNotice from 'frontend/components/UI/SteamBottleSetupNotice'
import ReadOnlyStoresNotice from 'frontend/components/UI/ReadOnlyStoresNotice'
import ThemeSaveFailedNotice from 'frontend/components/UI/ThemeSaveFailedNotice'
import RemovalRefusedNotice from 'frontend/components/UI/RemovalRefusedNotice'
import HumbleRefreshFailedNotice from 'frontend/components/UI/HumbleRefreshFailedNotice'
import ActionOutcomeNotice from 'frontend/components/UI/ActionOutcomeNotice'
import NoticeStack, { AppNoticeStack } from '../index'
import { at } from '../../../__tests__/fixtures/indexed'

describe('NoticeStack', () => {
  it('AppNoticeStack renders Steam first (engine launch, then bottle setup), then read-only stores, the theme save failure, removal refusals, the Humble refresh failure and the action outcomes inside one region', () => {
    const root = AppNoticeStack() as ReactElement<{ children: ReactElement[] }>
    expect(root.type).toBe(NoticeStack)
    const kids = root.props.children
    expect(kids).toHaveLength(7)
    expect(at(kids, 0).type).toBe(SteamEngineLaunchNotice)
    expect(at(kids, 1).type).toBe(SteamBottleSetupNotice)
    expect(at(kids, 2).type).toBe(ReadOnlyStoresNotice)
    expect(at(kids, 3).type).toBe(ThemeSaveFailedNotice)
    expect(at(kids, 4).type).toBe(RemovalRefusedNotice)
    expect(at(kids, 5).type).toBe(HumbleRefreshFailedNotice)
    expect(at(kids, 6).type).toBe(ActionOutcomeNotice)
  })

  it('NoticeStack renders its children inside one .noticeStack region', () => {
    const { container } = render(
      <NoticeStack>
        <span className="probe" />
      </NoticeStack>
    )
    expect(container.querySelectorAll('.noticeStack')).toHaveLength(1)
    expect(
      container.querySelector('.noticeStack > .noticeStackItems > .probe')
    ).not.toBeNull()
    cleanup()
  })
})
