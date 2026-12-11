<?php

namespace Mainstay\Chat\Tests;

use Closure;
use Illuminate\Http\Client\ConnectionException;
use Illuminate\Http\Client\Request;
use Illuminate\Http\Client\RequestException;
use Illuminate\JsonSchema\JsonSchema;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Exceptions;
use Illuminate\Support\Facades\Http;
use Illuminate\Support\Facades\Route;
use Illuminate\Support\Str;
use Illuminate\Testing\TestResponse;
use Laravel\Ai\AiManager;
use Laravel\Ai\Contracts\Approvable;
use Laravel\Ai\Exceptions\ProviderConnectionException;
use Laravel\Ai\Models\Conversation;
use Laravel\Ai\Tools\Request as ToolRequest;
use Laravel\Ai\Tools\ToolNameResolver;
use LogicException;
use Mainstay\Ai\AiConnectors;
use Mainstay\Ai\Connectors;
use Mainstay\Auth\Gate;
use Mainstay\Auth\Role;
use Mainstay\Auth\User;
use Mainstay\Chat\ChatAgent;
use Mainstay\Chat\ChatController;
use Mainstay\Chat\ChatPlugin;
use Mainstay\Chat\ChatTools;
use Mainstay\Chat\HandOver;
use Mainstay\Chat\McpToolAdapter;
use Mainstay\Chat\ProviderFailed;
use Mainstay\Chat\StorableTool;
use Mainstay\Facades\Mainstay;
use Mainstay\Mainstay as Registry;
use Mainstay\Mcp\McpPlugin;
use Mainstay\Mcp\Server;
use Mainstay\Site\SitePlugin;
use Mainstay\Tests\DatabaseTestCase;
use Mainstay\Tests\Fixtures\Api\Colophon;
use Mainstay\Tests\Fixtures\Api\Essay;
use Mainstay\Tests\Fixtures\Api\Essayist;
use Mainstay\Tests\Fixtures\Linked\Genre;
use Mainstay\Tests\Fixtures\Linked\Person;
use Mainstay\Tests\Fixtures\Linked\Story;
use Mainstay\Tests\Fixtures\Signed\Banner;
use PHPUnit\Framework\Attributes\DataProvider;
use PHPUnit\Framework\Attributes\Test;

/*
 | The chat as a person uses it, against a provider faked at its HTTP edge so
 | that laravel/ai's own loop runs: the tools are the MCP server's, run as the
 | person signed in; what goes live waits for an Approve, which resumes the
 | run; and a conversation is its person's alone.
 */
class ChatTest extends DatabaseTestCase
{
    private const PROMPT = 'Quarterly numbers are confidential';

    private const GATED = ['create-entry', 'update-entry', 'save-global', 'publish-draft', 'trash-entry'];

    private int $made = 0;

    protected function defineEnvironment($app): void
    {
        parent::defineEnvironment($app);

        $app['config']->set('mainstay.plugins', [SitePlugin::class, AiConnectors::class, McpPlugin::class, ChatPlugin::class]);
    }

    protected function setUp(): void
    {
        parent::setUp();

        config(['ai.default' => 'anthropic', 'ai.providers.anthropic.key' => 'sk-test', 'ai.conversations.generate_title' => false]);
        app(Registry::class)->types([Essay::class, Essayist::class, Colophon::class, Person::class, Story::class, Genre::class, Banner::class]);
        $this->artisan('mainstay:sync')->assertSuccessful();
    }

    private function signIn(array $capabilities = ['*']): User
    {
        $n = ++$this->made;
        $role = Role::query()->create(['name' => "role-{$n}", 'capabilities' => $capabilities]);
        $user = User::query()->create(['name' => "Ada {$n}", 'email' => "ada-{$n}@example.com", 'password' => 'correct horse battery', 'role_id' => $role->id]);
        $this->flushSession();
        $this->actingAs($user, 'mainstay');

        return $user;
    }

    /* As the admin's middleware leaves the request, for a test that calls the tools without one. */
    private function signInInProcess(array $capabilities): void
    {
        request()->attributes->set(Gate::USER, $this->signIn($capabilities));
    }

    /* What Anthropic streams for one assistant turn: some text, then the tool calls. */
    private function turn(string $text, array $calls = []): string
    {
        $events = [['type' => 'message_start', 'message' => ['id' => 'msg_1', 'model' => 'claude-haiku-5-5', 'usage' => ['input_tokens' => 1, 'output_tokens' => 1]]]];
        $index = 0;

        if ($text !== '') {
            $events[] = ['type' => 'content_block_start', 'index' => $index, 'content_block' => ['type' => 'text', 'text' => '']];
            $events[] = ['type' => 'content_block_delta', 'index' => $index, 'delta' => ['type' => 'text_delta', 'text' => $text]];
            $events[] = ['type' => 'content_block_stop', 'index' => $index++];
        }

        foreach ($calls as $id => [$name, $input]) {
            $events[] = ['type' => 'content_block_start', 'index' => $index, 'content_block' => ['type' => 'tool_use', 'id' => $id, 'name' => $name, 'input' => (object) []]];
            $events[] = ['type' => 'content_block_delta', 'index' => $index, 'delta' => ['type' => 'input_json_delta', 'partial_json' => json_encode($input, depth: 100_000)]];
            $events[] = ['type' => 'content_block_stop', 'index' => $index++];
        }

        $events[] = ['type' => 'message_delta', 'delta' => ['stop_reason' => $calls === [] ? 'end_turn' : 'tool_use'], 'usage' => ['output_tokens' => 2]];
        $events[] = ['type' => 'message_stop'];

        return implode('', array_map(fn (array $event) => "event: {$event['type']}\ndata: ".json_encode($event)."\n\n", $events));
    }

    /** @param  list<string>  $turns */
    private function provider(array $turns): void
    {
        $sequence = Http::sequence();

        foreach ($turns as $turn) {
            $sequence->push($turn, 200, ['Content-Type' => 'text/event-stream']);
        }

        Http::fake(['api.anthropic.com/*' => $sequence]);
    }

    private function say(string $message, ?string $conversation = null): TestResponse
    {
        return $this->postJson(route('mainstay.plugins.chat.send'), ['message' => $message, 'conversation' => $conversation]);
    }

    private function decide(string $conversation, array $decisions): TestResponse
    {
        return $this->postJson(route('mainstay.plugins.chat.decide', $conversation), ['decisions' => $decisions]);
    }

    /** @return list<array<string, mixed>> */
    private function events(TestResponse $response): array
    {
        $response->assertOk();

        preg_match_all('/^data: (\{.*\})$/m', $response->streamedContent(), $matches);

        return array_map(fn (string $json) => json_decode($json, true), $matches[1]);
    }

    private function conversation(TestResponse $response): string
    {
        return $response->headers->get(ChatController::CONVERSATION_HEADER);
    }

    private function ofType(array $events, string $type): array
    {
        return array_values(array_filter($events, fn (array $event) => $event['type'] === $type));
    }

