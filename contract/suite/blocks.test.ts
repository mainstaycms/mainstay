import { describe, expect, it } from 'vitest'
import { bearer, get, post, send, type Answer } from './client.ts'
import { expectJson, expectListing, expectedPage, listing } from './expect.ts'
import { decode, filePayload, imagePayload, withoutSignatures, type SeedMedia } from './media.ts'
import { blockNamed, descriptionOf, entriesOf, locales, media, nobody, normalizedDescription, payloadOf, secretOf, tokenSeeing, types, type Json, type Payload, type Reader } from './seed.ts'
import { MINIMAL, admin, created, expectUnprocessable, jsonOf, leavesAlone, readings, totalOf, written } from './write.ts'

/* Blocks: read through `showcase` (seeded, some of its blocks written around the API), written to `landing`
   (routed, no entries in the seed). Both name hero, grid, column, figure and callout at their content's top
   level; a grid holds tiles, a column tiles, figures, callouts, columns and text. */

const [defaultLocale, otherLocale] = locales as [string, string]
const viewer = bearer(secretOf('viewer'))
const everyType: Reader = tokenSeeing(types.map(({ handle }) => handle))
const mediaItem = (id: number): SeedMedia => media.find((item) => item.id === id)!
const [split, restricted, trashed, brochure, prices] = [11, 14, 15, 21, 23].map(mediaItem) as SeedMedia[]
const strip = blockNamed('figure').fields.find(({ name }) => name === 'photo')!.sizes!

type Node = { [key: string]: Json }
const doc = (...content: Json[]): Node => ({ type: 'doc', content })
const text = (words: string, marks?: Json[]): Node => ({ type: 'text', text: words, ...(marks ? { marks } : {}) })
const paragraph = (...content: Json[]): Node => ({ type: 'paragraph', content })
const block = (type: string, data?: Payload, { id, content }: { id?: string | null; content?: Json[] } = {}): Node => ({
  type: 'block',
  attrs: { ...(id === undefined ? {} : { id }), type, ...(data === undefined ? {} : { data }) },
  ...(content === undefined ? {} : { content }),
})

const tile = (title: string, data: Payload = {}, id?: string) => block('tile', { title, ...data }, { id })

/* What each block holds for a field a write or the seed leaves out, written out rather than derived. */
const HERO = { intro: null, tone: 'light', wide: false }
const TILE = { span: 1, weight: null, day: null, at: null, person: null, refs: [], sample: null }
const FIGURE = { caption: null, attachment: null }

const read = async (handle: string, id: number, query = '', headers: Record<string, string> = admin) => {
  const answer = await get(`/entries/${handle}/${id}${query}`, headers)
  expectJson(answer, 200)
  return answer.body as Payload
}
const contentOf = async (handle: string, id: number, query = '', headers: Record<string, string> = admin) =>
  (await read(handle, id, query, headers)).content as Node

let slugs = 0
const slug = () => `blocks-${Date.now().toString(36)}-${++slugs}`
const createLanding = (content: Json, headers = admin) =>
  post('/entries/landing', JSON.stringify({ data: { title: 'Landing', slug: slug(), content } }), headers)
const landing = async (content: Json): Promise<Payload> => {
  const answer = await createLanding(content)
  expectJson(answer, 201)
  return answer.body as Payload
}
const patchLanding = (id: number, data: Payload, locale?: string) =>
  send('PATCH', `/entries/landing/${id}`, JSON.stringify({ data, ...(locale === undefined ? {} : { locale }) }), admin)

/* A refused create leaves no landing in any locale. */
const refused = async (request: () => Promise<Answer>): Promise<Answer> => {
  const before = await Promise.all(locales.map((locale) => totalOf('landing', locale)))
  const answer = await request()
  expect(await Promise.all(locales.map((locale) => totalOf('landing', locale)))).toEqual(before)
  return answer
}

/* A 422 naming the fields at fault, where a key may go on past the field's name into its value
   (`content.content.2.attrs.data.headline`): only the field it starts with is compared. */
const expectInvalidAt = (answer: Answer, fields: string[]) => {
  expectJson(answer, 422)
  const errors = (answer.body as { errors: Record<string, string[]> }).errors
  expect(typeof (answer.body as Payload).message).toBe('string')
  expect([...new Set(Object.keys(errors).map((key) => key.split('.')[0]))].sort()).toEqual([...fields].sort())
}

