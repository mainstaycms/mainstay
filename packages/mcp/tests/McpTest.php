<?php

namespace Mainstay\Mcp\Tests;

use Illuminate\Support\Facades\DB;
use Illuminate\Testing\TestResponse;
use Laravel\Mcp\Enums\MetaKey;
use Mainstay\Api\Operations;
use Mainstay\Auth\Role;
use Mainstay\Auth\User;
use Mainstay\Facades\Mainstay;
use Mainstay\Mcp\McpPlugin;
use Mainstay\Site\SitePlugin;
use Mainstay\Tests\DatabaseTestCase;
use Mainstay\Tests\Fixtures\Api\Colophon;
use Mainstay\Tests\Fixtures\Api\Essay;
use Mainstay\Tests\Fixtures\Api\Essayist;
use Mainstay\Tests\Fixtures\Guide;
use Mainstay\Tests\Fixtures\Linked\Genre;
use Mainstay\Tests\Fixtures\Linked\Person;
use Mainstay\Tests\Fixtures\Linked\Story;
use Mainstay\Tests\Fixtures\Signed\Banner;
use PHPUnit\Framework\Attributes\Test;

/*
 | The API as MCP tools, over HTTP as a client posts JSON-RPC: the tools a
 | caller is offered and the types each takes, a call's payload, and every
 | refusal an error result the model reads -- nobody writing, a capability
 | the token lacks, a field that did not take its value, a call the query
 | layer does not take.
 */
class McpTest extends DatabaseTestCase
{
    private const MCP = '/api/mainstay/mcp';

    private const VERSION = '2026-07-28';

    private int $made = 0;

    protected function defineEnvironment($app): void
    {
        parent::defineEnvironment($app);

        $app['config']->set('mainstay.plugins', [SitePlugin::class, McpPlugin::class]);
    }

    protected function setUp(): void
    {
        parent::setUp();

        $this->declare(Essay::class, Essayist::class, Colophon::class, Person::class, Story::class, Genre::class, Banner::class);
        $this->artisan('mainstay:sync')->assertSuccessful();
    }

    private function token(array $capabilities = [], array $held = ['*']): string
    {
        $n = ++$this->made;
        $role = Role::query()->create(['name' => "role-{$n}", 'capabilities' => $held]);
        $user = User::query()->create(['name' => "Ada {$n}", 'email' => "ada-{$n}@example.com", 'password' => 'correct horse battery', 'role_id' => $role->id]);

        return Mainstay::tokens()->issue($user->id, 'Agent', $capabilities, overrideAccess: true)[1];
    }

    /* A request as a client on the current protocol sends one: the method
       and the name in headers beside the body, as a proxy routes on. */
    private function rpc(string $method, array $params = [], ?string $secret = null): TestResponse
    {
        return $this->postJson(self::MCP, [
            'jsonrpc' => '2.0',
            'id' => 1,
            'method' => $method,
            'params' => [...$params, '_meta' => [MetaKey::PROTOCOL_VERSION->value => self::VERSION, MetaKey::CLIENT_CAPABILITIES->value => (object) []]],
        ], [
            'Accept' => 'application/json, text/event-stream',
            'MCP-Protocol-Version' => self::VERSION,
            'Mcp-Method' => $method,
            ...(isset($params['name']) ? ['Mcp-Name' => $params['name']] : []),
            ...($secret === null ? [] : ['Authorization' => "Bearer {$secret}"]),
        ]);
    }

    private function tool(string $tool, array $arguments = [], ?string $secret = null): TestResponse
    {
        return $this->rpc('tools/call', ['name' => $tool, 'arguments' => (object) $arguments], $secret)->assertOk();
    }

    /** @return array<string, array<string, mixed>> the tools offered, by name */
    private function tools(?string $secret = null): array
    {
        return array_column($this->rpc('tools/list', secret: $secret)->assertOk()->json('result.tools'), null, 'name');
    }

    private function refusal(TestResponse $response): string
    {
        $this->assertTrue($response->json('result.isError'), $response->getContent());

        return $response->json('result.content.0.text');
    }

