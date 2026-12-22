import { beforeAll, describe, expect, it } from 'vitest'
import { at, Browser, type Page } from './browser.ts'
import { breadcrumbOf, buildOf, labelOf, mount, parse, signedIn } from './frame.ts'
import { byModified, destroyFormOf, formTo, idsOf, linksLabelled, messagesOf, open, screenOf, seededRows, type Screen } from './lists.ts'

/*
 | admin-lists.md: moving to the trash, the trash, restoring and deleting for good, one entry and a selection, and who
 | is offered and allowed each. Writes `story`, `person`, `dossier` and `tag` only; the tests of a describe build on one
 | another, in order.
 */

/* A form a page drew, posted as the browser posts it: every field it holds, its token included. */
const submit = (browser: Browser, screen: Screen, form: HTMLFormElement, extra: [string, string][] = []): Promise<Page> => {
  const fields = [...(new screen.document.defaultView!.FormData(form) as unknown as Iterable<[string, string]>), ...extra]
  const action = new URL(form.getAttribute('action') ?? '', screen.address).href
  return browser.postEntries(action, fields)
}

/* The page a 302 sends the browser to, which must be at `path` (its query each app's own). */
const landed = async (browser: Browser, answer: Page, path: string): Promise<Screen> => {
  expect(answer.status).toBe(302)
  expect(new URL(answer.location!).pathname).toBe(new URL(at(path)).pathname)
  const page = await browser.get(answer.location!)
  expect(page.status).toBe(200)
  return screenOf(page, answer.location!)
}

/* Every id a list or trash holds, page after page. */
const allIds = async (browser: Browser, path: string): Promise<number[]> => {
  const ids: number[] = []
  for (let page = 1; page < 10; page++) {
    const screen = await open(browser, `${path}${path.includes('?') ? '&' : '?'}page=${page}`)
    if (screen.table === null) return ids
    ids.push(...idsOf(screen))
    if (screen.document.querySelectorAll('a[href][aria-label="Next page"]').length === 0) return ids
  }
  throw new Error(`${path} pages on and on`)
}

/* The titles of a trash, for an account that may take no action there and so sees no id. */
const titlesOf = (screen: Screen): string[] => screen.rows.map((row) => row.title)

const rowOf = (screen: Screen, id: number) => screen.rows[idsOf(screen).indexOf(id)]

