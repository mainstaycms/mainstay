import { describe, expect, it } from 'vitest'
import { baseUrl, bearer, get, type Answer } from './client.ts'
import { MOST_PER_PAGE, expectedPage, expectJson, expectListing, expectRefusal, expectUnauthenticated, listing, titleOrderOf } from './expect.ts'
import { descriptionOf, entriesOf, isGlobal, locales, normalizedDescription, payloadOf, publicTypes, readTypes, secretOf, tokenSeeing, typeNamed, types, type Json, type Payload } from './seed.ts'

const handles = types.map(({ handle }) => handle)
const privateHandles = handles.filter((handle) => !typeNamed(handle).public)
const readHandles = readTypes.map(({ handle }) => handle)
const typesWithInternals = readTypes.filter((type) => type.fields.some((field) => field.internal)).map(({ handle }) => handle)
const otherLocale = locales[1]!

/* Per fixture token, the types whose internal fields it reads. Written out rather than derived,
   so the rule in content-model.md is checked and not restated. */
const internalsOf: Record<string, string[]> = {
  admin: ['blog_post', 'memo', 'sample', 'banner', 'vault', 'ticker', 'person', 'album', 'dossier', 'tag'],
  admin_reader: [],
  admin_blog: ['blog_post'],
  admin_entries: ['blog_post', 'memo', 'sample', 'person', 'album', 'dossier'],
  admin_other_verbs: [],
  editor: ['blog_post', 'memo', 'sample', 'banner', 'vault', 'ticker', 'person', 'album', 'dossier', 'tag'],
  editor_memos: ['memo'],
  article_editor: [],
  viewer: [],
  viewer_overreach: [],
  granted: ['memo'],
  starred: [],
  restricted: ['memo', 'sample', 'banner', 'vault', 'ticker', 'person', 'album', 'dossier', 'tag'],
  restricted_entries: ['memo', 'sample', 'person', 'album', 'dossier'],
  locked: ['banner', 'vault', 'tag', 'ticker'],
  stale: [],
  writer: ['sample'],
  writer_edit_only: ['sample'],
  writer_unpublished: ['sample'],
  writer_delete_only: [],
  admin_samples: ['sample'],
  admin_links: [],
  admin_globals: ['banner', 'vault', 'ticker'],
  banner_writer: ['banner'],
  banner_edit_only: ['banner'],
  banner_publish_only: [],
  banner_locked: ['blog_post', 'memo', 'sample', 'banner', 'vault', 'ticker', 'person', 'album', 'dossier', 'tag'],
  admin_labels: [],
  admin_terms: ['tag'],
  admin_cards: [],
  writer_drafter: ['sample'],
  writer_publish_only: [],
  admin_ticker_edit: ['ticker'],
  admin_ticker_publish: [],
  admin_galleries: [],
}
const tokenKeys = Object.keys(internalsOf)
const sees = (key: string, handle: string) => internalsOf[key]!.includes(handle)
const as = (key: string) => bearer(secretOf(key))

const expectPayload = (answer: Answer, handle: string, id: number, { locale = locales[0]!, internal = false } = {}) => {
  expectJson(answer, 200)
  expect(answer.wwwAuthenticate).toBeNull()
  const entry = entriesOf(handle, locale).find((candidate) => candidate.id === id)!
  expect(answer.body as Json).toEqual(payloadOf(handle, entry, locale, internal))
}

it('has a seed with a private type and internal fields on a public and a private one', () => {
  expect(privateHandles).not.toEqual([])
  expect([...new Set(typesWithInternals.map((handle) => typeNamed(handle).public))].sort()).toEqual([false, true])
})