    #[Test]
    public function a_tool_takes_only_the_types_its_caller_may_read(): void
    {
        $nobody = $this->tools();
        $token = $this->tools($this->token());

        $this->assertSame(['list-types', 'describe-type', 'find-entries', 'get-entry', 'get-entry-by-path', 'get-global', 'get-draft', 'save-draft', 'publish-draft', 'discard-draft', 'create-entry', 'update-entry', 'trash-entry', 'save-global'], array_keys($nobody));
        $this->assertSame(['essay', 'essayist'], $nobody['find-entries']['inputSchema']['properties']['type']['enum']);
        $this->assertSame(['colophon'], $nobody['get-global']['inputSchema']['properties']['type']['enum']);
        $this->assertSame(['essay', 'essayist', 'person', 'story', 'genre'], $token['find-entries']['inputSchema']['properties']['type']['enum']);
        $this->assertSame(['colophon', 'banner'], $token['save-global']['inputSchema']['properties']['type']['enum']);
        $this->assertContains('type', $token['find-entries']['inputSchema']['required']);

        $this->assertTrue($nobody['find-entries']['annotations']['readOnlyHint']);
        $this->assertTrue($nobody['trash-entry']['annotations']['destructiveHint']);
        $this->assertArrayNotHasKey('readOnlyHint', $nobody['save-draft']['annotations'] ?? []);
    }

    #[Test]
    public function a_read_answers_with_the_payload_as_structured_content(): void
    {
        $author = Mainstay::create(Essayist::class, ['title' => 'Ada', 'slug' => 'ada'], overrideAccess: true);
        Mainstay::create(Essay::class, ['title' => 'On tokens', 'slug' => 'on-tokens', 'author' => $author->id], overrideAccess: true);

        $found = $this->tool('find-entries', ['type' => 'essay', 'sort' => ['-title']]);
        $this->assertSame('On tokens', $found->json('result.structuredContent.data.0.title'));
        $this->assertSame('Ada', $found->json('result.structuredContent.data.0.author.title'));
        $this->assertSame(1, $found->json('result.structuredContent.meta.total'));

        $this->assertSame('Ada', $this->tool('get-entry-by-path', ['path' => '/essayists/ada'])->json('result.structuredContent.title'));
        $this->assertSame('essay', $this->tool('list-types')->json('result.structuredContent.types.0.handle'));
    }

    #[Test]
    public function a_read_embedding_the_deepest_document_is_answered(): void
    {
        $node = ['type' => 'paragraph', 'content' => [['type' => 'text', 'text' => 'deep']]];

        /* The deepest each database takes. */
        for ($level = DB::getDriverName() === 'mysql' ? 47 : 252; $level > 0; $level--) {
            $node = ['type' => 'blockquote', 'content' => [$node]];
        }

        $deep = ['type' => 'doc', 'content' => [$node]];
        $author = Mainstay::create(Essayist::class, ['title' => 'Ada', 'slug' => 'ada'], overrideAccess: true);
        $essay = Mainstay::create(Essay::class, ['title' => 'Deep', 'slug' => 'deep', 'content' => $deep, 'author' => $author->id], overrideAccess: true);
        Mainstay::update(Essayist::class, $author->id, ['essays' => [$essay->id]], overrideAccess: true);
        $secret = $this->token(['*']);
        /* Past ->json(), which decodes no deeper than 512. */
        $decoded = fn (string $json) => json_decode($json, true, 100_000, JSON_THROW_ON_ERROR);

        foreach ([
            ['find-entries', ['type' => 'essayist', 'depth' => 3], 'data.0.essays.0.content'],
            ['get-entry', ['type' => 'essayist', 'id' => $author->id], 'essays.0.content'],
            ['get-entry', ['type' => 'essay', 'id' => $essay->id, 'depth' => 3], 'author.essays.0.content'],
        ] as [$tool, $arguments, $path]) {
            $result = $decoded($this->tool($tool, $arguments, $secret)->getContent())['result'];

            $this->assertFalse($result['isError'], $result['content'][0]['text']);
            $this->assertEquals($deep, data_get($result['structuredContent'], $path));
            $this->assertEquals($deep, data_get($decoded($result['content'][0]['text']), $path));
        }
    }

    #[Test]
    public function a_token_that_drafts_cannot_publish(): void
    {
        $secret = $this->token(['edit_essays'], held: ['edit_essays', 'publish_essays']);

        $draft = $this->tool('save-draft', ['type' => 'essay', 'data' => ['title' => 'Soon', 'slug' => 'soon']], $secret);
        $id = $draft->json('result.structuredContent.id');
        $this->assertSame('Soon', $draft->json('result.structuredContent.entry.title'));
        $this->assertSame('Soon', $this->tool('get-draft', ['id' => $id], $secret)->json('result.structuredContent.entry.title'));

        $this->assertStringContainsString('publish_essays', $this->refusal($this->tool('publish-draft', ['id' => $id], $secret)));
        $this->assertStringContainsString('publish_essays', $this->refusal($this->tool('create-entry', ['type' => 'essay', 'data' => ['title' => 'Now', 'slug' => 'now']], $secret)));
        $this->assertSame(0, DB::table('essay')->count());

        $this->assertSame('Done.', $this->tool('discard-draft', ['id' => $id], $secret)->json('result.content.0.text'));
    }

