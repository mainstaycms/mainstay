import { describe, expect, it } from 'vitest'
import { bearer, get, post, send, type Answer } from './client.ts'
import { expectJson, expectRefusal, expectUnauthenticated } from './expect.ts'
import { locales, type Json, type Payload } from './seed.ts'
import { admin, created, expectInvalid, leavesAlone, readings, totalOf } from './write.ts'

const [defaultLocale, otherLocale] = locales as [string, string]

/* Paths are written to `page` (public: `/{section}/{slug}` in en, `/{section}/pagina/{slug}` in nl, `section`
   shared and `slug` localized) and `brief` (private: `/news/about`, naming no field), both of which the seed
   leaves empty. Every section this file writes but `news` carries the run's mark, so its paths are its own;
   `/news/about` is taken and given back by the tests that need it. */

const run = Date.now().toString(36)
const sectionFor = (name: string) => `${name}-${run}`

/* The fields a refused page path is reported on: every field its patterns name, in any locale. */
const PLACEHOLDERS = ['section', 'slug']
const BRIEF_PATH = '/news/about'

const pathIn = (locale: string, section: string, slug: string) => locale === defaultLocale ? `/${section}/${slug}` : `/${section}/pagina/${slug}`

const createPage = (data: Payload, locale = defaultLocale, headers = admin) =>
  post('/entries/page', JSON.stringify({ data: { title: 'Page', ...data }, locale }), headers)

const patch = (handle: string, id: number, data: Payload, locale?: string) =>
  send('PATCH', `/entries/${handle}/${id}`, JSON.stringify({ data, ...(locale === undefined ? {} : { locale }) }), admin)

const trash = (handle: string, id: number) => send('DELETE', `/entries/${handle}/${id}`, null, admin)

const lookup = (query: string, headers: Record<string, string> = admin) => get(`/path${query}`, headers)

const at = (uri: string, locale = defaultLocale, headers: Record<string, string> = admin) =>
  lookup(`?uri=${encodeURIComponent(uri)}&locale=${locale}`, headers)

const page = async (section: string, slug: string, locale = defaultLocale): Promise<Payload> =>
  created('page', { title: 'Page', section, slug }, { locale })

/* A page written in both locales, the Dutch slug its own. */
const bilingual = async (section: string, slug: string, dutchSlug = `${slug}-nl`): Promise<Payload> => {
  const entry = await page(section, slug)
  expectJson(await patch('page', entry.id as number, { title: 'Pagina', slug: dutchSlug }, otherLocale), 200)
  return entry
}

/* What a path leads to in a locale: the entry's id, or nothing. */
const idAt = async (uri: string, locale = defaultLocale): Promise<number | null> => {
  const answer = await at(uri, locale)
  if (answer.status === 404) return null
  expectJson(answer, 200)
  return (answer.body as Payload).id as number
}

const expectFree = async (uri: string, locale = defaultLocale) => {
  expectRefusal(await at(uri, locale), 404)
}

/* The API root's path, built as a page's English path `/{section}/{slug}` is: the root itself, or a route
   under it, whichever has two segments. */
const apiPathSegments = (): [string, string] => {
  const segments = new URL(process.env.MAINSTAY_BASE_URL!).pathname.split('/').filter(Boolean)
  const twoSegments = [...segments, 'types', 'page'].slice(0, 2)
  if (segments.length > 2 || !twoSegments.every((segment) => /^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(segment))) {
    throw new Error('This test builds a page path an API route answers, and needs MAINSTAY_BASE_URL\'s path to be at most two lowercase segments')
  }
  return twoSegments as [string, string]
}

