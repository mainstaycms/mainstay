import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { account, adminUrl, at, Browser, formTokenOf, isAdminRoot, SESSION_COOKIE, signedInAs, signIn, type Page } from './browser.ts'
import { labelOf, parse, signedIn, withoutToken } from './frame.ts'
import { linkIn, MailSink } from './mail.ts'

/* admin-frame.md, "The account page": an account changing its own name, email and password. */

const sink = new MailSink()
beforeAll(() => sink.start())
afterAll(() => sink.stop())

interface Shown {
  name: string
  email: string
  passwords: string[]
  statuses: number
  alerts: number
}

/* The account page as it is drawn now: what its inputs hold and the messages it shows. */
const shown = async (browser: Browser): Promise<Shown> => {
  const page = await browser.get('/account')
  expect(page.status).toBe(200)
  const main = parse(page, at('/account')).querySelector('main')!
  const value = (name: string) => (main.querySelector(`input[name="${name}"]`) as HTMLInputElement).value
  return {
    name: value('name'),
    email: value('email'),
    passwords: ['password', 'password_confirmation', 'current_password'].map(value),
    statuses: main.querySelectorAll('[role="status"]').length,
    alerts: main.querySelectorAll('[role="alert"]').length,
  }
}

const save = async (browser: Browser, fields: Record<string, string>): Promise<Page> => {
  const answer = await browser.submit('/account', '/account', fields)
  expect(answer.status).toBe(302)
  expect(answer.location).toBe(at('/account'))
  return answer
}

const signsIn = async (email: string, password: string): Promise<boolean> => isAdminRoot((await signIn(new Browser(), email, password)).location)

/* Refused: the next page shows an error and what was sent, the one after it what is stored, unchanged. */
const expectRefused = async (browser: Browser, fields: Record<string, string>, stored: { name: string; email: string }) => {
  await save(browser, fields)
  const next = await shown(browser)
  expect(next.alerts).toBeGreaterThan(0)
  expect(next.statuses).toBe(0)
  if ('name' in fields) expect(next.name).toBe(fields.name.trim())
  if ('email' in fields) expect(next.email).toBe(fields.email.trim())
  expect(next.passwords).toEqual(['', '', ''])
  const after = await shown(browser)
  expect([after.name, after.email, after.alerts]).toEqual([stored.name, stored.email, 0])
}

describe('the account page', () => {
  it('draws the account\'s name and email, its role, and empty password inputs, each labelled', async () => {
    const { name, email } = account('profile')
    const browser = await signedIn('profile')
    const page = await browser.get('/account')
    const document = parse(page, at('/account'))
    const forms = document.querySelectorAll('main form')
    expect(forms).toHaveLength(1)
    const form = forms[0] as HTMLFormElement
    expect(form.method).toBe('post')
    expect(form.action).toBe(at('/account'))
    expect(form.hasAttribute('data-dirty-form')).toBe(true)
    expect((form.elements.namedItem('_token') as HTMLInputElement).value).toBe(formTokenOf(page.body))

    const input = (field: string) => form.querySelector(`input[name="${field}"]`) as HTMLInputElement
    expect([input('name').value, input('name').required, input('name').maxLength]).toEqual([name, true, 255])
    expect([input('email').value, input('email').type, input('email').required, input('email').maxLength]).toEqual([email, 'email', true, 255])
    for (const field of ['password', 'password_confirmation', 'current_password']) {
      expect([input(field).type, input(field).value]).toEqual(['password', ''])
    }
    for (const field of ['name', 'email', 'password', 'password_confirmation', 'current_password']) {
      expect(input(field).id, field).toBeTruthy()
      expect(document.querySelector(`label[for="${input(field).id}"]`), field).not.toBeNull()
    }
    const submits = [...document.querySelectorAll('button[type="submit"], button:not([type])')].filter((button) => (button as HTMLButtonElement).form === form)
    expect(submits.length).toBeGreaterThan(0)
    expect(labelOf(document.querySelector('main')!).toLowerCase()).toContain(account('profile').role)
  })

  it('saves a new name, trimmed, with no current password, and says so', async () => {
    const { email } = account('profile')
    const browser = await signedIn('profile')
    await save(browser, { name: '  Pat Renamed  ', email })
    const next = await shown(browser)
    expect([next.name, next.email, next.statuses, next.alerts]).toEqual(['Pat Renamed', email, 1, 0])
    expect(labelOf(parse(await browser.get(''), at('')).querySelector('header details[data-dropdown] summary')!)).toContain('Pat Renamed')
  })

  it('refuses a missing, blank or over-long name, another account\'s email in any case, and an email change without the current password', async () => {
    const { email, password } = account('profile')
    const stored = { name: 'Pat Renamed', email }
    const browser = await signedIn('profile')
    await expectRefused(browser, { name: ' \t ', email }, stored)
    await expectRefused(browser, { name: 'x'.repeat(256), email }, stored)
    await expectRefused(browser, { email }, stored)
    await expectRefused(browser, { name: 'Pat Renamed', email: account('mover').email.toUpperCase(), current_password: password! }, stored)
    await expectRefused(browser, { name: 'Pat Renamed', email: 'profile-moved@example.test' }, stored)
    await expectRefused(browser, { name: 'Pat Renamed', email: 'profile-moved@example.test', current_password: `${password} ` }, stored)
    await expectRefused(browser, { name: 'Pat Renamed', email: 'no address', current_password: password! }, stored)
  })

  it('keeps nothing of a change it refuses: a new password beside a blank name is not saved', async () => {
    const { email, password } = account('profile')
    const browser = await signedIn('profile')
    await expectRefused(browser, { name: '', email, password: 'a new long password', password_confirmation: 'a new long password', current_password: password! }, { name: 'Pat Renamed', email })
    expect(await signsIn(email, 'a new long password')).toBe(false)
    expect(await signsIn(email, password!)).toBe(true)
  })

  it('needs the form token: without it the answer is 419 and nothing is saved', async () => {
    const { email } = account('profile')
    const browser = await signedIn('profile')
    await browser.get('/account')
    expect((await browser.post('/account', { name: 'Not Saved', email })).status).toBe(419)
    expect((await shown(browser)).name).toBe('Pat Renamed')
  })
})

