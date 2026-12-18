import { describe, expect, it } from 'vitest'
import { get, send, type Answer } from './client.ts'
import { expectJson } from './expect.ts'
import { withoutSignatures } from './media.ts'
import { callTool, expectDone, expectFieldsRefused, expectPayload, expectRefused, expectResult, expectRpcError, INITIALIZE_VERSIONS, modernRpc, MODERN_VERSION, nextId, postRaw, rpc, rpcBody } from './mcp.ts'
import { admin, as, MINIMAL, readings, totalOf } from './write.ts'
import { defaultLocale, entriesOf, isGlobal, locales, readTypes, typeNamed, types, type Json, type Payload } from './seed.ts'

/* The MCP endpoint (slice 16, content-model.md "MCP"): the protocol it speaks over HTTP, the tools it lists, and each
   tool answering what the REST route it stands for answers the same caller, or refusing what that route refuses. Writes
   go to `sample`, `page` and `landing`, and to the global `slogan`, which only this file writes; drafts to `sample`. */

const otherLocale = locales[1]!
const privateHandles = types.filter((type) => !type.public).map((type) => type.handle)
const run = Date.now().toString(36)

/* Who calls: nobody, a token that sees no internals, one that sees them all, and one whose account a denial narrows. */
const CALLERS: Record<string, Record<string, string>> = { nobody: {}, viewer: as('viewer'), admin, restricted: as('restricted') }
const callerNames = Object.keys(CALLERS)

const rest = (path: string, headers: Record<string, string> = {}) => get(path, headers)
const restWrite = (method: string, path: string, body: unknown, headers: Record<string, string>) => send(method, path, JSON.stringify(body), headers)

/* The body REST answered 200 or 201 with. */
const restBody = (answer: Answer, status = 200): Json => {
  expectJson(answer, status)
  return answer.body
}

/* What a REST refusal answered with `errors`, by key. */
const restErrorKeys = (answer: Answer): string[] => {
  expectJson(answer, 422)
  return Object.keys((answer.body as { errors: Record<string, string[]> }).errors)
}

const query = (parameters: Record<string, string | number | undefined>) => {
  const pairs = Object.entries(parameters).filter(([, value]) => value !== undefined).map(([key, value]) => `${key}=${encodeURIComponent(String(value))}`)
  return pairs.length === 0 ? '' : `?${pairs.join('&')}`
}

/* A refused call leaves the sample as it was in every locale, its stamps included. */
const keepsSample = async (id: number, refuse: () => Promise<void>) => {
  const before = await readings('sample', id)
  await refuse()
  expect(await readings('sample', id)).toEqual(before)
}

/* A sample made over REST by `headers`, to be read, drafted or trashed. */
const sampleBy = async (headers: Record<string, string>, data: Payload = MINIMAL): Promise<Payload> =>
  restBody(await restWrite('POST', '/entries/sample', { data }, headers), 201) as Payload

