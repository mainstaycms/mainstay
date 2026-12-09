import { describe, expect, it } from 'vitest'
import { bearer, get, send, type Answer } from './client.ts'
import { expectJson, expectRefusal, expectUnauthenticated } from './expect.ts'
import { locales, withoutIgnoredKeys, type Json, type Payload } from './seed.ts'
import { MINIMAL, MOMENT, admin, as, created, expectInvalid, expectUnprocessable, jsonOf, leavesAlone, nextSecond, totalOf, written } from './write.ts'

const [defaultLocale, otherLocale] = locales as [string, string]

const update = (handle: string, id: number | string, body: Json | string, headers = admin, contentType?: string | null) =>
  send('PATCH', `/entries/${handle}/${id}`, typeof body === 'string' ? body : JSON.stringify(body), headers, contentType)

/* Every field of `sample` given a value, so a test sees which ones an update leaves. */
const FULL = {
  ...MINIMAL, caption: 'Caption', notes: 'Notes', motto: 'Motto', rank: 4, score: 2.5, weight: 3, active: true, checked: false,
  day: '2026-03-05', at: '2026-02-01T08:30:00Z', size: 'l', tone: 'cool', secret: 'hidden', tier: 7,
}

const sample = (data: Payload = FULL, options = {}) => created('sample', data, options)

/* The 200, which is the entry as a reader who sees its internal fields reads it in the locale written:
   `before` with `fields` over it, and a later or equal `updatedAt`. */
const expectUpdated = async (answer: Answer, before: Payload, fields: Payload, locale = defaultLocale): Promise<Payload> => {
  expectJson(answer, 200)
  expect(answer.wwwAuthenticate).toBeNull()
  const body = withoutIgnoredKeys(answer.body) as Payload
  expect(body.updatedAt).toMatch(MOMENT)
  expect(body).toEqual({ ...before, locale, updatedAt: body.updatedAt, ...fields })
  expect(Date.parse(body.updatedAt as string)).toBeGreaterThanOrEqual(Date.parse(before.updatedAt as string))
  const read = await get(`/entries/${before.type}/${before.id}?locale=${locale}`, admin)
  expectJson(read, 200)
  expect(withoutIgnoredKeys(read.body)).toEqual(body)
  return body
}

const updated = async (before: Payload, data: Payload, fields: Payload, locale?: string) =>
  expectUpdated(await update('sample', before.id as number, { data, ...(locale === undefined ? {} : { locale }) }), before, fields, locale)

/* The read of `sample` entry `id` in `locale`, which must be there. */
const readOf = async (id: number, locale: string): Promise<Payload> => {
  const answer = await get(`/entries/sample/${id}?locale=${locale}`, admin)
  expectJson(answer, 200)
  return withoutIgnoredKeys(answer.body) as Payload
}