describe('an email changed on the account page', () => {
  it('signs in with the new email and not the old, lowercased and trimmed, and the session goes on', async () => {
    const { email, password } = account('mover')
    const browser = await signedIn('mover')
    await save(browser, { name: 'Moe Mover', email: '  Mover-Moved@Example.TEST ', current_password: password! })
    const next = await shown(browser)
    expect([next.email, next.statuses]).toEqual(['mover-moved@example.test', 1])
    expect(await signedInAs(browser)).toBe(email)
    expect(await signsIn('mover-moved@example.test', password!)).toBe(true)
    expect(await signsIn(email, password!)).toBe(false)
  })

  it('ends a link mailed before it: one asked for before a change and back again resets nothing', async () => {
    const { email, password } = account('mover')
    const browser = new Browser()
    expect(isAdminRoot((await signIn(browser, 'mover-moved@example.test', password!)).location)).toBe(true)
    await save(browser, { name: 'Moe Mover', email, current_password: password! })
    expect((await shown(browser)).email).toBe(email)

    const asked = await new Browser().submit('/forgot-password', '/forgot-password', { email })
    expect(asked.status).toBe(302)
    const link = linkIn(await sink.next(email, 0), `${adminUrl}/reset-password/`)
    const token = decodeURIComponent(link.pathname.split('/').pop()!)

    await save(browser, { name: 'Moe Mover', email: 'mover-again@example.test', current_password: password! })
    await save(browser, { name: 'Moe Mover', email, current_password: password! })
    expect((await shown(browser)).email).toBe(email)

    const chosen = await new Browser().submit(link.href.slice(adminUrl!.length), '/reset-password', { token, email, password: 'chosen through an old link', password_confirmation: 'chosen through an old link' })
    expect(chosen.status).toBe(302)
    expect(chosen.location).not.toBe(at('/login'))
    expect(await signsIn(email, 'chosen through an old link')).toBe(false)
    expect(await signsIn(email, password!)).toBe(true)
  })
})

describe('a password changed on the account page', () => {
  const NEW_PASSWORD = '  a new password, spaces kept  '

  it('is refused unconfirmed, shorter than 8 characters, or without the current password', async () => {
    const { email, name, password } = account('changer')
    const browser = await signedIn('changer')
    const stored = { name, email }
    await expectRefused(browser, { name, email, password: NEW_PASSWORD, password_confirmation: `${NEW_PASSWORD}x`, current_password: password! }, stored)
    await expectRefused(browser, { name, email, password: 'seven c', password_confirmation: 'seven c', current_password: password! }, stored)
    await expectRefused(browser, { name, email, password: NEW_PASSWORD, password_confirmation: NEW_PASSWORD }, stored)
    await expectRefused(browser, { name, email, password: NEW_PASSWORD, password_confirmation: NEW_PASSWORD, current_password: 'not it' }, stored)
    expect(await signsIn(email, password!)).toBe(true)
  })

  it('left empty or blank, keeps the password and needs no current one', async () => {
    const { email, name, password } = account('changer')
    const browser = await signedIn('changer')
    for (const [blank, confirmation] of [['', 'anything'], ['   ', '   ']]) {
      await save(browser, { name, email, password: blank, password_confirmation: confirmation })
      expect((await shown(browser)).statuses).toBe(1)
    }
    expect(await signsIn(email, password!)).toBe(true)
  })

  it('ends every other session and remember cookie of the account, keeps this browser in, and is the one that signs in', async () => {
    const { email, name, password } = account('changer')
    const other = await signedIn('changer')
    const remembered = new Browser()
    expect(isAdminRoot((await signIn(remembered, email, password!, { remember: '1' })).location)).toBe(true)
    const rememberOnly = remembered.copy((cookie) => cookie !== SESSION_COOKIE)
    const here = new Browser()
    expect(isAdminRoot((await signIn(here, email, password!, { remember: '1' })).location)).toBe(true)

    await save(here, { name, email, password: NEW_PASSWORD, password_confirmation: NEW_PASSWORD, current_password: password! })
    expect((await shown(here)).statuses).toBe(1)

    expect(await signedInAs(here)).toBe(email)
    expect(await signedInAs(here.copy((cookie) => cookie !== SESSION_COOKIE))).toBe(email)
    expect(await signedInAs(other)).toBeNull()
    expect(await signedInAs(rememberOnly)).toBeNull()
    expect(await signsIn(email, NEW_PASSWORD)).toBe(true)
    expect(await signsIn(email, NEW_PASSWORD.trim())).toBe(false)
    expect(await signsIn(email, password!)).toBe(false)
  })
})