describe('one entry moved to the trash, restored, and deleted for good', () => {
  let editor: Browser
  let started: number
  beforeAll(async () => {
    editor = await signedIn('trash-editor')
    started = Date.now() - 2000
  })

  it('starts with an empty trash', async () => {
    const screen = await open(editor, '/story/trash')
    expect(screen.document.title).toBe('Stories trash · Mainstay')
    expect(breadcrumbOf(screen.document)).toEqual([{ label: 'Stories', href: at('/story'), current: false }, { label: 'Trash', href: null, current: true }])
    expect(screen.table).toBeNull()
  })

  it('moves a row to the trash from its menu: back on the list with a status, the row gone from it', async () => {
    const list = await open(editor, '/story')
    const form = formTo(rowOf(list, 3).menu, list.address, '/story/3/trash')!
    const after = await landed(editor, await submit(editor, list, form), '/story')
    expect(messagesOf(after.document).status).not.toEqual([])
    expect(messagesOf(after.document).alert).toEqual([])
    expect(idsOf(after)).toEqual(byModified(seededRows('story', 'en', [3]), 'desc').map((row) => row.id))
  })

  it('lists it in the trash: its columns, when it was trashed, Restore and Delete for good, and no selection', async () => {
    const screen = await open(editor, '/story/trash')
    expect(screen.table!.getAttribute('aria-label')).toBe('Stories trash')
    expect(screen.headings.filter(Boolean)).toEqual(['Title', 'Author', 'Trashed'])
    expect(screen.headings.at(-1)).toBe('')
    expect(idsOf(screen)).toEqual([3])
    const row = screen.rows[0]
    expect(row.title).toBe('Meadow')
    expect(row.titleLink).toBeNull()
    expect(Date.parse(row.datetime!)).toBeGreaterThanOrEqual(started)
    expect(formTo(row.menu, screen.address, '/story/3/restore')).not.toBeNull()
    expect(labelOf(row.menu.querySelector('[data-dialog-open]')!)).toBe('Delete for good')
    const dialogForm = destroyFormOf(screen, row)!
    expect(new URL(dialogForm.getAttribute('action')!, screen.address).href).toBe(at('/story/3/destroy'))
    expect(dialogForm.querySelector('input[name="_token"]')).not.toBeNull()
    expect(dialogForm.closest('dialog')!.querySelector('[data-dialog-close]')).not.toBeNull()
    expect(dialogForm.closest('dialog')!.parentElement!.closest('form, table')).toBeNull()
    expect(screen.document.querySelectorAll('[data-select-row], [data-select-page], [data-selection-form]')).toHaveLength(0)
    expect(linksLabelled(screen.document, 'Trash')).toHaveLength(0)
    expect(linksLabelled(screen.document, 'New story')).toHaveLength(0)
    expect(linksLabelled(screen.document, 'Draft')).toHaveLength(0)
    expect(screen.list!.getAttribute('data-entry-list')).toBe('story')
  })

  it('shows it marked as not in NL yet in the Dutch trash', async () => {
    const screen = await open(editor, '/story/trash?locale=nl')
    expect(screen.rows.map((row) => [row.title, row.missing])).toEqual([['Meadow', 'NL']])
  })

  it('refuses to move it again, back on the list with an error, nothing changed', async () => {
    const list = await open(editor, '/story')
    const token = list.document.querySelector<HTMLInputElement>('input[name="_token"]')!.value
    const after = await landed(editor, await editor.post('/story/3/trash', { _token: token }), '/story')
    expect(messagesOf(after.document).alert).not.toEqual([])
    expect(idsOf(await open(editor, '/story/trash'))).toEqual([3])
  })

  it('restores it: back on the trash with a status, in the list again', async () => {
    const trash = await open(editor, '/story/trash')
    const after = await landed(editor, await submit(editor, trash, formTo(trash.rows[0].menu, trash.address, '/story/3/restore')!), '/story/trash')
    expect(messagesOf(after.document).status).not.toEqual([])
    expect(after.table).toBeNull()
    expect((await allIds(editor, '/story')).sort()).toEqual([1, 2, 3])
  })

  it('refuses to restore or delete for good an entry not in the trash, nothing changed', async () => {
    const list = await open(editor, '/story')
    const token = list.document.querySelector<HTMLInputElement>('input[name="_token"]')!.value
    for (const action of ['restore', 'destroy']) {
      const after = await landed(editor, await editor.post(`/story/3/${action}`, { _token: token }), '/story/trash')
      expect(messagesOf(after.document).alert, action).not.toEqual([])
    }
    expect((await allIds(editor, '/story')).sort()).toEqual([1, 2, 3])
  })

  it('deletes one for good from the dialog its row opens, and it is in neither screen again', async () => {
    const list = await open(editor, '/dossier')
    await landed(editor, await submit(editor, list, formTo(rowOf(list, 1).menu, list.address, '/dossier/1/trash')!), '/dossier')

    const page = await editor.get('/dossier/trash')
    const script = (await new Browser().get(buildOf(parse(page, at('/dossier/trash'))).script)).body
    const mounted = mount(page, at('/dossier/trash'), script)
    const opener = mounted.document.querySelector<HTMLElement>('[data-entry-row] [data-dialog-open]')!
    const dialog = mounted.document.getElementById(opener.dataset.dialogOpen!)!.closest('dialog')!
    expect(dialog.open).toBe(false)
    opener.click()
    expect(dialog.open).toBe(true)
    expect(mounted.errors).toEqual([])

    const trash = screenOf(page, at('/dossier/trash'))
    const after = await landed(editor, await submit(editor, trash, destroyFormOf(trash, trash.rows[0])!), '/dossier/trash')
    expect(messagesOf(after.document).status).not.toEqual([])
    expect(after.table).toBeNull()
    expect(await allIds(editor, '/dossier')).toEqual([2])

    const token = after.document.querySelector<HTMLInputElement>('input[name="_token"]')!.value
    const refused = await landed(editor, await editor.post('/dossier/1/restore', { _token: token }), '/dossier/trash')
    expect(messagesOf(refused.document).alert).not.toEqual([])
    expect(await allIds(editor, '/dossier')).toEqual([2])
  })
})

