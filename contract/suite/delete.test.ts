import { describe, expect, it } from 'vitest'
import { bearer, get, send, type Answer } from './client.ts'
import { expectJson, expectRefusal, expectUnauthenticated } from './expect.ts'
import { locales, type Payload } from './seed.ts'
import { MINIMAL, admin, as, created, leavesAlone, readings, totalOf } from './write.ts'

const [defaultLocale, otherLocale] = locales as [string, string]

const trash = (handle: string, id: number | string, headers = admin, query = '') => send('DELETE', `/entries/${handle}/${id}${query}`, null, headers)
const patch = (handle: string, id: number, data: Payload, locale?: string) =>
  send('PATCH', `/entries/${handle}/${id}`, JSON.stringify({ data, ...(locale === undefined ? {} : { locale }) }), admin)

/* An entry written in both locales. */
const bilingual = async (handle = 'sample', headers = admin): Promise<Payload> => {
  const entry = await created(handle, handle === 'sample' ? MINIMAL : { title: 'Scrap' }, { headers })
  expectJson(await patch(handle, entry.id as number, { title: 'Hallo' }, otherLocale), 200)
  return entry
}

const expectTrashed = (answer: Answer) => {
  expect(answer.status).toBe(204)
  expect(answer.body).toBeNull()
}

/* Gone from every read: 404 by id in each locale, and listed in none. */
const expectGone = async (handle: string, id: number) => {
  for (const { status } of await readings(handle, id)) expect(status).toBe(404)
  for (const locale of locales) {
    const answer = await get(`/entries/${handle}?locale=${locale}&perPage=100&where=${encodeURIComponent(JSON.stringify({ id }))}`, admin)
    expectJson(answer, 200)
    expect((answer.body as { data: Payload[]; meta: { total: number } }).meta.total).toBe(0)
  }
}

describe('trashing', () => {
  it('answers 204 with no body, and the entry is gone from every locale', async () => {
    const { id } = await bilingual()
    const listed = await Promise.all(locales.map((locale) => totalOf('sample', locale)))
    expectTrashed(await trash('sample', id as number))
    await expectGone('sample', id as number)
    expect(await Promise.all(locales.map((locale) => totalOf('sample', locale)))).toEqual(listed.map((total) => total - 1))
  })

  it('trashes every locale whatever locale the request names', async () => {
    const { id } = await bilingual()
    expectTrashed(await trash('sample', id as number, admin, `?locale=${otherLocale}`))
    await expectGone('sample', id as number)
  })

  it('trashes in a private type', async () => {
    const { id } = await bilingual('scrap')
    expectTrashed(await trash('scrap', id as number))
    await expectGone('scrap', id as number)
  })

  it('answers a second delete with 404', async () => {
    const { id } = await created('sample', MINIMAL)
    expectTrashed(await trash('sample', id as number))
    expectRefusal(await trash('sample', id as number), 404)
  })

  it.each([
    ['in the locale it was written in', defaultLocale, { rank: 1 }],
    ['adding a translation', otherLocale, { title: 'Hallo' }],
  ])('answers an update of a trashed entry %s with 404, bringing nothing back', async (_name, locale, data) => {
    const { id } = await created('sample', MINIMAL)
    expectTrashed(await trash('sample', id as number))
    expectRefusal(await patch('sample', id as number, data, locale), 404)
    await expectGone('sample', id as number)
  })

  it('never gives a trashed entry\'s id to a new one', async () => {
    const { id } = await created('sample', MINIMAL)
    expectTrashed(await trash('sample', id as number))
    const next = await created('sample', MINIMAL)
    expect(next.id).not.toBe(id)
    await expectGone('sample', id as number)
  })
})