const blocksIn = (nodes: Json[]): Node[] => (nodes as Node[]).flatMap((node) =>
  node.type === 'block' ? [node, ...blocksIn((node.content ?? []) as Json[])] : [])
const idsIn = (content: Node): string[] => blocksIn(content.content as Json[]).map((node) => (node.attrs as Node).id as string)

describe('declaring blocks', () => {
  it.each(['landing', 'showcase'])('describes %s as any entry type: its content a document root, its blocks not named', async (handle) => {
    const answer = await get(`/types/${handle}`)
    expectJson(answer, 200)
    expect(normalizedDescription(answer.body as Payload)).toEqual(normalizedDescription(descriptionOf(handle)))
    expect(JSON.stringify(answer.body)).not.toMatch(/hero|block/)
  })
})

describe('reading blocks', () => {
  const showcases = locales.flatMap((locale) => entriesOf('showcase', locale).map(({ id }) => [locale, id] as const))

  it.each(showcases)('reads showcase %s %i as the seed holds it, to nobody at depth 0 and 1', async (locale, id) => {
    const entry = entriesOf('showcase', locale).find((candidate) => candidate.id === id)!
    for (const depth of [0, 1]) expect(await read('showcase', id, `?locale=${locale}&depth=${depth}`, {})).toEqual(payloadOf('showcase', entry, locale, nobody, depth))
  })

  it.each(showcases)('reads showcase %s %i to a token at every depth, embedded entries with the internals it sees', async (locale, id) => {
    const entry = entriesOf('showcase', locale).find((candidate) => candidate.id === id)!
    for (const depth of [0, 1, 2, 3]) {
      expect(await read('showcase', id, `?locale=${locale}&depth=${depth}`)).toEqual(payloadOf('showcase', entry, locale, everyType, depth))
      expect(await read('showcase', id, `?locale=${locale}&depth=${depth}`, viewer)).toEqual(payloadOf('showcase', entry, locale, tokenSeeing([]), depth))
    }
  })

  it('lists showcases with their blocks read, to nobody and to a token', async () => {
    expectListing(await listing('showcase', ''), expectedPage('showcase'))
    expectListing(await listing('showcase', `?locale=${otherLocale}&depth=0`, admin), expectedPage('showcase', { locale: otherLocale, internal: everyType, depth: 0 }))
  })

  it('reads each field of a block as the same field of an entry: relations to a depth, images with their copies, files whole', async () => {
    const [, hero, grid, figure] = (await contentOf('showcase', 1, '', viewer)).content as Node[]
    expect(hero).toEqual(block('hero', { headline: 'Front', intro: 'Line one\nLine two', tone: 'dark', wide: true }, { id: 'hero-1' }))
    const [ada] = (grid!.content as Node[]).map((tile) => (tile.attrs as Node).data as Payload)
    expect(ada).toMatchObject({ title: 'Ada', span: 2, weight: 7.5, day: '2026-03-05', at: '2026-03-05T10:00:00Z', sample: null })
    expect(ada!.person).toMatchObject({ id: 1, type: 'person', title: 'Ada', mentor: 2 })
    expect(ada!.refs).toEqual([expect.objectContaining({ id: 2, type: 'person' }), expect.objectContaining({ id: 1, type: 'dossier', code: 'L1' })])
    expect((figure!.attrs as Node).data).toEqual({ photo: imagePayload(split, strip, defaultLocale), caption: 'Split', attachment: filePayload(brochure, defaultLocale) })
  })

  it('gives nobody a restricted image as its id, a private target as its reference, and reads media in the trash as ids', async () => {
    const [, , grid, , mine, gone] = (await contentOf('showcase', 1, '', {})).content as Node[]
    expect(((grid!.content as Node[])[0]!.attrs as Node).data).toMatchObject({ refs: [expect.objectContaining({ id: 2, type: 'person' }), { type: 'dossier', id: 1 }] })
    expect((mine!.attrs as Node).data).toEqual({ photo: restricted.id, caption: null, attachment: null })
    expect((gone!.attrs as Node).data).toEqual({ photo: trashed.id, caption: 'Gone', attachment: prices.id })
    const signed = (await contentOf('showcase', 1, '', viewer)).content as Node[]
    expect(((signed[4]!.attrs as Node).data as Payload).photo).toEqual(imagePayload(restricted, strip, defaultLocale))
  })

  it('reads a target not written in the locale read as its reference', async () => {
    const [, grid] = (await contentOf('showcase', 1, `?locale=${otherLocale}`)).content as Node[]
    expect(((grid!.content as Node[])[0]!.attrs as Node).data).toMatchObject({ person: 3, refs: [{ type: 'dossier', id: 2 }, expect.objectContaining({ id: 1, type: 'dossier', locale: otherLocale })] })
  })

  it('copies every image at the sizes an image field of a block declares too', async () => {
    const figure = ((await contentOf('showcase', 1)).content as Node[])[3]!
    const copy = (((figure.attrs as Node).data as Payload).photo as { sizes: Record<string, { avif: string; webp: string }> }).sizes.strip!
    for (const [format, url] of [['avif', copy.avif], ['webp', copy.webp]] as const) {
      const response = await fetch(url)
      expect(response.status).toBe(200)
      expect(decode(Buffer.from(await response.arrayBuffer()))).toEqual({ format, width: 200, height: 50 })
    }
  })

  it('leaves out what was stored around the API that no write takes, and fills in what a block was stored without', async () => {
    expect(await contentOf('showcase', 2, '', {})).toEqual(doc(
      block('hero', { headline: 'Partial', ...HERO }, { id: 'hero-2' }),
      block('hero', { headline: 'Extra', ...HERO }, { id: 'hero-3' }),
      block('grid', { columns: 3 }, { id: 'grid-2', content: [block('tile', { title: 'Kept', ...TILE }, { id: 'tile-3' })] }),
      block('hero', { headline: 'Holds', ...HERO }, { id: 'hero-4' }),
      block('grid', { columns: 3 }, { id: 'grid-3' }),
      paragraph(text('After')),
    ))
  })

  it.each([
    ['content', { content: null }],
    ['a block\'s field', { 'content.hero': 'Front' }],
    ['a block\'s field by name', { headline: 'Front' }],
  ])('refuses where on %s, to nobody as to a token', async (_, where) => {
    for (const headers of [{}, admin]) expectUnprocessable(await listing('showcase', `?where=${encodeURIComponent(JSON.stringify(where))}`, headers))
  })

  it('refuses a sort by content', async () => {
    for (const sort of ['content', '-content', 'headline']) expectUnprocessable(await listing('showcase', `?sort=${sort}`))
  })
})

