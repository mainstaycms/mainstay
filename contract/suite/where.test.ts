import { describe, expect, it } from 'vitest'
import { bearer } from './client.ts'
import { MOST_PER_PAGE, expectedPage, expectListing, expectRefusal, expectUnauthenticated, listing } from './expect.ts'
import { locales, secretOf, type Json, type SeedEntry } from './seed.ts'

type Value = string | number | boolean
type Matches = (entry: SeedEntry) => boolean

const otherLocale = locales[1]!
const as = (key: string) => bearer(secretOf(key))

/* A `where` is sent as written: a string goes as it is, so malformed JSON can be sent too. */
const whereQuery = (where: Json | string, rest = '') => {
  const text = typeof where === 'string' ? where : JSON.stringify(where)
  return `?perPage=${MOST_PER_PAGE}&where=${encodeURIComponent(text)}${rest}`
}

const valueOf = (entry: SeedEntry, key: string): Value | null => {
  if (key === 'id') return entry.id
  if (key === 'createdAt' || key === 'updatedAt') return entry[key]
  return entry.fields[key] ?? null
}

/* Null meets no comparison with a value, so a test on the value sees only entries that hold one. */
const holds = <T extends Value>(key: string, test: (value: T) => boolean): Matches => (entry) => {
  const value = valueOf(entry, key)
  return value !== null && test(value as T)
}
const isNull = (key: string): Matches => (entry) => valueOf(entry, key) === null
const isNotNull = (key: string): Matches => (entry) => valueOf(entry, key) !== null
const all: Matches = () => true
const none: Matches = () => false
const both = (...tests: Matches[]): Matches => (entry) => tests.every((test) => test(entry))

const expectFiltered = async (handle: string, where: Json | string, matches: Matches, { locale = locales[0]!, internal = false, headers = {} as Record<string, string> } = {}) => {
  const answer = await listing(handle, whereQuery(where, `&locale=${locale}`), headers)
  expectListing(answer, expectedPage(handle, { perPage: MOST_PER_PAGE, locale, internal, matches }))
}

type Case = [string, Json | string, Matches]

