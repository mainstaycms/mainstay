<?php

namespace Mainstay\Tests;

use Carbon\CarbonImmutable;
use Illuminate\Database\QueryException;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Event;
use Illuminate\Support\Facades\Gate;
use Illuminate\Support\Str;
use Illuminate\Testing\TestResponse;
use Illuminate\Validation\ValidationException;
use Mainstay\Api\Operations;
use Mainstay\Auth\Role;
use Mainstay\Auth\Token;
use Mainstay\Auth\User;
use Mainstay\Events\Saved;
use Mainstay\Facades\Mainstay;
use Mainstay\Tests\Fixtures\Api\Colophon;
use Mainstay\Tests\Fixtures\Api\Essay;
use Mainstay\Tests\Fixtures\Api\Essayist;
use Mainstay\Tests\Fixtures\Api\Plate;
use Mainstay\Tests\Fixtures\Guide;
use Mainstay\Tests\Fixtures\Linked\Genre;
use Mainstay\Tests\Fixtures\Linked\Person;
use Mainstay\Tests\Fixtures\Linked\Story;
use Mainstay\Tests\Fixtures\Policies\HoldingPolicy;
use Mainstay\Tests\Fixtures\Policies\OpenPolicy;
use Mainstay\Tests\Fixtures\Required\Imprint;
use Mainstay\Tests\Fixtures\Required\Lede;
use Mainstay\Tests\Fixtures\Required\Shade;
use Mainstay\Tests\Fixtures\Signed\Banner;
use PHPUnit\Framework\Attributes\Test;
use ReflectionProperty;

/*
 | The phase 13 check over HTTP: who reads what with no token and with one,
 | a token holding no more than it was given nor than its account holds,
 | the payload -- moments, images, relations by depth, blocks -- held to the
 | schema /schema serves, and the writes, drafts among them, refused as the
 | admin's are.
 */
class ApiTest extends DatabaseTestCase
{
    private const API = '/api/mainstay';

    private int $made = 0;

    protected function setUp(): void
    {
        parent::setUp();

        $this->declare(Essay::class, Essayist::class, Colophon::class, Person::class, Story::class, Genre::class, Banner::class);
        $this->artisan('mainstay:sync')->assertSuccessful();
    }

    private function user(array $capabilities = []): User
    {
        $n = ++$this->made;
        $role = Role::query()->create(['name' => "role-{$n}", 'capabilities' => $capabilities]);

        return User::query()->create(['name' => "Ada {$n}", 'email' => "ada-{$n}@example.com", 'password' => 'correct horse battery', 'role_id' => $role->id]);
    }

    /* A token's secret, for an account holding `$held`. */
    private function token(array $capabilities = [], array $held = ['*'], ?User $user = null): string
    {
        return Mainstay::tokens()->issue(($user ?? $this->user($held))->id, 'Build', $capabilities, overrideAccess: true)[1];
    }

    private static function bearer(?string $secret): array
    {
        return $secret === null ? [] : ['Authorization' => "Bearer {$secret}"];
    }

    private function read(string $path, ?string $secret = null): TestResponse
    {
        return $this->getJson(self::API.$path, self::bearer($secret));
    }

    /* An image row, as RelationTest writes one. */
    private function image(string $visibility = 'public'): int
    {
        return DB::table('mainstay_media')->insertGetId([
            'hash' => hash('sha256', Str::random()), 'type' => 'image/png', 'name' => 'cover.png', 'bytes' => 1, 'width' => 64, 'height' => 64,
            'focal_x' => 50, 'focal_y' => 50, 'alt' => json_encode(['en' => 'A cover']), 'visibility' => $visibility,
            'created_at' => '2026-10-07 00:00:00', 'updated_at' => '2026-10-07 00:00:00',
        ]);
    }

    private function document(string $visibility): int
    {
        return DB::table('mainstay_media')->insertGetId([
            'hash' => hash('sha256', Str::random()), 'type' => 'application/pdf', 'name' => 'plan.pdf', 'bytes' => 1, 'width' => 0, 'height' => 0,
            'focal_x' => 50, 'focal_y' => 50, 'alt' => '[]', 'visibility' => $visibility,
            'created_at' => '2026-10-07 00:00:00', 'updated_at' => '2026-10-07 00:00:00',
        ]);
    }

    /* An essay pointing at everything it can: its author, anyone may read;
       a person and a genre, and a story two blocks down, only a token may. */
    private function essay(array $data = []): Essay
    {
        $n = ++$this->made;
        $author = Mainstay::create(Essayist::class, ['title' => 'Ada', 'slug' => "ada-{$n}"], overrideAccess: true);
        $person = Mainstay::create(Person::class, ['title' => 'Grace', 'slug' => "grace-{$n}"], overrideAccess: true);
        $genre = Mainstay::create(Genre::class, ['title' => 'Noir', 'slug' => "noir-{$n}"], overrideAccess: true);
        $story = Mainstay::create(Story::class, ['title' => 'Told', 'slug' => "told-{$n}"], overrideAccess: true);

        return Mainstay::create(Essay::class, [
            'title' => 'On tokens', 'slug' => "on-tokens-{$n}", 'publishedAt' => '2026-09-10 08:30:00+02:00',
            'cover' => $this->image(), 'author' => $author->id,
            'picks' => [['type' => 'essayist', 'id' => $author->id], ['type' => 'person', 'id' => $person->id]],
            'genres' => [$genre->id], 'note' => 'Quiet',
            'body' => ['type' => 'doc', 'content' => [['type' => 'paragraph', 'content' => [['type' => 'text', 'text' => 'Hello']]]]],
            'content' => ['type' => 'doc', 'content' => [['type' => 'block', 'attrs' => ['type' => 'shelf'], 'content' => [['type' => 'block', 'attrs' => ['type' => 'spine', 'data' => ['story' => $story->id]]]]]]],
            ...$data,
        ], overrideAccess: true);
    }

    #[Test]
    public function nobody_reads_only_the_types_marked_public_read(): void
    {
        $essay = $this->essay();

        $this->read('/entries/essay')->assertOk()->assertJsonPath('data.0.id', $essay->id)->assertJsonPath('meta.total', 1);
        $this->read('/entries/person')->assertUnauthorized()->assertHeader('WWW-Authenticate', 'Bearer');
        $this->read('/globals/banner')->assertUnauthorized();
        $this->read('/globals/colophon')->assertNotFound();
        $this->assertSame(['essay', 'essayist', 'colophon'], array_column($this->read('/types')->json('data'), 'handle'));
        $this->read('/types/person')->assertUnauthorized();

        $this->assertSame(['essay', 'essayist', 'colophon', 'person', 'story', 'genre', 'banner'], array_column($this->read('/types', $this->token())->json('data'), 'handle'));
    }

