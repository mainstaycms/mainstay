import { describe, expect, it } from 'vitest'
import { get } from './client.ts'
import { MOST_PER_PAGE, expectedPage, expectJson, expectListing, expectRefusal, expectSortedListing, listing, titleOrderOf } from './expect.ts'
import { defaultLocale, entriesOf, locales, payloadOf, readTypes, withoutIgnoredKeys, type Json, type Payload } from './seed.ts'

const handles = readTypes.filter((type) => type.public).map(({ handle }) => handle)
const otherLocale = locales[1]!
const idsOf = (handle: string, locale: string) => entriesOf(handle, locale).map(({ id }) => id)

const everyEntry = locales.flatMap((locale) => handles.flatMap((handle) => idsOf(handle, locale).map((id) => [locale, handle, id] as const)))
const everyMissingTranslation = locales.flatMap((locale) =>
  handles.flatMap((handle) => {
    const written = new Set(idsOf(handle, locale))
    const anywhere = new Set(locales.flatMap((other) => idsOf(handle, other)))
    return [...anywhere].filter((id) => !written.has(id)).map((id) => [locale, handle, id] as const)
  }),
)

it('has a seed in which each locale misses some entry the other has', () => {
  expect(new Set(everyMissingTranslation.map(([locale]) => locale))).toEqual(new Set(locales))
})

describe('GET /entries/{type}?locale=', () => {
  it.each(locales.flatMap((locale) => handles.map((handle) => [locale, handle] as const)))('lists in %s only the %s entries written in it, and counts only those', async (locale, handle) => {
    expectListing(await listing(handle, `?locale=${locale}`), expectedPage(handle, { locale }))
  })

  it.each([
    ['the last, partial page', 'page=2', { page: 2 }],
    ['a page past the last', 'page=3', { page: 3 }],
    ['a chosen page size', 'perPage=5&page=2', { perPage: 5, page: 2 }],
  ])('pages the translated entries: %s', async (_name, query, options) => {
    expectListing(await listing('article', `?locale=${otherLocale}&${query}`), expectedPage('article', { ...options, locale: otherLocale }))
  })

  it.each(['', '%20'])('reads the default locale for locale=%s', async (value) => {
    expectListing(await listing('article', `?locale=${value}`), expectedPage('article'))
  })

  it.each([`%20${otherLocale}%20`, `%C2%A0${otherLocale}`, `${otherLocale}%0A`, `%00${otherLocale}%00`])('trims locale=%s', async (value) => {
    expectListing(await listing('article', `?locale=${value}`), expectedPage('article', { locale: otherLocale }))
  })

  it('takes no locale from Accept-Language', async () => {
    const answer = await get('/entries/article', { 'Accept-Language': otherLocale })
    expectListing(answer, expectedPage('article'))
  })

  it.each([
    ['slug'],
    ['-slug'],
    ['blurb'],
    ['-blurb', 'views'],
    ['publishedOn'],
    ['-publishedOn', 'slug'],
    ['views', '-slug'],
    ['rating', 'blurb'],
    ['-featured', '-publishedOn'],
    ['createdAt'],
    ['-updatedAt'],
    ['-id'],
  ])(`orders articles in ${otherLocale} by %s`, async (...sort) => {
    await expectSortedListing('article', sort, undefined, otherLocale)
  })

  it.each([['title'], ['-title'], ['title', '-id'], ['-views', 'title']])(`orders articles in ${otherLocale} by %s, in the title order of the database`, async (...sort) => {
    await expectSortedListing('article', sort, await titleOrderOf('article', otherLocale), otherLocale)
  })

  it('keeps one order across pages of a locale', async () => {
    const sort = ['-blurb', 'views']
    for (const page of [1, 2, 3]) {
      const answer = await listing('article', `?locale=${otherLocale}&sort=${sort.join(',')}&perPage=7&page=${page}`)
      expectListing(answer, expectedPage('article', { sort, page, perPage: 7, locale: otherLocale }))
    }
  })
})

describe('GET /entries/{type}/{id}?locale=', () => {
  it.each(everyEntry)('serves in %s %s %i', async (locale, handle, id) => {
    const entry = entriesOf(handle, locale).find((candidate) => candidate.id === id)!
    const answer = await get(`/entries/${handle}/${id}?locale=${locale}`)
    expectJson(answer, 200)
    expect(withoutIgnoredKeys(answer.body as Json)).toEqual(payloadOf(handle, entry, locale))
  })

  it.each(everyMissingTranslation)('refuses in %s the untranslated %s %i with 404', async (locale, handle, id) => {
    expectRefusal(await get(`/entries/${handle}/${id}?locale=${locale}`), 404)
  })

  it('reads the default locale when none is sent', async () => {
    const [, handle, id] = everyMissingTranslation.find(([missingIn]) => missingIn === defaultLocale)!
    expectRefusal(await get(`/entries/${handle}/${id}`), 404)
  })

  it('never falls back to another locale for a field left unset', async () => {
    expect(((await get('/entries/article/102')).body as Payload).blurb).not.toBeNull()
    const translated = (await get(`/entries/article/102?locale=${otherLocale}`)).body as Payload
    expect([translated.blurb, translated.body, translated.publishedOn]).toEqual([null, null, null])
  })
})

describe('a locale that is not a content locale', () => {
  it.each(['de', 'NL', 'Nl', 'nl-NL', 'en_US', 'en,nl', '*', '0', 'null'])('refuses locale=%s with 422', async (locale) => {
    const query = `?locale=${encodeURIComponent(locale)}`
    expectRefusal(await listing('article', query), 422)
    expectRefusal(await get(`/entries/article/101${query}`), 422)
  })

  it.each([
    ['a type with no entries', '/entries/note?locale=de'],
    ['a page past the last', `/entries/article?locale=de&page=99&perPage=${MOST_PER_PAGE}`],
  ])('is refused for %s too', async (_name, path) => {
    expectRefusal(await get(path), 422)
  })

  it.each(['/', '/types', ...handles.map((handle) => `/types/${handle}`)])('is ignored by %s, as every locale is', async (path) => {
    const plain = await get(path)
    for (const locale of [otherLocale, 'de']) {
      const answer = await get(`${path}?locale=${locale}`)
      expectJson(answer, 200)
      expect(answer.body).toEqual(plain.body)
    }
  })
})
