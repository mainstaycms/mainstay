import { readFileSync } from 'node:fs'
import { filePayload, imagePayload, type DeclaredSize, type SeedMedia } from './media.ts'

export type FieldType = 'text' | 'textarea' | 'integer' | 'number' | 'boolean' | 'date' | 'moment' | 'select' | 'relation' | 'terms' | 'richText' | 'image' | 'file'

export interface FieldDeclaration {
  name: string
  type: FieldType
  required: boolean
  localized?: boolean
  internal?: boolean
  options?: string[]
  min?: number
  max?: number
  default?: string | number | boolean
  /* A relation's target types, and whether it holds a list of them rather than one. */
  to?: string[]
  many?: boolean
  /* A terms field's taxonomy. */
  of?: string
  /* An image field's sizes, by name; a file field's extensions. */
  sizes?: Record<string, DeclaredSize>
  accept?: string[]
}

/* A type is an entry type unless it says it is a global, which has no plural: its capabilities are named by its handle,
   or a taxonomy, an entry type whose entries are terms. */
export interface TypeDeclaration {
  handle: string
  label: string
  shape?: 'global' | 'taxonomy'
  plural?: string
  public: boolean
  /* The path an entry answers to: one pattern for every locale, or one per locale. */
  route?: string | Record<string, string>
  /* The blocks its content holds at its top level, by handle. */
  blocks?: string[]
  fields: FieldDeclaration[]
}

/* A site block: its fields, and the blocks it holds inside it and whether text among them. */
export interface BlockDeclaration {
  handle: string
  blocks?: string[]
  text?: boolean
  fields: FieldDeclaration[]
}

/* A relation to one type holds the target's id; to several, its type and id. */
export interface Reference { type: string; id: number }
type Target = number | Reference
type Value = string | number | boolean | Target | Target[]
type Values = Record<string, Value>

/* An entry as one locale reads it: the shared fields and that locale's, together. */
export interface SeedEntry {
  id: number
  createdAt: string
  updatedAt: string
  fields: Values
}

interface Seed {
  locales: string[]
  types: TypeDeclaration[]
  blocks: BlockDeclaration[]
  tokens: { key: string; secret: string }[]
  media: SeedMedia[]
  entries: Record<string, (SeedEntry & { translations: Record<string, Values> })[]>
}

export type Json = null | boolean | number | string | Json[] | { [key: string]: Json }
export type Payload = Record<string, Json>

const seed: Seed = JSON.parse(readFileSync(new URL('../fixtures/seed.json', import.meta.url), 'utf8'))

export const locales = seed.locales
export const media = seed.media
export const defaultLocale = locales[0]!
export const types = seed.types
export const blocks = seed.blocks
export const publicTypes = types.filter((type) => type.public)

export const isGlobal = (type: TypeDeclaration): boolean => type.shape === 'global'

/* The entry types the suite creates entries in. They grow with every run, so nothing reads them against the seed. */
export const writtenHandles = ['sample', 'scrap', 'link', 'card', 'label', 'essay', 'page', 'brief', 'gallery', 'landing']
export const readTypes = types.filter((type) => !isGlobal(type) && !writtenHandles.includes(type.handle))

export const secretOf = (key: string): string => {
  const token = seed.tokens.find((candidate) => candidate.key === key)
  if (!token) throw new Error(`seed.json holds no token ${key}`)
  return token.secret
}

/* The entries written in the locale; there is no fallback, so the others are not there. */
export const entriesOf = (handle: string, locale = defaultLocale): SeedEntry[] =>
  (seed.entries[handle] ?? []).flatMap(({ translations, fields, ...entry }) =>
    translations[locale] ? [{ ...entry, fields: { ...fields, ...translations[locale] } }] : [],
  )

/* Every entry type, a taxonomy too, holds these two without declaring them; a global holds neither. */
const implicitFields: FieldDeclaration[] = [
  { name: 'title', type: 'text', required: true, localized: true },
  { name: 'content', type: 'richText', required: false, localized: true },
]

