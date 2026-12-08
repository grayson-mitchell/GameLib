/**
 * The scripted, recording login-window seam the legendary sign-in and sign-out oracles use
 * (91.1-04, D-10, D-13, D-18).
 *
 * `createRecordingLoginWindowSeam(script)` stands in for the boot's `LoginWindowSeamSlot` that
 * `LegendaryUser.logout` acquires inside each wipe step (`loginWindowSeam.getOrThrow()`). It opens no
 * window and reads no jar. Each seam member:
 *   1. records the call, in call order and at call time, with the arguments the caller passed;
 *   2. answers from the script, or rejects when the script says so, or when the script has no answer
 *      for that member (a default answer would hide a missing script, as in `scriptedRunner.ts`).
 *
 * A cookie read answers `{ total, matched }` counts and the rig builds that many fake cookies. The
 * recording keeps each matched cookie's NAME and DOMAIN only: a cookie value never reaches a golden
 * (the Rust replay's no-Debug rule, T-91.1-07). The fake values are fixed made-up strings.
 *
 * Cookie reads answer by host and by the host's read number (the first read of a host is its `before`
 * census, the second its `after` census, the third the closing verification sweep; a later read of the
 * same host repeats the last answer). A clear answers the same way by host and clear number.
 *
 * `getOrThrow()` is itself recorded (`{ op: 'getOrThrow', installed }`): the wipe steps acquire the seam
 * one by one, so that acquisition order is part of what a port must match. With `seamMissing` the slot is
 * the production `createLoginWindowSeamSlot()` left empty, so the thrown text is the production text.
 *
 * No module mock: the seam is the injected `loginWindowSeam` dep.
 */
import {
  createLoginWindowSeamSlot,
  type LoginWindowCookie,
  type LoginWindowSeam,
  type LoginWindowSeamSlot,
  type LoginWindowStorageClearResult
} from 'backend/login/loginWindowSeam'

/** An answer that rejects with an `Error` of this message. */
export interface SeamRejects {
  rejects: string
}

/** One cookie read: the unfiltered jar size and how many of the jar's cookies matched the host. */
export type CookieAnswer = { total: number; matched: number } | SeamRejects

/** One host's answers: one for every read (or clear) in order; the last one repeats. */
type Sequence<T> = T | readonly T[]

export interface LoginWindowScript {
  /** The slot is left empty, so `getOrThrow()` throws the production text. */
  seamMissing?: boolean
  /** The label `open` answers, or a rejection. */
  open?: string | SeamRejects
  /** `cookiesForDomain` answers, by host. */
  reads?: Readonly<Record<string, readonly CookieAnswer[]>>
  /** `clearCookies` answers (the deleted count, or a rejection), by host. */
  clears?: Readonly<Record<string, Sequence<number | SeamRejects>>>
  /** The `clearStorage` report, or a rejection. */
  storage?: LoginWindowStorageClearResult | SeamRejects
  /** What `close` answers (whether a window existed), or a rejection. */
  close?: boolean | SeamRejects
}

/** What a recorded seam call answered: its value, or the rejection text. */
export type SeamAnswer = unknown

/** One recorded seam call, in call order. */
export type RecordedSeamCall =
  | { op: 'getOrThrow'; installed: boolean }
  | {
      op: 'open'
      url: string
      visible: boolean
      userAgent: string
      answer: SeamAnswer
    }
  | {
      op: 'cookiesForDomain'
      label: string
      domain: string
      names: string[]
      /** 1 for the host's first read, then 2, 3. */
      nth: number
      answer: SeamAnswer
    }
  | {
      op: 'clearCookies'
      label: string
      domain: string
      /** 1 for the host's first clear. */
      nth: number
      answer: SeamAnswer
    }
  | {
      op: 'clearStorage'
      originUrl: string
      userAgent: string
      answer: SeamAnswer
    }
  | { op: 'close'; label: string; answer: SeamAnswer }
  | { op: 'cookies' | 'takeEvents'; label: string; answer: SeamAnswer }

export interface RecordingLoginWindowSeam {
  /** The slot to hand a user module as `deps.loginWindowSeam`. */
  readonly slot: LoginWindowSeamSlot
  /** Every call, in order. */
  readonly calls: readonly RecordedSeamCall[]
}

const FAKE_COOKIE_VALUE = 'oracle-fake-cookie-value'

const isRejection = (value: unknown): value is SeamRejects =>
  typeof value === 'object' &&
  value !== null &&
  typeof (value as { rejects?: unknown }).rejects === 'string'

const asList = <T>(value: Sequence<T>): readonly T[] =>
  Array.isArray(value) ? (value as readonly T[]) : [value as T]

