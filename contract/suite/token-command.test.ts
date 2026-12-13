import { execFileSync, spawnSync } from 'node:child_process'
import { describe, expect, it } from 'vitest'
import { bearer, get } from './client.ts'
import { expectJson } from './expect.ts'
import type { Payload } from './seed.ts'

/* The app's `mainstay:token`, run from the repository root, for example
   `php contract/php/artisan.php mainstay:token`. Skipped without it. It writes tokens. */
const [program, ...leading] = (process.env.MAINSTAY_TOKEN_COMMAND ?? '').split(' ').filter(Boolean)
const cwd = new URL('../..', import.meta.url).pathname

const run = (args: string[]) => spawnSync(program!, [...leading, ...args], { cwd, encoding: 'utf8' })

const mint = (email: string, capabilities: string[] = []): string => {
  const output = execFileSync(program!, [...leading, email, 'suite', ...capabilities.map((name) => `--capability=${name}`)], { cwd, encoding: 'utf8' })
  const secret = output.trim().split('\n').at(-1)!.trim()
  expect(secret).toMatch(/^mst_[A-Za-z0-9]{48}$/)
  return secret
}

const internalsOfMemo = async (secret: string): Promise<boolean> => {
  const answer = await get('/entries/memo/1', bearer(secret))
  expectJson(answer, 200)
  return 'secretCode' in (answer.body as Payload)
}

describe.skipIf(!program)('mainstay:token', () => {
  it('prints a secret that reads, and a different one each time', async () => {
    const first = mint('viewer@example.test')
    expect(mint('viewer@example.test')).not.toBe(first)
    expect(await internalsOfMemo(first)).toBe(false)
  })

  it.each([
    ['admin@example.test', ['*'], true],
    ['ADMIN@Example.Test', ['edit_memos', 'edit_memos'], true],
    ['admin@example.test', [], false],
    ['editor@example.test', ['edit_entries'], true],
    ['editor@example.test', ['edit_memos'], true],
    ['granted@example.test', ['edit_memos'], true],
    ['restricted@example.test', ['edit_memos', 'manage_users'], true],
  ])('mints for %s with %j', async (email, capabilities, internal) => {
    expect(await internalsOfMemo(mint(email, capabilities))).toBe(internal)
  })

  it.each([
    ['banner-writer@example.test', ['edit_banner', 'publish_banner'], true],
    ['admin@example.test', ['edit_globals'], true],
    ['banner-writer@example.test', ['publish_banner'], false],
  ])('mints a global\'s own capabilities, named by its handle: %s with %j', async (email, capabilities, internal) => {
    const answer = await get('/types/banner', bearer(mint(email, capabilities)))
    expectJson(answer, 200)
    expect('secret' in ((answer.body as Payload).input as { properties: Payload }).properties).toBe(internal)
  })

  it.each([
    ['an email with no account', ['nobody@example.test', 'suite']],
    ['no name', ['admin@example.test']],
    ['an empty name', ['admin@example.test', '']],
    ['a name of spaces', ['admin@example.test', '   ']],
    ['a name past 255 characters', ['admin@example.test', 'x'.repeat(256)]],
    ['a name past 255 characters before trimming', ['admin@example.test', `${'x'.repeat(255)} `]],
    ['a capability nothing derives', ['admin@example.test', 'suite', '--capability=edit_widgets']],
    ['an empty capability', ['admin@example.test', 'suite', '--capability=']],
    ['a capability the account lacks', ['viewer@example.test', 'suite', '--capability=edit_memos']],
    ['everything, from an account without *', ['editor@example.test', 'suite', '--capability=*']],
    ['everything, from a granted *', ['starred@example.test', 'suite', '--capability=*']],
    ['everything, from an administrator with a denial', ['restricted@example.test', 'suite', '--capability=*']],
    ['an all-types form one type of which is denied', ['restricted@example.test', 'suite', '--capability=edit_entries']],
    ['an all-types form from an account holding one type', ['article-editor@example.test', 'suite', '--capability=edit_entries']],
    ['a global\'s capability by a plural', ['admin@example.test', 'suite', '--capability=edit_banners']],
    ['every global\'s, from an account holding one', ['banner-writer@example.test', 'suite', '--capability=edit_globals']],
    ['a global\'s the account lacks', ['banner-writer@example.test', 'suite', '--capability=publish_vault']],
  ])('refuses %s: a failing exit and no secret', (_name, args) => {
    const result = run(args)
    expect(result.error).toBeUndefined()
    expect(result.status).toBeGreaterThan(0)
    expect(result.stdout + result.stderr).not.toMatch(/mst_[A-Za-z0-9]{48}/)
  })
})
