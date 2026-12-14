import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { request } from 'node:http'
import { expect } from 'vitest'

/* What the suite knows of media without asking the app: the copies a size makes, their names and
   dimensions, as content-model.md, "Media", works them out; and the dimensions and format of served
   bytes, read from their headers with no image library. */

export type DeclaredSize = [number] | [number, number]

export interface SeedMedia {
  id: number
  file: string
  name: string
  visibility: 'public' | 'restricted'
  trashed: boolean
  focal?: [number, number]
  alt?: Record<string, string>
  title?: Record<string, string>
  description?: Record<string, string>
}

/* Every format a copy is written in, by the key a payload names it with: `src` is the WebP. */
export const FORMATS = { avif: 'image/avif', webp: 'image/webp' } as const
export type Format = keyof typeof FORMATS

/* The fixture originals the right way up, a JPEG's EXIF orientation applied: portrait.jpg is stored
   300 by 200 and turned a quarter. Written out, so an app's reading of them is checked, not restated. */
export const UPRIGHT: Record<string, [number, number]> = {
  'media/split.png': [320, 160],
  'media/split-flipped.png': [320, 160],
  'media/portrait.jpg': [200, 300],
  'media/restricted.png': [200, 100],
  'media/trashed.png': [100, 100],
}

/* The kinds of document the library holds: the type each is stored and served as. */
export const DOCUMENT_TYPES: Record<string, string> = {
  pdf: 'application/pdf',
  doc: 'application/msword',
  docx: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
  xls: 'application/vnd.ms-excel',
  xlsx: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
  ppt: 'application/vnd.ms-powerpoint',
  pptx: 'application/vnd.openxmlformats-officedocument.presentationml.presentation',
  odt: 'application/vnd.oasis.opendocument.text',
  ods: 'application/vnd.oasis.opendocument.spreadsheet',
  odp: 'application/vnd.oasis.opendocument.presentation',
  txt: 'text/plain',
  csv: 'text/csv',
  zip: 'application/zip',
}

export const fixtureBytes = (item: SeedMedia): Buffer => readFileSync(new URL(`../fixtures/${item.file}`, import.meta.url))
export const hashOf = (item: SeedMedia): string => createHash('sha256').update(fixtureBytes(item)).digest('hex')
export const extensionOf = (path: string): string => path.slice(path.lastIndexOf('.') + 1).toLowerCase()
export const isImage = (item: SeedMedia): boolean => item.file in UPRIGHT

const DEFAULT_FOCAL: [number, number] = [50, 50]
export const focalOf = (item: SeedMedia): [number, number] => item.focal ?? DEFAULT_FOCAL

/* PHP's round(): half away from zero. */
const round = (value: number): number => Math.sign(value) * Math.round(Math.abs(value))

export interface Size { width: number; height: number | null }

const sizeOf = ([width, height]: DeclaredSize): Size => ({ width, height: height ?? null })

/* A size and its half and quarter, none narrower than 150 pixels, by the name a payload gives each. */
export const copiesOf = (name: string, declared: DeclaredSize): [string, Size][] => {
  const size = sizeOf(declared)
  const copies: [string, Size][] = [[name, size]]
  for (const [fraction, divisor] of [['0.5', 2], ['0.25', 4]] as const) {
    const width = Math.trunc(size.width / divisor)
    if (width < 150) break
    copies.push([`${name}@${fraction}`, { width, height: size.height === null ? null : Math.max(1, Math.trunc(size.height / divisor)) }])
  }
  return copies
}

/* The part of an upright original a size is cut from: x, y, width, height. */
export const regionOf = (size: Size, [width, height]: [number, number], [focalX, focalY]: [number, number]): [number, number, number, number] => {
  if (size.height === null) return [0, 0, width, height]
  const [cutWidth, cutHeight] = width * size.height > height * size.width
    ? [Math.max(1, Math.min(width, round(height * size.width / size.height))), height]
    : [width, Math.max(1, Math.min(height, round(width * size.height / size.width)))]
  const around = (length: number, cut: number, percent: number) => Math.max(0, Math.min(length - cut, round(length * percent / 100 - cut / 2)))
  return [around(width, cutWidth, focalX), around(height, cutHeight, focalY), cutWidth, cutHeight]
}

