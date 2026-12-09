import { beforeAll, describe, expect, it } from 'vitest'
import { bearer, get, send, type Answer } from './client.ts'
import { expectJson, expectRefusal, expectUnauthenticated } from './expect.ts'
import { locales, withoutIgnoredKeys, type Json, type Payload } from './seed.ts'
import { MOMENT, admin, as, expectInvalid, expectUnprocessable, jsonOf, nextSecond, written } from './write.ts'

/* The suite writes only `banner` (public) and `vault` (private), which the seed leaves unwritten. A
   global cannot be taken back to unwritten, so the first describe here needs a fresh seed; every run
   reseeds. Tests in a file run in order. */

const [defaultLocale, otherLocale] = locales as [string, string]

const put = (handle: string, body: Json | string, headers = admin, contentType?: string | null) =>
  send('PUT', `/globals/${handle}`, typeof body === 'string' ? body : JSON.stringify(body), headers, contentType)

const read = (handle: string, locale?: string, headers: Record<string, string> = admin) =>
  get(`/globals/${handle}${locale === undefined ? '' : `?locale=${locale}`}`, headers)

/* The read of a global in a locale, which must be there. */
const readOf = async (handle: string, locale: string, headers: Record<string, string> = admin): Promise<Payload> => {
  const answer = await read(handle, locale, headers)
  expectJson(answer, 200)
  return withoutIgnoredKeys(answer.body) as Payload
}

const readings = async (handle: string) =>
  Promise.all(locales.map(async (locale) => {
    const answer = await read(handle, locale)
    return { status: answer.status, body: withoutIgnoredKeys(answer.body) }
  }))

/* A refused write leaves the global as it was in every locale, unwritten included, its stamps too. */
const leavesAlone = async (handle: string, request: () => Promise<Answer>): Promise<Answer> => {
  const before = await readings(handle)
  const answer = await request()
  expect(await readings(handle)).toEqual(before)
  return answer
}

/* The 200 of a write: `before` with `fields` over it, read back the same in the locale written. */
const expectSaved = async (answer: Answer, before: Payload, fields: Payload, locale = defaultLocale): Promise<Payload> => {
  expectJson(answer, 200)
  expect(answer.wwwAuthenticate).toBeNull()
  const body = withoutIgnoredKeys(answer.body) as Payload
  expect(body.updatedAt).toMatch(MOMENT)
  expect(body).toEqual({ ...before, locale, updatedAt: body.updatedAt, ...fields })
  expect(Date.parse(body.updatedAt as string)).toBeGreaterThanOrEqual(Date.parse(before.updatedAt as string))
  expect(await readOf(before.type as string, locale)).toEqual(body)
  return body
}

const saved = async (data: Payload, fields: Payload, locale?: string): Promise<Payload> => {
  const before = await readOf('banner', locale ?? defaultLocale)
  return expectSaved(await put('banner', { data, ...(locale === undefined ? {} : { locale }) }), before, fields, locale)
}

/* What `banner` holds where a write left a field out on its first write: its default, else false for a
   required boolean, else null. */
const DEFAULTS = {
  caption: null, notes: null, motto: 'hello', rank: null, score: null, weight: 1.5, active: false, checked: null,
  day: null, at: null, size: 'm', tone: 'warm', secret: null, tier: 3,
}

/* Every field of `banner` given a value. */
const FULL = {
  heading: 'Full', code: 'c', quantity: 2, caption: 'Caption', notes: 'Notes', motto: 'Motto', rank: 4, score: 2.5, weight: 3,
  active: true, checked: false, day: '2026-03-05', at: '2026-02-01T08:30:00Z', size: 'l', tone: 'cool', secret: 'hidden', tier: 7,
}

const nearNow = (moment: Json) => expect(Math.abs(Date.parse(moment as string) - Date.now())).toBeLessThan(5 * 60 * 1000)

