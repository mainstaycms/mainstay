import { describe, expect, it } from 'vitest'
import { bearer, get, post, send } from './client.ts'
import { expectJson, expectRefusal, listing } from './expect.ts'
import { FORMATS, UPRIGHT, copiesOf, copyName, decode, documentName, filePayload, fixtureBytes, focalOf, hashOf, imagePayload, metadataIn, rawGet, withoutSignatures, type Format, type SeedMedia } from './media.ts'
import { entriesOf, locales, media, payloadOf, secretOf, typeNamed, type Json, type Payload } from './seed.ts'
import { admin, created, expectInvalid, jsonOf, readings, written } from './write.ts'

/* Images and files: read through `album` (seeded), written to `gallery` and the global `emblem`, which
   the seed leaves empty and unwritten; the files themselves fetched from where a payload says. */

const [defaultLocale, otherLocale] = locales as [string, string]
const mediaItem = (id: number): SeedMedia => media.find((item) => item.id === id)!
const [split, flipped, portrait, restricted, trashed, brochure, minutes, prices] = [11, 12, 13, 14, 15, 21, 22, 23].map(mediaItem) as SeedMedia[]
const cover = typeNamed('album').fields.find((field) => field.name === 'cover')!
const thumb = typeNamed('gallery').fields.find((field) => field.name === 'photo')!.sizes!
/* Any stored token: what a restricted item is read whole with, signed addresses and all. */
const viewer = bearer(secretOf('viewer'))

interface Copy { src: string; avif: string; webp: string; width: number; height: number }
interface Image { id: number; alt: string; focal: [number, number]; sizes: Record<string, Copy> }
interface File { url: string }

const album = async (id: number, locale = defaultLocale, headers: Record<string, string> = {}): Promise<Payload> => {
  const answer = await get(`/entries/album/${id}?locale=${locale}`, headers)
  expectJson(answer, 200)
  return answer.body as Payload
}

const fetchBytes = async (url: string, headers: Record<string, string> = {}) => {
  const response = await fetch(url, { headers })
  return { response, bytes: Buffer.from(await response.arrayBuffer()) }
}

/* Every address a payload gives an image at, by copy and format. */
const addressesOf = (image: Image): [string, Format, string, Copy][] =>
  Object.entries(image.sizes).flatMap(([name, copy]) => [
    [name, 'webp', copy.src, copy] as [string, Format, string, Copy],
    [name, 'avif', copy.avif, copy] as [string, Format, string, Copy],
    [name, 'webp', copy.webp, copy] as [string, Format, string, Copy],
  ])

const directives = (header: string | null) => (header ?? '').toLowerCase().split(',').map((directive) => directive.trim()).filter(Boolean).sort()
const mediaType = (header: string | null) => (header ?? '').split(';')[0]!.trim().toLowerCase()

/* The address of `file` beside another the app gave, so a name it never handed out is asked of the same route. */
const beside = (url: string, file: string) => {
  const address = new URL(url)
  address.search = ''
  address.pathname = address.pathname.replace(/[^/]*$/, file)
  return address.toString()
}

