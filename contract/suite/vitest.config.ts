import { defineConfig } from 'vitest/config'

export default defineConfig({
  root: import.meta.dirname,
  test: {
    environment: 'node',
    include: ['*.test.ts'],
    /* Several files write to `sample` and `scrap`: one at a time, so a file's counts are its own. */
    fileParallelism: false,
    testTimeout: 15_000,
  },
})
