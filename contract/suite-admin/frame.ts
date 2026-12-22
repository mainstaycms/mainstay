import { JSDOM, VirtualConsole } from 'jsdom'
import { readFileSync } from 'node:fs'
import { expect } from 'vitest'
import { account, at, Browser, signIn, type Page } from './browser.ts'

/* What admin-frame.md asks of every page, read off the parsed document. */

export interface Item {
  label: string
  /* Resolved against the page's address. */
  href: string
  current: boolean
}

export interface Group {
  name: string | null
  items: Item[]
}

export interface Command {
  id: string
  label: string
  group: string
  href: string
}

/* A page parsed as a browser would, no script run: `address` is where it was fetched, which relative links resolve against. */
export const parse = (page: Page, address: string): Document => new JSDOM(page.body, { url: address }).window.document

/* An element's text as a person reads it: what `aria-hidden` hides left out, white space collapsed. */
export const labelOf = (element: Element): string => {
  const copy = element.cloneNode(true) as Element
  for (const hidden of copy.querySelectorAll('[aria-hidden="true"]')) hidden.remove()
  return (copy.textContent ?? '').replace(/\s+/g, ' ').trim()
}

export const sectionsOf = (document: Document): Element => {
  const sections = document.querySelectorAll('nav[aria-label="Sections"]')
  expect(sections).toHaveLength(1)
  return sections[0]
}

/* The navigation as groups of items, in the page's order. */
export const navigationOf = (document: Document): Group[] =>
  [...sectionsOf(document).querySelectorAll('ul')].map((list) => {
    const heading = list.getAttribute('aria-labelledby')
    return {
      name: heading === null ? null : labelOf(document.getElementById(heading)!),
      items: [...list.children].filter((child) => child.tagName === 'LI').map((li) => {
        const links = li.querySelectorAll('a[href]')
        expect(links).toHaveLength(1)
        const link = links[0] as HTMLAnchorElement
        return { label: labelOf(link), href: link.href, current: link.getAttribute('aria-current') === 'page' }
      }),
    }
  })

export const commandsOf = (document: Document): Command[] => {
  const script = document.querySelectorAll('[data-command-center] script[type="application/json"][data-commands]')
  expect(script).toHaveLength(1)
  return JSON.parse(script[0].textContent ?? '') as Command[]
}

export const breadcrumbOf = (document: Document): { label: string; href: string | null; current: boolean }[] => {
  const trail = document.querySelector('main nav[aria-label="Breadcrumb"]')
  expect(trail).not.toBeNull()
  return [...trail!.querySelectorAll('a[href], [aria-current="page"]')].map((crumb) => ({
    label: labelOf(crumb),
    href: crumb.hasAttribute('href') ? (crumb as HTMLAnchorElement).href : null,
    current: crumb.getAttribute('aria-current') === 'page',
  }))
}

/* The addresses of the build's stylesheet and script a frame page links. */
export const buildOf = (document: Document): { stylesheet: string; script: string } => {
  const stylesheets = document.querySelectorAll('head link[rel="stylesheet"]')
  const scripts = document.querySelectorAll('body script[type="module"][src]')
  expect(stylesheets).toHaveLength(1)
  expect(scripts).toHaveLength(1)
  return { stylesheet: (stylesheets[0] as HTMLLinkElement).href, script: (scripts[0] as HTMLScriptElement).src }
}

/* The build as committed, which every app serves unchanged. */
export const distFile = (name: string): Buffer => readFileSync(new URL(`../../packages/cms/dist/${name}`, import.meta.url))

export interface Mounted {
  window: JSDOM['window']
  document: Document
  /* Everything the script threw or reported while mounting and since. */
  errors: string[]
}

/*
 | The served script run against a page, as the browser runs it once the page has loaded. jsdom has no layout, so the
 | calls a browser answers from layout are stubbed, and so is a dialog's modal, which it lacks; jsdom runs no module script itself, and the build is one file with no
 | import or export, so it runs as the page's own code.
 */
export const mount = (page: Page, address: string, script: string): Mounted => {
  const errors: string[] = []
  const console = new VirtualConsole()
  console.on('jsdomError', (error) => errors.push(String(error.stack ?? error)))
  console.on('error', (...parts: unknown[]) => errors.push(parts.map(String).join(' ')))
  const dom = new JSDOM(page.body, { url: address, runScripts: 'outside-only', virtualConsole: console, pretendToBeVisual: true })
  dom.window.Element.prototype.scrollIntoView = () => {}
  /* jsdom has the element and not its modal: opening marks it open, as the browser's does. */
  dom.window.HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.setAttribute('open', '')
  }
  dom.window.HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
    this.removeAttribute('open')
  }
  try {
    dom.window.eval(script)
  } catch (error) {
    errors.push(String((error as Error).stack ?? error))
  }
  return { window: dom.window, document: dom.window.document, errors }
}

/* A fixture account signed in, in a browser of its own. */
export const signedIn = async (local: string): Promise<Browser> => {
  const { email, password } = account(local)
  const browser = new Browser()
  const answer = await signIn(browser, email, password!)
  if (answer.status !== 302 || answer.location === at('/login')) throw new Error(`${email} did not sign in: ${answer.status} ${answer.location}`)
  return browser
}

/* A page with every form token taken out, so two pages of one session compare as what they show. */
export const withoutToken = (html: string, token: string): string => html.replaceAll(token, '<token>')