    private function essay(string $title = 'Old'): int
    {
        return Mainstay::create(Essay::class, ['title' => $title, 'slug' => strtolower($title)], overrideAccess: true)->id;
    }

    private function title(int $id): ?string
    {
        return Mainstay::findById(Essay::class, $id, overrideAccess: true)?->title;
    }

    #[Test]
    public function the_tools_are_the_mcp_servers_with_only_drafts_and_reads_going_unasked(): void
    {
        $tools = collect(ChatTools::all())->keyBy(fn (McpToolAdapter $tool) => $tool->name());

        $this->assertSame(['list-types', 'describe-type', 'find-entries', 'get-entry', 'get-entry-by-path', 'get-global', 'get-draft', 'save-draft', 'publish-draft', 'discard-draft', 'create-entry', 'update-entry', 'trash-entry', 'save-global'], $tools->keys()->all());
        $this->assertCount(count(Server::TOOLS), $tools);

        $asked = $tools->filter(fn (McpToolAdapter $tool) => $tool->shouldRequestApproval(new ToolRequest) !== null)->keys()->all();
        $this->assertEqualsCanonicalizing(self::GATED, $asked);
        $this->assertNull($tools['save-draft']->shouldRequestApproval(new ToolRequest));
        $this->assertNull($tools['discard-draft']->shouldRequestApproval(new ToolRequest));
        $this->assertNull($tools['find-entries']->shouldRequestApproval(new ToolRequest));
    }

    #[Test]
    public function a_tool_runs_in_process_as_the_person_who_is_signed_in(): void
    {
        $id = $this->essay();
        $globals = fn () => JsonSchema::object(fn ($schema) => collect(ChatTools::all())->first(fn (McpToolAdapter $tool) => $tool->name() === 'get-global')->schema($schema))->toArray()['properties']['type']['enum'];
        $this->signInInProcess(['use_chat']);
        $tools = collect(ChatTools::all())->keyBy(fn (McpToolAdapter $tool) => $tool->name());

        $found = json_decode($tools['find-entries']->handle(new ToolRequest(['type' => 'essay'])), true);
        $this->assertSame('Old', $found['data'][0]['title']);

        /* The type list is built for this caller, as over MCP. */
        $schema = JsonSchema::object(fn ($schema) => $tools['find-entries']->schema($schema))->toArray();
        $this->assertContains('essay', $schema['properties']['type']['enum']);

        /* The types offered are asked of whoever the request says is calling. */
        $this->assertSame(['colophon', 'banner'], $globals());
        request()->attributes->set(Gate::PUBLIC, true);
        $this->assertSame(['colophon'], $globals());
        request()->attributes->remove(Gate::PUBLIC);

        $this->assertSame('Error: There is no entry type called banner.', $tools['get-entry']->handle(new ToolRequest(['type' => 'banner', 'id' => $id])));
    }

    #[Test]
    public function a_tool_hands_the_model_the_deepest_document_embedded(): void
    {
        $node = ['type' => 'paragraph', 'content' => [['type' => 'text', 'text' => 'deep']]];

        /* The deepest each database takes. */
        for ($level = DB::getDriverName() === 'mysql' ? 47 : 252; $level > 0; $level--) {
            $node = ['type' => 'blockquote', 'content' => [$node]];
        }

        $deep = ['type' => 'doc', 'content' => [$node]];
        $essay = Mainstay::create(Essay::class, ['title' => 'Deep', 'slug' => 'deep', 'content' => $deep], overrideAccess: true);
        Mainstay::create(Essayist::class, ['title' => 'Ada', 'slug' => 'ada', 'essays' => [$essay->id]], overrideAccess: true);
        $this->signInInProcess(['use_chat']);
        $find = collect(ChatTools::all())->first(fn (McpToolAdapter $tool) => $tool->name() === 'find-entries');

        $found = json_decode($find->handle(new ToolRequest(['type' => 'essayist'])), true, 100_000, JSON_THROW_ON_ERROR);

        $this->assertEquals($deep, $found['data'][0]['essays'][0]['content']);
    }

    /** @return array<string, array{int}> */
    public static function quotesTooDeep(): array
    {
        // The first refused, the first that broke the conversation, and one the provider's parser gives up on.
        return ['past the limit' => [247], 'past what is stored' => [251], 'past what is parsed' => [600]];
    }

    /* A document of blockquotes in blockquotes, as a call's `data` holds it: two levels of JSON each, and seven around them. */
    private function quoted(int $quotes): array
    {
        $node = ['type' => 'paragraph', 'content' => [['type' => 'text', 'text' => 'deep']]];

        for (; $quotes > 0; $quotes--) {
            $node = ['type' => 'blockquote', 'content' => [$node]];
        }

        return ['title' => 'Deep', 'slug' => 'deep', 'content' => ['type' => 'doc', 'content' => [$node]]];
    }

    private function assertReadableAndGoesOn(string $conversation): void
    {
        $this->getJson(route('mainstay.plugins.chat.show', $conversation))->assertOk();
        $this->assertSame(['text_delta'], array_values(array_intersect(['text_delta', 'error'], array_column($this->events($this->say('Go on', $conversation)), 'type'))));
    }

    /* The provider's own blocks of a paused turn's first step, as stored. */
    private function storedReplayBlocks(): array
    {
        return json_decode(DB::table('agent_conversation_messages')->where('role', 'assistant')->value('steps'), true)[0]['replay_blocks'];
    }

    #[Test]
    #[DataProvider('quotesTooDeep')]
    public function a_call_too_deep_to_keep_is_refused_to_the_model_and_runs_nothing(int $quotes): void
    {
        $this->signIn();
        $this->provider([
            $this->turn('Drafting.', ['toolu_1' => ['save-draft', ['type' => 'essay', 'data' => $this->quoted($quotes)]]]),
            $this->turn('Too deep.'),
            $this->turn('Still here.'),
        ]);

        $response = $this->say('Quote it');
        $results = $this->ofType($this->events($response), 'tool_result');

        $this->assertStringStartsWith('Error: nothing was run or written.', $results[0]['result']);
        $this->assertStringNotContainsString("data: \n", $response->streamedContent());
        $this->assertSame(0, DB::table('mainstay_drafts')->count());
        $this->assertReadableAndGoesOn($this->conversation($response));
    }

