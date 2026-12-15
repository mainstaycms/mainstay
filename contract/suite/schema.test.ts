import { describe, expect, it } from 'vitest'
import { bearer, get, post, send } from './client.ts'
import { expectJson, expectRefusal, expectUnauthenticated } from './expect.ts'
import { faultOf, outsideVocabulary } from './jsonschema.ts'
import { fieldsOf, isGlobal, locales, publicTypes, types, type FieldDeclaration, type Json, type Payload, type TypeDeclaration } from './seed.ts'
import { MINIMAL, admin, as, created } from './write.ts'

/*
 | GET /schema: the JSON Schema 2020-12 of every payload the caller may be handed ("Schema"). Its exact JSON is the
 | app's own in what the contract leaves free (the names of definitions other than a type's, `$id`, `title`, key
 | order, `$ref` or written out, `anyOf` or `oneOf`); so the suite compares documents by what they take and refuse,
 | evaluated by jsonschema.ts, and by the few shapes the contract fixes.
 */

type Schema = { [keyword: string]: Json }

const DIALECT = 'https://json-schema.org/draft/2020-12/schema'
const [defaultLocale, otherLocale] = locales as [string, string]
const ENTRY_KEYS = ['id', 'type', 'locale', 'uri', 'createdAt', 'updatedAt']
const GLOBAL_KEYS = ['id', 'type', 'locale', 'createdAt', 'updatedAt']
const keysOf = (type: TypeDeclaration): string[] => isGlobal(type) ? GLOBAL_KEYS : ENTRY_KEYS
const isHandleShaped = (name: string) => /^[a-z]/.test(name)

/* Who asks: nobody, a token that sees no internal field, one that sees them all, and tokens that see some, or see
   through a taxonomy's `manage` or a global's `edit`, or hold a denial. */
const CALLERS: [string, Record<string, string>][] = [
  ['nobody', {}],
  ...['viewer', 'admin', 'admin_links', 'admin_samples', 'admin_labels', 'admin_terms', 'admin_globals', 'banner_writer', 'restricted', 'restricted_entries', 'admin_entries', 'stale'].map((key): [string, Record<string, string>] => [key, as(key)]),
]
const TOKEN_CALLERS = CALLERS.filter(([key]) => key !== 'nobody')

const schemaOf = async (headers: Record<string, string>): Promise<Schema> => {
  const answer = await get('/schema', headers)
  expectJson(answer, 200)
  return answer.body as Schema
}

const definitionsOf = (document: Schema): Schema => document.$defs as Schema
const definitionOf = (document: Schema, handle: string): Schema => {
  const definition = definitionsOf(document)[handle]
  if (!definition) throw new Error(`the schema holds no definition ${handle}`)
  return definition as Schema
}
const propertiesOf = (definition: Schema): Schema => definition.properties as Schema

const takes = (document: Schema, schema: Json, value: Json): boolean => faultOf(document, schema, value) === null
const expectTaken = (document: Schema, handle: string, payload: Json) =>
  expect(faultOf(document, definitionOf(document, handle), payload), `${handle} ${JSON.stringify(payload).slice(0, 200)}`).toBeNull()
const expectRefused = (document: Schema, handle: string, payload: Json) =>
  expect(faultOf(document, definitionOf(document, handle), payload), `${handle} ${JSON.stringify(payload).slice(0, 200)}`).not.toBeNull()

const readTypesOf = (headers: Record<string, string>): TypeDeclaration[] => 'Authorization' in headers ? types : publicTypes

const ok = async (path: string, headers: Record<string, string>): Promise<Payload> => {
  const answer = await get(path, headers)
  expectJson(answer, 200)
  return answer.body as Payload
}