describe('the endpoint', () => {
  it.each(INITIALIZE_VERSIONS)('answers initialize asking for %s with that version, the tools capability and the API\'s version', async (version) => {
    const { id, answer } = await rpc('initialize', { protocolVersion: version, capabilities: {}, clientInfo: { name: 'suite', version: '1' } })
    const result = expectResult(answer, id)
    expect(result.protocolVersion).toBe(version)
    expect(typeof (result.capabilities as Payload).tools).toBe('object')
    const serverInfo = result.serverInfo as Payload
    expect(serverInfo.name).toMatch(/\S/)
    expect(serverInfo.version).toBe((restBody(await rest('/')) as Payload).version)
    expect(answer.headers.get('mcp-session-id')).toBeNull()
  })

  it.each(['1999-01-01', MODERN_VERSION])('answers initialize asking for %s with a version of the initialize family it serves', async (version) => {
    const { id, answer } = await rpc('initialize', { protocolVersion: version, capabilities: {}, clientInfo: { name: 'suite', version: '1' } })
    expect(INITIALIZE_VERSIONS).toContain(expectResult(answer, id).protocolVersion)
  })

  it('answers ping with an object, to every caller', async () => {
    for (const headers of Object.values(CALLERS)) {
      const { id, answer } = await rpc('ping', undefined, headers)
      expectResult(answer, id)
      expect(answer.headers.get('mcp-session-id')).toBeNull()
    }
  })

  it('answers ping in the 2026-07-28 form as in the initialize family', async () => {
    const { id, answer } = await modernRpc('ping')
    expectResult(answer, id)
  })

  it.each(INITIALIZE_VERSIONS)('answers a request whose MCP-Protocol-Version is %s', async (version) => {
    const { id, answer } = await rpc('ping', undefined, { 'MCP-Protocol-Version': version })
    expectResult(answer, id)
  })

  it('refuses a request whose MCP-Protocol-Version it does not serve with 400', async () => {
    const { answer } = await rpc('ping', undefined, { 'MCP-Protocol-Version': '1999-01-01' })
    expect(answer.status).toBe(400)
  })

  it.each(['notifications/initialized', 'notifications/cancelled', 'notifications/nothing-known'])('takes the notification %s with 202 and no body', async (method) => {
    const answer = await postRaw(JSON.stringify({ jsonrpc: '2.0', method }))
    expect(answer.status).toBe(202)
    expect(answer.body).toBeNull()
  })

  it.each(['nothing/known', 'sampling/createMessage', 'tools/nothing'])('refuses the method %s with -32601, echoing the id', async (method) => {
    const { id, answer } = await rpc(method, {})
    expectRpcError(answer, -32601, id)
  })

  it.each(['GET', 'DELETE', 'PUT', 'PATCH'])('answers %s with 405', async (method) => {
    expect((await postRaw(null, {}, method)).status).toBe(405)
  })

  it.each([['not JSON', '{"jsonrpc":'], ['empty', ''], ['a lone surrogate', '{"jsonrpc":"2.0","id":1,"method":"ping","params":{"x":"\\ud800"}}']])('refuses a body that is %s with 400 and -32700', async (_name, body) => {
    const answer = await postRaw(body)
    expectRpcError(answer, -32700, null, { unreadable: true })
  })

  it.each(['5', '"ping"', 'null', 'true'])('refuses the JSON %s, which is no request, with 400 and -32600', async (body) => {
    expectRpcError(await postRaw(body), -32600, null, { unreadable: true })
  })

  it('refuses a batch with 400, running none of it', async () => {
    const before = await totalOf('sample', defaultLocale)
    const batch = `[${rpcBody('tools/call', { name: 'create-entry', arguments: { type: 'sample', data: MINIMAL } })},${rpcBody('ping')}]`
    const answer = await postRaw(batch, admin)
    expect(answer.status).toBe(400)
    expect(await totalOf('sample', defaultLocale)).toBe(before)
  })

  it.each([
    ['no jsonrpc', { id: 1, method: 'ping' }, 1],
    ['jsonrpc 1.0', { jsonrpc: '1.0', id: 'one', method: 'ping' }, 'one'],
    ['a method that is no string', { jsonrpc: '2.0', id: 2, method: 5 }, 2],
    ['an id that is an object', { jsonrpc: '2.0', id: {}, method: 'ping' }, null],
    ['an id that is a boolean', { jsonrpc: '2.0', id: true, method: 'ping' }, null],
    ['an id that is null', { jsonrpc: '2.0', id: null, method: 'ping' }, null],
  ])('refuses a request with %s with 400 and -32600', async (_name, request, id) => {
    expectRpcError(await postRaw(JSON.stringify(request)), -32600, id, { unreadable: true })
  })

  it.each(['5.0', '1e2', '9223372036854775808'])('refuses an id of %s, which is no integer, with 400 and -32600', async (id) => {
    expectRpcError(await postRaw(`{"jsonrpc":"2.0","id":${id},"method":"ping"}`), -32600, null)
  })

  it('refuses params that are not an object with -32602', async () => {
    const id = nextId()
    expectRpcError(await postRaw(JSON.stringify({ jsonrpc: '2.0', id, method: 'tools/list', params: [1] })), -32602, id)
  })

  it.each([
    ['naming no tool', { arguments: {} }],
    ['naming a tool it does not have', { name: 'delete-everything', arguments: {} }],
    ['with arguments that are not an object', { name: 'list-types', arguments: [1] }],
    ['with arguments that are null', { name: 'list-types', arguments: null }],
  ])('refuses a tools/call %s with -32602', async (_name, params) => {
    const { id, answer } = await rpc('tools/call', params, admin)
    expectRpcError(answer, -32602, id)
  })

  it.each([
    ['a request', () => rpcBody('tools/list')],
    ['a notification', () => JSON.stringify({ jsonrpc: '2.0', method: 'notifications/initialized' })],
    ['initialize', () => rpcBody('initialize', { protocolVersion: INITIALIZE_VERSIONS[0], capabilities: {}, clientInfo: { name: 'suite', version: '1' } })],
    ['a body that is not JSON', () => '{nope'],
  ])('refuses %s with a token it did not issue with 401, a Bearer challenge and {"message"}', async (_name, body) => {
    const answer = await postRaw(body(), { Authorization: 'Bearer mst_NotAToken000000000000000000000000000000000000000' })
    expect(answer.status).toBe(401)
    expect(answer.headers.get('www-authenticate')).toMatch(/^Bearer\b/i)
    expect(answer.contentType).toMatch(/^application\/json\b/)
    expect(Object.keys(answer.body as Payload)).toEqual(['message'])
  })

  it('refuses a token it did not issue before a write is run', async () => {
    const before = await totalOf('sample', defaultLocale)
    const { answer } = await callTool('create-entry', { type: 'sample', data: MINIMAL }, { Authorization: 'Bearer mst_NotAToken000000000000000000000000000000000000000' })
    expect(answer.status).toBe(401)
    expect(await totalOf('sample', defaultLocale)).toBe(before)
  })

  it('takes a body of 1 MiB', async () => {
    const id = nextId()
    const start = rpcBody('tools/call', { name: 'create-entry', arguments: { type: 'sample', data: MINIMAL } }, id).slice(0, -1)
    const body = `${start}${' '.repeat(1024 * 1024 - start.length - 1)}}`
    expect(new TextEncoder().encode(body).length).toBe(1024 * 1024)
    expect((expectPayload({ id, answer: await postRaw(body, admin) }) as Payload).title).toBe(MINIMAL.title)
  })

  it('writes nothing from a body of 9 MiB', async () => {
    const before = await totalOf('sample', defaultLocale)
    const start = rpcBody('tools/call', { name: 'create-entry', arguments: { type: 'sample', data: MINIMAL } }).slice(0, -1)
    await postRaw(`${start}${' '.repeat(9 * 1024 * 1024)}}`, admin)
    expect(await totalOf('sample', defaultLocale)).toBe(before)
  })
})