describe('nobody', () => {
  const readPaths = (handle: string) => isGlobal(typeNamed(handle)) ? [`/types/${handle}`, `/globals/${handle}`] : [`/types/${handle}`, `/entries/${handle}`, `/entries/${handle}/1`]

  it.each(privateHandles.flatMap(readPaths))('is refused %s with 401', async (path) => {
    expectUnauthenticated(await get(path))
  })

  it.each([
    ['an id nothing has', 'memo/999'],
    ['an entry not written in the locale', `memo/2?locale=${otherLocale}`],
  ])('learns nothing from %s: 401 all the same', async (_name, path) => {
    expectUnauthenticated(await get(`/entries/${path}`))
  })

  it.each(['sort=nope', 'sort=title,title', 'sort=secretCode', 'page=99'])('is refused a private listing with %s with 401', async (query) => {
    expectUnauthenticated(await listing('memo', `?${query}`))
  })

  it.each(['/types/nope', '/entries/nope', '/entries/nope/1', '/globals/nope', '/types/a%00b'])('is refused %s with 401, as a private type is', async (path) => {
    expectUnauthenticated(await get(path))
  })

  it.each([['/globals/article'], ['/entries/banner'], ['/entries/banner/1']])('is told a public type is not of the shape %s names, with 404', async (path) => {
    const answer = await get(path)
    expectRefusal(answer, 404)
    expect(answer.wwwAuthenticate).toBeNull()
  })

  it.each(typesWithInternals.filter((handle) => typeNamed(handle).public))('is handed %s without its internal fields', async (handle) => {
    expectListing(await listing(handle, ''), expectedPage(handle))
    for (const { id } of entriesOf(handle, otherLocale)) {
      expectPayload(await get(`/entries/${handle}/${id}?locale=${otherLocale}`), handle, id, { locale: otherLocale })
    }
  })

  /* Header schemes other than Bearer are some other layer's, a proxy's basic auth for one. */
  it.each([
    ['another scheme', `Basic ${secretOf('admin')}`],
    ['the secret with no scheme', secretOf('admin')],
  ])('is who sends %s', async (_name, authorization) => {
    expectUnauthenticated(await get('/entries/memo/1', { Authorization: authorization }))
    expectPayload(await get('/entries/blog_post/1', { Authorization: authorization }), 'blog_post', 1)
  })

  it.each([
    ['the query string', `/entries/memo/1?token=${secretOf('admin')}`, {}],
    ['access_token', `/entries/memo/1?access_token=${secretOf('admin')}`, {}],
    ['a cookie', '/entries/memo/1', { Cookie: `token=${secretOf('admin')}` }],
  ])('is who sends a token in %s', async (_name, path, headers) => {
    expectUnauthenticated(await get(path, headers as Record<string, string>))
  })
})

/* Every route naming a type, in its path, query or body, each with what could be judged before whether nobody reads
   the type: a bad locale, a depth too deep, a bad sort or where, a body that is not JSON, the shape of what names a
   draft ("Access", "Nobody and what is not public"). Where the request holds nothing judged without the type, the
   answer is the 401; otherwise only the same for every handle. */
const NAMING_A_TYPE: [string, string, string | null, 'the 401' | 'one answer'][] = [
  ['GET', '/types/{type}', null, 'the 401'],
  ['GET', '/entries/{type}', null, 'the 401'],
  ['GET', '/entries/{type}?locale=de&depth=9&sort=nope&perPage=0', null, 'one answer'],
  ['GET', `/entries/{type}?sort=nope&where=${encodeURIComponent('{"nope":{"<":1}}')}`, null, 'the 401'],
  ['GET', '/entries/{type}/1', null, 'the 401'],
  ['GET', '/entries/{type}/999999?locale=de&depth=9', null, 'one answer'],
  ['POST', '/entries/{type}', '{"data":{"title":"x"}}', 'the 401'],
  ['POST', '/entries/{type}', '{"data":{"title":"x"},"locale":"de"}', 'one answer'],
  ['POST', '/entries/{type}', '{not json', 'the 401'],
  ['PATCH', '/entries/{type}/1', '{"data":{"title":"x"}}', 'the 401'],
  ['PATCH', '/entries/{type}/999999', '{not json', 'the 401'],
  ['DELETE', '/entries/{type}/1', null, 'the 401'],
  ['GET', '/globals/{type}', null, 'the 401'],
  ['GET', '/globals/{type}?locale=de&depth=9', null, 'one answer'],
  ['PUT', '/globals/{type}', '{"data":{"title":"x"},"locale":"en"}', 'the 401'],
  ['PUT', '/globals/{type}', '{not json', 'the 401'],
  ['GET', '/drafts?type={type}', null, 'the 401'],
  ['GET', '/drafts?type={type}&entry=1&locale=de', null, 'one answer'],
  ['POST', '/drafts', '{"type":"{type}","data":{"title":"x"}}', 'the 401'],
  ['POST', '/drafts', '{"type":"{type}","entry":1,"draft":1,"data":{"title":"x"}}', 'the 401'],
]