describe('reading an image or a file', () => {
  it.each(locales.flatMap((locale) => entriesOf('album', locale).map(({ id }) => [locale, id] as const)))('reads album %s %i with every image and file as its field shows it, to nobody', async (locale, id) => {
    const entry = entriesOf('album', locale).find((candidate) => candidate.id === id)!
    expect(await album(id, locale)).toEqual(payloadOf('album', entry, locale))
  })

  it('shows an internal image only to a token that sees the type\'s internal fields', async () => {
    const entry = entriesOf('album').find(({ id }) => id === 1)!
    const read = await album(1, defaultLocale, admin)
    expect(read).toEqual(payloadOf('album', entry, defaultLocale, true))
    expect(read.proof).toEqual(imagePayload(flipped, typeNamed('album').fields.find(({ name }) => name === 'proof')!.sizes!, defaultLocale))
    expect('proof' in await album(1)).toBe(false)
    expect('proof' in await album(1, defaultLocale, bearer(secretOf('viewer')))).toBe(false)
  })

  it('names every size the field declares and each half and quarter at least 150 wide, each in both formats', async () => {
    const image = (await album(1)).cover as unknown as Image
    expect(Object.keys(image.sizes).sort()).toEqual(['huge', 'huge@0.25', 'huge@0.5', 'square', 'wide', 'wide@0.5'])
    for (const copy of Object.values(image.sizes)) {
      expect(Object.keys(copy).sort()).toEqual(['avif', 'height', 'src', 'webp', 'width'])
      expect(copy.src).toBe(copy.webp)
    }
  })

  it('crops to a size\'s shape around the focal point, scales to a width alone, and enlarges nothing', async () => {
    const { sizes } = (await album(1)).cover as unknown as Image
    expect(Object.fromEntries(Object.entries(sizes).map(([name, { width, height }]) => [name, [width, height]]))).toEqual({
      square: [120, 120],
      wide: [300, 150],
      'wide@0.5': [150, 75],
      huge: [320, 107],
      'huge@0.5': [320, 107],
      'huge@0.25': [300, 100],
    })
  })

  it('reads an image upright, as its EXIF orientation says', async () => {
    const { sizes } = (await album(5, otherLocale)).cover as unknown as Image
    expect([sizes.wide!.width, sizes.wide!.height]).toEqual(UPRIGHT[portrait.file])
  })

  it('reads alt text, a title and a description in the locale read, an empty alt text as decorative and a title not given as null', async () => {
    expect(((await album(1)).cover as unknown as Image).alt).toBe('Grey beside noise')
    expect(((await album(1, otherLocale)).cover as unknown as Image).alt).toBe('Grijs naast ruis')
    expect(((await album(6)).cover as unknown as Image).alt).toBe('')
    expect((await album(1)).leaflet).toMatchObject({ title: 'Brochure', description: 'What we do' })
    expect((await album(1, otherLocale)).leaflet).toMatchObject({ title: null, description: 'Wat we doen' })
  })

  it('reads a localized image per locale', async () => {
    expect(((await album(1)).backdrop as unknown as Image).id).toBe(portrait.id)
    expect(((await album(1, otherLocale)).backdrop as unknown as Image).id).toBe(flipped.id)
  })

  it.each([
    ['in the trash', 3, { cover: trashed.id, backdrop: trashed.id, leaflet: prices.id }],
    ['the library never held', 4, { cover: 999, backdrop: 997, leaflet: 998 }],
  ])('reads media %s as its id alone, to every caller', async (_name, id, ids) => {
    for (const headers of [{}, admin]) expect(await album(id, defaultLocale, headers)).toMatchObject(ids)
  })

  it('reads an internal image in the trash as its id alone', async () => {
    expect((await album(3, defaultLocale, admin)).proof).toBe(trashed.id)
  })

  it.each(['0', '1', '3'])('reads images whole at depth %s: they are no relation', async (depth) => {
    const answer = await get(`/entries/album/1?depth=${depth}`, admin)
    expectJson(answer, 200)
    expect(answer.body).toEqual(payloadOf('album', entriesOf('album').find(({ id }) => id === 1)!, defaultLocale, true))
  })

  it('gives a token a restricted image or file with signed addresses only, and a public one with none', async () => {
    const open = await album(1)
    const closed = await album(2, defaultLocale, viewer)
    for (const [, , url] of addressesOf(open.cover as unknown as Image)) expect(new URL(url).search).toBe('')
    expect(new URL((open.leaflet as unknown as File).url).search).toBe('')
    for (const [, , url] of addressesOf(closed.cover as unknown as Image)) expect(new URL(url).searchParams.has('signature')).toBe(true)
    expect(new URL((closed.leaflet as unknown as File).url).searchParams.has('signature')).toBe(true)
  })

  it('serves every public file from one route and every signed one from another', async () => {
    const routeOf = (url: string) => { const address = new URL(url); return `${address.origin}${address.pathname.replace(/[^/]*$/, '')}` }
    const open = [...addressesOf((await album(1)).cover as unknown as Image).map(([, , url]) => url), ((await album(1)).leaflet as unknown as File).url]
    const closed = [...addressesOf((await album(2, defaultLocale, viewer)).cover as unknown as Image).map(([, , url]) => url), ((await album(2, defaultLocale, viewer)).leaflet as unknown as File).url]
    expect(new Set(open.map(routeOf)).size).toBe(1)
    expect(new Set(closed.map(routeOf)).size).toBe(1)
    expect(routeOf(open[0]!)).not.toBe(routeOf(closed[0]!))
  })
})

