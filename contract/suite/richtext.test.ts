import { describe, expect, it } from 'vitest'
import { get, post, send, type Answer } from './client.ts'
import { expectJson, expectUnauthenticated, listing } from './expect.ts'
import { locales, type Json, type Payload } from './seed.ts'
import { admin, created, expectUnprocessable, leavesAlone, readings, totalOf } from './write.ts'

/* The suite writes documents to `essay` (its implicit `content`, localized and optional, and `lede`,
   shared and required), beside the one essay the seed holds, and to the global `notice` (`body`, localized
   and optional), which the seed leaves unwritten: the first describe on it needs a fresh seed. Tests in a
   file run in order. */

const [defaultLocale, otherLocale] = locales as [string, string]

type Node = { [key: string]: Json }

const doc = (...content: Json[]): Node => ({ type: 'doc', content })
const paragraph = (...content: Json[]): Node => ({ type: 'paragraph', content })
const text = (words: string, ...marks: Json[]): Node => marks.length === 0 ? { type: 'text', text: words } : { type: 'text', text: words, marks }
const link = (href: Json): Node => ({ type: 'link', attrs: { href } })
const linked = (href: Json): Node => doc(paragraph(text('x', link(href))))
const item = (...content: Json[]): Node => ({ type: 'list_item', content })

const LEDE = doc(paragraph(text('A lede')))

/* Every node type, mark and attribute the schema has, with each optional member left out somewhere. */
const EVERYTHING = doc(
  { type: 'heading', attrs: { level: 1 }, content: [text('One')] },
  { type: 'heading', attrs: { level: 6 }, content: [text('Six')] },
  { type: 'heading', content: [text('No level, which is 2')] },
  paragraph(
    text('Plain, '),
    text('bold', { type: 'strong' }),
    text(' and '),
    text('all of them', { type: 'strong' }, link('https://example.test/a?b=c&d=e'), { type: 'em' }, { type: 'code' }),
    { type: 'hard_break' },
    text('after a break', { type: 'em' }),
  ),
  { type: 'paragraph' },
  { type: 'paragraph', content: [] },
  { type: 'blockquote', content: [paragraph(text('Quoted')), { type: 'blockquote', content: [paragraph(text('Twice'))] }] },
  { type: 'code_block', content: [text('  indented\n\tand tabbed  ')] },
  { type: 'code_block' },
  { type: 'bullet_list', content: [item(paragraph(text('a'))), item(paragraph(text('b')), { type: 'bullet_list', content: [item(paragraph())] })] },
  { type: 'ordered_list', attrs: { order: 3 }, content: [item(paragraph(text('three')))] },
  { type: 'ordered_list', attrs: { order: 0 }, content: [item(paragraph(text('zero')), { type: 'horizontal_rule' })] },
  { type: 'ordered_list', attrs: { order: -2 }, content: [item(paragraph(text('minus two')))] },
  { type: 'ordered_list', content: [item(paragraph(text('no order, which is 1')))] },
  { type: 'horizontal_rule', content: [], marks: [] },
)

const create = (data: Record<string, unknown>, locale?: string) =>
  post('/entries/essay', JSON.stringify({ data, ...(locale === undefined ? {} : { locale }) }), admin)

const update = (id: number, data: Record<string, unknown>, locale?: string) =>
  send('PATCH', `/entries/essay/${id}`, JSON.stringify({ data, ...(locale === undefined ? {} : { locale }) }), admin)

/* A body written by hand, for what JSON.stringify never writes: `2.0`, a number past 64 bits. */
const createRaw = (content: string) => post('/entries/essay', `{"data":{"title":"Raw","lede":${JSON.stringify(LEDE)},"content":${content}}}`, admin)

/* An answer's body as the text it was sent as, for a number JSON.parse would round. */
const textOf = async (path: string): Promise<string> =>
  (await fetch(`${process.env.MAINSTAY_BASE_URL!.replace(/\/+$/, '')}${path}`, { headers: { Accept: 'application/json', ...admin } })).text()

const essay = (data: Record<string, unknown> = {}, locale?: string) => created('essay', { title: 'Essay', lede: LEDE, ...data }, { locale })

/* The entry as a token reads it, in a locale it is written in. */
const readEssay = async (id: number, locale = defaultLocale, query = ''): Promise<Payload> => {
  const answer = await get(`/entries/essay/${id}?locale=${locale}${query}`, admin)
  expectJson(answer, 200)
  return answer.body as Payload
}

