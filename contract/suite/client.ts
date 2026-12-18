import type { Json } from './seed.ts'

export const baseUrl = process.env.MAINSTAY_BASE_URL?.replace(/\/+$/, '')

if (!baseUrl) throw new Error('Set MAINSTAY_BASE_URL to the API root of the app under test, for example http://127.0.0.1:8000/api/mainstay')

export interface Answer {
  status: number
  contentType: string
  wwwAuthenticate: string | null
  body: Json
}

export const bearer = (secret: string): Record<string, string> => ({ Authorization: `Bearer ${secret}` })

/* A body that is not JSON is kept as its text, for the test to refuse by its content type. */
const answerOf = async (response: Response): Promise<Answer> => {
  const text = await response.text()
  const { status, headers: answered } = response
  const contentType = answered.get('content-type') ?? ''
  const body = text === '' ? null : /^application\/json\b/.test(contentType) ? JSON.parse(text) : text
  return { status, contentType, wwwAuthenticate: answered.get('www-authenticate'), body }
}

export const get = async (path: string, headers: Record<string, string> = {}): Promise<Answer> =>
  answerOf(await fetch(baseUrl + path, { headers: { Accept: 'application/json', ...headers } }))

/* `body` is sent byte for byte, so a test can send what JSON.stringify never writes. A null
   `contentType` sends no Content-Type at all. */
export const send = async (method: string, path: string, body: string | null, headers: Record<string, string> = {}, contentType: string | null = 'application/json'): Promise<Answer> => {
  const declared: Record<string, string> = contentType === null || body === null ? {} : { 'Content-Type': contentType }
  const bytes = body === null ? undefined : new TextEncoder().encode(body)
  return answerOf(await fetch(baseUrl + path, { method, body: bytes, headers: { Accept: 'application/json', ...declared, ...headers } }))
}

export const post = async (path: string, body: string, headers: Record<string, string> = {}, contentType: string | null = 'application/json'): Promise<Answer> =>
  send('POST', path, body, headers, contentType)