describe('a global from nothing (needs a fresh seed)', () => {
  it('is not there before it is written: 404 to a token in every locale and to nobody on a public global, 401 to nobody on a private one', async () => {
    for (const locale of locales) {
      expectRefusal(await read('banner', locale), 404)
      expectRefusal(await read('banner', locale, {}), 404)
      expectRefusal(await read('vault', locale, as('viewer')), 404)
      expectUnauthenticated(await read('vault', locale, {}))
    }
  })

  it.each<[string, Json | string, Record<string, string>, (answer: Answer) => void]>([
    ['no locale, as its first write', { data: FULL }, admin, (answer) => expectRefusal(answer, 404)],
    ['a blank locale, as its first write', { data: FULL, locale: ' ' }, admin, (answer) => expectRefusal(answer, 404)],
    ['a body that is not JSON and names no locale', '{not json', admin, (answer) => expectRefusal(answer, 404)],
    ['a required field left out', { data: { heading: 'Hallo' }, locale: otherLocale }, admin, (answer) => expectInvalid(answer, ['code', 'quantity'])],
    ['a bad value', { data: { ...FULL, quantity: 11 }, locale: otherLocale }, admin, (answer) => expectInvalid(answer, ['quantity'])],
    ['an unknown key', { data: { ...FULL, title: 'x' }, locale: otherLocale }, admin, (answer) => expectRefusal(answer, 422)],
    ['nobody', { data: FULL, locale: otherLocale }, {}, expectUnauthenticated],
    ['a token without the capabilities, before the missing default locale', { data: FULL }, as('viewer'), (answer) => expectRefusal(answer, 403)],
  ])('refuses %s and leaves it unwritten', async (_name, body, headers, expectAnswer) => {
    expectAnswer(await leavesAlone('banner', () => put('banner', body, headers)))
    for (const locale of locales) expectRefusal(await read('banner', locale), 404)
  })

  it('writes it first in the locale named, with defaults for what is left out, and in no other', async () => {
    const answer = await put('banner', { data: { heading: ' Hallo ', code: 'c', quantity: 2 }, locale: otherLocale })
    expectJson(answer, 200)
    const body = withoutIgnoredKeys(answer.body) as Payload
    expect(Number.isInteger(body.id) && (body.id as number) > 0).toBe(true)
    expect(body.createdAt).toMatch(MOMENT)
    expect(body.updatedAt).toBe(body.createdAt)
    nearNow(body.createdAt!)
    expect(body).toEqual({ id: body.id, type: 'banner', locale: otherLocale, createdAt: body.createdAt, updatedAt: body.createdAt, heading: 'Hallo', code: 'c', quantity: 2, ...DEFAULTS })
    expect(await readOf('banner', otherLocale)).toEqual(body)
    expectRefusal(await read('banner', defaultLocale), 404)
    expectRefusal(await leavesAlone('banner', () => put('banner', { data: { rank: 1 } })), 404)
  })

  it('adds a locale only given its required localized fields, keeping the shared ones', async () => {
    const dutch = await readOf('banner', otherLocale)
    expectInvalid(await leavesAlone('banner', () => put('banner', { data: { caption: 'x' }, locale: defaultLocale })), ['heading'])
    const answer = await put('banner', { data: { heading: 'Hello', rank: 5 }, locale: defaultLocale })
    const english = await expectSaved(answer, { ...dutch, caption: null, notes: null, motto: 'hello', day: null }, { heading: 'Hello', rank: 5 })
    expect(await readOf('banner', otherLocale)).toEqual({ ...dutch, rank: 5, updatedAt: english.updatedAt })
  })

  it('writes a global once however many first writes race, in one locale or several', async () => {
    const writes = ['a', 'b', 'c', 'd', 'e', 'f'].map((text, index) => ({ text, locale: locales[index % locales.length]! }))
    const answers = await Promise.all(writes.map(({ text, locale }) => put('vault', { data: { text }, locale })))
    for (const answer of answers) expectJson(answer, 200)
    const ids = new Set(answers.map((answer) => (answer.body as Payload).id))
    expect(ids.size).toBe(1)
    for (const locale of locales) {
      const body = await readOf('vault', locale)
      expect(writes.filter((write) => write.locale === locale).map(({ text }) => text)).toContain(body.text)
      expect(body.id).toBe([...ids][0])
    }
  })
})

