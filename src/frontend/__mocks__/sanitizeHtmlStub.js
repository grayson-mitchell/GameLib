// Stands in for sanitize-html under jest. sanitize-html 2.18 requires htmlparser2 12, which is
// ESM-only, so jest cannot load the real package.
//
// This stub does NOT sanitize: it returns its first argument unchanged. Its only caller is
// GameChangeLog, opened from InstallTab/WhatsNewLink, and no suite asserts sanitisation. The
// identity is what the per-test jest.mock it replaces returned.
module.exports = {
  __esModule: true,
  default: (html) => html
}
