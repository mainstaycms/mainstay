import { readFileSync } from 'node:fs'
import { expect } from 'vitest'
import { at, type Browser, type Page } from './browser.ts'
import { labelOf, parse } from './frame.ts'

/* admin-lists.md read off a parsed list or trash page, and the rows the seed says it holds. */

export const PER_PAGE = 20
export const LOCALES = ['en', 'nl']
const DEFAULT_LOCALE = LOCALES[0]

interface SeedEntry {
  id: number
  updatedAt: string
  translations: Record<string, { title?: string }>
}

interface SeedType {
  handle: string
  label: string
  plural?: string
  shape?: string
}

const seed = JSON.parse(readFileSync(new URL('../fixtures/seed.json', import.meta.url), 'utf8')) as {
  types: SeedType[]
  entries: Record<string, SeedEntry[]>
}

export const typeOf = (handle: string): SeedType => seed.types.find((type) => type.handle === handle)!

/* The plural in words, as the navigation names a type: `blog_posts` is `Blog Posts`. */
export const pluralOf = (handle: string): string =>
  typeOf(handle).plural!.split('_').map((word) => word[0].toUpperCase() + word.slice(1)).join(' ')

export interface ExpectedRow {
  id: number
  title: string
  missing: boolean
  updatedAt: string
}

/*
 | The rows a list holds in a locale, as admin-lists.md, "Rows", builds them: every entry once, its title in the locale
 | or, marked missing, in the first locale it has; in tie order (those the locale has by id, then the others by id).
 */
export const seededRows = (handle: string, locale = DEFAULT_LOCALE, except: number[] = []): ExpectedRow[] => {
  const entries = [...(seed.entries[handle] ?? [])].filter((entry) => !except.includes(entry.id)).sort((a, b) => a.id - b.id)
  const shown = (entry: SeedEntry): ExpectedRow => {
    const has = locale in entry.translations
    const from = has ? locale : LOCALES.find((code) => code in entry.translations)!
    return { id: entry.id, title: entry.translations[from].title ?? '', missing: !has, updatedAt: entry.updatedAt }
  }
  return [...entries.filter((entry) => locale in entry.translations), ...entries.filter((entry) => !(locale in entry.translations))].map(shown)
}

/* Sorted as "Order" says by the last change; stable, so ties keep the order given. */
export const byModified = (rows: ExpectedRow[], direction: 'asc' | 'desc'): ExpectedRow[] =>
  [...rows].sort((a, b) => (Date.parse(a.updatedAt) - Date.parse(b.updatedAt)) * (direction === 'asc' ? 1 : -1))

export interface Row {
  element: Element
  title: string
  /* The title cell's first element, a link in the list. */
  titleLink: string | null
  missing: string | null
  cells: Record<string, Element>
  /* The selection box's value, in the list. */
  value: string | null
  datetime: string | null
  menu: Element
}

export interface Screen {
  page: Page
  document: Document
  address: string
  list: Element | null
  table: HTMLTableElement | null
  headings: string[]
  rows: Row[]
}

/* The page a browser got at `path`, which must be `status`, parsed. */
export const open = async (browser: Browser, path: string, status = 200): Promise<Screen> => {
  const page = await browser.get(path)
  expect(page.status, `GET ${path}`).toBe(status)
  expect(page.contentType).toMatch(/^text\/html\b/)
  return screenOf(page, at(path))
}

const COLUMNS = ['Title', 'Status', 'Author', 'Last change', 'Trashed']

export const screenOf = (page: Page, address: string): Screen => {
  const document = parse(page, address)
  const lists = document.querySelectorAll('[data-entry-list]')
  expect(lists.length).toBeLessThanOrEqual(1)
  const list = lists[0] ?? null
  const tables = document.querySelectorAll('main table')
  expect(tables.length).toBeLessThanOrEqual(1)
  const table = (tables[0] as HTMLTableElement | undefined) ?? null
  const headers = table ? [...table.querySelectorAll('thead th[scope="col"]')] : []
  const headings = headers.map((header) => COLUMNS.find((column) => labelOf(header).startsWith(column)) ?? '')
  const rows = table
    ? [...table.querySelectorAll('tbody [data-entry-row]')].map((element) => {
        const cells: Record<string, Element> = {}
        const children = [...element.children].filter((child) => child.tagName === 'TD' || child.tagName === 'TH')
        expect(children).toHaveLength(headers.length)
        headings.forEach((heading, index) => {
          if (heading) cells[heading] = children[index]
        })
        const titleCell = cells.Title
        const first = titleCell.firstElementChild!
        const missing = labelOf(titleCell).match(/Not in ([A-Z]+) yet/)?.[1] ?? null
        const menus = children[children.length - 1].querySelectorAll('details[data-dropdown]')
        expect(menus).toHaveLength(1)
        return {
          element,
          title: (first.textContent ?? '').trim(),
          titleLink: first.tagName === 'A' ? (first as HTMLAnchorElement).href : null,
          missing,
          cells,
          value: element.querySelector<HTMLInputElement>('input[type="checkbox"][data-select-row]')?.value ?? null,
          datetime: (cells['Last change'] ?? cells.Trashed)?.querySelector('time[datetime]')?.getAttribute('datetime') ?? null,
          menu: menus[0],
        }
      })
    : []
  return { page, document, address, list, table, headings, rows }
}

/* The form a row's Delete for good opens, in the dialog its control names. */
export const destroyFormOf = (screen: Screen, row: Row): HTMLFormElement | null => {
  const opener = row.menu.querySelector('[data-dialog-open]')
  const dialog = opener ? screen.document.getElementById(opener.getAttribute('data-dialog-open')!)?.closest('dialog') : null
  return dialog?.querySelector<HTMLFormElement>('form[method="post" i]') ?? null
}

/* The ids of a page's rows: from the title link in the list, from the forms of its actions in the trash. */
export const idsOf = (screen: Screen): number[] =>
  screen.rows.map((row) => {
    const source = row.titleLink ?? row.menu.querySelector('form[method="post" i]')?.getAttribute('action') ?? destroyFormOf(screen, row)?.getAttribute('action')
    if (!source) throw new Error(`The row "${row.title}" names no id: no link and no action`)
    return Number(new URL(source, screen.address).pathname.match(/\/(\d+)(?:\/\w+)?$/)![1])
  })

/* The form a row's menu, or the page, holds posting to `action`, as an admin address. */
export const formTo = (root: ParentNode, address: string, action: string): HTMLFormElement | null =>
  [...root.querySelectorAll<HTMLFormElement>('form[method="post" i]')].find((form) => new URL(form.getAttribute('action') ?? '', address).href === at(action)) ?? null

/* An <a> of the page by its label, resolved. */
export const linksLabelled = (root: ParentNode, label: string): HTMLAnchorElement[] =>
  [...root.querySelectorAll<HTMLAnchorElement>('a[href]')].filter((link) => labelOf(link) === label)

export const query = (href: string): URLSearchParams => new URL(href).searchParams

export const messagesOf = (document: Document): { status: string[]; alert: string[] } => ({
  status: [...document.querySelectorAll('[role="status"]')].map(labelOf).filter(Boolean),
  alert: [...document.querySelectorAll('[role="alert"]')].map(labelOf).filter(Boolean),
})

export const pagerText = (screen: Screen): string | null =>
  [...screen.document.querySelectorAll('main *')].map((element) => element.childNodes.length === 1 && element.firstChild?.nodeType === 3 ? (element.textContent ?? '').trim() : '').find((text) => /^\d+–\d+ of \d+$|^No results$/.test(text)) ?? null