    #[Test]
    public function a_relation_to_several_types_names_only_the_types_the_caller_may_read(): void
    {
        $essay = $this->essay();
        $secret = $this->token();
        $reference = fn (array $definition) => $definition['properties']['picks']['items']['anyOf'][0]['properties']['type'];

        foreach (['/schema', '/types', '/types/essay'] as $path) {
            foreach (['person', 'story', 'genre', 'banner'] as $private) {
                $this->assertStringNotContainsString("\"{$private}\"", $this->read($path)->assertOk()->getContent(), "{$path} names {$private} to nobody.");
            }
        }

        /* Still handed out, as any string. */
        $this->assertSame(['type' => 'string'], $this->read('/types/essay')->json('input.properties.picks.items.properties.type'));
        $this->assertSame(['type' => 'string'], $reference($this->read('/schema')->json('$defs.essay')));
        $read = json_decode($this->read("/entries/essay/{$essay->id}")->assertOk()->getContent(), false);
        $this->assertSame('person', $read->picks[1]->type);
        $this->assertNull(self::mismatch($read, ($defs = $this->read('/schema')->json('$defs'))['essay'], $defs, 'essay'));

        $this->assertSame(['enum' => ['essayist', 'person']], $this->read('/types/essay', $secret)->json('input.properties.picks.items.properties.type'));
        $this->assertSame(['enum' => ['essayist', 'person']], $reference($this->read('/schema', $secret)->json('$defs.essay')));
    }

    #[Test]
    public function what_only_a_token_reads_is_its_id_to_nobody(): void
    {
        $essay = $this->essay();
        $secret = $this->token();

        $public = $this->read("/entries/essay/{$essay->id}")->assertOk();
        $this->assertSame('Ada', $public->json('author.title'));
        $this->assertSame('Ada', $public->json('picks.0.title'));
        $this->assertSame(['type' => 'person', 'id' => $essay->picks[1]->id], $public->json('picks.1'));
        $this->assertSame([$essay->genres[0]->id], $public->json('genres'));
        $this->assertIsInt($public->json('content.content.0.content.0.attrs.data.story'));
        $this->assertEquals((object) [], json_decode($public->getContent())->content->content[0]->attrs->data, 'A block with no fields has data all the same.');

        $read = $this->read("/entries/essay/{$essay->id}", $secret)->assertOk();
        $this->assertSame('Grace', $read->json('picks.1.title'));
        $this->assertSame('Noir', $read->json('genres.0.title'));
        $this->assertSame('Told', $read->json('content.content.0.content.0.attrs.data.story.title'));
    }

    #[Test]
    public function a_restricted_image_or_file_is_its_id_to_nobody_wherever_it_is_held_and_signed_to_a_token(): void
    {
        $this->declare(Essay::class, Essayist::class, Colophon::class, Person::class, Story::class, Genre::class, Banner::class, Plate::class);
        $this->artisan('mainstay:sync')->assertSuccessful();
        $cover = $this->image('restricted');
        $essay = $this->essay(['cover' => $cover]);
        Mainstay::update(Essayist::class, $essay->author->id, ['essays' => [$essay->id]], overrideAccess: true);
        $shown = $this->image('restricted');
        $open = $this->image();
        $leaflet = $this->document('restricted');
        $plate = Mainstay::create(Plate::class, [
            'title' => 'Plate', 'slug' => 'plate', 'leaflet' => $leaflet,
            'content' => ['type' => 'doc', 'content' => [
                ['type' => 'block', 'attrs' => ['type' => 'figure', 'data' => ['image' => $shown]]],
                ['type' => 'block', 'attrs' => ['type' => 'figure', 'data' => ['image' => $open]]],
            ]],
        ], overrideAccess: true);
        $secret = $this->token();

        foreach ([0, 1] as $depth) {
            $this->assertSame($cover, $this->read("/entries/essay/{$essay->id}?depth={$depth}")->json('cover'));
        }
        $this->assertSame($cover, $this->read('/entries/essay')->json('data.0.cover'));
        $this->assertSame($cover, $this->read("/entries/essayist/{$essay->author->id}")->json('essays.0.cover'));
        $public = $this->read("/entries/plate/{$plate->id}")->assertOk();
        $this->assertSame($leaflet, $public->json('leaflet'));
        $this->assertSame($shown, $public->json('content.content.0.attrs.data.image'));
        $this->assertStringNotContainsString('signature=', $public->json('content.content.1.attrs.data.image.sizes.thumb.src'), 'A public image is whole to nobody.');

        $this->assertStringContainsString('signature=', $this->read("/entries/essay/{$essay->id}", $secret)->json('cover.sizes.card.src'));
        $this->assertStringContainsString('signature=', $this->read('/entries/essay', $secret)->json('data.0.cover.sizes.card.src'));
        $this->assertStringContainsString('signature=', $this->read("/entries/essayist/{$essay->author->id}", $secret)->json('essays.0.cover.sizes.card.src'));
        $read = $this->read("/entries/plate/{$plate->id}", $secret)->assertOk();
        $this->assertStringContainsString('signature=', $read->json('leaflet.url'));
        $this->assertStringContainsString('signature=', $read->json('content.content.0.attrs.data.image.sizes.thumb.src'));
    }

    /*
     | Every route naming a type, with what could otherwise be judged before
     | whether nobody reads it: a bad locale, a depth too deep, a bad sort or
     | where, a body that is not JSON, the shape of what names a draft.
     */
    private const NAMING_A_TYPE = [
        ['GET', '/types/{type}', null],
        ['GET', '/entries/{type}', null],
        ['GET', '/entries/{type}?locale=de', null],
        ['GET', '/entries/{type}?depth=9', null],
        ['GET', '/entries/{type}?sort=nope', null],
        ['GET', '/entries/{type}?where={"nope":1}', null],
        ['GET', '/entries/{type}/1', null],
        ['GET', '/entries/{type}/1?locale=de&depth=9', null],
        ['POST', '/entries/{type}', '{"data":{"title":"x"}}'],
        ['POST', '/entries/{type}', '{"data":{"title":"x"},"locale":"de"}'],
        ['POST', '/entries/{type}', '{not json'],
        ['PATCH', '/entries/{type}/1', '{"data":{"title":"x"}}'],
        ['PATCH', '/entries/{type}/1', '{"data":{"title":"x"},"locale":"de"}'],
        ['DELETE', '/entries/{type}/1', null],
        ['GET', '/globals/{type}', null],
        ['GET', '/globals/{type}?locale=de&depth=9', null],
        ['PUT', '/globals/{type}', '{"data":{"text":"x"},"locale":"en"}'],
        ['GET', '/drafts?type={type}', null],
        ['GET', '/drafts?type={type}&entry=1&locale=de', null],
        ['POST', '/drafts', '{"type":"{type}","data":{"title":"x"}}'],
        ['POST', '/drafts', '{"type":"{type}","entry":1,"data":{"title":"x"},"locale":"de"}'],
    ];

    /* What a caller is answered, but for the moment it was answered at. */
    private function answer(string $method, string $path, ?string $body, ?string $secret = null): array
    {
        $server = ['HTTP_ACCEPT' => 'application/json', ...($body === null ? [] : ['CONTENT_TYPE' => 'application/json']), ...($secret === null ? [] : ['HTTP_AUTHORIZATION' => "Bearer {$secret}"])];
        $response = $this->call($method, self::API.$path, server: $server, content: $body);
        $headers = $response->headers->all();
        unset($headers['date']);

        return [$response->getStatusCode(), $headers, $response->getContent()];
    }