/* An answer whole, but for the moment it was given at. */
const wholeAnswer = async (method: string, path: string, body: string | null) => {
  const response = await fetch(baseUrl + path, {
    method,
    body: body ?? undefined,
    headers: { Accept: 'application/json', ...(body === null ? {} : { 'Content-Type': 'application/json' }) },
  })
  return { status: response.status, headers: [...response.headers].filter(([name]) => name !== 'date'), body: await response.text() }
}

describe('nobody naming a type it may not read', () => {
  const named = (template: string, handle: string) => template.replaceAll('{type}', handle)

  it.each(NAMING_A_TYPE)('is answered %s %s alike, whether the type is private or not there: %s', async (method, path, body, expected) => {
    const none = await wholeAnswer(method, named(path, 'nope'), body === null ? null : named(body, 'nope'))
    if (expected === 'the 401') {
      expect(none.status).toBe(401)
      expect(JSON.parse(none.body)).toEqual({ message: expect.stringMatching(/\S/) })
      expect(none.headers).toContainEqual(['www-authenticate', 'Bearer'])
    }
    for (const handle of privateHandles) {
      expect(await wholeAnswer(method, named(path, handle), body === null ? null : named(body, handle)), handle).toEqual(none)
    }
  })

  it('is answered a draft\'s save naming no type, or one in a body that is not JSON, as one naming a private type', async () => {
    const none = await wholeAnswer('POST', '/drafts', '{"type":"memo","data":{}}')
    expect(none.status).toBe(401)
    for (const body of ['{"data":{"title":"x"}}', '{not json', '{"type":"","data":{}}', '{"type":"a\\u0000b","data":{}}']) {
      expect(await wholeAnswer('POST', '/drafts', body), body).toEqual(none)
    }
  })
})

describe('a token that is not one', () => {
  const secret = secretOf('admin')
  const wrong: [string, string][] = [
    ['unknown, as a revoked one is', `mst_${'0'.repeat(48)}`],
    ['without the prefix', secret.slice(4)],
    ['in another case', secret.toUpperCase()],
    ['one character short', secret.slice(0, -1)],
    ['one character long', `${secret}0`],
    ['followed by a word', `${secret} x`],
    ['an SQL wildcard', 'mst_%'],
  ]

  it.each(wrong)('is refused when %s', async (_name, value) => {
    expectUnauthenticated(await get('/entries/blog_post/1', bearer(value)))
  })

  it.each([
    '/', '/types', '/types/article', '/types/memo', '/types/nope', '/entries/article', '/entries/article/101', '/entries/article/999',
    '/entries/nope', '/entries/memo?locale=de', '/entries/article?perPage=0', '/entries/article?page=abc', '/entries/article?sort=nope',
    '/globals/banner', '/globals/vault', '/globals/nope', '/globals/banner?locale=de',
  ])('is refused %s with 401, before anything else about the request', async (path) => {
    expectUnauthenticated(await get(path, bearer('mst_nope')))
  })

  it('does not come before routing: a path that is no route stays a 404, bad UTF-8 a 400', async () => {
    expectRefusal(await get('/entries/article/abc', bearer('mst_nope')), 404, { messageIsWorded: false })
    expectRefusal(await get('/entries/%ff', bearer('mst_nope')), 400, { messageIsWorded: false })
  })
})

