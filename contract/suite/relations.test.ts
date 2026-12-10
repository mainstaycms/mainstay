import { describe, expect, it } from 'vitest'
import { get, post, send, type Answer } from './client.ts'
import { MOST_PER_PAGE, expectJson, expectListing, expectRefusal, expectedPage, listing } from './expect.ts'
import { DEFAULT_DEPTH, entriesOf, locales, nobody, payloadOf, tokenSeeing, withoutIgnoredKeys, type Json, type Payload, type Reader } from './seed.ts'
import { MINIMAL, admin, as, created, jsonOf, written } from './write.ts'

const [defaultLocale, otherLocale] = locales as [string, string]

/* The depths a read may ask for, by who asks. */
const MOST_DEPTH_FOR_NOBODY = 1
const MOST_DEPTH_FOR_A_TOKEN = 3

/* The readers the seeded relations are read as: nobody, a token seeing every internal field, and one
   seeing none of person's or dossier's. */
const readers: [string, Record<string, string>, Reader, number][] = [
  ['nobody', {}, nobody, MOST_DEPTH_FOR_NOBODY],
  ['admin', admin, tokenSeeing(['person', 'dossier']), MOST_DEPTH_FOR_A_TOKEN],
  ['admin_blog', as('admin_blog'), tokenSeeing(['blog_post']), MOST_DEPTH_FOR_A_TOKEN],
]

const seededReads = readers.flatMap(([name, headers, reader, most]) =>
  ['story', 'person'].flatMap((handle) => locales.flatMap((locale) =>
    Array.from({ length: most + 1 }, (_unused, depth) => [name, handle, locale, depth, headers, reader] as const))))

const read = async (path: string, headers: Record<string, string> = admin): Promise<Payload> => {
  const answer = await get(path, headers)
  expectJson(answer, 200)
  return withoutIgnoredKeys(answer.body) as Payload
}

const sample = (title = 'Target', locale = defaultLocale) => created('sample', { ...MINIMAL, title }, { locale })
const scrap = (title = 'Hidden') => created('scrap', { title })

const trash = async (handle: string, id: number) => {
  expect((await send('DELETE', `/entries/${handle}/${id}`, null, admin)).status).toBe(204)
}

const createLink = (data: Record<string, unknown>, headers = admin) =>
  post('/entries/link', JSON.stringify({ data: { title: 'Link', ...data } }), headers)

const patchLink = (id: number, data: Record<string, unknown>) =>
  send('PATCH', `/entries/link/${id}`, JSON.stringify({ data }), admin)

const linked = async (data: Record<string, unknown>, headers = admin): Promise<Payload> => {
  const answer = await createLink(data, headers)
  expectJson(answer, 201)
  return withoutIgnoredKeys(answer.body) as Payload
}

/* A 422 naming the fields at fault. A key may go on past the field's name into its value
   (`many.2`, `either.id`); only the field it starts with is compared. */
const expectInvalidRelation = (answer: Answer, fields: string[]) => {
  expectJson(answer, 422)
  const errors = (answer.body as { errors: Record<string, string[]> }).errors
  expect([...new Set(Object.keys(errors).map((key) => key.split('.')[0]))].sort()).toEqual([...fields].sort())
  for (const messages of Object.values(errors)) expect(messages.length).toBeGreaterThan(0)
}

const ids = (listed: Answer) => (listed.body as { data: Payload[] }).data.map((payload) => payload.id)

const where = (handle: string, condition: unknown, headers = admin) =>
  listing(handle, `?depth=0&perPage=${MOST_PER_PAGE}&where=${encodeURIComponent(JSON.stringify(condition))}`, headers)

