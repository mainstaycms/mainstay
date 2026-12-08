import { describe, expect, it } from 'vitest'
import { bearer, get, post, type Answer } from './client.ts'
import { expectJson, expectRefusal, expectUnauthenticated } from './expect.ts'
import { locales, secretOf, withoutIgnoredKeys, writtenHandles, type Json, type Payload } from './seed.ts'

/* Every write goes to `sample` or `scrap`, which nothing reads against the seed. The tests of this
   file run one after another, so a total taken before and after a request is that request's alone. */

const [defaultLocale, otherLocale] = locales as [string, string]
const as = (key: string) => bearer(secretOf(key))
const admin = as('admin')

const create = (handle: string, body: Json | string, headers = admin, contentType?: string | null) =>
  post(`/entries/${handle}`, typeof body === 'string' ? body : JSON.stringify(body), headers, contentType)

const MINIMAL = { title: 'Minimal', code: 'c', quantity: 2 }

/* What `sample` holds for every field a create leaves out, written out rather than derived from the
   declaration, so the rules of content-model.md are checked and not restated. */
const LEFT_OUT = { caption: null, notes: null, rank: null, score: null, weight: 1.5, active: false, checked: null, day: null, at: null, size: 'm', tone: 'warm', secret: null, tier: 3 }

const MOMENT = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$/
const CLOCK_SLACK_MS = 5 * 60 * 1000

const totals = async (): Promise<number[]> =>
  Promise.all(writtenHandles.flatMap((handle) => locales.map(async (locale) => {
    const answer = await get(`/entries/${handle}?perPage=1&locale=${locale}`, admin)
    expectJson(answer, 200)
    return (answer.body as { meta: { total: number } }).meta.total
  })))

/* A refused create leaves no entry in any locale of either written type. */
const refused = async (request: () => Promise<Answer>): Promise<Answer> => {
  const before = await totals()
  const answer = await request()
  expect(await totals()).toEqual(before)
  return answer
}

/* A 422 from the fields: `errors` names exactly the failing fields, each with its messages, whose
   wording is not compared. */
const expectInvalid = (answer: Answer, fields: string[]) => {
  expectJson(answer, 422)
  const body = answer.body as { message: string; errors: Record<string, string[]> }
  expect(Object.keys(body).sort()).toEqual(['errors', 'message'])
  expect(body.message).not.toBe('')
  expect(Object.keys(body.errors).sort()).toEqual([...fields].sort())
  for (const messages of Object.values(body.errors)) {
    expect(messages.length).toBeGreaterThan(0)
    for (const message of messages) expect(message).toMatch(/\S/)
  }
}

/* A 422 about the request rather than a field: a message, and `errors` only if an app has some to name. */
const expectUnprocessable = (answer: Answer) => {
  expectJson(answer, 422)
  expect(typeof (answer.body as Payload).message).toBe('string')
}

/* The 201, which is the entry as a reader who sees its internal fields reads it in the locale written. */
const expectCreated = async (answer: Answer, handle: string, fields: Payload, locale = defaultLocale): Promise<Payload> => {
  expectJson(answer, 201)
  expect(answer.wwwAuthenticate).toBeNull()
  const body = withoutIgnoredKeys(answer.body) as Payload
  expect(Number.isInteger(body.id) && (body.id as number) > 0).toBe(true)
  expect(body.createdAt).toMatch(MOMENT)
  expect(Math.abs(Date.parse(body.createdAt as string) - Date.now())).toBeLessThan(CLOCK_SLACK_MS)
  expect(body).toEqual({ id: body.id, type: handle, locale, uri: null, createdAt: body.createdAt, updatedAt: body.createdAt, ...fields })
  const read = await get(`/entries/${handle}/${body.id}?locale=${locale}`, admin)
  expectJson(read, 200)
  expect(withoutIgnoredKeys(read.body)).toEqual(body)
  return body
}

const expectSample = (answer: Answer, fields: Payload, locale = defaultLocale) => expectCreated(answer, 'sample', { ...MINIMAL, ...LEFT_OUT, ...fields }, locale)