describe('the 2026-07-28 form', () => {
  it('answers server/discover naming the version and the tools capability', async () => {
    const { id, answer } = await modernRpc('server/discover')
    const result = expectResult(answer, id)
    expect(result.supportedVersions).toContain(MODERN_VERSION)
    expect(typeof (result.capabilities as Payload).tools).toBe('object')
  })

  it('lists the tools and calls one as the initialize family does', async () => {
    const legacy = await rpc('tools/list', undefined, admin)
    const modern = await modernRpc('tools/list', {}, admin)
    expect(expectResult(modern.answer, modern.id).tools).toEqual(expectResult(legacy.answer, legacy.id).tools)
    const [entry] = entriesOf('article')
    const called = await modernRpc('tools/call', { name: 'get-entry', arguments: { type: 'article', id: entry!.id } }, admin)
    expect(expectPayload(called)).toEqual(restBody(await rest(`/entries/article/${entry!.id}`, admin)))
  })

  it.each([
    ['no MCP-Protocol-Version', 'tools/list', {}, { 'MCP-Protocol-Version': '' }],
    ['no Mcp-Method', 'tools/list', {}, { 'Mcp-Method': '' }],
    ['an Mcp-Method the body does not name', 'tools/list', {}, { 'Mcp-Method': 'ping' }],
    ['no Mcp-Name on tools/call', 'tools/call', { name: 'list-types' }, { 'Mcp-Name': '' }],
    ['an Mcp-Name the body does not name', 'tools/call', { name: 'list-types' }, { 'Mcp-Name': 'get-entry' }],
    ['an MCP-Protocol-Version the body does not name', 'tools/list', {}, { 'MCP-Protocol-Version': '2025-11-25' }],
  ])('refuses a request with %s with 400 and -32020', async (_name, method, params, headers) => {
    const { id, answer } = await modernRpc(method, params, headers)
    expect(answer.status).toBe(400)
    expectRpcError(answer, -32020, id)
  })

  it('runs no write whose headers do not match its body', async () => {
    const before = await totalOf('sample', defaultLocale)
    const { answer } = await modernRpc('tools/call', { name: 'create-entry', arguments: { type: 'sample', data: MINIMAL } }, { ...admin, 'Mcp-Name': 'list-types' })
    expect(answer.status).toBe(400)
    expect(await totalOf('sample', defaultLocale)).toBe(before)
  })

  it('refuses a version in _meta it does not serve with 400 and -32022', async () => {
    const id = nextId()
    const meta = { 'io.modelcontextprotocol/protocolVersion': '1999-01-01', 'io.modelcontextprotocol/clientCapabilities': {} }
    const answer = await postRaw(rpcBody('tools/list', { _meta: meta }, id), { 'MCP-Protocol-Version': '1999-01-01', 'Mcp-Method': 'tools/list' })
    expect(answer.status).toBe(400)
    expectRpcError(answer, -32022, id)
  })
})

/* Each tool's arguments: its JSON type, whether it is required, and for `type` which types' handles it lists. */
type Argument = [type: string, required: boolean, handles?: 'entry' | 'global' | 'any']
const ARGUMENTS: Record<string, Record<string, Argument>> = {
  'list-types': {},
  'describe-type': { type: ['string', true, 'any'] },
  'find-entries': { type: ['string', true, 'entry'], where: ['object', false], sort: ['array', false], page: ['integer', false], perPage: ['integer', false], locale: ['string', false], depth: ['integer', false] },
  'get-entry': { type: ['string', true, 'entry'], id: ['integer', true], locale: ['string', false], depth: ['integer', false] },
  'get-entry-by-path': { path: ['string', true], locale: ['string', false], depth: ['integer', false] },
  'get-global': { type: ['string', true, 'global'], locale: ['string', false], depth: ['integer', false] },
  'get-draft': { id: ['integer', false], type: ['string', false], entry: ['integer', false], locale: ['string', false] },
  'save-draft': { type: ['string', true, 'any'], data: ['object', true], entry: ['integer', false], draft: ['integer', false], locale: ['string', false] },
  'publish-draft': { id: ['integer', true] },
  'discard-draft': { id: ['integer', true] },
  'create-entry': { type: ['string', true, 'entry'], data: ['object', true], locale: ['string', false] },
  'update-entry': { type: ['string', true, 'entry'], id: ['integer', true], data: ['object', true], locale: ['string', false] },
  'trash-entry': { type: ['string', true, 'entry'], id: ['integer', true] },
  'save-global': { type: ['string', true, 'global'], data: ['object', true], locale: ['string', false] },
}

const listed = async (headers: Record<string, string>): Promise<Payload[]> => {
  const { id, answer } = await rpc('tools/list', undefined, headers)
  const result = expectResult(answer, id)
  expect(result).not.toHaveProperty('nextCursor')
  return result.tools as Payload[]
}

const handlesFor = (shape: 'entry' | 'global' | 'any', reads: (handle: string) => boolean) =>
  types.filter((type) => shape === 'any' || (shape === 'global') === isGlobal(type)).map((type) => type.handle).filter(reads)

describe('tools/list', () => {
  it.each(callerNames)('lists exactly the fourteen tools, with their arguments, to %s', async (caller) => {
    const tools = await listed(CALLERS[caller]!)
    expect(tools.map((tool) => tool.name).sort()).toEqual(Object.keys(ARGUMENTS).sort())
    const reads = (handle: string) => caller !== 'nobody' || typeNamed(handle).public
    for (const tool of tools) {
      const declared = ARGUMENTS[tool.name as string]!
      const schema = tool.inputSchema as { type: string; properties: Record<string, Payload>; required?: string[] }
      expect(schema.type).toBe('object')
      expect(Object.keys(schema.properties).sort(), tool.name as string).toEqual(Object.keys(declared).sort())
      expect([...(schema.required ?? [])].sort(), tool.name as string).toEqual(Object.keys(declared).filter((name) => declared[name]![1]).sort())
      for (const [name, [type, , shape]] of Object.entries(declared)) {
        const property = schema.properties[name]!
        expect(property.type, `${tool.name}.${name}`).toBe(type)
        if (shape !== undefined) expect(property.enum, `${tool.name}.${name}`).toEqual(handlesFor(shape, reads))
        else if (name === 'type' && property.enum !== undefined) expect(property.enum).toEqual(handlesFor('any', reads))
      }
    }
  })

  it('names no private type to nobody, anywhere in the listing', async () => {
    const { answer } = await rpc('tools/list')
    const text = JSON.stringify(answer.body)
    for (const handle of privateHandles) expect(text).not.toContain(`"${handle}"`)
  })
})

