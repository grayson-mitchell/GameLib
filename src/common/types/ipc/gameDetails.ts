// The game page's channels are all native (`nativeChannels.json`), the last of them `kill` (98.3-10): their strict decodes
// live in the Rust handlers, which are tested against the manifest's vectors.

export type MetadataOverride = {
  title?: string
  art_cover?: string
  art_square?: string
}