describe('reading seeded relations', () => {
  it.each(seededReads)('as %s, %s in %s at depth %i, embeds what may be read and leaves the rest a reference', async (_name, handle, locale, depth, headers, reader) => {
    for (const entry of entriesOf(handle, locale)) {
      expect(await read(`/entries/${handle}/${entry.id}?locale=${locale}&depth=${depth}`, headers)).toEqual(payloadOf(handle, entry, locale, reader, depth))
    }
    expectListing(await listing(handle, `?locale=${locale}&depth=${depth}`, headers), expectedPage(handle, { locale, internal: reader, depth }))
  })

  it.each([['', 'none'], ['depth=', 'an empty one']])('reads to depth 1 with %s', async (query) => {
    expect(DEFAULT_DEPTH).toBe(1)
    expect(await read(`/entries/story/1?${query}`, {})).toEqual(await read('/entries/story/1?depth=1', {}))
  })

  it('reads a reference at depth 0 as stored: an id, or a type and an id where the field has several types', async () => {
    const story = await read('/entries/story/1?depth=0', {})
    expect(story).toMatchObject({ author: 1, editors: [3, 1], file: 1, refs: [{ type: 'story', id: 2 }, { type: 'person', id: 2 }, { type: 'story', id: 1 }] })
  })

  it('keeps a list in the order written, and embeds the same entry wherever it is named', async () => {
    const story = await read('/entries/story/1', {})
    expect((story.editors as Payload[]).map((editor) => editor.id)).toEqual([3, 1])
    expect((story.editors as Payload[])[1]).toEqual(story.author)
  })

  it('follows a cycle only as deep as asked', async () => {
    const story = await read('/entries/story/1?depth=3')
    const levels = [story]
    for (let level = 1; level <= 3; level++) levels.push((levels[level - 1]!.refs as Payload[])[2]!)
    expect(levels.map(({ id }) => id)).toEqual([1, 1, 1, 1])
    expect((levels[3]!.refs as Json[])[2]).toEqual({ type: 'story', id: 1 })
  })

  it('embeds an entry in the locale read, and leaves one not written there a reference', async () => {
    const story = await read(`/entries/story/1?locale=${otherLocale}`, {})
    expect(story.editors).toEqual([3, payloadOf('person', entriesOf('person', otherLocale).find(({ id }) => id === 1)!, otherLocale, nobody, 0)])
    expect((await read(`/entries/story/2?locale=${otherLocale}`, {})).author).toBe(3)
  })

  it('leaves a private target a reference to nobody, the same as at depth 0, and embeds it for a token', async () => {
    expect((await read('/entries/story/1', {})).file).toBe(1)
    expect((await read('/entries/story/1?depth=0', {})).file).toBe(1)
    expect((await read('/entries/story/1')).file).toMatchObject({ id: 1, type: 'dossier', secret: 'oak' })
  })

  it('shows an embedded entry\'s internal fields only to a reader who sees that type\'s', async () => {
    const story = await read('/entries/story/1', as('admin_blog'))
    expect(story.author).not.toHaveProperty('rate')
    expect(story.file).not.toHaveProperty('secret')
    expect(((await read('/entries/story/1', admin)).author as Payload).rate).toBe(40)
  })
})

describe('the depth asked for', () => {
  it.each(['-1', 'abc', '1.5', '1e1', 'true'])('refuses depth=%s with 422', async (depth) => {
    for (const path of [`/entries/story/1?depth=${depth}`, `/entries/story?depth=${depth}`]) expectRefusal(await get(path, admin), 422)
  })

  it.each([
    ['nobody', {}, MOST_DEPTH_FOR_NOBODY],
    ['a token', admin, MOST_DEPTH_FOR_A_TOKEN],
    ['a token with no capability', as('viewer'), MOST_DEPTH_FOR_A_TOKEN],
  ])('lets %s read to its most and refuses one deeper with 422', async (_name, headers, most) => {
    for (const path of ['/entries/story/1', '/entries/story']) {
      expectJson(await get(`${path}?depth=${most}`, headers), 200)
      expectRefusal(await get(`${path}?depth=${most + 1}`, headers), 422)
    }
  })
})

