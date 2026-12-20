import { describe, expect, it } from 'vitest'
import { account, at, Browser, formTokenOf, isAdminRoot, lifetimeOf, SESSION_COOKIE, signedInAs, signIn, type SetCookie } from './browser.ts'

const SESSION_SECONDS = 120 * 60
const REMEMBER_SECONDS = 400 * 24 * 60 * 60
/* Slack for the seconds between the app stamping a cookie and the suite reading it. */
const LEEWAY_SECONDS = 60

const expectAdminCookie = (cookie: SetCookie | undefined, seconds: number) => {
  expect(cookie).toBeDefined()
  expect(cookie!.attributes.get('httponly')).toBe(true)
  expect(String(cookie!.attributes.get('samesite')).toLowerCase()).toBe('lax')
  expect(cookie!.attributes.get('path')).toBe('/')
  expect(lifetimeOf(cookie!)).toBeGreaterThan(seconds - LEEWAY_SECONDS)
  expect(lifetimeOf(cookie!)).toBeLessThanOrEqual(seconds)
}

const sessionCookieOf = (cookies: SetCookie[]) => cookies.find((cookie) => cookie.name === SESSION_COOKIE)

const signOut = async (browser: Browser) => {
  const answer = await browser.submit('', '/logout', {})
  expect(answer.status).toBe(302)
  expect(answer.location).toBe(at('/login'))
}

describe('the session', () => {
  it('is kept in an HttpOnly, SameSite=Lax cookie on / that every admin answer renews for 120 minutes', async () => {
    const { email, password } = account('session')
    const browser = new Browser()
    const answer = await signIn(browser, email, password!)
    expectAdminCookie(sessionCookieOf(answer.cookies), SESSION_SECONDS)
    expect(answer.cookies.map((cookie) => cookie.name)).toEqual([SESSION_COOKIE])

    const page = await browser.get('')
    expect(page.status).toBe(200)
    expectAdminCookie(sessionCookieOf(page.cookies), SESSION_SECONDS)
  })

  it('is a new one once the account signs in: the cookie it held as a guest signs nobody in', async () => {
    const { email, password } = account('session')
    const browser = new Browser()
    await browser.get('/login')
    const guest = browser.copy()
    await signIn(browser, email, password!)
    expect(await signedInAs(browser)).toBe(email)
    expect(await signedInAs(guest)).toBeNull()
  })

  it('ends when the account signs out: the cookie it held signs nobody in again', async () => {
    const { email, password } = account('session')
    const browser = new Browser()
    await signIn(browser, email, password!)
    const before = browser.copy()
    await signOut(browser)
    expect(await signedInAs(browser)).toBeNull()
    expect(await signedInAs(before)).toBeNull()
  })

  it('is no business of another account\'s: two browsers stay signed in as their own', async () => {
    const first = account('session')
    const second = account('manager')
    const one = new Browser()
    const two = new Browser()
    await signIn(one, first.email, first.password!)
    await signIn(two, second.email, second.password!)
    expect(await signedInAs(one)).toBe(first.email)
    expect(await signedInAs(two)).toBe(second.email)
    await signOut(one)
    expect(await signedInAs(two)).toBe(second.email)
  })
})

describe('remember me', () => {
  it('sets a second cookie, HttpOnly, SameSite=Lax, on / for 400 days, which signs the account in again with the session gone', async () => {
    const { email, password } = account('remember')
    const browser = new Browser()
    const answer = await signIn(browser, email, password!, { remember: '1' })
    expect(isAdminRoot(answer.location)).toBe(true)
    const remembered = answer.cookies.filter((cookie) => cookie.name !== SESSION_COOKIE)
    expect(remembered).toHaveLength(1)
    expectAdminCookie(remembered[0], REMEMBER_SECONDS)

    const later = browser.copy((name) => name !== SESSION_COOKIE)
    expect(later.jar.size).toBe(1)
    expect(await signedInAs(later)).toBe(email)
  })

  it('left unticked, sets no second cookie, so nothing signs in with the session gone', async () => {
    const { email, password } = account('remember')
    const browser = new Browser()
    const answer = await signIn(browser, email, password!)
    expect(answer.cookies.map((cookie) => cookie.name)).toEqual([SESSION_COOKIE])
    expect(await signedInAs(browser.copy((name) => name !== SESSION_COOKIE))).toBeNull()
  })

  it('is forgotten once the account signs out: the remember cookie held before signs nobody in', async () => {
    const { email, password } = account('remember')
    const browser = new Browser()
    await signIn(browser, email, password!, { remember: '1' })
    const rememberCookieOnly = browser.copy((name) => name !== SESSION_COOKIE)
    await signOut(browser)
    expect(await signedInAs(rememberCookieOnly)).toBeNull()
  })
})

describe('the form token', () => {
  const { email, password } = account('session')

  it('is required on every POST: without it the answer is 419 and nothing is done', async () => {
    const guest = new Browser()
    await guest.get('/login')
    const refused = await guest.post('/login', { email, password: password! })
    expect(refused.status).toBe(419)
    expect(await signedInAs(guest)).toBeNull()

    const browser = new Browser()
    await signIn(browser, email, password!)
    expect((await browser.post('/logout', {})).status).toBe(419)
    expect((await browser.post('/logout', { _token: 'not the token' })).status).toBe(419)
    expect(await signedInAs(browser)).toBe(email)
  })

  it('is taken as the _token field or the X-CSRF-TOKEN header', async () => {
    const browser = new Browser()
    const token = formTokenOf((await browser.get('/login')).body)
    const answer = await browser.post('/login', { email, password: password! }, { 'X-CSRF-TOKEN': token })
    expect(isAdminRoot(answer.location)).toBe(true)
  })

  it('is its own session\'s: another browser\'s is refused', async () => {
    const other = new Browser()
    const token = formTokenOf((await other.get('/login')).body)
    const browser = new Browser()
    await browser.get('/login')
    expect((await browser.post('/login', { _token: token, email, password: password! })).status).toBe(419)
    expect(await signedInAs(browser)).toBeNull()
  })

  it('may be left out of a POST a browser marks Sec-Fetch-Site: same-origin, and no other', async () => {
    const crossSite = new Browser()
    await crossSite.get('/login')
    expect((await crossSite.post('/login', { email, password: password! }, { 'Sec-Fetch-Site': 'cross-site' })).status).toBe(419)
    expect((await crossSite.post('/login', { email, password: password! }, { 'Sec-Fetch-Site': 'same-site' })).status).toBe(419)

    const sameOrigin = new Browser()
    await sameOrigin.get('/login')
    const answer = await sameOrigin.post('/login', { email, password: password! }, { 'Sec-Fetch-Site': 'same-origin' })
    expect(isAdminRoot(answer.location)).toBe(true)
  })

  it('changes when the account signs in and again when it signs out', async () => {
    const browser = new Browser()
    const asGuest = formTokenOf((await browser.get('/login')).body)
    await browser.post('/login', { _token: asGuest, email, password: password! })
    expect((await browser.post('/logout', { _token: asGuest })).status).toBe(419)

    const signedIn = formTokenOf((await browser.get('')).body)
    expect(signedIn).not.toBe(asGuest)
    expect((await browser.post('/logout', { _token: signedIn })).location).toBe(at('/login'))
    expect((await browser.post('/login', { _token: signedIn, email, password: password! })).status).toBe(419)
  })
})