describe('where, on each kind of field', () => {
  const cases: Case[] = [
    ['an integer, by a bare value', { views: 20 }, holds('views', (views) => views === 20)],
    ['an integer, by =', { views: { '=': 20 } }, holds('views', (views) => views === 20)],
    ['an integer, by !=', { views: { '!=': 20 } }, holds('views', (views) => views !== 20)],
    ['an integer, by <', { views: { '<': 20 } }, holds<number>('views', (views) => views < 20)],
    ['an integer, by <=', { views: { '<=': 20 } }, holds<number>('views', (views) => views <= 20)],
    ['an integer, by >', { views: { '>': 20 } }, holds<number>('views', (views) => views > 20)],
    ['an integer, by >=', { views: { '>=': 20 } }, holds<number>('views', (views) => views >= 20)],
    ['an integer, by in', { views: { in: [0, 40, 999] } }, holds('views', (views) => views === 0 || views === 40)],
    ['an integer, by not_in', { views: { not_in: [0, 40] } }, holds('views', (views) => views !== 0 && views !== 40)],
    ['an integer, by a whole number written 20.0', '{"views":20.0}', holds('views', (views) => views === 20)],
    ['an integer, by a whole number written 2e1', '{"views":{"in":[2e1]}}', holds('views', (views) => views === 20)],
    ['a number, by a fraction', { rating: 1.5 }, holds('rating', (rating) => rating === 1.5)],
    ['a number, by an integer', { rating: 3 }, holds('rating', (rating) => rating === 3)],
    ['a number, by > and <= together', { rating: { '>': 1, '<=': 3 } }, holds<number>('rating', (rating) => rating > 1 && rating <= 3)],
    ['a number, by in', { rating: { in: [0, 4.5] } }, holds('rating', (rating) => rating === 0 || rating === 4.5)],
    ['a boolean, by true', { featured: true }, holds('featured', (featured) => featured === true)],
    ['a boolean, by false', { reviewed: false }, holds('reviewed', (reviewed) => reviewed === false)],
    ['a boolean, by != true', { featured: { '!=': true } }, holds('featured', (featured) => featured === false)],
    ['a boolean, false before true', { reviewed: { '<': true } }, holds('reviewed', (reviewed) => reviewed === false)],
    ['text, by =', { slug: 'maple' }, holds('slug', (slug) => slug === 'maple')],
    ['text, by !=', { slug: { '!=': 'maple' } }, holds('slug', (slug) => slug !== 'maple')],
    ['text, by in', { slug: { in: ['maple', 'cedar', 'nothing'] } }, holds('slug', (slug) => slug === 'maple' || slug === 'cedar')],
    ['text, by not_in', { slug: { not_in: ['maple', 'cedar'] } }, holds('slug', (slug) => slug !== 'maple' && slug !== 'cedar')],
    ['text, by < on lowercase words', { slug: { '<': 'c' } }, holds<string>('slug', (slug) => slug < 'c')],
    ['text, by >= on lowercase words', { slug: { '>=': 'w' } }, holds<string>('slug', (slug) => slug >= 'w')],
    ['the title, by =', { title: 'Same title' }, holds('title', (title) => title === 'Same title')],
    ['a textarea, by its whole value', { body: 'Line one\nLine "two" with \\ and ünï 1\n' }, holds('body', (body) => body === 'Line one\nLine "two" with \\ and ünï 1\n')],
    ['a select, by =', { status: 'live' }, holds('status', (status) => status === 'live')],
    ['a select, by in', { status: { in: ['draft', 'archived'] } }, holds('status', (status) => status !== 'live')],
    ['a select, by <', { status: { '<': 'live' } }, holds<string>('status', (status) => status < 'live')],
    ['a select, by a string that is no option', { status: 'gone' }, none],
    ['a select, by != a string that is no option', { status: { '!=': 'gone' } }, all],
    ['a date, by =', { publishedOn: '2026-03-05' }, holds('publishedOn', (day) => day === '2026-03-05')],
    ['a date, by >=', { publishedOn: { '>=': '2026-03-06' } }, holds<string>('publishedOn', (day) => day >= '2026-03-06')],
    ['a date, by in', { publishedOn: { in: ['2026-03-01', '2026-03-07'] } }, holds('publishedOn', (day) => day === '2026-03-01' || day === '2026-03-07')],
    ['a date, by a date-time late in the day west of UTC: the date as written', { publishedOn: '2026-03-05T23:30:00-05:00' }, holds('publishedOn', (day) => day === '2026-03-05')],
    ['a date, by a date-time early in the day east of UTC: the date as written', { publishedOn: '2026-03-05T00:30:00+02:00' }, holds('publishedOn', (day) => day === '2026-03-05')],
    ['a moment, by an instant in UTC', { publishedAt: '2026-02-01T08:30:00Z' }, holds('publishedAt', (at) => at === '2026-02-01T08:30:00Z')],
    ['a moment, by the same instant with an offset', { publishedAt: '2026-02-01T09:30:00+01:00' }, holds('publishedAt', (at) => at === '2026-02-01T08:30:00Z')],
    ['a moment, by a day: midnight UTC', { publishedAt: { '>=': '2026-02-05' } }, holds<string>('publishedAt', (at) => at >= '2026-02-05T00:00:00Z')],
    ['a moment, = a day, which no moment here is at midnight of', { publishedAt: '2026-02-05' }, none],
    ['a moment, < an instant west of UTC', { publishedAt: { '<': '2026-02-02T00:00:00-01:00' } }, holds<string>('publishedAt', (at) => at < '2026-02-02T01:00:00Z')],
    ['a moment, > a fraction of a second before one', { publishedAt: { '>': '2026-02-05T09:29:59.5Z' } }, holds<string>('publishedAt', (at) => at >= '2026-02-05T09:30:00Z')],
    ['a moment, <= a fraction of a second after one', { publishedAt: { '<=': '2026-02-01T08:30:00.5Z' } }, holds<string>('publishedAt', (at) => at <= '2026-02-01T08:30:00Z')],
  ]

  it.each(cases)('filters by %s', async (_name, where, matches) => {
    await expectFiltered('article', where, matches)
  })
})

