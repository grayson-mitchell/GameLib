// @ts-check

import eslint from '@eslint/js'
import tseslint from 'typescript-eslint'
import react from 'eslint-plugin-react'
import reactHooks from 'eslint-plugin-react-hooks'
import prettier from 'eslint-config-prettier'
import { importX } from 'eslint-plugin-import-x'
import runnerLiteral from './meta/runnerLiteralSelectors.cjs'

// Used by the base block. A later `no-restricted-imports` block would REPLACE
// these options (66.2 probe A3), so a scoped block must spread this array.
const RESTRICTED_PATHS = [
  {
    name: 'electron',
    importNames: ['ipcMain', 'ipcRenderer'],
    message: 'Use the helper functions declared in preload/ipc instead.'
  }
]

export default tseslint.config(
  eslint.configs.recommended,
  tseslint.configs.recommendedTypeChecked,
  importX.flatConfigs.recommended,
  importX.flatConfigs.typescript,
  react.configs.flat.recommended,
  react.configs.flat['jsx-runtime'],
  reactHooks.configs['recommended-latest'],
  prettier,
  {
    files: ['**/*.ts', '**/*.tsx'],
    rules: {
      // React hooks rules
      'react-hooks/rules-of-hooks': 'warn',

      // Honor the leading-underscore convention for intentionally-unused
      // bindings (e.g. positional params required by an interface signature
      // that a given implementation doesn't use). Matches TS noUnusedParameters.
      '@typescript-eslint/no-unused-vars': [
        'error',
        {
          argsIgnorePattern: '^_',
          varsIgnorePattern: '^_',
          caughtErrorsIgnorePattern: '^_'
        }
      ],

      // FIXME: All of these rules should be errors instead
      '@typescript-eslint/no-base-to-string': 'warn',
      '@typescript-eslint/no-floating-promises': 'warn',
      '@typescript-eslint/no-for-in-array': 'warn',
      '@typescript-eslint/no-unsafe-argument': 'warn',
      '@typescript-eslint/no-unsafe-assignment': 'warn',
      '@typescript-eslint/no-unsafe-call': 'warn',
      '@typescript-eslint/no-unsafe-member-access': 'warn',
      '@typescript-eslint/no-unsafe-return': 'warn',
      '@typescript-eslint/require-await': 'warn',
      '@typescript-eslint/restrict-template-expressions': 'warn',

      'react/no-unknown-property': [
        'error',
        { ignore: ['partition', 'allowpopups', 'useragent', 'preload'] }
      ],
      '@typescript-eslint/no-misused-promises': [
        'error',
        { checksVoidReturn: false }
      ],
      '@typescript-eslint/unbound-method': 'error',
      'no-restricted-imports': [
        'error',
        {
          paths: RESTRICTED_PATHS
        }
      ]
    },

    languageOptions: {
      parserOptions: {
        project: './tsconfig.eslint.json',
        tsconfigRootDir: import.meta.dirname
      }
    },
    settings: {
      react: {
        version: 'detect'
      }
    }
  },
  {
    files: ['**/__tests__/**/*.ts', '**/__mocks__/**/*.ts'],
    rules: {
      '@typescript-eslint/no-explicit-any': 'off',
      // This block already sanctions `any` in tests above. The five
      // `no-unsafe-*` rules fire precisely on dereferencing/assigning/
      // returning/passing an `any` — so once `any` itself is permitted here,
      // those rules are unactionable warnings against a construct this same
      // policy allows. They remain `warn` in production, where the debt is
      // real.
      '@typescript-eslint/no-unsafe-argument': 'off',
      '@typescript-eslint/no-unsafe-assignment': 'off',
      '@typescript-eslint/no-unsafe-call': 'off',
      '@typescript-eslint/no-unsafe-member-access': 'off',
      '@typescript-eslint/no-unsafe-return': 'off',
      '@typescript-eslint/unbound-method': 'warn'
    }
  },
  {
    // Phase 62 D-13/D-14/D-15: comparing a runner/store value against a store
    // literal is banned in frontend code. The identity/capability home is
    // `src/common/storeCapabilities.ts`. The selector set has one
    // source, meta/runnerLiteralSelectors.cjs.
    files: [...runnerLiteral.SCOPE_FILES.frontend],
    ignores: [...runnerLiteral.SCOPE_IGNORES],
    rules: {
      'no-restricted-syntax': ['error', ...runnerLiteral.SELECTORS]
    }
  },
  {
    // `.planning/` holds planning artifacts and one-off live-sitting harnesses,
    // not product code. A .ts harness there is outside tsconfig.eslint.json, so
    // the production scope would report it as a parsing ERROR and turn
    // `pnpm lint` (and the pre-push hook) red.
    ignores: [
      'build/',
      '.planning/',
      '.claude/',
      '**/*.js',
      '**/*.cjs',
      '**/*.mjs'
    ]
  }
)