/* An internal field is there only for a reader who may see the type's internals. */
export const fieldsOf = (type: TypeDeclaration, internal: boolean): FieldDeclaration[] =>
  [...(isGlobal(type) ? [] : implicitFields), ...type.fields.filter((field) => internal || !field.internal)]

export const typeNamed = (handle: string): TypeDeclaration => {
  const type = types.find((candidate) => candidate.handle === handle)
  if (!type) throw new Error(`seed.json declares no type ${handle}`)
  return type
}

/* Who reads: the types it may read, the types whose internal fields it sees, and whether it holds a token,
   without which a restricted image or file is its id alone. */
export interface Reader {
  reads: (handle: string) => boolean
  sees: (handle: string) => boolean
  holdsToken: boolean
}

export const nobody: Reader = { reads: (handle) => typeNamed(handle).public, sees: () => false, holdsToken: false }
export const tokenSeeing = (handles: string[]): Reader => ({ reads: () => true, sees: (handle) => handles.includes(handle), holdsToken: true })

/* `true` is a token that sees the type read's internal fields and no other's; `false` is nobody. */
const readerOf = (handle: string, internal: boolean | Reader): Reader =>
  typeof internal === 'boolean' ? (internal ? tokenSeeing([handle]) : nobody) : internal

/* How far a read follows relations when it names no depth. */
export const DEFAULT_DEPTH = 1

/* A terms field is a list relation to its one taxonomy. */
export const isPointer = (field: FieldDeclaration): boolean => field.type === 'relation' || field.type === 'terms'
const targetsOf = (field: FieldDeclaration): string[] => field.type === 'terms' ? [field.of!] : field.to!
const isList = (field: FieldDeclaration): boolean => field.type === 'terms' || field.many === true

export const targetOf = (field: FieldDeclaration, item: Target): { handle: string; id: number } =>
  typeof item === 'number' ? { handle: targetsOf(field)[0]!, id: item } : { handle: item.type, id: item.id }

/* A target is embedded while depth is left and the reader may read it in the locale read; otherwise it
   stays the reference it is stored as. */
const relationPayload = (field: FieldDeclaration, value: Value | undefined, locale: string, reader: Reader, depth: number): Json => {
  const one = (item: Target): Json => {
    const { handle, id } = targetOf(field, item)
    const target = depth > 0 && reader.reads(handle) ? entriesOf(handle, locale).find((entry) => entry.id === id) : undefined
    return target ? payloadOf(handle, target, locale, reader, depth - 1) : item as Json
  }
  if (isList(field)) return ((value ?? []) as Target[]).map(one)
  return value === undefined ? null : one(value as Target)
}

export const mediaNamed = (id: number): SeedMedia | undefined => media.find((item) => item.id === id)

/* An image or file out of the trash reads as what its field shows of it, at any depth; any other id as
   itself, and so does a restricted one to a reader without a token. */
export const mediaPayloadOf = (field: FieldDeclaration, id: number | undefined, locale: string, reader: Reader): Json => {
  if (id === undefined) return null
  const item = mediaNamed(id)
  if (!item || item.trashed || (item.visibility === 'restricted' && !reader.holdsToken)) return id
  return (field.type === 'image' ? imagePayload(item, field.sizes!, locale) : filePayload(item, locale)) as unknown as Json
}

const valueOf = (field: FieldDeclaration, value: Value | undefined, locale: string, reader: Reader, depth: number): Json => {
  if (isPointer(field)) return relationPayload(field, value, locale, reader, depth)
  if (field.type === 'image' || field.type === 'file') return mediaPayloadOf(field, value as number | undefined, locale, reader)
  if (field.type === 'richText') return isDocument(value) ? value as Json : null
  return (value ?? null) as Json
}

/* What a read answers as stored: an object whose `type` is "doc" and whose `content` is a list. A seed may hold
   anything else, which reads as null ("Rich text", "Reading"). */
const isDocument = (value: unknown): boolean => {
  const node = value as { type?: unknown; content?: unknown } | null
  return typeof node === 'object' && node !== null && !Array.isArray(node) && node.type === 'doc' && Array.isArray(node.content)
}

