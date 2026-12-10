import { describe, expect, it } from 'vitest'
import { get, post, send, type Answer } from './client.ts'
import { MOST_PER_PAGE, expectJson, expectListing, expectRefusal, expectUnauthenticated, expectedPage, listing } from './expect.ts'
import { entriesOf, locales, nobody, payloadOf, tokenSeeing, withoutIgnoredKeys, type Json, type Payload, type Reader } from './seed.ts'
import { admin, as, created, jsonOf, leavesAlone, totalOf, written } from './write.ts'

const [defaultLocale, otherLocale] = locales as [string, string]

/* The seed's terms, as content-model.md, "The fixture taxonomies", lists them. */
const RED = 1
const BLUE = 2
const GREEN = 3
const SCIENCE = 50
const ART = 51

/* The token that writes cards: every verb of `cards`, and no `manage` of any taxonomy. */
const cardWriter = as('admin_cards')

/* The readers the seeded guides are read as, and the deepest each may read. */
const readers: [string, Record<string, string>, Reader, number][] = [
  ['nobody', {}, nobody, 1],
  ['admin', admin, tokenSeeing(['tag']), 3],
  ['admin_terms', as('admin_terms'), tokenSeeing(['tag']), 3],
  ['admin_entries', as('admin_entries'), tokenSeeing([]), 3],
]

const seededReads = readers.flatMap(([name, headers, reader, most]) =>
  locales.flatMap((locale) => Array.from({ length: most + 1 }, (_unused, depth) => [name, locale, depth, headers, reader] as const)))

const read = async (path: string, headers: Record<string, string> = admin): Promise<Payload> => {
  const answer = await get(path, headers)
  expectJson(answer, 200)
  return withoutIgnoredKeys(answer.body) as Payload
}

const where = (handle: string, condition: unknown, { headers = {} as Record<string, string>, locale = defaultLocale } = {}) =>
  listing(handle, `?depth=0&perPage=${MOST_PER_PAGE}&locale=${locale}&where=${encodeURIComponent(typeof condition === 'string' ? condition : JSON.stringify(condition))}`, headers)

const ids = (listed: Answer) => (listed.body as { data: Payload[] }).data.map((payload) => payload.id)

const label = (title = 'Label', locale = defaultLocale) => created('label', { title }, { headers: as('admin_labels'), locale })

const card = (data: Record<string, unknown>, locale = defaultLocale) => created('card', { title: 'Card', ...data }, { headers: cardWriter, locale })

const createCard = (data: Record<string, unknown>, headers = cardWriter) =>
  post('/entries/card', JSON.stringify({ data: { title: 'Card', ...data } }), headers)

const patch = (handle: string, id: number, data: Record<string, unknown>, headers = cardWriter, locale?: string) =>
  send('PATCH', `/entries/${handle}/${id}`, JSON.stringify({ data, locale }), headers)

const trash = async (handle: string, id: number, headers = as('admin_labels')) => {
  expect((await send('DELETE', `/entries/${handle}/${id}`, null, headers)).status).toBe(204)
}

/* A card's terms as stored: what a read at depth 0 shows. */
const stored = async (id: number, locale = defaultLocale) => read(`/entries/card/${id}?depth=0&locale=${locale}`)

/* A 422 naming the fields at fault. A key may go on past the field's name into its value (`tags.1`);
   only the field it starts with is compared. */
const expectInvalidTerms = (answer: Answer, fields: string[]) => {
  expectJson(answer, 422)
  const errors = (answer.body as { errors: Record<string, string[]> }).errors
  expect([...new Set(Object.keys(errors).map((key) => key.split('.')[0]))].sort()).toEqual([...fields].sort())
  for (const messages of Object.values(errors)) expect(messages.length).toBeGreaterThan(0)
}

/* A refused create leaves no card in any locale. */
const refusedCreate = async (request: () => Promise<Answer>): Promise<Answer> => {
  const before = await Promise.all(locales.map((locale) => totalOf('card', locale)))
  const answer = await request()
  expect(await Promise.all(locales.map((locale) => totalOf('card', locale)))).toEqual(before)
  return answer
}