describe('writing blocks', () => {
  it('writes text, blocks, nested blocks and their fields, and answers them read at depth 1', async () => {
    const sent = doc(
      paragraph(text('Hello '), text('world', [{ type: 'strong' }])),
      { type: 'code_block', content: [text('  indented\n')] },
      block('hero', { headline: '  Big  ', intro: '   ', tone: 'dark' }, { id: 'h1' }),
      block('grid', { columns: 2 }, { id: 'g1', content: [tile('Ada', { person: 1, refs: [{ type: 'dossier', id: 1 }], weight: 2.5, day: '2026-03-05', at: '2026-03-05T10:00:00Z' }, 't1')] }),
      block('figure', { photo: split.id, attachment: brochure.id, caption: 'c' }, { id: 'f1' }),
      block('callout', { body: doc(paragraph(text(' spaced '))) }, { id: 'c1' }),
      block('column', {}, { id: 'col1', content: [paragraph(text('  in a column  ')), block('column', {}, { id: 'col2', content: [tile('Deep', {}, 't2')] })] }),
    )
    const body = await landing(sent)
    const adaEmbedded = payloadOf('person', entriesOf('person')[0]!, defaultLocale, everyType, 0)
    const ledger = payloadOf('dossier', entriesOf('dossier')[0]!, defaultLocale, everyType, 0)
    const expected = doc(
      paragraph(text('Hello '), text('world', [{ type: 'strong' }])),
      { type: 'code_block', content: [text('  indented\n')] },
      block('hero', { headline: 'Big', intro: null, tone: 'dark', wide: false }, { id: 'h1' }),
      block('grid', { columns: 2 }, { id: 'g1', content: [block('tile', { ...TILE, title: 'Ada', person: adaEmbedded, refs: [ledger], weight: 2.5, day: '2026-03-05', at: '2026-03-05T10:00:00Z' }, { id: 't1' })] }),
      block('figure', { photo: imagePayload(split, strip, defaultLocale), attachment: filePayload(brochure, defaultLocale), caption: 'c' }, { id: 'f1' }),
      block('callout', { body: doc(paragraph(text(' spaced '))) }, { id: 'c1' }),
      block('column', {}, { id: 'col1', content: [paragraph(text('  in a column  ')), block('column', {}, { id: 'col2', content: [block('tile', { title: 'Deep', ...TILE }, { id: 't2' })] })] }),
    )
    expect(body.content).toEqual(expected)
    expect(await contentOf('landing', body.id as number)).toEqual(expected)
    const atDepthZero = (await contentOf('landing', body.id as number, '?depth=0')).content as Node[]
    expect(((atDepthZero[3]!.content as Node[])[0]!.attrs as Node).data).toMatchObject({ person: 1, refs: [{ type: 'dossier', id: 1 }] })
  })

  it('gives a block written without an id, or with a null or blank one, an id of its own that every later read answers', async () => {
    const body = await landing(doc(block('hero', { headline: 'a' }), block('hero', { headline: 'b' }, { id: null }), block('hero', { headline: 'c' }, { id: '   ' }), block('grid', {}, { content: [tile('d')] })))
    const ids = idsIn(body.content as Node)
    expect(ids).toHaveLength(5)
    for (const id of ids) expect(id).toMatch(/\S/)
    expect(new Set(ids).size).toBe(5)
    expect(idsIn(await contentOf('landing', body.id as number))).toEqual(ids)
    expect(idsIn(await contentOf('landing', body.id as number, `?locale=${defaultLocale}&depth=0`))).toEqual(ids)
  })

  it('keeps an id as written, stripped at both ends like every string of a block\'s attrs, up to 255 characters', async () => {
    const long = 'x'.repeat(255)
    const body = await landing(doc(block('hero', { headline: 'a' }, { id: ' kept ' }), block('hero', { headline: 'b' }, { id: long }), block('hero', { headline: 'c' }, { id: 'é <b>' })))
    expect(idsIn(body.content as Node)).toEqual(['kept', long, 'é <b>'])
  })

  const column = (id: string, ...content: Json[]) => block('column', {}, { id, content })

  it.each([
    ['side by side', doc(block('hero', { headline: 'a' }, { id: 'same' }), block('hero', { headline: 'b' }, { id: 'same' }))],
    ['on a block and one inside it', doc(block('grid', {}, { id: 'same', content: [tile('t', {}, 'same')] }))],
    ['inside two grids', doc(block('grid', {}, { id: 'g1', content: [tile('t', {}, 'same')] }), block('grid', {}, { id: 'g2', content: [tile('u', {}, 'same')] }))],
    ['at the top and three columns deep', doc(block('hero', { headline: 'h' }, { id: 'same' }), column('c1', column('c2', column('same'))))],
    ['three columns deep and after them', doc(column('c1', column('c2', column('same'))), block('hero', { headline: 'h' }, { id: 'same' }))],
    ['in two columns side by side, at different depths', doc(column('c1', tile('t', {}, 'same')), column('c2', column('c3', tile('u', {}, 'same'))))],
    ['once both are stripped', doc(block('hero', { headline: 'h' }, { id: ' same' }), block('grid', {}, { id: 'g', content: [tile('t', {}, 'same\t')] }))],
  ])('refuses one id on two blocks %s, naming content and writing nothing', async (_, content) => {
    expectInvalidAt(await refused(() => createLanding(content)), ['content'])
  })

  it('tells ids apart character for character, and takes an id\'s words in a block\'s data or rich text as no id', async () => {
    const content = doc(
      block('grid', {}, { id: 'a', content: [tile('a', {}, 'A'), tile('t', {}, '01')] }),
      column('1', column('é', tile('é', {}, 'e'))),
      block('hero', { headline: 'a' }, { id: 'h' }),
      block('callout', { body: doc(paragraph(text('a'))) }, { id: 'c' }),
    )
    const body = await landing(content)
    expect(idsIn(body.content as Node)).toEqual(['a', 'A', '01', '1', 'é', 'e', 'h', 'c'])
    expect(idsIn(await contentOf('landing', body.id as number))).toEqual(['a', 'A', '01', '1', 'é', 'e', 'h', 'c'])
  })

  it('refuses an update giving one id to two blocks, leaving the entry as it was', async () => {
    const id = (await landing(doc(block('grid', {}, { id: 'g', content: [tile('t', {}, 't')] })))).id as number
    const twice = doc(block('grid', {}, { id: 'g', content: [tile('t', {}, 't')] }), block('hero', { headline: 'h' }, { id: 't' }))
    expectInvalidAt(await leavesAlone('landing', id, () => patchLanding(id, { content: twice })), ['content'])
  })

  it('holds a block\'s fields to the rules of an entry\'s: defaults for what is left out, strings stripped, blank as null, data left out as none', async () => {
    const body = await landing(doc(block('hero', { headline: '\t Plain \n', intro: '  ' }, { id: 'h' }), block('grid', undefined, { id: 'g' }), block('callout', { body: '  ' }, { id: 'c' }), block('column', undefined, { id: 'col' })))
    expect(body.content).toEqual(doc(
      block('hero', { headline: 'Plain', ...HERO }, { id: 'h' }),
      block('grid', { columns: 3 }, { id: 'g' }),
      block('callout', { body: null }, { id: 'c' }),
      block('column', {}, { id: 'col' }),
    ))
  })

  it('answers an empty content of a block as none', async () => {
    const body = await landing(doc(block('grid', {}, { id: 'g', content: [] }), block('column', {}, { id: 'col', content: [] })))
    expect(body.content).toEqual(doc(block('grid', { columns: 3 }, { id: 'g' }), block('column', {}, { id: 'col' })))
  })

  it.each([['null', null], ['an empty list', []], ['a blank string', '  ']] as const)('reads a block\'s data given as %s as none, and answers its marks back', async (_, data) => {
    const sent = { type: 'block', attrs: { id: 'g', type: 'grid', data }, marks: [] }
    const stored = { ...block('grid', { columns: 3 }, { id: 'g' }), marks: [] }
    const body = await landing(doc(sent as Node))
    expect(body.content).toEqual(doc(stored))
    expect(await contentOf('landing', body.id as number)).toEqual(doc(stored))
  })

  it('takes a content of blocks alone, and blocks nesting until the content is 99 levels deep', async () => {
    let nested = block('column', {}, { id: 'c48' })
    for (let level = 47; level >= 1; level--) nested = block('column', {}, { id: `c${level}`, content: [nested] })
    const body = await landing(doc(nested))
    expect(body.content).toEqual(doc(nested))
    expect(await contentOf('landing', body.id as number)).toEqual(doc(nested))
  })

  it('writes content per locale: a translation added holds none, and each locale\'s blocks are its own', async () => {
    const body = await landing(doc(block('hero', { headline: 'English' }, { id: 'h' })))
    const id = body.id as number
    const added = await patchLanding(id, { title: 'Nederlands', slug: slug() }, otherLocale)
    expectJson(added, 200)
    expect((added.body as Payload).content).toBeNull()
    expectJson(await patchLanding(id, { content: doc(block('hero', { headline: 'Nederlands' }, { id: 'h' })) }, otherLocale), 200)
    expect(await contentOf('landing', id, `?locale=${otherLocale}`)).toEqual(doc(block('hero', { headline: 'Nederlands', ...HERO }, { id: 'h' })))
    expect(await contentOf('landing', id)).toEqual(doc(block('hero', { headline: 'English', ...HERO }, { id: 'h' })))
  })

  it('keeps content an update leaves out, replaces it whole when given, and clears it with null', async () => {
    const id = (await landing(doc(block('hero', { headline: 'One' }, { id: 'a' }), block('hero', { headline: 'Two' }, { id: 'b' }))) as Payload).id as number
    expectJson(await patchLanding(id, { title: 'Renamed' }), 200)
    expect(idsIn(await contentOf('landing', id))).toEqual(['a', 'b'])
    expectJson(await patchLanding(id, { content: doc(block('hero', { headline: 'Two again' }, { id: 'b' })) }), 200)
    expect(await contentOf('landing', id)).toEqual(doc(block('hero', { headline: 'Two again', ...HERO }, { id: 'b' })))
    expectJson(await patchLanding(id, { content: null }), 200)
    expect(await contentOf('landing', id)).toBeNull()
  })

  it('answers GET /path with the blocks as the entry routes read them', async () => {
    const body = await landing(doc(block('hero', { headline: 'Pathed' }, { id: 'p' })))
    const answer = await get(`/path?uri=${encodeURIComponent(body.uri as string)}`)
    expectJson(answer, 200)
    expect((answer.body as Payload).content).toEqual(doc(block('hero', { headline: 'Pathed', ...HERO }, { id: 'p' })))
  })

  const hero = (data: Payload) => doc(block('hero', { headline: 'h', ...data }))
  const inGrid = (data: Payload) => doc(block('grid', {}, { content: [tile('t', data)] }))
  const figure = (data: Payload) => doc(block('figure', { photo: split.id, ...data }))

  it.each([
    ['a block of a type no list names', doc(block('retired', {}))],
    ['a block listed only inside another, at the top level', doc(tile('t'))],
    ['a block type spelled in another case', doc(block('Hero', { headline: 'h' }))],
    ['a block inside one that does not list it', doc(block('grid', {}, { content: [block('figure', { photo: split.id })] }))],
    ['a block inside one that holds no blocks', doc(block('hero', { headline: 'h' }, { content: [tile('t')] }))],
    ['text inside a block that holds no text', doc(block('grid', {}, { content: [paragraph(text('x'))] }))],
    ['text inside a block that holds blocks alone', doc(block('hero', { headline: 'h' }, { content: [paragraph(text('x'))] }))],
    ['a block inside a paragraph', doc(paragraph(block('hero', { headline: 'h' })))],
    ['a block inside a quote', doc({ type: 'blockquote', content: [block('hero', { headline: 'h' })] })],
    ['a block inside a list item', doc({ type: 'bullet_list', content: [{ type: 'list_item', content: [paragraph(text('x')), block('hero', { headline: 'h' })] }] })],
    ['a block inside a rich text field of a block', doc(block('callout', { body: doc(block('hero', { headline: 'h' })) }))],
    ['inline text straight inside a block', doc(block('column', {}, { content: [text('x')] }))],
    ['a block node with marks', doc({ ...block('hero', { headline: 'h' }), marks: [{ type: 'strong' }] })],
    ['a block node with text', doc({ ...block('hero', { headline: 'h' }), text: 'x' })],
    ['a block node with no attrs', doc({ type: 'block' })],
    ['a block node with null attrs', doc({ type: 'block', attrs: null })],
    ['a block\'s content as null', doc({ ...block('grid', {}), content: null })],
    ['the content of a block that holds nothing as null', doc({ ...block('hero', { headline: 'h' }), content: null })],
    ['attrs with another member', doc({ type: 'block', attrs: { type: 'hero', data: { headline: 'h' }, style: 'x' } })],
    ['attrs with no type', doc({ type: 'block', attrs: { data: { headline: 'h' } } })],
    ['a type that is not a string', doc({ type: 'block', attrs: { type: 5, data: {} } })],
    ['data that is a string', doc({ type: 'block', attrs: { type: 'hero', data: 'headline' } })],
    ['data that is a list', doc({ type: 'block', attrs: { type: 'hero', data: ['h'] } })],
    ['data naming a field its block does not declare', hero({ colour: 'red' })],
    ['an id that is a number', doc(block('hero', { headline: 'h' }, { id: 5 as unknown as string }))],
    ['an id past 255 characters', doc(block('hero', { headline: 'h' }, { id: 'x'.repeat(256) }))],
    ['a required text left out', doc(block('hero', {}))],
    ['a required text blank', hero({ headline: '  ' })],
    ['a required text null', hero({ headline: null })],
    ['a text past its max', hero({ headline: 'x'.repeat(41) })],
    ['a number for a text', hero({ headline: 5 })],
    ['a value no option names', hero({ tone: 'mid' })],
    ['a required select blank', hero({ tone: '' })],
    ['an integer past its max', inGrid({ span: 5 })],
    ['a fraction for an integer', inGrid({ span: 2.5 })],
    ['a required integer null', inGrid({ span: null })],
    ['a number past its max', inGrid({ weight: 11 })],
    ['a block\'s integer below its min', doc(block('grid', { columns: 0 }))],
    ['a relation to an entry that is not there', inGrid({ person: 99 })],
    ['a relation id of 0', inGrid({ person: 0 })],
    ['an object for a relation to one type', inGrid({ person: { type: 'person', id: 1 } })],
    ['a relation to a type the field does not name', inGrid({ refs: [{ type: 'story', id: 1 }] })],
    ['an id for a relation to several types', inGrid({ refs: [1] })],
    ['a target twice in a list', inGrid({ refs: [{ type: 'person', id: 1 }, { type: 'person', id: 1 }] })],
    ['a list target that is not there', inGrid({ refs: [{ type: 'dossier', id: 99 }] })],
    ['a required image null', figure({ photo: null })],
    ['a required image left out', doc(block('figure', { caption: 'x' }))],
    ['an image in the trash', figure({ photo: trashed.id })],
    ['an image the library does not hold', figure({ photo: 999 })],
    ['a document in an image field', figure({ photo: brochure.id })],
    ['a document of an extension the field does not take', figure({ attachment: 22 })],
    ['an image in a file field', figure({ attachment: split.id })],
    ['a string for a document', doc(block('callout', { body: 'words' }))],
    ['a document outside the schema', doc(block('callout', { body: doc() }))],
    ['a link not taken in a document', doc(block('callout', { body: doc(paragraph(text('x', [{ type: 'link', attrs: { href: 'javascript:alert(1)' } }]))) }))],
    ['a fault three blocks deep', doc(block('column', {}, { content: [block('column', {}, { content: [tile('')] })] }))],
  ])('refuses %s, naming content and writing nothing', async (_, content) => {
    expectInvalidAt(await refused(() => createLanding(content)), ['content'])
  })

  it('refuses a block node where the type names no blocks and in a rich text field, as any node not listed', async () => {
    const answer = await post('/entries/essay', JSON.stringify({ data: { title: 'No blocks', lede: doc(block('hero', { headline: 'h' })), content: doc(block('hero', { headline: 'h' })) } }), admin)
    expectInvalidAt(answer, ['lede', 'content'])
  })

  it('refuses an update with a fault in a block, leaving the entry as it was', async () => {
    const id = (await landing(doc(block('hero', { headline: 'Before' }, { id: 'h' })))).id as number
    expectInvalidAt(await leavesAlone('landing', id, () => patchLanding(id, { content: doc(block('hero', { headline: 'x'.repeat(41) }, { id: 'h' })) })), ['content'])
  })

  it('takes a whole number written with a point in an integer of a block, as on an entry', async () => {
    const answer = await post('/entries/landing', `{"data":${jsonOf({ title: 'Points', slug: slug(), content: written('{"type":"doc","content":[{"type":"block","attrs":{"id":"g","type":"grid","data":{"columns":2.0}}}]}') })}}`, admin)
    expectJson(answer, 201)
    expect((answer.body as Payload).content).toEqual(doc(block('grid', { columns: 2 }, { id: 'g' })))
  })
})