describe('nobody naming a type it may not read', () => {
  /* Each tool taking a type, with what could be judged before whether nobody reads the type. */
  const CALLS: [string, Record<string, unknown>][] = [
    ['describe-type', {}],
    ['find-entries', { locale: 'de', depth: 9, sort: ['nope'], where: { nope: 1 }, perPage: 0 }],
    ['get-entry', { id: 1, locale: 'de', depth: 9 }],
    ['get-global', { locale: 'de', depth: 9 }],
    ['get-draft', { entry: 1, locale: 'de' }],
    ['save-draft', { entry: 1, draft: 1, data: { title: 'x' }, locale: 'de' }],
    ['create-entry', { data: { title: 'x' }, locale: 'de' }],
    ['update-entry', { id: 1, data: { title: 'x' } }],
    ['trash-entry', { id: 1 }],
    ['save-global', { data: { title: 'x' }, locale: defaultLocale }],
  ]

  /* The whole HTTP answer, but for the moment it was given at and the id it echoes. */
  const wholeAnswer = async (tool: string, args: Record<string, unknown>) => {
    const { answer } = await callTool(tool, args)
    const { id: _id, ...body } = answer.body as Payload
    return { status: answer.status, headers: [...answer.headers].filter(([name]) => name !== 'date'), body }
  }

  it.each(CALLS)('is answered %s alike, whether the type is private or not there', async (tool, args) => {
    const none = await wholeAnswer(tool, { type: 'nothing', ...args })
    expect(none.status).toBe(200)
    expect((none.body.result as Payload).isError).toBe(true)
    for (const handle of privateHandles) expect(await wholeAnswer(tool, { type: handle, ...args }), handle).toEqual(none)
  })
})

describe('reading, as REST reads', () => {
  it.each(callerNames)('list-types hands %s the types GET /types does, as `types`', async (caller) => {
    const headers = CALLERS[caller]!
    expect(expectPayload(await callTool('list-types', {}, headers))).toEqual({ types: (restBody(await rest('/types', headers)) as Payload).data })
  })

  it.each(callerNames)('describe-type hands %s each type GET /types/{type} does, and refuses the others as REST does', async (caller) => {
    const headers = CALLERS[caller]!
    for (const type of types) {
      const answer = await rest(`/types/${type.handle}`, headers)
      const called = await callTool('describe-type', { type: type.handle }, headers)
      if (answer.status === 200) expect(expectPayload(called)).toEqual(answer.body)
      else expectRefused(called)
    }
  })

  it.each(callerNames)('find-entries hands %s each listing GET /entries/{type} does, and refuses the others', async (caller) => {
    const headers = CALLERS[caller]!
    for (const type of readTypes) {
      const answer = await rest(`/entries/${type.handle}`, headers)
      const called = await callTool('find-entries', { type: type.handle }, headers)
      if (answer.status === 200) expect(withoutSignatures(expectPayload(called)), type.handle).toEqual(withoutSignatures(answer.body))
      else expectRefused(called)
    }
  })

  it.each([
    ['a where, a sort and a page', { where: { id: { in: [101, 102, 103, 104, 105] } }, sort: ['-title'], page: 2, perPage: 2 }],
    ['the other locale at depth 0', { locale: otherLocale, depth: 0 }],
    ['the most entries a page holds', { perPage: 100, sort: ['id'] }],
  ])('find-entries takes %s as GET /entries/{type} does', async (_name, args) => {
    const parameters = { ...args, where: args.where === undefined ? undefined : JSON.stringify(args.where), sort: args.sort?.join(',') }
    expect(expectPayload(await callTool('find-entries', { type: 'article', ...args }))).toEqual(restBody(await rest(`/entries/article${query(parameters)}`)))
  })

  it.each([
    ['a page of 0', { page: 0 }, 'page=0'],
    ['a page past the most', { perPage: 101 }, 'perPage=101'],
    ['a locale it does not hold', { locale: 'de' }, 'locale=de'],
    ['a where on a key it does not have', { where: { nothing: 1 } }, `where=${encodeURIComponent('{"nothing":1}')}`],
    ['a sort by an internal field the caller does not see', { sort: ['tier'] }, 'sort=tier'],
    ['a depth past nobody\'s', { depth: 2 }, 'depth=2'],
  ])('find-entries refuses %s, which GET /entries/{type} answers 422', async (_name, args, parameters) => {
    expect((await rest(`/entries/sample?${parameters}`)).status).toBe(422)
    expectRefused(await callTool('find-entries', { type: 'sample', ...args }))
  })

  it.each(callerNames)('get-entry hands %s every seeded entry GET /entries/{type}/{id} does, at every depth it may ask, and refuses the others', async (caller) => {
    const headers = CALLERS[caller]!
    const depths = caller === 'nobody' ? [undefined, 0] : [undefined, 3]
    for (const type of readTypes) {
      for (const locale of locales) {
        for (const entry of entriesOf(type.handle, defaultLocale)) {
          for (const depth of depths) {
            const answer = await rest(`/entries/${type.handle}/${entry.id}${query({ locale, depth })}`, headers)
            const called = await callTool('get-entry', { type: type.handle, id: entry.id, locale, ...(depth === undefined ? {} : { depth }) }, headers)
            if (answer.status === 200) expect(withoutSignatures(expectPayload(called)), `${type.handle} ${entry.id} ${locale} ${depth}`).toEqual(withoutSignatures(answer.body))
            else expectRefused(called)
          }
        }
      }
    }
  }, 120_000)

  it('hands nobody a restricted image or file as its id alone, no signed address, as REST does', async () => {
    for (const entry of entriesOf('album')) {
      const payload = expectPayload(await callTool('get-entry', { type: 'album', id: entry.id }))
      expect(JSON.stringify(payload)).not.toContain('signature=')
      expect(payload).toEqual(restBody(await rest(`/entries/album/${entry.id}`)))
    }
  })

  it.each([
    ['an id nothing has', { type: 'article', id: 99999 }],
    ['an id of another type', { type: 'blog_post', id: 101 }],
    ['a handle no type has', { type: 'nothing', id: 1 }],
    ['a global\'s handle', { type: 'banner', id: 1 }],
    ['a private type, to nobody', { type: 'memo', id: 1 }],
  ])('get-entry refuses %s', async (_name, args) => {
    expectRefused(await callTool('get-entry', args))
  })

  it('get-entry-by-path hands every caller the entry GET /path does, in each locale, and refuses a path nothing has', async () => {
    const section = `mcp-${run}`
    const page = restBody(await restWrite('POST', '/entries/page', { data: { title: 'Page', section, slug: 'by-path' }, locale: defaultLocale }, admin), 201) as Payload
    restBody(await restWrite('PATCH', `/entries/page/${page.id}`, { data: { title: 'Pagina', slug: 'via-pad' }, locale: otherLocale }, admin))
    for (const headers of Object.values(CALLERS)) {
      for (const [locale, path] of [[defaultLocale, `/${section}/by-path`], [otherLocale, `/${section}/pagina/via-pad`]] as const) {
        const answer = await rest(`/path${query({ uri: path, locale })}`, headers)
        expect(expectPayload(await callTool('get-entry-by-path', { path, locale }, headers))).toEqual(restBody(answer))
      }
      expect((await rest(`/path${query({ uri: `/${section}/nothing` })}`, headers)).status).toBe(404)
      expectRefused(await callTool('get-entry-by-path', { path: `/${section}/nothing` }, headers))
    }
  })
})