const tagRead = (id: number, locale: string, reader: Reader = nobody): Payload =>
  payloadOf('tag', entriesOf('tag', locale).find((entry) => entry.id === id)!, locale, reader, 0)

describe('declaring a taxonomy', () => {
  it('describes a taxonomy with the taxonomy shape and its fields, and a terms field as a list of ids', async () => {
    const tag = await read('/types/tag', {})
    expect(tag).toMatchObject({ handle: 'tag', shape: 'taxonomy', public: true })
    expect(Object.keys((tag.input as Payload).properties as Payload)).toEqual(['title', 'slug'])
    expect((await read('/types/topic')).shape).toBe('taxonomy')
    const terms = { type: 'array', items: { type: 'integer' } }
    expect(((await read('/types/card', {})).input as Payload).properties).toMatchObject({ tags: terms, labels: terms })
  })

  it('shows a term\'s internal fields only through manage of its taxonomy', async () => {
    expect(await read('/entries/tag/1', as('admin_terms'))).toMatchObject({ note: 'warm' })
    for (const key of ['admin_labels', 'admin_entries', 'admin_cards']) {
      expect(await read('/entries/tag/1', as(key))).not.toHaveProperty('note')
    }
  })

  it.each(['/types/topic', '/entries/topic', `/entries/topic/${SCIENCE}`])('refuses nobody a private taxonomy at %s with 401', async (path) => {
    expectUnauthenticated(await get(path))
  })
})

describe('reading terms', () => {
  it.each(seededReads)('as %s, in %s at depth %i, embeds the terms that may be read and leaves the rest ids', async (_name, locale, depth, headers, reader) => {
    for (const entry of entriesOf('guide', locale)) {
      expect(await read(`/entries/guide/${entry.id}?locale=${locale}&depth=${depth}`, headers)).toEqual(payloadOf('guide', entry, locale, reader, depth))
    }
    expectListing(await listing('guide', `?locale=${locale}&depth=${depth}`, headers), expectedPage('guide', { locale, internal: reader, depth }))
  })

  it('reads the terms at depth 0 as ids in the order written, the same in every locale', async () => {
    for (const locale of locales) expect(await read(`/entries/guide/2?depth=0&locale=${locale}`, {})).toMatchObject({ tags: [GREEN, RED], topics: [ART, SCIENCE] })
    expect(await read('/entries/guide/3?depth=0', {})).toMatchObject({ tags: [], topics: [] })
  })

  it('embeds a term in the locale read, leaves one not written there an id, and a private taxonomy\'s ids to nobody', async () => {
    const garden = await read(`/entries/guide/2?locale=${otherLocale}`, {})
    expect(garden.tags).toEqual([GREEN, tagRead(RED, otherLocale)])
    expect(garden.topics).toEqual([ART, SCIENCE])
    expect(((await read(`/entries/guide/2?locale=${otherLocale}`)).topics as Payload[]).map((topic) => topic.title)).toEqual(['Kunst', 'Wetenschap'])
  })
})