describe('what an update changes', () => {
  it('changes the fields given and keeps every other', async () => {
    const before = await sample()
    await updated(before, { rank: 5, caption: 'New' }, { rank: 5, caption: 'New' })
  })

  it('keeps a value with a default that is left out', async () => {
    const before = await sample({ ...MINIMAL, size: 'l', weight: 7, tone: 'cool', tier: 9 })
    await updated(before, { rank: 1 }, { rank: 1 })
  })

  it('changes nothing given no field', async () => {
    const before = await sample()
    await updated(before, {}, {})
  })

  it.each([
    ['an optional field given null is null', { caption: null, notes: null, rank: null, score: null, checked: null, day: null, at: null, secret: null }],
    ['a default does not come back for null', { motto: null, tone: null }],
    ['a blank optional string is null', { caption: ' ', notes: '\n\r\n', motto: '', tone: '\t' }],
  ])('takes it that %s', async (_name, data) => {
    const before = await sample()
    await updated(before, data, Object.fromEntries(Object.keys(data).map((key) => [key, null])))
  })

  it('takes it that a required boolean given null is false', async () => {
    const before = await sample()
    await updated(before, { active: null }, { active: false })
  })

  it('strips whitespace from the ends of every string', async () => {
    const before = await sample()
    await updated(before, { title: '  Padded \t', code: ' x ', notes: '\n first\n\nlast \n', size: ' s ' }, { title: 'Padded', code: 'x', notes: 'first\n\nlast', size: 's' })
  })

  it('writes internal fields like the rest, which nobody still does not see', async () => {
    const before = await sample()
    const after = await updated(before, { secret: 'new', tier: 1 }, { secret: 'new', tier: 1 })
    const read = await get(`/entries/sample/${before.id}`)
    expectJson(read, 200)
    const { secret: _secret, tier: _tier, ...visible } = after
    expect(withoutIgnoredKeys(read.body)).toEqual(visible)
  })

  it('writes a private type', async () => {
    const before = await created('scrap', { title: 'Scrap', text: 'Old' })
    await expectUpdated(await update('scrap', before.id as number, { data: { text: 'New' } }), before, { text: 'New' })
  })

  it('changes the shared fields in every locale and the localized ones in the locale written only', async () => {
    const before = await sample()
    const dutch = await updated(before, { title: 'Hallo', caption: 'Bijschrift' }, { title: 'Hallo', caption: 'Bijschrift', notes: null, motto: 'hello', day: null }, otherLocale)
    const english = await updated({ ...before, updatedAt: dutch.updatedAt }, { caption: 'English', rank: 9 }, { caption: 'English', rank: 9 })
    expect(await readOf(before.id as number, otherLocale)).toEqual({ ...dutch, rank: 9, updatedAt: english.updatedAt })
  })

  it('sets updatedAt to the time of the write in every locale, and keeps id and createdAt', async () => {
    const before = await sample()
    await update('sample', before.id as number, { data: { title: 'Hallo' }, locale: otherLocale })
    await nextSecond()
    const after = await updated({ ...before, updatedAt: (await readOf(before.id as number, defaultLocale)).updatedAt }, {}, {})
    expect(Date.parse(after.updatedAt as string)).toBeGreaterThan(Date.parse(before.updatedAt as string))
    expect(Math.abs(Date.parse(after.updatedAt as string) - Date.now())).toBeLessThan(5 * 60 * 1000)
    expect((await readOf(before.id as number, otherLocale)).updatedAt).toBe(after.updatedAt)
  })

  it('leaves updatedAt alone when it refuses', async () => {
    const before = await sample()
    await nextSecond()
    expectInvalid(await leavesAlone('sample', before.id as number, () => update('sample', before.id as number, { data: { quantity: 0 } })), ['quantity'])
  })
})

describe('values', () => {
  it.each([
    ['text at its declared max', { code: '12345678' }, { code: '12345678' }],
    ['a whole number written with a point', { quantity: written('5.0') }, { quantity: 5 }],
    ['a double, kept to its last digit', { score: 0.30000000000000004 }, { score: 0.30000000000000004 }],
    ['a date-time on a date field, which keeps the date written', { day: '2026-03-05T23:30:00-05:00' }, { day: '2026-03-05' }],
    ['a moment with an offset, stored as the instant', { at: '2026-02-01T23:30:00-05:00' }, { at: '2026-02-02T04:30:00Z' }],
    ['a date on a moment field, midnight UTC', { at: '2026-02-01' }, { at: '2026-02-01T00:00:00Z' }],
    ['true and false', { active: false, checked: true }, { active: false, checked: true }],
    ['an option', { size: 's', tone: 'warm' }, { size: 's', tone: 'warm' }],
  ])('takes %s', async (_name, data, fields) => {
    const before = await sample()
    await expectUpdated(await update('sample', before.id as number, `{"data":${jsonOf(data)}}`), before, fields)
  })

  it.each([
    ['title', null], ['title', '  '], ['title', 5], ['code', null], ['code', '123456789'],
    ['quantity', null], ['quantity', 11], ['quantity', written('5.5')], ['quantity', 'five'],
    ['weight', null], ['score', 99.6], ['score', 'abc'], ['active', 'yes'], ['active', 'true'],
    ['day', '2026-02-30'], ['day', 'soon'], ['at', 'not a moment'], ['at', '2026-02-01T08:30:00+25:00'],
    ['size', null], ['size', 'S'], ['tone', 'hot'], ['tier', null], ['caption', ['a']],
  ])('refuses %s given %j with 422, changing nothing', async (field, value) => {
    const before = await sample()
    expectInvalid(await leavesAlone('sample', before.id as number, () => update('sample', before.id as number, `{"data":${jsonOf({ [field]: value })}}`)), [field])
  })

  it('names every field at fault and only those, and writes none of the others given', async () => {
    const before = await sample()
    const data = { caption: 'fine', rank: 3, code: '123456789', size: 'S', title: '' }
    expectInvalid(await leavesAlone('sample', before.id as number, () => update('sample', before.id as number, { data })), ['code', 'size', 'title'])
  })
})

