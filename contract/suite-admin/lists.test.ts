import { beforeAll, describe, expect, it } from 'vitest'
import { at, Browser, formTokenOf } from './browser.ts'
import { breadcrumbOf, buildOf, labelOf, mount, navigationOf, parse, signedIn, withoutToken } from './frame.ts'
import { byModified, formTo, idsOf, linksLabelled, open, pagerText, PER_PAGE, pluralOf, query, seededRows, typeOf, type ExpectedRow, type Screen } from './lists.ts'

/* admin-lists.md: the list as each account reads it. Nothing here writes; trash.test.ts does. */

const currentOf = (document: Document): string[] =>
  navigationOf(document).flatMap(({ items }) => items.filter((item) => item.current).map((item) => item.label))

const expectRows = (screen: Screen, expected: ExpectedRow[], locale = 'en') => {
  expect(idsOf(screen)).toEqual(expected.map((row) => row.id))
  expect(screen.rows.map((row) => row.title)).toEqual(expected.map((row) => row.title || 'Untitled'))
  expect(screen.rows.map((row) => row.missing)).toEqual(expected.map((row) => (row.missing ? locale.toUpperCase() : null)))
  expect(screen.rows.map((row) => Date.parse(row.datetime ?? ''))).toEqual(expected.map((row) => Date.parse(row.updatedAt)))
}

/* Every row of a query, page after page, by its Next link. */
const allPages = async (browser: Browser, path: string): Promise<Screen[]> => {
  const pages = [await open(browser, path)]
  for (;;) {
    const next = [...pages.at(-1)!.document.querySelectorAll<HTMLAnchorElement>('a[href][aria-label="Next page"]')]
    expect(next.length).toBeLessThanOrEqual(1)
    if (next.length === 0) return pages
    const url = new URL(next[0].href)
    pages.push(await open(browser, url.pathname.slice(new URL(at('')).pathname.length) + url.search))
    expect(pages.length).toBeLessThan(10)
  }
}

const ascii = (text: string) => /^[\x20-\x7e]*$/.test(text)

