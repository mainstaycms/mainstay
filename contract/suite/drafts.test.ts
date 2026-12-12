import { describe, expect, it } from 'vitest'
import { get, post, send, type Answer } from './client.ts'
import { expectJson, expectRefusal, expectUnauthenticated } from './expect.ts'
import { locales, type Json, type Payload } from './seed.ts'
import { MINIMAL, MOMENT, admin, as, created, expectInvalid, expectUnprocessable, leavesAlone, nextSecond, readings } from './write.ts'

const [defaultLocale, otherLocale] = locales as [string, string]

/* Drafts are saved to `sample`, `link`, `card` and `essay` entries this file creates, and to the global
   `ticker`, which the seed leaves unwritten and without a draft. Seeded entries are only asked about by
   callers who are refused. */

interface Draft {
  id: number
  entryId: number | null
  entry: Payload
  fields: string[]
  locales: Record<string, string[]>
  updatedAt: string
}

const save = (body: Json | string, headers = admin, contentType?: string | null) =>
  post('/drafts', typeof body === 'string' ? body : JSON.stringify(body), headers, contentType)

const readDraft = (id: number, locale?: string, headers = admin) =>
  get(`/drafts/${id}${locale === undefined ? '' : `?locale=${locale}`}`, headers)

const draftFor = (type: string, entry?: number | string, query = '', headers = admin) =>
  get(`/drafts?type=${type}${entry === undefined ? '' : `&entry=${entry}`}${query}`, headers)

const publish = (id: number, headers = admin) => send('POST', `/drafts/${id}/publish`, null, headers)

const discard = (id: number, headers = admin) => send('DELETE', `/drafts/${id}`, null, headers)

/* A draft answer: exactly its six keys, its own stamp a moment. */
const expectDraft = (answer: Answer): Draft => {
  expectJson(answer, 200)
  const draft = answer.body as unknown as Draft
  expect(Object.keys(draft).sort()).toEqual(['entry', 'entryId', 'fields', 'id', 'locales', 'updatedAt'])
  expect(draft.id).toBeGreaterThan(0)
  expect(draft.updatedAt).toMatch(MOMENT)
  return draft
}

const saved = async (body: Json, headers = admin): Promise<Draft> => expectDraft(await save(body, headers))

const sorted = (names: string[]) => [...names].sort()

/* A 422 naming the fields at fault, where a key may go on past the field's name into its value
   (`tags.0`): only the field it starts with is compared. */
const expectInvalidAt = (answer: Answer, fields: string[]) => {
  expectJson(answer, 422)
  const errors = (answer.body as { errors: Record<string, string[]> }).errors
  expect([...new Set(Object.keys(errors).map((key) => key.split('.')[0]))].sort()).toEqual(sorted(fields))
}

/* Which fields a draft holds, compared whatever their order. */
const expectHolds = (draft: Draft, fields: string[], held: Record<string, string[]>) => {
  expect(sorted(draft.fields)).toEqual(sorted(fields))
  expect(Object.fromEntries(Object.entries(draft.locales).map(([locale, names]) => [locale, sorted(names)]))).toEqual(
    Object.fromEntries(Object.entries(held).map(([locale, names]) => [locale, sorted(names)])),
  )
}

/* Codes are a `text` of at most 8: one no other test or run has. */
const freshCode = () => `d${Math.random().toString(36).slice(2, 9)}`

const sample = (data: Payload = {}, headers = admin, locale = defaultLocale) =>
  created('sample', { ...MINIMAL, code: freshCode(), ...data }, { headers, locale })

const readEntry = async (handle: string, id: number, locale = defaultLocale, headers = admin): Promise<Payload> => {
  const answer = await get(`/entries/${handle}/${id}?locale=${locale}`, headers)
  expectJson(answer, 200)
  return answer.body as Payload
}

const totalWhere = async (handle: string, where: Payload, locale = defaultLocale, headers = admin): Promise<number> => {
  const answer = await get(`/entries/${handle}?locale=${locale}&where=${encodeURIComponent(JSON.stringify(where))}`, headers)
  expectJson(answer, 200)
  return (answer.body as { meta: { total: number } }).meta.total
}

/* What a draft of an entry not published yet reads as: no id, null stamps, only what it holds. */
const unpublished = (type: string, held: Payload, locale = defaultLocale) => ({ type, locale, uri: null, createdAt: null, updatedAt: null, ...held })