describe('uri on reads', () => {
  it('is the path the pattern builds in the locale written, answered by the create and by every read', async () => {
    const section = sectionFor('read')
    const entry = await page(section, 'hello')
    expect(entry.uri).toBe(`/${section}/hello`)
    const byId = await get(`/entries/page/${entry.id}`, admin)
    expectJson(byId, 200)
    expect(byId.body).toEqual(entry)
    const listed = await get(`/entries/page?perPage=100&where=${encodeURIComponent(JSON.stringify({ id: entry.id }))}`, admin)
    expect((listed.body as { data: Payload[] }).data).toEqual([entry])
  })

  it('is each locale\'s own, from that locale\'s pattern and values, and none where the entry is not written', async () => {
    const section = sectionFor('locales')
    const entry = await page(section, 'hello')
    const [english, dutch] = await readings('page', entry.id as number)
    expect((english!.body as Payload).uri).toBe(`/${section}/hello`)
    expect(dutch!.status).toBe(404)

    const translated = await patch('page', entry.id as number, { title: 'Hallo', slug: 'hallo' }, otherLocale)
    expectJson(translated, 200)
    expect((translated.body as Payload).uri).toBe(`/${section}/pagina/hallo`)
    const after = await readings('page', entry.id as number)
    expect(after.map(({ body }) => (body as Payload).uri)).toEqual([`/${section}/hello`, `/${section}/pagina/hallo`])
  })

  it('is carried by an embedded entry, in the locale read', async () => {
    const section = sectionFor('embed')
    const parent = await bilingual(section, 'parent')
    const child = await created('page', { title: 'Child', section, slug: 'child', parent: parent.id as number })
    expect((child.parent as Payload).uri).toBe(`/${section}/parent`)
    expectJson(await patch('page', child.id as number, { title: 'Kind', slug: 'kind' }, otherLocale), 200)
    const dutch = await get(`/entries/page/${child.id}?locale=${otherLocale}`, admin)
    expect(((dutch.body as Payload).parent as Payload).uri).toBe(`/${section}/pagina/parent-nl`)
  })

  it('is no `where` or `sort` key, on a routed type too', async () => {
    expectRefusal(await get(`/entries/page?where=${encodeURIComponent(JSON.stringify({ uri: '/x/y' }))}`, admin), 422)
    expectRefusal(await get('/entries/page?sort=uri', admin), 422)
    expectRefusal(await get('/entries/page?sort=-uri', admin), 422)
  })

  it('is no key a write takes', async () => {
    const answer = await createPage({ section: sectionFor('key'), slug: 'x', uri: '/x/y' })
    expectRefusal(answer, 422)
  })
})

describe('the values a path is built from', () => {
  it.each(['Hello', 'hello world', 'a--b', '-a', 'a-', 'a_b', 'a.b', 'a/b', 'é', 'ü-x', 'a%20b'])(
    'refuses %j as a path segment, naming only that field', async (value) => {
      const section = sectionFor('segment')
      const total = await totalOf('page', defaultLocale)
      expectInvalid(await createPage({ section, slug: value }), ['slug'])
      expectInvalid(await createPage({ section: value, slug: 'x' }), ['section'])
      expect(await totalOf('page', defaultLocale)).toBe(total)
    })

  it('refuses a segment on an update, in the field updated, writing nothing', async () => {
    const entry = await page(sectionFor('segment-update'), 'x')
    expectInvalid(await leavesAlone('page', entry.id as number, () => patch('page', entry.id as number, { slug: 'Not A Slug' })), ['slug'])
  })

  it('strips the value first, as every string', async () => {
    const section = sectionFor('strip')
    const entry = await page(` ${section}\t`, ' hello ')
    expect(entry.uri).toBe(`/${section}/hello`)
  })

  it('takes digits and single hyphens', async () => {
    const section = sectionFor('digits')
    expect((await page(section, '2026-a-1')).uri).toBe(`/${section}/2026-a-1`)
  })
})