describe('a type\'s list', () => {
  let admin: Browser
  beforeAll(async () => {
    admin = await signedIn('lists-admin')
  })

  describe('as first drawn', () => {
    let screen: Screen
    beforeAll(async () => {
      screen = await open(admin, '/article')
    })

    it('is the frame with the type current, its title and its breadcrumb', () => {
      expect(screen.document.title).toBe('Articles · Mainstay')
      expect(breadcrumbOf(screen.document)).toEqual([{ label: 'Articles', href: null, current: true }])
      expect(currentOf(screen.document)).toEqual(['Articles'])
    })

    it('holds one table named after the type, with its columns in order and a sort link in each', () => {
      expect(screen.table!.getAttribute('aria-label')).toBe('Articles')
      expect(screen.headings.filter(Boolean)).toEqual(['Title', 'Status', 'Author', 'Last change'])
      expect(screen.headings[0]).toBe('')
      expect(screen.headings.at(-1)).toBe('')
      const headers = [...screen.table!.querySelectorAll('thead th[scope="col"]')]
      const keys: Record<string, string> = { Title: 'title', Status: 'status', Author: 'author', 'Last change': 'modified' }
      screen.headings.forEach((heading, index) => {
        if (!heading) return
        const links = headers[index].querySelectorAll<HTMLAnchorElement>('a[href]')
        expect(links).toHaveLength(1)
        const asked = query(links[0].href)
        expect(asked.get('field')).toBe(keys[heading])
        /* Last change is in force, descending, so its link turns it ascending; every other column sorts ascending first. */
        expect(asked.get('direction')).toBe('asc')
        expect(headers[index].getAttribute('aria-sort')).toBe(heading === 'Last change' ? 'descending' : null)
      })
    })

    it('shows the first 20 rows by last change, newest first, ties by id, each published with nobody as its author', () => {
      const expected = byModified(seededRows('article'), 'desc')
      expect(expected).toHaveLength(28)
      expectRows(screen, expected.slice(0, PER_PAGE))
      for (const row of screen.rows) {
        expect(labelOf(row.cells.Status)).toBe('Published')
        expect(labelOf(row.cells.Author)).not.toMatch(/Liv Lists|Test /)
      }
    })

    it('links each title to its form, offers Edit and Move to trash in its menu, and a box to select it', () => {
      for (const [index, row] of screen.rows.entries()) {
        const id = idsOf(screen)[index]
        expect(row.titleLink).toBe(at(`/article/${id}`))
        const edit = linksLabelled(row.menu, 'Edit')
        expect(edit.map((link) => link.href)).toEqual([at(`/article/${id}`)])
        const trash = formTo(row.menu, screen.address, `/article/${id}/trash`)
        expect(trash).not.toBeNull()
        expect(trash!.querySelector('input[name="_token"]')).not.toBeNull()
        expect(labelOf(trash!.querySelector('button[type="submit"], input[type="submit"]')!)).toBe('Move to trash')
        expect(row.value).toBe(String(id))
        expect(row.element.querySelector('input[data-select-row]')!.getAttribute('aria-label')).toBeTruthy()
        expect(labelOf(row.menu.querySelector('summary')!)).not.toBe('')
      }
    })

    it('offers the trash, a new entry, the languages, a search and the status filter', () => {
      expect(linksLabelled(screen.document, 'Trash').map((link) => link.href)).toEqual([at('/article/trash')])
      expect(linksLabelled(screen.document, 'New article').map((link) => link.href)).toEqual([at('/article/new')])
      const languages = screen.document.querySelectorAll('nav[aria-label="Language"]')
      expect(languages).toHaveLength(1)
      const codes = [...languages[0].querySelectorAll<HTMLAnchorElement>('a[href]')]
      expect(codes.map(labelOf)).toEqual(['en', 'nl'])
      expect(codes.map((link) => link.getAttribute('aria-current'))).toEqual(['true', null])
      expect(codes.map((link) => query(link.href).get('locale'))).toEqual(['en', 'nl'])
      const search = screen.document.querySelectorAll<HTMLInputElement>('form input[type="search"][name="query"]')
      expect(search).toHaveLength(1)
      expect(search[0].getAttribute('aria-label')).toBeTruthy()
      expect(search[0].value).toBe('')
      for (const status of ['All', 'Published', 'Changed', 'Draft']) {
        const links = linksLabelled(screen.document, status)
        expect(links, status).toHaveLength(1)
        expect(query(links[0].href).get('status') ?? 'All').toBe(status)
        expect(links[0].getAttribute('aria-current')).toBe(status === 'All' ? 'true' : null)
      }
    })

    it('pages: which rows these are, and a Next page link but no Previous', () => {
      expect(pagerText(screen)).toBe('1–20 of 28')
      expect(screen.document.querySelectorAll('a[href][aria-label="Next page"]')).toHaveLength(1)
      expect(screen.document.querySelectorAll('a[href][aria-label="Previous page"]')).toHaveLength(0)
    })

    it('holds the selection hooks, and every row the query matched in its order', () => {
      const list = screen.list!
      expect(list.getAttribute('data-entry-list')).toBe('article')
      const matched = list.querySelectorAll('script[type="application/json"][data-entry-matched]')
      expect(matched).toHaveLength(1)
      expect(JSON.parse(matched[0].textContent ?? '')).toEqual(byModified(seededRows('article'), 'desc').map((row) => String(row.id)))
      expect(list.querySelectorAll('[data-select-page]')).toHaveLength(1)
      expect(list.querySelectorAll('[data-selection-live][aria-live]')).toHaveLength(1)
      const bar = list.querySelectorAll<HTMLElement>('[data-selection-bar]')
      expect(bar).toHaveLength(1)
      expect(bar[0].hidden).toBe(true)
      expect(bar[0].querySelector('[data-selection-count]')!.textContent!.trim()).toBe('0')
      const form = bar[0].querySelector<HTMLFormElement>('form[data-selection-form]')!
      expect(new URL(form.getAttribute('action')!, screen.address).href).toBe(at('/article/trash'))
      expect(form.getAttribute('method')!.toLowerCase()).toBe('post')
      expect(form.querySelector('input[name="_token"]')).not.toBeNull()
      expect(bar[0].querySelectorAll('button[type="button"][data-selection-clear]')).toHaveLength(1)
      expect(list.contains(screen.table)).toBe(true)
    })
  })

  describe('paging', () => {
    it('shows the last 8 rows on page 2, a Previous link and no Next', async () => {
      const screen = await open(admin, '/article?page=2')
      expectRows(screen, byModified(seededRows('article'), 'desc').slice(PER_PAGE))
      expect(pagerText(screen)).toBe('21–28 of 28')
      expect(screen.document.querySelectorAll('a[href][aria-label="Next page"]')).toHaveLength(0)
      expect([...screen.document.querySelectorAll<HTMLAnchorElement>('a[href][aria-label="Previous page"]')].map((link) => query(link.href).get('page') ?? '1')).toEqual(['1'])
    })

    it('takes a page past the last as the last, and one below 1 or no number as the first', async () => {
      const last = idsOf(await open(admin, '/article?page=2'))
      expect(idsOf(await open(admin, '/article?page=3'))).toEqual(last)
      expect(idsOf(await open(admin, '/article?page=99999999999999999999999'))).toEqual(last)
      const first = idsOf(await open(admin, '/article'))
      for (const page of ['0', 'abc', '']) expect(idsOf(await open(admin, `/article?page=${page}`)), page).toEqual(first)
    })

    it('follows Next through every row once, ascending by last change with ties by id', async () => {
      const pages = await allPages(admin, '/article?field=modified&direction=asc')
      expect(pages.flatMap(idsOf)).toEqual(byModified(seededRows('article'), 'asc').map((row) => row.id))
      expect(pages.map((page) => page.table!.querySelector('th[aria-sort]')?.getAttribute('aria-sort'))).toEqual(['ascending', 'ascending'])
    })
  })

  describe('sorting by title', () => {
    it('lists every row once, ASCII titles ignoring letter case, the Title column ascending', async () => {
      const pages = await allPages(admin, '/article?field=title&direction=asc')
      const ids = pages.flatMap(idsOf)
      expect([...ids].sort((a, b) => a - b)).toEqual(seededRows('article').map((row) => row.id).sort((a, b) => a - b))
      const titles = pages.flatMap((page) => page.rows.map((row) => row.title)).filter(ascii)
      expect(titles.length).toBeGreaterThan(15)
      const folded = titles.map((title) => title.toLowerCase())
      expect(folded).toEqual([...folded].sort())
      const header = [...pages[0].table!.querySelectorAll('thead th[scope="col"]')][pages[0].headings.indexOf('Title')]
      expect(header.getAttribute('aria-sort')).toBe('ascending')
      expect(query(header.querySelector<HTMLAnchorElement>('a[href]')!.href).get('direction')).toBe('desc')
    })

    it('descending, the same ASCII titles in reverse', async () => {
      const pages = await allPages(admin, '/article?field=title&direction=desc')
      const folded = pages.flatMap((page) => page.rows.map((row) => row.title)).filter(ascii).map((title) => title.toLowerCase())
      expect(folded).toEqual([...folded].sort().reverse())
    })

    it('treats an unknown field and direction as the last change, newest first', async () => {
      expect(idsOf(await open(admin, '/article?field=nope&direction=sideways'))).toEqual(byModified(seededRows('article'), 'desc').slice(0, PER_PAGE).map((row) => row.id))
    })
  })

  describe('in another language', () => {
    let screen: Screen
    beforeAll(async () => {
      screen = await open(admin, '/article?locale=nl&field=modified&direction=desc')
    })

    it('shows each entry in Dutch, or marked as not in NL yet in the English it has, those last among ties', () => {
      expectRows(screen, byModified(seededRows('article', 'nl'), 'desc').slice(0, PER_PAGE), 'nl')
      expect(screen.rows.some((row) => row.missing === 'NL')).toBe(true)
    })

    it('keeps the language in every link: titles, Edit, Trash, New, and the language links keep the rest but the page', () => {
      for (const row of screen.rows) expect(query(row.titleLink!).get('locale')).toBe('nl')
      expect(query(linksLabelled(screen.document, 'Trash')[0].href).get('locale')).toBe('nl')
      expect(query(linksLabelled(screen.document, 'New article')[0].href).get('locale')).toBe('nl')
      const codes = [...screen.document.querySelectorAll<HTMLAnchorElement>('nav[aria-label="Language"] a[href]')]
      expect(codes.map((link) => link.getAttribute('aria-current'))).toEqual([null, 'true'])
      expect(query(codes[0].href).get('locale')).toBe('en')
      expect(query(codes[0].href).get('field')).toBe('modified')
    })

    it('marks the entry only Dutch has as not in EN yet in the English list', async () => {
      const pages = await allPages(admin, '/article')
      const only = pages.flatMap((page) => page.rows).find((row) => row.title === 'Alleen Nederlands')!
      expect(only.missing).toBe('EN')
      expect(only.titleLink).toBe(at('/article/128'))
    })

    it('reads an unknown locale as the default', async () => {
      expect(idsOf(await open(admin, '/article?locale=xx'))).toEqual(idsOf(await open(admin, '/article')))
    })

    it('carries the language, the sort and the search in the search form', async () => {
      const searched = await open(admin, '/article?locale=nl&field=title&direction=asc&query=a')
      const input = searched.document.querySelector<HTMLInputElement>('form input[type="search"][name="query"]')!
      expect(input.value).toBe('a')
      const fields = Object.fromEntries(new searched.document.defaultView!.FormData(input.form!) as unknown as Iterable<[string, string]>)
      expect(fields).toMatchObject({ locale: 'nl', field: 'title', direction: 'asc', query: 'a' })
      expect(fields.page).toBeUndefined()
      expect(new URL(input.form!.action).pathname).toBe(new URL(at('/article')).pathname)
    })
  })

  describe('search and filter', () => {
    const ids = async (path: string) => idsOf(await open(admin, path))

    it('finds the shown title, any letter case, trimmed, newest first', async () => {
      expect(await ids('/article?query=same')).toEqual([104, 110, 113])
      expect(await ids('/article?query=SAME%20TITLE')).toEqual([104, 110, 113])
      expect(await ids('/article?query=%20same%20')).toEqual([104, 110, 113])
      expect(await ids('/article?locale=nl&query=zelfde')).toEqual([104, 110, 113])
      expect(await ids('/blog_post?query=hello')).toEqual([4, 1])
      expect(await ids('/blog_post?query=%D0%BF%D1%80%D0%B8%D0%B2%D0%B5%D1%82')).toEqual([3])
      expect(await ids('/blog_post?query=GR%C3%9C')).toEqual([2])
      expect(await ids('/article?query=%C3%89CLAIR')).toEqual([106])
    })

    it('searches the shown language only, and draws the table with no row and No results where nothing matches', async () => {
      const screen = await open(admin, '/article?query=alfa')
      expect(screen.table).not.toBeNull()
      expect(screen.rows).toHaveLength(0)
      expect(pagerText(screen)).toBe('No results')
      expect(await ids('/article?locale=nl&query=alfa')).toEqual([101])
    })

    it('counts what a search matched, the selection\'s list holding exactly those', async () => {
      const screen = await open(admin, '/article?query=e')
      const matched = byModified(seededRows('article').filter((row) => row.title.toLowerCase().includes('e')), 'desc')
      expect(matched.length).toBeGreaterThan(10)
      expect(pagerText(screen)).toBe(`1–${Math.min(matched.length, PER_PAGE)} of ${matched.length}`)
      expect(JSON.parse(screen.list!.querySelector('[data-entry-matched]')!.textContent ?? '')).toEqual(matched.map((row) => String(row.id)))
    })

    it('filters by status: every entry is Published until drafts are listed', async () => {
      expect(pagerText(await open(admin, '/article?status=Published'))).toBe('1–20 of 28')
      expect(pagerText(await open(admin, '/article?status=All'))).toBe('1–20 of 28')
      for (const status of ['Changed', 'Draft']) {
        const screen = await open(admin, `/article?status=${status}`)
        expect(screen.rows).toHaveLength(0)
        expect(linksLabelled(screen.document, status)[0].getAttribute('aria-current')).toBe('true')
      }
    })
  })

  describe('other types', () => {
    it('lists a private type, every entry for whoever may open it', async () => {
      expectRows(await open(admin, '/memo'), byModified(seededRows('memo'), 'desc'))
    })

    it('lists a taxonomy\'s terms with no status filter, and New with the term\'s name', async () => {
      const screen = await open(admin, '/tag')
      expectRows(screen, byModified(seededRows('tag'), 'desc'))
      expect(screen.headings.filter(Boolean)).toEqual(['Title', 'Status', 'Author', 'Last change'])
      for (const status of ['Changed', 'Draft']) expect(linksLabelled(screen.document, status)).toHaveLength(0)
      expect(linksLabelled(screen.document, 'New tag').map((link) => link.href)).toEqual([at('/tag/new')])
    })

    it('names a type of two words in its title, table and New', async () => {
      const screen = await open(admin, '/blog_post')
      expect(screen.document.title).toBe('Blog Posts · Mainstay')
      expect(screen.table!.getAttribute('aria-label')).toBe(pluralOf('blog_post'))
      expect(linksLabelled(screen.document, 'New blog post').map((link) => link.href)).toEqual([at('/blog_post/new')])
    })

    it('lists a type edited as a page under its own heading', async () => {
      const screen = await open(admin, '/showcase')
      expectRows(screen, byModified(seededRows('showcase'), 'desc'))
      expect(currentOf(screen.document)).toEqual(['Showcases'])
    })

    it('draws an empty type with no table, list, search or filter, and still Trash and New', async () => {
      expect(typeOf('note')).toBeTruthy()
      const screen = await open(admin, '/note')
      expect(screen.table).toBeNull()
      expect(screen.list).toBeNull()
      expect(screen.document.querySelectorAll('input[name="query"]')).toHaveLength(0)
      expect(linksLabelled(screen.document, 'Draft')).toHaveLength(0)
      expect(linksLabelled(screen.document, 'Trash').map((link) => link.href)).toEqual([at('/note/trash')])
      expect(linksLabelled(screen.document, 'New note').map((link) => link.href)).toEqual([at('/note/new')])
      expect(screen.document.querySelectorAll('nav[aria-label="Language"]')).toHaveLength(1)
      expect(labelOf(screen.document.querySelector('main')!)).not.toBe('')
    })

    it('draws an empty trash with no table and no search, Trash or New, under the list in the breadcrumb', async () => {
      const screen = await open(admin, '/note/trash')
      expect(screen.document.title).toBe('Notes trash · Mainstay')
      expect(breadcrumbOf(screen.document)).toEqual([{ label: 'Notes', href: at('/note'), current: false }, { label: 'Trash', href: null, current: true }])
      expect(currentOf(screen.document)).toEqual(['Notes'])
      expect(screen.table).toBeNull()
      expect(screen.document.querySelectorAll('input[name="query"]')).toHaveLength(0)
      expect(linksLabelled(screen.document, 'Trash')).toHaveLength(0)
      expect(linksLabelled(screen.document, 'New note')).toHaveLength(0)
    })

    it('keeps the language in the trash\'s breadcrumb', async () => {
      const screen = await open(admin, '/note/trash?locale=nl')
      expect(query(breadcrumbOf(screen.document)[0].href!).get('locale')).toBe('nl')
    })
  })

  describe('an account that may edit and not trash', () => {
    it('is offered Articles with Edit and no Move to trash, the selection still drawn', async () => {
      const screen = await open(await signedIn('lists-article'), '/article')
      expect(screen.rows).toHaveLength(PER_PAGE)
      for (const [index, row] of screen.rows.entries()) {
        const id = idsOf(screen)[index]
        expect(linksLabelled(row.menu, 'Edit')).toHaveLength(1)
        expect(formTo(row.menu, screen.address, `/article/${id}/trash`)).toBeNull()
        expect(row.value).toBe(String(id))
      }
      expect(screen.list!.querySelectorAll('form[data-selection-form]')).toHaveLength(1)
    })
  })
})

