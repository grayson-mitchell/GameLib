#!/usr/bin/env node
/**
 * Release binary needle check (Phase 98.5, RET-04).
 *
 * The dev secret vault stores secrets in plaintext under the temp directory, so
 * it is compiled only into `tauri dev` builds (`cfg(all(dev,
 * debug_assertions))` in src-tauri/src/{info,steam,humble}_secrets.rs). This
 * script proves that on the built bytes:
 *
 *   node meta/releaseNeedles.cjs --release <file>... --control <file>
 *
 * Every `--release` file must hold none of the needles. The `--control` file is
 * a debug build, which has the vault, and must hold all of them: without it a
 * wrong path, a renamed literal or an empty file would read as a pass.
 *
 * Output is counts and file paths only, never bytes read from a binary.
 *
 * Exit codes: 0 clean and proven; 1 a needle is in a release file; 2 nothing
 * was proven (bad usage, unreadable or empty file, or a control without every
 * needle).
 */

'use strict'

const fs = require('node:fs')

// Joined from parts so this script's own text never matches when it is itself
// scanned (it can end up inside a packaged app).
const NEEDLES = [
  // The environment variable that opts a dev run into the vault.
  ['GAMELIB', 'DEV', 'SECRET', 'VAULT'].join('_'),
  // The vault file name.
  ['gamelib', 'dev', 'secret', 'vault.json'].join('-'),
  // The prefix of every vault log line.
  `[${['dev', 'secret', 'vault'].join('-')}]`,
  // The humble migration's report word when the source is the vault.
  ['skipped', 'dev', 'vault'].join('-')
]

const USAGE =
  'usage: node meta/releaseNeedles.cjs --release <file>... --control <file>'

function parseArgs(argv) {
  const files = { release: [], control: [] }
  let role = null
  for (const arg of argv) {
    if (arg === '--release' || arg === '--control') {
      role = arg.slice(2)
    } else if (role === null || arg.startsWith('--')) {
      return null
    } else {
      files[role].push(arg)
    }
  }
  if (files.release.length === 0 || files.control.length !== 1) return null
  return files
}

function countOccurrences(bytes, needle) {
  let count = 0
  for (
    let at = bytes.indexOf(needle);
    at !== -1;
    at = bytes.indexOf(needle, at + needle.length)
  ) {
    count += 1
  }
  return count
}

/** Counts every needle in `file`, printing one line each. Null if the file proves nothing. */
function scan(role, file) {
  let bytes
  try {
    bytes = fs.readFileSync(file)
  } catch (error) {
    console.error(`cannot read the ${role} file ${file}: ${error.code}`)
    return null
  }
  if (bytes.length === 0) {
    console.error(`the ${role} file ${file} is empty`)
    return null
  }
  return NEEDLES.map((needle) => {
    const count = countOccurrences(bytes, needle)
    console.log(`${role} count=${count} needle=${needle} file=${file}`)
    return { needle, count }
  })
}

function main(argv) {
  const files = parseArgs(argv)
  if (!files) {
    console.error(USAGE)
    return 2
  }

  const releases = files.release.map((file) => scan('release', file))
  const control = scan('control', files.control[0])

  // A needle found in a release file is a failure whatever else went wrong.
  const found = releases
    .flatMap((counts) => counts ?? [])
    .filter(({ count }) => count > 0)
  if (found.length > 0) {
    for (const needle of new Set(found.map((hit) => hit.needle))) {
      console.error(`FOUND in release: ${needle}`)
    }
    return 1
  }

  if (releases.includes(null) || control === null) return 2

  const missing = control.filter(({ count }) => count === 0)
  if (missing.length > 0) {
    for (const { needle } of missing) {
      console.error(`control proves nothing: it does not contain ${needle}`)
    }
    return 2
  }
  return 0
}

process.exitCode = main(process.argv.slice(2))