describe('who may create', () => {
  it.each([
    ['sample', { data: MINIMAL }],
    ['scrap', { data: { title: 'Scrap' } }],
    ['sample', { data: { bogus: 1 } }],
    ['sample', '{not json'],
  ])('refuses nobody %s, public or private, with 401, whatever the body', async (handle, body) => {
    expectUnauthenticated(await refused(() => create(handle, body, {})))
  })

  it.each(['sample', 'nope'])('refuses a token that is not stored on %s with 401, before the type is looked up', async (handle) => {
    expectUnauthenticated(await refused(() => create(handle, { data: MINIMAL }, bearer('mst_nope'))))
  })

  it.each(['admin', 'editor', 'restricted', 'writer'])('lets %s create, holding edit and publish of the type through role and token', async (key) => {
    await expectSample(await create('sample', { data: MINIMAL }, as(key)), {})
  })

  it.each([
    ['a token with no capability', 'sample', 'admin_reader'],
    ['a token for another type', 'sample', 'admin_blog'],
    ['a token with edit and not publish', 'sample', 'admin_entries'],
    ['a token with publish and not edit', 'sample', 'admin_other_verbs'],
    ['a token for another type, on an account for every type', 'sample', 'editor_memos'],
    ['an account holding another type, through an all-types token', 'sample', 'article_editor'],
    ['an account with no capability', 'sample', 'viewer'],
    ['an account with no capability, through a * token', 'sample', 'viewer_overreach'],
    ['an account granted another type', 'sample', 'granted'],
    ['an account granted *, which a grant cannot give', 'sample', 'starred'],
    ['an account denied edit of every type', 'sample', 'locked'],
    ['a token for a type there is none of', 'sample', 'stale'],
    ['a token that holds edit of the type and not publish', 'sample', 'writer_edit_only'],
    ['an account holding another type only', 'scrap', 'writer'],
  ])('refuses %s with 403', async (_name, handle, key) => {
    const answer = await refused(() => create(handle, { data: { title: 'Refused' } }, as(key)))
    expectRefusal(answer, 403)
    expect(answer.wwwAuthenticate).toBeNull()
  })

  it.each([
    ['a key no field has', { data: { bogus: 1 } }],
    ['a value of the wrong type', { data: { ...MINIMAL, quantity: 'many' } }],
    ['no data', {}],
    ['a body that is not JSON', '{not json'],
  ])('refuses a caller without the capability with 403 before looking at %s', async (_name, body) => {
    expectRefusal(await refused(() => create('sample', body, as('viewer'))), 403)
  })

  it.each([
    ['nobody', {}],
    ['a token with no capability', as('viewer')],
    ['a token that may create anything', admin],
  ])('tells %s that a type is not there with 404, before anything about the body', async (_name, headers) => {
    expectRefusal(await refused(() => create('nope', '{not json', headers)), 404)
  })
})

describe('the answer', () => {
  it('is 201 with the whole entry, every field present, in the default locale', async () => {
    await expectSample(await create('sample', { data: MINIMAL }), {})
  })

  it('holds every field written, the internal ones included', async () => {
    const data = {
      ...MINIMAL, caption: 'Caption', notes: 'Line one\nLine two', rank: -7, score: 42.25, weight: 0.5, active: true, checked: false,
      day: '2026-03-05', at: '2026-02-01T08:30:00Z', size: 'l', tone: 'cool', secret: 'hidden', tier: 9,
    }
    await expectSample(await create('sample', { data }, as('writer')), data)
  })

  it('writes an entry in the locale given and in no other', async () => {
    const totalIn = async (locale: string) => ((await get(`/entries/sample?perPage=1&locale=${locale}`, admin)).body as { meta: { total: number } }).meta.total
    const before = await totalIn(defaultLocale)
    const data = { ...MINIMAL, caption: 'Bijschrift', day: '2026-04-01' }
    const { id } = await expectSample(await create('sample', { data, locale: otherLocale }), data, otherLocale)
    expectRefusal(await get(`/entries/sample/${id}?locale=${defaultLocale}`, admin), 404)
    expect(await totalIn(defaultLocale)).toBe(before)
  })

  it.each([
    ['absent', {}, defaultLocale],
    ['null', { locale: null }, defaultLocale],
    ['empty', { locale: '' }, defaultLocale],
    ['the default, named', { locale: defaultLocale }, defaultLocale],
    ['padded with spaces', { locale: ` ${otherLocale} ` }, otherLocale],
  ])('takes a locale that is %s', async (_name, locale, expected) => {
    await expectSample(await create('sample', { data: MINIMAL, ...locale }), {}, expected)
  })

  it('gives each entry an id of its own', async () => {
    const first = await expectSample(await create('sample', { data: MINIMAL }), {})
    const second = await expectSample(await create('sample', { data: MINIMAL }), {})
    expect(second.id).not.toBe(first.id)
  })

  it('creates in a private type', async () => {
    const { id } = await expectCreated(await create('scrap', { data: { title: 'Scrap', text: 'Kept' } }), 'scrap', { title: 'Scrap', text: 'Kept' })
    expectUnauthenticated(await get(`/entries/scrap/${id}`))
  })

  it('shows nobody the entry without its internal fields', async () => {
    const created = await expectSample(await create('sample', { data: { ...MINIMAL, secret: 'hidden' } }), { secret: 'hidden' })
    const read = await get(`/entries/sample/${created.id}`)
    expectJson(read, 200)
    const { secret: _secret, tier: _tier, ...visible } = created
    expect(withoutIgnoredKeys(read.body)).toEqual(visible)
  })

  it('ignores a key of the body beside data and locale', async () => {
    await expectSample(await create('sample', { data: MINIMAL, extra: true }), {})
  })
})