describe('a restricted image or file, to a caller without a token', () => {
  const nobodyRead = async (path: string) => {
    const answer = await get(path)
    expectJson(answer, 200)
    return answer.body as Payload
  }

  it.each(['0', '1'])('is its id alone in an entry read at depth %s, in every locale, and whole to a token', async (depth) => {
    expect(await nobodyRead(`/entries/album/2?depth=${depth}&locale=${defaultLocale}`)).toMatchObject({ cover: restricted.id, leaflet: minutes.id })
    expect(await nobodyRead(`/entries/album/2?depth=${depth}&locale=${otherLocale}`)).toMatchObject({ cover: restricted.id, backdrop: restricted.id, leaflet: minutes.id })
    const answer = await get(`/entries/album/2?depth=${depth}&locale=${otherLocale}`, viewer)
    expectJson(answer, 200)
    expect(answer.body).toMatchObject({
      cover: imagePayload(restricted, cover.sizes!, otherLocale),
      backdrop: imagePayload(restricted, thumb, otherLocale),
      leaflet: filePayload(minutes, otherLocale),
    })
  })

  it('is its id alone in a listing, and whole to a token', async () => {
    const where = `?where=${encodeURIComponent(JSON.stringify({ cover: restricted.id }))}`
    const listed = (await nobodyRead(`/entries/album${where}`)) as unknown as { data: Payload[] }
    expect(listed.data.map(({ cover, leaflet }) => [cover, leaflet])).toEqual([[restricted.id, minutes.id]])
    const answer = await listing('album', where, viewer)
    expectJson(answer, 200)
    expect((answer.body as { data: Payload[] }).data[0]).toMatchObject({ cover: imagePayload(restricted, cover.sizes!, defaultLocale), leaflet: filePayload(minutes, defaultLocale) })
  })

  it('is its id alone in an entry embedded by a relation, and whole to a token', async () => {
    const { id } = await created('gallery', { title: 'Embedding', photo: restricted.id, attachment: minutes.id, album: 2 })
    const read = await nobodyRead(`/entries/gallery/${id}?depth=1`)
    expect(read).toMatchObject({ photo: restricted.id, attachment: minutes.id, album: { id: 2, cover: restricted.id, leaflet: minutes.id } })
    const listed = (await nobodyRead(`/entries/gallery?where=${encodeURIComponent(JSON.stringify({ album: 2 }))}`)) as unknown as { data: Payload[] }
    expect(listed.data.find((entry) => entry.id === id)).toMatchObject({ photo: restricted.id, album: { cover: restricted.id, leaflet: minutes.id } })
    const answer = await get(`/entries/gallery/${id}?depth=1`, viewer)
    expectJson(answer, 200)
    expect(answer.body).toMatchObject({
      photo: imagePayload(restricted, thumb, defaultLocale),
      album: { id: 2, cover: imagePayload(restricted, cover.sizes!, defaultLocale), leaflet: filePayload(minutes, defaultLocale) },
    })
  })

  it('leaves a public image and file whole beside it', async () => {
    const { id } = await created('gallery', { title: 'Beside', photo: split.id, attachment: brochure.id, album: 2 })
    expect(await nobodyRead(`/entries/gallery/${id}`)).toMatchObject({ photo: imagePayload(split, thumb, defaultLocale), attachment: filePayload(brochure, defaultLocale), album: { cover: restricted.id } })
  })

  it('leaves the signed address a token was given working with no token', async () => {
    const url = (((await album(2, defaultLocale, viewer)).leaflet) as unknown as File).url
    expect((await fetch(url)).status).toBe(200)
  })
})

