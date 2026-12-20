import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { account, adminUrl, at, Browser, isAdminRoot, signedInAs, signIn } from './browser.ts'
import { linkIn, MailSink } from './mail.ts'

const sink = new MailSink()
beforeAll(() => sink.start())
afterAll(() => sink.stop())

const INVITE_SUBJECT = 'Your Mainstay account'
const LINK_MINUTES = '60 minutes'

const signedInBrowser = async (local: string): Promise<Browser> => {
  const { email, password } = account(local)
  const browser = new Browser()
  expect(isAdminRoot((await signIn(browser, email, password!)).location)).toBe(true)
  return browser
}

const invite = (browser: Browser, id: number) => browser.submit('', `/users/${id}/invite`, {})

describe('an invitation', () => {
  it('mails an account not signed up yet a link to choose its first password, from an account that may manage it, each new one replacing the last', async () => {
    const invitee = account('invitee')
    const manager = account('manager')
    expect((await signIn(new Browser(), invitee.email, 'any fake password')).location).toBe(at('/login'))

    const answer = await invite(await signedInBrowser('manager'), invitee.id)
    expect(answer.status).toBe(302)
    expect(answer.location).toBe(at(`/users/${invitee.id}`))

    const superseded = linkIn(await sink.next(invitee.email, 0), `${adminUrl}/reset-password/`)
    expect((await invite(await signedInBrowser('manager'), invitee.id)).status).toBe(302)
    const mail = await sink.next(invitee.email, 1)
    expect(mail.subject).toBe(INVITE_SUBJECT)
    expect(mail.text).toContain(manager.name)
    expect(mail.text).toContain(LINK_MINUTES)
    const link = linkIn(mail, `${adminUrl}/reset-password/`)
    expect(link.searchParams.get('email')).toBe(invitee.email)
    const token = decodeURIComponent(link.pathname.slice(new URL(`${adminUrl}/reset-password/`).pathname.length))

    const chosen = 'an invited fake password'
    const browser = new Browser()
    const supersededToken = decodeURIComponent(superseded.pathname.slice(new URL(`${adminUrl}/reset-password/`).pathname.length))
    const refused = await browser.submit(superseded.href.slice(adminUrl!.length), '/reset-password', { token: supersededToken, email: invitee.email, password: chosen, password_confirmation: chosen })
    expect(refused.status).toBe(302)
    expect(refused.location).not.toBe(at('/login'))

    const saved = await browser.submit(link.href.slice(adminUrl!.length), '/reset-password', { token, email: invitee.email, password: chosen, password_confirmation: chosen })
    expect(saved.status).toBe(302)
    expect(saved.location).toBe(at('/login'))

    const signedIn = new Browser()
    expect(isAdminRoot((await signIn(signedIn, invitee.email, chosen)).location)).toBe(true)
    expect(await signedInAs(signedIn)).toBe(invitee.email)
  })

  it('is refused, and nothing mailed, to a guest, to an account that may not manage accounts, for one signed up already, past what the inviter holds, and for no account', async () => {
    const invited = account('invited-admin')
    const signedUp = account('session')

    const guest = new Browser()
    const asGuest = await guest.submit('/login', `/users/${invited.id}/invite`, {})
    expect(asGuest.status).toBe(302)
    expect(asGuest.location).toBe(at('/login'))

    expect((await invite(await signedInBrowser('session'), invited.id)).status).toBe(404)
    expect((await invite(await signedInBrowser('limited'), invited.id)).status).toBe(403)

    const manager = await signedInBrowser('manager')
    const already = await invite(manager, signedUp.id)
    expect(already.status).toBe(302)
    expect(already.location).not.toBe(at(`/users/${signedUp.id}`))
    expect((await invite(manager, 999_999)).status).toBe(404)

    await sink.expectNoneBeyond(new Map([[invited.email, 0], [signedUp.email, 0]]))
  })
})