describe('where on terms', () => {
  const holding = (handle: string, condition: unknown, matching: number[], locale = defaultLocale) =>
    it(`lists the ${handle}s matching ${JSON.stringify(condition)} in ${locale}`, async () => {
      const expected = expectedPage(handle, { perPage: MOST_PER_PAGE, locale, depth: 0, matches: (entry) => matching.includes(entry.id) })
      expectListing(await where(handle, condition, { locale }), expected)
    })

  holding('guide', { tags: RED }, [1, 2])
  holding('guide', { tags: { '=': BLUE } }, [1, 4])
  holding('guide', { tags: { in: [GREEN, BLUE] } }, [1, 2, 4])
  holding('guide', { tags: { in: [] } }, [])
  holding('guide', { tags: { '=': RED, in: [GREEN] } }, [2])
  holding('guide', { tags: RED, topics: ART }, [2])
  holding('guide', { tags: BLUE, title: 'Sky' }, [4])
  holding('guide', { tags: 999 }, [])
  holding('guide', { topics: SCIENCE }, [1, 2])
  holding('guide', { tags: GREEN }, [2], otherLocale)
  holding('guide', { tags: BLUE }, [1], otherLocale)
  holding('tag', { slug: 'red' }, [RED])

  it.each([
    ['!=', { tags: { '!=': RED } }],
    ['not_in', { tags: { not_in: [RED] } }],
    ['<', { tags: { '<': 2 } }],
    ['<=', { tags: { '<=': 2 } }],
    ['>', { tags: { '>': 2 } }],
    ['>=', { tags: { '>=': 2 } }],
    ['null', { tags: null }],
    ['= null', { tags: { '=': null } }],
    ['null in a list', { tags: { in: [RED, null] } }],
    ['a blank string', { tags: ' ' }],
    ['a list', { tags: [RED] }],
    ['an empty object', { tags: {} }],
    ['0', { tags: 0 }],
    ['a negative id', { tags: -1 }],
    ['true', { tags: true }],
    ['a list after =', { tags: { '=': [RED] } }],
    ['a list in a list', { tags: { in: [[RED]] } }],
  ])('refuses %s on a terms field with 422', async (_name, condition) => {
    expectRefusal(await where('guide', condition), 422)
  })

  it.each(['tags', '-topics'])('refuses a sort by the terms field %s with 422', async (sort) => {
    expectRefusal(await listing('guide', `?sort=${sort}`), 422)
  })
})

describe('who may write terms', () => {
  it('creates a term as an entry of its taxonomy, with manage of it or of every taxonomy', async () => {
    for (const key of ['admin_labels', 'admin_terms', 'editor', 'admin']) {
      const answer = await post('/entries/label', JSON.stringify({ data: { title: ` By ${key} ` }, locale: otherLocale }), as(key))
      expectJson(answer, 201)
      const term = withoutIgnoredKeys(answer.body) as Payload
      expect(term).toMatchObject({ type: 'label', locale: otherLocale, uri: null, title: `By ${key}` })
      expect(await read(`/entries/label/${term.id}?locale=${otherLocale}`, {})).toEqual(term)
      expectRefusal(await get(`/entries/label/${term.id}`), 404)
    }
  })

  it('refuses nobody with 401', async () => {
    const before = await totalOf('label', defaultLocale)
    expectUnauthenticated(await post('/entries/label', JSON.stringify({ data: { title: 'No' } })))
    expect(await totalOf('label', defaultLocale)).toBe(before)
  })

  it.each(['writer', 'admin_cards', 'admin_entries', 'admin_other_verbs', 'viewer'])('refuses a create by %s, which holds no manage, with 403', async (key) => {
    const before = await totalOf('label', defaultLocale)
    const answer = await post('/entries/label', JSON.stringify({ data: { title: 'No' } }), as(key))
    expectRefusal(answer, 403)
    expect(answer.wwwAuthenticate).toBeNull()
    expect(await totalOf('label', defaultLocale)).toBe(before)
  })

  it('refuses manage of one taxonomy on another with 403', async () => {
    expectRefusal(await post('/entries/tag', JSON.stringify({ data: { title: 'No' } }), as('admin_labels')), 403)
  })

  it('lets any account managing the taxonomy update, translate and trash a term another created', async () => {
    const term = await created('label', { title: 'Shared' }, { headers: as('editor') })
    const answer = await patch('label', term.id as number, { title: 'Gedeeld' }, as('admin_labels'), otherLocale)
    expectJson(answer, 200)
    expect(withoutIgnoredKeys(answer.body)).toMatchObject({ id: term.id, locale: otherLocale, title: 'Gedeeld' })
    expect(await read(`/entries/label/${term.id}`, {})).toMatchObject({ title: 'Shared' })
    await trash('label', term.id as number, as('admin_terms'))
    expectRefusal(await get(`/entries/label/${term.id}`), 404)
  })

  it('refuses an update or a trash without manage with 403, changing nothing', async () => {
    const term = await label('Kept')
    for (const key of ['admin_cards', 'writer']) {
      expectRefusal(await leavesAlone('label', term.id as number, () => patch('label', term.id as number, { title: 'No' }, as(key))), 403)
      expectRefusal(await leavesAlone('label', term.id as number, () => send('DELETE', `/entries/label/${term.id}`, null, as(key))), 403)
    }
  })

  it('refuses a write to a card by a token that manages terms but not cards with 403', async () => {
    expectRefusal(await refusedCreate(() => createCard({ labels: [] }, as('admin_terms'))), 403)
  })
})