    #[Test]
    public function every_refusal_is_an_error_result_saying_why(): void
    {
        $secret = $this->token(['*']);

        $this->assertSame(Operations::NOBODY, $this->refusal($this->tool('create-entry', ['type' => 'essay', 'data' => ['title' => 'Mine', 'slug' => 'mine']])));
        $this->assertStringContainsString('slug: ', $this->refusal($this->tool('create-entry', ['type' => 'essay', 'data' => ['title' => 'Mine']], $secret)));
        $this->assertStringContainsString('colour', $this->refusal($this->tool('find-entries', ['type' => 'essay', 'where' => ['colour' => 'red']], $secret)));
        $this->assertSame('There is no essay 999.', $this->refusal($this->tool('get-entry', ['type' => 'essay', 'id' => 999], $secret)));
        $this->assertSame('There is no entry type called banner.', $this->refusal($this->tool('get-entry', ['type' => 'banner', 'id' => 1], $secret)));
        $this->assertStringContainsString('at most 1 without a token', $this->refusal($this->tool('get-entry', ['type' => 'essay', 'id' => 1, 'depth' => 2])));
    }

    #[Test]
    public function nobody_is_answered_a_type_it_may_not_read_exactly_as_one_there_is_not(): void
    {
        $calls = [
            ['describe-type', []],
            ['find-entries', ['locale' => 'de', 'depth' => 9, 'sort' => ['nope'], 'where' => ['nope' => 1]]],
            ['get-entry', ['id' => 1, 'locale' => 'de', 'depth' => 9]],
            ['get-global', ['locale' => 'de', 'depth' => 9]],
            ['get-draft', ['entry' => 1, 'locale' => 'de']],
            ['save-draft', ['entry' => 1, 'data' => ['title' => 'x'], 'locale' => 'de']],
            ['create-entry', ['data' => ['title' => 'x'], 'locale' => 'de']],
            ['update-entry', ['id' => 1, 'data' => ['title' => 'x']]],
            ['trash-entry', ['id' => 1]],
            ['save-global', ['data' => ['text' => 'x'], 'locale' => 'en']],
        ];
        $answered = function (string $tool, array $arguments): array {
            $response = $this->tool($tool, $arguments);
            $headers = $response->headers->all();
            unset($headers['date']);

            return [$response->getStatusCode(), $headers, $response->getContent()];
        };

        foreach ($calls as [$tool, $arguments]) {
            $none = $answered($tool, ['type' => 'nothing', ...$arguments]);
            $this->assertSame(Operations::NOBODY, json_decode($none[2], true)['result']['content'][0]['text'], $tool);

            foreach (['person', 'story', 'genre', 'banner'] as $handle) {
                $this->assertSame($none, $answered($tool, ['type' => $handle, ...$arguments]), "{$tool} {$handle}");
            }
        }

        $this->assertSame('There is no type called nothing.', $this->refusal($this->tool('describe-type', ['type' => 'nothing'], $this->token())));
    }

    #[Test]
    public function an_argument_of_another_type_than_its_schema_says_is_refused_by_its_name(): void
    {
        $secret = $this->token(['*']);

        $this->assertSame('depth: The depth field must be an integer.', $this->refusal($this->tool('get-entry', ['type' => 'essay', 'id' => 1, 'depth' => 'deep'])));
        $this->assertStringStartsWith('type: ', $this->refusal($this->tool('get-entry', ['type' => ['essay'], 'id' => 1])));
        $this->assertStringStartsWith('id: ', $this->refusal($this->tool('get-entry', ['type' => 'essay', 'id' => 1.5])));
        $this->assertStringStartsWith('sort: ', $this->refusal($this->tool('find-entries', ['type' => 'essay', 'sort' => 'title'])));
        $this->assertStringStartsWith('data: ', $this->refusal($this->tool('create-entry', ['type' => 'essay', 'data' => null], $secret)));
        $this->assertSame(0, DB::table('essay')->count());
    }

    /* A document whose text keeps spaces at its ends, as stripping would lose. */
    private const SPACED_BODY = ['type' => 'doc', 'content' => [['type' => 'paragraph', 'content' => [
        ['type' => 'text', 'text' => 'Hello '],
        ['type' => 'text', 'text' => 'world', 'marks' => [['type' => 'strong']]],
        ['type' => 'text', 'text' => ' '],
    ]]]];