/* `ticker` first, while it is unwritten and has no draft: these run in order. */
describe('a global’s draft', () => {
  const HEADLINE = { headline: 'Drafted' }

  it('has none, and the global is not written, before the first save', async () => {
    expectRefusal(await draftFor('ticker'), 404)
    for (const locale of locales) expectRefusal(await get(`/globals/ticker?locale=${locale}`, admin), 404)
  })

  it('refuses a first save without a locale with 404, as a first PUT is', async () => {
    expectRefusal(await save({ type: 'ticker', data: HEADLINE }), 404)
    expectRefusal(await draftFor('ticker'), 404)
  })

  it('is started by a save naming its locale, with no id and nothing live', async () => {
    const draft = await saved({ type: 'ticker', data: HEADLINE, locale: defaultLocale }, as('admin_ticker_edit'))
    expect(draft.entryId).toBeNull()
    expect(draft.entry).toEqual({ type: 'ticker', locale: defaultLocale, createdAt: null, updatedAt: null, ...HEADLINE })
    expectHolds(draft, [], { [defaultLocale]: ['headline'] })
    expect(expectDraft(await draftFor('ticker'))).toEqual(draft)
    expect(expectDraft(await readDraft(draft.id))).toEqual(draft)
    expectRefusal(await get('/globals/ticker'), 404)
    expectRefusal(await get('/globals/ticker', admin), 404)
  })

  it('is read without an entry: naming one is a 422', async () => {
    expectUnprocessable(await draftFor('ticker', 1))
    expectUnprocessable(await save({ type: 'ticker', entry: 1, data: HEADLINE }))
  })

  it('is read and saved with edit of the global, and not with publish alone', async () => {
    expectRefusal(await draftFor('ticker', undefined, '', as('admin_ticker_publish')), 403)
    expectRefusal(await save({ type: 'ticker', data: { code: 'x' } }, as('admin_ticker_publish')), 403)
    expectRefusal(await draftFor('ticker', undefined, '', as('banner_writer')), 403)
    expectDraft(await draftFor('ticker', undefined, '', as('admin_ticker_edit')))
  })

  it('is published with publish of the global alone, which writes it for the first time', async () => {
    const draft = expectDraft(await draftFor('ticker'))
    expectRefusal(await publish(draft.id, as('admin_ticker_edit')), 403)
    const answer = await publish(draft.id, as('admin_ticker_publish'))
    expectJson(answer, 200)
    const body = answer.body as Payload
    expect(body.createdAt).toMatch(MOMENT)
    expect(body).toEqual({ id: body.id, type: 'ticker', locale: defaultLocale, createdAt: body.createdAt, updatedAt: body.createdAt, ...HEADLINE, code: null })
    const read = await get('/globals/ticker')
    expectJson(read, 200)
    expect(read.body).toEqual(body)
    expectRefusal(await readDraft(draft.id), 404)
    expectRefusal(await draftFor('ticker'), 404)
  })

  it('changes nothing live until it is published, and reads over a PUT made meanwhile', async () => {
    const draft = await saved({ type: 'ticker', data: { code: 'c1' } }, as('admin_ticker_edit'))
    expect(draft.entryId).toBeNull()
    expectHolds(draft, ['code'], {})
    const live = await get('/globals/ticker', admin)
    expect((live.body as Payload).code).toBeNull()
    const put = await send('PUT', '/globals/ticker', JSON.stringify({ data: { headline: 'Live' } }), admin)
    expectJson(put, 200)
    const after = put.body as Payload
    expect(expectDraft(await draftFor('ticker')).entry).toEqual({ ...after, secret: null, code: 'c1' })
    await nextSecond()
    const answer = await publish(draft.id)
    expectJson(answer, 200)
    const body = answer.body as Payload
    expect(body).toEqual({ ...after, secret: null, code: 'c1', updatedAt: body.updatedAt })
    expect(Date.parse(body.updatedAt as string)).toBeGreaterThan(Date.parse(after.updatedAt as string))
  })

  it('holding an internal field, is refused to a publisher who does not see it', async () => {
    const draft = await saved({ type: 'ticker', data: { secret: 'hidden' } })
    const before = await get('/globals/ticker', admin)
    expectRefusal(await publish(draft.id, as('admin_ticker_publish')), 403)
    expect(await get('/globals/ticker', admin)).toEqual(before)
    expect(expectDraft(await readDraft(draft.id))).toEqual(draft)
    const answer = await publish(draft.id)
    expectJson(answer, 200)
    expect((answer.body as Payload).secret).toBe('hidden')
    expect('secret' in ((await get('/globals/ticker')).body as Payload)).toBe(false)
  })
})