/* From here on `banner` is written in every locale, whatever ran before. */
const writeBothLocales = async () => {
  expectJson(await put('banner', { data: FULL, locale: defaultLocale }), 200)
  expectJson(await put('banner', { data: { heading: 'Vol', caption: 'Bijschrift', notes: 'Notities', motto: 'Leus', day: '2026-04-01' }, locale: otherLocale }), 200)
}

describe('what a write changes', () => {
  beforeAll(writeBothLocales)

  it('changes the fields given and keeps every other: a merge, not a replacement', async () => {
    await saved({ rank: 6, caption: 'New' }, { rank: 6, caption: 'New' })
  })

  it('keeps a stored value with a default that is left out', async () => {
    await saved({ size: 'l', weight: 7, tone: 'cool', tier: 9 }, { size: 'l', weight: 7, tone: 'cool', tier: 9 })
    await saved({ rank: 1 }, { rank: 1 })
  })

  it('changes nothing given no field, but the stamp', async () => {
    await saved({}, {})
  })

  it.each([
    ['an optional field given null is null', { caption: null, notes: null, rank: null, score: null, checked: null, day: null, at: null, secret: null }],
    ['a default does not come back for null', { motto: null, tone: null }],
    ['a blank optional string is null', { caption: ' ', notes: '\n\r\n', motto: '', tone: '\t' }],
  ])('takes it that %s', async (_name, data) => {
    await saved(data, Object.fromEntries(Object.keys(data).map((key) => [key, null])))
  })

  it('takes it that a required boolean given null is false', async () => {
    await saved({ active: true }, { active: true })
    await saved({ active: null }, { active: false })
  })

  it('strips whitespace from the ends of every string', async () => {
    await saved({ heading: '  Padded \t', code: ' x ', notes: '\n first\n\nlast \n', size: ' s ' }, { heading: 'Padded', code: 'x', notes: 'first\n\nlast', size: 's' })
  })

  it('changes the shared fields in every locale and the localized ones in the locale written only', async () => {
    const dutchBefore = await readOf('banner', otherLocale)
    const dutch = await saved({ heading: 'Hallo', caption: 'Ander', quantity: 3 }, { heading: 'Hallo', caption: 'Ander', quantity: 3 }, otherLocale)
    const english = await readOf('banner', defaultLocale)
    expect(english.quantity).toBe(3)
    expect(english.caption).not.toBe('Ander')
    expect(dutch).toEqual({ ...dutchBefore, heading: 'Hallo', caption: 'Ander', quantity: 3, updatedAt: dutch.updatedAt })
    expect(english.updatedAt).toBe(dutch.updatedAt)
  })

  it('sets updatedAt to the time of the write in every locale, and keeps id and createdAt', async () => {
    const before = await readOf('banner', defaultLocale)
    await nextSecond()
    const after = await saved({}, {})
    expect(Date.parse(after.updatedAt as string)).toBeGreaterThan(Date.parse(before.updatedAt as string))
    nearNow(after.updatedAt!)
    expect(after.id).toBe(before.id)
    expect(after.createdAt).toBe(before.createdAt)
    expect((await readOf('banner', otherLocale)).updatedAt).toBe(after.updatedAt)
  })

  it('takes the locale padded with spaces, and the default for a null or empty one', async () => {
    await saved({ rank: 2 }, { rank: 2 }, otherLocale)
    const padded = await put('banner', { data: { caption: 'Padded' }, locale: ` ${otherLocale} ` })
    expectJson(padded, 200)
    expect((padded.body as Payload).locale).toBe(otherLocale)
    for (const locale of [null, '']) {
      const answer = await put('banner', { data: { rank: 3 }, locale })
      expectJson(answer, 200)
      expect((answer.body as Payload).locale).toBe(defaultLocale)
    }
  })

  it('writes internal fields like the rest, which nobody and a token without edit still do not see', async () => {
    const after = await saved({ secret: 'new', tier: 1 }, { secret: 'new', tier: 1 })
    const { secret: _secret, tier: _tier, ...visible } = after
    expect(await readOf('banner', defaultLocale, {})).toEqual(visible)
    expect(await readOf('banner', defaultLocale, as('viewer'))).toEqual(visible)
    expect(await readOf('banner', defaultLocale, as('admin_globals'))).toEqual(after)
  })

  it('writes a private global', async () => {
    const before = await readOf('vault', defaultLocale)
    await expectSaved(await put('vault', { data: { text: 'Kept', secret: 'shh' } }), before, { text: 'Kept', secret: 'shh' })
    const { secret: _secret, ...visible } = await readOf('vault', defaultLocale)
    expect(await readOf('vault', defaultLocale, as('banner_writer'))).toEqual(visible)
  })
})