    #[Test]
    public function nobody_is_answered_a_type_it_may_not_read_exactly_as_one_there_is_not(): void
    {
        foreach (self::NAMING_A_TYPE as [$method, $path, $body]) {
            $named = fn (string $handle) => [$method, str_replace('{type}', $handle, $path), $body === null ? null : str_replace('{type}', $handle, $body)];
            $none = $this->answer(...$named('nothing'));

            $this->assertSame(401, $none[0], "{$method} {$path}");
            $this->assertSame(['message' => Operations::NOBODY], json_decode($none[2], true));
            $this->assertSame(['Bearer'], $none[1]['www-authenticate']);

            foreach (['person', 'story', 'genre', 'banner'] as $handle) {
                $this->assertSame($none, $this->answer(...$named($handle)), "{$method} {$path} {$handle}");
            }
        }

        $this->assertSame(0, DB::table('person')->count());
        $this->assertSame(0, DB::table('mainstay_drafts')->count());
    }

    #[Test]
    public function a_token_and_nobody_on_a_public_type_are_still_told_what_is_not_there(): void
    {
        $secret = $this->token();

        $this->read('/types/nothing', $secret)->assertNotFound();
        $this->read('/entries/nothing', $secret)->assertNotFound();
        $this->read('/globals/person', $secret)->assertNotFound();
        $this->postJson(self::API.'/drafts', ['type' => 'nothing', 'data' => []], self::bearer($secret))->assertNotFound();
        $this->read('/globals/essay')->assertNotFound()->assertHeaderMissing('WWW-Authenticate');
        $this->read('/entries/colophon')->assertNotFound();
        $this->read('/entries/essay/999')->assertNotFound();
    }

    #[Test]
    public function a_path_into_a_type_nobody_reads_is_not_there_to_nobody(): void
    {
        $person = Mainstay::create(Person::class, ['title' => 'Grace', 'slug' => 'grace'], overrideAccess: true);

        $this->read('/path?uri=/people/grace')->assertNotFound();
        $this->read('/path?uri=/people/grace', $this->token())->assertOk()->assertJsonPath('id', $person->id)->assertJsonPath('type', 'person');
    }

    #[Test]
    public function a_path_given_as_a_list_or_not_in_utf8_finds_nothing(): void
    {
        Mainstay::create(Person::class, ['title' => 'Grace', 'slug' => 'grace'], overrideAccess: true);
        $secret = $this->token();

        $this->read('/path?uri[]=/people/grace', $secret)->assertNotFound();
        $this->read('/path?uri[]=/people/grace&uri[]=/people/ada', $secret)->assertNotFound();
        $this->read('/path?uri=%ff', $secret)->assertNotFound();
        $this->read('/path?uri=/people/%ff', $secret)->assertNotFound();
        $this->read('/path?uri[]=/people/grace&locale=de', $secret)->assertUnprocessable();
    }

    #[Test]
    public function nobody_never_reads_an_internal_field_whatever_the_policy_says(): void
    {
        Gate::policy(Essay::class, OpenPolicy::class);
        $essay = $this->essay();

        $this->assertArrayNotHasKey('note', $this->read("/entries/essay/{$essay->id}")->json());
        $this->assertArrayNotHasKey('note', $this->read('/schema')->json('$defs.essay.properties'));
        $this->assertArrayNotHasKey('note', $this->read('/types/essay')->json('input.properties'));
        $this->assertSame('Quiet', $this->read("/entries/essay/{$essay->id}", $this->token())->json('note'));
    }

    #[Test]
    public function nobody_writes_nothing_and_an_unknown_token_is_refused(): void
    {
        $this->postJson(self::API.'/entries/essay', ['data' => ['title' => 'Mine', 'slug' => 'mine']])
            ->assertUnauthorized()->assertHeader('WWW-Authenticate', 'Bearer');
        $this->assertSame(0, DB::table('essay')->count());

        $this->read('/entries/essay', 'mst_'.Str::random(48))->assertUnauthorized()->assertHeader('WWW-Authenticate', 'Bearer');
        $this->read('/entries/essay', 'not-even-ours')->assertUnauthorized();
    }

    #[Test]
    public function a_token_holds_only_what_it_was_given(): void
    {
        $user = $this->user(['edit_essays', 'publish_essays']);
        $drafts = $this->token(['edit_essays'], user: $user);
        $publishes = $this->token(['edit_essays', 'publish_essays'], user: $user);
        $write = ['data' => ['title' => 'Mine', 'slug' => 'mine']];

        $this->postJson(self::API.'/entries/essay', $write, self::bearer($drafts))->assertForbidden();
        $this->postJson(self::API.'/drafts', ['type' => 'essay', ...$write], self::bearer($drafts))->assertOk();
        $this->postJson(self::API.'/entries/essay', $write, self::bearer($publishes))->assertCreated()->assertJsonPath('title', 'Mine');
    }

    #[Test]
    public function a_token_sees_internal_fields_only_holding_what_shows_them(): void
    {
        $essay = $this->essay();
        $user = $this->user(['edit_essays']);
        $reads = $this->token(user: $user);
        $edits = $this->token(['edit_essays'], user: $user);

        $this->assertArrayNotHasKey('note', $this->read("/entries/essay/{$essay->id}", $reads)->json());
        $this->assertSame('Quiet', $this->read("/entries/essay/{$essay->id}", $edits)->json('note'));

        /* What the account no longer holds, its tokens no longer do. */
        $user->role->update(['capabilities' => []]);
        $this->assertArrayNotHasKey('note', $this->read("/entries/essay/{$essay->id}", $edits)->json());
    }

    #[Test]
    public function a_host_policy_asking_holds_is_bound_by_the_token(): void
    {
        Gate::policy(Essay::class, HoldingPolicy::class);
        $essay = $this->essay();
        $user = $this->user(['edit_essays']);

        $this->assertArrayNotHasKey('note', $this->read("/entries/essay/{$essay->id}", $this->token(user: $user))->json());
        $this->assertSame('Quiet', $this->read("/entries/essay/{$essay->id}", $this->token(['edit_essays'], user: $user))->json('note'));
    }

    #[Test]
    public function a_revoked_token_and_one_whose_account_is_deleted_are_refused(): void
    {
        $user = $this->user();
        [$token, $secret] = Mainstay::tokens()->issue($user->id, 'Build', [], overrideAccess: true);
        $this->read('/entries/essay', $secret)->assertOk();

        Mainstay::tokens()->revoke($token->id, overrideAccess: true);
        $this->read('/entries/essay', $secret)->assertUnauthorized();

        $other = $this->token(user: $user);
        $user->delete();
        $this->assertSame(0, Token::query()->count());
        $this->read('/entries/essay', $other)->assertUnauthorized();
    }

    #[Test]
    public function a_token_is_stamped_used_once_a_minute_at_most(): void
    {
        $this->travelTo(CarbonImmutable::parse('2026-11-02 10:00:00'));
        $secret = $this->token();
        $this->assertNull(Token::query()->sole()->last_used_at);

        $this->read('/entries/essay', $secret);
        $this->assertSame('2026-11-02 10:00:00', Token::query()->sole()->last_used_at->format('Y-m-d H:i:s'));

        $this->travel(30)->seconds();
        $this->read('/entries/essay', $secret);
        $this->assertSame('2026-11-02 10:00:00', Token::query()->sole()->last_used_at->format('Y-m-d H:i:s'));

        $this->travel(31)->seconds();
        $this->read('/entries/essay', $secret);
        $this->assertSame('2026-11-02 10:01:01', Token::query()->sole()->last_used_at->format('Y-m-d H:i:s'));
    }