describe('a selection moved to the trash', () => {
  let editor: Browser
  let script: string
  beforeAll(async () => {
    editor = await signedIn('trash-editor')
    const page = await editor.get('/person')
    script = (await new Browser().get(buildOf(parse(page, at('/person'))).script)).body
  })

  it('posts the rows the script adds to the selection form, and moves exactly those', async () => {
    const page = await editor.get('/person')
    const mounted = mount(page, at('/person'), script)
    const { document, window } = mounted
    for (const box of document.querySelectorAll<HTMLInputElement>('[data-select-row]')) {
      if (box.value === '3') continue
      box.checked = true
      box.dispatchEvent(new window.Event('change', { bubbles: true }))
    }
    expect(document.querySelector('[data-selection-count]')!.textContent!.trim()).toBe('2')
    const form = document.querySelector<HTMLFormElement>('form[data-selection-form]')!
    form.dispatchEvent(new window.Event('submit', { bubbles: true, cancelable: true }))
    expect(mounted.errors).toEqual([])

    const posted = screenOf(page, at('/person'))
    const fields = [...(new window.FormData(form) as unknown as Iterable<[string, string]>)]
    expect(fields.filter(([name]) => name === 'rows[]').map(([, value]) => value).sort()).toEqual(['1', '2'])
    const action = new URL(form.getAttribute('action')!, posted.address).href
    const after = await landed(editor, await editor.postEntries(action, fields), '/person')
    expect(messagesOf(after.document).status).not.toEqual([])
    expect(messagesOf(after.document).alert).toEqual([])
    expect(await allIds(editor, '/person')).toEqual([3])
    expect((await allIds(editor, '/person/trash')).sort()).toEqual([1, 2])
  })

  it('keeps going past a row in the trash already, one not there and one not an id, and says so', async () => {
    const list = await open(editor, '/person')
    const form = list.list!.querySelector<HTMLFormElement>('form[data-selection-form]')!
    const after = await landed(editor, await submit(editor, list, form, [['rows[]', '1'], ['rows[]', '99999'], ['rows[]', 'x'], ['rows[]', '3'], ['rows[]', '3']]), '/person')
    expect(messagesOf(after.document).status).not.toEqual([])
    expect(messagesOf(after.document).alert).not.toEqual([])
    expect(after.table).toBeNull()
    expect((await allIds(editor, '/person/trash')).sort()).toEqual([1, 2, 3])
  })

  it('moves nothing with no rows', async () => {
    const list = await open(editor, '/story')
    const form = list.list!.querySelector<HTMLFormElement>('form[data-selection-form]')!
    const after = await landed(editor, await submit(editor, list, form), '/story')
    expect(messagesOf(after.document).status).not.toEqual([])
    expect((await allIds(editor, '/story')).sort()).toEqual([1, 2, 3])
  })

  it('shows the trash in Dutch, Dutch titles where there are, ordered by when each was trashed', async () => {
    const screen = await open(editor, '/person/trash?locale=nl&field=title&direction=asc')
    expect(screen.rows.map((row) => [row.title, row.missing])).toEqual([['Ada', null], ['Bram', null], ['Cleo', 'NL']])
  })
})