const withoutStamps = ({ id: _id, createdAt: _created, updatedAt: _updated, ...others }: Payload) => others
/* As create.test.ts sends them over REST: spaces at a string's ends, and blank optional strings. */
const PADDED = { title: '  Padded \t', code: ' 12345678 ', caption: '\ta  b\n', notes: '\n first\n\nlast \n', size: ' l ' }
const STRIPPED = { title: 'Padded', code: '12345678', caption: 'a  b', notes: 'first\n\nlast', size: 'l' }
const BLANK = { motto: ' \t ', secret: '\n\r\n', tone: '' }
const NULLS = { motto: null, secret: null, tone: null }

describe('writing, as REST writes', () => {
  const SLOGAN = { line: 'Content, kept.' }

  it('get-global refuses `slogan` while it is unwritten, as GET /globals/slogan answers 404', async () => {
    expect((await rest('/globals/slogan')).status).toBe(404)
    expectRefused(await callTool('get-global', { type: 'slogan' }))
  })

  it.each([['nobody', {}], ['a token that may not write it', as('viewer')], ['a token that may only edit samples', as('writer_edit_only')]])('save-global refuses %s, writing nothing', async (_name, headers) => {
    expectRefused(await callTool('save-global', { type: 'slogan', data: SLOGAN, locale: defaultLocale }, headers))
    expect((await rest('/globals/slogan', admin)).status).toBe(404)
  })

  it('save-global writes `slogan` as PUT does, and get-global then reads it as GET does, to every caller', async () => {
    const written = expectPayload(await callTool('save-global', { type: 'slogan', data: SLOGAN, locale: defaultLocale }, as('admin_globals')))
    expect(written).toEqual(restBody(await rest('/globals/slogan', as('admin_globals'))))
    for (const headers of Object.values(CALLERS)) {
      expect(expectPayload(await callTool('get-global', { type: 'slogan' }, headers))).toEqual(restBody(await rest('/globals/slogan', headers)))
    }
    const refused = await restWrite('PUT', '/globals/slogan', { data: { line: '' } }, as('admin_globals'))
    expectFieldsRefused(await callTool('save-global', { type: 'slogan', data: { line: '' } }, as('admin_globals')), restErrorKeys(refused))
  })

  it('create-entry writes what POST /entries/{type} writes, and answers the payload a read then gives', async () => {
    const data = { ...MINIMAL, title: 'By MCP', caption: 'Either way', quantity: 7, day: '2026-12-15' }
    const before = await totalOf('sample', defaultLocale)
    const payload = expectPayload(await callTool('create-entry', { type: 'sample', data, locale: defaultLocale }, admin)) as Payload
    expect(await totalOf('sample', defaultLocale)).toBe(before + 1)
    expect(payload).toEqual(restBody(await rest(`/entries/sample/${payload.id}`, admin)))
    const byRest = restBody(await restWrite('POST', '/entries/sample', { data, locale: defaultLocale }, admin), 201) as Payload
    expect(withoutStamps(payload)).toEqual(withoutStamps(byRest))
  })

  it('create-entry keeps a document as sent, as REST does, 100 levels deep', async () => {
    let node: Json = { type: 'paragraph', content: [{ type: 'text', text: ' spaced ' }] }
    for (let level = 0; level < 47; level += 1) node = { type: 'blockquote', content: [node] }
    const content = { type: 'doc', content: [node] }
    const payload = expectPayload(await callTool('create-entry', { type: 'sample', data: { ...MINIMAL, content } }, admin)) as Payload
    expect(payload.content).toEqual(content)
    expect(payload).toEqual(restBody(await rest(`/entries/sample/${payload.id}`, admin)))
  })

  it.each([
    ['nobody', {}, MINIMAL],
    ['a token without a capability', as('viewer'), MINIMAL],
    ['a token that may not publish', as('writer_edit_only'), MINIMAL],
    ['a token that may write only other types', as('admin_links'), MINIMAL],
  ])('create-entry refuses %s, as REST does, writing nothing', async (_name, headers, data) => {
    const before = await totalOf('sample', defaultLocale)
    expect((await restWrite('POST', '/entries/sample', { data }, headers)).status).toBeGreaterThanOrEqual(401)
    expect(await totalOf('sample', defaultLocale)).toBe(before)
    expectRefused(await callTool('create-entry', { type: 'sample', data }, headers))
    expect(await totalOf('sample', defaultLocale)).toBe(before)
  })

  it.each([
    ['required fields left out', { title: 'Only a title' }],
    ['a value out of range', { ...MINIMAL, quantity: 11 }],
    ['a value of the wrong type', { ...MINIMAL, quantity: 'two' }],
    ['a code past its length', { ...MINIMAL, code: 'far too long' }],
    ['required fields blank', { ...MINIMAL, title: ' \t ', code: '   ' }],
  ])('create-entry refuses %s by the fields REST names, writing nothing', async (_name, data) => {
    const before = await totalOf('sample', defaultLocale)
    const keys = restErrorKeys(await restWrite('POST', '/entries/sample', { data }, admin))
    expectFieldsRefused(await callTool('create-entry', { type: 'sample', data }, admin), keys)
    expect(await totalOf('sample', defaultLocale)).toBe(before)
  })

  it.each([
    ['a field it does not have', { type: 'sample', data: { ...MINIMAL, nothing: 1 } }],
    ['a locale it does not hold', { type: 'sample', data: MINIMAL, locale: 'de' }],
    ['a handle no type has', { type: 'nothing', data: MINIMAL }],
    ['a global\'s handle', { type: 'slogan', data: { line: 'x' } }],
  ])('create-entry refuses %s, writing nothing', async (_name, args) => {
    const before = await totalOf('sample', defaultLocale)
    expectRefused(await callTool('create-entry', args, admin))
    expect(await totalOf('sample', defaultLocale)).toBe(before)
  })

  it('update-entry writes what PATCH writes, translating too, and refuses whom PATCH refuses, changing nothing', async () => {
    const sample = await sampleBy(admin)
    const updated = expectPayload(await callTool('update-entry', { type: 'sample', id: sample.id, data: { caption: 'Captioned' } }, admin)) as Payload
    expect(updated.caption).toBe('Captioned')
    expect(updated).toEqual(restBody(await rest(`/entries/sample/${sample.id}`, admin)))
    const translated = expectPayload(await callTool('update-entry', { type: 'sample', id: sample.id, data: { title: 'Vertaald' }, locale: otherLocale }, admin))
    expect(translated).toEqual(restBody(await rest(`/entries/sample/${sample.id}?locale=${otherLocale}`, admin)))
    for (const headers of [{}, as('viewer'), as('writer_publish_only')]) {
      await keepsSample(sample.id as number, async () => {
        expect((await restWrite('PATCH', `/entries/sample/${sample.id}`, { data: { caption: 'Not by REST' } }, headers)).status).toBeGreaterThanOrEqual(401)
        expectRefused(await callTool('update-entry', { type: 'sample', id: sample.id, data: { caption: 'Not by MCP' } }, headers))
      })
    }
    const keys = restErrorKeys(await restWrite('PATCH', `/entries/sample/${sample.id}`, { data: { quantity: 0 } }, admin))
    await keepsSample(sample.id as number, async () => {
      expectFieldsRefused(await callTool('update-entry', { type: 'sample', id: sample.id, data: { quantity: 0 } }, admin), keys)
    })
    expectRefused(await callTool('update-entry', { type: 'sample', id: 99999999, data: { caption: 'x' } }, admin))
  })

  it('trash-entry trashes as DELETE does, answering nothing, and refuses whom DELETE refuses', async () => {
    const sample = await sampleBy(admin)
    for (const headers of [{}, as('viewer'), as('writer_edit_only')]) {
      expectRefused(await callTool('trash-entry', { type: 'sample', id: sample.id }, headers))
      expectJson(await rest(`/entries/sample/${sample.id}`, admin), 200)
    }
    expectDone(await callTool('trash-entry', { type: 'sample', id: sample.id }, admin))
    expect((await rest(`/entries/sample/${sample.id}`, admin)).status).toBe(404)
    expectRefused(await callTool('trash-entry', { type: 'sample', id: sample.id }, admin))
  })

  it('create-entry strips every string at its ends and makes a blank optional one null, as POST does', async () => {
    const data = { ...MINIMAL, ...PADDED, ...BLANK }
    const payload = expectPayload(await callTool('create-entry', { type: 'sample', data }, admin)) as Payload
    expect(payload).toMatchObject({ ...STRIPPED, ...NULLS })
    expect(payload).toEqual(restBody(await rest(`/entries/sample/${payload.id}`, admin)))
    expect(withoutStamps(payload)).toEqual(withoutStamps(restBody(await restWrite('POST', '/entries/sample', { data }, admin), 201) as Payload))
  })

  it('update-entry strips every string at its ends and makes a blank optional one null, as PATCH does', async () => {
    const [byMcp, byRest] = [await sampleBy(admin), await sampleBy(admin)]
    const data = { ...PADDED, ...BLANK }
    const updated = expectPayload(await callTool('update-entry', { type: 'sample', id: byMcp.id, data }, admin)) as Payload
    expect(updated).toMatchObject({ ...STRIPPED, ...NULLS })
    expect(withoutStamps(updated)).toEqual(withoutStamps(restBody(await restWrite('PATCH', `/entries/sample/${byRest.id}`, { data }, admin)) as Payload))
    await keepsSample(byMcp.id as number, async () => {
      expectFieldsRefused(await callTool('update-entry', { type: 'sample', id: byMcp.id, data: { title: '  ' } }, admin), restErrorKeys(await restWrite('PATCH', `/entries/sample/${byRest.id}`, { data: { title: '  ' } }, admin)))
    })
  })

  it('save-global strips a string at its ends and refuses a blank required one, as PUT does', async () => {
    const headers = as('admin_globals')
    const written = expectPayload(await callTool('save-global', { type: 'slogan', data: { line: ' \tContent, stripped.  ' }, locale: defaultLocale }, headers))
    expect(written).toMatchObject({ line: 'Content, stripped.' })
    expect(written).toEqual(restBody(await rest('/globals/slogan', headers)))
    const refused = await restWrite('PUT', '/globals/slogan', { data: { line: ' \t ' } }, headers)
    expectFieldsRefused(await callTool('save-global', { type: 'slogan', data: { line: ' \t ' } }, headers), restErrorKeys(refused))
    expect(restBody(await rest('/globals/slogan', headers))).toEqual(written)
  })

  it('create-entry keeps a document\'s text as sent, around, inside and among blocks, and strips the blocks\' fields, as POST does', async () => {
    const paragraph = (text: string) => ({ type: 'paragraph', content: [{ type: 'text', text }] })
    const callout = { type: 'doc', content: [paragraph(' spaced ')] }
    const content = { type: 'doc', content: [
      paragraph('Hello '),
      { type: 'code_block', content: [{ type: 'text', text: '  indented\n' }] },
      { type: 'block', attrs: { id: ' h1 ', type: 'hero', data: { headline: '  Big  ', intro: '   ' } } },
      { type: 'block', attrs: { id: 'c1', type: 'callout', data: { body: callout } } },
      { type: 'block', attrs: { id: 'col1', type: 'column', data: {} }, content: [paragraph('  in a column  ')] },
    ] }
    const data = (slug: string) => ({ title: 'Landing', slug: `mcp-${run}-${slug}`, content })
    const payload = expectPayload(await callTool('create-entry', { type: 'landing', data: data('stripped') }, admin)) as Payload
    const stored = payload.content as { content: Payload[] }
    expect(stored.content.slice(0, 2)).toEqual(content.content.slice(0, 2))
    expect(stored.content[2]).toMatchObject({ attrs: { id: 'h1', data: { headline: 'Big', intro: null } } })
    expect(stored.content[3]).toMatchObject({ attrs: { data: { body: callout } } })
    expect(stored.content[4]!.content).toEqual([paragraph('  in a column  ')])
    expect(payload).toEqual(restBody(await rest(`/entries/landing/${payload.id}`, admin)))
    const byRest = restBody(await restWrite('POST', '/entries/landing', { data: data('by-rest') }, admin), 201) as Payload
    expect(payload.content).toEqual(byRest.content)
  })
})