describe('the copies served', () => {
  const images = async () => [
    ['public', (await album(1)).cover as unknown as Image],
    ['public, decorative', (await album(6)).cover as unknown as Image],
    ['turned upright', (await album(5, otherLocale)).cover as unknown as Image],
    ['restricted, by a signed address', (await album(2, defaultLocale, viewer)).cover as unknown as Image],
  ] as const

  it('serves every copy a payload names in its format, at the width and height the payload gives, with no metadata', async () => {
    for (const [, image] of await images()) {
      for (const [name, format, url, copy] of addressesOf(image)) {
        const { response, bytes } = await fetchBytes(url)
        expect(response.status, `${name} ${format}`).toBe(200)
        expect(mediaType(response.headers.get('content-type'))).toBe(FORMATS[format])
        expect(decode(bytes), `${name} ${format}`).toEqual({ format, width: copy.width, height: copy.height })
        expect(metadataIn(bytes), `${name} ${format}`).toEqual([])
      }
    }
  })

  /* split.png is flat grey on its left half and noise on its right, split-flipped.png the other way
     about, both with the focal point at the left edge. Cut around it, one copy is flat and the other
     noise, which no encoder writes in the same few bytes; scaled whole, both hold as much noise. */
  it('cuts a cropped copy from around the focal point', async () => {
    const left = (await album(1)).cover as unknown as Image
    const right = (await album(6)).cover as unknown as Image
    for (const format of ['webp', 'avif'] as const) {
      const length = async (image: Image, size: string) => (await fetchBytes(image.sizes[size]![format])).bytes.length
      expect(await length(left, 'square') * 3, format).toBeLessThan(await length(right, 'square'))
      const [wholeLeft, wholeRight] = [await length(left, 'wide'), await length(right, 'wide')]
      expect(Math.max(wholeLeft, wholeRight) / Math.min(wholeLeft, wholeRight), format).toBeLessThan(1.5)
    }
  })

  it('names each copy after the original\'s hash, its size and, where it crops, the focal point', async () => {
    const image = (await album(1)).cover as unknown as Image
    const hash = hashOf(split)
    for (const [name, size] of Object.entries(cover.sizes!).flatMap(([declared, value]) => copiesOf(declared, value))) {
      for (const format of ['avif', 'webp'] as const) {
        expect(new URL(image.sizes[name]![format]).pathname.split('/').pop()).toBe(copyName(hash, size, focalOf(split), format))
      }
    }
  })

  it('caches a public copy for good, by a tag a revalidation answers 304 to', async () => {
    const url = ((await album(1)).cover as unknown as Image).sizes.wide!.webp
    const { response } = await fetchBytes(url)
    expect(directives(response.headers.get('cache-control'))).toEqual(['immutable', 'max-age=31536000', 'public'])
    expect(response.headers.get('x-content-type-options')).toBe('nosniff')
    expect(directives(response.headers.get('content-security-policy')?.replaceAll(';', ',') ?? '')).toEqual(["default-src 'none'", 'sandbox'])
    expect(response.headers.get('content-disposition')).toBe('inline')
    const tag = response.headers.get('etag')
    expect(tag).toMatch(/^(W\/)?"[^"]+"$/)
    const again = await fetch(url, { headers: { 'If-None-Match': tag! } })
    expect(again.status).toBe(304)
    expect((await again.arrayBuffer()).byteLength).toBe(0)
  })

  it('caches a restricted copy nowhere', async () => {
    const { response } = await fetchBytes(((await album(2, defaultLocale, viewer)).cover as unknown as Image).sizes.wide!.webp)
    expect(response.status).toBe(200)
    expect(directives(response.headers.get('cache-control'))).toEqual(['no-store', 'private'])
    expect(response.headers.get('etag')).toBeNull()
    expect(response.headers.get('x-content-type-options')).toBe('nosniff')
    expect(response.headers.get('content-disposition')).toBe('inline')
  })

  it('names no file in any copy\'s Content-Disposition: inline alone', async () => {
    for (const [, image] of await images()) {
      for (const [name, format, url] of addressesOf(image)) {
        expect((await fetch(url)).headers.get('content-disposition'), `${name} ${format}`).toBe('inline')
      }
    }
  })
})

describe('the documents served', () => {
  it('serves a public document as it was uploaded, to download, under its name', async () => {
    const { response, bytes } = await fetchBytes(((await album(1)).leaflet as unknown as File).url)
    expect(response.status).toBe(200)
    expect(bytes.equals(fixtureBytes(brochure))).toBe(true)
    expect(mediaType(response.headers.get('content-type'))).toBe('application/pdf')
    expect(response.headers.get('content-disposition')).toMatch(/^attachment\b/i)
    expect(response.headers.get('content-disposition')).toMatch(/filename\*=utf-8''Broch%C3%BCre%202026\.pdf/i)
    expect(directives(response.headers.get('cache-control'))).toEqual(['immutable', 'max-age=31536000', 'public'])
    expect(response.headers.get('x-content-type-options')).toBe('nosniff')
    expect(directives(response.headers.get('content-security-policy')?.replaceAll(';', ',') ?? '')).toEqual(["default-src 'none'", 'sandbox'])
  })

  it('serves a restricted document by its signed address alone, cached nowhere', async () => {
    const url = ((await album(2, defaultLocale, viewer)).leaflet as unknown as File).url
    const { response, bytes } = await fetchBytes(url)
    expect(response.status).toBe(200)
    expect(bytes.equals(fixtureBytes(minutes))).toBe(true)
    expect(mediaType(response.headers.get('content-type'))).toBe('text/plain')
    expect(response.headers.get('content-disposition')).toMatch(/^attachment\b/i)
    expect(directives(response.headers.get('cache-control'))).toEqual(['no-store', 'private'])
  })
})

