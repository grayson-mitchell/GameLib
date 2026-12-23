/**
 * The keys a settings write may remove (98.1-01). `setSetting` accepts `null` or an absent value for a
 * key that is optional in the non-partial settings shape. The Rust writer cannot tell which those are
 * from its generated descriptor (every member of a `.partial()` shape is optional), so it carries the
 * list, and this test pins the list to the zod shape.
 */
import { readFileSync } from 'fs'
import { join } from 'path'
import { stripSourceComments } from '../../src/common/testUtils/stripSourceComments'
import { appSettingsShape } from '../../src/common/types/ipc/settingsSchema'

const WRITER = join(
  __dirname,
  '..',
  '..',
  'src-tauri',
  'crates',
  'gamelib-engine',
  'src',
  'settings_write.rs'
)

/** The string members of the `BASE_OPTIONAL_KEYS` array literal in the writer's source. */
function rustBaseOptionalKeys(): string[] {
  const source = stripSourceComments(readFileSync(WRITER, 'utf8'))
  const literal =
    /const BASE_OPTIONAL_KEYS: \[&str; (\d+)\] = \[([^\]]*)\];/.exec(source)
  const [, length, members] = literal ?? []
  if (length === undefined || members === undefined) {
    throw new Error('BASE_OPTIONAL_KEYS was not found')
  }
  const keys = [...members.matchAll(/"([^"]+)"/g)].map((match) =>
    String(match[1])
  )
  expect(keys).toHaveLength(Number(length))
  return keys
}

describe('BASE_OPTIONAL_KEYS (98.1-01)', () => {
  it('is the set of settings keys whose schema accepts undefined', () => {
    const optional = Object.entries(appSettingsShape)
      .filter(([, schema]) => schema.safeParse(undefined).success)
      .map(([key]) => key)
    expect(optional.length).toBeGreaterThan(0)
    expect(rustBaseOptionalKeys().sort()).toEqual(optional.sort())
  })
})