describe('the not-found', () => {
  /* Every route of admin-lists.md an account may not reach, alike to the byte with a path no screen has. */
  const CASES: [account: string, method: 'GET' | 'POST', path: string][] = [
    ['lists-viewer', 'GET', '/article'],
    ['lists-viewer', 'GET', '/article/trash'],
    ['lists-viewer', 'GET', '/memo'],
    ['lists-viewer', 'POST', '/article/trash'],
    ['lists-viewer', 'POST', '/article/101/trash'],
    ['lists-viewer', 'POST', '/article/101/restore'],
    ['lists-viewer', 'POST', '/article/101/destroy'],
    ['lists-article', 'GET', '/memo'],
    ['lists-article', 'GET', '/memo/trash'],
    ['lists-article', 'GET', '/tag'],
    ['lists-article', 'POST', '/blog_post/1/trash'],
    ['lists-terms', 'GET', '/topic'],
    ['lists-admin', 'GET', '/banner/trash'],
    ['lists-admin', 'POST', '/banner/trash'],
    ['lists-admin', 'POST', '/banner/1/trash'],
    ['lists-admin', 'GET', '/nope'],
    ['lists-admin', 'GET', '/nope/trash'],
    ['lists-admin', 'POST', '/nope/1/restore'],
    ['lists-admin', 'GET', '/article/101/trash'],
    ['lists-admin', 'GET', '/article/101/restore'],
    ['lists-admin', 'GET', '/article/101/destroy'],
    ['lists-admin', 'POST', '/article/99999999999999999999/trash'],
    ['lists-admin', 'POST', '/article/1a/restore'],
    ['lists-admin', 'GET', '/article/nothing'],
  ]
  const browsers = new Map<string, Browser>()

  for (const [account, method, path] of CASES) {
    it(`answers ${method} ${path} for ${account}`, async () => {
      if (!browsers.has(account)) browsers.set(account, await signedIn(account))
      const browser = browsers.get(account)!
      const reference = await browser.get('/no-such-screen')
      expect(reference.status).toBe(404)
      const token = formTokenOf(reference.body)
      const page = method === 'GET' ? await browser.get(path) : await browser.post(path, { _token: token, 'rows[]': '101' })
      expect(page.status).toBe(404)
      expect(withoutToken(page.body, formTokenOf(page.body))).toBe(withoutToken(reference.body, token))
      expect(currentOf(parse(page, at(path)))).toEqual([])
    })
  }
})