describe('a path taken', () => {
  it('refuses a create whose path another entry holds in that locale, naming every field the patterns name, never suffixing', async () => {
    const section = sectionFor('taken')
    await page(section, 'hello')
    const total = await totalOf('page', defaultLocale)
    expectInvalid(await createPage({ section, slug: 'hello' }), PLACEHOLDERS)
    expect(await totalOf('page', defaultLocale)).toBe(total)
    await expectFree(`/${section}/hello-2`)
  })

  it('lets two entries hold the same values in different locales, the paths being each locale\'s', async () => {
    const section = sectionFor('apart')
    const english = await page(section, 'same')
    const dutch = await page(section, 'same', otherLocale)
    expect(await idAt(`/${section}/same`)).toBe(english.id)
    expect(await idAt(`/${section}/pagina/same`, otherLocale)).toBe(dutch.id)
  })

  it('refuses a translation whose path is taken in its locale, adding nothing', async () => {
    const section = sectionFor('translation-taken')
    await page(section, 'hallo', otherLocale)
    const entry = await page(section, 'hello')
    expectInvalid(await leavesAlone('page', entry.id as number, () => patch('page', entry.id as number, { title: 'Hallo', slug: 'hallo' }, otherLocale)), PLACEHOLDERS)
  })

  it('refuses an update of a shared field whose path is taken in another locale than the one written, changing nothing', async () => {
    const [from, to] = [sectionFor('shared-from'), sectionFor('shared-to')]
    const entry = await bilingual(from, 'one', 'een')
    await page(to, 'een', otherLocale)
    expectInvalid(await leavesAlone('page', entry.id as number, () => patch('page', entry.id as number, { section: to })), PLACEHOLDERS)
  })

  it('is taken across types: a brief and a page share the locale\'s paths', async () => {
    const holder = await page('news', 'about')
    try {
      expectInvalid(await post('/entries/brief', JSON.stringify({ data: { title: 'Brief' } }), admin), ['uri'])
    } finally {
      expect((await trash('page', holder.id as number)).status).toBe(204)
    }
    const brief = await created('brief', { title: 'Brief' })
    try {
      expect(brief.uri).toBe(BRIEF_PATH)
      expectInvalid(await createPage({ section: 'news', slug: 'about' }), PLACEHOLDERS)
    } finally {
      expect((await trash('brief', brief.id as number)).status).toBe(204)
    }
  })

  it('refuses a second entry of a route that names no field in the same locale, naming `uri`', async () => {
    const first = await created('brief', { title: 'First' })
    try {
      expectInvalid(await post('/entries/brief', JSON.stringify({ data: { title: 'Second' } }), admin), ['uri'])
      const dutch = await created('brief', { title: 'Tweede' }, { locale: otherLocale })
      expect(dutch.uri).toBe(BRIEF_PATH)
      expect((await trash('brief', dutch.id as number)).status).toBe(204)
    } finally {
      expect((await trash('brief', first.id as number)).status).toBe(204)
    }
  })

  it('lets exactly one of several creates racing for one path take it, the others refused, never a 500', async () => {
    const section = sectionFor('race')
    const answers = await Promise.all(Array.from({ length: 8 }, () => createPage({ section, slug: 'hello' })))
    expect(answers.filter(({ status }) => status === 201)).toHaveLength(1)
    for (const answer of answers.filter(({ status }) => status !== 201)) expectInvalid(answer, PLACEHOLDERS)
    const winner = answers.find(({ status }) => status === 201)!.body as Payload
    expect(await idAt(`/${section}/hello`)).toBe(winner.id)
  })

  it('lets exactly one of several updates racing for one path take it', async () => {
    const section = sectionFor('race-update')
    const entries = await Promise.all(['a', 'b', 'c', 'd'].map((slug) => page(section, slug)))
    const answers = await Promise.all(entries.map(({ id }) => patch('page', id as number, { slug: 'goal' })))
    expect(answers.filter(({ status }) => status === 200)).toHaveLength(1)
    for (const answer of answers.filter(({ status }) => status !== 200)) expectInvalid(answer, PLACEHOLDERS)
    const winner = answers.find(({ status }) => status === 200)!.body as Payload
    expect(await idAt(`/${section}/goal`)).toBe(winner.id)
  })
})

