#!/usr/bin/env node
/* eslint-disable */
/**
 * 97.3 importer-closure census (a heuristic; tsc, knip and the schedule tests are the judges).
 *
 * Usage: node 97.3-importer-closure.cjs <seeds.json> [scopeRegex] [edit.json]
 *   seeds.json  JSON array of repo-relative files that are being deleted
 *   scopeRegex  only files matching it may join the closure (default: storeManagers/steam|backend/)
 *   edit.json   JSON array of repo-relative files that STAY and drop their imports of deleted files
 * Env: KEEP='[".."]' files never deleted (D-14); DOUT=<file> also writes the report there.
 *
 * Prints: DELETE (non-test closure), TESTS (test, rig, recorder files importing a deleted file), BLOCKED (files whose
 * every other importer is a deleted/edit file except one or more live importers, listed).
 * Sees static specifiers, import(), require(), jest.mock/requireActual; not string-built paths.
 */
const fs = require('fs')
const path = require('path')
const { execSync } = require('child_process')
const root = execSync('git rev-parse --show-toplevel').toString().trim()
const [seedsFile, scopeArg, editFile] = process.argv.slice(2)
if (!seedsFile) {
  console.error('usage: node 97.3-importer-closure.cjs <seeds.json> [scopeRegex] [edit.json]')
  process.exit(2)
}
const seeds = JSON.parse(fs.readFileSync(seedsFile, 'utf8'))
const edit = new Set(editFile ? JSON.parse(fs.readFileSync(editFile, 'utf8')) : [])
const keep = new Set(JSON.parse(process.env.KEEP || '[]'))
const scope = new RegExp(scopeArg || 'storeManagers/steam|backend/')
const files = execSync('git ls-files src meta', { cwd: root, maxBuffer: 1 << 26 })
  .toString().split('\n')
  .filter((f) => /\.(tsx?|cjs|mjs|js)$/.test(f))
const exts = ['', '.ts', '.tsx', '.js', '.cjs', '.mjs', '/index.ts', '/index.tsx', '/index.js']
const fileSet = new Set(files)
const aliasRoots = ['src/', 'src/']
function resolve(from, spec) {
  let base
  if (spec.startsWith('.')) base = path.posix.normalize(path.posix.join(path.posix.dirname(from), spec))
  else if (/^(backend|common|frontend|meta)\//.test(spec)) base = 'src/' + spec
  else return null
  for (const e of exts) if (fileSet.has(base + e)) return base + e
  return null
}
const re = /(?:from\s*|import\s*\(\s*|require\s*\(\s*|jest\.(?:mock|requireActual|requireMock|doMock|unmock)\s*\(\s*|import\s+)['"]([^'"\n]+)['"]/g
const importers = new Map() // target -> Set(importer)
for (const f of files) {
  const src = fs.readFileSync(path.join(root, f), 'utf8')
  let m
  while ((m = re.exec(src))) {
    const t = resolve(f, m[1])
    if (!t || t === f) continue
    if (!importers.has(t)) importers.set(t, new Set())
    importers.get(t).add(f)
  }
}
const isTest = (f) => /(__tests__|\.test\.|\.oracle\.|testUtils\/|\/oracle\/|\.spec\.)/.test(f)
const del = new Set(seeds)
let grew = true
while (grew) {
  grew = false
  for (const [t, imps] of importers) {
    if (del.has(t) || keep.has(t) || edit.has(t) || isTest(t) || !scope.test(t)) continue
    const live = [...imps].filter((i) => !isTest(i) && !del.has(i) && !edit.has(i))
    const fromDeleted = [...imps].some((i) => del.has(i))
    if (fromDeleted && live.length === 0) {
      del.add(t)
      grew = true
    }
  }
}
const out = []
out.push('DELETE (' + del.size + ')')
for (const f of [...del].sort()) out.push('  ' + f + '   <= ' + [...(importers.get(f) || [])].filter((i) => del.has(i) || edit.has(i)).sort().join(','))
const tests = new Set()
for (const d of del) for (const i of importers.get(d) || []) if (isTest(i) && !del.has(i)) tests.add(i)
// A test that imports a deleted file is deleted with it only when it is a pure test of it; the executor decides.
out.push('TESTS importing a deleted file (' + tests.size + ')')
for (const f of [...tests].sort()) out.push('  ' + f + '   -> ' + [...del].filter((d) => (importers.get(d) || new Set()).has(f)).sort().join(','))
out.push('BLOCKED (reached from a deleted file, kept by a live importer)')
for (const [t, imps] of [...importers].sort()) {
  if (del.has(t) || isTest(t) || !scope.test(t)) continue
  if (![...imps].some((i) => del.has(i))) continue
  const live = [...imps].filter((i) => !isTest(i) && !del.has(i) && !edit.has(i))
  if (live.length) out.push('  ' + t + '   <= ' + live.sort().join(','))
}
const text = out.join('\n')
console.log(text)
if (process.env.DOUT) fs.writeFileSync(process.env.DOUT, text + '\n')