describe('keys and body', () => {
  it.each(['bogus', 'Title', 'id', 'type', 'locale', 'uri', 'createdAt', 'updatedAt', 'created_at'])('refuses the key %s, which no field has, with 422', async (key) => {
    const before = await sample()
    expectRefusal(await leavesAlone('sample', before.id as number, () => update('sample', before.id as number, { data: { rank: 1, [key]: 'x' } })), 422)
  })

  it('refuses a key of another type', async () => {
    const before = await created('scrap', { title: 'Scrap' })
    expectRefusal(await leavesAlone('scrap', before.id as number, () => update('scrap', before.id as number, { data: { code: 'c' } })), 422)
  })

  it('refuses an unknown key before it judges a value', async () => {
    const before = await sample()
    expectRefusal(await leavesAlone('sample', before.id as number, () => update('sample', before.id as number, { data: { bogus: 1, quantity: 'many' } })), 422)
  })

  it.each([
    ['not JSON', '{not json'],
    ['empty', ''],
    ['an array', '[{"data":{"rank":1}}]'],
    ['an object without data', '{"locale":"en"}'],
    ['data that is null', '{"data":null}'],
    ['data that is a string', '{"data":"rank"}'],
    ['data that is a list', '{"data":[{"rank":1}]}'],
  ])('refuses a body that is %s with 422', async (_name, body) => {
    const before = await sample()
    expectUnprocessable(await leavesAlone('sample', before.id as number, () => update('sample', before.id as number, body)))
  })

  it.each([
    ['text/plain', 'text/plain'],
    ['no content type', null],
  ])('refuses JSON sent as %s with 422', async (_name, contentType) => {
    const before = await sample()
    expectUnprocessable(await leavesAlone('sample', before.id as number, () => update('sample', before.id as number, { data: { rank: 1 } }, admin, contentType)))
  })

  it.each(['de', 'NL', 'nl-NL', '*', 5, true])('refuses the locale %j with 422', async (locale) => {
    const before = await sample()
    expectRefusal(await leavesAlone('sample', before.id as number, () => update('sample', before.id as number, { data: { rank: 1 }, locale })), 422)
  })
})

describe('adding a translation', () => {
  it('adds the locale named where the entry is not written in it', async () => {
    const before = await sample()
    const listed = await totalOf('sample', otherLocale)
    const dutch = await updated(before, { title: 'Hallo', caption: 'Bijschrift', rank: 6 }, { title: 'Hallo', caption: 'Bijschrift', notes: null, motto: 'hello', day: null, rank: 6 }, otherLocale)
    expect(await totalOf('sample', otherLocale)).toBe(listed + 1)
    expect(await readOf(before.id as number, defaultLocale)).toEqual({ ...before, rank: 6, updatedAt: dutch.updatedAt })
  })

  it('adds the default locale to an entry written in another only', async () => {
    const before = await sample(FULL, { locale: otherLocale })
    await updated(before, { title: 'English' }, { title: 'English', caption: null, notes: null, motto: 'hello', day: null }, defaultLocale)
  })

  it('takes the locale padded with spaces', async () => {
    const before = await sample()
    await expectUpdated(await update('sample', before.id as number, { data: { title: 'Hallo' }, locale: ` ${otherLocale} ` }), before, { title: 'Hallo', caption: null, notes: null, motto: 'hello', day: null }, otherLocale)
  })

  it.each([
    ['with no title', { caption: 'Bijschrift' }, ['title']],
    ['with a blank title', { title: ' ' }, ['title']],
    ['with a bad value', { title: 'Hallo', day: '2026-02-30', rank: 0.5 }, ['day', 'rank']],
  ])('refuses one %s with 422, adding nothing', async (_name, data, fields) => {
    const before = await sample()
    expectInvalid(await leavesAlone('sample', before.id as number, () => update('sample', before.id as number, { data, locale: otherLocale })), fields)
  })

  it.each([
    ['absent', {}],
    ['null', { locale: null }],
    ['empty', { locale: '' }],
  ])('adds none where the locale is %s, and the entry is not in the default locale: 404', async (_name, locale) => {
    const before = await sample(FULL, { locale: otherLocale })
    expectRefusal(await leavesAlone('sample', before.id as number, () => update('sample', before.id as number, { data: { title: 'English' }, ...locale })), 404)
  })

  it('updates a translation that is there when its locale is named, needing no title', async () => {
    const before = await sample()
    await updated(before, { caption: 'Named' }, { caption: 'Named' }, defaultLocale)
  })
})