describe('a path changed or given back', () => {
  it('moves every locale\'s path when a shared field changes, and frees the old ones at once', async () => {
    const [from, to] = [sectionFor('move-from'), sectionFor('move-to')]
    const entry = await bilingual(from, 'one', 'een')
    const answer = await patch('page', entry.id as number, { section: to })
    expectJson(answer, 200)
    expect((answer.body as Payload).uri).toBe(`/${to}/one`)
    expect(await idAt(`/${to}/pagina/een`, otherLocale)).toBe(entry.id)
    await expectFree(`/${from}/one`)
    await expectFree(`/${from}/pagina/een`, otherLocale)
    expect((await page(from, 'one')).uri).toBe(`/${from}/one`)
  })

  it('moves only the locale written when a localized field changes', async () => {
    const section = sectionFor('move-one')
    const entry = await bilingual(section, 'one', 'een')
    expectJson(await patch('page', entry.id as number, { slug: 'twee' }, otherLocale), 200)
    expect(await idAt(`/${section}/one`)).toBe(entry.id)
    expect(await idAt(`/${section}/pagina/twee`, otherLocale)).toBe(entry.id)
    await expectFree(`/${section}/pagina/een`, otherLocale)
  })

  it('keeps the path through an update of other fields, and through one writing the same values', async () => {
    const section = sectionFor('keep')
    const entry = await page(section, 'one')
    for (const data of [{ title: 'Renamed' }, { section, slug: 'one' }, {}]) {
      const answer = await patch('page', entry.id as number, data)
      expectJson(answer, 200)
      expect((answer.body as Payload).uri).toBe(`/${section}/one`)
    }
  })

  it('gives a trashed entry\'s paths back at once, in every locale', async () => {
    const section = sectionFor('trash')
    const entry = await bilingual(section, 'one', 'een')
    expect((await trash('page', entry.id as number)).status).toBe(204)
    await expectFree(`/${section}/one`)
    await expectFree(`/${section}/pagina/een`, otherLocale)
    const next = await page(section, 'one')
    expect(await idAt(`/${section}/one`)).toBe(next.id)
  })
})

describe('a path that cannot be served', () => {
  it('refuses a path past 255 characters, naming every field the patterns name, and takes 255', async () => {
    const section = 'a'.repeat(200)
    const total = await totalOf('page', defaultLocale)
    expectInvalid(await createPage({ section, slug: `${run}-${'b'.repeat(53 - run.length)}` }), PLACEHOLDERS)
    expect(await totalOf('page', defaultLocale)).toBe(total)
    const longest = await page(section, `${run}-${'b'.repeat(52 - run.length)}`)
    expect((longest.uri as string).length).toBe(255)
    /* The Dutch pattern adds `/pagina`: the same shared section and a slug as long are 262 there. */
    expectInvalid(await leavesAlone('page', longest.id as number, () =>
      patch('page', longest.id as number, { title: 'Lang', slug: `${run}-${'c'.repeat(52 - run.length)}` }, otherLocale)), PLACEHOLDERS)
  })

  it('refuses an English path under the Dutch prefix, which a request would reach the Dutch at, and takes it in Dutch', async () => {
    expectInvalid(await createPage({ section: 'nl', slug: `x-${run}` }), PLACEHOLDERS)
    const dutch = await page('nl', `x-${run}`, otherLocale)
    expect(dutch.uri).toBe(`/nl/pagina/x-${run}`)
    expectInvalid(await leavesAlone('page', dutch.id as number, () => patch('page', dutch.id as number, { title: 'English', slug: `x-${run}` }, defaultLocale)), PLACEHOLDERS)
  })

  it('refuses a path a route of the API answers, and takes the same values in Dutch, under its prefix', async () => {
    const [section, slug] = apiPathSegments()
    expectInvalid(await createPage({ section, slug }), PLACEHOLDERS)
    const dutch = await page(section, slug, otherLocale)
    expect(dutch.uri).toBe(`/${section}/pagina/${slug}`)
    expect((await trash('page', dutch.id as number)).status).toBe(204)
  })
})