/* The width and height a copy is written at: never enlarged. */
export const outputOf = (size: Size, original: [number, number], focal: [number, number]): [number, number] => {
  const [, , cutWidth, cutHeight] = regionOf(size, original, focal)
  if (cutWidth <= size.width && cutHeight <= (size.height ?? cutHeight)) return [cutWidth, cutHeight]
  return size.height === null ? [size.width, Math.max(1, round(cutHeight * size.width / cutWidth))] : [size.width, size.height]
}

export const copyName = (hash: string, size: Size, focal: [number, number], format: Format): string =>
  `${hash}-${size.width}${size.height === null ? '' : `x${size.height}-${focal[0]}-${focal[1]}`}.${format}`

export const documentName = (item: SeedMedia): string => `${hashOf(item)}.${extensionOf(item.file)}`

/* An address the app serves `file` at: anything on its host, ending in the name. A restricted file's
   is signed, with its expiry and signature in the query. */
const escaped = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
export const mediaUrl = (file: string, restricted: boolean) => expect.stringMatching(restricted
  ? new RegExp(`^https?://[^/?#]+/(?:[^?#]*/)?${escaped(file)}\\?(?=(?:.*&)?expires=\\d+(?:&|$))(?=(?:.*&)?signature=[^&]+(?:&|$))[^#]*$`)
  : new RegExp(`^https?://[^/?#]+/(?:[^?#]*/)?${escaped(file)}$`))

/* An image as a field declaring `sizes` reads it in `locale`. */
export const imagePayload = (item: SeedMedia, sizes: Record<string, DeclaredSize>, locale: string) => {
  const hash = hashOf(item)
  const focal = focalOf(item)
  const restricted = item.visibility === 'restricted'
  const copies = Object.entries(sizes).flatMap(([name, declared]) => copiesOf(name, declared))
  return {
    id: item.id,
    alt: item.alt?.[locale] ?? null,
    focal,
    sizes: Object.fromEntries(copies.map(([name, size]) => {
      const [width, height] = outputOf(size, UPRIGHT[item.file]!, focal)
      const url = (format: Format) => mediaUrl(copyName(hash, size, focal, format), restricted)
      return [name, { src: url('webp'), avif: url('avif'), webp: url('webp'), width, height }]
    })),
  }
}

export const filePayload = (item: SeedMedia, locale: string) => ({
  id: item.id,
  name: item.name,
  type: DOCUMENT_TYPES[extensionOf(item.file)]!,
  bytes: fixtureBytes(item).length,
  title: item.title?.[locale] ?? null,
  description: item.description?.[locale] ?? null,
  visibility: item.visibility,
  url: mediaUrl(documentName(item), item.visibility === 'restricted'),
})

/* A signed address minus what changes with every read: its expiry and signature. */
export const withoutSignatures = <T>(value: T): T => JSON.parse(JSON.stringify(value).replace(/\?expires=\d+&signature=[0-9A-Za-z_-]+/g, '?signed'))

/* A request sent byte for byte, path included: fetch() would resolve `..` and `%2e%2e` before sending. */
export const rawGet = (url: string, path: string): Promise<{ status: number; headers: Record<string, string | string[] | undefined>; body: Buffer }> =>
  new Promise((resolve, reject) => {
    const { hostname, port } = new URL(url)
    const sent = request({ hostname, port, path, method: 'GET', headers: { Accept: '*/*' } }, (answer) => {
      const chunks: Buffer[] = []
      answer.on('data', (chunk: Buffer) => chunks.push(chunk))
      answer.on('end', () => resolve({ status: answer.statusCode ?? 0, headers: answer.headers, body: Buffer.concat(chunks) }))
    })
    sent.on('error', reject)
    sent.end()
  })