describe('drafts, as the draft routes', () => {
  it('save-draft, get-draft and publish-draft answer what POST /drafts, GET /drafts and publish answer, to whom they answer it', async () => {
    const sample = await sampleBy(as('writer'))
    const drafter = as('writer_drafter')
    expectRefused(await callTool('save-draft', { type: 'sample', entry: sample.id, data: { caption: 'Drafted' } }))
    expectRefused(await callTool('save-draft', { type: 'sample', entry: sample.id, data: { caption: 'Drafted' } }, as('viewer')))
    const draft = expectPayload(await callTool('save-draft', { type: 'sample', entry: sample.id, data: { caption: 'Drafted' } }, drafter)) as Payload
    expect(draft).toEqual(restBody(await rest(`/drafts/${draft.id}`, drafter)))
    expect(expectPayload(await callTool('get-draft', { id: draft.id }, drafter))).toEqual(draft)
    expect(expectPayload(await callTool('get-draft', { type: 'sample', entry: sample.id }, drafter))).toEqual(restBody(await rest(`/drafts?type=sample&entry=${sample.id}`, drafter)))
    for (const headers of [{}, as('viewer')]) {
      expectRefused(await callTool('get-draft', { id: draft.id }, headers))
      expectRefused(await callTool('discard-draft', { id: draft.id }, headers))
    }
    expect((await rest(`/entries/sample/${sample.id}`, admin)).body).toMatchObject({ caption: null })
    await keepsSample(sample.id as number, async () => {
      expectRefused(await callTool('publish-draft', { id: draft.id }, drafter))
    })
    const published = expectPayload(await callTool('publish-draft', { id: draft.id }, as('writer'))) as Payload
    expect(published.caption).toBe('Drafted')
    expect(published).toEqual(restBody(await rest(`/entries/sample/${sample.id}`, as('writer'))))
    expectRefused(await callTool('get-draft', { id: draft.id }, as('writer')))
  })

  it('save-draft of nothing that differs answers nothing, as POST /drafts answers 204', async () => {
    const sample = await sampleBy(admin)
    expect((await restWrite('POST', '/drafts', { type: 'sample', entry: sample.id, data: { code: MINIMAL.code } }, admin)).status).toBe(204)
    expectDone(await callTool('save-draft', { type: 'sample', entry: sample.id, data: { code: MINIMAL.code } }, admin))
    expect((await rest(`/drafts?type=sample&entry=${sample.id}`, admin)).status).toBe(404)
  })

  it('save-draft of a new entry, then discard-draft, as POST /drafts and DELETE do', async () => {
    const draft = expectPayload(await callTool('save-draft', { type: 'sample', data: { title: 'Not yet' } }, admin)) as Payload
    expect(draft).toEqual(restBody(await rest(`/drafts/${draft.id}`, admin)))
    expectDone(await callTool('discard-draft', { id: draft.id }, admin))
    expect((await rest(`/drafts/${draft.id}`, admin)).status).toBe(404)
    expectRefused(await callTool('discard-draft', { id: draft.id }, admin))
  })

  it('save-draft strips every string at its ends and makes a blank optional one null, as POST /drafts does', async () => {
    const data = { ...MINIMAL, ...PADDED, ...BLANK }
    const draft = expectPayload(await callTool('save-draft', { type: 'sample', data }, admin)) as Payload
    const byRest = restBody(await restWrite('POST', '/drafts', { type: 'sample', data }, admin)) as Payload
    for (const answer of [draft, byRest]) expect(answer.entry).toMatchObject({ ...STRIPPED, ...NULLS })
    expect(withoutStamps(draft.entry as Payload)).toEqual(withoutStamps(byRest.entry as Payload))
    for (const { id } of [draft, byRest]) expectDone(await callTool('discard-draft', { id }, admin))
  })

  it('publish-draft refuses a draft whose required fields are not there, by the fields REST names', async () => {
    const draft = expectPayload(await callTool('save-draft', { type: 'sample', data: { title: 'Incomplete' } }, admin)) as Payload
    const keys = restErrorKeys(await send('POST', `/drafts/${draft.id}/publish`, null, admin))
    expectFieldsRefused(await callTool('publish-draft', { id: draft.id }, admin), keys)
    expectDone(await callTool('discard-draft', { id: draft.id }, admin))
  })
})