describe('what is never served', () => {
  /* What the route answers a well-formed name it serves nothing for; every refusal below must be it. */
  const nothingAt = async (route: string) => {
    const answer = await fetchBytes(beside(route, `${'a'.repeat(64)}-300.webp`))
    expect(answer.response.status).toBe(404)
    expect(directives(answer.response.headers.get('cache-control'))).toContain('no-store')
    return { type: answer.response.headers.get('content-type'), body: answer.bytes.toString('latin1') }
  }

  const expectNothing = async (url: string, nothing: { type: string | null; body: string }, headers: Record<string, string> = {}) => {
    const { response, bytes } = await fetchBytes(url, headers)
    expect(response.status, url).toBe(404)
    expect({ type: response.headers.get('content-type'), body: bytes.toString('latin1') }, url).toEqual(nothing)
  }

  const publicRoute = async () => ((await album(1)).cover as unknown as Image).sizes.wide!.webp

  it.each([split, flipped, portrait, restricted, trashed])('never serves the original of $file, under any image extension', async (item) => {
    const route = await publicRoute()
    const nothing = await nothingAt(route)
    for (const extension of ['png', 'jpg', 'jpeg', 'gif', 'webp', 'avif']) await expectNothing(beside(route, `${hashOf(item)}.${extension}`), nothing)
  })

  it('serves no copy of a restricted image or a restricted document at the public route, a token or not', async () => {
    const route = await publicRoute()
    const nothing = await nothingAt(route)
    const closed = await album(2, defaultLocale, viewer)
    for (const [, , url] of addressesOf(closed.cover as unknown as Image)) {
      await expectNothing(beside(route, new URL(url).pathname.split('/').pop()!), nothing)
      await expectNothing(beside(route, new URL(url).pathname.split('/').pop()!), nothing, admin)
    }
    await expectNothing(beside(route, documentName(minutes)), nothing, admin)
  })

  it('serves nothing of an image or a document in the trash', async () => {
    const route = await publicRoute()
    const nothing = await nothingAt(route)
    for (const [, size] of Object.entries(cover.sizes!).flatMap(([declared, value]) => copiesOf(declared, value))) {
      for (const format of ['avif', 'webp'] as const) await expectNothing(beside(route, copyName(hashOf(trashed), size, focalOf(trashed), format)), nothing)
    }
    await expectNothing(beside(route, documentName(prices)), nothing)
  })

  it('serves no copy in a format or at a size nothing wrote, and a document under no other name', async () => {
    const route = await publicRoute()
    const nothing = await nothingAt(route)
    const hash = hashOf(split)
    for (const file of [`${hash}-300.png`, `${hash}-300.jpg`, `${hash}-301.webp`, `${hash}-120x120-50-50.webp`, `${hashOf(brochure)}.txt`, `${hashOf(brochure)}-300.webp`]) {
      await expectNothing(beside(route, file), nothing)
    }
  })

  it.each([
    ['an upper-case hash', (hash: string) => `${hash.toUpperCase()}-300.webp`],
    ['a short hash', (hash: string) => `${hash.slice(1)}-300.webp`],
    ['a long hash', (hash: string) => `${hash}0-300.webp`],
    ['a double extension', (hash: string) => `${hash}-300.webp.php`],
    ['a path segment before it', (hash: string) => `x/${hash}-300.webp`],
    ['a dot segment', (hash: string) => `../${hash}-300.webp`],
    ['an encoded dot segment', (hash: string) => `%2e%2e/${hash}-300.webp`],
    ['an encoded slash', (hash: string) => `..%2f..%2f${hash}-300.webp`],
    ['a backslash', (hash: string) => `..%5c${hash}-300.webp`],
    ['a NUL', (hash: string) => `${hash}-300.webp%00.png`],
    ['a path out of the media', () => '..%2f..%2f..%2fcomposer.json'],
    ['a path out of the media, unencoded', () => '../../../composer.json'],
    ['the storage root', () => '.gitignore'],
  ])('serves nothing for a name with %s', async (_name, file) => {
    const route = await publicRoute()
    const { pathname } = new URL(route)
    const answer = await rawGet(route, pathname.replace(/[^/]*$/, file(hashOf(split))))
    expect(answer.status).toBe(404)
  })
})