describe('required and optional fields', () => {
  it.each([
    ['nothing', {}, ['code', 'quantity', 'title']],
    ['no title', { code: 'c', quantity: 2 }, ['title']],
    ['an empty title', { ...MINIMAL, title: '' }, ['title']],
    ['a title of whitespace', { ...MINIMAL, title: ' \t\n ' }, ['title']],
    ['a null title', { ...MINIMAL, title: null }, ['title']],
    ['an empty required text', { ...MINIMAL, code: '' }, ['code']],
    ['a null required integer', { ...MINIMAL, quantity: null }, ['quantity']],
    ['a null required number with a default', { ...MINIMAL, weight: null }, ['weight']],
    ['a null required select with a default', { ...MINIMAL, size: null }, ['size']],
    ['an empty required select', { ...MINIMAL, size: '' }, ['size']],
    ['a null required internal integer with a default', { ...MINIMAL, tier: null }, ['tier']],
  ])('refuses %s with 422 naming the fields', async (_name, data, fields) => {
    expectInvalid(await refused(() => create('sample', { data })), fields)
  })

  it.each([
    ['a required boolean left out is false', {}, { active: false }],
    ['a required boolean given null is false', { active: null }, { active: false }],
    ['an optional boolean keeps false', { checked: false }, { checked: false }],
    ['an optional field given null is null', { caption: null, rank: null, day: null, at: null }, {}],
    ['a default applies to a field left out only', { tone: null }, { tone: null }],
    ['a value given beats the default', { weight: 3, size: 's', tone: 'cool', tier: 0 }, { weight: 3, size: 's', tone: 'cool', tier: 0 }],
    ['an empty optional string is null', { caption: '', notes: '', day: '', at: '', tone: '' }, { tone: null }],
    ['an optional string of whitespace is null', { caption: ' \t ', notes: '\n\r\n' }, {}],
  ])('takes it that %s', async (_name, data, expected) => {
    await expectSample(await create('sample', { data: { ...MINIMAL, ...data } }), expected)
  })

  it('strips whitespace from the ends of every string, and keeps it inside', async () => {
    const data = { ...MINIMAL, title: '  Padded \t', code: ' 12345678 ', caption: '\ta  b\n', notes: '\n first\n\nlast \n', size: ' l ' }
    await expectSample(await create('sample', { data }), { title: 'Padded', code: '12345678', caption: 'a  b', notes: 'first\n\nlast', size: 'l' })
  })

  it('strips NUL from the ends of a string, the locale included', async () => {
    const data = { ...MINIMAL, title: 'a\u0000', code: '\u0000 c \u0000', notes: '\u0000' }
    await expectSample(await create('sample', { data, locale: 'nl\u0000' }), { title: 'a', code: 'c' }, 'nl')
  })
})

/* A JSON number sent as it is written, which JSON.stringify would rewrite: `5.0` as `5`. */
class Written {
  constructor(readonly text: string) {}
}
const written = (text: string) => new Written(text)

const bodyOf = (data: Record<string, unknown>) =>
  `{"data":{${Object.entries<unknown>({ ...MINIMAL, ...data }).map(([key, value]) => `${JSON.stringify(key)}:${value instanceof Written ? value.text : JSON.stringify(value)}`).join(',')}}}`

