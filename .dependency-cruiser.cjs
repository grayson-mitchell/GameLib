'use strict'

// Phase 62 import-graph rules (D-13, D-14).
//
// Every rule runs at severity 'error' with a zero count; there is no baseline file and
// `pnpm boundaries` runs without `--ignore-known` (D-15).
//
// 98.5-11 (2026-12-22): the rules about store managers, the launcher, the steam library and depot
// subtrees and the process runner went with those trees when the sidecar backend was deleted
// (meta/__tests__/sidecarBackendAbsent.test.ts keeps them deleted). One rule is left.

module.exports = {
  forbidden: [
    {
      // 66 D-13 / 66.2 C-05: what is left of src/backend imports no child_process. Static
      // imports, require() and import() with literal specifiers are seen here;
      // computed specifiers and process.getBuiltinModule are covered by the AST
      // census in meta/backendDiCeilings.cjs.
      name: 'no-child-process-in-backend',
      severity: 'error',
      comment:
        'No src/backend file may import child_process (66 D-13, 66.2 C-05).',
      from: {
        path: '^src/backend/',
        pathNot: [
          '/__tests__/',
          '/__mocks__/',
          // src/backend/testUtils is NOT exempt: meta scripts and tests value-import
          // testUtils/fakeHomeProfile, so it ships (66.2 WR-02).
          '^src/backend/jest\\.'
        ]
      },
      // A core module resolves to its bare name. An installed npm package
      // resolves to node_modules/<pkg>/..., so the bare-name anchor alone never
      // matched execa or cross-spawn (66.2 WR-01). The bare-name arm stays for
      // packages that are not installed (couldNotResolve keeps the specifier).
      to: {
        path: '^(node:)?child_process$|^(execa|cross-spawn|shelljs|node-pty)($|/)|(^|/)node_modules/(execa|cross-spawn|shelljs|node-pty)/'
      }
    }
  ],
  options: {
    tsConfig: { fileName: 'tsconfig.json' },
    tsPreCompilationDeps: true,
    doNotFollow: { path: 'node_modules' }
  }
}