describe('where, on the stamps', () => {
  const cases: Case[] = [
    ['id, by a bare value', { id: 105 }, holds('id', (id) => id === 105)],
    ['id, by in, with one no entry has', { id: { in: [101, 105, 999] } }, holds('id', (id) => id === 101 || id === 105)],
    ['id, by >', { id: { '>': 125 } }, holds<number>('id', (id) => id > 125)],
    ['createdAt, by an instant', { createdAt: '2026-01-01T09:00:00Z' }, holds('createdAt', (at) => at === '2026-01-01T09:00:00Z')],
    ['createdAt, < a day', { createdAt: { '<': '2026-01-02' } }, holds<string>('createdAt', (at) => at < '2026-01-02T00:00:00Z')],
    ['createdAt, >= an instant with an offset', { createdAt: { '>=': '2026-01-02T10:06:00+01:00' } }, holds<string>('createdAt', (at) => at >= '2026-01-02T09:06:00Z')],
    ['updatedAt, = an instant with an offset', { updatedAt: '2026-01-08T13:00:00+01:00' }, holds('updatedAt', (at) => at === '2026-01-08T12:00:00Z')],
  ]

  it.each(cases)('filters by %s', async (_name, where, matches) => {
    await expectFiltered('article', where, matches)
  })
})

describe('where and null', () => {
  const cases: Case[] = [
    ['an optional field = null', { rating: null }, isNull('rating')],
    ['an optional field != null', { rating: { '!=': null } }, isNotNull('rating')],
    ['an optional date = null', { publishedOn: null }, isNull('publishedOn')],
    ['in, a null among the values', { rating: { in: [1.5, null] } }, (entry) => isNull('rating')(entry) || valueOf(entry, 'rating') === 1.5],
    ['in, only null', { rating: { in: [null] } }, isNull('rating')],
    ['not_in, which leaves null out', { rating: { not_in: [1.5] } }, holds('rating', (rating) => rating !== 1.5)],
    ['not_in, a null among the values', { rating: { not_in: [1.5, null] } }, holds('rating', (rating) => rating !== 1.5)],
    ['in, an empty list', { rating: { in: [] } }, none],
    ['not_in, an empty list, null included', { rating: { not_in: [] } }, all],
    ['not_in, only null', { rating: { not_in: [null] } }, holds('rating', () => true)],
    ['!=, which leaves null out', { reviewed: { '!=': true } }, holds('reviewed', (reviewed) => reviewed === false)],
    ['a required boolean = null: its empty value, false', { featured: null }, holds('featured', (featured) => featured === false)],
    ['a required boolean != null', { featured: { '!=': null } }, holds('featured', (featured) => featured === true)],
    ['a required boolean in true or null', { featured: { in: [true, null] } }, all],
    ['a required integer = null: its empty value, 0', { views: null }, holds('views', (views) => views === 0)],
    ['a required integer != null', { views: { '!=': null } }, holds('views', (views) => views !== 0)],
    ['a required integer in null or 20', { views: { in: [null, 20] } }, holds('views', (views) => views === 0 || views === 20)],
    ['a required text = null: the empty string, which none holds', { slug: null }, none],
    ['a required text != null', { slug: { '!=': null } }, all],
    ['the title = null', { title: null }, none],
    ['a required select = null, which it has no empty value for', { status: null }, none],
    ['a required select != null', { status: { '!=': null } }, all],
    ['a required select not_in a value and null', { status: { not_in: ['live', null] } }, holds('status', (status) => status !== 'live')],
    ['id = null', { id: null }, none],
    ['createdAt != null', { createdAt: { '!=': null } }, all],
    ['an optional text = an empty string: null', { blurb: '' }, isNull('blurb')],
    ['an optional text = only whitespace: null', { blurb: ' \t ' }, isNull('blurb')],
    ['an optional text != an empty string', { blurb: { '!=': '' } }, isNotNull('blurb')],
    ['a required text = an empty string, which none holds', { slug: '' }, none],
    ['a required text > an empty string', { slug: { '>': '' } }, all],
  ]

  it.each(cases)('filters by %s', async (_name, where, matches) => {
    await expectFiltered('article', where, matches)
  })
})

