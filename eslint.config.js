import js from '@eslint/js';
import prettier from 'eslint-config-prettier';
import globals from 'globals';
import tseslint from 'typescript-eslint';

/** The modules in src/. CLAUDE.md says which thread owns each one. */
const MODULES = [
  'pack',
  'terrain',
  'snap',
  'input',
  'camera',
  'render',
  'ui',
  'save',
  'bricktools',
  'studio',
  'remote',
  'audio',
  'start',
];

const BARE_THREE = {
  regex: '^three($|/(src|build)/)',
  message: "Import three.js only from 'three/webgpu' (see src/core/render.ts).",
};
const FIXTURES = {
  group: ['@fixtures/*', '**/fixtures/**'],
  message: 'Fixture bricks are only for tests and for src/app/dev.ts (GEN-02).',
};
const otherModules = (own) => ({
  regex: `^(\\.\\./)+(${MODULES.filter((name) => name !== own).join('|')})(/|$)`,
  message: 'A module imports only from @core and from its own folder (see CLAUDE.md).',
});
const restrict = (...patterns) => ({
  '@typescript-eslint/no-restricted-imports': ['error', { patterns }],
});

export default tseslint.config(
  { ignores: ['dist', 'coverage', 'node_modules', 'playwright-report', 'test-results', 'data'] },
  js.configs.recommended,
  ...tseslint.configs.recommendedTypeChecked,
  {
    languageOptions: {
      globals: { ...globals.browser, ...globals.worker },
      parserOptions: { projectService: true, tsconfigRootDir: import.meta.dirname },
    },
    rules: {
      '@typescript-eslint/consistent-type-imports': 'error',
      '@typescript-eslint/no-unused-vars': [
        'error',
        { argsIgnorePattern: '^_', varsIgnorePattern: '^_' },
      ],
      ...restrict(BARE_THREE),
    },
  },
  // Module boundaries.
  ...MODULES.flatMap((name) => [
    { files: [`src/${name}/**/*.ts`], rules: restrict(BARE_THREE, FIXTURES, otherModules(name)) },
    { files: [`src/${name}/**/*.test.ts`], rules: restrict(BARE_THREE, otherModules(name)) },
  ]),
  {
    files: ['src/app/**/*.ts'],
    ignores: ['src/app/dev.ts'],
    rules: restrict(BARE_THREE, FIXTURES),
  },
  {
    // src/core has no dependencies at run time. It can use the types of three.js.
    files: ['src/core/**/*.ts'],
    rules: restrict(
      BARE_THREE,
      {
        group: ['three/*'],
        allowTypeImports: true,
        message: 'src/core uses only types of three.js.',
      },
      { group: ['../*', '@fixtures/*'], message: 'src/core imports only from src/core.' },
    ),
  },
  {
    // Build steps and configuration run in Node.js.
    files: ['tools/**', 'scripts/**', 'e2e/**', '*.config.ts'],
    languageOptions: { globals: globals.node },
  },
  {
    files: ['**/*.js', '**/*.mjs'],
    ...tseslint.configs.disableTypeChecked,
    languageOptions: {
      ...tseslint.configs.disableTypeChecked.languageOptions,
      globals: globals.node,
    },
  },
  prettier,
);
