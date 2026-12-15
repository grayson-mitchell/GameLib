import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { defined } from '../../__tests__/fixtures/indexed'
import { isContainedWithin } from '../bridgeScan'

const root = join('/tmp', 'bridgescan-root')

describe('D-53-12 import boundary', () => {
  it('imports only node: and relative modules', () => {
    const src = readFileSync(join(__dirname, '..', 'bridgeScan.ts'), 'utf8')
    expect(src).not.toMatch(/from 'backend\//)
    const specs = [...src.matchAll(/from '([^']+)'/g)].map((m) =>
      defined(m[1], 'import specifier')
    )
    expect(specs.length).toBeGreaterThan(0)
    for (const spec of specs) {
      expect(spec.startsWith('node:') || spec.startsWith('./')).toBe(true)
    }
  })
})

describe('isContainedWithin', () => {
  it('accepts children whose names start with two dots', () => {
    expect(isContainedWithin(root, join(root, '..foo'))).toBe(true)
    expect(isContainedWithin(root, join(root, '..foo', 'bar'))).toBe(true)
    expect(isContainedWithin(root, join(root, 'a'))).toBe(true)
    expect(isContainedWithin(root, root)).toBe(false)
    expect(isContainedWithin(root, join(root, '..'))).toBe(false)
    expect(isContainedWithin(root, join(root, '..', 'x'))).toBe(false)
    expect(isContainedWithin(root, `${root}x`)).toBe(false)
  })
})