describe('writing a relation', () => {
  it('stores what is given and answers it at depth 1, as a read does', async () => {
    const [first, second] = [await sample('First'), await sample('Second')]
    const hidden = await scrap()
    const link = await linked({ lead: first.id, either: { type: 'scrap', id: hidden.id }, many: [second.id, first.id], mixed: [{ type: 'scrap', id: hidden.id }, { type: 'sample', id: second.id }] })
    expect(link).toMatchObject({ lead: first, either: hidden, many: [second, first], mixed: [hidden, second] })
    expect(await read(`/entries/link/${link.id}`)).toEqual(link)
    expect(await read(`/entries/link/${link.id}?depth=0`)).toMatchObject({
      lead: first.id, either: { type: 'scrap', id: hidden.id }, many: [second.id, first.id], mixed: [{ type: 'scrap', id: hidden.id }, { type: 'sample', id: second.id }],
    })
  })

  it('embeds a target without the internal fields the writer may not see', async () => {
    const target = await sample()
    const link = await linked({ lead: target.id }, as('admin_links'))
    const { secret: _secret, tier: _tier, ...seen } = target
    expect(link.lead).toEqual(seen)
  })

  it('leaves a private target a reference to nobody', async () => {
    const [target, hidden] = [await sample(), await scrap()]
    const link = await linked({ lead: target.id, either: { type: 'scrap', id: hidden.id } })
    expect((await read(`/entries/link/${link.id}`, {})).either).toEqual({ type: 'scrap', id: hidden.id })
  })

  it('holds null and empty lists for what is left out, null or blank', async () => {
    const target = await sample()
    const empty = { either: null, many: [], mixed: [] }
    expect(await linked({ lead: target.id })).toMatchObject(empty)
    expect(await linked({ lead: target.id, either: null, many: null, mixed: null })).toMatchObject(empty)
    expect(await linked({ lead: target.id, either: '  ', many: '', mixed: [] })).toMatchObject(empty)
  })

  it('takes an id written with a point, as an integer field does', async () => {
    const target = await sample()
    const answer = await post('/entries/link', `{"data":${jsonOf({ title: 'Link', lead: written(`${target.id}.0`) })}}`, admin)
    expectJson(answer, 201)
    expect((answer.body as Payload).lead).toMatchObject({ id: target.id })
  })

  it('takes a target not written in the locale of the write, which then reads as a reference', async () => {
    const dutch = await sample('Doel', otherLocale)
    expect((await linked({ lead: dutch.id })).lead).toBe(dutch.id)
  })

  const MANY_WRITES_MS = 120_000

  it('takes a list of 100 entries, in order', async () => {
    const lead = await sample()
    const targets: number[] = []
    for (let index = 0; index < 100; index++) targets.push((await sample(`Many ${index}`)).id as number)
    const shuffled = [...targets].reverse()
    expect((await read(`/entries/link/${(await linked({ lead: lead.id, many: shuffled })).id}?depth=0`)).many).toEqual(shuffled)
  }, MANY_WRITES_MS)

  it.each([
    ['left out', {}],
    ['null', { lead: null }],
    ['blank', { lead: ' \t ' }],
    ['an empty list', { lead: [] }],
  ])('refuses a required relation %s', async (_name, data) => {
    expectInvalidRelation(await createLink(data), ['lead'])
  })

  it.each([
    ['zero', { lead: 0 }],
    ['a negative id', { lead: -1 }],
    ['a fraction', { lead: 1.5 }],
    ['true', { lead: true }],
    ['a word', { lead: 'first' }],
    ['a list on a relation to one', { lead: [1] }],
    ['a type and an id on a relation to one type', { lead: { type: 'sample', id: 1 } }],
    ['an object on a list', { many: { first: 1 } }],
    ['a number on a list', { many: 1 }],
    ['null in a list', { many: [null] }],
    ['a type and an id in a list of one type', { many: [{ type: 'sample', id: 1 }] }],
    ['an id where a type and an id go', { either: 1 }],
    ['an empty object', { either: {} }],
    ['an empty list where one goes', { either: [] }],
    ['no id', { either: { type: 'sample' } }],
    ['no type', { either: { id: 1 } }],
    ['a key beyond type and id', { either: { type: 'sample', id: 1, title: 'x' } }],
    ['a type the field does not name', { either: { type: 'article', id: 101 } }],
    ['a type in another case', { either: { type: 'Sample', id: 1 } }],
    ['an id where a list of types and ids goes', { mixed: [1] }],
  ])('refuses %s with 422 naming the field', async (_name, data) => {
    const target = await sample()
    expectInvalidRelation(await createLink({ lead: target.id, ...data }), Object.keys(data))
  })

  it('refuses an entry named twice in one list', async () => {
    const [first, second] = [await sample(), await sample()]
    expectInvalidRelation(await createLink({ lead: first.id, many: [first.id, second.id, first.id] }), ['many'])
    expectInvalidRelation(await createLink({ lead: first.id, mixed: [{ type: 'sample', id: first.id }, { id: first.id, type: 'sample' }] }), ['mixed'])
  })

  it('refuses a target that is not there, or is trashed, naming the field, and writes nothing', async () => {
    const [target, gone, hiddenGone] = [await sample(), await sample(), await scrap()]
    await trash('sample', gone.id as number)
    await trash('scrap', hiddenGone.id as number)
    const before = (await listing('link', '?perPage=1', admin)).body
    for (const [data, field] of [
      [{ lead: 999999 }, 'lead'],
      [{ lead: gone.id }, 'lead'],
      [{ lead: target.id, either: { type: 'scrap', id: 999999 } }, 'either'],
      [{ lead: target.id, either: { type: 'scrap', id: hiddenGone.id } }, 'either'],
      [{ lead: target.id, many: [target.id, gone.id] }, 'many'],
      [{ lead: target.id, mixed: [{ type: 'sample', id: gone.id }] }, 'mixed'],
    ] as const) expectInvalidRelation(await createLink(data), [field])
    expect((await listing('link', '?perPage=1', admin)).body).toEqual(before)
  })
})