describe('what a content already holds', () => {
  it('keeps a target trashed since, given back anywhere in the content, and refuses it where the content did not hold it', async () => {
    const sample = await created('sample', { ...MINIMAL, title: 'Held' })
    const holding = doc(block('grid', {}, { id: 'g', content: [tile('t', { sample: sample.id as number }, 't')] }))
    const id = (await landing(holding)).id as number
    expect((await send('DELETE', `/entries/sample/${sample.id}`, null, admin)).status).toBe(204)
    const stored = await contentOf('landing', id, '?depth=0')
    expect(((((stored.content as Node[])[0]!.content as Node[])[0]!.attrs as Node).data as Payload).sample).toBe(sample.id)
    expectJson(await patchLanding(id, { content: stored }), 200)
    const twice = doc(...(stored.content as Json[]), block('grid', {}, { content: [tile('again', { sample: sample.id as number })] }))
    expectJson(await patchLanding(id, { content: twice }), 200)
    expectInvalidAt(await createLanding(holding), ['content'])
  })

  const draft = (content: Json) => post('/drafts', JSON.stringify({ type: 'showcase', entry: 1, data: { content } }), admin)
  /* Showcase 1 as read at depth 0, its images and files given back as ids. */
  const heldBack = async (): Promise<Node> => {
    const content = await contentOf('showcase', 1, '?depth=0')
    return JSON.parse(JSON.stringify(content, (key, value) => (key === 'photo' || key === 'attachment') && value !== null && typeof value === 'object' ? value.id : value))
  }

  it('keeps an image or a file in the trash given back as held (a draft equal to what is live, so none)', async () => {
    expect((await draft(await heldBack())).status).toBe(204)
  })

  it('takes one in the trash moved or named again within the same content, and nowhere else', async () => {
    const content = await heldBack()
    const [, , , , , gone] = content.content as Node[]
    const moved = doc(block('column', {}, { content: [gone!] }), block('figure', { photo: trashed.id, attachment: prices.id }))
    const answer = await draft(moved)
    expectJson(answer, 200)
    expect((await send('DELETE', `/drafts/${(answer.body as Payload).id}`, null, admin)).status).toBe(204)
    expectInvalidAt(await createLanding(doc(block('figure', { photo: trashed.id }))), ['content'])
  })
})