describe('who is offered and allowed what', () => {
  /* Story 2 in the trash, by the editor, for the accounts below to find there. */
  beforeAll(async () => {
    const editor = await signedIn('trash-editor')
    const list = await open(editor, '/story')
    await landed(editor, await submit(editor, list, formTo(rowOf(list, 2).menu, list.address, '/story/2/trash')!), '/story')
  })

  const offered = async (account: string, handle: string) => {
    const browser = await signedIn(account)
    const list = await open(browser, `/${handle}`)
    const trash = await open(browser, `/${handle}/trash`)
    return {
      browser,
      list,
      trash,
      trashes: list.rows.map((row) => row.menu.querySelector('form[action$="/trash"]') !== null),
      restores: trash.rows.map((row) => row.menu.querySelector('form[action$="/restore"]') !== null),
      destroys: trash.rows.map((row) => row.menu.querySelector('[data-dialog-open]') !== null),
    }
  }

  it('offers one who may delete others\' stories and not publish Move to trash and Delete for good, no Restore', async () => {
    const { list, trashes, restores, destroys } = await offered('lists-trasher', 'story')
    expect(list.rows.length).toBe(2)
    expect(trashes).toEqual([true, true])
    expect(restores).toEqual([false])
    expect(destroys).toEqual([true])
  })

  it('refuses that account a restore posted anyway, nothing changed', async () => {
    const { browser, trash } = await offered('lists-trasher', 'story')
    const token = trash.document.querySelector<HTMLInputElement>('input[name="_token"]')!.value
    const after = await landed(browser, await browser.post('/story/2/restore', { _token: token }), '/story/trash')
    expect(messagesOf(after.document).alert).not.toEqual([])
    expect(titlesOf(after)).toEqual(['Lantern'])
  })

  it('offers one without delete_others nothing on someone else\'s story, and refuses what it posts', async () => {
    const { browser, list, trash, trashes, restores, destroys } = await offered('lists-own', 'story')
    expect(trashes).toEqual([false, false])
    expect(restores).toEqual([false])
    expect(destroys).toEqual([false])
    expect(titlesOf(trash)).toEqual(['Lantern'])
    expect(list.list!.querySelectorAll('form[data-selection-form]')).toHaveLength(1)

    const token = list.document.querySelector<HTMLInputElement>('input[name="_token"]')!.value
    const one = await landed(browser, await browser.post('/story/1/trash', { _token: token }), '/story')
    expect(messagesOf(one.document).alert).not.toEqual([])
    const selection = await landed(browser, await browser.postEntries(at('/story/trash'), [['_token', token], ['rows[]', '1'], ['rows[]', '3']]), '/story')
    expect(messagesOf(selection.document).alert).not.toEqual([])
    for (const action of ['restore', 'destroy']) {
      const refused = await landed(browser, await browser.post(`/story/2/${action}`, { _token: token }), '/story/trash')
      expect(messagesOf(refused.document).alert, action).not.toEqual([])
    }
    expect((await allIds(await signedIn('trash-editor'), '/story')).sort()).toEqual([1, 3])
    expect(titlesOf(await open(browser, '/story/trash'))).toEqual(['Lantern'])
  })

  it('lets a denial beat the administrator\'s *: no Restore without publish, no trash without delete_others', async () => {
    const stories = await offered('lists-denied', 'story')
    expect(stories.trashes).toEqual([true, true])
    expect(stories.restores).toEqual([false])
    expect(stories.destroys).toEqual([true])
    const people = await offered('lists-denied', 'person')
    expect(people.list.table).toBeNull()
    expect(people.restores).toEqual([false, false, false])
    expect(people.destroys).toEqual([false, false, false])
  })

  it('lets one who manages tags do everything to a term, whoever made it', async () => {
    const { browser, list, trashes } = await offered('lists-terms', 'tag')
    expect(trashes).toEqual([true, true, true])
    await landed(browser, await submit(browser, list, formTo(rowOf(list, 3).menu, list.address, '/tag/3/trash')!), '/tag')
    let trash = await open(browser, '/tag/trash')
    expect(idsOf(trash)).toEqual([3])
    expect(formTo(trash.rows[0].menu, trash.address, '/tag/3/restore')).not.toBeNull()
    await landed(browser, await submit(browser, trash, formTo(trash.rows[0].menu, trash.address, '/tag/3/restore')!), '/tag/trash')
    expect((await allIds(browser, '/tag')).sort()).toEqual([1, 2, 3])

    const again = await open(browser, '/tag')
    await landed(browser, await submit(browser, again, formTo(rowOf(again, 3).menu, again.address, '/tag/3/trash')!), '/tag')
    trash = await open(browser, '/tag/trash')
    await landed(browser, await submit(browser, trash, destroyFormOf(trash, trash.rows[0])!), '/tag/trash')
    expect((await allIds(browser, '/tag')).sort()).toEqual([1, 2])
    expect(await allIds(browser, '/tag/trash')).toEqual([])
  })
})