describe('saving and reading the draft of a live entry', () => {
  it('holds what differs and changes nothing live', async () => {
    const live = await sample({ caption: 'Live', rank: 1 })
    const changes = { caption: 'Drafted', rank: 9, secret: 'drafted' }
    const answer = await leavesAlone('sample', live.id as number, () => save({ type: 'sample', entry: live.id, data: changes }))
    const draft = expectDraft(answer)
    expect(draft.entryId).toBe(live.id)
    expect(draft.entry).toEqual({ ...live, ...changes })
    expectHolds(draft, ['rank', 'secret'], { [defaultLocale]: ['caption'] })
    expect(expectDraft(await readDraft(draft.id))).toEqual(draft)
    expect(expectDraft(await draftFor('sample', live.id as number))).toEqual(draft)
  })

  it('merges later saves into the one draft, and takes out a value equal to what is live', async () => {
    const live = await sample({ caption: 'Live', notes: 'Notes', rank: 1 })
    const first = await saved({ type: 'sample', entry: live.id, data: { caption: 'A', rank: 1 } })
    expectHolds(first, [], { [defaultLocale]: ['caption'] })
    const second = await saved({ type: 'sample', entry: live.id, data: { notes: 'B' } })
    expect(second.id).toBe(first.id)
    expectHolds(second, [], { [defaultLocale]: ['caption', 'notes'] })
    const third = await saved({ type: 'sample', draft: first.id, data: { caption: 'Live' } })
    expect(third.id).toBe(first.id)
    expectHolds(third, [], { [defaultLocale]: ['notes'] })
    expect(third.entry).toEqual({ ...live, notes: 'B' })
  })

  it('answers 204 with no body and is gone once a save leaves it changing nothing', async () => {
    const live = await sample({ rank: 1 })
    const draft = await saved({ type: 'sample', entry: live.id, data: { rank: 2 } })
    const answer = await save({ type: 'sample', entry: live.id, data: { rank: 1 } })
    expect(answer.status).toBe(204)
    expect(answer.body).toBeNull()
    expectRefusal(await readDraft(draft.id), 404)
    expectRefusal(await draftFor('sample', live.id as number), 404)
    expectRefusal(await publish(draft.id), 404)
  })

  it('reads over what is live now, so a change made live since shows through', async () => {
    const live = await sample({ rank: 1, caption: 'Live' })
    const draft = await saved({ type: 'sample', entry: live.id, data: { rank: 9 } })
    await nextSecond()
    const patched = await send('PATCH', `/entries/sample/${live.id}`, JSON.stringify({ data: { caption: 'Changed' } }), admin)
    expectJson(patched, 200)
    const reread = expectDraft(await readDraft(draft.id))
    expect(reread.entry).toEqual({ ...(patched.body as Payload), rank: 9 })
  })

  it('strips strings at both ends and takes blank as null', async () => {
    const live = await sample({ caption: 'Live', notes: 'Notes' })
    const draft = await saved({ type: 'sample', entry: live.id, data: { caption: '  Padded \t', notes: ' \n ' } })
    expect(draft.entry).toMatchObject({ caption: 'Padded', notes: null })
  })

  it('takes a required field left empty, which publish then refuses', async () => {
    const live = await sample()
    const draft = await saved({ type: 'sample', entry: live.id, data: { code: null } })
    expectHolds(draft, ['code'], {})
    expectInvalid(await leavesAlone('sample', live.id as number, () => publish(draft.id)), ['code'])
    expect(expectDraft(await readDraft(draft.id))).toEqual(draft)
  })

  it('keeps a required number left empty from being published as 0', async () => {
    const live = await sample()
    const draft = await saved({ type: 'sample', entry: live.id, data: { weight: null } })
    expectHolds(draft, ['weight'], {})
    expectInvalid(await leavesAlone('sample', live.id as number, () => publish(draft.id)), ['weight'])
  })

  it('holds a required boolean given null as false, so nothing where the entry already says so', async () => {
    const live = await sample({ active: false })
    expect((await save({ type: 'sample', entry: live.id, data: { active: null } })).status).toBe(204)
    expectRefusal(await draftFor('sample', live.id as number), 404)
  })

  it.each([
    ['a number past max', { quantity: 11 }, ['quantity']],
    ['text past max', { code: 'ninechars' }, ['code']],
    ['an option in another case', { size: 'S' }, ['size']],
    ['a moment that is no date', { at: '2026-13-45T00:00:00Z' }, ['at']],
    ['a day that is not one', { day: '2026-02-30' }, ['day']],
    ['a fraction on an integer', { rank: 1.5 }, ['rank']],
    ['a list where a value goes', { caption: ['x'] }, ['caption']],
    ['several at once', { quantity: 0, size: 'xl' }, ['quantity', 'size']],
  ])('checks every value as an update does: %s is a 422 that saves nothing', async (_name, data, fields) => {
    const live = await sample()
    expectInvalid(await save({ type: 'sample', entry: live.id, data }), fields)
    expectRefusal(await draftFor('sample', live.id as number), 404)
  })

  it.each(['bogus', 'Title', 'id', 'updatedAt'])('refuses the key %s, which no field has, with 422', async (key) => {
    const live = await sample()
    expectRefusal(await save({ type: 'sample', entry: live.id, data: { [key]: 'x', quantity: 'many' } }), 422)
    expectRefusal(await draftFor('sample', live.id as number), 404)
  })

  it('adds a locale the entry is not written in, holding only what it is given there', async () => {
    const live = await sample()
    const draft = await saved({ type: 'sample', entry: live.id, data: { title: 'Titel', caption: 'Bijschrift' }, locale: otherLocale })
    const { title: _title, content: _content, caption: _caption, notes: _notes, motto: _motto, day: _day, ...shared } = live
    expect(draft.entry).toEqual({ ...shared, locale: otherLocale, title: 'Titel', caption: 'Bijschrift' })
    expectHolds(draft, [], { [otherLocale]: ['title', 'caption'] })
    expect(expectDraft(await readDraft(draft.id, defaultLocale)).entry).toEqual(live)
    expectRefusal(await get(`/entries/sample/${live.id}?locale=${otherLocale}`, admin), 404)
  })

  it('refuses a save without a locale to an entry not written in the default one, with 404', async () => {
    const live = await sample({}, admin, otherLocale)
    expectRefusal(await save({ type: 'sample', entry: live.id, data: { rank: 3 } }), 404)
    expectRefusal(await draftFor('sample', live.id as number, `&locale=${otherLocale}`), 404)
  })

  it('is a 404 in a locale it has nothing in', async () => {
    const live = await sample()
    const draft = await saved({ type: 'sample', entry: live.id, data: { rank: 3 } })
    expectRefusal(await readDraft(draft.id, otherLocale), 404)
    expectRefusal(await draftFor('sample', live.id as number, `&locale=${otherLocale}`), 404)
  })
})