describe('GET /schema', () => {
  it.each(CALLERS)('answers %s a JSON Schema 2020-12 document in the vocabulary the contract allows, every $ref resolving', async (_, headers) => {
    const answer = await get('/schema', headers)
    expectJson(answer, 200)
    const document = answer.body as Schema
    expect(document.$schema).toBe(DIALECT)
    for (const key of Object.keys(document)) expect(['$schema', '$defs', '$id', 'title', 'description', '$comment']).toContain(key)
    expect(typeof document.$defs).toBe('object')
    expect(Array.isArray(document.$defs)).toBe(false)
    expect(outsideVocabulary(document)).toEqual([])
  })

  it.each(CALLERS)('answers %s with a Cache-Control no shared cache keeps', async (_, headers) => {
    const response = await fetch(`${process.env.MAINSTAY_BASE_URL!.replace(/\/+$/, '')}/schema`, { headers: { Accept: 'application/json', ...headers } })
    expect(response.status).toBe(200)
    expect(response.headers.get('cache-control') ?? '').toMatch(/(^|[\s,])(private|no-store)($|[\s,])/i)
  })

  it.each(CALLERS)('answers %s the same document every time, whatever the query string holds', async (_, headers) => {
    const first = await schemaOf(headers)
    for (const query of ['', '?locale=de', '?locale=nl&depth=99', '?where=nope&perPage=0']) {
      const answer = await get(`/schema${query}`, headers)
      expectJson(answer, 200)
      expect(answer.body).toEqual(first)
    }
  })

  it('refuses a bearer token that is not stored with the 401, whatever else is sent', async () => {
    for (const query of ['', '?locale=de']) expectUnauthenticated(await get(`/schema${query}`, bearer('mst_NotAStoredToken000000000000000000000000000000000')))
    expectUnauthenticated(await get('/schema', bearer('nope')))
  })

  it.each(['POST', 'PUT', 'PATCH', 'DELETE'])('answers %s with the 405, to nobody and to a token', async (method) => {
    for (const headers of [{}, admin]) {
      const answer = await send(method, '/schema', method === 'DELETE' ? null : '{}', headers)
      expect(answer.status).toBe(405)
    }
  })
})

describe('what each caller is told', () => {
  it.each(CALLERS)('gives %s a definition for exactly the types it may read, each at its handle, every other definition named with a capital', async (_, headers) => {
    const definitions = definitionsOf(await schemaOf(headers))
    const handles = Object.keys(definitions).filter(isHandleShaped).sort()
    expect(handles).toEqual(readTypesOf(headers).map(({ handle }) => handle).sort())
    for (const name of Object.keys(definitions).filter((name) => !isHandleShaped(name))) expect(name).toMatch(/^[A-Z]/)
  })

  it.each(CALLERS)('gives %s, for each type, a closed object of exactly its payload\'s keys, every one required, its type the handle', async (_, headers) => {
    const document = await schemaOf(headers)
    const described = (await ok('/types', headers)).data as Payload[]
    for (const type of readTypesOf(headers)) {
      const definition = definitionOf(document, type.handle)
      const input = (described.find(({ handle }) => handle === type.handle)!.input as Schema).properties as Schema
      const keys = [...keysOf(type), ...Object.keys(input)]
      expect(definition.type, type.handle).toBe('object')
      expect(definition.additionalProperties, type.handle).toBe(false)
      expect(Object.keys(propertiesOf(definition)).sort(), type.handle).toEqual([...keys].sort())
      expect([...(definition.required as string[])].sort(), type.handle).toEqual([...keys].sort())
      expect(propertiesOf(definition).type, type.handle).toEqual({ const: type.handle })
    }
  })

  /* A private handle as a name anywhere in a JSON text, re-serialised so an escape hides nothing: a key, a value, an
     `enum` member, a `$ref`. */
  const privateHandles = types.filter((type) => !type.public).map(({ handle }) => handle)
  const handlesNamedIn = (body: Json): string[] => {
    const text = JSON.stringify(body)
    return privateHandles.filter((handle) => new RegExp(`(?<![A-Za-z0-9_])${handle}(?![A-Za-z0-9_])`).test(text))
  }
  const SEVERAL = types.flatMap((type) => type.fields.filter((field) => field.type === 'relation' && field.to!.length > 1).map((field) => ({ type, field })))
  const privateTargetOf = (field: FieldDeclaration): string => field.to!.find((handle) => privateHandles.includes(handle))!

  it.each(['/schema', '/types', ...publicTypes.map(({ handle }) => `/types/${handle}`)])('names no private type to nobody anywhere in %s', async (path) => {
    expect(handlesNamedIn(await ok(path, {}))).toEqual([])
  })

  it('takes, for nobody, the reference to a private target a read hands out, and its type\'s description its type as any string', async () => {
    const document = await schemaOf({})
    const described = (await ok('/types', {})).data as Payload[]
    const hiding = SEVERAL.filter(({ type, field }) => type.public && field.to!.some((handle) => privateHandles.includes(handle)))
    expect(hiding.length).toBeGreaterThan(0)
    for (const { type, field } of hiding) {
      const reference = { type: privateTargetOf(field), id: 1 }
      const value = field.many ? [reference] : reference
      expect(takes(document, propertiesOf(definitionOf(document, type.handle))[field.name]!, value), `${type.handle}.${field.name}`).toBe(true)
      const input = ((described.find(({ handle }) => handle === type.handle)!.input as Schema).properties as Schema)[field.name]!
      expect(takes(document, input, value), `${type.handle}.${field.name} input`).toBe(true)
    }
  })

  it.each(TOKEN_CALLERS)('names %s every target of a reference to several types, in /schema and /types', async (_, headers) => {
    const document = await schemaOf(headers)
    const described = (await ok('/types', headers)).data as Payload[]
    for (const { type, field } of SEVERAL) {
      const input = ((described.find(({ handle }) => handle === type.handle)!.input as Schema).properties as Schema)[field.name]!
      const one = (field.many ? (input as Schema).items : input) as Schema
      expect([...(((one.properties as Schema).type as Schema).enum as string[])].sort(), `${type.handle}.${field.name}`).toEqual([...field.to!].sort())
      const property = propertiesOf(definitionOf(document, type.handle))[field.name]!
      const stranger = { type: 'nope', id: 1 }
      for (const handle of field.to!) expect(takes(document, property, field.many ? [{ type: handle, id: 1 }] : { type: handle, id: 1 }), `${type.handle}.${field.name} ${handle}`).toBe(true)
      expect(takes(document, property, field.many ? [stranger] : stranger), `${type.handle}.${field.name}`).toBe(false)
    }
  })

  it('tells every token that sees no internal field the same document, whatever else it may do', async () => {
    const viewers = await schemaOf(as('viewer'))
    for (const key of ['stale', 'writer_publish_only', 'writer_delete_only', 'banner_publish_only']) expect(await schemaOf(as(key)), key).toEqual(viewers)
  })

  it.each(TOKEN_CALLERS)('names %s an internal field exactly where it sees that type\'s internals, as /types does', async (_, headers) => {
    const document = await schemaOf(headers)
    for (const type of types) {
      const description = await ok(`/types/${type.handle}`, headers)
      const sees = type.fields.filter((field) => field.internal).every((field) => field.name in ((description.input as Schema).properties as Schema))
      const properties = propertiesOf(definitionOf(document, type.handle))
      for (const field of type.fields.filter((candidate) => candidate.internal)) expect(field.name in properties, `${type.handle}.${field.name}`).toBe(sees)
    }
  })
})