describe('where with several conditions', () => {
  const cases: Case[] = [
    ['two operators and a second field', { views: { '>': 10, '<': 40 }, status: 'live' }, both(holds<number>('views', (views) => views > 10 && views < 40), holds('status', (status) => status === 'live'))],
    ['three fields of three kinds', { featured: false, reviewed: true, rating: { '>=': 1, '<=': 3 } }, both(holds('featured', (featured) => featured === false), holds('reviewed', (reviewed) => reviewed === true), holds<number>('rating', (rating) => rating >= 1 && rating <= 3))],
    ['three operators on id', { id: { '>=': 110, '<': 120, not_in: [112, 115] } }, holds<number>('id', (id) => id >= 110 && id < 120 && id !== 112 && id !== 115)],
    ['a stamp and a moment', { createdAt: { '<': '2026-01-02' }, publishedAt: { '!=': null } }, both(holds<string>('createdAt', (at) => at < '2026-01-02T00:00:00Z'), isNotNull('publishedAt'))],
    ['conditions nothing meets together', { views: 40, rating: 0 }, none],
  ]

  it.each(cases)('keeps what meets every one: %s', async (_name, where, matches) => {
    await expectFiltered('article', where, matches)
  })
})

describe('where by locale', () => {
  const cases: [string, string, Json, Matches][] = [
    ['a localized text', otherLocale, { blurb: 'valk' }, holds('blurb', (blurb) => blurb === 'valk')],
    ['a localized text the translation leaves unset', otherLocale, { blurb: null }, isNull('blurb')],
    ['a localized date', otherLocale, { publishedOn: { '>=': '2026-04-05' } }, holds<string>('publishedOn', (day) => day >= '2026-04-05')],
    ['the title', otherLocale, { title: 'Zelfde titel' }, holds('title', (title) => title === 'Zelfde titel')],
    ['a shared field, over the entries written in the locale', otherLocale, { views: 20 }, holds('views', (views) => views === 20)],
    ['a localized text in the default locale', locales[0]!, { blurb: 'falcon' }, holds('blurb', (blurb) => blurb === 'falcon')],
  ]

  it.each(cases)('filters by %s in %s', async (_name, locale, where, matches) => {
    await expectFiltered('article', where, matches, { locale })
  })
})

describe('where with sort and paging', () => {
  const live = holds('status', (status) => status === 'live')

  it('sorts and pages only what matches, and counts only that', async () => {
    const answer = await listing('article', `?where=${encodeURIComponent('{"status":"live"}')}&sort=-views&perPage=3&page=2`)
    expectListing(answer, expectedPage('article', { sort: ['-views'], perPage: 3, page: 2, matches: live }))
  })

  it('pages past the last match as past the last entry', async () => {
    const answer = await listing('article', `?where=${encodeURIComponent('{"status":"live"}')}&perPage=5&page=9`)
    expectListing(answer, expectedPage('article', { perPage: 5, page: 9, matches: live }))
  })

  it('is one empty page where nothing matches', async () => {
    const answer = await listing('article', `?where=${encodeURIComponent('{"views":-1}')}`)
    expectListing(answer, expectedPage('article', { matches: none }))
  })

  it('sorts by a localized field in another locale', async () => {
    const answer = await listing('article', `?where=${encodeURIComponent('{"blurb":{"!=":null}}')}&sort=blurb,-views&locale=${otherLocale}&perPage=${MOST_PER_PAGE}`)
    expectListing(answer, expectedPage('article', { sort: ['blurb', '-views'], locale: otherLocale, perPage: MOST_PER_PAGE, matches: isNotNull('blurb') }))
  })
})