    #[Test]
    public function a_document_is_written_as_sent_with_the_spaces_around_its_text(): void
    {
        $words = [['type' => 'text', 'text' => 'Hello '], ['type' => 'text', 'text' => 'world', 'marks' => [['type' => 'strong']]], ['type' => 'text', 'text' => ' ']];
        $body = ['type' => 'doc', 'content' => [['type' => 'paragraph', 'content' => $words]]];

        $made = $this->postJson(self::API.'/entries/essay', ['data' => ['title' => ' Spaced ', 'slug' => 'spaced', 'body' => $body]], self::bearer($this->token(['*'])))
            ->assertCreated()
            ->assertJsonPath('title', 'Spaced');

        /* assertEquals: MySQL's JSON column reorders an object's keys. */
        $this->assertEquals($body, $made->json('body'));

        $draft = $this->postJson(self::API.'/drafts', ['type' => 'essay', 'data' => ['title' => 'Drafted', 'slug' => 'drafted', 'body' => $body]], self::bearer($this->token(['*'])))
            ->assertOk();

        $this->assertEquals($body, $draft->json('entry.body'));
    }

    #[Test]
    public function a_content_naming_blocks_keeps_its_text_as_sent_and_strips_its_blocks_fields(): void
    {
        $this->declare(Essay::class, Essayist::class, Colophon::class, Person::class, Story::class, Genre::class, Banner::class, Guide::class);
        $this->artisan('mainstay:sync')->assertSuccessful();
        $paragraph = fn (string $text) => ['type' => 'paragraph', 'content' => [['type' => 'text', 'text' => $text]]];
        $note = ['type' => 'doc', 'content' => [$paragraph(' Kept ')]];
        $content = ['type' => 'doc', 'content' => [
            $paragraph('Hello '),
            ['type' => 'block', 'attrs' => ['id' => ' c1 ', 'type' => 'callout', 'data' => ['heading' => '  Heads up  ', 'text' => $note]]],
            ['type' => 'block', 'attrs' => ['id' => 'p1', 'type' => 'panel', 'data' => []], 'content' => [
                $paragraph(' inside '),
                ['type' => 'block', 'attrs' => ['id' => 's1', 'type' => 'slide', 'data' => ['title' => ' Slid ']]],
            ]],
        ]];
        $headers = self::bearer($this->token(['*']));

        $written = [
            $this->postJson(self::API.'/entries/guide', ['data' => ['title' => 'Blocks', 'slug' => 'blocks', 'content' => $content]], $headers)->assertCreated()->json('content'),
            $this->postJson(self::API.'/drafts', ['type' => 'guide', 'data' => ['title' => 'Drafted', 'slug' => 'drafted', 'content' => $content]], $headers)->assertOk()->json('entry.content'),
        ];

        foreach ($written as $stored) {
            $this->assertSame('Hello ', $stored['content'][0]['content'][0]['text']);
            $this->assertSame(['c1', 'Heads up'], [$stored['content'][1]['attrs']['id'], $stored['content'][1]['attrs']['data']['heading']]);
            /* assertEquals: MySQL's JSON column and a draft reorder an object's keys. */
            $this->assertEquals($note, $stored['content'][1]['attrs']['data']['text']);
            $this->assertSame(' inside ', $stored['content'][2]['content'][0]['content'][0]['text']);
            $this->assertSame('Slid', $stored['content'][2]['content'][1]['attrs']['data']['title']);
        }
    }

    #[Test]
    public function documents_larger_than_a_sort_buffer_are_listed(): void
    {
        /* Past MySQL's default sort_buffer_size, 256 KiB. */
        $body = ['type' => 'doc', 'content' => [['type' => 'paragraph', 'content' => [['type' => 'text', 'text' => str_repeat('long ', 120000)]]]]];
        [$first, $second] = array_map(fn (string $title) => $this->essay(['title' => $title, 'body' => $body])->id, ['Alpha', 'Beta']);
        $secret = $this->token(['*']);

        $this->assertSame([$first, $second], $this->read('/entries/essay', $secret)->assertOk()->json('data.*.id'));
        $this->assertSame([$second, $first], $this->read('/entries/essay?sort=-title', $secret)->assertOk()->json('data.*.id'));
        $this->read('/entries/essay?sort=-title&perPage=1&page=2', $secret)->assertOk()->assertJsonPath('data.0.id', $first)->assertJsonPath('meta.total', 2);
        $this->read('/entries/essay?where='.urlencode('{"title":"Beta"}'), $secret)->assertOk()->assertJsonPath('data.0.id', $second)->assertJsonPath('meta.total', 1);
        $this->assertSame([$second], Mainstay::find(Essay::class, sort: '-title', limit: 1, overrideAccess: true)->pluck('id')->all());

        /* Another document than the live one, or the draft would not hold it. */
        $body['content'][] = ['type' => 'horizontal_rule'];

        Mainstay::drafts()->save(Essay::class, ['body' => $body], entry: $first, overrideAccess: true);
        Mainstay::drafts()->save(Essay::class, ['body' => $body], entry: $second, overrideAccess: true);

        $this->assertCount(2, Mainstay::drafts()->all(Essay::class, overrideAccess: true));
    }

    /* Text a rich text column may hold that is no document: none of it a
       write stores, each read as null wherever the API reads one. */
    private const NOT_DOCUMENTS = ['42', '"x"', '[]', '{not json', '', '{}', '{"a":1}', '{"type":"paragraph","content":[]}', '{"type":"doc"}', '{"type":"doc","content":5}'];

    #[Test]
    public function a_stored_rich_text_value_that_is_no_document_reads_as_null_wherever_it_is_read(): void
    {
        $secret = $this->token(['*']);
        $essay = $this->essay();
        $other = $this->essay();
        $draft = $this->postJson(self::API.'/drafts', ['type' => 'essay', 'entry' => $essay->id, 'data' => ['title' => 'Drafted']], self::bearer($secret))->assertOk()->json('id');
        $this->putJson(self::API.'/globals/colophon', ['data' => ['aside' => $essay->body->toArray()], 'locale' => 'en'], self::bearer($secret))->assertOk();
        $document = $this->read("/entries/essay/{$other->id}")->json('body');

        foreach (self::NOT_DOCUMENTS as $stored) {
            /* Postgres and MySQL check a json column's JSON themselves. */
            if (json_decode($stored) === null && $stored !== 'null' && in_array(DB::getDriverName(), ['pgsql', 'mysql', 'mariadb'], true)) {
                $this->assertThrows(fn () => DB::table('essay')->where('id', $essay->id)->update(['body' => $stored]), QueryException::class);

                continue;
            }

            DB::table('essay')->where('id', $essay->id)->update(['body' => $stored]);
            DB::table('essay_locales')->where('parent_id', $essay->id)->update(['content' => $stored]);
            DB::table('essayist_locales')->where('parent_id', $essay->author->id)->update(['content' => $stored]);
            DB::table('genre_locales')->where('parent_id', $essay->genres[0]->id)->update(['content' => $stored]);
            DB::table('colophon')->update(['aside' => $stored]);
            $changes = json_decode(DB::table('mainstay_drafts')->where('id', $draft)->value('changes'));
            $changes->fields = (object) [...(array) $changes->fields, 'body' => json_decode($stored) ?? $stored];
            DB::table('mainstay_drafts')->where('id', $draft)->update(['changes' => json_encode($changes)]);

            $read = $this->read("/entries/essay/{$essay->id}?depth=1")->assertOk();
            $this->assertSame([null, null, null], [$read->json('body'), $read->json('content'), $read->json('author.content')], $stored);
            $this->assertSame([null, $document], $this->read('/entries/essay')->assertOk()->json('data.*.body'), $stored);
            $this->assertNull($this->read("/path?uri=/essays/{$essay->slug}")->assertOk()->json('body'), $stored);
            $this->assertNull($this->read("/entries/genre/{$essay->genres[0]->id}", $secret)->assertOk()->json('content'), $stored);
            $this->assertNull($this->read('/globals/colophon')->assertOk()->json('aside'), $stored);
            $this->assertNull($this->read("/drafts/{$draft}", $secret)->assertOk()->json('entry.body'), $stored);
        }

        /* A document is read as it is stored, the one beside it included. */
        $this->assertSame($document, $this->read("/entries/essay/{$other->id}")->assertOk()->json('body'));
    }