    /* A content naming blocks: its text as sent, its blocks' fields stripped
       but for a document among them. */
    private static function spacedContent(): array
    {
        $paragraph = fn (string $text) => ['type' => 'paragraph', 'content' => [['type' => 'text', 'text' => $text]]];

        return ['type' => 'doc', 'content' => [
            $paragraph('Hello '),
            ['type' => 'block', 'attrs' => ['id' => ' c1 ', 'type' => 'callout', 'data' => ['heading' => '  Heads up  ', 'text' => ['type' => 'doc', 'content' => [$paragraph(' Kept ')]]]]],
            ['type' => 'block', 'attrs' => ['id' => 'p1', 'type' => 'panel', 'data' => []], 'content' => [
                $paragraph(' inside '),
                ['type' => 'block', 'attrs' => ['id' => 's1', 'type' => 'slide', 'data' => ['title' => ' Slid ']]],
            ]],
        ]];
    }

    private function assertContentStoredAsRestStoresIt(array $stored): void
    {
        $this->assertSame('Hello ', $stored['content'][0]['content'][0]['text']);
        $this->assertSame(['c1', 'Heads up'], [$stored['content'][1]['attrs']['id'], $stored['content'][1]['attrs']['data']['heading']]);
        /* assertEquals: MySQL's JSON column and a draft reorder an object's keys. */
        $this->assertEquals(self::spacedContent()['content'][1]['attrs']['data']['text'], $stored['content'][1]['attrs']['data']['text']);
        $this->assertSame(' inside ', $stored['content'][2]['content'][0]['content'][0]['text']);
        $this->assertSame('Slid', $stored['content'][2]['content'][1]['attrs']['data']['title']);
    }

    #[Test]
    public function create_entry_strips_strings_as_rest_does_and_keeps_documents_as_sent(): void
    {
        $this->declare(Essay::class, Essayist::class, Colophon::class, Person::class, Story::class, Genre::class, Banner::class, Guide::class);
        $this->artisan('mainstay:sync')->assertSuccessful();
        $secret = $this->token(['*']);

        $essay = $this->tool('create-entry', ['type' => 'essay', 'data' => ['title' => '  Spaced  ', 'slug' => 'spaced', 'note' => '   ', 'body' => self::SPACED_BODY]], $secret)->json('result.structuredContent');
        $this->assertSame(['Spaced', null], [$essay['title'], $essay['note']]);
        $this->assertSame('Spaced', $this->tool('get-entry', ['type' => 'essay', 'id' => $essay['id']], $secret)->json('result.structuredContent.title'));
        $this->assertEquals(self::SPACED_BODY, $essay['body']);

        $guide = $this->tool('create-entry', ['type' => 'guide', 'data' => ['title' => 'Blocks', 'slug' => 'blocks', 'content' => self::spacedContent()]], $secret);
        $this->assertContentStoredAsRestStoresIt($guide->json('result.structuredContent.content'));

        $this->assertStringStartsWith('title: ', $this->refusal($this->tool('create-entry', ['type' => 'essay', 'data' => ['title' => '   ', 'slug' => 'blank']], $secret)));
    }

    #[Test]
    public function update_entry_strips_strings_as_rest_does_and_keeps_documents_as_sent(): void
    {
        $essay = Mainstay::create(Essay::class, ['title' => 'Plain', 'slug' => 'plain', 'note' => 'Kept'], overrideAccess: true);
        $secret = $this->token(['*']);

        $updated = $this->tool('update-entry', ['type' => 'essay', 'id' => $essay->id, 'data' => ['title' => "\t Renamed \n", 'note' => '  ', 'body' => self::SPACED_BODY]], $secret)->json('result.structuredContent');

        $this->assertSame(['Renamed', null], [$updated['title'], $updated['note']]);
        $this->assertEquals(self::SPACED_BODY, $updated['body']);
        $this->assertStringStartsWith('title: ', $this->refusal($this->tool('update-entry', ['type' => 'essay', 'id' => $essay->id, 'data' => ['title' => ' ']], $secret)));
    }

    #[Test]
    public function save_global_strips_strings_as_rest_does_and_keeps_documents_as_sent(): void
    {
        $secret = $this->token(['*']);

        $saved = $this->tool('save-global', ['type' => 'colophon', 'data' => ['text' => '  Set  ', 'aside' => self::SPACED_BODY], 'locale' => 'en'], $secret)->json('result.structuredContent');
        $this->assertSame('Set', $saved['text']);
        $this->assertEquals(self::SPACED_BODY, $saved['aside']);

        $this->assertNull($this->tool('save-global', ['type' => 'colophon', 'data' => ['text' => '   ']], $secret)->json('result.structuredContent.text'));
    }

