import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { account, adminUrl, at, Browser, formTokenOf, isAdminRoot, SESSION_COOKIE, signedInAs, signIn, type Page } from './browser.ts'
import { linkIn, linksIn, MailSink } from './mail.ts'

const sink = new MailSink()
beforeAll(() => sink.start())
afterAll(() => sink.stop())

const RESET_SUBJECT = 'Reset your Mainstay password'
const LINK_MINUTES = '60 minutes'

const askForLink = (browser: Browser, email: string, headers: Record<string, string> = {}): Promise<Page> =>
  browser.submit('/forgot-password', '/forgot-password', { email }, headers)

/* What asking shows next, with the form token and the email typed taken out. */
const shownAfter = async (browser: Browser, answer: Page, email: string): Promise<string> => {
  expect(answer.status).toBe(302)
  expect(answer.location).toBe(at('/forgot-password'))
  const page = await browser.get('/forgot-password')
  expect(page.status).toBe(200)
  return page.body.replaceAll(formTokenOf(page.body), '<token>').replaceAll(email, '<email>')
}

/* The token and email a reset link carries, and the link's own address relative to the admin. */
const partsOf = (link: URL) => {
  const prefix = new URL(`${adminUrl}/reset-password/`).pathname
  expect(link.pathname.startsWith(prefix)).toBe(true)
  const token = decodeURIComponent(link.pathname.slice(prefix.length))
  expect(token).toMatch(/^[A-Za-z0-9_-]+$/)
  return { token, email: link.searchParams.get('email'), path: link.href.slice(adminUrl!.length) }
}

const choose = (browser: Browser, path: string, fields: Record<string, string>): Promise<Page> =>
  browser.submit(path, '/reset-password', fields)

