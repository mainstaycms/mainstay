import { describe, expect, it } from 'vitest'
import { account, at, Browser, formTokenOf, isAdminRoot, SESSION_COOKIE, signedInAs, signIn, type Page } from './browser.ts'

/* What a refused sign-in shows next, with what may differ between two tries taken out: the form token and the
   email typed, which the form may fill in again. */
const shownAfter = async (browser: Browser, refused: Page, email: string): Promise<string> => {
  expect(refused.status).toBe(302)
  expect(refused.location).toBe(at('/login'))
  const page = await browser.get('/login')
  expect(page.status).toBe(200)
  return page.body.replaceAll(formTokenOf(page.body), '<token>').replaceAll(email, '<email>')
}

describe('signing in', () => {
  it.each(['', '/', '/nothing-here', '/account', '/users/1'])('sends a guest asking for %j to the login page', async (path) => {
    const page = await new Browser().get(path)
    expect(page.status).toBe(302)
    expect(page.location).toBe(at('/login'))
  })

  it('serves a login form with its token, and sets no cookie but the session\'s', async () => {
    const page = await new Browser().get('/login')
    expect(page.status).toBe(200)
    expect(page.contentType).toMatch(/^text\/html\b/)
    expect(formTokenOf(page.body)).not.toBe('')
    expect(page.cookies.map((cookie) => cookie.name)).toEqual([SESSION_COOKIE])
  })

  it('sends the account to the admin, which names it', async () => {
    const { email, password } = account('session')
    const browser = new Browser()
    const answer = await signIn(browser, email, password!)
    expect(answer.status).toBe(302)
    expect(isAdminRoot(answer.location)).toBe(true)
    expect(await signedInAs(browser)).toBe(email)
  })

  it('returns the account to the admin address it first asked for as a guest', async () => {
    const { email, password } = account('session')
    const browser = new Browser()
    expect((await browser.get('/nothing-here?tab=2')).location).toBe(at('/login'))
    const answer = await signIn(browser, email, password!)
    expect(answer.status).toBe(302)
    expect(answer.location).toBe(at('/nothing-here?tab=2'))
  })

  it('matches the email in any case and with spaces around it', async () => {
    const { email, password } = account('session')
    const browser = new Browser()
    expect(isAdminRoot((await signIn(browser, `  ${email.toUpperCase()} `, password!)).location)).toBe(true)
    expect(await signedInAs(browser)).toBe(email)
  })

  it('takes the password exactly as typed, spaces included', async () => {
    const { email, password } = account('spaced')
    const trimmed = new Browser()
    expect((await signIn(trimmed, email, password!.trim())).location).toBe(at('/login'))
    expect(await signedInAs(trimmed)).toBeNull()

    const exact = new Browser()
    expect(isAdminRoot((await signIn(exact, email, password!)).location)).toBe(true)
    expect(await signedInAs(exact)).toBe(email)
  })

  it('answers a wrong password, an unknown email and an account not signed up yet alike', async () => {
    const tries = [
      [account('wrong').email, 'not the password'],
      [account('wrong').email.toUpperCase(), 'not the password'],
      ['nobody@example.test', 'not the password'],
      [account('invited-admin').email, 'not the password'],
    ] as const
    const shown = await Promise.all(tries.map(async ([email, password]) => {
      const browser = new Browser()
      const page = await shownAfter(browser, await signIn(browser, email, password), email)
      expect(await signedInAs(browser)).toBeNull()
      return page
    }))
    for (const page of shown.slice(1)) expect(page).toBe(shown[0])
  })

  it('signs nobody in for a missing email or password', async () => {
    const { email, password } = account('session')
    for (const fields of [{ password: password! }, { email }, { email: '', password: password! }, { email, password: '' }]) {
      const browser = new Browser()
      const answer = await browser.submit('/login', '/login', fields)
      expect(answer.status).toBe(302)
      expect(answer.location).toBe(at('/login'))
      expect(await signedInAs(browser)).toBeNull()
    }
  })

  it('sends an account already signed in from the login page to the admin', async () => {
    const { email, password } = account('session')
    const browser = new Browser()
    await signIn(browser, email, password!)
    const page = await browser.get('/login')
    expect(page.status).toBe(302)
    expect(isAdminRoot(page.location)).toBe(true)
  })

  it('locks an email after five failures in a row, the right password included, and no other email', async () => {
    const { email, password } = account('throttled')
    for (const typed of [email, email.toUpperCase(), email, ` ${email}`, email]) {
      const browser = new Browser()
      expect((await signIn(browser, typed, 'not the password')).location).toBe(at('/login'))
      expect(await signedInAs(browser)).toBeNull()
    }

    const locked = new Browser()
    const answer = await signIn(locked, email, password!)
    expect(answer.status).toBe(302)
    expect(answer.location).toBe(at('/login'))
    expect(await signedInAs(locked)).toBeNull()

    const other = account('session')
    const elsewhere = new Browser()
    expect(isAdminRoot((await signIn(elsewhere, other.email, other.password!)).location)).toBe(true)
  })
})