describe('a draft of an entry not published yet', () => {
  it('has no id, no stamps and only the fields it holds', async () => {
    const code = freshCode()
    const draft = await saved({ type: 'sample', data: { title: 'New', code, quantity: 3, caption: 'Caption' } })
    expect(draft.entryId).toBeNull()
    expect(draft.entry).toEqual(unpublished('sample', { title: 'New', code, quantity: 3, caption: 'Caption' }))
    expectHolds(draft, ['code', 'quantity'], { [defaultLocale]: ['title', 'caption'] })
    expect(expectDraft(await readDraft(draft.id))).toEqual(draft)
    expectRefusal(await readDraft(draft.id, otherLocale), 404)
  })

  it('may hold nothing at all', async () => {
    const draft = await saved({ type: 'sample', data: {} })
    expect(draft.entry).toEqual(unpublished('sample', {}))
    expectHolds(draft, [], { [defaultLocale]: [] })
  })

  it('is a new draft at every save that names none, and one draft for saves that name it', async () => {
    const first = await saved({ type: 'sample', data: { title: 'One' } })
    const second = await saved({ type: 'sample', data: { title: 'One' } })
    expect(second.id).not.toBe(first.id)
    const merged = await saved({ type: 'sample', draft: first.id, data: { rank: 4 } })
    expect(merged.id).toBe(first.id)
    expect(merged.entry).toEqual(unpublished('sample', { title: 'One', rank: 4 }))
  })

  it('is no entry: not listed, not counted, not found', async () => {
    const code = freshCode()
    await saved({ type: 'sample', data: { title: 'Hidden', code, quantity: 2 } })
    expect(await totalWhere('sample', { code })).toBe(0)
    expect(await totalWhere('sample', { code }, defaultLocale, {})).toBe(0)
    expect(await totalWhere('sample', { title: 'Hidden' }, defaultLocale, {})).toBe(0)
  })

  it('is created by its publish, with the defaults of what it does not hold, and is then gone', async () => {
    const code = freshCode()
    const draft = await saved({ type: 'sample', data: { title: 'Born', code, quantity: 2 } })
    const answer = await publish(draft.id)
    expectJson(answer, 200)
    const body = answer.body as Payload
    expect(body.id).toBeGreaterThan(0)
    expect(body.createdAt).toMatch(MOMENT)
    expect(body).toEqual({
      id: body.id, type: 'sample', locale: defaultLocale, uri: null, createdAt: body.createdAt, updatedAt: body.createdAt,
      title: 'Born', content: null, code, caption: null, notes: null, motto: 'hello', quantity: 2, rank: null, score: null, weight: 1.5,
      active: false, checked: null, day: null, at: null, size: 'm', tone: 'warm', secret: null, tier: 3,
    })
    expect(await readEntry('sample', body.id as number)).toEqual(body)
    expectRefusal(await get(`/entries/sample/${body.id}?locale=${otherLocale}`, admin), 404)
    expectRefusal(await readDraft(draft.id), 404)
    expectRefusal(await publish(draft.id), 404)
    expect(await totalWhere('sample', { code })).toBe(1)
  })

  it('refuses a publish while a required field is missing, creating nothing and keeping the draft', async () => {
    const draft = await saved({ type: 'sample', data: { title: 'Unfinished', caption: freshCode() } })
    expectInvalid(await publish(draft.id), ['code', 'quantity'])
    expect(await totalWhere('sample', { caption: draft.entry.caption as string })).toBe(0)
    expect(expectDraft(await readDraft(draft.id))).toEqual(draft)
  })

  it('publishes a required boolean held empty as false', async () => {
    const live = await sample({ active: true })
    const draft = await saved({ type: 'sample', entry: live.id, data: { active: null } })
    expectHolds(draft, ['active'], {})
    const answer = await publish(draft.id)
    expectJson(answer, 200)
    expect((answer.body as Payload).active).toBe(false)

    const added = await saved({ type: 'sample', data: { title: 'Blank', code: freshCode(), quantity: 2, active: ' ' } })
    const published = await publish(added.id)
    expectJson(published, 200)
    expect((published.body as Payload).active).toBe(false)
  })

  it('is created in every locale it holds, answered in the first', async () => {
    const code = freshCode()
    const draft = await saved({ type: 'sample', data: { title: 'Both', code, quantity: 2, caption: 'English' } })
    await saved({ type: 'sample', draft: draft.id, data: { title: 'Beide', caption: 'Nederlands' }, locale: otherLocale })
    const answer = await publish(draft.id)
    expectJson(answer, 200)
    const body = answer.body as Payload
    expect(body).toMatchObject({ locale: defaultLocale, title: 'Both', caption: 'English' })
    expect(await readEntry('sample', body.id as number, otherLocale)).toEqual({ ...body, locale: otherLocale, title: 'Beide', caption: 'Nederlands' })
  })

  it('held in another locale only, is created there only', async () => {
    const code = freshCode()
    const draft = await saved({ type: 'sample', data: { title: 'Alleen', code, quantity: 2 }, locale: otherLocale })
    expectRefusal(await readDraft(draft.id), 404)
    expect(expectDraft(await readDraft(draft.id, otherLocale)).entry).toEqual(unpublished('sample', { title: 'Alleen', code, quantity: 2 }, otherLocale))
    const answer = await publish(draft.id)
    expectJson(answer, 200)
    expect((answer.body as Payload).locale).toBe(otherLocale)
    expectRefusal(await get(`/entries/sample/${(answer.body as Payload).id}?locale=${defaultLocale}`, admin), 404)
  })

  it('is owned, once published, by the account that started it, whoever publishes it', async () => {
    const draft = await saved({ type: 'sample', data: { title: 'Mine', code: freshCode(), quantity: 2 } }, as('writer_edit_only'))
    const answer = await publish(draft.id)
    expectJson(answer, 200)
    const id = (answer.body as Payload).id as number
    expectJson(await send('PATCH', `/entries/sample/${id}`, JSON.stringify({ data: { rank: 2 } }), as('writer')), 200)
    expectRefusal(await send('PATCH', `/entries/sample/${id}`, JSON.stringify({ data: { rank: 3 } }), as('admin_samples')), 403)
  })
})