describe('who may update', () => {
  it.each(['sample', 'scrap'])('refuses nobody on %s with 401, whatever the body', async (handle) => {
    const before = await created(handle, handle === 'sample' ? FULL : { title: 'Kept' })
    for (const body of [{ data: { title: 'Changed' } }, '{not json']) {
      expectUnauthenticated(await leavesAlone(handle, before.id as number, () => update(handle, before.id as number, body, {})))
    }
  })

  it.each(['sample', 'nope'])('refuses a token that is not stored on %s with 401, before the type is looked up', async (handle) => {
    const before = await sample()
    expectUnauthenticated(await leavesAlone('sample', before.id as number, () => update(handle, before.id as number, { data: { rank: 1 } }, bearer('mst_nope'))))
  })

  it.each([
    ['anyone\'s, holding every capability', 'writer', 'admin'],
    ['anyone\'s, as an editor', 'writer', 'editor'],
    ['its own, holding no edit_others', 'writer', 'writer'],
    ['its account\'s own, through a token without edit_others', 'admin', 'admin_samples'],
  ])('lets a caller update %s', async (_name, creator, updater) => {
    const before = await sample(FULL, { headers: as(creator) })
    await expectUpdated(await update('sample', before.id as number, { data: { rank: 8 } }, as(updater)), before, { rank: 8 })
  })

  it.each([
    ['a token with no capability', 'admin', 'admin_reader', 'sample'],
    ['a token with edit and nothing else', 'admin', 'admin_entries', 'sample'],
    ['a token with every verb but edit', 'admin', 'admin_other_verbs', 'sample'],
    ['an account denied edit', 'admin', 'locked', 'sample'],
    ['an account with no capability', 'admin', 'viewer', 'sample'],
    ['a token with edit and not publish, on its own entry', 'writer', 'writer_edit_only', 'sample'],
    ['a token with edit and publish and not edit_published, on its own entry', 'writer', 'writer_unpublished', 'sample'],
    ['a token with delete only, on its own entry', 'writer', 'writer_delete_only', 'sample'],
    ['an account without edit_others, on another account\'s entry', 'admin', 'writer', 'sample'],
    ['a token without edit_others, on another account\'s entry', 'writer', 'admin_samples', 'sample'],
    ['an account holding another type only', 'admin', 'writer', 'scrap'],
  ])('refuses %s with 403', async (_name, creator, updater, handle) => {
    const before = await created(handle, handle === 'sample' ? FULL : { title: 'Kept' }, { headers: as(creator) })
    const answer = await leavesAlone(handle, before.id as number, () => update(handle, before.id as number, { data: { title: 'Changed' } }, as(updater)))
    expectRefusal(answer, 403)
    expect(answer.wwwAuthenticate).toBeNull()
  })

  it.each([
    ['a key no field has', { data: { bogus: 1 } }],
    ['a value of the wrong type', { data: { quantity: 'many' } }],
    ['a body that is not JSON', '{not json'],
  ])('refuses a caller without the capabilities with 403 before looking at %s', async (_name, body) => {
    const before = await sample()
    expectRefusal(await leavesAlone('sample', before.id as number, () => update('sample', before.id as number, body, as('viewer'))), 403)
  })
})

