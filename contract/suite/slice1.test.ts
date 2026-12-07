import { describe, expect, it } from 'vitest'
import { get, type Answer } from './client.ts'
import { descriptionOf, entriesOf, locale, normalizedDescription, pageOf, payloadOf, sortedEntries, types, withoutIgnoredKeys, type Json, type Payload } from './seed.ts'

const DEFAULT_PER_PAGE = 15
const MOST_PER_PAGE = 100

const expectJson = (answer: Answer, status: number) => {
  expect(answer.status).toBe(status)
  expect(answer.contentType).toMatch(/^application\/json\b/)
}

/* A malformed id never reaches an operation, so what words its 404 is the router's. */
const expectRefusal = (answer: Answer, status: number, { messageIsWorded = true } = {}) => {
  expectJson(answer, status)
  const body = answer.body as Payload
  expect(Object.keys(body)).toEqual(['message'])
  expect(typeof body.message).toBe('string')
  if (messageIsWorded) expect(body.message).not.toBe('')
}

const expectedPage = (handle: string, { sort = [] as string[], page = 1, perPage = DEFAULT_PER_PAGE, titleOrder = undefined as string[] | undefined } = {}) => {
  const total = entriesOf(handle).length
  return {
    data: pageOf(sortedEntries(handle, sort, titleOrder), page, perPage).map((entry) => payloadOf(handle, entry)),
    meta: { page, perPage, total, lastPage: Math.max(1, Math.ceil(total / perPage)) },
  }
}

const listing = async (handle: string, query: string) => get(`/entries/${handle}${query}`)

const expectListing = (answer: Answer, expected: ReturnType<typeof expectedPage>) => {
  expectJson(answer, 200)
  expect(Object.keys(answer.body as Payload).sort()).toEqual(['data', 'meta'])
  expect(withoutIgnoredKeys(answer.body)).toEqual(expected)
}

/* The order the database under test gives titles, which every other sort by title must agree with. */
const titleOrderOf = async (handle: string): Promise<string[]> => {
  const answer = await listing(handle, `?sort=title&perPage=${MOST_PER_PAGE}`)
  expectJson(answer, 200)
  return (answer.body as { data: Payload[] }).data.map((payload) => payload.title as string)
}

const expectSortedListing = async (handle: string, sort: string[], titleOrder?: string[]) => {
  const answer = await listing(handle, `?sort=${sort.join(',')}&perPage=${MOST_PER_PAGE}`)
  expectListing(answer, expectedPage(handle, { sort, perPage: MOST_PER_PAGE, titleOrder }))
}

describe('GET /', () => {
  it('names the app and its version', async () => {
    const answer = await get('/')
    expectJson(answer, 200)
    const body = answer.body as Payload
    expect(Object.keys(body).sort()).toEqual(['name', 'version'])
    expect(body.name).toBe('mainstay')
    expect(typeof body.version).toBe('string')
    expect(body.version).not.toBe('')
  })
})

describe('GET /types', () => {
  it('lists every declared type, in declaration order', async () => {
    const answer = await get('/types')
    expectJson(answer, 200)
    const body = answer.body as { data: Payload[] }
    expect(Object.keys(body)).toEqual(['data'])
    expect(withoutIgnoredKeys(body.data).map(normalizedDescription)).toEqual(types.map(({ handle }) => normalizedDescription(descriptionOf(handle))))
  })

  it.each(types.map(({ handle }) => handle))('describes %s at /types/{type}', async (handle) => {
    const answer = await get(`/types/${handle}`)
    expectJson(answer, 200)
    expect(normalizedDescription(withoutIgnoredKeys(answer.body) as Payload)).toEqual(normalizedDescription(descriptionOf(handle)))
  })

  it('refuses an unknown type with 404', async () => {
    expectRefusal(await get('/types/nope'), 404)
  })
})