describe('signed addresses', () => {
  const signed = async () => ((await album(2, defaultLocale, viewer)).cover as unknown as Image).sizes.wide!.webp
  const status = async (url: string) => (await fetch(url)).status

  it('expire an hour after the read that gave them, by expires in the query', async () => {
    const before = Math.floor(Date.now() / 1000)
    const expires = Number(new URL(await signed()).searchParams.get('expires'))
    const after = Math.ceil(Date.now() / 1000)
    expect(expires).toBeGreaterThanOrEqual(before + 3600 - 5)
    expect(expires).toBeLessThanOrEqual(after + 3600 + 5)
  })

  it('are refused with 403 once anything in them is changed', async () => {
    const url = new URL(await signed())
    const signature = url.searchParams.get('signature')!
    const changed = (change: (address: URL) => void) => { const address = new URL(url); change(address); return address.toString() }
    expect(await status(url.toString())).toBe(200)
    expect(await status(changed((address) => address.searchParams.set('signature', signature.slice(0, -1) + (signature.endsWith('0') ? '1' : '0'))))).toBe(403)
    expect(await status(changed((address) => address.searchParams.set('expires', String(Number(address.searchParams.get('expires')) + 1))))).toBe(403)
    expect(await status(changed((address) => address.searchParams.delete('signature')))).toBe(403)
    expect(await status(changed((address) => address.searchParams.delete('expires')))).toBe(403)
    expect(await status(changed((address) => { address.search = '' }))).toBe(403)
  })

  it('sign one file: another\'s name under the same query is refused with 403', async () => {
    const image = new URL(await signed())
    const document = new URL(((await album(2, defaultLocale, viewer)).leaflet as unknown as File).url)
    expect(await status(`${image.origin}${image.pathname}${document.search}`)).toBe(403)
    expect(await status(`${image.origin}${image.pathname.replace(/[^/]*$/, `${hashOf(restricted)}.png`)}${image.search}`)).toBe(403)
  })

  it('serve nothing at the public route, signature or not', async () => {
    const route = ((await album(1)).cover as unknown as Image).sizes.wide!.webp
    const address = new URL(await signed())
    expect(await status(`${beside(route, address.pathname.split('/').pop()!)}${address.search}`)).toBe(404)
  })

})

const galleryRead = async (id: number, locale = defaultLocale) => {
  const answer = await get(`/entries/gallery/${id}?locale=${locale}`, admin)
  expectJson(answer, 200)
  return answer.body as Payload
}

const createGallery = (data: Record<string, unknown>, locale = defaultLocale) => post('/entries/gallery', JSON.stringify({ data, locale }), admin)
const patchGallery = (id: number, data: Record<string, unknown>, locale?: string) => send('PATCH', `/entries/gallery/${id}`, JSON.stringify(locale === undefined ? { data } : { data, locale }), admin)