describe('field values', () => {
  const accepted: [string, Record<string, unknown>, Payload][] = [
    ['text at its declared max', { code: '12345678' }, { code: '12345678' }],
    ['text at its max in characters, not bytes', { code: '😀'.repeat(8) }, { code: '😀'.repeat(8) }],
    ['text at the default max of 255', { title: 'x'.repeat(255), caption: 'é'.repeat(255) }, { title: 'x'.repeat(255), caption: 'é'.repeat(255) }],
    ['a long textarea', { notes: 'n'.repeat(60_000) }, { notes: 'n'.repeat(60_000) }],
    ['an integer at its min', { quantity: 1 }, { quantity: 1 }],
    ['an integer at its max', { quantity: 10 }, { quantity: 10 }],
    ['a whole number written with a point', { quantity: written('5.0') }, { quantity: 5 }],
    ['a whole number written with an exponent', { quantity: written('5e0'), rank: written('-20e-1') }, { quantity: 5, rank: -2 }],
    ['a whole number written with a negative exponent, and negative zero', { quantity: written('50e-1'), rank: written('-0.0') }, { quantity: 5, rank: 0 }],
    ['an integer at the ends of the signed 32-bit range', { rank: -2147483648, tier: 2147483647 }, { rank: -2147483648, tier: 2147483647 }],
    ['a number at its min', { score: -1.5, weight: 0.25 }, { score: -1.5, weight: 0.25 }],
    ['a number at its max', { score: 99.5 }, { score: 99.5 }],
    ['a whole number on a number field', { score: 7, weight: written('1e3') }, { score: 7, weight: 1000 }],
    ['a double, kept to its last digit', { score: 0.30000000000000004, weight: 1.2345678901234567 }, { score: 0.30000000000000004, weight: 1.2345678901234567 }],
    ['a whole number no double holds, as the nearest one', { weight: written('9007199254740993') }, { weight: 9007199254740992 }],
    ['true and false', { active: true, checked: true }, { active: true, checked: true }],
    ['a date', { day: '2024-02-29' }, { day: '2024-02-29' }],
    ['a date-time on a date field, which keeps the date written', { day: '2026-03-05T23:30:00-05:00' }, { day: '2026-03-05' }],
    ['a moment in UTC', { at: '2026-02-01T08:30:00Z' }, { at: '2026-02-01T08:30:00Z' }],
    ['a moment with an offset, stored as the instant', { at: '2026-02-01T23:30:00-05:00' }, { at: '2026-02-02T04:30:00Z' }],
    ['a date on a moment field, midnight UTC', { at: '2026-02-01' }, { at: '2026-02-01T00:00:00Z' }],
    ['a moment with a fraction, cut to the second', { at: '2026-02-01T08:30:00.999Z' }, { at: '2026-02-01T08:30:00Z' }],
    ['an option', { size: 's', tone: 'cool' }, { size: 's', tone: 'cool' }],
  ]

  it.each(accepted)('takes %s', async (_name, data, expected) => {
    await expectSample(await create('sample', bodyOf(data)), expected)
  })

  const refusedValues: [string, string, Record<string, unknown>][] = [
    ['text past its declared max', 'code', { code: '123456789' }],
    ['text past its max in characters', 'code', { code: '😀'.repeat(9) }],
    ['text past the default max of 255', 'title', { title: 'x'.repeat(256) }],
    ['optional text past the default max', 'caption', { caption: 'x'.repeat(256) }],
    ['an integer below its min', 'quantity', { quantity: 0 }],
    ['an integer above its max', 'quantity', { quantity: 11 }],
    ['a fraction on an integer field', 'quantity', { quantity: written('5.5') }],
    ['a number below its min', 'score', { score: -1.6 }],
    ['a number above its max', 'score', { score: 99.6 }],
    ['a number below its min by its last digit', 'score', { score: -1.5000000000000002 }],
    ['a number above its max by its last digit', 'score', { score: 99.50000000000001 }],
    ['a day that is not in the calendar', 'day', { day: '2026-02-29' }],
    ['a thirteenth month', 'day', { day: '2026-13-01' }],
    ['words for a date', 'day', { day: 'not a date' }],
    ['an offset past 23 hours', 'at', { at: '2026-02-01T08:30:00+25:00' }],
    ['words for a moment', 'at', { at: 'not a moment' }],
    ['an option in another case', 'size', { size: 'S' }],
    ['no option', 'size', { size: 'xl' }],
    ['no option of an optional select', 'tone', { tone: 'hot' }],
  ]

  it.each(refusedValues)('refuses %s with 422', async (_name, field, data) => {
    expectInvalid(await refused(() => create('sample', bodyOf(data))), [field])
  })

  it.each([
    ['title', 5], ['title', true], ['title', ['a']], ['title', { a: 'b' }],
    ['code', 5], ['caption', false], ['notes', 5],
    ['quantity', 'five'], ['quantity', [5]], ['quantity', { a: 5 }],
    ['score', true], ['score', 'abc'],
    ['active', 'yes'], ['active', 'true'], ['active', 2], ['checked', 'no'],
    ['day', true], ['at', false],
    ['size', 1], ['size', true], ['tone', ['warm']],
  ])('refuses %s given %j, a value of another JSON type, with 422', async (field, value) => {
    expectInvalid(await refused(() => create('sample', { data: { ...MINIMAL, [field]: value } })), [field])
  })

  it('names every field at fault, and only those', async () => {
    const data = { title: '', code: '123456789', quantity: 0, score: 100, active: 'yes', day: '2026-02-30', size: 'S', caption: 'fine' }
    expectInvalid(await refused(() => create('sample', { data })), ['active', 'code', 'day', 'quantity', 'score', 'size', 'title'])
  })
})