describe('arguments', () => {
  it.each([
    ['an id that is a string', 'get-entry', { type: 'article', id: 'abc' }, ['id']],
    ['an id with a fraction', 'get-entry', { type: 'article', id: 101.5 }, ['id']],
    ['an id that is null', 'get-entry', { type: 'article', id: null }, ['id']],
    ['a type that is a list', 'get-entry', { type: ['article'], id: 101 }, ['type']],
    ['a depth that is a string', 'get-entry', { type: 'article', id: 101, depth: 'deep' }, ['depth']],
    ['a locale that is a number', 'get-entry', { type: 'article', id: 101, locale: 5 }, ['locale']],
    ['a where that is a string', 'find-entries', { type: 'article', where: '{"id":101}' }, ['where']],
    ['a sort that is a string', 'find-entries', { type: 'article', sort: 'title' }, ['sort']],
    ['a sort of numbers', 'find-entries', { type: 'article', sort: [1] }, ['sort']],
    ['a path that is an object', 'get-entry-by-path', { path: { uri: '/' } }, ['path']],
    ['no type', 'get-entry', { id: 101 }, ['type']],
    ['no arguments at all', 'get-entry', undefined, ['type', 'id']],
  ])('refuses %s by the argument\'s name, never an internal error', async (_name, tool, args, keys) => {
    expectFieldsRefused(await callTool(tool, args as Record<string, unknown> | undefined), keys)
  })

  it.each([
    ['data that is a string', { type: 'sample', data: 'title' }, ['data']],
    ['data that is null', { type: 'sample', data: null }, ['data']],
    ['a locale that is a list', { type: 'sample', data: MINIMAL, locale: ['en'] }, ['locale']],
  ])('refuses a write with %s, writing nothing', async (_name, args, keys) => {
    const before = await totalOf('sample', defaultLocale)
    expectFieldsRefused(await callTool('create-entry', args, admin), keys)
    expect(await totalOf('sample', defaultLocale)).toBe(before)
  })

  it('refuses an id past int64 by its name', async () => {
    const answer = await postRaw(`{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"get-entry","arguments":{"type":"article","id":9223372036854775808}}}`, admin)
    expectFieldsRefused({ id: 1, answer }, ['id'])
  })

  it('strips a string argument of a read tool and does not give a blank one, as the query string is', async () => {
    const [entry] = entriesOf('article')
    const path = `/entries/article/${entry!.id}`
    expect(expectPayload(await callTool('get-entry', { type: 'article', id: entry!.id, locale: ` ${defaultLocale} ` }))).toEqual(restBody(await rest(`${path}?locale=${defaultLocale}`)))
    expect(expectPayload(await callTool('get-entry', { type: 'article', id: entry!.id, locale: ' ' }))).toEqual(restBody(await rest(path)))
  })

  it('ignores an argument it does not take', async () => {
    const [entry] = entriesOf('article')
    expect(expectPayload(await callTool('get-entry', { type: 'article', id: entry!.id, colour: 'red' }))).toEqual(restBody(await rest(`/entries/article/${entry!.id}`)))
  })
})