describe('publishing the draft of a live entry', () => {
  it('writes only the fields it holds, over what changed live since', async () => {
    const live = await sample({ rank: 1, caption: 'Live', notes: 'Notes' })
    const draft = await saved({ type: 'sample', entry: live.id, data: { rank: 9, caption: 'Drafted' } })
    const patched = await send('PATCH', `/entries/sample/${live.id}`, JSON.stringify({ data: { notes: 'Changed', caption: 'Also' } }), admin)
    expectJson(patched, 200)
    await nextSecond()
    const answer = await publish(draft.id)
    expectJson(answer, 200)
    const body = answer.body as Payload
    expect(body).toEqual({ ...(patched.body as Payload), rank: 9, caption: 'Drafted', updatedAt: body.updatedAt })
    expect(body.createdAt).toBe(live.createdAt)
    expect(Date.parse(body.updatedAt as string)).toBeGreaterThan(Date.parse((patched.body as Payload).updatedAt as string))
    expect(await readEntry('sample', live.id as number)).toEqual(body)
    expect(await readEntry('sample', live.id as number, defaultLocale, {})).toEqual(Object.fromEntries(Object.entries(body).filter(([key]) => key !== 'secret' && key !== 'tier')))
    expectRefusal(await readDraft(draft.id), 404)
    expectRefusal(await draftFor('sample', live.id as number), 404)
  })

  it('sets updatedAt even where what it holds is live by then', async () => {
    const live = await sample({ rank: 1 })
    const draft = await saved({ type: 'sample', entry: live.id, data: { rank: 5 } })
    expectJson(await send('PATCH', `/entries/sample/${live.id}`, JSON.stringify({ data: { rank: 5 } }), admin), 200)
    const before = await readEntry('sample', live.id as number)
    await nextSecond()
    const answer = await publish(draft.id)
    expectJson(answer, 200)
    expect(answer.body).toEqual({ ...before, updatedAt: (answer.body as Payload).updatedAt })
    expect(Date.parse((answer.body as Payload).updatedAt as string)).toBeGreaterThan(Date.parse(before.updatedAt as string))
  })

  it('adds the locale the draft adds, which needs its title', async () => {
    const live = await sample()
    const draft = await saved({ type: 'sample', entry: live.id, data: { caption: 'Bijschrift' }, locale: otherLocale })
    expectInvalid(await leavesAlone('sample', live.id as number, () => publish(draft.id)), ['title'])
    await saved({ type: 'sample', entry: live.id, data: { title: 'Titel' }, locale: otherLocale })
    const answer = await publish(draft.id)
    expectJson(answer, 200)
    const body = answer.body as Payload
    expect(body).toEqual({ ...live, locale: otherLocale, title: 'Titel', caption: 'Bijschrift', notes: null, motto: 'hello', day: null, content: null, updatedAt: body.updatedAt })
    expect((await readEntry('sample', live.id as number)).updatedAt).toBe(body.updatedAt)
  })

  it('holding shared fields only, is answered in the first locale the entry is written in', async () => {
    const live = await sample({ rank: 1 }, admin, otherLocale)
    const draft = await saved({ type: 'sample', entry: live.id, data: { rank: 4 }, locale: otherLocale })
    expectHolds(draft, ['rank'], {})
    const answer = await publish(draft.id)
    expectJson(answer, 200)
    expect(answer.body).toMatchObject({ locale: otherLocale, rank: 4 })
  })

  it('is refused while its entry is trashed: every draft route answers 404', async () => {
    const live = await sample()
    const draft = await saved({ type: 'sample', entry: live.id, data: { rank: 7 } })
    expect((await send('DELETE', `/entries/sample/${live.id}`, null, admin)).status).toBe(204)
    expectRefusal(await readDraft(draft.id), 404)
    expectRefusal(await draftFor('sample', live.id as number), 404)
    expectRefusal(await save({ type: 'sample', draft: draft.id, data: { rank: 8 } }), 404)
    expectRefusal(await save({ type: 'sample', entry: live.id, data: { rank: 8 } }), 404)
    expectRefusal(await publish(draft.id), 404)
    expectRefusal(await discard(draft.id), 404)
    expectRefusal(await readDraft(draft.id, undefined, {}), 404)
    expectRefusal(await get(`/entries/sample/${live.id}`, admin), 404)
  })
})

describe('discarding', () => {
  it('deletes the draft and changes nothing live', async () => {
    const live = await sample()
    const draft = await saved({ type: 'sample', entry: live.id, data: { rank: 6 } })
    const answer = await leavesAlone('sample', live.id as number, () => discard(draft.id))
    expect(answer.status).toBe(204)
    expect(answer.body).toBeNull()
    expectRefusal(await readDraft(draft.id), 404)
    expectRefusal(await publish(draft.id), 404)
    expectRefusal(await discard(draft.id), 404)
    expectRefusal(await draftFor('sample', live.id as number), 404)
  })

  it('discards an entry not published yet, which then never was', async () => {
    const code = freshCode()
    const draft = await saved({ type: 'sample', data: { title: 'Gone', code, quantity: 2 } })
    expect((await discard(draft.id)).status).toBe(204)
    expectRefusal(await publish(draft.id), 404)
    expect(await totalWhere('sample', { code })).toBe(0)
  })
})