/** The n-th answer of a sequence, the last one repeating; `undefined` for an empty or absent one. */
function nthOf<T>(list: readonly T[] | undefined, nth: number): T | undefined {
  if (!list || list.length === 0) return undefined
  return list[Math.min(nth, list.length) - 1]
}

const fakeCookies = (host: string, count: number): LoginWindowCookie[] =>
  Array.from({ length: count }, (_, index) => ({
    name: `oracle-cookie-${index + 1}`,
    domain: `.${host}`,
    value: FAKE_COOKIE_VALUE
  }))

export function createRecordingLoginWindowSeam(
  script: LoginWindowScript,
  /** Told of each call as it is made, so a case can interleave it with its other recorders. */
  onCall: (call: RecordedSeamCall) => void = () => undefined
): RecordingLoginWindowSeam {
  const calls: RecordedSeamCall[] = []
  const readCount = new Map<string, number>()
  const clearCount = new Map<string, number>()
  const note = (call: RecordedSeamCall): void => {
    calls.push(call)
    onCall(call)
  }
  const bump = (counts: Map<string, number>, host: string): number => {
    const next = (counts.get(host) ?? 0) + 1
    counts.set(host, next)
    return next
  }
  /** Records the call's answer (or rejection) and settles the promise accordingly. */
  const answer = <T>(
    build: (answer: SeamAnswer) => RecordedSeamCall,
    scripted: T | SeamRejects | undefined,
    what: string,
    present: (value: T) => SeamAnswer = (value) => value
  ): Promise<T> => {
    if (scripted === undefined) {
      const message = `unscripted seam call: ${what}`
      note(build({ rejects: message }))
      return Promise.reject(new Error(message))
    }
    if (isRejection(scripted)) {
      note(build({ rejects: scripted.rejects }))
      return Promise.reject(new Error(scripted.rejects))
    }
    note(build(present(scripted)))
    return Promise.resolve(scripted)
  }

  const fake: LoginWindowSeam = {
    open: (url, options) =>
      answer(
        (a) => ({
          op: 'open',
          url,
          visible: options.visible,
          userAgent: options.userAgent,
          answer: a
        }),
        script.open,
        'open'
      ),
    cookiesForDomain: async (label, domain, names) => {
      const nth = bump(readCount, domain)
      const scripted = nthOf(script.reads?.[domain], nth)
      const read = await answer<CookieAnswer>(
        (a) => ({
          op: 'cookiesForDomain',
          label,
          domain,
          names: [...names],
          nth,
          answer: a
        }),
        scripted,
        `cookiesForDomain ${domain} #${nth}`,
        (value) =>
          'rejects' in value
            ? value
            : {
                total: value.total,
                // Names and domains only: the value never leaves the fake.
                matched: fakeCookies(domain, value.matched).map(
                  ({ name, domain: cookieDomain }) => ({
                    name,
                    domain: cookieDomain
                  })
                )
              }
      )
      if ('rejects' in read) throw new Error(read.rejects)
      return { total: read.total, matched: fakeCookies(domain, read.matched) }
    },
    clearCookies: (label, domain) => {
      const nth = bump(clearCount, domain)
      return answer<number | SeamRejects>(
        (a) => ({ op: 'clearCookies', label, domain, nth, answer: a }),
        nthOf(
          script.clears?.[domain] === undefined
            ? undefined
            : asList(script.clears[domain]),
          nth
        ),
        `clearCookies ${domain} #${nth}`
      ) as Promise<number>
    },
    clearStorage: (originUrl, userAgent) =>
      answer<LoginWindowStorageClearResult | SeamRejects>(
        (a) => ({ op: 'clearStorage', originUrl, userAgent, answer: a }),
        script.storage,
        'clearStorage'
      ) as Promise<LoginWindowStorageClearResult>,
    close: (label) =>
      answer<boolean | SeamRejects>(
        (a) => ({ op: 'close', label, answer: a }),
        script.close,
        'close'
      ) as Promise<boolean>,
    // The logout wipe never reads these; a call is a change in the TS worth knowing about.
    cookies: (label) =>
      answer<never>(
        (a) => ({ op: 'cookies', label, answer: a }),
        undefined,
        'cookies'
      ),
    takeEvents: (label) =>
      answer<never>(
        (a) => ({ op: 'takeEvents', label, answer: a }),
        undefined,
        'takeEvents'
      )
  }

  const inner = createLoginWindowSeamSlot()
  if (!script.seamMissing) inner.install(fake)
  const slot: LoginWindowSeamSlot = {
    install: (seam) => inner.install(seam),
    get: () => inner.get(),
    getOrThrow: () => {
      const installed = inner.get() !== null
      note({ op: 'getOrThrow', installed })
      return inner.getOrThrow()
    }
  }
  return { slot, calls }
}