/* How deep a JSON value nests, as MySQL's JSON_DEPTH counts it: a scalar or an empty object or list is 1. */
const jsonDepth = (value: Json): number =>
  value !== null && typeof value === 'object' && Object.keys(value).length > 0 ? 1 + Math.max(...Object.values(value).map(jsonDepth)) : 1

/* `errors` names exactly these fields, a place inside the value after a `.` allowed. */
const expectInvalidDocument = (answer: Answer, fields: string[]) => {
  expectJson(answer, 422)
  const errors = (answer.body as { errors: Record<string, string[]> }).errors
  expect(typeof (answer.body as Payload).message).toBe('string')
  expect([...new Set(Object.keys(errors).map((key) => key.split('.')[0]))].sort()).toEqual([...fields].sort())
}

/* A refused create leaves no essay behind in any locale. */
const refusedCreate = async (request: () => Promise<Answer>): Promise<Answer> => {
  const before = await Promise.all(locales.map((locale) => totalOf('essay', locale)))
  const answer = await request()
  expect(await Promise.all(locales.map((locale) => totalOf('essay', locale)))).toEqual(before)
  return answer
}

describe('declaring rich text', () => {
  const DOCUMENT_SCHEMA = { properties: { type: { const: 'doc' }, content: { type: 'array' } }, required: ['type', 'content'] }

  it('describes content after title on every entry type, and a rich text field as a document root, null where optional', async () => {
    const answer = await get('/types/essay')
    expectJson(answer, 200)
    const properties = ((answer.body as Payload).input as Payload).properties as Payload
    expect(Object.keys(properties)).toEqual(['title', 'content', 'lede'])
    expect(properties.content).toEqual({ type: ['object', 'null'], ...DOCUMENT_SCHEMA })
    expect(properties.lede).toEqual({ type: 'object', ...DOCUMENT_SCHEMA })
  })

  it('gives a global no content', async () => {
    const answer = await get('/types/notice')
    expectJson(answer, 200)
    expect(((answer.body as Payload).input as Payload).properties).toEqual({ body: { type: ['object', 'null'], ...DOCUMENT_SCHEMA } })
  })
})

