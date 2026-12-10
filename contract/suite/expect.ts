import { expect } from 'vitest'
import { get, type Answer } from './client.ts'
import { DEFAULT_DEPTH, defaultLocale, pageOf, payloadOf, sortedEntries, withoutIgnoredKeys, type Payload, type Reader, type SeedEntry } from './seed.ts'

export const DEFAULT_PER_PAGE = 15
export const MOST_PER_PAGE = 100

export const expectJson = (answer: Answer, status: number) => {
  expect(answer.status).toBe(status)
  expect(answer.contentType).toMatch(/^application\/json\b/)
}

/* A malformed id never reaches an operation, so what words its 404 is the router's. */
export const expectRefusal = (answer: Answer, status: number, { messageIsWorded = true } = {}) => {
  expectJson(answer, status)
  const body = answer.body as Payload
  expect(Object.keys(body)).toEqual(['message'])
  expect(typeof body.message).toBe('string')
  if (messageIsWorded) expect(body.message).not.toBe('')
}

/* `matches` stands for a `where`: the entries it keeps, from the seed. */
export const expectedPage = (handle: string, { sort = [] as string[], page = 1, perPage = DEFAULT_PER_PAGE, titleOrder = undefined as string[] | undefined, locale = defaultLocale, internal = false as boolean | Reader, depth = DEFAULT_DEPTH, matches = (_entry: SeedEntry) => true } = {}) => {
  const listed = sortedEntries(handle, sort, titleOrder, locale).filter(matches)
  const total = listed.length
  return {
    data: pageOf(listed, page, perPage).map((entry) => payloadOf(handle, entry, locale, internal, depth)),
    meta: { page, perPage, total, lastPage: Math.max(1, Math.ceil(total / perPage)) },
  }
}

export const listing = async (handle: string, query: string, headers: Record<string, string> = {}) => get(`/entries/${handle}${query}`, headers)

/* Nobody is told a token would help. */
export const expectUnauthenticated = (answer: Answer) => {
  expectRefusal(answer, 401)
  expect(answer.wwwAuthenticate).toBe('Bearer')
}

export const expectListing = (answer: Answer, expected: ReturnType<typeof expectedPage>) => {
  expectJson(answer, 200)
  expect(Object.keys(answer.body as Payload).sort()).toEqual(['data', 'meta'])
  expect(withoutIgnoredKeys(answer.body)).toEqual(expected)
}

/* The order the database under test gives titles, which every other sort by title must agree with. */
export const titleOrderOf = async (handle: string, locale = defaultLocale): Promise<string[]> => {
  const answer = await listing(handle, `?locale=${locale}&sort=title&perPage=${MOST_PER_PAGE}`)
  expectJson(answer, 200)
  return (answer.body as { data: Payload[] }).data.map((payload) => payload.title as string)
}

export const expectSortedListing = async (handle: string, sort: string[], titleOrder?: string[], locale = defaultLocale) => {
  const answer = await listing(handle, `?locale=${locale}&sort=${sort.join(',')}&perPage=${MOST_PER_PAGE}`)
  expectListing(answer, expectedPage(handle, { sort, perPage: MOST_PER_PAGE, titleOrder, locale }))
}
