<?php

namespace Mainstay\Tests;

use Illuminate\Support\Facades\DB;
use Mainstay\Auth\Role;
use Mainstay\Auth\User;
use Mainstay\Facades\Mainstay;
use Mainstay\Tests\Fixtures\Api\Colophon;
use Mainstay\Tests\Fixtures\Api\Essay;
use Mainstay\Tests\Fixtures\Api\Essayist;
use Mainstay\Tests\Fixtures\Linked\Genre;
use Mainstay\Tests\Fixtures\Linked\Person;
use Mainstay\Tests\Fixtures\Linked\Story;
use Mainstay\Tests\Fixtures\Signed\Banner;
use PHPUnit\Framework\Attributes\Test;

/*
 | Pentest finding #4: a write must be authorized before its body is read, so
 | an unauthorized call is answered the same whatever it sent, and never with
 | a body-shape error that tells an outsider what to send. The approved rules
 | (R1-R7) are each one assertion here, driven through the HTTP API.
 */
class AuthBeforeBodyTest extends DatabaseTestCase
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

    /* A token holding $capabilities for an account holding everything. */
    private function token(array $capabilities = [], ?User $user = null): string
    {
        return Mainstay::tokens()->issue(($user ?? $this->user(['*']))->id, 'Build', $capabilities, overrideAccess: true)[1];
    }

    private static function bearer(?string $secret): array
    {
        return $secret === null ? [] : ['Authorization' => "Bearer {$secret}"];
    }

    /* The four body shapes a write's `data` is sent as, plus a well-formed
       one. Only `data` varies; everything else about the request is held
       fixed, so any difference in the answer is the body leaking. */
    private static function shapes(): array
    {
        return [
            'well-formed' => ['data' => ['title' => 'Mine', 'slug' => 'mine']],
            'a list' => ['data' => [1, 2]],
            'a scalar' => ['data' => 'nope'],
            'empty' => ['data' => []],
            'absent' => [],
        ];
    }

    private function essayId(): int
    {
        $n = ++$this->made;

        return Mainstay::create(Essay::class, ['title' => 'Live', 'slug' => "live-{$n}"], overrideAccess: true)->id;
    }

    /* R1/R2/R3/R4 together: for one write route and one unauthorized caller,
       every body shape is answered the same, that answer is a refusal and
       never a 422, and it names no field. */
    private function refusesTheSameWhateverTheBody(string $method, string $path, bool $draftType, ?string $secret): void
    {
        $statuses = [];
        $bodies = [];

        foreach (self::shapes() as $name => $data) {
            $body = $draftType ? ['type' => 'essay', ...$data] : $data;
            $response = $this->json($method, self::API.$path, $body, self::bearer($secret));
            $statuses[$name] = $response->status();
            $bodies[$name] = $response->getContent();
        }

        $who = $secret === null ? 'no token' : 'an unauthorized token';
        $where = "{$method} {$path} / {$who}";

        // R1 + R2: a refusal, never the 422 that a body-shape error would give.
        foreach ($statuses as $name => $status) {
            $this->assertContains($status, [401, 403, 404], "{$where} with {$name} body answered {$status}");
        }

        // R4: the answer does not vary with the body at all.
        $this->assertCount(1, array_unique($statuses), "{$where}: status varies by body ".json_encode($statuses));
        $this->assertCount(1, array_unique($bodies), "{$where}: body of the refusal varies by body shape");

        // R3: the refusal names no field, shape or validation detail.
        foreach ($bodies as $body) {
            foreach (['title', 'slug', 'keyed by', 'to write', 'no field'] as $leak) {
                $this->assertStringNotContainsStringIgnoringCase($leak, (string) $body, "{$where}: refusal leaks '{$leak}'");
            }
        }
    }

    #[Test]
    public function writes_refuse_before_the_body_for_everyone_unauthorized(): void
    {
        $weak = $this->token(); // a valid token that holds nothing

        foreach ([null, $weak] as $secret) {
            $this->refusesTheSameWhateverTheBody('POST', '/entries/essay', false, $secret);
            $this->refusesTheSameWhateverTheBody('PATCH', "/entries/essay/{$this->essayId()}", false, $secret);
            $this->refusesTheSameWhateverTheBody('PUT', '/globals/banner', false, $secret);
            $this->refusesTheSameWhateverTheBody('POST', '/drafts', true, $secret);
        }

        $this->assertSame(0, DB::table('essay')->where('slug', 'mine')->count(), 'an unauthorized write was performed');
    }

    #[Test]
    public function body_less_writes_refuse_cleanly_too(): void
    {
        $weak = $this->token();
        $id = $this->essayId();

        foreach ([null, $weak] as $secret) {
            $this->assertContains($this->json('DELETE', self::API."/entries/essay/{$id}", [], self::bearer($secret))->status(), [401, 403, 404]);
            $this->assertContains($this->json('POST', self::API.'/drafts/999999/publish', [], self::bearer($secret))->status(), [401, 403, 404]);
            $this->assertContains($this->json('DELETE', self::API.'/drafts/999999', [], self::bearer($secret))->status(), [401, 403, 404]);
        }
    }

    #[Test]
    public function r5_public_reads_still_work_without_a_token(): void
    {
        $this->essayId();
        $this->getJson(self::API.'/entries/essay')->assertOk();
    }

    #[Test]
    public function r6_an_authorized_write_with_a_good_body_succeeds(): void
    {
        $secret = $this->token(['*']);

        $this->postJson(self::API.'/entries/essay', ['data' => ['title' => 'Mine', 'slug' => 'mine']], self::bearer($secret))
            ->assertCreated()->assertJsonPath('title', 'Mine');
    }

    #[Test]
    public function r7_an_authorized_write_with_a_bad_body_is_told_what_is_wrong(): void
    {
        $secret = $this->token(['*']);
        $id = $this->postJson(self::API.'/entries/essay', ['data' => ['title' => 'Base', 'slug' => 'base']], self::bearer($secret))->json('id');

        // A wrongly shaped body is told so with a 422, never silently accepted
        // as a no-op, whether it creates, updates or drafts, and whether it is
        // a list, a scalar or absent.
        $this->postJson(self::API.'/entries/essay', ['data' => [1, 2]], self::bearer($secret))->assertUnprocessable();
        $this->postJson(self::API.'/entries/essay', ['data' => 'nope'], self::bearer($secret))->assertUnprocessable();

        $this->patchJson(self::API."/entries/essay/{$id}", ['data' => [1, 2]], self::bearer($secret))->assertUnprocessable();
        $this->patchJson(self::API."/entries/essay/{$id}", ['data' => 'nope'], self::bearer($secret))->assertUnprocessable();
        $this->patchJson(self::API."/entries/essay/{$id}", [], self::bearer($secret))->assertUnprocessable();
        $this->patchJson(self::API."/entries/essay/{$id}", ['data' => 5], self::bearer($secret))->assertUnprocessable();

        $this->postJson(self::API.'/drafts', ['type' => 'essay', 'data' => [1, 2]], self::bearer($secret))->assertUnprocessable();

        // A genuine empty object stays a valid no-op, not a 422.
        $this->patchJson(self::API."/entries/essay/{$id}", ['data' => []], self::bearer($secret))->assertOk();
    }
}