describe('writing a document', () => {
  it('stores every node, mark and attribute as written, and every read answers it so', async () => {
    const body = await essay({ content: EVERYTHING })
    expect(body.content).toEqual(EVERYTHING)
    expect(await readEssay(body.id as number)).toEqual(body)
    expect(await readEssay(body.id as number, defaultLocale, '&depth=0')).toEqual(body)
    expect(await readEssay(body.id as number, defaultLocale, '&depth=3')).toEqual(body)
    const nobody = await get(`/entries/essay/${body.id}`)
    expectJson(nobody, 200)
    expect(nobody.body).toEqual(body)
    const listed = await listing('essay', '?perPage=100&sort=-id')
    expectJson(listed, 200)
    expect((listed.body as { data: Payload[] }).data.find((entry) => entry.id === body.id)).toEqual(body)
  })

  it('keeps the marks in the order written', async () => {
    const marked = doc(paragraph(text('x', { type: 'em' }, link('/x'), { type: 'strong' })))
    expect((await essay({ content: marked })).content).toEqual(marked)
  })

  it('keeps a text node exactly: its spaces, whitespace alone, markup and every character', async () => {
    const words = doc(
      paragraph(text('Hello '), text('world', { type: 'strong' }), text(' ')),
      paragraph(text('\t two spaces  and a line feed\n')),
      paragraph(text('<script>alert(1)</script> &amp; &lt;b&gt; "quoted" \'single\' `tick` \\ /   ​ 😀 ünïcödé')),
    )
    const body = await essay({ content: words, lede: doc(paragraph(text(' spaced lede ')))})
    expect(body.content).toEqual(words)
    expect(body.lede).toEqual(doc(paragraph(text(' spaced lede '))))
    expect(await readEssay(body.id as number)).toEqual(body)
  })

  it('keeps NUL and the other control characters inside a text node', async () => {
    const controls = doc(paragraph(text('a\u0000b\u0001c\u001fd\u007fe')), { type: 'code_block', content: [text('\u0000')] })
    const body = await essay({ content: controls })
    expect(body.content).toEqual(controls)
    expect(await readEssay(body.id as number)).toEqual(body)
  })

  it('still strips the title, which is not a document', async () => {
    expect((await essay({ title: '  Spaced  ' })).title).toBe('Spaced')
  })

  it('takes the empty document, one paragraph holding nothing, and answers it as written, not null', async () => {
    const empty = doc({ type: 'paragraph' })
    const body = await essay({ content: empty, lede: empty })
    expect(body).toMatchObject({ content: empty, lede: empty })
    expect(await readEssay(body.id as number)).toEqual(body)
  })

  it('answers null for content left out, given null, or given a blank string', async () => {
    for (const data of [{}, { content: null }, { content: '' }, { content: ' \t\n ' }]) {
      expect((await essay(data)).content).toBeNull()
    }
  })

  it.each([
    ['left out', {}],
    ['null', { lede: null }],
    ['an empty string', { lede: '' }],
    ['a blank string', { lede: '   ' }],
  ])('refuses a required rich text field %s', async (_name, data) => {
    expectInvalidDocument(await refusedCreate(() => create({ title: 'Essay', ...data })), ['lede'])
  })

  it.each([
    ['a string', 'Hello'],
    ['a number', 5],
    ['true', true],
    ['false', false],
    ['an empty list', []],
    ['a list holding a document', [LEDE]],
    ['an empty object', {}],
    ['a root that is no doc', paragraph(text('x'))],
    ['a doc with no content', { type: 'doc' }],
    ['a doc whose content is empty', doc()],
    ['a doc written in another case', { type: 'Doc', content: [paragraph()] }],
    ['a doc with a type padded with spaces', { type: ' doc ', content: [paragraph()] }],
    ['a doc in a doc', doc(doc(paragraph()))],
  ])('refuses %s as a document', async (_name, value) => {
    expectInvalidDocument(await refusedCreate(() => create({ title: 'Essay', lede: LEDE, content: value })), ['content'])
    expectInvalidDocument(await refusedCreate(() => create({ title: 'Essay', lede: value })), ['lede'])
  })

  it('names each field holding a bad document, and only those', async () => {
    expectInvalidDocument(await refusedCreate(() => create({ title: 'Essay', lede: doc(), content: 'x' })), ['content', 'lede'])
    expectInvalidDocument(await refusedCreate(() => create({ title: '', lede: LEDE, content: doc() })), ['content', 'title'])
  })

  it('takes a document of a million bytes', async () => {
    const paragraphs = Array.from({ length: 11_000 }, (_, index) => paragraph(text(`Paragraph ${index} `.padEnd(30, 'x'))))
    const big = doc(...paragraphs)
    expect(JSON.stringify({ data: { title: 'Big', lede: LEDE, content: big } }).length).toBeLessThan(1_048_576)
    const body = await essay({ content: big })
    expect(body.content).toEqual(big)
  })

  it('takes a document nesting 100 levels deep, as MySQL counts them', async () => {
    let node: Node = paragraph(text('deep'))
    for (let level = 0; level < 47; level += 1) node = { type: 'blockquote', content: [node] }
    const deep = doc(node)
    expect(jsonDepth(deep)).toBe(100)
    const body = await essay({ content: deep })
    expect(body.content).toEqual(deep)
    expect((await update(body.id as number, { content: deep })).status).toBe(200)
    expect((await readEssay(body.id as number)).content).toEqual(deep)
  })
})