/* The values a payload's field may hold, and some it never does, by what the field declares. */
const probesOf = (field: FieldDeclaration): { taken: Json[]; refused: Json[] } => {
  const nullable = !field.required
  const orNull = (taken: Json[], refused: Json[]) => nullable ? { taken: [...taken, null], refused } : { taken, refused: [...refused, null] }
  switch (field.type) {
    case 'text': {
      const max = field.max ?? 255
      return orNull(['', 'é'.repeat(max)], ['é'.repeat(max + 1), 5, true])
    }
    case 'textarea': return orNull(['', 'two\nlines', 'x'.repeat(70_000)], [5, false])
    case 'integer': {
      const [min, max] = [field.min ?? -5, field.max ?? 5]
      return orNull([min, max], [1.5, '1', true, ...(field.min === undefined ? [] : [min - 1]), ...(field.max === undefined ? [] : [max + 1])])
    }
    case 'number': {
      const [min, max] = [field.min ?? -5, field.max ?? 5]
      return orNull([min, max, (min + max) / 2], ['1', true, ...(field.min === undefined ? [] : [min - 0.5]), ...(field.max === undefined ? [] : [max + 0.5])])
    }
    case 'boolean': return orNull([true, false], [0, 'true'])
    case 'date': return orNull(['2026-03-05'], ['05-03-2026', 'today', 5])
    case 'moment': return orNull(['2026-03-05T10:00:00Z'], ['2026-03-05', 'now', 5])
    case 'select': return orNull([...field.options!], ['none of them', 1])
    /* A stored value that is no document reads as null, a required field's too ("Rich text", "Reading"). */
    case 'richText': return { taken: [{ type: 'doc', content: [] }, { type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: 'Hi' }] }] }, null], refused: [{ type: 'paragraph', content: [] }, { type: 'doc' }, { type: 'doc', content: [{ text: 'no type' }] }, 'text', []] }
    case 'image':
    case 'file': return { taken: [7, null], refused: ['7', {}, [7]] }
    case 'terms': return { taken: [[], [1, 2]], refused: [null, [null], ['1'], 1] }
    case 'relation': {
      const reference: Json = field.to!.length > 1 ? { type: field.to![0]!, id: 5 } : 5
      const wrong: Json[] = field.to!.length > 1 ? [5, { type: 'none_such', id: 5 }, { type: field.to![0]!, id: 5, extra: 1 }, { type: field.to![0]! }] : ['5', { type: field.to![0]!, id: 5 }]
      if (field.many) return { taken: [[], [reference]], refused: [null, [null], reference, ...wrong.map((item) => [item])] }
      /* A relation to one takes null even where it is required, as its description does. */
      return { taken: [reference, null], refused: [[reference], ...wrong] }
    }
  }
}