describe('GET /path', () => {
  it('answers the entry at a path in a locale, as its read by id does', async () => {
    const section = sectionFor('lookup')
    const parent = await page(section, 'parent')
    const entry = await bilingual(section, 'child', 'kind')
    expectJson(await patch('page', entry.id as number, { parent: parent.id as number }), 200)
    for (const [locale, uri] of [[defaultLocale, `/${section}/child`], [otherLocale, `/${section}/pagina/kind`]] as const) {
      for (const depth of ['', '&depth=0', '&depth=2']) {
        const answer = await lookup(`?uri=${encodeURIComponent(uri)}&locale=${locale}${depth}`)
        expectJson(answer, 200)
        expect(answer.body).toEqual((await get(`/entries/page/${entry.id}?locale=${locale}${depth}`, admin)).body)
      }
    }
  })

  it('reads the default locale where none is given, and the value stripped', async () => {
    const section = sectionFor('lookup-default')
    const entry = await page(section, 'one')
    for (const query of [`?uri=/${section}/one`, `?uri=/${section}/one&locale=`, `?uri=%20/${section}/one%20&locale=%20${defaultLocale}`, `?uri=%2F${section}%2Fone`]) {
      const answer = await lookup(query)
      expectJson(answer, 200)
      expect((answer.body as Payload).id).toBe(entry.id)
    }
  })

  it('finds nothing at a path written any other way, at a path of another locale, or with no path', async () => {
    const section = sectionFor('lookup-forms')
    await bilingual(section, 'one', 'een')
    for (const uri of [`/${section}/one/`, `${section}/one`, `/${section.toUpperCase()}/one`, `/${section}//one`, `//${section}/one`, `/${section}/one?x=1`, `/${section}`, `/${section}/one/more`, '/']) {
      expectRefusal(await at(uri), 404)
    }
    expectRefusal(await at(`/${section}/pagina/een`), 404)
    expectRefusal(await at(`/${section}/one`, otherLocale), 404)
    expectRefusal(await at(`/nl/${section}/pagina/een`, otherLocale), 404)
    expectRefusal(await lookup(''), 404)
    expectRefusal(await lookup('?uri='), 404)
    expectRefusal(await lookup('?uri=%20'), 404)
  })

  it('finds nothing at a path given as a list or not in UTF-8, after judging the locale', async () => {
    const section = sectionFor('lookup-malformed')
    await page(section, 'one')
    for (const query of [`?uri[]=/${section}/one`, `?uri[]=/${section}/one&uri[]=/x/y`, '?uri=%ff', `?uri=/${section}/%ff`]) {
      expectRefusal(await lookup(query), 404)
    }
    expectRefusal(await lookup(`?uri[]=/${section}/one&locale=de`), 422)
  })

  it('finds nothing in a locale the entry is not written in', async () => {
    const section = sectionFor('lookup-unwritten')
    await page(section, 'one')
    expectRefusal(await lookup(`?uri=/${section}/one&locale=${otherLocale}`), 404)
  })

  it('refuses a locale that is no content locale', async () => {
    const section = sectionFor('lookup-locale')
    await page(section, 'one')
    for (const locale of ['de', 'EN', 'nl-NL', '*']) expectRefusal(await lookup(`?uri=/${section}/one&locale=${locale}`), 422)
  })

  it('takes `depth` as a read does', async () => {
    const section = sectionFor('lookup-depth')
    await page(section, 'one')
    const uri = `?uri=/${section}/one`
    for (const depth of ['abc', '1.5', '-1', '4']) expectRefusal(await lookup(`${uri}&depth=${depth}`), 422)
    expectRefusal(await lookup(`${uri}&depth=2`, {}), 422)
    expectJson(await lookup(`${uri}&depth=1`, {}), 200)
  })

  it('answers nobody an entry of a public type, and nothing at all of a private one, where a token reads both', async () => {
    const section = sectionFor('lookup-nobody')
    const entry = await page(section, 'one')
    const answer = await at(`/${section}/one`, defaultLocale, {})
    expectJson(answer, 200)
    expect((answer.body as Payload).id).toBe(entry.id)

    const brief = await created('brief', { title: 'Brief' })
    try {
      expectRefusal(await at(BRIEF_PATH, defaultLocale, {}), 404)
      const read = await at(BRIEF_PATH)
      expectJson(read, 200)
      expect(read.body).toEqual(brief)
    } finally {
      expect((await trash('brief', brief.id as number)).status).toBe(204)
    }
    expectRefusal(await at(BRIEF_PATH), 404)
  })

  it('refuses a token that is not stored, whatever the path', async () => {
    expectUnauthenticated(await at('/nothing/here', defaultLocale, bearer('mst_NotAStoredToken000000000000000000000000000000000')))
  })

  it('is read only', async () => {
    for (const method of ['POST', 'PUT', 'PATCH', 'DELETE']) {
      expect((await send(method, '/path?uri=/x/y', null, admin)).status).toBe(405)
    }
  })
})