describe('the schema is closed', () => {
  const inParagraph = (node: Json) => doc(paragraph(node))
  const marked = (...marks: Json[]) => inParagraph({ type: 'text', text: 'x', marks })
  const list = (type: string, ...content: Json[]) => doc({ type, content })

  it.each([
    ['a node type no schema has', doc({ type: 'image', attrs: { src: 'x.png' } })],
    ['a table', doc({ type: 'table', content: [] })],
    ['a script node', doc({ type: 'script', content: [text('alert(1)')] })],
    ['a node type in another case', doc({ type: 'Paragraph' })],
    ['an html node', doc({ type: 'html', text: '<script>alert(1)</script>' })],
    ['a block, before slice 14', doc({ type: 'block', attrs: { type: 'hero', data: {} } })],
    ['a block inside a quote', doc({ type: 'blockquote', content: [{ type: 'block', attrs: { type: 'hero', data: {} } }] })],
    ['a node with no type', doc({ content: [] })],
    ['a node whose type is a number', doc({ type: 5 })],
    ['a node that is a string', doc('paragraph')],
    ['a node that is null', doc(null)],
    ['a node that is a list', doc([paragraph()])],
    ['a member a node does not take', doc({ type: 'paragraph', onclick: 'alert(1)' })],
    ['a member on the root', { type: 'doc', content: [paragraph()], html: '<script>alert(1)</script>' }],
    ['text on a node that is not text', doc({ type: 'paragraph', text: 'x' })],
    ['an attribute a node does not take', doc({ type: 'paragraph', attrs: { align: 'left' } })],
    ['an attribute on the root', { type: 'doc', attrs: { lang: 'en' }, content: [paragraph()] }],
    ['an attribute on text', inParagraph({ type: 'text', text: 'x', attrs: { style: 'color:red' } })],
    ['a style attribute on a heading', doc({ type: 'heading', attrs: { level: 2, style: 'x' } })],
    ['attrs that are null', doc({ type: 'heading', attrs: null })],
    ['attrs that are a string', doc({ type: 'heading', attrs: 'level=2' })],
    ['content that is null', doc({ type: 'paragraph', content: null })],
    ['content that is an object', doc({ type: 'paragraph', content: { type: 'text', text: 'x' } })],
    ['content that is a string', doc({ type: 'paragraph', content: 'x' })],
    ['marks that are null', inParagraph({ type: 'text', text: 'x', marks: null })],
    ['marks that are an object', inParagraph({ type: 'text', text: 'x', marks: { type: 'strong' } })],
    ['a heading below the first level', doc({ type: 'heading', attrs: { level: 0 } })],
    ['a heading past the sixth level', doc({ type: 'heading', attrs: { level: 7 } })],
    ['a level that is a string', doc({ type: 'heading', attrs: { level: '2' } })],
    ['a level with a fraction', doc({ type: 'heading', attrs: { level: 2.5 } })],
    ['a level that is null', doc({ type: 'heading', attrs: { level: null } })],
    ['an order that is a string', doc({ type: 'ordered_list', attrs: { order: '1' }, content: [item(paragraph())] })],
    ['an order with a fraction', doc({ type: 'ordered_list', attrs: { order: 1.5 }, content: [item(paragraph())] })],
    ['an order that is null', doc({ type: 'ordered_list', attrs: { order: null }, content: [item(paragraph())] })],
    ['an order that is true', doc({ type: 'ordered_list', attrs: { order: true }, content: [item(paragraph())] })],
    ['text with no text', inParagraph({ type: 'text' })],
    ['text that is empty', inParagraph({ type: 'text', text: '' })],
    ['text that is a number', inParagraph({ type: 'text', text: 5 })],
    ['text that is null', inParagraph({ type: 'text', text: null })],
    ['text holding content', inParagraph({ type: 'text', text: 'x', content: [text('y')] })],
    ['text at the top', doc(text('x'))],
    ['a hard break at the top', doc({ type: 'hard_break' })],
    ['a paragraph in a paragraph', inParagraph(paragraph(text('x')))],
    ['a heading in a paragraph', inParagraph({ type: 'heading', attrs: { level: 2 } })],
    ['a list item at the top', doc(item(paragraph()))],
    ['a list item in a quote', doc({ type: 'blockquote', content: [item(paragraph())] })],
    ['a list holding a paragraph', list('bullet_list', paragraph())],
    ['an ordered list holding text', list('ordered_list', text('x'))],
    ['a list item starting with a list', list('bullet_list', item({ type: 'bullet_list', content: [item(paragraph())] }))],
    ['a list item starting with a heading', list('bullet_list', item({ type: 'heading', attrs: { level: 2 } }))],
    ['an empty list item', list('bullet_list', item())],
    ['an empty bullet list', list('bullet_list')],
    ['an empty ordered list', doc({ type: 'ordered_list', attrs: { order: 1 }, content: [] })],
    ['an empty quote', list('blockquote')],
    ['a quote holding text', list('blockquote', text('x'))],
    ['a hard break in a code block', list('code_block', { type: 'hard_break' })],
    ['a paragraph in a code block', list('code_block', paragraph())],
    ['content in a horizontal rule', list('horizontal_rule', text('x'))],
    ['content in a hard break', inParagraph({ type: 'hard_break', content: [text('x')] })],
    ['a mark no schema has', marked({ type: 'underline' })],
    ['a script mark', marked({ type: 'script' })],
    ['a mark in another case', marked({ type: 'Strong' })],
    ['a mark with no type', marked({ attrs: {} })],
    ['a mark that is a string', marked('strong')],
    ['a mark that is null', marked(null)],
    ['a mark given twice', marked({ type: 'em' }, { type: 'strong' }, { type: 'em' })],
    ['a link given twice', marked(link('/a'), link('/b'))],
    ['a member a mark does not take', marked({ type: 'strong', onclick: 'alert(1)' })],
    ['an attribute a mark does not take', marked({ type: 'strong', attrs: { style: 'x' } })],
    ['a link with a target', marked({ type: 'link', attrs: { href: '/x', target: '_blank' } })],
    ['a link with a title', marked({ type: 'link', attrs: { href: '/x', title: 'x' } })],
    ['a link with an onclick', marked({ type: 'link', attrs: { href: '/x', onclick: 'alert(1)' } })],
    ['a link with no attrs', marked({ type: 'link' })],
    ['a link with no href', marked({ type: 'link', attrs: {} })],
    ['a link whose attrs are null', marked({ type: 'link', attrs: null })],
    ['a mark on a paragraph', doc({ ...paragraph(text('x')), marks: [{ type: 'strong' }] })],
    ['a mark on the root', { type: 'doc', content: [paragraph()], marks: [{ type: 'strong' }] }],
    ['a mark on text in a code block', list('code_block', text('x', { type: 'strong' }))],
    ['a link on text in a code block', list('code_block', text('x', link('/x')))],
  ])('refuses %s', async (_name, value) => {
    expectInvalidDocument(await refusedCreate(() => create({ title: 'Essay', lede: LEDE, content: value })), ['content'])
  })

  it.each([
    ['a level written with a point', '{"type":"doc","content":[{"type":"heading","attrs":{"level":2.0}}]}'],
    ['a level written with an exponent', '{"type":"doc","content":[{"type":"heading","attrs":{"level":2e0}}]}'],
    ['an order written with a point', '{"type":"doc","content":[{"type":"ordered_list","attrs":{"order":1.0},"content":[{"type":"list_item","content":[{"type":"paragraph"}]}]}]}'],
    ['an order past 64 bits', '{"type":"doc","content":[{"type":"ordered_list","attrs":{"order":9223372036854775808},"content":[{"type":"list_item","content":[{"type":"paragraph"}]}]}]}'],
  ])('refuses %s', async (_name, content) => {
    expectInvalidDocument(await refusedCreate(() => createRaw(content)), ['content'])
  })

  it('takes an order at either end of the signed 64-bit range, and answers every digit', async () => {
    for (const order of ['9223372036854775807', '-9223372036854775808']) {
      const content = `{"type":"doc","content":[{"type":"ordered_list","attrs":{"order":${order}},"content":[{"type":"list_item","content":[{"type":"paragraph"}]}]}]}`
      const answer = await createRaw(content)
      expectJson(answer, 201)
      expect(await textOf(`/entries/essay/${(answer.body as Payload).id}`)).toContain(`"order":${order}`)
    }
  })
})

