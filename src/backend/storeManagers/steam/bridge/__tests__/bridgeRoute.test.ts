/**
 * The bridge route's notice reasons (Phase 51 Plan 07, ROADMAP sub-decision 2 / D-51-07). The route resolver
 * is Rust's (90.2-15, golden_route); what is left here is the reason list the install form reads and the
 * D-17 source pin.
 */

import { readFileSync } from 'node:fs'
import { join } from 'node:path'

import { NOTICE_REASONS } from '../bridgeRoute'

describe('bridgeRoute', () => {
  it('exports NOTICE_REASONS as exactly known-bad, scan-miss, win64-no-shim', () => {
    expect([...NOTICE_REASONS].sort()).toEqual([
      'known-bad',
      'scan-miss',
      'win64-no-shim'
    ])
  })

  it('D-17 pin: bridgeRoute.ts source contains no forcedWindowsViaBottle token and never imports steamMetadataStore', () => {
    const source = readFileSync(
      join(__dirname, '..', 'bridgeRoute.ts'),
      'utf-8'
    )
    expect(source).not.toMatch(/forcedWindowsViaBottle/)
    expect(source).not.toMatch(/steamMetadataStore/)
  })
})
