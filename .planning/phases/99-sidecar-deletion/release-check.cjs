#!/usr/bin/env node
// Checks one GitHub release of GameLib against its updater manifest (99-19; used again by 99-21 and 99-22).
//
//   node release-check.cjs <release json> <manifest json> <version>
//
//   <release json>:  gh release view v<version> --json tagName,isDraft,isPrerelease,assets > r.json
//   <manifest json>: gh release download v<version> --pattern latest.json
//
// Reads those two files and nothing else: no network, no child process.
// Clean: `ok <version> keys=6 assets=11 draft=<bool>`, exit 0. Otherwise one line per problem, exit 1.
// Releases up to 0.16.1 hold no `checks-passed-<platform>.txt` marks, so they now report three missing assets.
// Exit 2: the arguments or the files cannot be read.
'use strict'

const { readFileSync } = require('node:fs')

// The four packages of a release, by the part of the name after `GameLib_<version>_`.
const APP = 'aarch64.app.tar.gz'
const DMG = 'aarch64.dmg'
const APPIMAGE = 'amd64.AppImage'
const SETUP = 'x64-setup.exe'

// The release legs. Each leaves `checks-passed-<leg>.txt` once all its package checks passed, and
// promote-updater-feed.yml refuses a release without all three.
const LEGS = ['macos-latest', 'ubuntu-22.04', 'windows-latest']

// Updater platform key -> the package its link must name.
const PLATFORM_PACKAGE = {
  'darwin-aarch64': APP,
  'darwin-aarch64-app': APP,
  'linux-x86_64': APPIMAGE,
  'linux-x86_64-appimage': APPIMAGE,
  'windows-x86_64': SETUP,
  'windows-x86_64-nsis': SETUP
}

const packageName = (version, suffix) => `GameLib_${version}_${suffix}`

/** Every asset a release holds: each package, a signature for each the updater installs, a mark for each leg, and the manifest. */
function expectedAssets(version) {
  return [
    ...[APP, DMG, APPIMAGE, SETUP].map((s) => packageName(version, s)),
    ...[APP, APPIMAGE, SETUP].map((s) => `${packageName(version, s)}.sig`),
    ...LEGS.map((leg) => `checks-passed-${leg}.txt`),
    'latest.json'
  ]
}

const isObject = (v) => v !== null && typeof v === 'object' && !Array.isArray(v)

function assetProblems(assets, version) {
  const expected = expectedAssets(version)
  const problems = []
  for (const name of expected) {
    const count = assets.filter((a) => a.name === name).length
    if (count === 0) problems.push(`asset missing: ${name}`)
    if (count > 1) problems.push(`asset ${count} times: ${name}`)
  }
  for (const { name } of assets) {
    if (expected.includes(name)) continue
    const other = /^GameLib_([^_]+)_/.exec(name)
    problems.push(
      other && other[1] !== version
        ? `asset of another version: ${name}`
        : `asset unknown: ${name}`
    )
  }
  return problems
}

function platformProblems(platforms, assets, version) {
  const problems = []
  for (const key of Object.keys(PLATFORM_PACKAGE)) {
    if (!Object.hasOwn(platforms, key)) problems.push(`key missing: ${key}`)
  }
  for (const [key, entry] of Object.entries(platforms)) {
    if (!Object.hasOwn(PLATFORM_PACKAGE, key)) {
      problems.push(`key unknown: ${key}`)
      continue
    }
    const { signature, url } = isObject(entry) ? entry : {}
    if (typeof signature !== 'string' || signature.trim() === '') {
      problems.push(`signature empty: ${key}`)
    }
    // The link is the asset's own `apiUrl`, so repository and numeric id both have to match.
    const asset = assets.find(
      (a) =>
        a.apiUrl === url &&
        /\/releases\/assets\/\d+$/.test(String(a.apiUrl))
    )
    if (!asset) {
      problems.push(`link is no asset of this release: ${key} -> ${url}`)
      continue
    }
    const wanted = packageName(version, PLATFORM_PACKAGE[key])
    if (asset.name !== wanted) {
      problems.push(`link names ${asset.name}, not ${wanted}: ${key}`)
    }
  }
  return problems
}

function check(release, manifest, version) {
  const problems = []
  if (release.tagName !== `v${version}`) {
    problems.push(`tag differs: ${release.tagName}, not v${version}`)
  }
  if (release.isPrerelease !== true) problems.push('release is no prerelease')
  if (typeof release.isDraft !== 'boolean') {
    problems.push('release does not say whether it is a draft')
  }
  if (manifest.version !== version) {
    problems.push(
      `manifest version differs: ${manifest.version}, not ${version}`
    )
  }
  const platforms = isObject(manifest.platforms) ? manifest.platforms : {}
  return [
    ...problems,
    ...assetProblems(release.assets, version),
    ...platformProblems(platforms, release.assets, version)
  ]
}

function read(file) {
  const value = JSON.parse(readFileSync(file, 'utf8'))
  if (!isObject(value)) throw new Error(`${file} does not hold a JSON object`)
  return value
}

function main(argv) {
  const [releaseFile, manifestFile, version] = argv
  if (argv.length !== 3 || !/^\d+\.\d+\.\d+$/.test(version)) {
    console.error(
      'usage: release-check.cjs <release json> <manifest json> <version>'
    )
    return 2
  }
  let release, manifest
  try {
    release = read(releaseFile)
    manifest = read(manifestFile)
    if (!Array.isArray(release.assets) || !release.assets.every(isObject)) {
      throw new Error(`${releaseFile} holds no list of assets`)
    }
  } catch (error) {
    console.error(`cannot read the inputs: ${error.message}`)
    return 2
  }
  const problems = check(release, manifest, version)
  if (problems.length > 0) {
    for (const problem of problems) console.log(problem)
    return 1
  }
  console.log(
    `ok ${version} keys=${Object.keys(manifest.platforms).length} assets=${release.assets.length} draft=${release.isDraft}`
  )
  return 0
}

process.exitCode = main(process.argv.slice(2))