    #[Test]
    public function a_required_rich_text_field_holding_no_document_reads_as_null_and_one_the_caller_may_not_see_stays_out(): void
    {
        $this->declare(Lede::class, Shade::class, Imprint::class);
        $this->artisan('mainstay:sync')->assertSuccessful();
        $document = ['type' => 'doc', 'content' => [['type' => 'paragraph']]];
        $secret = $this->token(['*']);
        $shade = Mainstay::create(Shade::class, ['title' => 'Grey', 'gloss' => $document], overrideAccess: true);
        $source = Mainstay::create(Lede::class, ['title' => 'Source', 'slug' => 'source', 'lede' => $document, 'memo' => $document], overrideAccess: true);
        $lede = Mainstay::create(Lede::class, ['title' => 'Lede', 'slug' => 'lede', 'lede' => $document, 'memo' => $document, 'source' => $source->id, 'shades' => [$shade->id]], overrideAccess: true);
        Mainstay::saveGlobal(Imprint::class, ['notice' => $document], locale: 'en', overrideAccess: true);
        $drafted = $this->postJson(self::API.'/drafts', ['type' => 'lede', 'entry' => $lede->id, 'data' => ['title' => 'Drafted']], self::bearer($secret))->assertOk()->json('id');
        /* A draft may hold a required field empty, which reads as none too. */
        $emptied = $this->postJson(self::API.'/drafts', ['type' => 'lede', 'entry' => $source->id, 'data' => ['lede' => null]], self::bearer($secret))->assertOk()->json('id');
        $isNull = fn (array $payload, string $key, string $stored) => $this->assertTrue(array_key_exists($key, $payload) && $payload[$key] === null, "{$key} of {$stored}");

        foreach (['42', '{"type":"doc"}'] as $stored) {
            DB::table('lede')->update(['lede' => $stored, 'memo' => $stored]);
            DB::table('shade')->update(['gloss' => $stored]);
            DB::table('imprint')->update(['notice' => $stored]);

            $read = $this->read("/entries/lede/{$lede->id}?depth=1", $secret)->assertOk()->json();
            $isNull($read, 'lede', $stored);
            $isNull($read, 'memo', $stored);
            $isNull($read['source'], 'lede', $stored);
            $isNull($read['shades'][0], 'gloss', $stored);

            /* Nobody sees no note, which stays out rather than reading as null. */
            $read = $this->read("/entries/lede/{$lede->id}?depth=1")->assertOk()->json();
            $isNull($read, 'lede', $stored);
            $isNull($read['source'], 'lede', $stored);
            $this->assertArrayNotHasKey('memo', $read, $stored);
            $this->assertArrayNotHasKey('memo', $read['source'], $stored);

            foreach ($this->read('/entries/lede')->assertOk()->json('data') as $listed) {
                $isNull($listed, 'lede', $stored);
            }

            $isNull($this->read('/path?uri=/ledes/lede')->assertOk()->json(), 'lede', $stored);
            $isNull($this->read("/entries/shade/{$shade->id}")->assertOk()->json(), 'gloss', $stored);
            $isNull($this->read('/globals/imprint')->assertOk()->json(), 'notice', $stored);

            /* What /schema says of each, required as the fields are. */
            foreach ([null, $secret] as $caller) {
                $defs = $this->read('/schema', $caller)->assertOk()->json('$defs');
                $read = json_decode($this->read("/entries/lede/{$lede->id}?depth=1", $caller)->assertOk()->getContent(), false);
                $this->assertNull(self::mismatch($read, $defs['lede'], $defs, 'lede'), $stored);
                $read = json_decode($this->read('/globals/imprint', $caller)->assertOk()->getContent(), false);
                $this->assertNull(self::mismatch($read, $defs['imprint'], $defs, 'imprint'), $stored);
            }

            $isNull($this->read("/drafts/{$drafted}", $secret)->assertOk()->json('entry'), 'lede', $stored);
            $isNull($this->read("/drafts/{$emptied}", $secret)->assertOk()->json('entry'), 'lede', $stored);
            $isNull(app(Operations::class)->get('lede', $lede->id), 'lede', $stored);

            /* A PHP template still reads the typed property, which stays unset. */
            $this->assertFalse((new ReflectionProperty(Lede::class, 'lede'))->isInitialized(Mainstay::findById(Lede::class, $lede->id)), $stored);
        }
    }

    #[Test]
    public function a_document_nested_past_what_mysql_holds_is_refused_there_naming_its_field(): void
    {
        $headers = self::bearer($this->token(['*']));
        $data = fn (string $slug, int $quotes) => ['data' => ['title' => $slug, 'slug' => $slug, 'body' => self::quoted($quotes)]];

        /* 47 quotes are 100 levels as JSON_DEPTH counts them, which every database takes:
           in the column, and wrapped in a draft's changes and a revision's snapshot. */
        $id = $this->postJson(self::API.'/entries/essay', $data('deep', 47), $headers)->assertCreated()->json('id');
        $draft = $this->postJson(self::API.'/drafts', ['type' => 'essay', 'entry' => $id, 'data' => ['title' => 'Deeper', 'body' => self::quoted(46)]], $headers)->assertOk()->json('id');
        $this->postJson(self::API."/drafts/{$draft}/publish", [], $headers)->assertOk();
        $this->patchJson(self::API."/entries/essay/{$id}", ['data' => ['body' => self::quoted(47)]], $headers)->assertOk();
        $this->patchJson(self::API."/entries/essay/{$id}", ['data' => ['title' => 'Again']], $headers)->assertOk();
        $this->putJson(self::API.'/globals/colophon', ['data' => ['aside' => self::quoted(47)], 'locale' => 'en'], $headers)->assertOk();

        /* The limit itself, 100 lists and objects, and one past it. Plain quotes
           make odd counts alone, so a link's marks and attrs make the even one. */
        $linked = self::quoted(46, ['marks' => [['type' => 'link', 'attrs' => ['href' => '/']]]]);
        $this->postJson(self::API.'/entries/essay', ['data' => ['title' => 'At', 'slug' => 'at', 'body' => $linked]], $headers)->assertCreated();
        $past = $this->postJson(self::API.'/entries/essay', $data('past', 48), $headers);
        DB::getDriverName() === 'mysql' ? $past->assertUnprocessable()->assertJsonValidationErrors('body') : $past->assertCreated();

        $writes = [
            [fn () => $this->postJson(self::API.'/entries/essay', $data('deeper', 60), $headers), 201, 'body'],
            [fn () => $this->patchJson(self::API."/entries/essay/{$id}", ['data' => ['body' => self::quoted(60)]], $headers), 200, 'body'],
            [fn () => $this->postJson(self::API.'/drafts', ['type' => 'essay', ...$data('drafted', 60)], $headers), 200, 'body'],
            [fn () => $this->putJson(self::API.'/globals/colophon', ['data' => ['aside' => self::quoted(60)], 'locale' => 'en'], $headers), 200, 'aside'],
        ];

        foreach ($writes as [$write, $status, $field]) {
            DB::getDriverName() === 'mysql'
                ? $write()->assertUnprocessable()->assertJsonValidationErrors($field)
                : $write()->assertStatus($status);
        }
    }