describe('writing a terms field', () => {
  it('stores the ids given in their order, needing no manage of the taxonomy, and answers them at depth 1', async () => {
    const first = await label('First')
    const answer = await createCard({ tags: [BLUE, RED, GREEN], labels: [first.id] })
    expectJson(answer, 201)
    const body = withoutIgnoredKeys(answer.body) as Payload
    expect(body.tags).toEqual([BLUE, RED, GREEN].map((id) => tagRead(id, defaultLocale, nobody)))
    expect(body.labels).toEqual([first])
    expect(await read(`/entries/card/${body.id}`, cardWriter)).toEqual(body)
    expect(await stored(body.id as number)).toMatchObject({ tags: [BLUE, RED, GREEN], labels: [first.id] })
  })

  it.each([
    ['left out', {}],
    ['null', { tags: null }],
    ['a blank string', { tags: ' ' }],
    ['an empty list', { tags: [] }],
  ])('stores an optional terms field %s as []', async (_name, data) => {
    const first = await label()
    expect(await stored((await card({ labels: [first.id], ...data })).id as number)).toMatchObject({ tags: [] })
  })

  it.each([
    ['left out', {}],
    ['null', { labels: null }],
    ['a blank string', { labels: '' }],
    ['an empty list', { labels: [] }],
  ])('refuses a required terms field %s with 422, writing nothing', async (_name, data) => {
    expectInvalidTerms(await refusedCreate(() => createCard(data)), ['labels'])
  })

  it('takes an id written with a point or an exponent as the id', async () => {
    const first = await label()
    const answer = await post('/entries/card', `{"data":${jsonOf({ title: 'Card', tags: written(`[${RED}.0,${GREEN}e0]`), labels: [first.id] })}}`, cardWriter)
    expectJson(answer, 201)
    expect(await stored((withoutIgnoredKeys(answer.body) as Payload).id as number)).toMatchObject({ tags: [RED, GREEN] })
  })

  it.each([
    ['a term twice', [RED, RED]],
    ['an id no term has', [999]],
    ['a term of another taxonomy', [SCIENCE]],
    ['a title', ['Red']],
    ['a term to create', [{ new: 'Pink' }]],
    ['a reference to several types', [{ type: 'tag', id: RED }]],
    ['null in the list', [null]],
    ['0', [0]],
    ['a negative id', [-1]],
    ['a fraction', [1.5]],
    ['true', [true]],
    ['a number', RED],
    ['a string', 'red'],
    ['an object', { type: 'tag', id: RED }],
  ])('refuses %s with 422, writing nothing', async (_name, tags) => {
    const first = await label()
    expectInvalidTerms(await refusedCreate(() => createCard({ tags, labels: [first.id] })), ['tags'])
  })

  it('refuses a trashed term with 422, and creates no term', async () => {
    const gone = await label('Gone')
    await trash('label', gone.id as number)
    const before = await totalOf('label', defaultLocale)
    expectInvalidTerms(await refusedCreate(() => createCard({ labels: [gone.id] })), ['labels'])
    expect(await totalOf('label', defaultLocale)).toBe(before)
  })

  it('takes a term not written in the locale of the write, which stays an id there', async () => {
    const first = await label()
    const written = await card({ tags: [GREEN], labels: [first.id] }, otherLocale)
    expect(written.tags).toEqual([GREEN])
    expect(written.labels).toEqual([first.id])
  })

  it('replaces the whole list on an update, keeps it where the field is left out, and shares it across locales', async () => {
    const [first, second] = [await label('One'), await label('Two')]
    const { id } = await card({ tags: [RED, BLUE], labels: [first.id] })
    const update = async (data: Record<string, unknown>, locale?: string) => expectJson(await patch('card', id as number, data, cardWriter, locale), 200)

    await update({ tags: [GREEN, RED, BLUE] })
    expect(await stored(id as number)).toMatchObject({ tags: [GREEN, RED, BLUE] })
    await update({ tags: [BLUE, GREEN, RED], labels: [second.id, first.id] })
    expect(await stored(id as number)).toMatchObject({ tags: [BLUE, GREEN, RED], labels: [second.id, first.id] })
    await update({ tags: [GREEN] })
    await update({ title: 'Kaart' }, otherLocale)
    for (const locale of locales) expect(await stored(id as number, locale)).toMatchObject({ tags: [GREEN], labels: [second.id, first.id] })
    await update({ tags: null })
    expect(await stored(id as number)).toMatchObject({ tags: [] })
    expectInvalidTerms(await leavesAlone('card', id as number, () => patch('card', id as number, { labels: [] })), ['labels'])
  })

  it('refuses a terms field on a global as a key it does not have', async () => {
    expectRefusal(await send('PUT', '/globals/banner', JSON.stringify({ data: { tags: [RED] }, locale: defaultLocale }), admin), 422)
  })

  it('keeps one whole list of updates racing on the field', async () => {
    const first = await label()
    const { id } = await card({ labels: [first.id] })
    const lists = [[RED], [BLUE, GREEN], [GREEN, RED, BLUE], []]
    const answers = await Promise.all(lists.map((tags) => patch('card', id as number, { tags })))
    for (const answer of answers) expectJson(answer, 200)
    expect(lists).toContainEqual((await stored(id as number)).tags)
  })
  it('lists by a term only the entries holding it, untranslated ones of the term included', async () => {
    const term = await label('Only', otherLocale)
    const holders = [await card({ labels: [term.id] }), await card({ labels: [term.id], tags: [RED] })]
    await card({ labels: [(await label()).id] })
    expect(ids(await where('card', { labels: term.id }))).toEqual(holders.map(({ id }) => id))
    expect(ids(await where('card', { labels: term.id, tags: RED }))).toEqual([holders[1]!.id])
  })
})