describe('relations, terms and documents in a draft', () => {
  it('reads a relation it holds at depth 1, and checks its targets at the save', async () => {
    const target = await sample({ caption: 'Target' })
    const draft = await saved({ type: 'link', data: { title: 'Link', lead: target.id } })
    expect(draft.entry).toEqual(unpublished('link', { title: 'Link', lead: target }))
    expectInvalidAt(await save({ type: 'link', data: { title: 'Link', lead: 2147483000 } }), ['lead'])
  })

  it('refuses at publish a target trashed since the save', async () => {
    const target = await sample()
    const lead = await sample()
    const link = await created('link', { title: 'Link', lead: lead.id })
    const draft = await saved({ type: 'link', entry: link.id, data: { many: [target.id] } })
    expect((await send('DELETE', `/entries/sample/${target.id}`, null, admin)).status).toBe(204)
    const answer = await leavesAlone('link', link.id as number, () => publish(draft.id))
    expectInvalidAt(answer, ['many'])
    /* Whoever may publish may not be one who may read: the target's id is the draft's to know. */
    expect(JSON.stringify(answer.body)).not.toMatch(new RegExp(`\\b${target.id}\\b`))
  })

  it('holds terms in order, refusing a term that is not there, and changes no terms filter until published', async () => {
    const label = await created('label', { title: 'Draft label' }, { headers: as('admin_labels') })
    const card = await created('card', { title: 'Card', labels: [label.id], tags: [1] })
    expectInvalidAt(await save({ type: 'card', entry: card.id, data: { tags: [2147483000] } }), ['tags'])
    const draft = await saved({ type: 'card', entry: card.id, data: { tags: [2, 1] } })
    expect(((draft.entry.tags as Payload[]) ?? []).map((tag) => tag.id)).toEqual([2, 1])
    expect(await totalWhere('card', { id: card.id as number, tags: 2 })).toBe(0)
    expect(await totalWhere('card', { id: card.id as number, tags: 2 }, defaultLocale, {})).toBe(0)
    expectJson(await publish(draft.id), 200)
    expect(await totalWhere('card', { id: card.id as number, tags: 2 })).toBe(1)
  })

  it('needs a required terms field only at publish', async () => {
    const draft = await saved({ type: 'card', data: { title: 'Untagged' } })
    expectInvalid(await publish(draft.id), ['labels'])
  })

  it('keeps a document as written and refuses one outside the schema', async () => {
    const lede = { type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: 'Hello ' }, { type: 'text', text: 'world', marks: [{ type: 'strong' }] }] }] }
    const content = { type: 'doc', content: [{ type: 'code_block', content: [{ type: 'text', text: '  indented\n' }] }] }
    const draft = await saved({ type: 'essay', data: { title: 'Essay', lede, content } })
    expect(draft.entry).toEqual(unpublished('essay', { title: 'Essay', lede, content }))
    expectInvalid(await save({ type: 'essay', data: { lede: { type: 'doc', content: [{ type: 'image' }] } } }), ['lede'])
    const answer = await publish(draft.id)
    expectJson(answer, 200)
    expect(answer.body).toMatchObject({ lede, content })
  })
})

describe('what else sees a draft: nothing', () => {
  it('leaves reads, listings, where and totals on the live entry, for nobody and a token alike', async () => {
    const code = freshCode()
    const live = await sample({ code, caption: 'Live' })
    const drafted = freshCode()
    await saved({ type: 'sample', entry: live.id, data: { code: drafted, caption: 'Drafted', title: 'Drafted title' } })
    for (const headers of [{}, admin, as('writer')]) {
      expect((await get(`/entries/sample/${live.id}`, headers)).body).toMatchObject({ code, caption: 'Live', title: live.title })
      expect(await totalWhere('sample', { code: drafted }, defaultLocale, headers)).toBe(0)
      expect(await totalWhere('sample', { code }, defaultLocale, headers)).toBe(1)
    }
  })

  it('leaves an entry embedding another as live', async () => {
    const target = await sample({ caption: 'Live' })
    const link = await created('link', { title: 'Link', lead: target.id })
    await saved({ type: 'sample', entry: target.id, data: { caption: 'Drafted' } })
    for (const headers of [{}, admin]) {
      const read = await get(`/entries/link/${link.id}`, headers)
      expectJson(read, 200)
      expect(((read.body as Payload).lead as Payload).caption).toBe('Live')
    }
  })
})