/* The format and pixel dimensions of a WebP or AVIF file, from its headers. */
export const decode = (bytes: Buffer): { format: Format; width: number; height: number } => {
  if (bytes.toString('latin1', 0, 4) === 'RIFF' && bytes.toString('latin1', 8, 12) === 'WEBP') return { format: 'webp', ...webpDimensions(bytes) }
  if (bytes.toString('latin1', 4, 8) === 'ftyp' && /avi[fs]/.test(bytes.toString('latin1', 8, 8 + bytes.readUInt32BE(0)))) return { format: 'avif', ...avifDimensions(bytes) }
  throw new Error('neither WebP nor AVIF')
}

const webpDimensions = (bytes: Buffer): { width: number; height: number } => {
  const chunk = bytes.toString('latin1', 12, 16)
  if (chunk === 'VP8X') return { width: bytes.readUIntLE(24, 3) + 1, height: bytes.readUIntLE(27, 3) + 1 }
  if (chunk === 'VP8L') {
    const bits = bytes.readUInt32LE(21)
    return { width: (bits & 0x3fff) + 1, height: ((bits >>> 14) & 0x3fff) + 1 }
  }
  if (chunk === 'VP8 ') return { width: bytes.readUInt16LE(26) & 0x3fff, height: bytes.readUInt16LE(28) & 0x3fff }
  throw new Error(`a WebP chunk ${chunk} that names no size`)
}

interface Box { type: string; start: number; end: number }

/* The boxes of an ISO base media file between two offsets; `full` skips a full box's version and flags. */
const boxesIn = (bytes: Buffer, start: number, end: number): Box[] => {
  const boxes: Box[] = []
  for (let at = start; at + 8 <= end;) {
    let size = bytes.readUInt32BE(at)
    let header = 8
    if (size === 1) { size = Number(bytes.readBigUInt64BE(at + 8)); header = 16 }
    if (size === 0) size = end - at
    boxes.push({ type: bytes.toString('latin1', at + 4, at + 8), start: at + header, end: at + size })
    at += size
  }
  return boxes
}

const child = (bytes: Buffer, parent: Box, type: string, skip = 0): Box => {
  const found = boxesIn(bytes, parent.start + skip, parent.end).find((box) => box.type === type)
  if (!found) throw new Error(`no ${type} box in ${parent.type}`)
  return found
}

/* The primary item's `ispe`: what the AVIF says its image measures. */
const avifDimensions = (bytes: Buffer): { width: number; height: number } => {
  const meta = boxesIn(bytes, 0, bytes.length).find((box) => box.type === 'meta')
  if (!meta) throw new Error('an AVIF with no meta box')
  const pitm = child(bytes, meta, 'pitm', 4)
  const primary = bytes[pitm.start] === 0 ? bytes.readUInt16BE(pitm.start + 4) : bytes.readUInt32BE(pitm.start + 4)
  const iprp = child(bytes, meta, 'iprp', 4)
  const properties = boxesIn(bytes, child(bytes, iprp, 'ipco').start, child(bytes, iprp, 'ipco').end)
  const ipma = child(bytes, iprp, 'ipma')
  const version = bytes[ipma.start]!
  const wideIndex = (bytes[ipma.start + 3]! & 1) === 1
  let at = ipma.start + 4
  const entries = bytes.readUInt32BE(at)
  at += 4
  for (let entry = 0; entry < entries; entry++) {
    const item = version < 1 ? bytes.readUInt16BE(at) : bytes.readUInt32BE(at)
    at += version < 1 ? 2 : 4
    const count = bytes[at++]!
    for (let association = 0; association < count; association++) {
      const index = wideIndex ? bytes.readUInt16BE(at) & 0x7fff : bytes[at]! & 0x7f
      at += wideIndex ? 2 : 1
      const property = properties[index - 1]
      if (item === primary && property?.type === 'ispe') return { width: bytes.readUInt32BE(property.start + 4), height: bytes.readUInt32BE(property.start + 8) }
    }
  }
  throw new Error('an AVIF whose primary item has no ispe')
}

/* What a copy may not carry: EXIF, XMP, or anything the fixture's EXIF said. */
export const metadataIn = (bytes: Buffer): string[] => {
  const text = bytes.toString('latin1')
  return ['exif', 'xmp ', 'x:xmpmeta', 'rdf:rdf', 'mainstay-exif-marker'].filter((marker) => text.toLowerCase().includes(marker))
}