describe('a token', () => {
  it.each(['Bearer', 'bearer', 'BEARER'])('is read under the scheme %s', async (scheme) => {
    expectPayload(await get('/entries/memo/1', { Authorization: `${scheme} ${secretOf('viewer')}` }), 'memo', 1)
  })

  it.each(tokenKeys)('%s reads every type, with the internal fields it may', async (key) => {
    for (const handle of readHandles) {
      const internal = tokenSeeing(internalsOf[key]!)
      expectListing(await listing(handle, `?perPage=${MOST_PER_PAGE}`, as(key)), expectedPage(handle, { perPage: MOST_PER_PAGE, internal }))
    }
    expectPayload(await get('/entries/blog_post/1', as(key)), 'blog_post', 1, { internal: sees(key, 'blog_post') })
    expectPayload(await get('/entries/memo/2', as(key)), 'memo', 2, { internal: sees(key, 'memo') })
  })

  it.each(tokenKeys)('%s is described every type, as it reads it', async (key) => {
    const listed = await get('/types', as(key))
    expectJson(listed, 200)
    const expected = handles.map((handle) => normalizedDescription(descriptionOf(handle, tokenSeeing(internalsOf[key]!))))
    expect((listed.body as { data: Payload[] }).data.map(normalizedDescription)).toEqual(expected)
    for (const [index, handle] of handles.entries()) {
      const answer = await get(`/types/${handle}`, as(key))
      expectJson(answer, 200)
      expect(normalizedDescription(answer.body as Payload)).toEqual(expected[index])
    }
  })

  it('reads a private type by locale, with 404 and not 401 for what is not there', async () => {
    expectListing(await listing('memo', `?locale=${otherLocale}`, as('viewer')), expectedPage('memo', { locale: otherLocale }))
    for (const path of [`memo/2?locale=${otherLocale}`, 'memo/999']) {
      expectRefusal(await get(`/entries/${path}`, as('viewer')), 404)
    }
    expectRefusal(await get('/types/nope', as('viewer')), 404)
    expectRefusal(await listing('memo', '?locale=de', as('viewer')), 422)
  })

  /* But for a reference to several types one of which is private, whose targets only the token is told. */
  it.each(['/', ...publicTypes.map(({ handle }) => `/types/${handle}`)])('with no capability reads %s as nobody does', async (path) => {
    const answer = await get(path, as('viewer'))
    expectJson(answer, 200)
    const nobodys = (await get(path)).body
    if (path === '/') return expect(answer.body).toEqual(nobodys)
    const handle = path.slice('/types/'.length)
    expect(normalizedDescription(answer.body as Payload)).toEqual(normalizedDescription(descriptionOf(handle, tokenSeeing([]))))
    expect(normalizedDescription(nobodys as Payload)).toEqual(normalizedDescription(descriptionOf(handle)))
  })
})

describe('sort by an internal field', () => {
  const sorts: [string, string, string[]][] = [
    ['admin', 'blog_post', ['budget']],
    ['admin_blog', 'blog_post', ['-budget']],
    ['admin_entries', 'blog_post', ['editorNote']],
    ['editor', 'blog_post', ['-editorNote', 'budget']],
    ['editor_memos', 'memo', ['secretCode']],
    ['granted', 'memo', ['-secretCode']],
  ]

  it.each(sorts)('is allowed to %s on %s by %s', async (key, handle, sort) => {
    const answer = await listing(handle, `?sort=${sort.join(',')}`, as(key))
    expectListing(answer, expectedPage(handle, { sort, internal: true }))
  })

  const messageFor = async (handle: string, key: string, headers: Record<string, string>) => {
    const answer = await listing(handle, `?sort=${key}`, headers)
    expectRefusal(answer, 422)
    return (answer.body as { message: string }).message.replaceAll(key.replace(/^-/, ''), '?')
  }

  it.each([
    ['nobody', 'blog_post', 'budget', {}],
    ['nobody, descending', 'blog_post', '-editorNote', {}],
    ['a token with no capability', 'blog_post', 'budget', as('viewer')],
    ['a token for another verb', 'blog_post', 'editorNote', as('admin_other_verbs')],
    ['a token for another type', 'blog_post', 'budget', as('editor_memos')],
    ['an account denied it', 'blog_post', 'budget', as('restricted')],
    ['a token with no capability, private type', 'memo', 'secretCode', as('viewer')],
  ])('is refused to %s as a field there is none of', async (_name, handle, key, headers) => {
    const unknown = key.startsWith('-') ? '-nothingHere' : 'nothingHere'
    expect(await messageFor(handle, key, headers as Record<string, string>)).toBe(await messageFor(handle, unknown, headers as Record<string, string>))
  })

  it('leaves the other keys of the type sortable without it', async () => {
    const titleOrder = await titleOrderOf('blog_post')
    expectListing(await listing('blog_post', '?sort=title'), expectedPage('blog_post', { sort: ['title'], titleOrder }))
  })
})