describe('writing an image or a file', () => {
  it('takes an image and a file by id and answers them as a read shows them', async () => {
    const answer = await createGallery({ title: 'One', photo: split.id, snap: portrait.id, paper: brochure.id, attachment: minutes.id })
    expectJson(answer, 201)
    const body = answer.body as Payload
    expect(body).toMatchObject({
      photo: imagePayload(split, thumb, defaultLocale),
      snap: imagePayload(portrait, thumb, defaultLocale),
      paper: filePayload(brochure, defaultLocale),
      attachment: filePayload(minutes, defaultLocale),
    })
    expect(withoutSignatures(await galleryRead(body.id as number))).toEqual(withoutSignatures(body))
  })

  it('takes a restricted image, whose addresses it signs', async () => {
    const body = await created('gallery', { title: 'Closed', photo: restricted.id })
    expect(body.photo).toEqual(imagePayload(restricted, thumb, defaultLocale))
  })

  it.each([['5.0', `${split.id}.0`], ['5e0', `${split.id}e0`]])('takes an id written %s as that id', async (_name, text) => {
    const answer = await post('/entries/gallery', `{"data":${jsonOf({ title: 'Written', photo: written(text) })}}`, admin)
    expectJson(answer, 201)
    expect(((answer.body as Payload).photo as unknown as Image).id).toBe(split.id)
  })

  it('stores null for an optional image or file left out, null or blank', async () => {
    const body = await created('gallery', { title: 'Bare', photo: split.id, snap: null, paper: '  ' })
    expect(body).toMatchObject({ snap: null, paper: null, attachment: null })
  })

  it.each([
    ['a document in an image field', { photo: brochure.id }, ['photo']],
    ['an image in the trash', { photo: trashed.id }, ['photo']],
    ['an id the library never held', { photo: 999 }, ['photo']],
    ['the largest id there is, which nothing has', { photo: written('9223372036854775807') }, ['photo']],
    ['the id 0', { photo: 0 }, ['photo']],
    ['a negative id', { photo: -1 }, ['photo']],
    ['a fraction', { photo: 11.5 }, ['photo']],
    ['true', { photo: true }, ['photo']],
    ['a list', { photo: [split.id] }, ['photo']],
    ['an object', { photo: { id: split.id } }, ['photo']],
    ['a word', { photo: split.id, snap: 'split' }, ['snap']],
    ['a required image left out', {}, ['photo']],
    ['a required image null', { photo: null }, ['photo']],
    ['a required image blank', { photo: ' ' }, ['photo']],
    ['an image in a file field', { photo: split.id, attachment: portrait.id }, ['attachment']],
    ['a document of an extension the field does not take', { photo: split.id, paper: minutes.id }, ['paper']],
    ['an image in a file field taking PDFs', { photo: split.id, paper: split.id }, ['paper']],
    ['a document in the trash', { photo: split.id, attachment: prices.id }, ['attachment']],
    ['two faults', { photo: brochure.id, attachment: split.id }, ['photo', 'attachment']],
  ])('refuses %s with 422, keyed by the field, and writes nothing', async (_name, data, fields) => {
    const before = (await listing('gallery', '?perPage=1', admin)).body as { meta: { total: number } }
    expectInvalid(await post('/entries/gallery', `{"data":${jsonOf({ title: 'Refused', ...data })}}`, admin), fields)
    expect(((await listing('gallery', '?perPage=1', admin)).body as { meta: { total: number } }).meta.total).toBe(before.meta.total)
  })

  it('changes an image on an update, keeps one left out and clears an optional one given null', async () => {
    const { id } = await created('gallery', { title: 'Change', photo: split.id, snap: portrait.id, paper: brochure.id })
    const answer = await patchGallery(id as number, { photo: flipped.id, paper: null })
    expectJson(answer, 200)
    expect(answer.body).toMatchObject({ photo: imagePayload(flipped, thumb, defaultLocale), snap: imagePayload(portrait, thumb, defaultLocale), paper: null })
  })

  it('holds a localized image per locale, a translation added without it null', async () => {
    const { id } = await created('gallery', { title: 'Both', photo: split.id, snap: portrait.id })
    const added = await patchGallery(id as number, { title: 'Beide' }, otherLocale)
    expectJson(added, 200)
    expect((added.body as Payload).snap).toBeNull()
    expect((await patchGallery(id as number, { snap: flipped.id }, otherLocale)).status).toBe(200)
    expect(((await galleryRead(id as number)).snap as unknown as Image).id).toBe(portrait.id)
    expect(((await galleryRead(id as number, otherLocale)).snap as unknown as Image).id).toBe(flipped.id)
    expect(((await galleryRead(id as number, otherLocale)).photo as unknown as Image).id).toBe(split.id)
  })

  it('refuses an update naming what is not there, changing nothing', async () => {
    const { id } = await created('gallery', { title: 'Kept', photo: split.id })
    const before = await readings('gallery', id as number)
    expectInvalid(await patchGallery(id as number, { photo: trashed.id, attachment: split.id }), ['photo', 'attachment'])
    expect(await readings('gallery', id as number)).toEqual(before)
  })

  it('needs no capability of the media library: a token holding none writes any image, a restricted one too', async () => {
    const answer = await post('/entries/gallery', JSON.stringify({ data: { title: 'No media rights', photo: restricted.id, attachment: minutes.id } }), bearer(secretOf('admin_galleries')))
    expectJson(answer, 201)
    expect(answer.body).toMatchObject({ photo: imagePayload(restricted, thumb, defaultLocale), attachment: filePayload(minutes, defaultLocale) })
  })
})

describe('an image or a file already held', () => {
  const draft = (entry: number, data: Record<string, unknown>, locale?: string) =>
    post('/drafts', JSON.stringify({ type: 'album', entry, data, ...(locale === undefined ? {} : { locale }) }), admin)

  it('is not checked again: given back as held, an image or file in the trash is taken (a draft equal to what is live, so none)', async () => {
    const answer = await draft(3, { cover: trashed.id, proof: trashed.id, leaflet: prices.id })
    expect(answer.status).toBe(204)
    expect((await draft(3, { backdrop: trashed.id }, defaultLocale)).status).toBe(204)
  })

  it('is checked where the field does not hold it, as anywhere else', async () => {
    expectInvalid(await draft(1, { cover: trashed.id, leaflet: prices.id }), ['cover', 'leaflet'])
    expectInvalid(await draft(3, { backdrop: prices.id }, defaultLocale), ['backdrop'])
  })
})

