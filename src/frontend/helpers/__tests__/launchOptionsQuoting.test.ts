import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import {
  launchOptionsQuotingProblem,
  type LaunchOptionsQuotingProblem
} from '../launchOptionsQuoting'

/**
 * The same cases `src-tauri/crates/gamelib-launch/tests/split_validity.rs` runs through the Rust
 * `split`, so this check and the refusal at launch cannot drift apart.
 */
const fixture = JSON.parse(
  readFileSync(
    join(
      __dirname,
      '../../../common/__fixtures__/launchOptionsQuotingCases.json'
    ),
    'utf8'
  )
) as {
  cases: {
    name: string
    input: string
    problem: LaunchOptionsQuotingProblem | null
  }[]
}

describe('launchOptionsQuotingProblem', () => {
  it.each(fixture.cases)('$name', ({ input, problem }) => {
    expect(launchOptionsQuotingProblem(input)).toBe(problem)
  })

  it('has at least one case of each verdict', () => {
    const verdicts = new Set(fixture.cases.map(({ problem }) => problem))

    expect(verdicts).toEqual(
      new Set([null, 'unterminatedQuote', 'loneBackslash'])
    )
  })
})