describe('who may trash', () => {
  it.each(['sample', 'scrap'])('refuses nobody on %s with 401', async (handle) => {
    const { id } = await bilingual(handle)
    expectUnauthenticated(await leavesAlone(handle, id as number, () => trash(handle, id as number, {})))
  })

  it.each(['sample', 'nope'])('refuses a token that is not stored on %s with 401, before the type is looked up', async (handle) => {
    const { id } = await bilingual()
    expectUnauthenticated(await leavesAlone('sample', id as number, () => trash(handle, id as number, bearer('mst_nope'))))
  })

  it.each([
    ['anyone\'s, holding every capability', 'writer', 'admin'],
    ['anyone\'s, as an editor', 'writer', 'editor'],
    ['its own, holding no delete_others', 'writer', 'writer'],
    ['its own, holding delete and no edit', 'writer', 'writer_delete_only'],
    ['anyone\'s, through a token with every verb but edit', 'writer', 'admin_other_verbs'],
    ['anyone\'s, on an account denied edit and not delete', 'writer', 'locked'],
    ['its account\'s own, through a token without delete_others', 'admin', 'admin_samples'],
  ])('lets a caller trash %s', async (_name, creator, trasher) => {
    const { id } = await bilingual('sample', as(creator))
    expectTrashed(await trash('sample', id as number, as(trasher)))
    await expectGone('sample', id as number)
  })

  it.each([
    ['a token with no capability', 'admin', 'admin_reader', 'sample'],
    ['a token with edit only', 'admin', 'admin_entries', 'sample'],
    ['an account with no capability', 'admin', 'viewer', 'sample'],
    ['a token with edit and publish, on its own entry', 'writer', 'writer_unpublished', 'sample'],
    ['an account without delete_others, on another account\'s entry', 'admin', 'writer', 'sample'],
    ['a token without delete_others, on another account\'s entry', 'writer', 'admin_samples', 'sample'],
    ['an account holding another type only', 'admin', 'writer', 'scrap'],
  ])('refuses %s with 403', async (_name, creator, trasher, handle) => {
    const { id } = await bilingual(handle, as(creator))
    const answer = await leavesAlone(handle, id as number, () => trash(handle, id as number, as(trasher)))
    expectRefusal(answer, 403)
    expect(answer.wwwAuthenticate).toBeNull()
  })
})

describe('which entry', () => {
  const NO_SUCH_ID = '9223372036854775807'

  it.each([
    ['an id no entry has', NO_SUCH_ID],
    ['the id 0', '0'],
  ])('answers %s with 404, to a token with no capability too', async (_name, id) => {
    expectRefusal(await trash('sample', id), 404)
    expectRefusal(await trash('sample', id, as('viewer')), 404)
  })

  it('answers nobody 404 for an id a public type has not, and 401 on a private type', async () => {
    expectRefusal(await trash('sample', NO_SUCH_ID, {}), 404)
    expectUnauthenticated(await trash('scrap', NO_SUCH_ID, {}))
  })

  it('tells a token that a type is not there with 404, and refuses nobody with 401 as on a private type', async () => {
    expectRefusal(await trash('nope', 1, admin), 404)
    expectUnauthenticated(await trash('nope', 1, {}))
  })

  it.each(['abc', '-1', '1.5', '1e2', '%2B1'])('answers the id %s with 404', async (id) => {
    expectRefusal(await trash('sample', id), 404, { messageIsWorded: false })
  })
})

describe('concurrent writes of one entry', () => {
  it('trashes it, however many requests trash it at a time', async () => {
    const { id } = await bilingual()
    const answers = await Promise.all(Array.from({ length: 6 }, () => trash('sample', id as number)))
    expect(answers.some(({ status }) => status === 204)).toBe(true)
    for (const answer of answers.filter(({ status }) => status !== 204)) expectRefusal(answer, 404)
    await expectGone('sample', id as number)
  })

  it('leaves it trashed when updates race the delete', async () => {
    const { id } = await bilingual()
    const answers = await Promise.all([
      ...[1, 2, 3].map((rank) => patch('sample', id as number, { rank })),
      trash('sample', id as number),
      ...[4, 5, 6].map((rank) => patch('sample', id as number, { rank })),
    ])
    expectTrashed(answers[3]!)
    for (const answer of answers.filter((_answer, index) => index !== 3)) expect([200, 404]).toContain(answer.status)
    await expectGone('sample', id as number)
  })
})