describe('the served script on a list', () => {
  let script: string
  beforeAll(async () => {
    const page = await (await signedIn('lists-admin')).get('/article')
    script = (await new Browser().get(buildOf(parse(page, at('/article'))).script)).body
  })

  it('mounts on the list and the trash without an error', async () => {
    const browser = await signedIn('lists-admin')
    for (const path of ['/article', '/article?page=2', '/article?query=alfa', '/note', '/note/trash', '/tag']) {
      const mounted = mount(await browser.get(path), at(path), script)
      expect(mounted.errors, path).toEqual([])
    }
  })

  it('selects a row, then the page, counts across pages, and clears', async () => {
    const page = await (await signedIn('lists-admin')).get('/article')
    const mounted = mount(page, at('/article'), script)
    const { document, window } = mounted
    const boxes = [...document.querySelectorAll<HTMLInputElement>('[data-select-row]')]
    const bar = document.querySelector<HTMLElement>('[data-selection-bar]')!
    const count = () => document.querySelector('[data-selection-count]')!.textContent!.trim()
    const tick = (box: HTMLInputElement, checked: boolean) => {
      box.checked = checked
      box.dispatchEvent(new window.Event('change', { bubbles: true }))
    }

    tick(boxes[0], true)
    expect(bar.hidden).toBe(false)
    expect(count()).toBe('1')
    expect(document.querySelector('[data-selection-live]')!.textContent).toContain('1')

    tick(document.querySelector<HTMLInputElement>('[data-select-page]')!, true)
    expect(boxes.every((box) => box.checked)).toBe(true)
    expect(count()).toBe(String(PER_PAGE))

    document.querySelector<HTMLButtonElement>('[data-selection-clear]')!.click()
    expect(boxes.some((box) => box.checked)).toBe(false)
    expect(bar.hidden).toBe(true)
    expect(count()).toBe('0')
    expect(mounted.errors).toEqual([])
  })
})