describe('who may', () => {
  it('refuses nobody every draft route with 401, a public type’s draft too, changing nothing', async () => {
    const live = await sample()
    const draft = await saved({ type: 'sample', entry: live.id, data: { rank: 3 } })
    const fresh = await saved({ type: 'sample', data: { title: 'Fresh' } })
    const refusals = [
      () => readDraft(draft.id, undefined, {}),
      () => draftFor('sample', live.id as number, '', {}),
      () => save({ type: 'sample', entry: live.id, data: { rank: 4 } }, {}),
      () => save({ type: 'sample', draft: fresh.id, data: { rank: 4 } }, {}),
      () => save({ type: 'sample', data: { title: 'Nobody' } }, {}),
      () => publish(draft.id, {}),
      () => discard(draft.id, {}),
      () => publish(fresh.id, {}),
      () => draftFor('ticker', undefined, '', {}),
      () => save({ type: 'ticker', data: { code: 'n' } }, {}),
      () => draftFor('memo', 1, '', {}),
      () => save({ type: 'memo', entry: 1, data: { body: 'x' } }, {}),
    ]
    for (const refused of refusals) expectUnauthenticated(await leavesAlone('sample', live.id as number, refused))
    expect(expectDraft(await readDraft(draft.id))).toEqual(draft)
    expect(expectDraft(await readDraft(fresh.id))).toEqual(fresh)
  })

  it('answers a draft id that is not there 404, to nobody too', async () => {
    for (const headers of [{}, admin, as('admin_reader')]) {
      expectRefusal(await readDraft(2147483000, undefined, headers), 404)
      expectRefusal(await publish(2147483000, headers), 404)
      expectRefusal(await discard(2147483000, headers), 404)
    }
  })

  it('refuses a token without edit every draft, whether or not the entry has one', async () => {
    const live = await sample()
    expectRefusal(await draftFor('sample', live.id as number, '', as('admin_reader')), 403)
    const draft = await saved({ type: 'sample', entry: live.id, data: { rank: 3 } })
    expectRefusal(await draftFor('sample', live.id as number, '', as('admin_reader')), 403)
    expectRefusal(await readDraft(draft.id, undefined, as('admin_reader')), 403)
    expectRefusal(await draftFor('article', 101, '', as('article_editor')), 403)
    expectRefusal(await save({ type: 'article', entry: 101, data: { views: 1 } }, as('article_editor')), 403)
  })

  it('lets edit alone start, read, save and discard a new entry’s draft, and not publish it', async () => {
    const editor = as('writer_edit_only')
    const draft = await saved({ type: 'sample', data: { title: 'Edit only', code: freshCode(), quantity: 2 } }, editor)
    expect(expectDraft(await readDraft(draft.id, undefined, editor))).toEqual(draft)
    await saved({ type: 'sample', draft: draft.id, data: { rank: 2 } }, editor)
    expectRefusal(await publish(draft.id, editor), 403)
    expect((await discard(draft.id, editor)).status).toBe(204)
  })

  it('needs edit_published to draft a live entry, and publish to put it live', async () => {
    const live = await sample({}, as('writer'))
    expectRefusal(await save({ type: 'sample', entry: live.id, data: { rank: 3 } }, as('writer_edit_only')), 403)
    const draft = await saved({ type: 'sample', entry: live.id, data: { rank: 3 } }, as('writer_drafter'))
    expectRefusal(await leavesAlone('sample', live.id as number, () => publish(draft.id, as('writer_drafter'))), 403)
    expectRefusal(await readDraft(draft.id, undefined, as('writer_publish_only')), 403)
    expectRefusal(await save({ type: 'sample', entry: live.id, data: { rank: 4 } }, as('writer_publish_only')), 403)
    expectRefusal(await discard(draft.id, as('writer_publish_only')), 403)
    expectRefusal(await discard(draft.id, as('writer_delete_only')), 403)
    const answer = await publish(draft.id, as('writer_publish_only'))
    expectJson(answer, 200)
    const { secret: _secret, tier: _tier, ...visible } = { ...live, rank: 3 }
    expect(answer.body).toEqual({ ...visible, updatedAt: (answer.body as Payload).updatedAt })
  })

  it('refuses a publisher who does not see an internal field the draft holds, writing nothing', async () => {
    const live = await sample({}, as('writer'))
    const draft = await saved({ type: 'sample', entry: live.id, data: { secret: 'hidden', rank: 2 } }, as('writer'))
    expectRefusal(await leavesAlone('sample', live.id as number, () => publish(draft.id, as('writer_publish_only'))), 403)
    expect(expectDraft(await readDraft(draft.id, undefined, as('writer')))).toEqual(draft)
    expectJson(await publish(draft.id, as('writer')), 200)
  })

  it('keeps another account’s new entry from a token without edit_others', async () => {
    const draft = await saved({ type: 'sample', data: { title: 'Admin’s', code: freshCode(), quantity: 2 } })
    const writer = as('writer')
    expectRefusal(await readDraft(draft.id, undefined, writer), 403)
    expectRefusal(await save({ type: 'sample', draft: draft.id, data: { rank: 1 } }, writer), 403)
    expectRefusal(await publish(draft.id, writer), 403)
    expectRefusal(await discard(draft.id, writer), 403)
    expect(expectDraft(await readDraft(draft.id))).toEqual(draft)
    /* Every token of the account that started it shares it. */
    expect(expectDraft(await readDraft(draft.id, undefined, as('admin_samples')))).toEqual(draft)
  })

  it('makes a live entry’s draft the entry’s: its owner reaches what another account saved', async () => {
    const live = await sample({}, as('writer'))
    const draft = await saved({ type: 'sample', entry: live.id, data: { rank: 7 } })
    expect(expectDraft(await draftFor('sample', live.id as number, '', as('writer'))).id).toBe(draft.id)
    expectJson(await publish(draft.id, as('writer')), 200)
    const other = await sample()
    expectRefusal(await save({ type: 'sample', entry: other.id, data: { rank: 7 } }, as('writer')), 403)
    const adminDraft = await saved({ type: 'sample', entry: other.id, data: { rank: 7 } })
    expectRefusal(await readDraft(adminDraft.id, undefined, as('writer')), 403)
  })
})

