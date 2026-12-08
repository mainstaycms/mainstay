import type { Json } from './seed.ts'

const baseUrl = process.env.MAINSTAY_BASE_URL?.replace(/\/+$/, '')

if (!baseUrl) throw new Error('Set MAINSTAY_BASE_URL to the API root of the app under test, for example http://127.0.0.1:8000/api/mainstay')

export interface Answer {
  status: number
  contentType: string
  wwwAuthenticate: string | null
  body: Json
}

export const bearer = (secret: string): Record<string, string> => ({ Authorization: `Bearer ${secret}` })

export const get = async (path: string, headers: Record<string, string> = {}): Promise<Answer> => {
  const response = await fetch(baseUrl + path, { headers: { Accept: 'application/json', ...headers } })
  const text = await response.text()
  const { status, headers: answered } = response
  return { status, contentType: answered.get('content-type') ?? '', wwwAuthenticate: answered.get('www-authenticate'), body: text === '' ? null : JSON.parse(text) }
}