describe('links', () => {
  it.each([
    'https://example.test/a?b=c&d=e',
    'http://example.test',
    'HTTPS://EXAMPLE.TEST',
    'HtTp://example.test',
    'mailto:someone@example.test?subject=Hi there&body=x',
    'MAILTO:someone@example.test',
    'tel:+31 20 123 4567',
    '/docs/fields',
    'docs/fields',
    'fields#text',
    '#top',
    '#step:2',
    '?page=2',
    '?a=1&b=2',
    '/search?q=a:b&c=d',
    '//cdn.example.test/logo.svg',
    '.',
    '../up',
    'javascript%3Aalert(1)',
    'https://example.test/"onmouseover="alert(1)',
    'https:javascript:alert(1)',
    ' ',
  ])('takes %j, and answers it as written', async (href) => {
    const body = await essay({ content: linked(href) })
    expect(body.content).toEqual(linked(href))
  })

  it.each([
    'javascript:alert(1)',
    'JAVASCRIPT:alert(1)',
    'JaVaScRiPt:alert(1)',
    ' javascript:alert(1)',
    'javascript :alert(1)',
    'java\tscript:alert(1)',
    'java\nscript:alert(1)',
    'java\rscript:alert(1)',
    '\u0000javascript:alert(1)',
    '\u0001javascript:alert(1)',
    'javascript:alert(1)\u0000',
    '\u001fjavascript:alert(1)',
    '\u007fjavascript:alert(1)',
    ' javascript:alert(1)',
    '﻿javascript:alert(1)',
    '​javascript:alert(1)',
    'javascript&#58;alert(1)',
    'javascript&#x3A;alert(1)',
    'javascript&#X3a;alert(1)',
    'javascript&colon;alert(1)',
    '&#106;avascript:alert(1)',
    '&#x6A;avascript&#x3A;alert(1)',
    'javascript&#58//alert(1)',
    'data:text/html,<script>alert(1)</script>',
    'DATA:text/html;base64,PHNjcmlwdD5hbGVydCgxKTwvc2NyaXB0Pg==',
    'vbscript:msgbox(1)',
    'file:///etc/passwd',
    'blob:https://example.test/x',
    'ftp://example.test',
    'x:y',
    'a&b',
    '/docs\n',
    'https://example.test/\ttab',
    'https://example.test/\u0000',
    'mailto:x@example.test\r\nBcc: y@example.test',
    '',
    5,
    true,
    null,
    ['/x'],
    { href: '/x' },
  ])('refuses %j', async (href) => {
    expectInvalidDocument(await refusedCreate(() => create({ title: 'Essay', lede: LEDE, content: linked(href) })), ['content'])
  })

  it('judges the href of a link in the lede, and in a heading, as in content', async () => {
    const heading = doc({ type: 'heading', attrs: { level: 2 }, content: [text('x', link('javascript:alert(1)'))] })
    expectInvalidDocument(await refusedCreate(() => create({ title: 'Essay', lede: linked('javascript:alert(1)') })), ['lede'])
    expectInvalidDocument(await refusedCreate(() => create({ title: 'Essay', lede: LEDE, content: heading })), ['content'])
  })
})