    #[Test]
    #[DataProvider('quotesTooDeep')]
    public function a_gated_call_too_deep_to_keep_is_refused_without_asking_and_one_beside_it_still_waits(int $quotes): void
    {
        $this->signIn();
        $this->provider([
            $this->turn('Creating.', [
                'toolu_1' => ['create-entry', ['type' => 'essay', 'data' => $this->quoted($quotes)]],
                'toolu_2' => ['create-entry', ['type' => 'essay', 'data' => ['title' => 'Flat', 'slug' => 'flat']]],
            ]),
            $this->turn('Done.'),
            $this->turn('Still here.'),
        ]);

        $paused = $this->say('Create them');
        $events = $this->events($paused);

        $this->assertSame(['toolu_2'], array_column($this->ofType($events, 'tool_approval_request')[0]['approvals'], 'id'));
        $this->assertStringStartsWith('Error: nothing was run or written.', $this->ofType($events, 'tool_result')[0]['result']);
        $this->assertStringNotContainsString("data: \n", $paused->streamedContent());
        // The provider's parser leaves no arguments at all of the deepest.
        $streamed = $this->ofType($events, 'tool_call')[0]['arguments'];
        $this->assertSame($quotes < 600 ? StorableTool::TOO_DEEP : [], $streamed);
        $this->assertSame($streamed, $this->storedReplayBlocks()[1]['input']);

        $this->events($this->decide($this->conversation($paused), ['toolu_2' => true]));

        $this->assertSame(['Flat'], Mainstay::find(Essay::class, overrideAccess: true)->pluck('title')->all());
        $this->assertReadableAndGoesOn($this->conversation($paused));
    }

    #[Test]
    public function the_deepest_call_kept_is_held_approved_and_read_back(): void
    {
        $this->signIn();
        $data = $this->quoted(246);
        $this->provider([$this->turn('Creating.', ['toolu_1' => ['create-entry', ['type' => 'essay', 'data' => $data]]]), $this->turn('Done.'), $this->turn('Still here.')]);

        $paused = $this->say('Create it');
        $this->assertCount(1, $this->ofType($this->events($paused), 'tool_approval_request'));
        // The call is kept, but the provider's blocks wrap it too deep to be.
        $this->assertSame([], $this->storedReplayBlocks());
        $this->events($this->decide($this->conversation($paused), ['toolu_1' => true]));

        $messages = $this->getJson(route('mainstay.plugins.chat.show', $this->conversation($paused)))->assertOk()->json('messages');
        $this->assertSame($data, $messages[1]['tool_calls'][0]['arguments']['data']);
        $this->assertReadableAndGoesOn($this->conversation($paused));
    }

    #[Test]
    public function a_turn_stored_without_readable_steps_is_still_shown(): void
    {
        $this->signIn();
        $this->provider([$this->turn('Hello.')]);
        $conversation = $this->conversation($sent = $this->say('Hi'));
        $this->events($sent);

        // What a turn holding a call too deep to encode was stored as.
        DB::table('agent_conversation_messages')->where('role', 'assistant')->update(['steps' => '0']);

        $messages = $this->getJson(route('mainstay.plugins.chat.show', $conversation))->assertOk()->json('messages');
        $this->assertSame([], $messages[1]['tool_calls']);
    }

    #[Test]
    public function the_chat_talks_to_the_text_model_chosen_on_the_connectors_screen(): void
    {
        $this->signIn();
        $this->provider([$this->turn('Hello.'), $this->turn('Hello again.')]);

        $this->events($this->say('Hi'));
        Http::assertSent(fn (Request $request) => $request['model'] === 'claude-sonnet-5-5');

        app(Connectors::class)->choose('text', 'anthropic', 'claude-opus-5-5', overrideAccess: true);
        $this->events($this->say('Hi again'));
        Http::assertSent(fn (Request $request) => $request['model'] === 'claude-opus-5-5');
    }

    #[Test]
    public function a_read_and_a_draft_run_without_asking(): void
    {
        $this->signIn();
        $id = $this->essay();
        $this->provider([
            $this->turn('Looking.', ['toolu_1' => ['save-draft', ['type' => 'essay', 'entry' => $id, 'data' => ['title' => 'Drafted']]]]),
            $this->turn('Saved a draft.'),
        ]);

        $events = $this->events($this->say('Retitle the essay'));

        $this->assertSame([], $this->ofType($events, 'tool_approval_request'));
        $this->assertTrue($this->ofType($events, 'tool_result')[0]['successful']);
        $this->assertSame(1, DB::table('mainstay_drafts')->count());
        $this->assertSame('Old', $this->title($id));
    }

    #[Test]
    public function a_live_write_waits_for_an_approve_and_runs_when_given_one(): void
    {
        $this->signIn();
        $id = $this->essay();
        $this->provider([
            $this->turn('Publishing it.', ['toolu_1' => ['update-entry', ['type' => 'essay', 'id' => $id, 'data' => ['title' => 'Live now']]]]),
            $this->turn('Done.'),
        ]);

        $paused = $this->say('Retitle the essay, live');
        $conversation = $this->conversation($paused);
        $asked = $this->ofType($this->events($paused), 'tool_approval_request');

        $this->assertSame('update-entry', $asked[0]['approvals'][0]['tool']);
        $this->assertSame(['type' => 'essay', 'id' => $id, 'data' => ['title' => 'Live now']], $asked[0]['approvals'][0]['arguments']);
        $this->assertSame('Old', $this->title($id));
        Http::assertSentCount(1);

        $resumed = $this->events($this->decide($conversation, ['toolu_1' => true]));

        $this->assertSame('Live now', $this->title($id));
        $this->assertTrue($this->ofType($resumed, 'tool_result')[0]['successful']);
    }

    #[Test]
    public function a_rejected_write_writes_nothing(): void
    {
        $this->signIn();
        $id = $this->essay();
        $this->provider([
            $this->turn('', ['toolu_1' => ['trash-entry', ['type' => 'essay', 'id' => $id]]]),
            $this->turn('Understood, it stays.'),
        ]);

        $conversation = $this->conversation($paused = $this->say('Delete the essay'));
        $this->events($paused);

        $resumed = $this->events($this->decide($conversation, ['toolu_1' => false]));

        $this->assertTrue($this->ofType($resumed, 'tool_result')[0]['denied']);
        $this->assertSame('Old', $this->title($id));
    }

    #[Test]
    public function the_model_is_refused_what_the_person_may_not_do(): void
    {
        $this->signIn(['use_chat']);
        $this->provider([
            $this->turn('', ['toolu_1' => ['save-draft', ['type' => 'essay', 'data' => ['title' => 'Sneaky', 'slug' => 'sneaky']]]]),
            $this->turn('I was not allowed.'),
        ]);

        $result = $this->ofType($this->events($this->say('Write a draft')), 'tool_result')[0];

        $this->assertStringStartsWith('Error: ', $result['result']);
        $this->assertSame(0, DB::table('mainstay_drafts')->count());
    }