describe('keys', () => {
  it.each(['bogus', 'Title', 'id', 'type', 'locale', 'uri', 'createdAt', 'updatedAt', 'created_at', 'published_on'])('refuses the key %s, which no field has, with 422', async (key) => {
    expectRefusal(await refused(() => create('sample', { data: { ...MINIMAL, [key]: 'x' } })), 422)
  })

  it('refuses a key of another type', async () => {
    expectRefusal(await refused(() => create('scrap', { data: { title: 'Scrap', code: 'c' } })), 422)
  })

  it('refuses an unknown key before it judges a value', async () => {
    expectRefusal(await refused(() => create('sample', { data: { bogus: 1, quantity: 'many' } })), 422)
  })
})

describe('the body', () => {
  it.each([
    ['not JSON', '{not json'],
    ['empty', ''],
    ['JSON with a lone surrogate', '{"data":{"title":"\\ud800","code":"c","quantity":2}}'],
    ['an array', `[${JSON.stringify({ data: MINIMAL })}]`],
    ['a string', '"data"'],
    ['a number', '5'],
    ['null', 'null'],
    ['an object without data', '{"locale":"en"}'],
    ['data that is a string', '{"data":"title"}'],
    ['data that is a number', '{"data":5}'],
    ['data that is null', '{"data":null}'],
    ['data that is a list', `{"data":[${JSON.stringify(MINIMAL)}]}`],
    ['data that is an empty list', '{"data":[]}'],
  ])('refuses a body that is %s with 422', async (_name, body) => {
    expectUnprocessable(await refused(() => create('sample', body)))
  })

  it.each([
    ['text/plain', 'text/plain'],
    ['no content type', null],
  ])('refuses JSON sent as %s with 422', async (_name, contentType) => {
    expectUnprocessable(await refused(() => create('sample', { data: MINIMAL }, admin, contentType)))
  })

  it('takes application/json with a charset', async () => {
    await expectSample(await create('sample', { data: MINIMAL }, admin, 'application/json; charset=utf-8'), {})
  })

  it.each(['de', 'NL', 'nl-NL', '*', 5, true, false])('refuses the locale %j with 422', async (locale) => {
    expectRefusal(await refused(() => create('sample', { data: MINIMAL, locale })), 422)
  })

  it('takes a body of 1 MiB', async () => {
    const start = JSON.stringify({ data: MINIMAL }).slice(0, -1)
    const body = `${start}${' '.repeat(1024 * 1024 - start.length - 1)}}`
    expect(new TextEncoder().encode(body).length).toBe(1024 * 1024)
    await expectSample(await create('sample', body), {})
  })

  it('writes nothing from a body of 9 MiB', async () => {
    const start = JSON.stringify({ data: MINIMAL }).slice(0, -1)
    const answer = await refused(() => create('sample', `${start}${' '.repeat(9 * 1024 * 1024)}}`))
    expect(answer.status).not.toBe(201)
  })
})