describe('where on an image or a file', () => {
  const ids = async (where: Json, locale = defaultLocale) => {
    const answer = await listing('album', `?locale=${locale}&where=${encodeURIComponent(JSON.stringify(where))}`)
    expectJson(answer, 200)
    return (answer.body as { data: Payload[] }).data.map(({ id }) => id)
  }

  it.each([
    ['an image by its id', { cover: split.id }, [1]],
    ['the id of an image in the trash', { cover: trashed.id }, [3]],
    ['an id the library never held', { cover: 999 }, [4]],
    ['any of several', { cover: { in: [split.id, restricted.id] } }, [1, 2]],
    ['none of several', { cover: { not_in: [split.id, restricted.id] } }, [3, 4, 6]],
    ['another image', { cover: { '!=': split.id } }, [2, 3, 4, 6]],
    ['a file by its id', { leaflet: brochure.id }, [1]],
    ['no file', { leaflet: null }, [6]],
    ['some file', { leaflet: { '!=': null } }, [1, 2, 3, 4]],
  ])('finds %s', async (_name, where, expected) => {
    expect(await ids(where)).toEqual(expected)
  })

  it('compares a localized image in the locale read', async () => {
    expect(await ids({ backdrop: portrait.id })).toEqual([1])
    expect(await ids({ backdrop: flipped.id }, otherLocale)).toEqual([1])
    expect(await ids({ backdrop: null }, otherLocale)).toEqual([5, 6])
  })

  it('takes no list where one id goes', async () => {
    expectRefusal(await listing('album', `?where=${encodeURIComponent(JSON.stringify({ cover: [split.id] }))}`), 422)
  })
})

/* Needs a fresh seed: `emblem` is written here first. */
describe('a global holding an image and a file (needs a fresh seed)', () => {
  const put = (data: Record<string, unknown>, locale?: string) => send('PUT', '/globals/emblem', JSON.stringify(locale === undefined ? { data } : { data, locale }), admin)

  it('writes and reads them as an entry does', async () => {
    expectRefusal(await get('/globals/emblem'), 404)
    const answer = await put({ logo: flipped.id, sheet: minutes.id }, defaultLocale)
    expectJson(answer, 200)
    expect(answer.body).toMatchObject({ logo: imagePayload(flipped, thumb, defaultLocale), sheet: filePayload(minutes, defaultLocale) })
    const read = await get('/globals/emblem', viewer)
    expectJson(read, 200)
    expect(read.body).toEqual(expect.objectContaining({ logo: imagePayload(flipped, thumb, defaultLocale), sheet: filePayload(minutes, defaultLocale) }))
    const nobody = await get('/globals/emblem')
    expectJson(nobody, 200)
    expect(nobody.body).toEqual(expect.objectContaining({ logo: imagePayload(flipped, thumb, defaultLocale), sheet: minutes.id }))
  })

  it.each([
    ['an image in the trash', { logo: trashed.id }, ['logo']],
    ['an image in a file field', { sheet: portrait.id }, ['sheet']],
    ['a document in an image field', { logo: brochure.id }, ['logo']],
  ])('refuses %s with 422', async (_name, data, fields) => {
    expectInvalid(await put(data), fields)
  })
})

describe('a draft holding an image', () => {
  it('reads it as a write would answer it, and publishes it', async () => {
    const saved = await post('/drafts', JSON.stringify({ type: 'gallery', data: { title: 'Drafted', photo: portrait.id, attachment: brochure.id } }), admin)
    expectJson(saved, 200)
    const draft = saved.body as { id: number; entry: Payload }
    expect(draft.entry).toMatchObject({ photo: imagePayload(portrait, thumb, defaultLocale), attachment: filePayload(brochure, defaultLocale) })
    const published = await post(`/drafts/${draft.id}/publish`, '', admin)
    expectJson(published, 200)
    expect(published.body).toMatchObject({ photo: imagePayload(portrait, thumb, defaultLocale), attachment: filePayload(brochure, defaultLocale) })
  })

  it('is refused one in the trash, as an update is', async () => {
    expectInvalid(await post('/drafts', JSON.stringify({ type: 'gallery', data: { title: 'Drafted', photo: trashed.id } }), admin), ['photo'])
  })
})

it('has a fixture whose every image the suite knows the upright size of', () => {
  expect(Object.keys(UPRIGHT).sort()).toEqual(media.filter(({ alt }) => alt !== undefined).map(({ file }) => file).sort())
})