    #[Test]
    public function save_draft_strips_strings_as_rest_does_and_keeps_documents_as_sent(): void
    {
        $this->declare(Essay::class, Essayist::class, Colophon::class, Person::class, Story::class, Genre::class, Banner::class, Guide::class);
        $this->artisan('mainstay:sync')->assertSuccessful();
        $secret = $this->token(['*']);

        $draft = $this->tool('save-draft', ['type' => 'guide', 'data' => ['title' => '  Drafted  ', 'slug' => 'drafted', 'body' => self::SPACED_BODY, 'content' => self::spacedContent()]], $secret)->json('result.structuredContent.entry');

        $this->assertSame('Drafted', $draft['title']);
        $this->assertEquals(self::SPACED_BODY, $draft['body']);
        $this->assertContentStoredAsRestStoresIt($draft['content']);
    }

    #[Test]
    public function json_that_is_no_message_is_an_invalid_request(): void
    {
        foreach (['5', 'null', '"ping"'] as $body) {
            $this->call('POST', self::MCP, server: ['CONTENT_TYPE' => 'application/json', 'HTTP_ACCEPT' => 'application/json, text/event-stream'], content: $body)
                ->assertStatus(400)
                ->assertJsonPath('error.code', -32600);
        }
    }

    #[Test]
    public function a_string_argument_is_stripped_and_a_blank_one_is_not_given_as_the_routes_query_is(): void
    {
        $author = Mainstay::create(Essayist::class, ['title' => 'Ada', 'slug' => 'ada'], overrideAccess: true);
        Mainstay::create(Essay::class, ['title' => 'On tokens', 'slug' => 'on-tokens', 'author' => $author->id], overrideAccess: true);

        $this->assertSame('Ada', $this->tool('get-entry-by-path', ['path' => ' /essayists/ada ', 'locale' => ' '])->json('result.structuredContent.title'));
        $this->assertSame('On tokens', $this->tool('find-entries', ['type' => 'essay', 'sort' => [' -title '], 'locale' => ''])->json('result.structuredContent.data.0.title'));
        $this->assertSame('essay', $this->tool('get-entry', ['type' => 'essay', 'id' => 1, 'locale' => ' '])->json('result.structuredContent.type'));
    }

    /* A tools/call as a client on the earlier protocol sends it, its params written out as JSON text. */
    private function rawCall(string $params): TestResponse
    {
        return $this->call('POST', self::MCP, server: ['CONTENT_TYPE' => 'application/json', 'HTTP_ACCEPT' => 'application/json, text/event-stream'], content: '{"jsonrpc":"2.0","id":7,"method":"tools/call","params":'.$params.'}');
    }

    #[Test]
    public function a_tool_call_whose_name_is_no_string_or_whose_arguments_are_no_object_is_invalid_params(): void
    {
        foreach (['{"name":["list-types"]}', '{"name":5}', '{"name":"list-types","arguments":[]}', '{"name":"list-types","arguments":null}', '{"name":"list-types","arguments":"x"}'] as $params) {
            $this->rawCall($params)->assertStatus(400)->assertJsonPath('error.code', -32602)->assertJsonPath('id', 7);
        }
    }

    #[Test]
    public function an_argument_is_taken_for_the_json_type_it_was_written_in(): void
    {
        foreach ([
            ['id:', '{"name":"get-entry","arguments":{"type":"essay","id":"1"}}'],
            ['id:', '{"name":"get-entry","arguments":{"type":"essay","id":true}}'],
            ['id:', '{"name":"get-entry","arguments":{"type":"essay","id":9223372036854775808}}'],
            ['sort:', '{"name":"find-entries","arguments":{"type":"essay","sort":{}}}'],
            ['sort:', '{"name":"find-entries","arguments":{"type":"essay","sort":[1]}}'],
            ['where:', '{"name":"find-entries","arguments":{"type":"essay","where":[]}}'],
            ['data:', '{"name":"create-entry","arguments":{"type":"essay","data":[]}}'],
        ] as [$start, $params]) {
            $text = $this->refusal($this->rawCall($params)->assertOk());

            $this->assertStringStartsWith($start, $text, $params);
        }

        $this->assertStringNotContainsString('id:', (string) $this->rawCall('{"name":"get-entry","arguments":{"type":"essay","id":1.0}}')->json('result.content.0.text'));
        $this->assertSame(0, DB::table('essay')->count());
    }

    #[Test]
    public function a_token_the_site_did_not_issue_is_refused_before_any_tool(): void
    {
        $this->rpc('tools/list', secret: 'mst_unknown')
            ->assertUnauthorized()
            ->assertHeader('WWW-Authenticate', 'Bearer realm="mcp", error="invalid_token"');
    }
}