    #[Test]
    public function a_document_as_deep_as_a_body_carries_is_drafted_published_and_restored(): void
    {
        $headers = self::bearer($this->token(['*']));
        /* The deepest a body holds: {data: {content: ...}}, read at PHP's 512. */
        $deep = self::quoted(252);
        $data = ['title' => 'Deep', 'slug' => 'deep', 'content' => $deep];

        if (DB::getDriverName() === 'mysql') {
            $this->postJson(self::API.'/entries/essay', ['data' => $data], $headers)->assertUnprocessable()->assertJsonValidationErrors('content');
            $this->postJson(self::API.'/drafts', ['type' => 'essay', 'data' => $data], $headers)->assertUnprocessable()->assertJsonValidationErrors('content');

            return;
        }

        $id = $this->postJson(self::API.'/entries/essay', ['data' => $data], $headers)->assertCreated()->json('id');
        $other = self::quoted(252, ['text' => 'drafted']);

        $draft = $this->postJson(self::API.'/drafts', ['type' => 'essay', 'entry' => $id, 'data' => ['content' => $other]], $headers)->assertOk()->json('id');
        $this->assertEquals($other, $this->getJson(self::API."/drafts/{$draft}", $headers)->assertOk()->json('entry.content'));
        $this->assertSame([$draft], Mainstay::drafts()->all(Essay::class, overrideAccess: true)->pluck('id')->all());
        $this->postJson(self::API."/drafts/{$draft}/publish", [], $headers)->assertOk();

        $revision = Mainstay::revisions()->of(Essay::class, $id, overrideAccess: true)->first()->id;
        $restored = Mainstay::revisions()->restore($revision, overrideAccess: true);
        $this->assertEquals($deep, $restored->entry->content->toArray());
        $this->postJson(self::API."/drafts/{$restored->id}/publish", [], $headers)->assertOk();
        $this->assertEquals($deep, $this->read("/entries/essay/{$id}")->assertOk()->json('content'));

        $new = $this->postJson(self::API.'/drafts', ['type' => 'essay', 'data' => [...$data, 'slug' => 'deep-too']], $headers)->assertOk()->json('id');
        $this->postJson(self::API."/drafts/{$new}/publish", [], $headers)->assertOk();
        /* Read past 512: a listing is a level past what a body is, and so past what ->json() decodes. */
        $listed = json_decode($this->read('/entries/essay')->assertOk()->getContent(), true, 1024);
        $this->assertSame(2, $listed['meta']['total']);
    }

    /* Code writes arrays, past any body: one quote more is refused, since a
       list of entries holding it is past what a response encodes. */
    #[Test]
    public function a_document_deeper_than_a_body_carries_is_refused_naming_its_field(): void
    {
        $data = ['title' => 'Deeper', 'slug' => 'deeper', 'content' => self::quoted(253)];

        foreach ([
            fn () => Mainstay::create(Essay::class, $data, overrideAccess: true),
            fn () => Mainstay::drafts()->save(Essay::class, $data, overrideAccess: true),
            /* Plain quotes make odd counts alone: a link's marks and attrs make
               the first count past the limit, an even one. */
            fn () => Mainstay::create(Essay::class, [...$data, 'content' => self::quoted(251, ['marks' => [['type' => 'link', 'attrs' => ['href' => '/']]]])], overrideAccess: true),
        ] as $write) {
            try {
                $write();
                $this->fail('A document this deep was taken.');
            } catch (ValidationException $exception) {
                $this->assertSame(['content'], array_keys($exception->errors()));
            }
        }

        $this->assertSame(0, DB::table('essay')->count() + DB::table('mainstay_drafts')->count());
    }

    #[Test]
    public function a_body_nested_past_what_php_reads_is_refused_naming_its_field(): void
    {
        $headers = ['CONTENT_TYPE' => 'application/json', 'HTTP_ACCEPT' => 'application/json', 'HTTP_AUTHORIZATION' => 'Bearer '.$this->token(['*'])];
        $id = $this->essay()->id;

        foreach ([
            ['POST', '/entries/essay', 'content'],
            ['PATCH', "/entries/essay/{$id}", 'content'],
            ['POST', '/drafts', 'content'],
            ['PUT', '/globals/colophon', 'aside'],
        ] as [$method, $path, $field]) {
            $body = json_encode(['type' => 'essay', 'locale' => 'en', 'data' => ['title' => 'Past', 'slug' => 'past', $field => self::quoted(253)]], depth: 1024);

            $this->call($method, self::API.$path, server: $headers, content: $body)->assertUnprocessable()->assertJsonValidationErrors($field);
        }

        $this->assertSame([1, 0], [DB::table('essay')->count(), DB::table('mainstay_drafts')->count()]);
        $this->read('/globals/colophon')->assertNotFound();
    }

    #[Test]
    public function a_read_embedding_the_deepest_document_is_answered_at_every_depth(): void
    {
        /* The deepest each database takes. */
        $deep = self::quoted(DB::getDriverName() === 'mysql' ? 47 : 252);
        $essay = $this->essay(['body' => $deep, 'content' => $deep]);
        $author = $essay->author->id;
        Mainstay::update(Essayist::class, $author, ['essays' => [$essay->id]], overrideAccess: true);
        $headers = self::bearer($this->token(['*']));
        /* Past ->json(), which decodes no deeper than 512. */
        $answered = fn (TestResponse $response) => json_decode($response->assertOk()->getContent(), true, 100_000, JSON_THROW_ON_ERROR);

        /* At depth 3: the essay, its author, the author's essays, their author. */
        foreach ([0, 1, 2, 3] as $depth) {
            foreach (['essay' => $essay->id, 'essayist' => $author] as $type => $id) {
                $answered($this->getJson(self::API."/entries/{$type}?depth={$depth}", $headers));
                $answered($this->getJson(self::API."/entries/{$type}/{$id}?depth={$depth}", $headers));
            }
        }

        $this->assertEquals($deep, $answered($this->read('/entries/essayist'))['data'][0]['essays'][0]['content']);
        $this->assertEquals($deep, $answered($this->read("/entries/essay/{$essay->id}?depth=3", $this->token(['*'])))['author']['essays'][0]['body']);

        $draft = $answered($this->postJson(self::API.'/drafts', ['type' => 'essayist', 'entry' => $author, 'data' => ['title' => 'Drafted']], $headers));
        $this->assertEquals($deep, $draft['entry']['essays'][0]['content']);
        $this->assertEquals($deep, $answered($this->getJson(self::API."/drafts/{$draft['id']}", $headers))['entry']['essays'][0]['content']);
    }