describe('trashing a term', () => {
  it('leaves every entry holding it as it was, its id in place, embedded nowhere and found by no where', async () => {
    const [kept, gone] = [await label('Kept'), await label('Gone')]
    const { id } = await card({ labels: [gone.id, kept.id] })
    const before = await stored(id as number)
    await trash('label', gone.id as number)

    expect(await stored(id as number)).toEqual(before)
    expect((await read(`/entries/card/${id}`, {})).labels).toEqual([gone.id, kept])
    expect(ids(await where('card', { labels: gone.id }))).toEqual([])
    expect(ids(await where('card', { labels: { in: [gone.id, kept.id] } }))).toEqual([id])
  })

  it('lets an update give back a trashed term it holds, in any order, and refuses it anywhere else', async () => {
    const [kept, gone] = [await label('Kept'), await label('Gone')]
    const { id } = await card({ labels: [kept.id, gone.id] })
    const other = await card({ labels: [kept.id] })
    await trash('label', gone.id as number)

    expectJson(await patch('card', id as number, { labels: [gone.id, kept.id] }), 200)
    expect(await stored(id as number)).toMatchObject({ labels: [gone.id, kept.id] })
    expectInvalidTerms(await leavesAlone('card', other.id as number, () => patch('card', other.id as number, { labels: [kept.id, gone.id] })), ['labels'])
    expectJson(await patch('card', id as number, { labels: [kept.id] }), 200)
    expectInvalidTerms(await leavesAlone('card', id as number, () => patch('card', id as number, { labels: [kept.id, gone.id] })), ['labels'])
  })

  it('shows a term updated since as it now is, changing nothing of the entry holding it', async () => {
    const term = await label('Before')
    const { id } = await card({ labels: [term.id] })
    const before = await stored(id as number)
    expectJson(await patch('label', term.id as number, { title: 'After' }, as('admin_labels')), 200)
    expect(await stored(id as number)).toEqual(before)
    expect(((await read(`/entries/card/${id}`, {})).labels as Json[])[0]).toMatchObject({ id: term.id, title: 'After' })
  })

})