describe('where of no condition', () => {
  it.each([
    ['empty', ''],
    ['a space', ' '],
    ['an empty object', '{}'],
  ])('lists everything when %s', async (_name, where) => {
    await expectFiltered('article', where, all)
  })

  it('strips the ends of the value', async () => {
    await expectFiltered('article', ' {"views":0} ', holds('views', (views) => views === 0))
  })
})

describe('where on internal fields', () => {
  const cases: [string, string, string, Json, Matches][] = [
    ['admin', 'blog_post', locales[0]!, { budget: { '>': 150 } }, holds<number>('budget', (budget) => budget > 150)],
    ['admin_blog', 'blog_post', otherLocale, { editorNote: null }, isNull('editorNote')],
    ['editor_memos', 'memo', locales[0]!, { secretCode: 'walnut' }, holds('secretCode', (code) => code === 'walnut')],
    ['granted', 'memo', locales[0]!, { secretCode: null }, isNull('secretCode')],
  ]

  it.each(cases)('lets %s filter %s in %s', async (key, handle, locale, where, matches) => {
    await expectFiltered(handle, where, matches, { locale, internal: true, headers: as(key) })
  })

  const messageFor = async (handle: string, key: string, headers: Record<string, string>) => {
    const answer = await listing(handle, whereQuery({ [key]: { '=': 1 } }), headers)
    expectRefusal(answer, 422)
    return (answer.body as { message: string }).message.replaceAll(key, '?')
  }

  it.each([
    ['nobody', 'blog_post', 'budget', {}],
    ['nobody', 'blog_post', 'editorNote', {}],
    ['a token with no capability', 'blog_post', 'budget', as('viewer')],
    ['a token for another verb', 'blog_post', 'editorNote', as('admin_other_verbs')],
    ['a token for another type', 'blog_post', 'budget', as('editor_memos')],
    ['an account denied it', 'blog_post', 'budget', as('restricted')],
    ['a token with no capability, private type', 'memo', 'secretCode', as('viewer')],
  ])('refuses %s on %s.%s as a field there is none of', async (_name, handle, key, headers) => {
    expect(await messageFor(handle, key, headers as Record<string, string>)).toBe(await messageFor(handle, 'nothingHere', headers as Record<string, string>))
  })
})

describe('where and the 401', () => {
  it.each([
    '{"views":',
    '"x"',
    '{"nothingHere":1}',
    '{"views":{"IN":[1]}}',
    '{"rating":{"<":null}}',
  ])('is answered 401 for a token that is not one, whatever it holds: %s', async (where) => {
    expectUnauthenticated(await listing('article', whereQuery(where), bearer('mst_nope')))
  })

  it.each([
    '{"nothingHere":1}',
    '{"secretCode":"walnut"}',
    '{"audience":{"IN":["staff"]}}',
    '{"audience":{"<":null}}',
    '{"audience":["staff"]}',
  ])('tells nobody nothing about a private type\'s fields: %s is 401', async (where) => {
    expectUnauthenticated(await listing('memo', whereQuery(where)))
  })
})