    /* A document of `$quotes` quotes around a paragraph of one text node. */
    private static function quoted(int $quotes, array $text = []): array
    {
        $node = ['type' => 'paragraph', 'content' => [['type' => 'text', 'text' => 'deep', ...$text]]];

        for ($level = 0; $level < $quotes; $level++) {
            $node = ['type' => 'blockquote', 'content' => [$node]];
        }

        return ['type' => 'doc', 'content' => [$node]];
    }

    #[Test]
    public function the_payload_writes_moments_in_utc_and_images_with_their_sizes(): void
    {
        $essay = $this->essay();
        $read = $this->read("/entries/essay/{$essay->id}")->assertOk();

        $this->assertSame('2026-09-10T06:30:00Z', $read->json('publishedAt'));
        $this->assertMatchesRegularExpression('/\A\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ\z/', $read->json('createdAt'));
        $this->assertSame('/essays/'.$essay->slug, $read->json('uri'));
        $this->assertSame('A cover', $read->json('cover.alt'));
        $this->assertSame(32, $read->json('cover.sizes.card.width'));
        $this->assertStringEndsWith('.webp', $read->json('cover.sizes.card.webp'));
        $this->assertSame($read->json('cover.sizes.card.webp'), $read->json('cover.sizes.card.src'));
        $this->assertStringEndsWith('.avif', $read->json('cover.sizes.card.avif'));
        $this->assertSame('Hello', $read->json('body.content.0.content.0.text'));
    }

    #[Test]
    public function depth_says_how_far_relations_are_loaded_up_to_a_cap(): void
    {
        $essay = $this->essay();
        $secret = $this->token();

        $this->assertSame($essay->author->id, $this->read("/entries/essay/{$essay->id}?depth=0")->json('author'));
        $this->read("/entries/essay/{$essay->id}?depth=2")->assertUnprocessable()->assertJsonPath('message', fn (string $message) => str_contains($message, 'without a token'));

        Mainstay::update(Essayist::class, $essay->author->id, ['essays' => [$essay->id]], overrideAccess: true);
        $this->assertSame([$essay->id], $this->read("/entries/essay/{$essay->id}")->json('author.essays'));
        $this->assertSame('On tokens', $this->read("/entries/essay/{$essay->id}?depth=2", $secret)->json('author.essays.0.title'));
        $this->read("/entries/essay/{$essay->id}?depth=4", $secret)->assertUnprocessable();
        $this->read('/entries/essay?perPage=101', $secret)->assertUnprocessable();
        $this->read('/entries/essay?page=0', $secret)->assertUnprocessable();
        $this->read('/entries/essay?depth=deep', $secret)->assertUnprocessable();
    }

    #[Test]
    public function every_payload_is_what_the_schema_says(): void
    {
        $essay = $this->essay();
        Mainstay::saveGlobal(Colophon::class, ['text' => 'Set in Inter'], locale: 'en', overrideAccess: true);

        $public = ["/entries/essay/{$essay->id}" => 'essay', "/entries/essayist/{$essay->author->id}" => 'essayist', '/globals/colophon' => 'colophon'];
        $tokened = [...$public, '/entries/story/'.DB::table('story')->value('id') => 'story', '/entries/person/'.DB::table('person')->value('id') => 'person'];

        foreach ([[null, $public], [$this->token(), $tokened]] as [$secret, $paths]) {
            $defs = $this->read('/schema', $secret)->assertOk()->json('$defs');

            foreach ($paths as $path => $handle) {
                $payload = json_decode($this->read($path, $secret)->assertOk()->getContent(), false);
                $this->assertNull(self::mismatch($payload, $defs[$handle], $defs, $handle), "{$path} as ".($secret === null ? 'nobody' : 'a token'));
            }
        }
    }

    #[Test]
    public function the_payloads_are_written_out_as_typescript(): void
    {
        $path = 'mainstay-'.Str::random(8).'.d.ts';
        $this->artisan('mainstay:typescript', ['path' => $path])->assertSuccessful();
        $declared = file_get_contents(base_path($path));
        unlink(base_path($path));

        $this->assertStringContainsString("export interface Essay {\n    id: number;\n    type: \"essay\";\n", $declared);
        $this->assertStringContainsString("    publishedAt: string | null;\n", $declared);
        $this->assertStringContainsString("    author: number | null | Essayist;\n", $declared);
        $this->assertStringContainsString("    cover: number | null | Media;\n", $declared);
        $this->assertStringContainsString("    genres: (number | Genre)[];\n", $declared);
        $this->assertStringContainsString("export interface Node {\n", $declared);
        $this->assertStringNotContainsString('note', $declared, 'Written as a token holding nothing reads it.');
    }

    #[Test]
    public function writes_go_through_the_query_layer_and_are_heard(): void
    {
        Event::fake([Saved::class]);
        $secret = $this->token(['*']);

        $made = $this->postJson(self::API.'/entries/essay', ['data' => ['title' => 'Mine', 'slug' => 'mine', 'publishedAt' => '2026-09-10T06:30:00Z']], self::bearer($secret))
            ->assertCreated()->assertJsonPath('publishedAt', '2026-09-10T06:30:00Z');
        $id = $made->json('id');
        Event::assertDispatched(Saved::class, fn (Saved $event) => $event->type === Essay::class && $event->id === $id);

        $this->patchJson(self::API."/entries/essay/{$id}", ['data' => ['title' => 'Ours']], self::bearer($secret))->assertOk()->assertJsonPath('title', 'Ours');
        $this->putJson(self::API.'/globals/colophon', ['data' => ['text' => 'Set in Inter'], 'locale' => 'en'], self::bearer($secret))->assertOk()->assertJsonPath('text', 'Set in Inter');
        $this->deleteJson(self::API."/entries/essay/{$id}", [], self::bearer($secret))->assertNoContent();
        $this->read("/entries/essay/{$id}", $secret)->assertNotFound();

        $this->postJson(self::API.'/entries/essay', ['data' => ['title' => 'Mine']], self::bearer($secret))
            ->assertUnprocessable()->assertJsonValidationErrors(['slug']);
        $this->postJson(self::API.'/entries/essay', ['data' => ['title' => 'Mine', 'slug' => 'mine', 'colour' => 'red']], self::bearer($secret))->assertUnprocessable();
        $this->postJson(self::API.'/entries/essay', ['data' => [1, 2]], self::bearer($secret))->assertUnprocessable();
        $this->postJson(self::API.'/entries/colophon', ['data' => ['text' => 'No']], self::bearer($secret))->assertNotFound();
        $this->read('/entries/nothing', $secret)->assertNotFound();
    }

