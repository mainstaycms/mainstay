import type { Json } from './seed.ts'

/*
 | JSON Schema 2020-12, as far as `/schema` may use it ("Schema", "The vocabulary"): the suite has no validator
 | among its dependencies, and needs none for a vocabulary this small. A keyword outside it is a fault of the
 | document, which `outsideVocabulary` names, never one silently ignored.
 */

type Schema = { [keyword: string]: Json }

const ANNOTATIONS = ['$schema', '$id', '$comment', 'title', 'description']
const ASSERTIONS = ['type', 'const', 'enum', 'properties', 'required', 'additionalProperties', 'items', 'anyOf', 'oneOf', 'allOf', '$ref', '$defs', 'maxLength', 'minimum', 'maximum', 'format']
export const VOCABULARY = new Set([...ANNOTATIONS, ...ASSERTIONS])

const TYPES = new Set(['null', 'boolean', 'object', 'array', 'number', 'integer', 'string'])
export const FORMATS = new Set(['date', 'date-time'])

const DATE = /^\d{4}-(0[1-9]|1[0-2])-(0[1-9]|[12]\d|3[01])$/
const DATE_TIME = /^\d{4}-(0[1-9]|1[0-2])-(0[1-9]|[12]\d|3[01])[Tt]([01]\d|2[0-3]):[0-5]\d:([0-5]\d|60)(\.\d+)?([Zz]|[+-]([01]\d|2[0-3]):[0-5]\d)$/

/* Past this many `$ref` followed without reaching into the value, the references go round in a circle. */
const MOST_REFERENCES_IN_A_ROW = 64

const isObject = (value: Json | undefined): value is { [key: string]: Json } =>
  typeof value === 'object' && value !== null && !Array.isArray(value)

/* JSON equality, as `const` and `enum` compare: key order does not count, and 1 is 1.0. */
export const jsonEqual = (left: Json, right: Json): boolean => {
  if (Array.isArray(left) || Array.isArray(right)) {
    return Array.isArray(left) && Array.isArray(right) && left.length === right.length && left.every((item, index) => jsonEqual(item, right[index]!))
  }
  if (isObject(left) || isObject(right)) {
    if (!isObject(left) || !isObject(right)) return false
    const keys = Object.keys(left)
    return keys.length === Object.keys(right).length && keys.every((key) => key in right && jsonEqual(left[key]!, right[key]!))
  }
  return left === right
}

const hasType = (type: string, value: Json): boolean => {
  if (type === 'null') return value === null
  if (type === 'array') return Array.isArray(value)
  if (type === 'object') return isObject(value)
  if (type === 'integer') return Number.isInteger(value)
  return typeof value === type
}

/* `#/$defs/<name>`, the one form of reference the contract allows, its name a JSON pointer token. */
const DEFINITION_REFERENCE = /^#\/\$defs\/([^/]+)$/

export const definitionNamed = (reference: string): string | null => {
  const match = DEFINITION_REFERENCE.exec(reference)
  if (!match) return null
  return decodeURIComponent(match[1]!).replaceAll('~1', '/').replaceAll('~0', '~')
}

/* Every schema in the document, at the places a schema may stand, with where it stands. */
const subschemas = (schema: Schema, at: string): [Schema, string][] => {
  const found: [Schema, string][] = [[schema, at]]
  const visit = (value: Json | undefined, place: string) => {
    if (isObject(value)) found.push(...subschemas(value, place))
  }
  for (const keyword of ['$defs', 'properties']) {
    const members = schema[keyword]
    if (isObject(members)) for (const [name, member] of Object.entries(members)) visit(member, `${at}/${keyword}/${name}`)
  }
  for (const keyword of ['anyOf', 'oneOf', 'allOf']) {
    const members = schema[keyword]
    if (Array.isArray(members)) members.forEach((member, index) => visit(member, `${at}/${keyword}/${index}`))
  }
  visit(schema.items, `${at}/items`)
  visit(schema.additionalProperties, `${at}/additionalProperties`)
  return found
}