describe('GET /entries/{type}', () => {
  it('pages 15 to a page, ordered by id, by default', async () => {
    expectListing(await listing('article', ''), expectedPage('article'))
  })

  it.each([
    ['the last, partial page', 'page=2', { page: 2 }],
    ['a page past the last, which is empty', 'page=3', { page: 3 }],
    ['a chosen page size', 'perPage=10', { perPage: 10 }],
    ['the third of a chosen size', 'perPage=10&page=3', { perPage: 10, page: 3 }],
    ['one entry a page', 'perPage=1&page=27', { perPage: 1, page: 27 }],
    ['the most a page holds', `perPage=${MOST_PER_PAGE}`, { perPage: MOST_PER_PAGE }],
    ['an empty page and perPage fall back to the defaults', 'page=&perPage=', {}],
  ])('serves %s', async (_name, query, options) => {
    expectListing(await listing('article', `?${query}`), expectedPage('article', options))
  })

  /* JSON.parse reads these as the nearest double, so the page asked for is compared as one. */
  it.each(['9223372036854775807', '92233720368547758'])('serves page %s as an empty page with the totals of the type', async (page) => {
    const { meta } = expectedPage('article', { perPage: MOST_PER_PAGE })
    expectListing(await listing('article', `?page=${page}&perPage=${MOST_PER_PAGE}`), { data: [], meta: { ...meta, page: Number(page) } })
  })

  it('serves the other type, scoped to its own entries', async () => {
    expectListing(await listing('blog_post', ''), expectedPage('blog_post'))
  })

  it('serves a type with no entries as one empty page', async () => {
    const answer = await listing('note', '')
    expectListing(answer, { data: [], meta: { page: 1, perPage: DEFAULT_PER_PAGE, total: 0, lastPage: 1 } })
  })

  it('refuses an unknown type with 404', async () => {
    expectRefusal(await listing('nope', ''), 404)
  })

  describe('sort', () => {
    it.each([
      ['id'],
      ['-id'],
      ['slug'],
      ['-slug'],
      ['views'],
      ['-views'],
      ['views', 'slug'],
      ['views', '-slug'],
      ['rating'],
      ['-rating'],
      ['rating', '-views', 'id'],
      ['featured', '-id'],
      ['-featured', 'slug'],
      ['reviewed'],
      ['-reviewed', 'id'],
      ['blurb'],
      ['-blurb', 'views'],
      ['featured', 'blurb'],
      ['featured', '-blurb'],
      ['publishedOn'],
      ['-publishedOn', 'slug'],
      ['publishedAt'],
      ['-publishedAt'],
      ['createdAt'],
      ['-createdAt'],
      ['updatedAt', '-createdAt'],
      ['-updatedAt', '-id'],
      ['status'],
      ['-status'],
      ['status', '-slug'],
    ])('orders articles by %s', async (...sort) => {
      await expectSortedListing('article', sort)
    })

    it('orders titles of one letter case alphabetically, and identical titles by id', async () => {
      const titleOrder = await titleOrderOf('article')
      for (const sameCaseWord of [/^[A-Z][a-z]+$/, /^[a-z]+$/]) {
        const words = titleOrder.filter((title) => sameCaseWord.test(title))
        expect(words.length).toBeGreaterThan(1)
        expect(words).toEqual([...words].sort())
      }
      await expectSortedListing('article', ['title'], titleOrder)
    })

    it.each([
      ['-title'],
      ['title', '-id'],
      ['views', '-title'],
      ['-views', 'title'],
      ['-featured', 'title'],
      ['-publishedOn', 'title'],
      ['status', '-title'],
    ])('orders articles by %s, in the title order of the database', async (...sort) => {
      await expectSortedListing('article', sort, await titleOrderOf('article'))
    })

    it('keeps one order across pages', async () => {
      const sort = ['-views', 'rating']
      const pages = await Promise.all([1, 2, 3, 4].map((page) => listing('article', `?sort=${sort.join(',')}&perPage=7&page=${page}`)))
      pages.forEach((answer, index) => expectListing(answer, expectedPage('article', { sort, perPage: 7, page: index + 1 })))
      const ids = pages.flatMap((answer) => (answer.body as { data: Payload[] }).data.map((payload) => payload.id))
      expect(new Set(ids).size).toBe(entriesOf('article').length)
    })

    it('orders the other type, with a tie on title', async () => {
      const titleOrder = await titleOrderOf('blog_post')
      await expectSortedListing('blog_post', ['title'], titleOrder)
      await expectSortedListing('blog_post', ['-title'], titleOrder)
      await expectSortedListing('blog_post', ['-words'])
    })

    it.each(['%C2%A0', '%E2%80%83'])('trims the Unicode whitespace %s around a key', async (space) => {
      expectListing(await listing('article', `?sort=${space}-slug${space}`), expectedPage('article', { sort: ['-slug'] }))
    })

    it('trims keys and drops empty ones, as an absent sort', async () => {
      const spaced = encodeURIComponent(' -views , ,slug ,')
      expectListing(await listing('article', `?sort=${spaced}`), expectedPage('article', { sort: ['-views', 'slug'] }))
      expectListing(await listing('article', '?sort='), expectedPage('article'))
      expectListing(await listing('article', `?sort=${encodeURIComponent(' , ')}`), expectedPage('article'))
    })
  })

  describe('refuses with 422', () => {
    it.each(['0', '-1', 'abc', '1.5', '1e1', 'true'])('page=%s', async (page) => {
      expectRefusal(await listing('article', `?page=${encodeURIComponent(page)}`), 422)
    })

    it.each(['0', '-1', 'abc', '1.5', '1e1', '101', '1000'])('perPage=%s', async (perPage) => {
      expectRefusal(await listing('article', `?perPage=${encodeURIComponent(perPage)}`), 422)
    })

    it.each([
      ['a field there is none of', 'nope'],
      ['a descending one there is none of', '-nope'],
      ['a bare minus', '-'],
      ['uri, which is in a payload and not sortable', 'uri'],
      ['type', 'type'],
      ['locale', 'locale'],
      ['content, which slice 1 does not have', 'content'],
      ['a key named twice', 'title,title'],
      ['a key named twice in both directions', 'views,-views'],
      ['id named twice', 'id,-id'],
      ['one bad key among good ones', 'title,nope'],
      ['the wrong case', 'Title'],
      ['a field of another type', 'words'],
    ])('sort by %s', async (_name, sort) => {
      expectRefusal(await listing('article', `?sort=${encodeURIComponent(sort)}`), 422)
    })

    /* A semicolon is no separator: the value is taken whole, so it is a bad key or a bad number. */
    it.each([
      ['sort', 'title;drop'],
      ['sort', 'title;-views'],
      ['page', '2;3'],
      ['perPage', '10;5'],
    ])('%s=%s, with the semicolon left raw', async (name, value) => {
      expectRefusal(await listing('article', `?${name}=${value}`), 422)
    })
  })
})