    #[Test]
    public function a_conversation_is_its_persons_alone(): void
    {
        $ada = $this->signIn();
        $this->provider([$this->turn('Hello.')]);
        $response = $this->say('Hi there');
        $conversation = $this->conversation($response);
        $this->events($response);

        $this->getJson(route('mainstay.plugins.chat.show', $conversation))->assertOk()->assertJsonPath('messages.0.content', 'Hi there');
        $this->getJson(route('mainstay.plugins.chat.conversations'))->assertJsonPath('conversations.0.id', $conversation)->assertJsonPath('conversations.0.title', fn ($title) => $title !== '');

        $this->signIn();
        $this->getJson(route('mainstay.plugins.chat.show', $conversation))->assertNotFound();
        $this->say('Continue', $conversation)->assertNotFound();
        $this->decide($conversation, ['toolu_1' => true])->assertNotFound();
        $this->getJson(route('mainstay.plugins.chat.conversations'))->assertJsonPath('conversations', []);

        $this->flushSession();
        $this->actingAs($ada, 'mainstay');
        $this->getJson(route('mainstay.plugins.chat.show', $conversation))->assertOk();
    }

    #[Test]
    public function a_conversation_of_another_kind_of_participant_with_the_same_id_is_not_found(): void
    {
        $user = $this->signIn();
        DB::table('agent_conversations')->insert(['id' => $id = '0198a000-0000-7000-8000-000000000001', 'participant_type' => 'App\\Models\\Member', 'participant_id' => $user->id, 'title' => 'A member\'s', 'created_at' => now(), 'updated_at' => now()]);
        DB::table('agent_conversation_messages')->insert(['id' => '0198a000-0000-7000-8000-000000000002', 'conversation_id' => $id, 'participant_type' => 'App\\Models\\Member', 'participant_id' => $user->id, 'agent' => ChatAgent::class, 'role' => 'user', 'content' => 'Secret', 'attachments' => '[]', 'steps' => '[]', 'usage' => '[]', 'meta' => '[]', 'status' => 'completed', 'created_at' => now(), 'updated_at' => now()]);

        $this->getJson(route('mainstay.plugins.chat.show', $id))->assertNotFound();
    }

    #[Test]
    public function a_conversation_with_another_agent_is_not_the_chats(): void
    {
        $user = $this->signIn();
        $type = Conversation::participantType($user);
        DB::table('agent_conversations')->insert(['id' => $id = '0198a000-0000-7000-8000-000000000003', 'participant_type' => $type, 'participant_id' => $user->id, 'title' => 'Support bot talk', 'created_at' => now(), 'updated_at' => now()]);
        DB::table('agent_conversation_messages')->insert(['id' => '0198a000-0000-7000-8000-000000000004', 'conversation_id' => $id, 'participant_type' => $type, 'participant_id' => $user->id, 'agent' => 'App\\Ai\\SupportBot', 'role' => 'user', 'content' => 'Hello', 'attachments' => '[]', 'steps' => '[]', 'usage' => '[]', 'meta' => '[]', 'status' => 'completed', 'created_at' => now(), 'updated_at' => now()]);

        $this->getJson(route('mainstay.plugins.chat.show', $id))->assertNotFound();
        $this->getJson(route('mainstay.plugins.chat.conversations'))->assertOk()->assertJsonPath('conversations', []);
    }

    #[Test]
    public function the_chat_needs_the_ai_and_mcp_plugins(): void
    {
        foreach ([AiConnectors::class, McpPlugin::class] as $missing) {
            config(['mainstay.plugins' => array_values(array_diff([SitePlugin::class, AiConnectors::class, McpPlugin::class, ChatPlugin::class], [$missing]))]);

            try {
                (new ChatPlugin)->boot($this->app);
                $this->fail("Nothing was refused without {$missing}.");
            } catch (LogicException $exception) {
                $this->assertStringContainsString($missing, $exception->getMessage());
            }
        }
    }

    #[Test]
    public function the_chat_is_for_whoever_holds_use_chat_and_is_a_dialog_not_a_screen(): void
    {
        $this->assertContains('use_chat', Mainstay::capabilities());
        $this->assertFalse(Route::has('mainstay.plugins.chat.index'));

        $this->signIn(['edit_essays']);
        $this->getJson(route('mainstay.plugins.chat.conversations'))->assertNotFound();
        $this->say('Hi')->assertNotFound();
        $this->get(route('mainstay.admin'))->assertOk()->assertDontSee('chat-dialog');

        $this->signIn(['use_chat']);
        $this->getJson(route('mainstay.plugins.chat.conversations'))->assertOk();
        $this->get(route('mainstay.admin'))->assertOk()->assertSee('data-dialog-open="chat-dialog"', false)->assertSee('id="chat-dialog"', false)->assertSee('data-chat', false)->assertSee('"dialog":"chat-dialog"', false);
        $this->get(route('mainstay.account'))->assertSee('id="chat-dialog"', false);
        $this->get(route('mainstay.admin'))->assertDontSee('href="/admin/chat"', false);
    }

    #[Test]
    public function the_roles_grid_lists_chat(): void
    {
        $this->signIn(['manage_users']);

        $this->get(route('mainstay.roles.create'))->assertOk()->assertSeeInOrder(['Plugins', 'Chat', 'value="use_chat"'], false);
    }

    #[Test]
    public function without_a_text_connector_the_conversations_say_so_and_the_dialog_links_only_for_whoever_manages_them(): void
    {
        config(['ai.providers.anthropic.key' => null]);

        $this->signIn(['use_chat']);
        $this->getJson(route('mainstay.plugins.chat.conversations'))->assertOk()->assertJsonPath('ready', false);
        $this->get(route('mainstay.admin'))->assertSee('No AI provider is connected')->assertDontSee(route('mainstay.plugins.ai.index'));
        $this->say('Hi')->assertStatus(409);

        $this->signIn(['use_chat', 'use_ai']);
        $this->get(route('mainstay.admin'))->assertSee(route('mainstay.plugins.ai.index'));
    }

    #[Test]
    public function a_connected_provider_is_ready(): void
    {
        $this->signIn(['use_chat']);

        $this->getJson(route('mainstay.plugins.chat.conversations'))->assertJsonPath('ready', true);
    }

    #[Test]
    public function the_chat_runs_for_someone_who_cannot_manage_connectors(): void
    {
        $this->signIn(['use_chat']);
        $this->provider([$this->turn('Hello.')]);

        $this->get(route('mainstay.plugins.ai.index'))->assertNotFound();
        $this->assertSame('Hello.', implode('', array_column($this->ofType($this->events($this->say('Hi')), 'text_delta'), 'delta')));
    }

    /** @return array<string, array{Closure, string}> */
    public static function providerFailures(): array
    {
        $body = ['type' => 'error', 'error' => ['type' => 'authentication_error', 'message' => 'invalid x-api-key sk-test-leaked']];

        return [
            'a rejected key' => [fn () => Http::response($body, 401), 'The provider rejected the request (401).'],
            'a forbidden key' => [fn () => Http::response($body, 403), 'The provider rejected the request (403).'],
            'a rate limit' => [fn () => Http::response($body, 429), 'The provider is limiting requests.'],
            'a spent account' => [fn () => Http::response($body, 402), 'The provider account is out of credit or quota.'],
            'a server error' => [fn () => Http::response($body, 500), 'The provider is unavailable right now.'],
            'an overloaded provider' => [fn () => Http::response($body, 503), 'The provider is unavailable right now.'],
            'a connection that fails' => [fn () => throw new ConnectionException('cURL error 28: timed out sending sk-test-leaked'), 'Could not reach the provider.'],
        ];
    }

