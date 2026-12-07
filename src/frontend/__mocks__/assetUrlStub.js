// Stands in for raster-image (png, jpg, gif, webp) and `?url` asset imports under jest.
// Vite resolves those to a URL string, so a default import yields a string here too.
//
// This is `.js` because the frontend jest transform only handles .ts/.tsx, and because the
// i18n scope generator (meta/genI18nGateScope.ts) counts only .ts/.tsx, so a .js stub needs
// no i18n artifact bookkeeping.
//
// Every specifier mapped to this file shares one jest module ID (jest-resolve derives it from
// the mapped path). A suite that explicitly mocks two different asset specifiers with
// different factories would therefore see one value. No suite does today.
module.exports = {
  __esModule: true,
  default: 'asset-stub.png'
}