describe('values, judged as a create judges them', () => {
  beforeAll(writeBothLocales)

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
    const before = await readOf('banner', defaultLocale)
    await expectSaved(await put('banner', `{"data":${jsonOf(data)}}`), before, fields)
  })

  it.each([
    ['heading', null], ['heading', '  '], ['heading', 5], ['code', null], ['code', '123456789'],
    ['quantity', null], ['quantity', 11], ['quantity', written('5.5')], ['quantity', 'five'],
    ['weight', null], ['score', 99.6], ['score', 'abc'], ['active', 'yes'],
    ['day', '2026-02-30'], ['at', 'not a moment'], ['at', '2026-02-01T08:30:00+25:00'],
    ['size', null], ['size', 'S'], ['tone', 'hot'], ['tier', null], ['caption', ['a']],
  ])('refuses %s given %j with 422, changing nothing', async (field, value) => {
    expectInvalid(await leavesAlone('banner', () => put('banner', `{"data":${jsonOf({ [field]: value })}}`)), [field])
  })

  it('names every field at fault and only those, and writes none of the others given', async () => {
    const data = { caption: 'fine', rank: 3, code: '123456789', size: 'S', heading: '' }
    expectInvalid(await leavesAlone('banner', () => put('banner', { data })), ['code', 'size', 'heading'])
  })
})

describe('keys and body', () => {
  beforeAll(writeBothLocales)

  it.each(['bogus', 'Heading', 'title', 'content', 'template', 'id', 'type', 'locale', 'uri', 'createdAt', 'updatedAt', 'created_at'])('refuses the key %s, which no field has, with 422', async (key) => {
    expectRefusal(await leavesAlone('banner', () => put('banner', { data: { rank: 1, [key]: 'x' } })), 422)
  })

  it('refuses a key of another global', async () => {
    expectRefusal(await leavesAlone('vault', () => put('vault', { data: { code: 'c' } })), 422)
  })

  it('refuses an unknown key before it judges a value', async () => {
    expectRefusal(await leavesAlone('banner', () => put('banner', { data: { bogus: 1, quantity: 'many' } })), 422)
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
    expectUnprocessable(await leavesAlone('banner', () => put('banner', body)))
  })

  it.each([
    ['text/plain', 'text/plain'],
    ['no content type', null],
  ])('refuses JSON sent as %s with 422', async (_name, contentType) => {
    expectUnprocessable(await leavesAlone('banner', () => put('banner', { data: { rank: 1 } }, admin, contentType)))
  })

  it.each(['de', 'NL', 'nl-NL', '*', 5, true])('refuses the locale %j with 422', async (locale) => {
    expectRefusal(await leavesAlone('banner', () => put('banner', { data: { rank: 1 }, locale })), 422)
  })

  it('takes a body of 1 MiB', async () => {
    const start = JSON.stringify({ data: { rank: 7 } }).slice(0, -1)
    const body = `${start}${' '.repeat(1024 * 1024 - start.length - 1)}}`
    expect(new TextEncoder().encode(body).length).toBe(1024 * 1024)
    const answer = await put('banner', body)
    expectJson(answer, 200)
    expect((answer.body as Payload).rank).toBe(7)
  })

  it('writes nothing from a body of 9 MiB', async () => {
    const start = JSON.stringify({ data: { rank: 8 } }).slice(0, -1)
    const answer = await leavesAlone('banner', () => put('banner', `${start}${' '.repeat(9 * 1024 * 1024)}}`))
    expect(answer.status).not.toBe(200)
  })
})