describe('updating a relation', () => {
  it('replaces a list whole, keeps what is left out and clears what is null', async () => {
    const [first, second, third] = [await sample(), await sample(), await sample()]
    const link = await linked({ lead: first.id, either: { type: 'sample', id: first.id }, many: [first.id, second.id] })
    const answer = await patchLink(link.id as number, { many: [third.id, first.id], either: null })
    expectJson(answer, 200)
    expect(withoutIgnoredKeys(answer.body)).toEqual(await read(`/entries/link/${link.id}`))
    expect(await read(`/entries/link/${link.id}?depth=0`)).toMatchObject({ lead: first.id, either: null, many: [third.id, first.id], mixed: [] })
    expectInvalidRelation(await patchLink(link.id as number, { lead: null }), ['lead'])
  })

  it('takes back a reference the field holds to a target trashed since, and no other to it', async () => {
    const [first, second] = [await sample(), await sample()]
    const link = await linked({ lead: first.id, many: [first.id, second.id] })
    await trash('sample', second.id as number)
    expectJson(await patchLink(link.id as number, { many: [second.id, first.id] }), 200)
    expect((await read(`/entries/link/${link.id}`)).many).toEqual([second.id, first])
    expectInvalidRelation(await patchLink(link.id as number, { lead: second.id }), ['lead'])
    expectInvalidRelation(await patchLink(link.id as number, { mixed: [{ type: 'sample', id: second.id }] }), ['mixed'])
  })
})

describe('trashing a target', () => {
  it('leaves the entries pointing at it as they were, reading it as a reference', async () => {
    const [target, kept] = [await sample(), await sample()]
    const link = await linked({ lead: target.id, many: [kept.id, target.id] })
    const before = await read(`/entries/link/${link.id}?depth=0`)
    await trash('sample', target.id as number)
    expect(await read(`/entries/link/${link.id}?depth=0`)).toEqual(before)
    expect(await read(`/entries/link/${link.id}`)).toMatchObject({ updatedAt: before.updatedAt, lead: target.id, many: [kept, target.id] })
    expect(ids(await where('link', { lead: target.id }))).toEqual([link.id])
  })

  it('reads to nobody as a private target does: a reference, whatever became of it', async () => {
    const [target, kept, gone] = [await sample(), await scrap(), await scrap()]
    const links = [await linked({ lead: target.id, either: { type: 'scrap', id: kept.id } }), await linked({ lead: target.id, either: { type: 'scrap', id: gone.id } })]
    await trash('scrap', gone.id as number)
    const [keptRead, goneRead] = await Promise.all(links.map(({ id }) => read(`/entries/link/${id}`, {})))
    expect([keptRead!.either, goneRead!.either]).toEqual([{ type: 'scrap', id: kept.id }, { type: 'scrap', id: gone.id }])
  })
})

describe('where on a relation', () => {
  it.each([
    [{ author: 1 }, [1]],
    [{ author: { '!=': 1 } }, [2]],
    [{ author: { in: [1, 3] } }, [1, 2]],
    [{ author: { not_in: [1] } }, [2]],
    [{ author: null }, [3]],
    [{ file: { '!=': null } }, [1, 2]],
    [{ file: { in: [2, null] } }, [2, 3]],
  ])('filters story by the id stored: %j', async (condition, expected) => {
    const answer = await where('story', condition, {})
    expectJson(answer, 200)
    expect(ids(answer)).toEqual(expected)
  })

  it('finds the entries pointing at one of its own', async () => {
    const [first, second] = [await sample(), await sample()]
    const links = [await linked({ lead: first.id }), await linked({ lead: second.id }), await linked({ lead: first.id })]
    expect(ids(await where('link', { lead: first.id }))).toEqual([links[0]!.id, links[2]!.id])
    expect(ids(await where('link', { lead: { in: [second.id] } }))).toEqual([links[1]!.id])
    expect(ids(await where('link', { lead: { not_in: [first.id] } }))).not.toContain(links[0]!.id)
  })

  it.each([
    ['zero', 'story', { author: 0 }],
    ['a negative id', 'story', { author: -1 }],
    ['true', 'story', { author: true }],
    ['a list as the value', 'story', { author: { '=': [1] } }],
    ['an object as the value', 'story', { author: { '=': { id: 1 } } }],
    ['a list of one type', 'story', { editors: 1 }],
    ['a list of several types', 'story', { refs: { type: 'story', id: 1 } }],
    ['a relation to several types', 'link', { either: { type: 'sample', id: 1 } }],
    ['a list, asked for none', 'link', { many: { in: [] } }],
  ])('refuses %s with 422', async (_name, handle, condition) => {
    expectRefusal(await where(handle, condition), 422)
  })

  it.each([['story', 'editors'], ['story', '-refs'], ['link', 'either'], ['link', 'many']])('refuses to sort %s by %s with 422', async (handle, key) => {
    expectRefusal(await listing(handle, `?sort=${key}`, admin), 422)
  })
})