describe('GET /entries/{type}/{id}', () => {
  const everyEntry = types.flatMap(({ handle }) => entriesOf(handle).map((entry) => [handle, entry.id] as const))

  it.each(everyEntry)('serves %s %i', async (handle, id) => {
    const entry = entriesOf(handle).find((candidate) => candidate.id === id)!
    const answer = await get(`/entries/${handle}/${id}`)
    expectJson(answer, 200)
    expect(withoutIgnoredKeys(answer.body as Json)).toEqual(payloadOf(handle, entry))
  })

  it('serves the same payload a listing holds', async () => {
    const listed = (await listing('article', '?perPage=1')).body as { data: Payload[] }
    expect(withoutIgnoredKeys((await get('/entries/article/101')).body)).toEqual(withoutIgnoredKeys(listed.data[0] as Json))
  })

  it.each([
    ['an id nothing has', 'article/999'],
    ['the id 0', 'article/0'],
    ['another type\'s id', 'blog_post/101'],
    ['the other way round', 'article/1'],
    ['an unknown type', 'nope/101'],
  ])('refuses %s with 404', async (_name, path) => {
    expectRefusal(await get(`/entries/${path}`), 404)
  })

  it.each([
    ['an id that is not a number', 'article/abc'],
    ['a negative id', 'article/-1'],
    ['a fractional id', 'article/1.5'],
    ['an id in exponent notation', 'article/1e2'],
    ['an id with a sign', 'article/+101'],
    ['a slug where the id goes', 'article/article-1'],
    ['an unknown type and a bad id', 'nope/nope'],
  ])('refuses %s with 404, in the router\'s words', async (_name, path) => {
    expectRefusal(await get(`/entries/${path}`), 404, { messageIsWorded: false })
  })

  describe('with a type segment no handle can be', () => {
    const paths = (segment: string) => [`/types/${segment}`, `/entries/${segment}`, `/entries/${segment}/101`]

    it.each(['%00', 'a%00b'].flatMap(paths))('refuses %s with 404', async (path) => {
      expectRefusal(await get(path), 404)
    })

    it.each(['%ff', 'a%ffb', '%c3'].flatMap(paths))('refuses invalid UTF-8 in %s with 400, in the router\'s words', async (path) => {
      expectRefusal(await get(path), 400, { messageIsWorded: false })
    })
  })

  it('reads every entry as locale en with no uri', async () => {
    const payload = (await get('/entries/article/101')).body as Payload
    expect(payload.locale).toBe(locale)
    expect(payload.uri).toBeNull()
    expect(payload.type).toBe('article')
  })
})