describe('updating a document', () => {
  it('keeps a document left out, replaces one given whole, and clears an optional one given null', async () => {
    const before = await essay({ content: EVERYTHING })
    const id = before.id as number
    const titled = await update(id, { title: 'Retitled' })
    expectJson(titled, 200)
    expect(titled.body).toMatchObject({ content: EVERYTHING, lede: LEDE })
    const replacement = doc(paragraph(text('New '), text('text', { type: 'em' })))
    const replaced = await update(id, { content: replacement, lede: replacement })
    expectJson(replaced, 200)
    expect(replaced.body).toMatchObject({ content: replacement, lede: replacement })
    for (const value of [null, '', '  ']) {
      const cleared = await update(id, { content: replacement })
      expectJson(cleared, 200)
      const answer = await update(id, { content: value })
      expectJson(answer, 200)
      expect((answer.body as Payload).content).toBeNull()
      expect(await readEssay(id)).toEqual(answer.body)
    }
  })

  it('refuses a required one given null or blank, or any bad document, changing nothing', async () => {
    const { id } = await essay({ content: LEDE })
    for (const data of [{ lede: null }, { lede: '' }, { lede: doc() }, { content: linked('javascript:alert(1)') }, { content: doc({ type: 'paragraph', onclick: 'x' }) }]) {
      const field = Object.keys(data)[0]!
      expectInvalidDocument(await leavesAlone('essay', id as number, () => update(id as number, data)), [field])
    }
  })

  it('holds content per locale and the shared lede in every locale', async () => {
    const english = doc(paragraph(text('English')))
    const dutch = doc(paragraph(text('Nederlands')))
    const { id } = await essay({ content: english })
    const added = await update(id as number, { title: 'Essay NL' }, otherLocale)
    expectJson(added, 200)
    expect(added.body).toMatchObject({ locale: otherLocale, content: null, lede: LEDE })
    const translated = await update(id as number, { content: dutch }, otherLocale)
    expectJson(translated, 200)
    expect(translated.body).toMatchObject({ content: dutch })
    const lede = doc(paragraph(text('Shared')))
    expectJson(await update(id as number, { lede }, otherLocale), 200)
    const [inDefault, inOther] = await readings('essay', id as number)
    expect(inDefault!.body).toMatchObject({ content: english, lede })
    expect(inOther!.body).toMatchObject({ content: dutch, lede })
  })

  it('writes content into a new entry in the locale named only', async () => {
    const dutch = doc(paragraph(text('Alleen Nederlands')))
    const body = await essay({ content: dutch }, otherLocale)
    expect(body.content).toEqual(dutch)
    expect((await get(`/entries/essay/${body.id}?locale=${defaultLocale}`, admin)).status).toBe(404)
  })
})