describe('a forgotten password', () => {
  it('is answered alike for an account, an unknown email and an account not signed up yet, and only accounts are mailed', async () => {
    const known = account('resend')
    const invited = account('invited-admin')
    const tries = [known.email, 'nobody@example.test', invited.email, known.email.toUpperCase()]
    const shown: string[] = []
    for (const email of tries) {
      const browser = new Browser()
      shown.push(await shownAfter(browser, await askForLink(browser, email), email))
    }
    for (const page of shown.slice(1)) expect(page).toBe(shown[0])

    const mail = await sink.next(known.email, 0)
    expect(mail.subject).toBe(RESET_SUBJECT)
    expect(mail.text).toContain(LINK_MINUTES)
    expect(partsOf(linkIn(mail, `${adminUrl}/reset-password/`)).email).toBe(known.email)
    expect((await sink.next(invited.email, 0)).subject).toBe(RESET_SUBJECT)

    /* The second ask for `resend` came within a minute of the first: no second mail. */
    await sink.expectNoneBeyond(new Map([[known.email, 1], [invited.email, 1], ['nobody@example.test', 0]]))
  })

  it('is chosen once through the mailed link, after which the old password and every other session sign nobody in', async () => {
    const { email, password } = account('reset')
    const other = account('session')
    const fresh = 'a brand new fake password'

    const device = new Browser()
    await signIn(device, email, password!)
    const remembered = new Browser()
    await signIn(remembered, email, password!, { remember: '1' })
    const rememberCookieOnly = remembered.copy((name) => name !== SESSION_COOKIE)

    await askForLink(new Browser(), email)
    const link = linkIn(await sink.next(email, 0), `${adminUrl}/reset-password/`)
    const { token, path } = partsOf(link)
    expect(partsOf(link).email).toBe(email)

    const browser = new Browser()
    const form = await browser.get(path)
    expect(form.status).toBe(200)
    expect(form.contentType).toMatch(/^text\/html\b/)

    /* Refused, and the link still good after each. */
    for (const fields of [
      { token, email, password: fresh, password_confirmation: `${fresh}!` },
      { token, email, password: 'short12', password_confirmation: 'short12' },
      { token: `${token.slice(0, -1)}${token.endsWith('a') ? 'b' : 'a'}`, email, password: fresh, password_confirmation: fresh },
      { token, email: other.email, password: fresh, password_confirmation: fresh },
      { token, email: 'nobody@example.test', password: fresh, password_confirmation: fresh },
      { email, password: fresh, password_confirmation: fresh },
    ]) {
      const refused = await choose(browser, path, fields)
      expect(refused.status).toBe(302)
      expect(refused.location).not.toBe(at('/login'))
    }
    expect(isAdminRoot((await signIn(new Browser(), other.email, other.password!)).location)).toBe(true)

    const chosen = await choose(browser, path, { token, email: email.toUpperCase(), password: fresh, password_confirmation: fresh })
    expect(chosen.status).toBe(302)
    expect(chosen.location).toBe(at('/login'))

    expect((await signIn(new Browser(), email, password!)).location).toBe(at('/login'))
    const signedIn = new Browser()
    expect(isAdminRoot((await signIn(signedIn, email, fresh)).location)).toBe(true)
    expect(await signedInAs(signedIn)).toBe(email)

    expect(await signedInAs(device)).toBeNull()
    expect(await signedInAs(remembered)).toBeNull()
    expect(await signedInAs(rememberCookieOnly)).toBeNull()

    const again = await choose(new Browser(), path, { token, email, password: 'yet another fake password', password_confirmation: 'yet another fake password' })
    expect(again.status).toBe(302)
    expect(again.location).not.toBe(at('/login'))
    expect((await signIn(new Browser(), email, 'yet another fake password')).location).toBe(at('/login'))
    expect(isAdminRoot((await signIn(new Browser(), email, fresh)).location)).toBe(true)
  })

  it('takes the token exactly as mailed: one with anything added or changed is refused and the link stays good', async () => {
    const { email } = account('wrong')
    const fresh = 'a brand new fake password'

    await askForLink(new Browser(), email)
    const { token, path } = partsOf(linkIn(await sink.next(email, 0), `${adminUrl}/reset-password/`))
    const mistyped = {
      'a leading space': ` ${token}`,
      'a trailing space': `${token} `,
      'a tab': `${token}\t`,
      'a newline': `${token}\n`,
      'a NUL': `${token}\0`,
      'a zero-width space': `${token}\u200b`,
      'capitals': token.toUpperCase(),
    }
    const browser = new Browser()
    for (const [what, sent] of Object.entries(mistyped)) {
      const refused = await choose(browser, path, { token: sent, email, password: fresh, password_confirmation: fresh })
      expect(refused.status, what).toBe(302)
      expect(refused.location, what).not.toBe(at('/login'))
    }
    expect((await signIn(new Browser(), email, fresh)).location).toBe(at('/login'))

    const chosen = await choose(browser, path, { token, email, password: fresh, password_confirmation: fresh })
    expect(chosen.location).toBe(at('/login'))
    expect(isAdminRoot((await signIn(new Browser(), email, fresh)).location)).toBe(true)
  })

  it('counts every byte: a password sharing the first 72 bytes of the one chosen signs nobody in', async () => {
    const { email } = account('long')
    const shared = 'x'.repeat(72)

    await askForLink(new Browser(), email)
    const { token, path } = partsOf(linkIn(await sink.next(email, 0), `${adminUrl}/reset-password/`))
    const chosen = await choose(new Browser(), path, { token, email, password: `${shared}A`, password_confirmation: `${shared}A` })
    expect(chosen.status).toBe(302)
    expect(chosen.location).toBe(at('/login'))

    expect((await signIn(new Browser(), email, `${shared}B`)).location).toBe(at('/login'))
    expect((await signIn(new Browser(), email, shared)).location).toBe(at('/login'))
    expect(isAdminRoot((await signIn(new Browser(), email, `${shared}A`)).location)).toBe(true)
  })

  it('is mailed a link at the app\'s own address, whatever Host the request named', async () => {
    const { email } = account('host')
    const host = { Host: 'attacker.example' }
    const browser = new Browser()
    const form = await browser.get('/forgot-password', host)

    /* Refusing a Host the app does not serve is as good: then nothing is mailed. */
    if (form.status !== 200) {
      expect(form.status).toBeGreaterThanOrEqual(400)
      expect(form.status).toBeLessThan(500)
      await sink.expectNoneBeyond(new Map([[email, 0]]))
      return
    }

    const answer = await browser.post('/forgot-password', { _token: formTokenOf(form.body), email }, host)
    expect(answer.status).toBe(302)
    const mail = await sink.next(email, 0)
    const links = linksIn(mail)
    expect(links.length).toBeGreaterThan(0)
    for (const link of links) expect(new URL(link).origin).toBe(new URL(adminUrl!).origin)
    expect(partsOf(linkIn(mail, `${adminUrl}/reset-password/`)).email).toBe(email)
  })
})
