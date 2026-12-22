import { request } from 'node:http'
import { readFileSync } from 'node:fs'

export const adminUrl = process.env.MAINSTAY_ADMIN_URL?.replace(/\/+$/, '')

if (!adminUrl) throw new Error('Set MAINSTAY_ADMIN_URL to the admin root of the app under test, for example http://127.0.0.1:8000/admin')

export const SESSION_COOKIE = 'mainstay_session'

export interface SetCookie {
  name: string
  value: string
  /* Attribute names lowercased; a flag such as HttpOnly holds true. */
  attributes: Map<string, string | true>
}

export interface Page {
  status: number
  /* Resolved against the address asked, so a relative and an absolute Location compare alike. */
  location: string | null
  contentType: string
  body: string
  /* The body as sent, for what is no text (a font). */
  bytes: Buffer
  headers: Record<string, string | string[] | undefined>
  cookies: SetCookie[]
}

const parseSetCookie = (header: string): SetCookie => {
  const [pair = '', ...rest] = header.split(';')
  const split = pair.indexOf('=')
  const attributes = new Map<string, string | true>()
  for (const attribute of rest) {
    const at = attribute.indexOf('=')
    if (at === -1) attributes.set(attribute.trim().toLowerCase(), true)
    else attributes.set(attribute.slice(0, at).trim().toLowerCase(), attribute.slice(at + 1).trim())
  }
  return { name: pair.slice(0, split).trim(), value: pair.slice(split + 1).trim(), attributes }
}

const isCleared = (cookie: SetCookie): boolean => {
  const maxAge = cookie.attributes.get('max-age')
  if (typeof maxAge === 'string') return Number(maxAge) <= 0
  const expires = cookie.attributes.get('expires')
  return typeof expires === 'string' && Date.parse(expires) <= Date.now()
}

/* The seconds a cookie is kept for: Max-Age where it is given, else from Expires. Null for a session cookie. */
export const lifetimeOf = (cookie: SetCookie): number | null => {
  const maxAge = cookie.attributes.get('max-age')
  if (typeof maxAge === 'string') return Number(maxAge)
  const expires = cookie.attributes.get('expires')
  return typeof expires === 'string' ? Math.round((Date.parse(expires) - Date.now()) / 1000) : null
}

/* The form token of a page: the value of its `<input name="_token">`, attributes in any order. */
export const formTokenOf = (html: string): string => {
  const input = html.match(/<input\b[^>]*\bname="_token"[^>]*>/)?.[0]
  const token = input?.match(/\bvalue="([^"]*)"/)?.[1]
  if (!token) throw new Error(`The page holds no <input name="_token">:\n${html.slice(0, 2000)}`)
  return token
}

/*
 | One browser: a cookie jar sent back to the app's host as a browser would (every cookie the admin sets has Path
 | `/`), redirects not followed, so a test reads each Location. `headers` may name a Host other than the address's.
 */
export class Browser {
  readonly jar = new Map<string, string>()

  constructor(cookies: Iterable<[string, string]> = []) {
    for (const [name, value] of cookies) this.jar.set(name, value)
  }

  /* Another browser holding only the cookies `keep` chooses from this one's. */
  copy(keep: (name: string) => boolean = () => true): Browser {
    return new Browser([...this.jar].filter(([name]) => keep(name)))
  }

  /* `path` is under the admin, or an absolute address (the build's files may be served anywhere). */
  get(path: string, headers: Record<string, string> = {}): Promise<Page> {
    return this.send('GET', path, null, headers)
  }

  post(path: string, fields: Record<string, string>, headers: Record<string, string> = {}): Promise<Page> {
    return this.send('POST', path, new URLSearchParams(fields).toString(), { 'Content-Type': 'application/x-www-form-urlencoded', ...headers })
  }

  /* A form whose fields may repeat a name (`rows[]`), in order. */
  postEntries(path: string, fields: [string, string][], headers: Record<string, string> = {}): Promise<Page> {
    return this.send('POST', path, new URLSearchParams(fields).toString(), { 'Content-Type': 'application/x-www-form-urlencoded', ...headers })
  }

  /* Fetches the form's page and posts the form from it, with its token, as a person filling it in does. */
  async submit(formPath: string, action: string, fields: Record<string, string>, headers: Record<string, string> = {}): Promise<Page> {
    const form = await this.get(formPath, headers)
    if (form.status !== 200) throw new Error(`GET ${formPath} answered ${form.status}, not the form`)
    return this.post(action, { _token: formTokenOf(form.body), ...fields }, headers)
  }

  private send(method: string, path: string, body: string | null, headers: Record<string, string>): Promise<Page> {
    const url = /^https?:\/\//.test(path) ? new URL(path) : new URL(adminUrl + path)
    const cookie = [...this.jar].map(([name, value]) => `${name}=${value}`).join('; ')
    const sent: Record<string, string> = { Accept: 'text/html', ...(cookie ? { Cookie: cookie } : {}), ...headers }
    if (body !== null) sent['Content-Length'] = String(Buffer.byteLength(body))

    return new Promise((resolve, reject) => {
      const outgoing = request(url, { method, headers: sent }, (incoming) => {
        const chunks: Buffer[] = []
        incoming.on('data', (chunk: Buffer) => chunks.push(chunk))
        incoming.on('error', reject)
        incoming.on('end', () => {
          const cookies = (incoming.headers['set-cookie'] ?? []).map(parseSetCookie)
          for (const set of cookies) {
            if (isCleared(set)) this.jar.delete(set.name)
            else this.jar.set(set.name, set.value)
          }
          const location = incoming.headers.location
          resolve({
            status: incoming.statusCode ?? 0,
            location: location === undefined ? null : new URL(location, url).href,
            contentType: incoming.headers['content-type'] ?? '',
            body: Buffer.concat(chunks).toString('utf8'),
            bytes: Buffer.concat(chunks),
            headers: incoming.headers,
            cookies,
          })
        })
      })
      outgoing.on('error', reject)
      outgoing.end(body ?? undefined)
    })
  }
}

/* The admin's own addresses, compared as resolved URLs; the root with or without its trailing slash. */
export const at = (path: string): string => new URL(adminUrl + path).href
export const isAdminRoot = (location: string | null): boolean => location !== null && location.replace(/\/$/, '') === at('').replace(/\/$/, '')

export interface Account {
  id: number
  email: string
  name: string
  role: string
  grants?: string[]
  denials?: string[]
  password: string | null
}

const identity = JSON.parse(readFileSync(new URL('../fixtures/identity.json', import.meta.url), 'utf8')) as { users: Account[] }

/* A fixture account by the part of its email before the @: `account('session')`. */
export const account = (local: string): Account => {
  const found = identity.users.find((user) => user.email === `${local}@example.test`)
  if (!found) throw new Error(`contract/fixtures/identity.json has no ${local}@example.test`)
  return found
}

export const signIn = (browser: Browser, email: string, password: string, extra: Record<string, string> = {}): Promise<Page> =>
  browser.submit('/login', '/login', { email, password, ...extra })

/* The admin root as this browser sees it: 200 naming the account signed in, or 302 to the login page. */
export const signedInAs = async (browser: Browser): Promise<string | null> => {
  const page = await browser.get('')
  if (page.status === 302 && page.location === at('/login')) return null
  if (page.status !== 200) throw new Error(`GET ${adminUrl} answered ${page.status} ${page.location ?? ''}`)
  return identity.users.find((user) => page.body.includes(user.name))?.email ?? 'an account outside identity.json'
}