describe('a global\'s relations', () => {
  const put = (data: Record<string, unknown>, locale: string | undefined = defaultLocale) =>
    send('PUT', '/globals/board', JSON.stringify(locale === undefined ? { data } : { data, locale }), admin)

  it.each([['left out', {}], ['empty', { picks: [] }], ['null', { picks: null }]])('refuses the first write with its required list %s', async (_name, data) => {
    expectInvalidRelation(await put(data), ['picks'])
    expectRefusal(await get('/globals/board', admin), 404)
  })

  it('stores relations per locale where localized, and reads them at the depth asked', async () => {
    const [first, dutch, hidden, gone] = [await sample('First'), await sample('Doel', otherLocale), await scrap(), await sample()]
    await trash('sample', gone.id as number)
    expectInvalidRelation(await put({ lead: gone.id, picks: [{ type: 'sample', id: first.id }] }), ['lead'])
    expectRefusal(await get('/globals/board', admin), 404)

    const picks = [{ type: 'scrap', id: hidden.id }, { type: 'sample', id: first.id }]
    const answer = await put({ lead: first.id, picks })
    expectJson(answer, 200)
    expect(withoutIgnoredKeys(answer.body)).toMatchObject({ lead: first, picks: [hidden, first] })
    expect(await read('/globals/board', {})).toMatchObject({ lead: { id: first.id, title: 'First' }, picks: [picks[0], { id: first.id, title: 'First' }] })
    expect(await read('/globals/board?depth=0', {})).toMatchObject({ lead: first.id, picks })

    expectJson(await put({ lead: dutch.id }, otherLocale), 200)
    expect(await read(`/globals/board?locale=${otherLocale}`)).toMatchObject({ locale: otherLocale, lead: dutch, picks })
    expect((await read('/globals/board')).lead).toEqual(first)
  })

  it('takes depth as an entry does', async () => {
    expectJson(await get(`/globals/board?depth=${MOST_DEPTH_FOR_NOBODY}`), 200)
    expectRefusal(await get(`/globals/board?depth=${MOST_DEPTH_FOR_NOBODY + 1}`), 422)
    expectJson(await get(`/globals/board?depth=${MOST_DEPTH_FOR_A_TOKEN}`, admin), 200)
    expectRefusal(await get(`/globals/board?depth=${MOST_DEPTH_FOR_A_TOKEN + 1}`, admin), 422)
    expectRefusal(await get('/globals/board?depth=-1', admin), 422)
  })
})

describe('a relation written while its target is trashed', () => {
  it('is stored and reads as a reference, or is refused, and the trash always lands', async () => {
    for (let round = 0; round < 5; round++) {
      const [target, other] = [await sample(), await sample()]
      const link = await linked({ lead: other.id })
      const [answer, trashed] = await Promise.all([
        patchLink(link.id as number, { lead: target.id, many: [target.id] }),
        send('DELETE', `/entries/sample/${target.id}`, null, admin),
      ])
      expect(trashed.status).toBe(204)
      if (answer.status === 422) {
        expectInvalidRelation(answer, ['lead', 'many'])
        expect((await read(`/entries/link/${link.id}?depth=0`)).lead).toBe(other.id)
        continue
      }
      expectJson(answer, 200)
      expect(await read(`/entries/link/${link.id}`)).toMatchObject({ lead: target.id, many: [target.id] })
    }
  })

  it('creates or refuses, and never answers 500', async () => {
    for (let round = 0; round < 5; round++) {
      const target = await sample()
      const [answer] = await Promise.all([createLink({ lead: target.id }), send('DELETE', `/entries/sample/${target.id}`, null, admin)])
      expect([201, 422]).toContain(answer.status)
      if (answer.status === 201) expect((await read(`/entries/link/${(answer.body as Payload).id}`)).lead).toBe(target.id)
    }
  })
})