describe('the current password guessed on the account page', () => {
  const WRONG = 'not the password'

  /* The page that follows a refusal, as it shows: what a locked try answers must be what a wrong one does. */
  const refusedPage = async (browser: Browser, fields: Record<string, string>, headers: Record<string, string> = {}): Promise<string> => {
    const answer = await browser.submit('/account', '/account', fields, headers)
    expect([answer.status, answer.location]).toEqual([302, at('/account')])
    const page = await browser.get('/account')
    expect(page.status).toBe(200)
    return withoutToken(page.body, formTokenOf(page.body))
  }

  it('locks the check for the account after five failures from one address, the right password and a spoofed address included, with the answer a wrong one gets', async () => {
    const { email, name, password } = account('guessed')
    const browser = await signedIn('guessed')
    const moving = (current: string) => ({ name, email: 'guessed-moved@example.test', current_password: current })

    const typed = ['guessed-moved@example.test', 'Guessed-Moved@Example.TEST', ' guessed-moved@example.test ', 'GUESSED-MOVED@EXAMPLE.TEST', 'guessed-moved@example.test']
    const wrongPages: string[] = []
    for (const [index, target] of typed.entries()) {
      wrongPages.push(await refusedPage(browser, { name, email: target, current_password: WRONG }, { 'X-Forwarded-For': `10.0.0.${index + 1}` }))
    }

    expect(await refusedPage(browser, moving(password!))).toBe(wrongPages[4])
    expect(await refusedPage(browser, moving(password!), { 'X-Forwarded-For': '10.0.0.99' })).toBe(wrongPages[4])
    await expectRefused(browser, { name: 'Not Kept', email, password: 'a new long password', password_confirmation: 'a new long password', current_password: password! }, { name, email })
    expect(await signsIn(email, 'a new long password')).toBe(false)
    expect(await signsIn(email, password!)).toBe(true)
    expect(await signsIn('guessed-moved@example.test', password!)).toBe(false)

    await save(browser, { name: 'Gwen Renamed', email })
    expect((await shown(browser)).name).toBe('Gwen Renamed')
    await expectRefused(browser, { name: 'Gwen Renamed', email: 'guessed-moved@example.test', current_password: password! }, { name: 'Gwen Renamed', email })
  })

  it('locks no other account', async () => {
    const { email, name, password } = account('neighbour')
    const browser = await signedIn('neighbour')
    await save(browser, { name, email: 'neighbour-moved@example.test', current_password: password! })
    expect((await shown(browser)).email).toBe('neighbour-moved@example.test')
    expect(await signsIn(email, password!)).toBe(false)
  })

  it('starts the count again after the right one, a wrong current password beside a new password counting as well', async () => {
    const { email, name, password } = account('cleared')
    const browser = await signedIn('cleared')
    const moving = (current: string, target: string) => ({ name, email: target, current_password: current })
    const wrongTries = async (count: number, target: string, stored: string) => {
      for (let index = 0; index < count; index++) await expectRefused(browser, moving(WRONG, target), { name, email: stored })
    }

    await wrongTries(4, 'cleared-moved@example.test', email)
    await save(browser, moving(password!, 'cleared-moved@example.test'))
    expect((await shown(browser)).email).toBe('cleared-moved@example.test')

    await wrongTries(4, email, 'cleared-moved@example.test')
    await save(browser, moving(password!, email))
    expect((await shown(browser)).email).toBe(email)

    await wrongTries(4, 'cleared-moved@example.test', email)
    await expectRefused(browser, { name, email, password: 'a new long password', password_confirmation: 'a new long password', current_password: WRONG }, { name, email })
    await expectRefused(browser, moving(password!, 'cleared-moved@example.test'), { name, email })
  })
})
