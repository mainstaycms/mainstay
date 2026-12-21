import { readFileSync } from 'node:fs'
import { beforeAll, describe, expect, it } from 'vitest'
import { account, adminUrl, at, Browser, formTokenOf, type Page } from './browser.ts'
import { breadcrumbOf, buildOf, commandsOf, distFile, labelOf, mount, navigationOf, parse, sectionsOf, signedIn, withoutToken, type Group } from './frame.ts'

/* admin-frame.md: every signed-in page, the navigation each account is offered, the commands, the not-found, the
   settings screen, the shared build and the served script mounted on each page. */

type Expected = { name: string | null; items: [label: string, path: string][] }

const CONTENT: Expected = {
  name: 'Content',
  items: [
    ['Albums', '/album'], ['Articles', '/article'], ['Blog Posts', '/blog_post'], ['Briefs', '/brief'], ['Cards', '/card'],
    ['Dossiers', '/dossier'], ['Essays', '/essay'], ['Galleries', '/gallery'], ['Guides', '/guide'], ['Labels', '/label'],
    ['Landings', '/landing'], ['Links', '/link'], ['Memos', '/memo'], ['Notes', '/note'], ['Pages', '/page'],
    ['People', '/person'], ['Samples', '/sample'], ['Scraps', '/scrap'], ['Stories', '/story'], ['Tags', '/tag'], ['Topics', '/topic'],
  ],
}
const GLOBALS: Expected = {
  name: 'Globals',
  items: [['Banner', '/banner'], ['Board', '/board'], ['Emblem', '/emblem'], ['Notice', '/notice'], ['Slogan', '/slogan'], ['Ticker', '/ticker'], ['Vault', '/vault']],
}
const DASHBOARD: Expected = { name: null, items: [['Dashboard', '']] }
const MEDIA: Expected = { name: null, items: [['Media', '/media']] }
const SHOWCASES: Expected = { name: 'Showcases', items: [['Showcases', '/showcase']] }
const SETTINGS: Expected = { name: null, items: [['Settings', '/settings']] }
const ACCOUNTS: Expected = { name: null, items: [['Users', '/users'], ['Roles', '/roles']] }

const only = (group: Expected, ...labels: string[]): Expected => ({ ...group, items: group.items.filter(([label]) => labels.includes(label)) })
const without = (group: Expected, ...labels: string[]): Expected => ({ ...group, items: group.items.filter(([label]) => !labels.includes(label)) })

/* admin-frame.md, "The fixture navigation". */
const OFFERED: Record<string, Expected[]> = {
  'frame-admin': [DASHBOARD, CONTENT, MEDIA, GLOBALS, SHOWCASES, SETTINGS, ACCOUNTS],
  'frame-editor': [DASHBOARD, CONTENT, MEDIA, GLOBALS, SHOWCASES],
  'frame-article': [DASHBOARD, only(CONTENT, 'Articles'), MEDIA],
  'frame-viewer': [DASHBOARD, MEDIA],
  'frame-settings': [DASHBOARD, MEDIA, SETTINGS],
  'frame-users': [DASHBOARD, MEDIA, ACCOUNTS],
  'frame-granted': [DASHBOARD, only(CONTENT, 'Memos'), MEDIA],
  'frame-denied': [DASHBOARD, without(CONTENT, 'Blog Posts'), MEDIA, GLOBALS, SHOWCASES, ACCOUNTS],
}

const seed = JSON.parse(readFileSync(new URL('../fixtures/seed.json', import.meta.url), 'utf8')) as { types: { handle: string; label: string; shape?: string }[] }

const resolved = (groups: Expected[]): { name: string | null; items: { label: string; href: string }[] }[] =>
  groups.map(({ name, items }) => ({ name, items: items.map(([label, path]) => ({ label, href: at(path) })) }))

const withoutCurrent = (groups: Group[]) => groups.map(({ name, items }) => ({ name, items: items.map(({ label, href }) => ({ label, href })) }))