describe('every field type, as the schema takes it', () => {
  const declared = types.flatMap((type) => fieldsOf(type, true).map((field) => [type.handle, field.name, field] as const))

  it.each(declared)('takes and refuses %s.%s as its declaration says, for a token that sees it', async (handle, _, field) => {
    const document = await schemaOf(admin)
    const fragment = propertiesOf(definitionOf(document, handle))[field.name]!
    const { taken, refused } = probesOf(field)
    for (const value of taken) expect(faultOf(document, fragment, value), JSON.stringify(value).slice(0, 80)).toBeNull()
    for (const value of refused) expect(faultOf(document, fragment, value), JSON.stringify(value).slice(0, 80)).not.toBeNull()
  })

  it.each(declared.filter(([, , field]) => !['relation', 'terms', 'image', 'file', 'richText'].includes(field.type)))('gives %s.%s the bounds, options and nullability of its description\'s input', async (handle, _, field) => {
    const document = await schemaOf(admin)
    const input = ((await ok(`/types/${handle}`, admin)).input as Schema).properties as Schema
    const { taken, refused } = probesOf(field)
    for (const value of [...taken, ...refused]) {
      expect(takes(document, propertiesOf(definitionOf(document, handle))[field.name]!, value), JSON.stringify(value).slice(0, 80)).toBe(takes({}, input[field.name]!, value))
    }
  })
})

/* A real payload changed in one place: a key gone, one more, a value of the wrong type. */
const closedness = (document: Schema, handle: string, payload: Payload) => {
  expectTaken(document, handle, payload)
  for (const key of Object.keys(payload)) {
    const { [key]: _, ...without } = payload
    expectRefused(document, handle, without)
  }
  expectRefused(document, handle, { ...payload, unknownKey: null })
  expectRefused(document, handle, { ...payload, type: 'none_such' })
  expectRefused(document, handle, { ...payload, id: String(payload.id) })
}

describe('the seed\'s reads, as the schema takes them', () => {
  it.each(CALLERS)('takes every entry %s reads, in every locale, at every depth it may ask for', async (_, headers) => {
    const document = await schemaOf(headers)
    const depths = 'Authorization' in headers ? [0, 1, 2, 3] : [0, 1]
    for (const type of readTypesOf(headers).filter((candidate) => !isGlobal(candidate))) {
      for (const locale of locales) {
        for (const depth of depths) {
          const listed = await ok(`/entries/${type.handle}?perPage=100&locale=${locale}&depth=${depth}`, headers)
          for (const payload of listed.data as Payload[]) expectTaken(document, type.handle, payload)
        }
      }
    }
  })

  it.each(CALLERS)('takes every global %s reads that is written', async (_, headers) => {
    const document = await schemaOf(headers)
    for (const type of readTypesOf(headers).filter(isGlobal)) {
      for (const locale of locales) {
        const answer = await get(`/globals/${type.handle}?locale=${locale}`, headers)
        if (answer.status === 404) continue
        expectJson(answer, 200)
        expectTaken(document, type.handle, answer.body)
      }
    }
  })

  it('takes essay 1, whose required lede is stored as no document and reads as null', async () => {
    for (const headers of [{}, admin]) {
      const payload = await ok('/entries/essay/1', headers)
      expect(payload.lede).toBeNull()
      expectTaken(await schemaOf(headers), 'essay', payload)
    }
  })

  it.each([['nobody', {}], ['viewer', as('viewer')], ['admin', admin]] as const)('refuses any change to the shape of a story %s reads', async (_, headers) => {
    const document = await schemaOf(headers)
    closedness(document, 'story', await ok('/entries/story/1?depth=1', headers))
    closedness(document, 'album', await ok('/entries/album/1', headers))
  })

  it('refuses the payload of a caller who sees more under the schema of one who sees less', async () => {
    const [nobodys, viewers] = await Promise.all([schemaOf({}), schemaOf(as('viewer'))])
    const byAdmin = await ok('/entries/person/1?depth=0', admin)
    expectTaken(await schemaOf(admin), 'person', byAdmin)
    expectRefused(nobodys, 'person', byAdmin)
    expectRefused(viewers, 'person', byAdmin)
    const story = await ok('/entries/story/1?depth=1', as('viewer'))
    expectTaken(viewers, 'story', story)
    expectRefused(nobodys, 'story', story)
  })
})