describe('reading a global', () => {
  beforeAll(writeBothLocales)

  it('reads each locale it is written in, the shared fields the same in each', async () => {
    const english = await readOf('banner', defaultLocale)
    const dutch = await readOf('banner', otherLocale)
    expect(english.locale).toBe(defaultLocale)
    expect(dutch.locale).toBe(otherLocale)
    const { heading: _h, caption: _c, notes: _n, motto: _m, day: _d, locale: _l, ...shared } = english
    expect(dutch).toMatchObject(shared)
    expect(Object.keys(english).sort()).toEqual(['id', 'type', 'locale', 'createdAt', 'updatedAt', ...Object.keys(FULL)].sort())
  })

  it.each([
    ['no locale', ''],
    ['an empty locale', '?locale='],
    ['a padded locale', `?locale=%20${otherLocale}%20`],
  ])('takes %s as a listing does', async (_name, query) => {
    const answer = await get(`/globals/banner${query}`, admin)
    expectJson(answer, 200)
    expect((answer.body as Payload).locale).toBe(query.includes(otherLocale) ? otherLocale : defaultLocale)
  })

  it.each(['de', 'EN', 'nl-NL', '*'])('refuses the locale %s with 422, to nobody too', async (locale) => {
    expectRefusal(await read('banner', locale), 422)
    expectRefusal(await read('banner', locale, {}), 422)
  })

  it.each([
    ['nobody', {}, false],
    ['a token with no capability', as('viewer'), false],
    ['a token with publish only', as('banner_publish_only'), false],
    ['a token for entries of every type', as('admin_entries'), false],
    ['a token with edit of this global', as('banner_edit_only'), true],
    ['a token with edit of every global', as('admin_globals'), true],
    ['an account denied edit of entries', as('locked'), true],
  ])('shows %s the internal fields only where it holds edit', async (_name, headers, internal) => {
    const body = await readOf('banner', defaultLocale, headers)
    expect('secret' in body && 'tier' in body).toBe(internal)
    expect('secret' in body || 'tier' in body).toBe(internal)
  })

  it('refuses nobody a private global with 401, and reads it to any token', async () => {
    expectUnauthenticated(await read('vault', defaultLocale, {}))
    expect(await readOf('vault', defaultLocale, as('viewer'))).not.toHaveProperty('secret')
  })
})