const currentOf = (groups: Group[]): string[] => groups.flatMap(({ items }) => items.filter((item) => item.current).map((item) => item.label))

/* A page fetched by a signed-in browser, parsed, with the address it was fetched at. */
const open = async (browser: Browser, path: string, status = 200) => {
  const page = await browser.get(path)
  expect(page.status, `GET ${path}`).toBe(status)
  expect(page.contentType).toMatch(/^text\/html\b/)
  return { page, document: parse(page, at(path)) }
}

const FRAME_PAGES: { name: string; account: string; path: string; status: number; title: string; breadcrumb: [string, string | null][] }[] = [
  { name: 'the dashboard', account: 'frame-admin', path: '', status: 200, title: 'Mainstay', breadcrumb: [['Dashboard', null]] },
  { name: 'the settings screen', account: 'frame-admin', path: '/settings', status: 200, title: 'General · Mainstay', breadcrumb: [['Settings', '/settings'], ['General', null]] },
  { name: 'the account page', account: 'frame-viewer', path: '/account', status: 200, title: 'Account settings · Mainstay', breadcrumb: [['Account settings', null]] },
  { name: 'the not-found', account: 'frame-viewer', path: '/no-such-screen', status: 404, title: 'Not found · Mainstay', breadcrumb: [['Not found', null]] },
]