/* A sample holding every scalar field, internal ones too. */
const FULL_SAMPLE = { ...MINIMAL, caption: 'Caption', notes: 'Two\nlines', motto: 'Motto', rank: -3, score: 99.5, weight: 2, active: true, checked: false, day: '2026-03-05', at: '2026-03-05T10:00:00Z', size: 'l', tone: 'cool', secret: 'Hidden', tier: 4 }

describe('writes, as the schema takes their answers and reads', () => {
  it('takes a sample written with every field, and refuses it changed past each bound', async () => {
    const document = await schemaOf(admin)
    const sample = await created('sample', FULL_SAMPLE)
    expectTaken(document, 'sample', sample)
    closedness(document, 'sample', sample)
    for (const changed of [{ code: 'x'.repeat(9) }, { quantity: 11 }, { quantity: 0 }, { score: 100 }, { size: 'xl' }, { tone: 'loud' }, { active: null }, { day: '5 March' }, { at: '2026-03-05' }, { rank: 1.5 }, { weight: '2' }]) {
      expectRefused(document, 'sample', { ...sample, ...changed })
    }
    for (const changed of [{ caption: null }, { tone: null }, { checked: null }, { score: -1.5 }, { code: 'x'.repeat(8) }]) expectTaken(document, 'sample', { ...sample, ...changed })
    const read = await ok(`/entries/sample/${sample.id}`, {})
    expect(read.secret).toBeUndefined()
    expectTaken(await schemaOf({}), 'sample', read)
    expectRefused(await schemaOf({}), 'sample', sample)
  })

  it('takes a sample translated, as its other locale reads it', async () => {
    const sample = await created('sample', FULL_SAMPLE)
    const answer = await send('PATCH', `/entries/sample/${sample.id}`, JSON.stringify({ data: { title: 'Vertaald', caption: 'Bijschrift' }, locale: otherLocale }), admin)
    expectJson(answer, 200)
    for (const [key, headers] of CALLERS.slice(0, 3)) {
      const document = await schemaOf(headers)
      expectTaken(document, 'sample', key === 'admin' ? answer.body : await ok(`/entries/sample/${sample.id}?locale=${otherLocale}`, headers))
    }
  })

  it('takes a link\'s targets embedded or referred to, each as its caller may read it', async () => {
    const sample = await created('sample', FULL_SAMPLE)
    const scrap = await created('scrap', { title: 'Hidden', text: 'Kept' })
    const link = await created('link', { title: 'Link', lead: sample.id, either: { type: 'scrap', id: scrap.id }, many: [sample.id], mixed: [{ type: 'sample', id: sample.id }, { type: 'scrap', id: scrap.id }] })
    const [nobodys, admins, linkers] = await Promise.all([schemaOf({}), schemaOf(admin), schemaOf(as('admin_links'))])
    expectTaken(admins, 'link', link)
    expect((link.either as Payload).title).toBe('Hidden')
    const byNobody = await ok(`/entries/link/${link.id}`, {})
    expect(byNobody.either).toEqual({ type: 'scrap', id: scrap.id })
    expectTaken(nobodys, 'link', byNobody)
    expectRefused(nobodys, 'link', link)
    expectRefused(nobodys, 'link', { ...byNobody, either: scrap })

    const written = await post('/entries/link', JSON.stringify({ data: { title: 'Linked', lead: sample.id, many: [sample.id] } }), as('admin_links'))
    expectJson(written, 201)
    expect(((written.body as Payload).lead as Payload).tier).toBeUndefined()
    expectTaken(linkers, 'link', written.body)
    expectRefused(admins, 'link', written.body)
    for (const depth of [0, 1, 2, 3]) expectTaken(admins, 'link', await ok(`/entries/link/${link.id}?depth=${depth}`, admin))
    expectRefused(admins, 'link', { ...link, lead: { ...(link.lead as Payload), stray: 1 } })
  })

  it('takes a card\'s terms embedded, and an entry\'s path', async () => {
    const label = await created('label', { title: 'Schema label' }, { headers: as('admin_labels') })
    const card = await created('card', { title: 'Card', labels: [label.id], tags: [1] })
    const page = await created('page', { title: 'Page', section: 'schema', slug: `schema-${Date.now().toString(36)}` })
    expect(typeof page.uri).toBe('string')
    for (const [, headers] of CALLERS) {
      const document = await schemaOf(headers)
      expectTaken(document, 'card', await ok(`/entries/card/${card.id}`, headers))
      expectTaken(document, 'page', await ok(`/entries/page/${page.id}`, headers))
      expectTaken(document, 'label', await ok(`/entries/label/${label.id}`, headers))
    }
    expectRefused(await schemaOf(admin), 'page', { ...page, uri: 5 })
  })

  it('takes a gallery\'s images and files, a restricted one as its id to nobody, and an album embedded', async () => {
    const gallery = await created('gallery', { title: 'Schema gallery', photo: 14, snap: 11, paper: 21, attachment: 22, album: 2 })
    for (const [, headers] of CALLERS) {
      const document = await schemaOf(headers)
      const read = await ok(`/entries/gallery/${gallery.id}`, headers)
      expectTaken(document, 'gallery', read)
      if (!('Authorization' in headers)) expect([read.photo, read.attachment]).toEqual([14, 22])
    }
    const admins = await schemaOf(admin)
    expectTaken(admins, 'gallery', gallery)
    expectRefused(admins, 'gallery', { ...gallery, photo: gallery.paper })
    expectRefused(admins, 'gallery', { ...gallery, paper: gallery.snap })
    expectRefused(admins, 'gallery', { ...gallery, photo: { ...(gallery.photo as Payload), stray: 1 } })
    const { alt: _, ...withoutAlt } = gallery.photo as Payload
    expectRefused(admins, 'gallery', { ...gallery, photo: withoutAlt })
    const { url: __, ...withoutUrl } = gallery.paper as Payload
    expectRefused(admins, 'gallery', { ...gallery, paper: withoutUrl })
  })

  it('takes a landing\'s blocks, their data read with relations, images and rich text', async () => {
    const block = (type: string, data: Payload, content?: Json[]): Json => ({ type: 'block', attrs: { type, data }, ...(content ? { content } : {}) })
    const content = {
      type: 'doc',
      content: [
        { type: 'paragraph', content: [{ type: 'text', text: 'Hello ', marks: [{ type: 'strong' }] }] },
        block('hero', { headline: 'Big', tone: 'dark' }),
        block('grid', { columns: 2 }, [block('tile', { title: 'Ada', person: 1, refs: [{ type: 'dossier', id: 1 }], day: '2026-03-05' })]),
        block('figure', { photo: 14, attachment: 21 }),
        block('callout', { body: { type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: 'Note' }] }] } }),
      ],
    }
    const landing = await created('landing', { title: 'Landing', slug: `schema-${Date.now().toString(36)}`, content })
    expectTaken(await schemaOf(admin), 'landing', landing)
    for (const [, headers] of CALLERS) expectTaken(await schemaOf(headers), 'landing', await ok(`/entries/landing/${landing.id}`, headers))
  })

  it('takes an essay written, and what a draft publishes', async () => {
    const document = await schemaOf(admin)
    const lede = { type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: 'Lede' }] }] }
    expectTaken(document, 'essay', await created('essay', { title: 'Essay', lede }))
    const draft = await post('/drafts', JSON.stringify({ type: 'sample', data: FULL_SAMPLE }), admin)
    expectJson(draft, 200)
    const published = await post(`/drafts/${(draft.body as Payload).id}/publish`, '{}', admin)
    expectJson(published, 200)
    expectTaken(document, 'sample', published.body)
  })
})

describe('refusals', () => {
  it('answers a bad token before anything, and nobody never with a 401', async () => {
    expectRefusal(await get('/schema', bearer('mst_x')), 401)
    expect((await get('/schema')).status).toBe(200)
    expect((await get('/schema', as('locked'))).status).toBe(200)
  })
})