describe('an update that names no locale, of an entry not written in the default one', () => {
  const noLocale: [string, Json | string, string | null | undefined][] = [
    ['a body with no locale', { data: { title: 'English' } }, undefined],
    ['a body with a blank locale', { data: { title: 'English' }, locale: ' ' }, undefined],
    ['a body with no data and no locale', {}, undefined],
    ['a body that is not JSON', '{not json', undefined],
    ['an empty body', '', undefined],
    ['a body sent as text/plain', { data: { title: 'English' } }, 'text/plain'],
    ['a body sent with no content type', { data: { title: 'English' } }, null],
    ['a body whose data is not an object', { data: 5 }, undefined],
  ]
  const dutchOnly = () => sample(FULL, { locale: otherLocale })

  it.each(noLocale)('answers a token with no capability 404, before its rights are judged: %s', async (_name, body, contentType) => {
    const before = await dutchOnly()
    expectRefusal(await leavesAlone('sample', before.id as number, () => update('sample', before.id as number, body, as('viewer'), contentType)), 404)
  })

  it('answers a body past 1 MiB 404 as well', async () => {
    const before = await dutchOnly()
    expectRefusal(await update('sample', before.id as number, ' '.repeat(2 * 1024 * 1024), as('viewer')), 404)
  })

  it('answers nobody 404 on a public type and 401 on a private one', async () => {
    const before = await dutchOnly()
    expectRefusal(await leavesAlone('sample', before.id as number, () => update('sample', before.id as number, { data: { title: 'English' } }, {})), 404)
    const scrap = await created('scrap', { title: 'Kept' }, { locale: otherLocale })
    expectUnauthenticated(await leavesAlone('scrap', scrap.id as number, () => update('scrap', scrap.id as number, { data: { title: 'English' } }, {})))
  })

  it('takes a locale named, even a bad one, as one: it is no 404 for want of a default translation', async () => {
    const before = await dutchOnly()
    for (const locale of ['de', 5]) {
      const answer = await update('sample', before.id as number, { data: { title: 'English' }, locale }, as('viewer'))
      expect(answer.status).not.toBe(404)
    }
    expectUnprocessable(await update('sample', before.id as number, { data: { title: 'English' }, locale: 'de' }))
  })

  it('leaves an entry written in the default locale to the caller\'s rights, whatever the body', async () => {
    const before = await sample()
    for (const body of [{ data: { title: 'English' } }, '{not json']) {
      expectRefusal(await leavesAlone('sample', before.id as number, () => update('sample', before.id as number, body, as('viewer'))), 403)
    }
  })
})

describe('which entry', () => {
  const NO_SUCH_ID = '9223372036854775807'

  it.each([
    ['an id no entry has', NO_SUCH_ID],
    ['the id 0', '0'],
  ])('answers %s with 404, to a token with no capability too', async (_name, id) => {
    expectRefusal(await update('sample', id, { data: { rank: 1 } }), 404)
    expectRefusal(await update('sample', id, { data: { rank: 1 } }, as('viewer')), 404)
  })

  it('answers nobody 404 for an id a public type has not, and 401 on a private type, there or not', async () => {
    expectRefusal(await update('sample', NO_SUCH_ID, { data: { rank: 1 } }, {}), 404)
    expectUnauthenticated(await update('scrap', NO_SUCH_ID, { data: { text: 'x' } }, {}))
  })

  it.each([
    ['nobody', {}],
    ['a token that may write anything', admin],
  ])('tells %s that a type is not there with 404, before anything about the body', async (_name, headers) => {
    expectRefusal(await update('nope', 1, '{not json', headers), 404)
  })

  it.each(['abc', '-1', '1.5', '1e2', '%2B1'])('answers the id %s with 404', async (id) => {
    expectRefusal(await update('sample', id, { data: { rank: 1 } }), 404, { messageIsWorded: false })
  })
})

describe('concurrent updates of one entry', () => {
  it('keeps every field when each request changes another', async () => {
    const before = await sample()
    const changes: Payload[] = [{ rank: 7 }, { score: 3.5 }, { checked: true }, { at: '2026-01-01T00:00:00Z' }, { secret: 'mine' }, { quantity: 9 }, { code: 'zz' }, { tone: 'warm' }]
    const answers = await Promise.all(changes.map((data) => update('sample', before.id as number, { data })))
    for (const answer of answers) expectJson(answer, 200)
    expect(await readOf(before.id as number, defaultLocale)).toEqual({ ...before, ...Object.assign({}, ...changes), updatedAt: expect.stringMatching(MOMENT) })
  })

  it('adds a translation once, however many requests add it at a time', async () => {
    const before = await sample()
    const listed = await totalOf('sample', otherLocale)
    const titles = ['Een', 'Twee', 'Drie', 'Vier', 'Vijf', 'Zes']
    const answers = await Promise.all(titles.map((title) => update('sample', before.id as number, { data: { title, caption: title }, locale: otherLocale })))
    for (const answer of answers) expectJson(answer, 200)
    expect(await totalOf('sample', otherLocale)).toBe(listed + 1)
    const dutch = await readOf(before.id as number, otherLocale)
    expect(titles).toContain(dutch.title)
    expect(dutch.caption).toBe(dutch.title)
  })

  it('keeps one of the values when every request changes the same field', async () => {
    const before = await sample()
    const ranks = [1, 2, 3, 4, 5, 6]
    const answers = await Promise.all(ranks.map((rank) => update('sample', before.id as number, { data: { rank } })))
    for (const answer of answers) expectJson(answer, 200)
    expect(ranks).toContain((await readOf(before.id as number, defaultLocale)).rank)
  })
})
