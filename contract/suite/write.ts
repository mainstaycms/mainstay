import { expect } from 'vitest'
import { bearer, get, post, type Answer } from './client.ts'
import { expectJson } from './expect.ts'
import { locales, secretOf, withoutIgnoredKeys, type Payload } from './seed.ts'

/* What the files that write share. Writes go to `sample`, `scrap`, `link`, `card` and `label` and to the globals
   `banner`, `vault` and `board`, none of which the seed fills, so nothing reads them against it. Test
   files run one after another (vitest.config.ts), so what one file counts
   before and after a request is that request's alone. */

export const as = (key: string) => bearer(secretOf(key))
export const admin = as('admin')

/* The `sample` fields a test fills in least, which a create needs. */
export const MINIMAL = { title: 'Minimal', code: 'c', quantity: 2 }

export const MOMENT = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$/

/* A 422 from the fields: `errors` names exactly the failing fields, each with its messages, whose
   wording is not compared. */
export const expectInvalid = (answer: Answer, fields: string[]) => {
  expectJson(answer, 422)
  const body = answer.body as { message: string; errors: Record<string, string[]> }
  expect(Object.keys(body).sort()).toEqual(['errors', 'message'])
  expect(body.message).not.toBe('')
  expect(Object.keys(body.errors).sort()).toEqual([...fields].sort())
  for (const messages of Object.values(body.errors)) {
    expect(messages.length).toBeGreaterThan(0)
    for (const message of messages) expect(message).toMatch(/\S/)
  }
}

/* A 422 about the request rather than a field: a message, and `errors` only if an app has some to name. */
export const expectUnprocessable = (answer: Answer) => {
  expectJson(answer, 422)
  expect(typeof (answer.body as Payload).message).toBe('string')
}

/* A JSON number sent as it is written, which JSON.stringify would rewrite: `5.0` as `5`. */
export class Written {
  constructor(readonly text: string) {}
}
export const written = (text: string) => new Written(text)

export const jsonOf = (data: Record<string, unknown>) =>
  `{${Object.entries<unknown>(data).map(([key, value]) => `${JSON.stringify(key)}:${value instanceof Written ? value.text : JSON.stringify(value)}`).join(',')}}`

/* An entry made to be written to, as its 201 answers it. */
export const created = async (handle: string, data: Payload, { headers = admin, locale = locales[0]! } = {}): Promise<Payload> => {
  const answer = await post(`/entries/${handle}`, JSON.stringify({ data, locale }), headers)
  expectJson(answer, 201)
  return withoutIgnoredKeys(answer.body) as Payload
}

/* Every locale's read of an entry, as a token that sees its internal fields reads it. */
export const readings = async (handle: string, id: number) =>
  Promise.all(locales.map(async (locale) => {
    const answer = await get(`/entries/${handle}/${id}?locale=${locale}`, admin)
    return { status: answer.status, body: withoutIgnoredKeys(answer.body) }
  }))

/* A refused write leaves the entry as it was in every locale, its stamps included. */
export const leavesAlone = async (handle: string, id: number, request: () => Promise<Answer>): Promise<Answer> => {
  const before = await readings(handle, id)
  const answer = await request()
  expect(await readings(handle, id)).toEqual(before)
  return answer
}

/* How many entries a type holds in a locale. */
export const totalOf = async (handle: string, locale: string): Promise<number> => {
  const answer = await get(`/entries/${handle}?perPage=1&locale=${locale}`, admin)
  expectJson(answer, 200)
  return (answer.body as { meta: { total: number } }).meta.total
}

/* Past the second, so a stamp written after it differs from one written before. */
export const nextSecond = () => new Promise((resolve) => setTimeout(resolve, 1100))