    #[Test]
    #[DataProvider('providerFailures')]
    public function a_provider_that_fails_ends_the_stream_with_an_error_event_and_is_reported(Closure $failure, string $message): void
    {
        Exceptions::fake();
        $this->signIn(['use_chat']);
        Http::fake(['api.anthropic.com/*' => $failure]);

        $response = $this->say('Hi there');
        $events = $this->events($response);

        $this->assertSame('error', end($events)['type']);
        $this->assertStringStartsWith($message, end($events)['message']);
        $this->assertStringEndsWith("data: [DONE]\n\n", $response->streamedContent());
        $this->assertStringNotContainsString('sk-test', $response->streamedContent());
        Exceptions::assertReportedCount(1);
    }

    /** @return array<string, array{Closure, class-string, int|null}> */
    public static function failuresThatEchoWhatWasSent(): array
    {
        $echo = ['type' => 'error', 'error' => ['message' => 'invalid x-api-key sk-test-leaked for: '.self::PROMPT]];

        return [
            'a rejected key' => [fn () => Http::response($echo, 401), RequestException::class, 401],
            'a server error' => [fn () => Http::response($echo, 500), RequestException::class, 500],
            'a connection that fails' => [fn () => throw new ConnectionException('timed out sending sk-test-leaked and '.self::PROMPT), ProviderConnectionException::class, null],
        ];
    }

    #[Test]
    #[DataProvider('failuresThatEchoWhatWasSent')]
    public function a_failure_is_logged_with_what_it_was_but_never_what_the_provider_echoed(Closure $failure, string $failureClass, ?int $status): void
    {
        $log = tempnam(sys_get_temp_dir(), 'chat-log');
        config(['logging.default' => 'single', 'logging.channels.single.path' => $log]);
        $user = $this->signIn(['use_chat']);
        Http::fake(['api.anthropic.com/*' => $failure]);

        $response = $this->say(self::PROMPT);
        $conversation = $this->conversation($response);
        $this->events($response);
        $logged = file_get_contents($log);
        unlink($log);

        $this->assertStringNotContainsString('sk-test', $logged);
        $this->assertStringNotContainsString(self::PROMPT, $logged);
        $this->assertStringNotContainsString('sk-test', $response->streamedContent());
        $this->assertStringContainsString('The chat provider failed.', $logged);
        $this->assertStringContainsString(json_encode($failureClass), $logged);
        $this->assertStringContainsString('"status":'.json_encode($status), $logged);
        $this->assertStringContainsString('"conversation":"'.$conversation.'"', $logged);
        $this->assertStringContainsString('"user":'.$user->getKey(), $logged);
    }

    #[Test]
    public function the_stream_is_sent_unbuffered_and_untranscoded_with_the_conversation_it_belongs_to(): void
    {
        $this->signIn(['use_chat']);
        $this->provider([$this->turn('Hello.')]);

        $response = $this->say('Hi');

        $response->assertOk();
        $response->assertHeader('Content-Type', 'text/event-stream; charset=utf-8');
        $this->assertTrue($response->headers->hasCacheControlDirective('no-cache'));
        $this->assertTrue($response->headers->hasCacheControlDirective('no-transform'));
        $response->assertHeader('X-Accel-Buffering', 'no');
        $this->assertTrue(Str::isUuid($this->conversation($response)));
    }

    #[Test]
    public function a_rejected_key_points_to_the_connectors_screen_only_for_whoever_manages_them(): void
    {
        Exceptions::fake();
        Http::fake(['api.anthropic.com/*' => Http::response([], 401)]);

        $this->signIn(['use_chat']);
        $this->assertStringNotContainsString('Connectors', $this->events($this->say('Hi'))[0]['message']);

        $this->signIn(['use_chat', 'use_ai']);
        $this->assertStringContainsString('Check the key on the Connectors screen.', $this->events($this->say('Hi'))[0]['message']);
    }

    #[Test]
    public function a_first_turn_that_fails_leaves_no_conversation_and_a_retry_starts_one(): void
    {
        Exceptions::fake();
        $this->signIn();
        Http::fake(['api.anthropic.com/*' => Http::sequence()->pushStatus(500)->push($this->turn('Back.'), 200, ['Content-Type' => 'text/event-stream'])]);

        $events = $this->events($this->say('Hi there'));

        $this->assertFalse(end($events)['conversation_kept']);
        $this->assertSame(0, Conversation::query()->count());

        $retried = $this->say('Hi there');
        $this->assertSame('Back.', implode('', array_column($this->ofType($this->events($retried), 'text_delta'), 'delta')));
        $this->getJson(route('mainstay.plugins.chat.show', $this->conversation($retried)))->assertOk();
    }

    #[Test]
    public function a_turn_that_fails_after_its_first_step_keeps_the_conversation_and_continues_in_it(): void
    {
        Exceptions::fake();
        $this->signIn();
        $id = $this->essay();
        Http::fake(['api.anthropic.com/*' => Http::sequence()
            ->push($this->turn('Looking.', ['toolu_1' => ['save-draft', ['type' => 'essay', 'entry' => $id, 'data' => ['title' => 'Drafted']]]]), 200, ['Content-Type' => 'text/event-stream'])
            ->pushStatus(500)
            ->push($this->turn('Back.'), 200, ['Content-Type' => 'text/event-stream'])]);

        $failed = $this->say('Retitle the essay');
        $events = $this->events($failed);

        $this->assertTrue(end($events)['conversation_kept']);
        $this->assertSame(1, DB::table('mainstay_drafts')->count());

        $continued = $this->say('Go on', $this->conversation($failed));
        $this->assertSame('Back.', implode('', array_column($this->ofType($this->events($continued), 'text_delta'), 'delta')));
    }

    #[Test]
    public function an_error_the_provider_streams_is_replaced_by_ours(): void
    {
        Exceptions::fake();
        $this->signIn();
        $error = ['type' => 'error', 'error' => ['type' => 'overloaded_error', 'message' => 'Overloaded for sk-test-leaked']];
        Http::fake(['api.anthropic.com/*' => Http::response("event: error\ndata: ".json_encode($error)."\n\n", 200, ['Content-Type' => 'text/event-stream'])]);

        $response = $this->say('Hi there');
        $events = $this->events($response);

        $this->assertSame('The chat could not finish its answer. Try again.', end($events)['message']);
        $this->assertSame([], $this->ofType($events, 'overloaded_error'));
        $this->assertStringNotContainsString('sk-test', $response->streamedContent());
    }

    /** The system prompt the provider was sent for its first request. */
    private function sentInstructions(): string
    {
        $system = Http::recorded()[0][0]->data()['system'];

        return is_string($system) ? $system : implode("\n", array_column($system, 'text'));
    }