describe('every signed-in page', () => {
  for (const screen of FRAME_PAGES) {
    describe(screen.name, () => {
      let page: Page
      let document: Document
      beforeAll(async () => {
        ;({ page, document } = await open(await signedIn(screen.account), screen.path, screen.status))
      })

      it('is an English HTML document with its charset, viewport, form token and title', () => {
        expect(page.body.trimStart().slice(0, 15).toLowerCase()).toBe('<!doctype html>')
        expect(document.documentElement.getAttribute('lang')).toBe('en')
        expect(document.querySelector('head meta[charset]')?.getAttribute('charset')?.toLowerCase()).toBe('utf-8')
        expect(document.querySelector('head meta[name="viewport"]')?.getAttribute('content')).toBe('width=device-width, initial-scale=1')
        expect(document.querySelector('head meta[name="csrf-token"]')?.getAttribute('content')).toBe(formTokenOf(page.body))
        expect(document.title).toBe(screen.title)
      })

      it('has the top bar, the navigation and one main beginning with the breadcrumb', () => {
        const main = document.querySelectorAll('main')
        expect(main).toHaveLength(1)
        expect(main[0].querySelector('nav')?.getAttribute('aria-label')).toBe('Breadcrumb')
        const bar = [...document.querySelectorAll('header')].filter((header) => header.closest('main') === null)
        expect(bar).toHaveLength(1)
        expect(bar[0].querySelector('[data-command-center]')).not.toBeNull()
        expect(bar[0].querySelector('details[data-dropdown]')).not.toBeNull()
        sectionsOf(document)
        expect(breadcrumbOf(document)).toEqual(screen.breadcrumb.map(([label, path], index) => ({ label, href: path === null ? null : at(path), current: index === screen.breadcrumb.length - 1 })))
      })

      it('links the stylesheet in the head and the module script last of the body\'s scripts', () => {
        buildOf(document)
        const scripts = document.body.querySelectorAll('script:not([type="application/json"])')
        expect(scripts[scripts.length - 1].getAttribute('type')).toBe('module')
      })

      it('offers Visit website: the site\'s home in the default locale, in a new tab', () => {
        const links = document.querySelectorAll('header nav[aria-label="Main"] a')
        expect(links).toHaveLength(1)
        const link = links[0] as HTMLAnchorElement
        expect(labelOf(link)).toContain('Visit website')
        expect(link.target).toBe('_blank')
        expect(link.rel.split(/\s+/)).toContain('noreferrer')
        expect(new URL(link.href).pathname).toBe('/')
        expect(new URL(link.href).origin).toBe(new URL(adminUrl!).origin)
      })

      it('holds every hook of the command centre', () => {
        const centre = document.querySelectorAll('[data-command-center]')
        expect(centre).toHaveLength(1)
        const field = centre[0].querySelector('input[data-command-field]')!
        expect(field.getAttribute('role')).toBe('combobox')
        expect(field.getAttribute('aria-expanded')).toBe('false')
        expect(field.getAttribute('aria-label')).toBeTruthy()
        expect(centre[0].querySelector('[data-command-shortcut]')).not.toBeNull()
        expect(centre[0].querySelector('[data-command-empty]')?.hasAttribute('hidden')).toBe(true)
        const list = centre[0].querySelector('ul[data-command-list]')!
        expect(list.getAttribute('role')).toBe('listbox')
        expect(list.id).toBeTruthy()
        expect(list.hasAttribute('hidden')).toBe(true)
        const option = (centre[0].querySelector('template[data-command-option]') as HTMLTemplateElement).content.firstElementChild!
        expect(option.getAttribute('role')).toBe('option')
        expect(option.querySelector('[data-command-label]')).not.toBeNull()
        expect(option.querySelector('[data-command-group]')).not.toBeNull()
        const ids = commandsOf(document).map((command) => command.id)
        expect(new Set(ids).size).toBe(ids.length)
      })

      it('has the user menu: the account named, Account settings, API tokens and Sign out', () => {
        const { name, email } = account(screen.account)
        const menu = document.querySelector('header details[data-dropdown]')!
        expect(labelOf(menu.querySelector('summary')!)).toContain(name)
        expect(labelOf(menu)).toContain(email)
        const links = [...menu.querySelectorAll('a[href]')].map((link) => [labelOf(link), (link as HTMLAnchorElement).href])
        expect(links).toContainEqual(['Account settings', at('/account')])
        expect(links).toContainEqual(['API tokens', at('/account/tokens')])
        const signOut = menu.querySelectorAll('form[data-sign-out]')
        expect(signOut).toHaveLength(1)
        const form = signOut[0] as HTMLFormElement
        expect(form.method).toBe('post')
        expect(form.action).toBe(at('/logout'))
        expect((form.querySelector('input[name="_token"]') as HTMLInputElement | null)?.value).toBe(formTokenOf(page.body))
        expect([...form.querySelectorAll('button')].some((button) => button.type === 'submit' && labelOf(button) === 'Sign out')).toBe(true)
      })
    })
  }

  it('escapes the account\'s name wherever it is shown', async () => {
    const { page, document } = await open(await signedIn('frame-viewer'), '')
    const { name } = account('frame-viewer')
    expect(name).toMatch(/[<>&"]/)
    expect(page.body).not.toContain(name)
    expect(labelOf(document.querySelector('header details[data-dropdown] summary')!)).toContain(name)
  })
})

describe('the navigation', () => {
  for (const [local, groups] of Object.entries(OFFERED)) {
    it(`offers ${local} what it may work in, Dashboard current on the dashboard`, async () => {
      const { document } = await open(await signedIn(local), '')
      const navigation = navigationOf(document)
      expect(withoutCurrent(navigation)).toEqual(resolved(groups))
      expect(currentOf(navigation)).toEqual(['Dashboard'])
    })
  }

  it('marks the item whose path the request is at or under, Dashboard only on the admin root, none elsewhere, the query aside', async () => {
    const browser = await signedIn('frame-settings')
    const currentAt = async (path: string, status = 200) => currentOf(navigationOf((await open(browser, path, status)).document))
    expect(await currentAt('?from=here')).toEqual(['Dashboard'])
    expect(await currentAt('/')).toEqual(['Dashboard'])
    expect(await currentAt('/settings')).toEqual(['Settings'])
    expect(await currentAt('/settings?tab=general')).toEqual(['Settings'])
    expect(await currentAt('/account')).toEqual([])
    expect(await currentAt('/no/such/screen', 404)).toEqual([])
    expect(await currentAt('/settingsx', 404)).toEqual([])
  })
})

describe('the commands', () => {
  for (const [local, groups] of Object.entries(OFFERED)) {
    it(`are, for ${local}, every item of the navigation and then a new one of each type it may create, in declared order`, async () => {
      const { document } = await open(await signedIn(local), '')
      const goTo = resolved(groups).flatMap(({ items }) => items.map(({ label, href }) => ({ id: href, label, group: 'Go to', href })))
      const creatable = new Set(groups.filter((group) => group === SHOWCASES || group.name === 'Content').flatMap(({ items }) => items.map(([, path]) => path.slice(1))))
      const create = seed.types
        .filter((type) => type.shape !== 'global' && creatable.has(type.handle))
        .map((type) => ({ id: `new-${type.handle}`, label: `New ${type.label.toLowerCase()}`, group: 'Create', href: at(`/${type.handle}/new`) }))
      const commands = commandsOf(document).map((command) => ({ ...command, href: new URL(command.href, at('')).href, id: command.group === 'Go to' ? new URL(command.id, at('')).href : command.id }))
      expect(commands).toEqual([...goTo, ...create])
    })
  }
})

describe('the not-found', () => {
  const SCREENS_IT_MAY_NOT_OPEN = ['/settings', '/users', '/roles']
  const NO_SCREEN = ['/no-such-screen', '/no/such/screen', '/users/abc']

  it('answers 404 in the frame alike to the byte for a path no screen has and a screen the account may not open', async () => {
    const browser = await signedIn('frame-viewer')
    const pages: string[] = []
    for (const path of [...NO_SCREEN, ...SCREENS_IT_MAY_NOT_OPEN]) {
      const { page } = await open(browser, path, 404)
      pages.push(withoutToken(page.body, formTokenOf(page.body)))
    }
    for (const [index, page] of pages.entries()) expect(page, [...NO_SCREEN, ...SCREENS_IT_MAY_NOT_OPEN][index]).toBe(pages[0])
  })

  it('answers a POST with the form token alike, and one without it 419', async () => {
    const browser = await signedIn('frame-viewer')
    const reference = await browser.get('/no-such-screen')
    const token = formTokenOf(reference.body)
    for (const path of ['/no/such/screen', '/settings']) {
      const posted = await browser.post(path, { _token: token })
      expect(posted.status, `POST ${path}`).toBe(404)
      expect(withoutToken(posted.body, token)).toBe(withoutToken(reference.body, token))
      expect((await browser.post(path, {})).status).toBe(419)
    }
  })
})

describe('the settings screen', () => {
  it('lists General, current, and draws a form of no setting, the fixture having no plugin with settings', async () => {
    const { page, document } = await open(await signedIn('frame-settings'), '/settings')
    const screens = [...document.querySelectorAll('main nav[aria-label="Settings"] a[href]')]
    expect(screens.map((link) => [labelOf(link), (link as HTMLAnchorElement).href, link.getAttribute('aria-current')])).toEqual([['General', at('/settings'), 'page']])
    const forms = document.querySelectorAll('main form')
    expect(forms).toHaveLength(1)
    const form = forms[0] as HTMLFormElement
    expect(form.method).toBe('post')
    expect(form.action).toBe(at('/settings'))
    expect(form.id).toBeTruthy()
    expect(form.hasAttribute('data-dirty-form')).toBe(true)
    expect([...form.elements].map((element) => element.getAttribute('name'))).toEqual(['_token'])
    expect((form.elements.namedItem('_token') as HTMLInputElement).value).toBe(formTokenOf(page.body))
  })

  it('saves nothing for a field no plugin declared, and says it saved', async () => {
    const browser = await signedIn('frame-settings')
    const saved = await browser.submit('/settings', '/settings', { 'settings[nobody][key]': 'value' })
    expect(saved.status).toBe(302)
    expect(saved.location).toBe(at('/settings'))
    const { document } = await open(browser, '/settings')
    expect(document.querySelectorAll('main [role="status"]')).toHaveLength(1)
    expect(document.querySelector('main [role="alert"]')).toBeNull()
  })

  it('is the not-found to an account that does not hold manage_settings, a denial of it included', async () => {
    for (const local of ['frame-viewer', 'frame-users', 'frame-denied']) {
      await open(await signedIn(local), '/settings', 404)
    }
  })
})

describe('the shared build', () => {
  const TYPES: Record<string, RegExp> = { css: /^text\/css(;|$)/, js: /^text\/javascript(;|$)/, woff2: /^font\/woff2$/ }
  const FONTS = ['poppins-400-latin-ext.woff2', 'poppins-400-latin.woff2', 'poppins-500-latin-ext.woff2', 'poppins-500-latin.woff2', 'poppins-600-latin-ext.woff2', 'poppins-600-latin.woff2']

  let build: { stylesheet: string; script: string }
  beforeAll(async () => {
    build = buildOf((await open(await signedIn('frame-admin'), '')).document)
  })

  /* Each file as a guest fetches it: unchanged, typed, cookie-free, and never kept stale once the build changes. */
  const expectServed = async (address: string, file: string) => {
    const answer = await new Browser().get(address)
    expect(answer.status, address).toBe(200)
    expect(answer.contentType, address).toMatch(TYPES[file.split('.').pop()!])
    expect(answer.bytes.equals(distFile(file)), `${address} is not packages/cms/dist/${file} unchanged`).toBe(true)
    expect(answer.cookies, address).toEqual([])
    const caching = String(answer.headers['cache-control'] ?? '')
    const revalidated = /\bno-cache\b|\bmax-age=0\b/.test(caching) || answer.headers.etag !== undefined || answer.headers['last-modified'] !== undefined
    expect(revalidated || new URL(address).search !== '', `${address} may be kept stale: ${caching}`).toBe(true)
  }

  it('serves the stylesheet and the script the frame links, byte for byte, to anyone', async () => {
    await expectServed(build.stylesheet, 'mainstay.css')
    await expectServed(build.script, 'mainstay.js')
  })

  it('serves the fonts beside the stylesheet, where it names them', async () => {
    for (const font of FONTS) {
      expect(distFile('mainstay.css').toString('utf8')).toContain(`url(./${font})`)
      await expectServed(new URL(`./${font}`, build.stylesheet).href, font)
    }
  })

  it('is what the sign-in page links as well', async () => {
    const page = await new Browser().get('/login')
    const links = parse(page, at('/login')).querySelectorAll('head link[rel="stylesheet"]')
    expect(links).toHaveLength(1)
    expect((links[0] as HTMLLinkElement).href).toBe(build.stylesheet)
  })
})

describe('the served script', () => {
  let script: string
  beforeAll(async () => {
    const page = await (await signedIn('frame-admin')).get('')
    script = (await new Browser().get(buildOf(parse(page, at(''))).script)).body
  })

  for (const screen of FRAME_PAGES) {
    it(`mounts on ${screen.name} without an error, and its command field lists every command once focused`, async () => {
      const page = await (await signedIn(screen.account)).get(screen.path)
      const mounted = mount(page, at(screen.path), script)
      const field = mounted.document.querySelector<HTMLInputElement>('[data-command-field]')!
      field.focus()
      const list = mounted.document.querySelector<HTMLElement>('[data-command-list]')!
      expect(list.hidden).toBe(false)
      expect([...list.querySelectorAll('[role="option"] [data-command-label]')].map((label) => label.textContent)).toEqual(commandsOf(mounted.document).map((command) => command.label))
      expect(field.getAttribute('aria-expanded')).toBe('true')
      expect(mounted.errors).toEqual([])
    })
  }

  it('marks the account form dirty once it is typed in', async () => {
    const page = await (await signedIn('frame-viewer')).get('/account')
    const mounted = mount(page, at('/account'), script)
    const name = mounted.document.querySelector<HTMLInputElement>('main input[name="name"]')!
    expect(name.form!.hasAttribute('data-dirty')).toBe(false)
    name.value = 'Someone else'
    name.dispatchEvent(new mounted.window.Event('input', { bubbles: true }))
    expect(name.form!.hasAttribute('data-dirty')).toBe(true)
    expect(mounted.errors).toEqual([])
  })
})
