import { expect } from 'vitest'
import { baseUrl } from './client.ts'
import type { Json, Payload } from './seed.ts'

/* A JSON-RPC client of the MCP endpoint, as small as the suite needs: one POST, one message, read whole. It speaks
   both forms the contract serves: the initialize family (2025-06-18, 2025-11-25), whose requests carry nothing but
   JSON-RPC, and 2026-07-28, whose requests carry their version in `_meta` and headers ("MCP", "Protocol versions"). */

export const ENDPOINT = `${baseUrl!}/mcp`
export const ACCEPT = 'application/json, text/event-stream'
export const INITIALIZE_VERSIONS = ['2025-11-25', '2025-06-18']
export const MODERN_VERSION = '2026-07-28'

export interface McpAnswer {
  status: number
  contentType: string
  headers: Headers
  body: Json
}

/* A body that is not JSON is kept as its text, for a test to refuse by its content type. */
export const postRaw = async (body: string | null, headers: Record<string, string> = {}, method = 'POST'): Promise<McpAnswer> => {
  const response = await fetch(ENDPOINT, {
    method,
    body: body === null ? undefined : new TextEncoder().encode(body),
    headers: { Accept: ACCEPT, ...(body === null ? {} : { 'Content-Type': 'application/json' }), ...headers },
  })
  const text = await response.text()
  const contentType = response.headers.get('content-type') ?? ''
  const isJson = text !== '' && /^application\/json\b/.test(contentType)
  return { status: response.status, contentType, headers: response.headers, body: text === '' ? null : isJson ? JSON.parse(text) : text }
}

let lastId = 0
export const nextId = () => ++lastId

export const rpcBody = (method: string, params?: Record<string, unknown>, id: number | string = nextId()) =>
  JSON.stringify({ jsonrpc: '2.0', id, method, ...(params === undefined ? {} : { params }) })

/* A request of the initialize family, and its id. */
export const rpc = async (method: string, params?: Record<string, unknown>, headers: Record<string, string> = {}) => {
  const id = nextId()
  return { id, answer: await postRaw(rpcBody(method, params, id), headers) }
}

/* A request of 2026-07-28: its version and the client's capabilities in `_meta`, and the headers a proxy routes on. */
export const modernRpc = async (method: string, params: Record<string, unknown> = {}, headers: Record<string, string> = {}) => {
  const id = nextId()
  const meta = { 'io.modelcontextprotocol/protocolVersion': MODERN_VERSION, 'io.modelcontextprotocol/clientCapabilities': {} }
  const name = typeof params.name === 'string' ? { 'Mcp-Name': params.name } : {}
  const routed = { 'MCP-Protocol-Version': MODERN_VERSION, 'Mcp-Method': method, ...name, ...headers }
  return { id, answer: await postRaw(rpcBody(method, { ...params, _meta: meta }, id), routed) }
}

/* The result of a request answered: 200, JSON, the id echoed, no error. */
export const expectResult = (answer: McpAnswer, id: number | string): Payload => {
  expect(answer.status, JSON.stringify(answer.body)).toBe(200)
  expect(answer.contentType).toMatch(/^application\/json\b/)
  const body = answer.body as Payload
  expect(body.jsonrpc).toBe('2.0')
  expect(body.id).toBe(id)
  expect(body).not.toHaveProperty('error')
  expect(typeof body.result).toBe('object')
  return body.result as Payload
}

/* A JSON-RPC error: the code, the id echoed where the request had one it could read, and a status the request decides:
   400 where no request could be read, otherwise 200 or a 4xx, the app's own. */
export const expectRpcError = (answer: McpAnswer, code: number, id: number | string | null, { unreadable = false } = {}) => {
  if (unreadable) expect(answer.status).toBe(400)
  else expect(answer.status === 200 || (answer.status >= 400 && answer.status < 500), `status ${answer.status}`).toBe(true)
  expect(answer.contentType).toMatch(/^application\/json\b/)
  const body = answer.body as Payload
  expect(body.jsonrpc).toBe('2.0')
  expect(body).not.toHaveProperty('result')
  /* PHP leaves out an id it cannot read rather than answering null ("PHP behaviour not copied"). */
  if (id === null) expect(body.id ?? null).toBeNull()
  else expect(body.id).toBe(id)
  const error = body.error as Payload
  expect(error.code).toBe(code)
  expect(typeof error.message).toBe('string')
}

export const callTool = async (name: string, args?: Record<string, unknown>, headers: Record<string, string> = {}) =>
  rpc('tools/call', args === undefined ? { name } : { name, arguments: args }, headers)

type Called = { id: number; answer: McpAnswer }

const toolResultOf = ({ id, answer }: Called): Payload => expectResult(answer, id)

/* A tool's answer: the payload as structured content, and the same as JSON in one text item. */
export const expectPayload = (called: Called): Json => {
  const result = toolResultOf(called)
  expect(result.isError ?? false, JSON.stringify(result.content)).toBe(false)
  expect(result).toHaveProperty('structuredContent')
  const content = result.content as Payload[]
  expect(content).toHaveLength(1)
  expect(content[0]!.type).toBe('text')
  expect(JSON.parse(content[0]!.text as string)).toEqual(result.structuredContent)
  return result.structuredContent as Json
}

/* A tool that has nothing to hand back: one text item, no structured content. */
export const expectDone = (called: Called) => {
  const result = toolResultOf(called)
  expect(result.isError ?? false, JSON.stringify(result.content)).toBe(false)
  expect(result).not.toHaveProperty('structuredContent')
  const content = result.content as Payload[]
  expect(content).toHaveLength(1)
  expect(content[0]!.type).toBe('text')
}

/* A refusal: an error result, its text saying why, nothing structured. */
export const expectRefused = (called: Called): string => {
  const result = toolResultOf(called)
  expect(result.isError).toBe(true)
  expect(result).not.toHaveProperty('structuredContent')
  const content = result.content as Payload[]
  expect(content.length).toBeGreaterThan(0)
  const text = content.map((item) => item.text as string).join('\n')
  expect(text).toMatch(/\S/)
  return text
}

/* A refusal by the fields at fault: a line `<key>: <message>` for each key REST's 422 names in `errors`. */
export const expectFieldsRefused = (called: Called, keys: string[]) => {
  const lines = expectRefused(called).split('\n').filter((line) => line !== '')
  expect(lines.map((line) => line.slice(0, line.indexOf(': '))).sort()).toEqual([...keys].sort())
  for (const line of lines) expect(line.slice(line.indexOf(': ') + 2)).toMatch(/\S/)
}