describe('who may write', () => {
  beforeAll(writeBothLocales)

  it.each(['banner', 'vault'])('refuses nobody on %s with 401, whatever the body', async (handle) => {
    for (const body of [{ data: { text: 'Changed' } }, '{not json']) {
      expectUnauthenticated(await leavesAlone(handle, () => put(handle, body, {})))
    }
  })

  it.each(['banner', 'nope'])('refuses a token that is not stored on %s with 401, before the global is looked up', async (handle) => {
    expectUnauthenticated(await leavesAlone('banner', () => put(handle, { data: { rank: 1 } }, bearer('mst_nope'))))
  })

  it.each([
    ['holding every capability', 'admin', 'banner'],
    ['as an editor, whose role holds every global', 'editor', 'banner'],
    ['through a token of every global\'s edit and publish', 'admin_globals', 'vault'],
    ['through a role of this global\'s own', 'banner_writer', 'banner'],
    ['denied edit of every entry type, which is not a global', 'locked', 'banner'],
    ['denied publish of another global', 'banner_locked', 'vault'],
  ])('lets a caller write %s', async (_name, key, handle) => {
    const before = await readOf(handle, defaultLocale)
    const data = handle === 'banner' ? { rank: 8 } : { text: key }
    await expectSaved(await put(handle, { data }, as(key)), before, data)
  })

  it('has no owner: what one account wrote, another writes', async () => {
    for (const key of ['admin', 'banner_writer', 'admin_globals', 'editor']) {
      expectJson(await put('banner', { data: { caption: key } }, as(key)), 200)
    }
  })

  it.each([
    ['a token with no capability', 'admin_reader', 'banner'],
    ['an account with no capability', 'viewer', 'banner'],
    ['a token for every entry type', 'admin_entries', 'banner'],
    ['a token with every entry verb', 'admin_other_verbs', 'banner'],
    ['a token of * on an account holding an entry type only', 'writer', 'banner'],
    ['a token with edit and not publish', 'banner_edit_only', 'banner'],
    ['a token with publish and not edit', 'banner_publish_only', 'banner'],
    ['an account denied publish of this global', 'banner_locked', 'banner'],
    ['an account holding another global only', 'banner_writer', 'vault'],
  ])('refuses %s with 403', async (_name, key, handle) => {
    const answer = await leavesAlone(handle, () => put(handle, { data: handle === 'banner' ? { rank: 9 } : { text: 'no' } }, as(key)))
    expectRefusal(answer, 403)
    expect(answer.wwwAuthenticate).toBeNull()
  })

  it.each([
    ['a key no field has', { data: { bogus: 1 } }],
    ['a value of the wrong type', { data: { quantity: 'many' } }],
    ['a body that is not JSON', '{not json'],
  ])('refuses a caller without the capabilities with 403 before looking at %s', async (_name, body) => {
    expectRefusal(await leavesAlone('banner', () => put('banner', body, as('viewer'))), 403)
  })

  it.each([
    ['nobody', {}],
    ['a token that may write anything', admin],
  ])('tells %s that a global is not there with 404, before anything about the body', async (_name, headers) => {
    expectRefusal(await put('nope', '{not json', headers), 404)
  })
})

describe('no list, no trash, no entries', () => {
  beforeAll(writeBothLocales)

  it('has no route listing globals', async () => {
    expectRefusal(await get('/globals', admin), 404, { messageIsWorded: false })
  })

  it.each(['POST', 'PATCH', 'DELETE'])('has no %s, answered 405 and changing nothing', async (method) => {
    const answer = await leavesAlone('banner', () => send(method, '/globals/banner', JSON.stringify({ data: { rank: 1 }, locale: defaultLocale }), admin))
    expectRefusal(answer, 405, { messageIsWorded: false })
  })

  it.each([
    ['GET', '/entries/banner'],
    ['GET', '/entries/banner/1'],
    ['POST', '/entries/banner'],
    ['PATCH', '/entries/banner/1'],
    ['DELETE', '/entries/banner/1'],
    ['GET', '/globals/sample'],
    ['PUT', '/globals/sample'],
  ])('answers %s %s with 404: a global is no entry type and an entry type no global', async (method, path) => {
    const answer = await leavesAlone('banner', () => send(method, path, method === 'GET' || method === 'DELETE' ? null : JSON.stringify({ data: { rank: 1 } }), admin))
    expectRefusal(answer, 404)
  })
})

describe('concurrent writes to one global', () => {
  beforeAll(writeBothLocales)

  it('keeps every field when each request changes another', async () => {
    const before = await readOf('banner', defaultLocale)
    const changes: Payload[] = [{ rank: 7 }, { score: 3.5 }, { checked: true }, { at: '2026-01-01T00:00:00Z' }, { secret: 'mine' }, { quantity: 9 }, { code: 'zz' }, { caption: 'Mine' }]
    const answers = await Promise.all(changes.map((data) => put('banner', { data })))
    for (const answer of answers) expectJson(answer, 200)
    expect(await readOf('banner', defaultLocale)).toEqual({ ...before, ...Object.assign({}, ...changes), updatedAt: expect.stringMatching(MOMENT) })
  })

  it('keeps one of the values when every request changes the same field', async () => {
    const ranks = [1, 2, 3, 4, 5, 6]
    const answers = await Promise.all(ranks.map((rank) => put('banner', { data: { rank } })))
    for (const answer of answers) expectJson(answer, 200)
    expect(ranks).toContain((await readOf('banner', defaultLocale)).rank)
  })
})