/* The Rust and Go apps' limits ("Where", "Limits"). PHP has none, so only the accepted side is here. */
describe('where at the limits', () => {
  const MOST_BYTES = 16 * 1024
  const MOST_CONDITIONS = 100
  const MOST_VALUES = 1000

  it(`takes ${MOST_BYTES} bytes, its ends not counted`, async () => {
    const holding = (filler: string) => JSON.stringify({ slug: { in: ['maple', filler] } })
    const where = holding('a'.repeat(MOST_BYTES - holding('').length))
    expect(Buffer.byteLength(where)).toBe(MOST_BYTES)
    await expectFiltered('article', ` ${where} `, holds('slug', (slug) => slug === 'maple'))
  })

  it(`takes ${MOST_CONDITIONS} conditions`, async () => {
    const samples: Record<string, Value> = { id: 1, views: 1, rating: 1, featured: true, reviewed: true, slug: 'a', title: 'a', body: 'a', blurb: 'a', status: 'live', publishedOn: '2026-03-05', publishedAt: '2026-02-05', createdAt: '2026-01-01', updatedAt: '2026-01-01' }
    const operators = ['=', '!=', '<', '<=', '>', '>=', 'in', 'not_in']
    const conditions = Object.entries(samples)
      .flatMap(([key, value]) => operators.map((operator) => [key, operator, operator.endsWith('in') ? [value] : value] as const))
      .slice(0, MOST_CONDITIONS)
    const where: Record<string, Record<string, Json>> = {}
    for (const [key, operator, operand] of conditions) (where[key] ??= {})[operator] = operand
    expect(conditions).toHaveLength(MOST_CONDITIONS)
    await expectFiltered('article', where, none)
  })

  it(`takes ${MOST_VALUES} values, single ones and nulls included`, async () => {
    const ids = [101, null, ...Array.from({ length: MOST_VALUES - 3 }, (_, index) => 1000 + index)]
    await expectFiltered('article', { views: { '>=': 0 }, id: { in: ids } }, holds('id', (id) => id === 101))
  })

  it('takes U+FFFD as an ordinary character', async () => {
    await expectFiltered('article', { slug: { in: ['maple', '\ufffd'] } }, holds('slug', (slug) => slug === 'maple'))
  })
})

describe('where refused', () => {
  const refused: [string, string][] = [
    ['not JSON', '{"views":'],
    ['not JSON, a bare word', 'live'],
    ['not JSON, single quotes', "{'views':0}"],
    ['not JSON, a lone surrogate', '{"slug":"\\ud800"}'],
    ['not an object, a string', '"views"'],
    ['not an object, a number', '1'],
    ['not an object, true', 'true'],
    ['not an object, null', 'null'],
    ['not an object, an array', '[{"views":0}]'],
    ['not an object, an array of a name', '["views"]'],
    ['an unknown field', '{"nothingHere":1}'],
    ['a field in another case', '{"Title":"Alpha"}'],
    ['a field in snake case', '{"published_at":null}'],
    ['a field of another type', '{"pinned":true}'],
    ['type', '{"type":"article"}'],
    ['locale', '{"locale":"en"}'],
    ['uri', '{"uri":null}'],
    ['content', '{"content":"x"}'],
    ['a sort key', '{"-views":0}'],
    ['an operator in upper case', '{"views":{"IN":[0]}}'],
    ['==', '{"views":{"==":0}}'],
    ['<>', '{"views":{"<>":0}}'],
    ['like', '{"slug":{"like":"m%"}}'],
    ['eq', '{"views":{"eq":0}}'],
    ['an empty operator', '{"views":{"":0}}'],
    ['a valid operator beside an unknown one', '{"views":{">":0,"<<":40}}'],
    ['a list as the condition', '{"views":[0,20]}'],
    ['an empty list as the condition', '{"views":[]}'],
    ['an empty object as the condition', '{"views":{}}'],
    ['a list after =', '{"views":{"=":[0]}}'],
    ['a list after !=', '{"views":{"!=":[0]}}'],
    ['a list after <', '{"views":{"<":[20]}}'],
    ['an object after >=', '{"views":{">=":{"a":1}}}'],
    ['a list inside in', '{"views":{"in":[[0]]}}'],
    ['an object inside not_in', '{"slug":{"not_in":["maple",{"a":1}]}}'],
    ['null after <', '{"rating":{"<":null}}'],
    ['null after <=, on a required field', '{"views":{"<=":null}}'],
    ['null after >, on a moment', '{"publishedAt":{">":null}}'],
    ['null after >=, on a stamp', '{"createdAt":{">=":null}}'],
    ['a blank string after <, on an optional text', '{"blurb":{"<":""}}'],
    ['a fault after a good condition', '{"views":0,"nothingHere":1}'],
  ]

  it.each(refused)('is a 422 when %s', async (_name, where) => {
    expectRefusal(await listing('article', whereQuery(where)), 422)
  })

  it('is a 422 to a token too', async () => {
    expectRefusal(await listing('memo', whereQuery('{"nothingHere":1}'), as('admin')), 422)
  })
})