export const blockNamed = (handle: string): BlockDeclaration => {
  const block = blocks.find((candidate) => candidate.handle === handle)
  if (!block) throw new Error(`seed.json declares no block ${handle}`)
  return block
}

type Node = { [key: string]: Json }

/* A block's data as a read shows it: each declared field, the stored value read as the same field on an entry
   is, a field it was stored without its default or empty, and a key it does not declare left out. */
const blockDataOf = (block: BlockDeclaration, data: Payload, locale: string, reader: Reader, depth: number): Payload =>
  Object.fromEntries(block.fields.map((field) => {
    const stored = data[field.name] === undefined ? field.default : data[field.name]
    return [field.name, valueOf(field, (stored ?? undefined) as Value | undefined, locale, reader, depth)]
  }))

/* The nodes of a content or a block as a read shows them: a block only where its place lists it, holding what it
   holds inside it and an empty `content` not at all; text only where its place holds text. */
const nodesOf = (nodes: Json[], listed: string[] | undefined, text: boolean, locale: string, reader: Reader, depth: number): Json[] =>
  nodes.flatMap((node): Json[] => {
    const { content, ...rest } = node as Node
    if (rest.type !== 'block') return text ? [node] : []
    const attrs = rest.attrs as Node
    if (!listed?.includes(attrs.type as string)) return []
    const block = blockNamed(attrs.type as string)
    const inner = nodesOf((content ?? []) as Json[], block.blocks, block.text === true, locale, reader, depth)
    return [{ ...rest, attrs: { ...attrs, data: blockDataOf(block, (attrs.data ?? {}) as Payload, locale, reader, depth) }, ...(inner.length > 0 ? { content: inner } : {}) }]
  })

/* A content naming blocks: its text as stored, its blocks as a read shows them. */
export const contentPayloadOf = (type: TypeDeclaration, document: Json | undefined, locale: string, reader: Reader, depth: number): Json => {
  if (document === undefined || document === null) return null
  const root = document as Node
  return { ...root, content: nodesOf(root.content as Json[], type.blocks, true, locale, reader, depth) }
}

export const payloadOf = (handle: string, entry: SeedEntry, locale = defaultLocale, internal: boolean | Reader = false, depth = DEFAULT_DEPTH): Payload => {
  const reader = readerOf(handle, internal)
  const type = typeNamed(handle)
  const fields = Object.fromEntries(fieldsOf(type, reader.sees(handle)).map((field) => [
    field.name,
    field.name === 'content' && type.blocks !== undefined
      ? contentPayloadOf(type, entry.fields.content as Json | undefined, locale, reader, depth)
      : valueOf(field, entry.fields[field.name], locale, reader, depth),
  ]))
  return { id: entry.id, type: handle, locale, uri: null, createdAt: entry.createdAt, updatedAt: entry.updatedAt, ...fields }
}

const studly = (handle: string): string => handle.split('_').map((word) => word[0]!.toUpperCase() + word.slice(1)).join('')

const TEXT_MAX_LENGTH = 255

const boundsOf = (min?: number, max?: number): Payload => ({ ...(min === undefined ? {} : { minimum: min }), ...(max === undefined ? {} : { maximum: max }) })

/* A relation to one entry admits null even where it is required, as PHP's schema says. A reference to several types
   names them only to a reader who may read every one; to any other its type is any string. */
const relationSchemaOf = (field: FieldDeclaration, reader: Reader): Payload => {
  const to = targetsOf(field)
  const typeOfReference: Payload = to.every(reader.reads) ? { enum: to } : { type: 'string' }
  const one: Payload = to.length > 1
    ? { type: 'object', properties: { type: typeOfReference, id: { type: 'integer' } }, required: ['type', 'id'], additionalProperties: false }
    : { type: 'integer' }
  return isList(field) ? { type: 'array', items: one } : { ...one, type: [one.type as string, 'null'] }
}

/* The root of a document only: its nodes are not described. */
const DOCUMENT_SCHEMA: Payload = { type: 'object', properties: { type: { const: 'doc' }, content: { type: 'array' } }, required: ['type', 'content'] }