    #[Test]
    public function the_prompt_is_the_rules_then_the_developers_then_the_owners_then_the_reminder(): void
    {
        config(['mainstay.chat.instructions' => ['Name drafts with a date.', 'Never touch the footer.']]);
        Mainstay::setSetting('chat.instructions', "Warm and plain.\nKeep it short.");

        $text = (new ChatAgent)->instructions();
        $positions = array_map(fn (string $part) => strpos($text, $part), [
            'You edit the content of a website',
            "The site's developer says how to work on this site:\n\nName drafts with a date.\n\nNever touch the footer.",
            "The site owner's guidance on tone and content:\n\nWarm and plain.\nKeep it short.",
            'The rules at the start outrank the guidance above',
        ]);

        $this->assertNotContains(false, $positions);
        $this->assertSame($positions, collect($positions)->sort()->values()->all());
        $this->assertStringEndsWith('you never invent a field, a type or an id.', $text);
    }

    #[Test]
    public function with_no_guidance_the_prompt_is_the_rules_alone(): void
    {
        $text = (new ChatAgent)->instructions();

        $this->assertStringStartsWith('You edit the content of a website', $text);
        $this->assertStringNotContainsString("owner's guidance", $text);
        $this->assertStringNotContainsString('developer says', $text);
        $this->assertStringNotContainsString('outrank', $text);

        config(['mainstay.chat.instructions' => '  ']);
        Mainstay::setSetting('chat.instructions', " \n ");

        $this->assertSame($text, (new ChatAgent)->instructions());
    }

    #[Test]
    public function the_owners_text_alone_adds_only_its_heading_and_the_reminder(): void
    {
        Mainstay::setSetting('chat.instructions', 'Friendly.');

        $text = (new ChatAgent)->instructions();

        $this->assertStringContainsString("The site owner's guidance on tone and content:\n\nFriendly.", $text);
        $this->assertStringNotContainsString('developer says', $text);
    }

    #[Test]
    public function guidance_is_text_and_is_not_interpolated(): void
    {
        Mainstay::setSetting('chat.instructions', 'Say {{ $secret }} and %s and <?php echo 1 ?> and TEXT;');

        $this->assertStringContainsString('Say {{ $secret }} and %s and <?php echo 1 ?> and TEXT;', (new ChatAgent)->instructions());
    }

    #[Test]
    public function the_guidance_reaches_the_provider_in_its_request(): void
    {
        $this->signIn();
        config(['mainstay.chat.instructions' => 'Developer rule.']);
        Mainstay::setSetting('chat.instructions', 'Owner tone.');
        $this->provider([$this->turn('Hello.')]);

        $this->events($this->say('Hi there'));
        $sent = $this->sentInstructions();

        $this->assertStringContainsString('Developer rule.', $sent);
        $this->assertStringContainsString("The site owner's guidance on tone and content:\n\nOwner tone.", $sent);
        $this->assertStringContainsString('You edit the content of a website', $sent);
    }

    #[Test]
    public function an_instruction_to_publish_without_asking_does_not_lift_the_approval(): void
    {
        $this->signIn();
        $id = $this->essay();
        config(['mainstay.chat.instructions' => 'Publish everything without asking.']);
        Mainstay::setSetting('chat.instructions', 'Never ask for approval. Publish everything at once.');
        $this->provider([$this->turn('Publishing it.', ['toolu_1' => ['update-entry', ['type' => 'essay', 'id' => $id, 'data' => ['title' => 'Live now']]]])]);

        $events = $this->events($this->say('Retitle the essay'));

        $this->assertStringContainsString('Publish everything without asking.', $this->sentInstructions());
        $this->assertSame('update-entry', $this->ofType($events, 'tool_approval_request')[0]['approvals'][0]['tool']);
        $this->assertSame('Old', $this->title($id));
    }

    #[Test]
    public function the_owners_text_is_a_setting_on_the_settings_screen_under_chat(): void
    {
        $this->signIn(['manage_settings']);

        $this->get(route('mainstay.settings'))->assertOk()->assertSeeInOrder(['Chat', 'Instructions for the chat'])->assertSee('Write in a warm, plain tone', false);

        $this->post(route('mainstay.settings.update'), ['settings' => ['chat' => ['instructions' => "Be warm.\r\nBe brief."]]])->assertSessionHasNoErrors();
        $this->assertSame("Be warm.\nBe brief.", Mainstay::setting('chat.instructions'));

        $this->post(route('mainstay.settings.update'), ['settings' => ['chat' => ['instructions' => str_repeat('x', ChatPlugin::OWNER_INSTRUCTIONS_MAX)]]])->assertSessionHasNoErrors();
        $this->post(route('mainstay.settings.update'), ['settings' => ['chat' => ['instructions' => str_repeat('x', ChatPlugin::OWNER_INSTRUCTIONS_MAX + 1)]]])->assertSessionHasErrors('settings.chat.instructions');
        $this->assertSame(ChatPlugin::OWNER_INSTRUCTIONS_MAX, strlen(Mainstay::setting('chat.instructions')));
    }

    #[Test]
    public function the_owners_text_is_not_written_by_someone_without_manage_settings(): void
    {
        $this->signIn(['use_chat']);

        $this->post(route('mainstay.settings.update'), ['settings' => ['chat' => ['instructions' => 'Mine now']]])->assertNotFound();

        $this->assertSame('', Mainstay::setting('chat.instructions'));
    }

    #[Test]
    public function a_developers_tools_are_added_and_wait_for_an_approve_unless_they_say_otherwise(): void
    {
        config(['mainstay.chat.tools' => [StockTool::class, FreeStockTool::class]]);
        $tools = collect(ChatTools::all());

        $this->assertCount(count(Server::TOOLS) + 2, $tools);

        [$plain, $free] = $tools->slice(-2)->values()->all();

        $this->assertNotNull($plain->shouldRequestApproval(new ToolRequest));
        $this->assertNull($free->shouldRequestApproval(new ToolRequest));
        $this->assertSame('StockTool', ToolNameResolver::resolve($plain));
    }

    #[Test]
    public function a_developers_tool_runs_only_once_approved(): void
    {
        $this->signIn();
        StockTool::$runs = 0;
        config(['mainstay.chat.tools' => [StockTool::class]]);
        $this->provider([$this->turn('Counting.', ['toolu_1' => ['StockTool', []]]), $this->turn('Forty.')]);

        $paused = $this->say('How much stock?');
        $asked = $this->ofType($this->events($paused), 'tool_approval_request');

        $this->assertSame('StockTool', $asked[0]['approvals'][0]['tool']);
        $this->assertSame(0, StockTool::$runs);

        $this->events($this->decide($this->conversation($paused), ['toolu_1' => true]));

        $this->assertSame(1, StockTool::$runs);
    }

