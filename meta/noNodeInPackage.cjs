#!/usr/bin/env node
/**
 * Release package check (Phase 99, RET-02/RET-03): the package users get holds
 * no Node runtime and no sidecar.
 *
 *   node meta/noNodeInPackage.cjs --tree <dir>... --min-files <n> [--control <file>]
 *
 * Each `--tree` is an unpacked package. Every file in it is checked by name and
 * by content; symbolic links are never followed (a dmg links to /Applications).
 *
 * The check must not pass by looking at nothing: each tree needs at least
 * `--min-files` regular files, and the control, a real Node program (default:
 * the running one), must show every needle.
 *
 * Output is counts, sizes and paths only, never bytes read from a program.
 *
 * Exit codes: 0 clean and proven; 1 Node or the sidecar was found; 2 nothing
 * was proven (bad usage, unreadable tree or file, too few files, or a control
 * without every needle).
 */

'use strict'

const fs = require('node:fs')
const path = require('node:path')

// Joined from parts so this script's own text never matches when it is itself
// scanned. The sidecar's own name and ready line are not needles: the v0.15.6
// shell holds both, so they prove nothing about a Node runtime.
const NEEDLES = [
  // The fuse of a Node single-executable application.
  ['NODE', 'SEA', 'FUSE', 'fce680ab2cc467b6e072b8b5df1996b2'].join('_'),
  // The native addon registration symbol.
  ['node', 'module', 'register'].join('_'),
  // The release URL every Node build carries.
  ['https://nodejs.org', 'download', 'release', ''].join('/')
]

// Matched against the lower-cased name of every entry that is not a directory.
const NAMES = [
  ['gamelib-sidecar*', (name) => name.startsWith('gamelib-sidecar')],
  ['node', (name) => name === 'node'],
  ['node.exe', (name) => name === 'node.exe'],
  ['*.node', (name) => name.endsWith('.node')],
  ['libnode*', (name) => name.startsWith('libnode')]
]

const USAGE =
  'usage: node meta/noNodeInPackage.cjs --tree <dir>... --min-files <n> [--control <file>]'

function parseArgs(argv) {
  const args = { tree: [], 'min-files': [], control: [] }
  let flag = null
  for (const arg of argv) {
    if (arg.startsWith('--')) {
      flag = arg.slice(2)
      if (!Object.hasOwn(args, flag)) return null
    } else if (flag === null) {
      return null
    } else {
      args[flag].push(arg)
    }
  }
  const [minimum] = args['min-files']
  if (args.tree.length === 0 || args['min-files'].length !== 1) return null
  if (!/^[1-9][0-9]*$/.test(minimum) || args.control.length > 1) return null
  if (argv.includes('--control') && args.control.length !== 1) return null
  return {
    trees: args.tree,
    minFiles: Number(minimum),
    control: args.control[0] ?? runningNode()
  }
}

/** A shared build of Node is a launcher of a few KB; its program is libnode. */
function runningNode() {
  // Only the library list is read: the rest of the report holds the environment.
  const libnode = process.report
    .getReport()
    .sharedObjects.find((file) => path.basename(file).startsWith('libnode'))
  return libnode ?? process.execPath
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

/** True when the control is a readable program that shows every needle. */
function provesNeedles(file) {
  let bytes
  try {
    bytes = fs.readFileSync(file)
  } catch (error) {
    console.error(
      `nothing proven: cannot read the control ${file}: ${error.code}`
    )
    return false
  }
  const missing = NEEDLES.filter(
    (needle) => countOccurrences(bytes, needle) === 0
  )
  for (const needle of missing) {
    console.error(`nothing proven: the control ${file} does not hold ${needle}`)
  }
  return missing.length === 0
}

/** Walks one tree without following links, adding to `totals`. */
function inspectTree(tree, totals) {
  const unreadable = (target, error) => {
    console.error(`nothing proven: cannot read ${target}: ${error.code}`)
    totals.unproven = true
  }

  const inspectFile = (file) => {
    let bytes
    try {
      bytes = fs.readFileSync(file)
    } catch (error) {
      unreadable(file, error)
      return
    }
    totals.files += 1
    totals.bytes += bytes.length
    for (const needle of NEEDLES) {
      const count = countOccurrences(bytes, needle)
      if (count === 0) continue
      console.log(`FOUND needle=${needle} count=${count} file=${file}`)
      totals.findings += 1
    }
  }

  const walk = (directory) => {
    let names
    try {
      names = fs.readdirSync(directory)
    } catch (error) {
      unreadable(directory, error)
      return
    }
    for (const name of names.sort()) {
      const entry = path.join(directory, name)
      let stats
      try {
        stats = fs.lstatSync(entry)
      } catch (error) {
        unreadable(entry, error)
        continue
      }
      if (stats.isDirectory()) {
        walk(entry)
        continue
      }
      const lower = name.toLowerCase()
      for (const [pattern, matches] of NAMES) {
        if (!matches(lower)) continue
        console.log(`FOUND name=${pattern} file=${entry}`)
        totals.findings += 1
      }
      if (stats.isFile()) inspectFile(entry)
    }
  }

  walk(tree)
}

function main(argv) {
  const args = parseArgs(argv)
  if (!args) {
    console.error(USAGE)
    return 2
  }

  const totals = { files: 0, bytes: 0, findings: 0, unproven: false }
  if (!provesNeedles(args.control)) totals.unproven = true

  for (const tree of args.trees) {
    const before = totals.files
    inspectTree(tree, totals)
    const files = totals.files - before
    // Per tree, so a full tree cannot cover for one that was never unpacked.
    if (files < args.minFiles) {
      console.error(
        `nothing proven: tree ${tree} holds ${files} files, fewer than ${args.minFiles}`
      )
      totals.unproven = true
    }
  }

  // Something found is a failure whatever else went wrong.
  const status = totals.findings > 0 ? 1 : totals.unproven ? 2 : 0
  const result = ['clean', 'found', 'nothing-proven'][status]
  console.log(
    `inspected files=${totals.files} bytes=${totals.bytes} findings=${totals.findings} result=${result}`
  )
  return status
}

process.exitCode = main(process.argv.slice(2))