    #[Test]
    public function a_draft_is_saved_read_published_and_discarded(): void
    {
        $secret = $this->token(['*']);

        $draft = $this->postJson(self::API.'/drafts', ['type' => 'essay', 'data' => ['title' => 'Soon', 'slug' => 'soon']], self::bearer($secret))->assertOk();
        $this->assertNull($draft->json('entryId'));
        $this->assertArrayNotHasKey('id', $draft->json('entry'));
        $this->assertSame('Soon', $draft->json('entry.title'));
        $this->read('/entries/essay', $secret)->assertJsonPath('meta.total', 0);

        $read = $this->read('/drafts/'.$draft->json('id'), $secret)->assertOk()->assertJsonPath('entry.title', 'Soon');
        $this->assertEqualsCanonicalizing(['title', 'slug'], $read->json('locales.en'));
        $live = $this->postJson(self::API.'/drafts/'.$draft->json('id').'/publish', [], self::bearer($secret))->assertOk()->assertJsonPath('title', 'Soon');
        $this->read('/entries/essay', $secret)->assertJsonPath('meta.total', 1);

        $changed = $this->postJson(self::API.'/drafts', ['type' => 'essay', 'entry' => $live->json('id'), 'data' => ['title' => 'Later']], self::bearer($secret))->assertOk();
        $this->read('/drafts?type=essay&entry='.$live->json('id'), $secret)->assertOk()->assertJsonPath('id', $changed->json('id'));
        $this->deleteJson(self::API.'/drafts/'.$changed->json('id'), [], self::bearer($secret))->assertNoContent();
        $this->read('/drafts/'.$changed->json('id'), $secret)->assertNotFound();
        $this->read('/entries/essay/'.$live->json('id'), $secret)->assertJsonPath('title', 'Soon');

        /* A draft changing nothing is none. */
        $this->postJson(self::API.'/drafts', ['type' => 'essay', 'entry' => $live->json('id'), 'data' => ['title' => 'Soon']], self::bearer($secret))->assertNoContent();
    }

    /* Whoever may publish a draft may not be one who may read it. */
    #[Test]
    public function a_publish_refused_names_the_fields_and_nothing_the_draft_holds(): void
    {
        $secret = $this->token(['*']);
        $this->essay(['slug' => 'held-path']);
        $person = Mainstay::create(Person::class, ['title' => 'Grace', 'slug' => 'grace'], overrideAccess: true);

        $draft = $this->postJson(self::API.'/drafts', ['type' => 'essay', 'data' => ['title' => 'Again', 'slug' => 'held-path', 'picks' => [['type' => 'person', 'id' => $person->id]]]], self::bearer($secret))->assertOk()->json('id');
        Mainstay::delete(Person::class, $person->id, overrideAccess: true);

        $refused = fn () => $this->postJson(self::API."/drafts/{$draft}/publish", [], self::bearer($secret))->assertUnprocessable();
        $harmless = ['This field cannot be published as the draft holds it.'];

        $trashed = $refused();
        $this->assertSame(['picks.0' => $harmless], $trashed->json('errors'));
        $this->assertStringNotContainsString("person {$person->id}", $trashed->getContent(), 'Not the trashed target\'s id.');

        $this->postJson(self::API.'/drafts', ['draft' => $draft, 'type' => 'essay', 'data' => ['picks' => []]], self::bearer($secret))->assertOk();

        $taken = $refused();
        $this->assertSame(['slug' => $harmless], $taken->json('errors'));
        $this->assertStringNotContainsString('held-path', $taken->getContent(), 'Not the path the draft holds.');
        $this->assertSame(1, DB::table('essay')->count());
    }

    #[Test]
    public function a_listing_takes_where_and_sort_from_the_query_string(): void
    {
        $secret = $this->token();

        foreach (['Bravo' => '2026-01-02 00:00:00', 'Alpha' => '2026-01-03 00:00:00', 'Charlie' => '2026-01-01 00:00:00'] as $title => $at) {
            Mainstay::create(Essay::class, ['title' => $title, 'slug' => Str::slug($title), 'publishedAt' => $at], overrideAccess: true);
        }

        $this->assertSame(['Alpha', 'Bravo', 'Charlie'], array_column($this->read('/entries/essay?sort=title', $secret)->json('data'), 'title'));
        $this->assertSame(['Alpha', 'Bravo', 'Charlie'], array_column($this->read('/entries/essay?sort=-publishedAt', $secret)->json('data'), 'title'));
        $this->assertSame(['Bravo'], array_column($this->read('/entries/essay?where='.urlencode('{"title": "Bravo"}'), $secret)->json('data'), 'title'));
        $this->assertSame(['Alpha'], array_column($this->read('/entries/essay?where='.urlencode('{"publishedAt": {">": "2026-01-02 12:00:00"}}'), $secret)->json('data'), 'title'));
        $this->read('/entries/essay?perPage=2&page=2&sort=title', $secret)->assertJsonPath('data.0.title', 'Charlie')->assertJsonPath('meta.lastPage', 2);

        $this->read('/entries/essay?where='.urlencode('{"title": {"~": "B"}}'), $secret)->assertUnprocessable();
        $this->read('/entries/essay?where='.urlencode('{"colour": "red"}'), $secret)->assertUnprocessable();
        $this->read('/entries/essay?where={nope', $secret)->assertUnprocessable();
        $this->read('/entries/essay?sort=colour', $secret)->assertUnprocessable();
    }

    /*
     | Where a payload departs from its schema, by path, or null: the part of
     | JSON Schema /schema is written in, which is all a payload needs holding
     | to. The payload is decoded with its objects as objects, so `{}` is told
     | from `[]`.
     */
    private static function mismatch(mixed $value, array $schema, array $defs, string $path): ?string
    {
        if (isset($schema['$ref'])) {
            return self::mismatch($value, $defs[substr($schema['$ref'], strlen('#/$defs/'))], $defs, $path);
        }

        if (isset($schema['anyOf'])) {
            $each = array_map(fn (array $one) => self::mismatch($value, $one, $defs, $path), $schema['anyOf']);

            return in_array(null, $each, true) ? null : implode('; or ', $each);
        }

        if (array_key_exists('const', $schema) && $value !== $schema['const']) {
            return "{$path} is not ".json_encode($schema['const']);
        }

        if (isset($schema['enum']) && ! in_array($value, $schema['enum'], true)) {
            return "{$path} is none of ".json_encode($schema['enum']);
        }

        $is = match (true) {
            $value === null => 'null',
            is_bool($value) => 'boolean',
            is_int($value) => 'integer',
            is_float($value) => 'number',
            is_string($value) => 'string',
            is_array($value) => 'array',
            default => 'object',
        };
        $types = (array) ($schema['type'] ?? []);

        if ($types !== [] && ! in_array($is, $types, true) && ! ($is === 'integer' && in_array('number', $types, true))) {
            return "{$path} is {$is}, not ".implode(' or ', $types);
        }

        if (is_object($value)) {
            foreach ($schema['required'] ?? [] as $key) {
                if (! property_exists($value, $key)) {
                    return "{$path}.{$key} is missing";
                }
            }

            foreach (get_object_vars($value) as $key => $item) {
                $property = $schema['properties'][$key] ?? $schema['additionalProperties'] ?? true;

                if ($property === false) {
                    return "{$path}.{$key} is not in the schema";
                }

                if (is_array($property) && ($mismatch = self::mismatch($item, $property, $defs, "{$path}.{$key}")) !== null) {
                    return $mismatch;
                }
            }
        }

        if (is_array($value) && isset($schema['items'])) {
            foreach ($value as $i => $item) {
                if (($mismatch = self::mismatch($item, $schema['items'], $defs, "{$path}[{$i}]")) !== null) {
                    return $mismatch;
                }
            }
        }

        return null;
    }
}