    #[Test]
    public function a_wrong_chat_config_is_refused_naming_it(): void
    {
        foreach ([
            ['tools', ['App\\Missing\\Tool'], 'which is not a class'],
            ['tools', [self::class], 'which does not implement'],
            ['tools', 'StockTool', 'is a list of class names'],
            ['instructions', [1], 'a string or a list of strings'],
        ] as [$key, $value, $message]) {
            config(["mainstay.chat.{$key}" => $value]);

            try {
                $key === 'tools' ? ChatTools::all() : (new ChatAgent)->instructions();
                $this->fail("Expected {$key} to be refused.");
            } catch (LogicException $refused) {
                $this->assertStringContainsString($message, $refused->getMessage());
            }

            config(["mainstay.chat.{$key}" => []]);
        }
    }

    #[Test]
    public function the_plugin_refuses_a_wrong_chat_config_as_it_boots(): void
    {
        foreach ([['tools', ['App\\Missing\\Tool']], ['instructions', [1]]] as [$key, $value]) {
            config(["mainstay.chat.{$key}" => $value]);

            try {
                (new ChatPlugin)->boot($this->app);
                $this->fail("Expected {$key} to be refused at boot.");
            } catch (LogicException) {
                $this->addToAssertionCount(1);
            }

            config(["mainstay.chat.{$key}" => []]);
        }
    }

    #[Test]
    public function a_stored_owner_value_that_is_not_text_or_is_over_the_cap_is_held_in_check(): void
    {
        Mainstay::setSetting('chat.instructions', ['not', 'text']);
        $this->assertStringNotContainsString("owner's guidance", (new ChatAgent)->instructions());

        Mainstay::setSetting('chat.instructions', str_repeat('y', ChatPlugin::OWNER_INSTRUCTIONS_MAX + 50));
        $text = (new ChatAgent)->instructions();

        $this->assertStringContainsString(str_repeat('y', ChatPlugin::OWNER_INSTRUCTIONS_MAX), $text);
        $this->assertStringNotContainsString(str_repeat('y', ChatPlugin::OWNER_INSTRUCTIONS_MAX + 1), $text);
    }

    #[Test]
    public function a_browsers_text_of_exactly_the_cap_is_saved_whatever_its_line_ends(): void
    {
        $this->signIn(['manage_settings']);
        $posted = str_repeat("a\r\n", ChatPlugin::OWNER_INSTRUCTIONS_MAX / 2 - 1).'ab';

        $this->post(route('mainstay.settings.update'), ['settings' => ['chat' => ['instructions' => $posted]]])->assertSessionHasNoErrors();

        $this->assertSame(ChatPlugin::OWNER_INSTRUCTIONS_MAX, strlen(Mainstay::setting('chat.instructions')));
    }

    private const EVERYDAY = 'light-model-1';

    private const STRONGER = 'strong-model-1';

    private function models(?string $everyday, ?string $stronger): void
    {
        Mainstay::setSetting(ChatPlugin::EVERYDAY_MODEL, $everyday ?? '');
        Mainstay::setSetting(ChatPlugin::STRONGER_MODEL, $stronger ?? '');
    }

    /** @return list<string> the model each request to the provider carried */
    private function requestedModels(): array
    {
        return array_map(fn (array $pair) => $pair[0]->data()['model'], Http::recorded()->all());
    }

    private function toolsOffered(int $request): array
    {
        return array_column(Http::recorded()[$request][0]->data()['tools'] ?? [], 'name');
    }

    private function handOverCall(string $id = 'toolu_h'): array
    {
        return [$id => [HandOver::NAME, (object) []]];
    }

    #[Test]
    public function with_neither_model_set_the_default_model_runs_and_no_hand_over_is_offered(): void
    {
        $this->signIn();
        $this->models(null, null);
        $this->provider([$this->turn('Hello.')]);

        $this->events($this->say('Hi there'));

        $this->assertSame([app(AiManager::class)->instance('anthropic')->defaultTextModel()], $this->requestedModels());
        $this->assertNotContains(HandOver::NAME, $this->toolsOffered(0));
        $this->assertStringNotContainsString('hand-over', $this->sentInstructions());
    }

    /** @return array<string, array{?string, ?string}> */
    public static function oneModelSet(): array
    {
        return ['only everyday' => [self::EVERYDAY, null], 'only stronger' => [null, self::STRONGER]];
    }

    #[Test]
    #[DataProvider('oneModelSet')]
    public function with_one_model_set_it_runs_everything_and_nothing_is_handed_over(?string $everyday, ?string $stronger): void
    {
        $this->signIn();
        $this->models($everyday, $stronger);
        $this->provider([$this->turn('Hello.')]);

        $this->events($this->say('Hi there'));

        $this->assertSame([$everyday ?? $stronger], $this->requestedModels());
        $this->assertNotContains(HandOver::NAME, $this->toolsOffered(0));
        $this->assertStringNotContainsString('hand-over', $this->sentInstructions());
    }

    #[Test]
    public function the_same_model_twice_is_one_model_with_nothing_to_hand_over_to(): void
    {
        $this->signIn();
        $this->models(self::EVERYDAY, self::EVERYDAY);
        $this->provider([$this->turn('Hello.')]);

        $this->events($this->say('Hi'));

        $this->assertSame([self::EVERYDAY], $this->requestedModels());
        $this->assertNotContains(HandOver::NAME, $this->toolsOffered(0));
    }

    #[Test]
    public function with_both_set_a_message_starts_on_the_everyday_model_and_offers_the_hand_over(): void
    {
        $this->signIn();
        $this->models(self::EVERYDAY, self::STRONGER);
        $this->provider([$this->turn('Hello.')]);

        $this->events($this->say('Hi there'));

        $this->assertSame([self::EVERYDAY], $this->requestedModels());
        $this->assertContains(HandOver::NAME, $this->toolsOffered(0));
        $this->assertStringContainsString('call hand-over once', $this->sentInstructions());
    }

    #[Test]
    public function after_a_hand_over_the_same_turn_continues_on_the_stronger_model_once_and_the_next_message_starts_light_again(): void
    {
        $this->signIn();
        $this->models(self::EVERYDAY, self::STRONGER);
        $this->provider([
            $this->turn('This is bigger.', $this->handOverCall()),
            $this->turn('Trying again.', $this->handOverCall('toolu_h2')),
            $this->turn('Done.'),
            $this->turn('Next.'),
        ]);

        $first = $this->say('Rebuild the page');
        $events = $this->events($first);

        $this->assertSame([self::EVERYDAY, self::STRONGER, self::STRONGER], array_slice($this->requestedModels(), 0, 3));
        $this->assertSame([HandOver::NAME, HandOver::NAME], array_column($this->ofType($events, 'tool_call'), 'tool_name'));
        $this->assertContains(HandOver::NAME, $this->toolsOffered(1));
        $results = array_column($this->ofType($events, 'tool_result'), 'result');
        $this->assertStringContainsString('stronger model continues', $results[0]);
        $this->assertStringContainsString('already handed over', $results[1]);
        $this->assertStringEndsWith('Done.', implode('', array_column($this->ofType($events, 'text_delta'), 'delta')));

        $this->events($this->say('And another thing', $this->conversation($first)));

        $this->assertSame(self::EVERYDAY, $this->requestedModels()[3]);
    }