const jsonSchemaOf = (field: FieldDeclaration, reader: Reader): Payload => {
  const { type, required, options, min, max } = field
  if (isPointer(field)) return relationSchemaOf(field, reader)
  /* An image or file is null where none is chosen, so its id admits null even where it is required. */
  if (type === 'image' || type === 'file') return { type: ['integer', 'null'] }
  const schemas: Record<Exclude<FieldType, 'relation' | 'terms' | 'image' | 'file'>, Payload> = {
    text: { type: 'string', maxLength: max ?? TEXT_MAX_LENGTH },
    textarea: { type: 'string' },
    integer: { type: 'integer', ...boundsOf(min, max) },
    number: { type: 'number', ...boundsOf(min, max) },
    boolean: { type: 'boolean' },
    date: { type: 'string', format: 'date' },
    moment: { type: 'string', format: 'date-time' },
    select: { type: 'string', enum: options ?? [] },
    richText: DOCUMENT_SCHEMA,
  }
  const schema = { ...schemas[type as Exclude<FieldType, 'relation' | 'terms' | 'image' | 'file'>] }
  if (required) return schema
  schema.type = [schema.type as string, 'null']
  if (schema.enum) schema.enum = [...(schema.enum as string[]), null]
  return schema
}

export const descriptionOf = (handle: string, internal: boolean | Reader = false): Payload => {
  const type = typeNamed(handle)
  const reader = readerOf(handle, internal)
  const fields = fieldsOf(type, reader.sees(handle))
  return {
    handle,
    label: type.label,
    shape: type.shape ?? 'entry',
    routed: type.route !== undefined,
    public: type.public,
    input: {
      type: 'object',
      title: studly(handle),
      properties: Object.fromEntries(fields.map((field) => [field.name, jsonSchemaOf(field, reader)])),
      required: fields.map(({ name }) => name).sort(),
      additionalProperties: false,
    },
  }
}

/* The description with `input.required` sorted, since its order is not part of the contract. */
export const normalizedDescription = (description: Payload): Payload => {
  const input = description.input as Payload
  const required = [...(input.required as string[])].sort()
  return { ...description, input: { ...input, required } }
}

type SortValue = string | number | boolean

/* The strings compared here are the seed's lowercase words and fixed-format dates, chosen so that the
   collations the suite runs on order them as `<` does. Titles are free text: their order is the database's and is passed in. */
const compareValues = (left: SortValue, right: SortValue): number => {
  if (typeof left === 'string' && typeof right === 'string') return left < right ? -1 : Number(left > right)
  return Number(left) - Number(right)
}

const sortValue = (entry: SeedEntry, key: string, titleOrder?: string[]): SortValue | null => {
  if (key === 'id') return entry.id
  if (key === 'createdAt' || key === 'updatedAt') return entry[key]
  if (key !== 'title') return (entry.fields[key] ?? null) as SortValue | null
  if (!titleOrder) throw new Error('a sort by title needs the order the database under test gives titles')
  return titleOrder.indexOf(entry.fields.title as string)
}

/* `-key` is descending, an absent value sorts last either way, and what ties
   on every key is left in id order unless id is itself a key. */
export const sortedEntries = (handle: string, sort: string[], titleOrder?: string[], locale = defaultLocale): SeedEntry[] => {
  const keys = sort.map((key) => ({ name: key.replace(/^-/, ''), direction: key.startsWith('-') ? -1 : 1 }))
  const compare = (left: SeedEntry, right: SeedEntry): number => {
    for (const { name, direction } of keys) {
      const leftValue = sortValue(left, name, titleOrder)
      const rightValue = sortValue(right, name, titleOrder)
      if (leftValue === null && rightValue === null) continue
      if (leftValue === null) return 1
      if (rightValue === null) return -1
      const difference = compareValues(leftValue, rightValue)
      if (difference !== 0) return difference * direction
    }
    return left.id - right.id
  }
  return entriesOf(handle, locale).sort(compare)
}

export const pageOf = <T>(items: T[], page: number, perPage: number): T[] => items.slice((page - 1) * perPage, page * perPage)