/* What the document says that the vocabulary does not hold, or holds in a form it does not take. */
export const outsideVocabulary = (document: Schema): string[] => {
  const faults: string[] = []
  for (const [schema, at] of subschemas(document, '#')) {
    for (const keyword of Object.keys(schema)) if (!VOCABULARY.has(keyword)) faults.push(`${at}: ${keyword}`)
    const types = schema.type === undefined ? [] : Array.isArray(schema.type) ? schema.type : [schema.type]
    for (const type of types) if (typeof type !== 'string' || !TYPES.has(type)) faults.push(`${at}: type ${JSON.stringify(type)}`)
    if (schema.format !== undefined && !(typeof schema.format === 'string' && FORMATS.has(schema.format))) faults.push(`${at}: format ${JSON.stringify(schema.format)}`)
    if (schema.$ref !== undefined && (typeof schema.$ref !== 'string' || definitionNamed(schema.$ref) === null)) faults.push(`${at}: $ref ${JSON.stringify(schema.$ref)}`)
    if (typeof schema.$ref === 'string' && definitionNamed(schema.$ref) !== null && !isObject((document.$defs as Schema | undefined)?.[definitionNamed(schema.$ref)!])) faults.push(`${at}: $ref to no definition, ${schema.$ref}`)
    if (schema.$schema !== undefined && at !== '#') faults.push(`${at}: $schema below the root`)
  }
  return faults
}

/*
 | The first reason `value` fails `schema`, or null where it validates. `document` is what `$ref` resolves
 | against. Every keyword is an assertion but the annotations, `format` included for the two formats the
 | vocabulary holds.
 */
export const faultOf = (document: Schema, schema: Json, value: Json, at = '', references = 0): string | null => {
  if (schema === true) return null
  if (schema === false) return `${at || '/'}: no value is taken here`
  if (!isObject(schema)) return `${at || '/'}: the schema is not an object`

  if (typeof schema.$ref === 'string') {
    if (references >= MOST_REFERENCES_IN_A_ROW) return `${at || '/'}: $ref goes round in a circle`
    const name = definitionNamed(schema.$ref)
    const target = name === null ? undefined : (document.$defs as Schema | undefined)?.[name]
    if (!isObject(target)) return `${at || '/'}: $ref to no definition, ${schema.$ref}`
    const fault = faultOf(document, target, value, at, references + 1)
    if (fault) return fault
  }

  const here = at || '/'
  if (schema.type !== undefined) {
    const types = (Array.isArray(schema.type) ? schema.type : [schema.type]) as string[]
    if (!types.some((type) => hasType(type, value))) return `${here}: ${JSON.stringify(value)} is not ${types.join(' or ')}`
  }
  if ('const' in schema && !jsonEqual(schema.const!, value)) return `${here}: ${JSON.stringify(value)} is not ${JSON.stringify(schema.const)}`
  if (Array.isArray(schema.enum) && !schema.enum.some((option) => jsonEqual(option, value))) return `${here}: ${JSON.stringify(value)} is none of ${JSON.stringify(schema.enum)}`

  if (typeof value === 'string') {
    if (typeof schema.maxLength === 'number' && [...value].length > schema.maxLength) return `${here}: longer than ${schema.maxLength}`
    if (schema.format === 'date' && !DATE.test(value)) return `${here}: ${JSON.stringify(value)} is no date`
    if (schema.format === 'date-time' && !DATE_TIME.test(value)) return `${here}: ${JSON.stringify(value)} is no date-time`
  }
  if (typeof value === 'number') {
    if (typeof schema.minimum === 'number' && value < schema.minimum) return `${here}: ${value} is below ${schema.minimum}`
    if (typeof schema.maximum === 'number' && value > schema.maximum) return `${here}: ${value} is above ${schema.maximum}`
  }

  if (isObject(value)) {
    const properties = isObject(schema.properties) ? schema.properties : {}
    if (Array.isArray(schema.required)) {
      for (const name of schema.required) if (typeof name === 'string' && !(name in value)) return `${here}: ${name} is missing`
    }
    for (const [name, member] of Object.entries(value)) {
      const fault = name in properties
        ? faultOf(document, properties[name]!, member, `${at}/${name}`)
        : schema.additionalProperties === undefined ? null : faultOf(document, schema.additionalProperties, member, `${at}/${name}`)
      if (fault) return fault
    }
  }
  if (Array.isArray(value) && schema.items !== undefined) {
    for (const [index, item] of value.entries()) {
      const fault = faultOf(document, schema.items, item, `${at}/${index}`)
      if (fault) return fault
    }
  }

  if (Array.isArray(schema.allOf)) {
    for (const member of schema.allOf) {
      const fault = faultOf(document, member, value, at, references)
      if (fault) return fault
    }
  }
  if (Array.isArray(schema.anyOf)) {
    const faults = schema.anyOf.map((member) => faultOf(document, member, value, at, references))
    if (!faults.includes(null)) return `${here}: matches none of anyOf (${faults.join('; ')})`
  }
  if (Array.isArray(schema.oneOf)) {
    const matched = schema.oneOf.filter((member) => faultOf(document, member, value, at, references) === null).length
    if (matched !== 1) return `${here}: matches ${matched} of oneOf, not 1`
  }
  return null
}