describe('drafts of blocks', () => {
  const save = (data: Payload, entry?: number) => post('/drafts', JSON.stringify({ type: 'landing', ...(entry === undefined ? {} : { entry }), data }), admin)
  const publish = (id: number) => send('POST', `/drafts/${id}/publish`, null, admin)

  it('saves a block with a required field empty, refuses to publish it, and publishes it once filled', async () => {
    const id = (await landing(doc(block('hero', { headline: 'Live' }, { id: 'h' })))).id as number
    const before = await readings('landing', id)
    const held = await save({ content: doc(paragraph(text('Draft ')), block('hero', { headline: '' }, { id: 'h' })) }, id)
    expectJson(held, 200)
    const draftId = (held.body as Payload).id as number
    expect(((held.body as Payload).entry as Payload).content).toMatchObject({ type: 'doc', content: [paragraph(text('Draft ')), { type: 'block', attrs: { id: 'h', type: 'hero' } }] })
    expectInvalidAt(await publish(draftId), ['content'])
    expect(await readings('landing', id)).toEqual(before)
    expectJson(await save({ content: doc(paragraph(text('Draft ')), block('hero', { headline: ' Filled ' }, { id: 'h' })) }, id), 200)
    const published = await publish(draftId)
    expectJson(published, 200)
    const expected = doc(paragraph(text('Draft ')), block('hero', { headline: 'Filled', ...HERO }, { id: 'h' }))
    expect((published.body as Payload).content).toEqual(expected)
    expect(await contentOf('landing', id)).toEqual(expected)
  })

  it('reads a draft\'s blocks as a read of the entry does, relations embedded and images whole', async () => {
    const answer = await save({ title: 'New', slug: slug(), content: doc(block('grid', {}, { id: 'g', content: [tile('t', { person: 1 }, 't')] }), block('figure', { photo: split.id }, { id: 'f' })) })
    expectJson(answer, 200)
    expect(withoutSignatures(((answer.body as Payload).entry as Payload).content)).toEqual(doc(
      block('grid', { columns: 3 }, { id: 'g', content: [block('tile', { ...TILE, title: 't', person: payloadOf('person', entriesOf('person')[0]!, defaultLocale, everyType, 0) }, { id: 't' })] }),
      block('figure', { photo: imagePayload(split, strip, defaultLocale), ...FIGURE }, { id: 'f' }),
    ))
  })

  it('refuses a draft holding a block no write takes, naming content', async () => {
    expectInvalidAt(await save({ title: 'Bad', content: doc(block('retired', {})) }), ['content'])
    expectInvalidAt(await save({ title: 'Bad', content: doc(block('hero', { headline: 5 })) }), ['content'])
    expectInvalidAt(await save({ title: 'Bad', content: doc(block('grid', {}, { id: 'same', content: [tile('t', {}, 'same')] })) }), ['content'])
  })
})