describe('the request', () => {
  it.each([
    ['no type', { data: { title: 'x' } }],
    ['a handle no type has', { type: 'nope', data: { title: 'x' } }],
  ])('answers a save naming %s 404', async (_name, body) => {
    expectRefusal(await save(body), 404)
  })

  it('reads the body as JSON only: another content type names no type', async () => {
    expectRefusal(await save({ type: 'sample', data: { title: 'x' } }, admin, 'text/plain'), 404)
  })

  it.each([
    ['a taxonomy', { type: 'label', data: { title: 'x' } }],
    ['both an entry and a draft', { type: 'sample', entry: 1, draft: 1, data: { title: 'x' } }],
    ['an entry that is a string', { type: 'sample', entry: 'abc', data: { title: 'x' } }],
    ['an entry that is a fraction', { type: 'sample', entry: 1.5, data: { title: 'x' } }],
    ['a list as data', { type: 'sample', data: [1, 2] }],
    ['no data', { type: 'sample' }],
    ['a locale that is no content locale', { type: 'sample', data: { title: 'x' }, locale: 'de' }],
  ])('refuses a save with %s, 422', async (_name, body) => {
    expectUnprocessable(await save(body as Json))
  })

  it('answers the shape of what names a draft before looking for it, to nobody too', async () => {
    for (const headers of [admin, {}]) {
      expectUnprocessable(await save({ type: 'sample', entry: 2147483000, draft: 2147483000, data: {} }, headers))
      expectUnprocessable(await save({ type: 'sample', entry: 'abc', draft: 2147483000, data: {} }, headers))
    }
  })

  it('reads the query stripped at both ends', async () => {
    const live = await sample({ rank: 1 })
    const draft = await saved({ type: 'sample', entry: live.id, data: { rank: 2 } })
    expect(expectDraft(await draftFor('%20sample', `%20${live.id}%20`))).toEqual(draft)
  })

  it('answers 404 for an entry or a draft that is not there or of another type', async () => {
    expectRefusal(await save({ type: 'sample', entry: 2147483000, data: { rank: 1 } }), 404)
    expectRefusal(await save({ type: 'sample', draft: 2147483000, data: { rank: 1 } }), 404)
    const draft = await saved({ type: 'sample', data: { title: 'Sample' } })
    expectRefusal(await save({ type: 'link', draft: draft.id, data: { title: 'x' } }), 404)
    expectRefusal(await draftFor('sample', 2147483000), 404)
  })

  it.each([
    ['no entry on an entry type', 'type=sample'],
    ['an entry that is not a whole number', 'type=sample&entry=abc'],
    ['a taxonomy', 'type=label&entry=1'],
  ])('refuses reading the draft of %s, 422', async (_name, query) => {
    expectUnprocessable(await get(`/drafts?${query}`, admin))
  })

  it('refuses a locale that is no content locale on a draft read', async () => {
    const live = await sample()
    const draft = await saved({ type: 'sample', entry: live.id, data: { rank: 3 } })
    expectUnprocessable(await readDraft(draft.id, 'de'))
    expectUnprocessable(await draftFor('sample', live.id as number, '&locale=de'))
  })

  it.each([
    ['PATCH', '/drafts/1'],
    ['PUT', '/drafts'],
    ['GET', '/drafts/1/publish'],
  ])('has no %s %s, 405', async (method, path) => {
    expectRefusal(await send(method, path, method === 'GET' ? null : '{}', admin), 405, { messageIsWorded: false })
  })

  it('takes only a whole number as a draft id in the path', async () => {
    expectRefusal(await get('/drafts/abc', admin), 404, { messageIsWorded: false })
  })
})

describe('racing', () => {
  it('makes one draft of saves racing on one entry, keeping every field', async () => {
    const live = await sample()
    const changes = [{ rank: 3 }, { score: 2.5 }, { caption: 'Racing' }, { notes: 'Racing' }]
    const answers = await Promise.all(changes.map((data) => save({ type: 'sample', entry: live.id, data })))
    const ids = answers.map((answer) => expectDraft(answer).id)
    expect(new Set(ids).size).toBe(1)
    const draft = expectDraft(await draftFor('sample', live.id as number))
    expectHolds(draft, ['rank', 'score'], { [defaultLocale]: ['caption', 'notes'] })
  })

  it('publishes a draft once however many publishes race, creating one entry', async () => {
    const code = freshCode()
    const draft = await saved({ type: 'sample', data: { title: 'Once', code, quantity: 2 } })
    const answers = await Promise.all([1, 2, 3, 4, 5].map(() => publish(draft.id)))
    expect(answers.filter((answer) => answer.status === 200)).toHaveLength(1)
    for (const answer of answers.filter((each) => each.status !== 200)) expectRefusal(answer, 404)
    expect(await totalWhere('sample', { code })).toBe(1)
  })

  it('puts live a save that raced the publish and was answered 200', async () => {
    for (let round = 0; round < 4; round++) {
      const live = await sample({ rank: 1 })
      const draft = await saved({ type: 'sample', entry: live.id, data: { caption: 'Racing' } })
      const [published, savedAnswer] = await Promise.all([publish(draft.id), save({ type: 'sample', draft: draft.id, data: { rank: 7 } })])
      expectJson(published, 200)
      const now = await readEntry('sample', live.id as number)
      if (savedAnswer.status === 200) {
        expect(now.rank).toBe(7)
      } else {
        expectRefusal(savedAnswer, 404)
        expect(now.rank).toBe(1)
      }
      expect(now.caption).toBe('Racing')
    }
  })

  it('never brings back an entry trashed while its draft is published', async () => {
    const live = await sample()
    const draft = await saved({ type: 'sample', entry: live.id, data: { rank: 5 } })
    const [published, deleted] = await Promise.all([publish(draft.id), send('DELETE', `/entries/sample/${live.id}`, null, admin)])
    expect(deleted.status).toBe(204)
    expect([200, 404]).toContain(published.status)
    expectRefusal(await get(`/entries/sample/${live.id}`, admin), 404)
    for (const reading of await readings('sample', live.id as number)) expect(reading.status).toBe(404)
  })
})