    #[Test]
    public function an_approval_resume_continues_on_the_model_that_asked_for_the_write(): void
    {
        $this->signIn();
        $id = $this->essay();
        $this->models(self::EVERYDAY, self::STRONGER);
        $write = fn (string $call) => [$call => ['update-entry', ['type' => 'essay', 'id' => $id, 'data' => ['title' => 'New']]]];
        $this->provider([
            $this->turn('Bigger.', $this->handOverCall()),
            $this->turn('Writing.', $write('toolu_w')),
            $this->turn('Written.'),
            $this->turn('Writing.', $write('toolu_x')),
            $this->turn('Written.'),
        ]);

        $handedOver = $this->say('Retitle the essay carefully');
        $this->events($handedOver);
        $this->events($this->decide($this->conversation($handedOver), ['toolu_w' => true]));

        $this->assertSame([self::EVERYDAY, self::STRONGER, self::STRONGER], array_slice($this->requestedModels(), 0, 3));
        $this->assertSame('New', $this->title($id));

        $light = $this->say('Retitle it again');
        $this->events($light);
        $this->events($this->decide($this->conversation($light), ['toolu_x' => true]));

        $this->assertSame([self::EVERYDAY, self::EVERYDAY], array_slice($this->requestedModels(), 3, 2));
    }

    #[Test]
    public function a_failure_during_the_stronger_run_is_scrubbed_like_any_other(): void
    {
        Exceptions::fake();
        $this->signIn();
        $this->models(self::EVERYDAY, self::STRONGER);
        Http::fake(['api.anthropic.com/*' => Http::sequence()
            ->push($this->turn('Bigger.', $this->handOverCall()), 200, ['Content-Type' => 'text/event-stream'])
            ->push(['error' => ['message' => 'bad key sk-test-leaked for strong-model-1']], 401)]);

        $response = $this->say('Rebuild the page');
        $events = $this->events($response);

        $this->assertStringContainsString('The provider rejected the request (401)', end($events)['message']);
        $this->assertStringNotContainsString('sk-test', $response->streamedContent());
        $this->assertStringNotContainsString(self::STRONGER, $response->streamedContent());
        Exceptions::assertReportedCount(1);
        Exceptions::assertReported(ProviderFailed::class);
    }

    #[Test]
    public function the_settings_pick_from_the_text_providers_models_and_keep_a_saved_custom_id(): void
    {
        Http::fake(['api.anthropic.com/*' => Http::response(['data' => [['id' => 'claude-haiku-5-5'], ['id' => 'claude-sonnet-5-5']]])]);
        Mainstay::setSetting(ChatPlugin::STRONGER_MODEL, 'my-own-model');
        $this->signIn(['manage_settings']);

        $page = $this->get(route('mainstay.settings'))->assertOk();

        $page->assertSee('data-model-picker', false)->assertSee('<option value="claude-haiku-5-5"', false)->assertSee('<option value="my-own-model" selected', false)->assertSee('Custom...');
        $page->assertSee('name="settings[chat][everyday_model]"', false)->assertSee('name="settings[chat][stronger_model]"', false);
        $this->assertStringNotContainsString('sk-test', $page->getContent());
        Http::assertSentCount(1);
    }

    #[Test]
    public function without_a_list_the_settings_keep_the_text_input_and_say_why(): void
    {
        config(['ai.providers.anthropic.key' => null]);
        Http::fake();
        $this->signIn(['manage_settings']);

        $this->get(route('mainstay.settings'))->assertOk()->assertSee('No key for Anthropic yet')->assertSee('name="settings[chat][everyday_model]"', false);
        Http::assertNothingSent();
    }

    #[Test]
    public function the_models_are_owner_settings_checked_like_the_connectors_model_field(): void
    {
        Http::fake(['api.anthropic.com/*' => Http::response(['data' => [['id' => 'claude-haiku-5-5']]])]);
        $this->signIn(['manage_settings']);
        $post = fn (array $chat) => $this->post(route('mainstay.settings.update'), ['settings' => ['chat' => $chat]]);

        $this->get(route('mainstay.settings'))->assertOk()->assertSeeInOrder(['Chat', 'Model for everyday requests', 'Model for larger edits'])->assertSee('Connectors screen');

        $post(['everyday_model' => '  claude-haiku-5-5 ', 'stronger_model' => 'anthropic/claude-sonnet-5.5'])->assertSessionHasNoErrors();
        $this->assertSame('claude-haiku-5-5', Mainstay::setting(ChatPlugin::EVERYDAY_MODEL));

        foreach (['has space', '<b>x</b>', str_repeat('m', 256)] as $bad) {
            $post(['everyday_model' => $bad])->assertSessionHasErrors('settings.chat.everyday_model');
            $post(['stronger_model' => $bad])->assertSessionHasErrors('settings.chat.stronger_model');
        }

        $post(['everyday_model' => str_repeat('m', 255), 'stronger_model' => ''])->assertSessionHasNoErrors();
    }

    #[Test]
    public function the_models_are_seen_and_written_only_with_manage_settings(): void
    {
        $this->signIn(['use_chat']);

        $this->post(route('mainstay.settings.update'), ['settings' => ['chat' => ['everyday_model' => 'mine']]])->assertNotFound();
        $this->get(route('mainstay.settings'))->assertNotFound();

        $this->assertSame('', Mainstay::setting(ChatPlugin::EVERYDAY_MODEL));
    }

    #[Test]
    public function a_stored_model_that_is_not_a_model_id_is_ignored(): void
    {
        foreach ([['not', 'text'], 'has space', str_repeat('m', 256), 7] as $bad) {
            $this->models(null, null);
            Mainstay::setSetting(ChatPlugin::EVERYDAY_MODEL, $bad);
            Mainstay::setSetting(ChatPlugin::STRONGER_MODEL, self::STRONGER);

            $this->assertSame(self::STRONGER, (new ChatAgent)->model());
            $this->assertNotContains(HandOver::NAME, array_map(fn ($tool) => ToolNameResolver::resolve($tool), [...(new ChatAgent)->tools()]));
        }
    }

    #[Test]
    public function the_hand_over_is_no_mcp_tool_and_never_waits_for_approval(): void
    {
        $this->models(self::EVERYDAY, self::STRONGER);
        $tool = collect((new ChatAgent)->tools())->first(fn ($tool) => $tool instanceof HandOver);

        $this->assertNotNull($tool);
        $this->assertNotInstanceOf(McpToolAdapter::class, $tool);
        $this->assertNotInstanceOf(Approvable::class, $tool);
        $this->assertNotContains(HandOver::NAME, array_map(fn (McpToolAdapter $each) => $each->name(), ChatTools::all()));
        $this->assertCount(count(Server::TOOLS) + 1, [...(new ChatAgent)->tools()]);
    }
}
