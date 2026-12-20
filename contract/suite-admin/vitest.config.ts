import { defineConfig } from 'vitest/config'

export default defineConfig({
  root: import.meta.dirname,
  test: {
    environment: 'node',
    include: ['*.test.ts'],
    /* One SMTP sink on one port, and accounts whose sessions and links one file's tests share: one file at a time. */
    fileParallelism: false,
    testTimeout: 15_000,
  },
})