/* The seed's essay 1 holds `42` in its required lede, as only a seed or a database edited by hand can. */
describe('reading a stored value that is no document', () => {
  const SEEDED = 1

  it.each([['nobody', {}], ['a token', admin]])('answers a required field holding one as null, to %s', async (_name, headers) => {
    const answer = await get(`/entries/essay/${SEEDED}?locale=${defaultLocale}`, headers)
    expectJson(answer, 200)
    expect(answer.body).toMatchObject({ id: SEEDED, title: 'Stored around', content: null })
    expect(answer.body).toHaveProperty('lede', null)
  })

  it('answers it as null in a listing, which starts with the seeded essay', async () => {
    const answer = await listing('essay', '')
    expectJson(answer, 200)
    const [first] = (answer.body as { data: Payload[] }).data
    expect(first).toMatchObject({ id: SEEDED, content: null })
    expect(first).toHaveProperty('lede', null)
  })
})

describe('where and sort', () => {
  it.each([
    { content: null },
    { content: { '=': null } },
    { content: { '!=': null } },
    { content: 'x' },
    { content: { in: [null] } },
    { content: LEDE },
    { lede: { '!=': null } },
    { lede: LEDE },
  ])('refuses where %j', async (where) => {
    for (const headers of [admin, {}]) {
      expectUnprocessable(await listing('essay', `?where=${encodeURIComponent(JSON.stringify(where))}`, headers))
    }
  })

  it.each(['content', '-content', 'lede', '-lede', 'title,content'])('refuses sort=%s', async (sort) => {
    expectUnprocessable(await listing('essay', `?sort=${sort}`))
    expectUnprocessable(await listing('article', `?sort=${sort.replace('lede', 'content')}`))
  })
})

describe('a global\'s rich text', () => {
  const put = (data: Record<string, unknown>, locale?: string, headers = admin) =>
    send('PUT', '/globals/notice', JSON.stringify({ data, ...(locale === undefined ? {} : { locale }) }), headers)

  const readNotice = (locale: string) => get(`/globals/notice?locale=${locale}`)

  it('refuses a bad document on the first write, leaving the global unwritten', async () => {
    for (const body of [doc(), linked('javascript:alert(1)'), 'text', doc({ type: 'paragraph', style: 'x' })]) {
      expectInvalidDocument(await put({ body }, otherLocale), ['body'])
    }
    for (const locale of locales) expect((await readNotice(locale)).status).toBe(404)
  })

  it('refuses content, which a global does not hold, as an unknown key', async () => {
    const answer = await put({ content: LEDE }, otherLocale)
    expectJson(answer, 422)
    expect(Object.keys(answer.body as Payload)).toEqual(['message'])
    for (const locale of locales) expect((await readNotice(locale)).status).toBe(404)
  })

  it('writes a document in the locale named, as written, and reads it there only', async () => {
    const dutch = doc(paragraph(text('Let op: '), text('morgen', { type: 'strong' })))
    const answer = await put({ body: dutch }, otherLocale)
    expectJson(answer, 200)
    expect(answer.body).toEqual({ id: (answer.body as Payload).id, type: 'notice', locale: otherLocale, createdAt: (answer.body as Payload).createdAt, updatedAt: (answer.body as Payload).updatedAt, body: dutch })
    const read = await readNotice(otherLocale)
    expectJson(read, 200)
    expect(read.body).toEqual(answer.body)
    expect((await readNotice(defaultLocale)).status).toBe(404)
  })

  it('adds a locale with the body left out as null, keeps it when left out, and clears it with null', async () => {
    const added = await put({}, defaultLocale)
    expectJson(added, 200)
    expect((added.body as Payload).body).toBeNull()
    const english = doc(paragraph(text('Mind '), text('tomorrow', { type: 'em' })))
    expectJson(await put({ body: english }), 200)
    const kept = await put({})
    expectJson(kept, 200)
    expect((kept.body as Payload).body).toEqual(english)
    const cleared = await put({ body: null })
    expectJson(cleared, 200)
    expect((cleared.body as Payload).body).toBeNull()
    const other = await readNotice(otherLocale)
    expect((other.body as Payload).body).toEqual(doc(paragraph(text('Let op: '), text('morgen', { type: 'strong' }))))
  })

  it('refuses nobody', async () => {
    expectUnauthenticated(await put({ body: LEDE }, defaultLocale, {}))
  })
})
