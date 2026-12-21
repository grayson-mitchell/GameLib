import i18next from 'i18next'

/**
 * CR-04 (Phase 34.1 code review): a translation lookup that survives an UNINITIALIZED
 * i18next instance.
 *
 * `handleExit` became sidecar-reachable this slice (`appShellFlowRegistration.ts`
 * registered a `quit` listener; since 98.4-06 the quit is Rust's), and the headless sidecar never runs the
 * `i18next.use(Backend).init({...})` call that lives inside `main.ts`'s
 * `app.whenReady()` block. On an uninitialized instance `i18next.t(key, fallback)`
 * returns `undefined` -- the fallback argument does NOT save it (verified against the
 * installed i18next 22.5.1). Those `undefined`s crossed the wire as JSON `null` and
 * `main.rs`'s `dialog_message` arm renders them via `.unwrap_or("")`, so the user was
 * shown a BLANK message with TWO BLANK BUTTONS on the quit-confirm -- with no way to
 * tell which one cancels, on a dialog whose other branch kills in-flight downloads.
 *
 * Under Electron i18next IS initialized, so this returns the real translation and
 * behaviour is unchanged.
 *
 * Quick 261204-l6w: with a third `values` argument the lookup interpolates `{{name}}` placeholders (the quit dialog's
 * game title). It passes `interpolation: { escapeValue: false }`, because the text goes to a native dialog, not HTML: the
 * sidecar's i18next escapes by default and would turn a `&` in a title into `&amp;`. It passes the values as `replace`,
 * so a value's name is never read as an i18next option. When i18next cannot answer, the English default comes back with
 * the values put in, in one pass, so a `$&` or a `{{other}}` inside a value stays as typed. With no `values` the call is
 * exactly the two-argument one above.
 */
export function tOrFallback(
  key: string,
  fallback: string,
  values?: Readonly<Record<string, string>>
): string {
  const answer = values === undefined ? fallback : interpolate(fallback, values)
  try {
    // One call site: with no values the second argument is the bare fallback, so the call is exactly the two-argument
    // `i18next.t(key, fallback)`. The cast only widens the second parameter to that string-or-options union, which no
    // single overload of the typed `t` names.
    const translated: unknown = (i18next.t as TranslateOnce)(
      key,
      values === undefined
        ? fallback
        : {
            defaultValue: fallback,
            replace: values,
            interpolation: { escapeValue: false }
          }
    )
    return typeof translated === 'string' && translated.length > 0
      ? translated
      : answer
  } catch {
    return answer
  }
}

type TranslateOnce = (
  key: string,
  fallbackOrOptions: string | Record<string, unknown>
) => unknown

const PLACEHOLDER = /\{\{\s*([^{}\s]+)\s*\}\}/g

/**
 * Puts each value into its `{{name}}` placeholder in one pass. The replacer function keeps `$&` and `$1` in a value
 * literal; a placeholder with no value is left as written.
 */
function interpolate(
  text: string,
  values: Readonly<Record<string, string>>
): string {
  return text.replace(PLACEHOLDER, (token: string, name: string) => {
    if (!Object.prototype.hasOwnProperty.call(values, name)) return token
    const value: unknown = values[name]
    return typeof value === 'string' ? value : token
  })
}