describe('drafts', () => {
  interface Draft { id: number; entryId: number | null; entry: Payload }

  const save = async (body: Json): Promise<Answer> => post('/drafts', JSON.stringify(body), admin)
  const saved = async (body: Json): Promise<Draft> => {
    const answer = await save(body)
    expectJson(answer, 200)
    return answer.body as unknown as Draft
  }
  const publish = (id: number) => send('POST', `/drafts/${id}/publish`, null, admin)

  it('refuses a value that is no path segment at the save', async () => {
    const entry = await page(sectionFor('draft-segment'), 'one')
    expectInvalid(await save({ type: 'page', entry: entry.id, data: { slug: 'Not A Slug' } }), ['slug'])
  })

  it('claims no path: the draft reads the live path, and what it would build is judged at publish', async () => {
    const section = sectionFor('draft')
    const holder = await page(section, 'taken')
    const entry = await page(section, 'one')
    const draft = await saved({ type: 'page', entry: entry.id, data: { slug: 'taken' } })
    expect(draft.entry.uri).toBe(`/${section}/one`)
    expect(draft.entry.slug).toBe('taken')
    expect(await idAt(`/${section}/taken`)).toBe(holder.id)

    const refused = await leavesAlone('page', entry.id as number, () => publish(draft.id))
    expectInvalid(refused, PLACEHOLDERS)
    expect(JSON.stringify(refused.body)).not.toContain(`/${section}/taken`)
    expectJson(await get(`/drafts/${draft.id}`, admin), 200)

    expectJson(await save({ type: 'page', draft: draft.id, data: { slug: 'free' } }), 200)
    const published = await publish(draft.id)
    expectJson(published, 200)
    expect((published.body as Payload).uri).toBe(`/${section}/free`)
    await expectFree(`/${section}/one`)
  })

  it('gives an entry not published yet no path until its publish, and refuses the publish where the path is taken', async () => {
    const section = sectionFor('draft-new')
    const draft = await saved({ type: 'page', data: { title: 'New', section, slug: 'one' } })
    expect(draft.entry.uri).toBeNull()
    await expectFree(`/${section}/one`)
    await page(section, 'one')
    expectInvalid(await publish(draft.id), PLACEHOLDERS)

    const other = await saved({ type: 'page', data: { title: 'New', section, slug: 'two' } })
    const published = await publish(other.id)
    expectJson(published, 200)
    expect((published.body as Payload).uri).toBe(`/${section}/two`)
  })

  it('gives a locale the draft adds no path until its publish', async () => {
    const section = sectionFor('draft-locale')
    const entry = await page(section, 'one')
    const draft = await saved({ type: 'page', entry: entry.id, data: { title: 'Een', slug: 'een' }, locale: otherLocale })
    expect(draft.entry.uri).toBeNull()
    await expectFree(`/${section}/pagina/een`, otherLocale)
    expectJson(await publish(draft.id), 200)
    expect(await idAt(`/${section}/pagina/een`, otherLocale)).toBe(entry.id)
  })
})
