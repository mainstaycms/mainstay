<?php

namespace Mainstay\Tests;

use Carbon\CarbonImmutable;
use Closure;
use Illuminate\Auth\Access\AuthorizationException;
use Illuminate\Auth\Access\Response;
use Illuminate\Auth\GenericUser;
use Illuminate\Database\QueryException;
use Illuminate\Database\RecordNotFoundException;
use Illuminate\Database\UniqueConstraintViolationException;
use Illuminate\Pagination\LengthAwarePaginator;
use Illuminate\Support\Facades\App;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Gate;
use Illuminate\Support\Facades\Schema;
use Illuminate\Support\Str;
use Illuminate\Validation\ValidationException;
use InvalidArgumentException;
use Mainstay\Content\Block;
use Mainstay\Content\Document;
use Mainstay\Content\Entry;
use Mainstay\Facades\Mainstay;
use Mainstay\Fields\Blocks;
use Mainstay\Tests\Fixtures\Article;
use Mainstay\Tests\Fixtures\Blocks\Callout;
use Mainstay\Tests\Fixtures\Blocks\Gallery;
use Mainstay\Tests\Fixtures\Blocks\Panel;
use Mainstay\Tests\Fixtures\Blocks\Slide;
use Mainstay\Tests\Fixtures\Bodied\Article as BodiedArticle;
use Mainstay\Tests\Fixtures\Gauge;
use Mainstay\Tests\Fixtures\Guide;
use Mainstay\Tests\Fixtures\Hooked;
use Mainstay\Tests\Fixtures\Leaflet;
use Mainstay\Tests\Fixtures\Linked\Genre;
use Mainstay\Tests\Fixtures\Listed;
use Mainstay\Tests\Fixtures\Memo;
use Mainstay\Tests\Fixtures\Page;
use Mainstay\Tests\Fixtures\Policies\ClosedPolicy;
use Mainstay\Tests\Fixtures\Policies\FormPolicy;
use Mainstay\Tests\Fixtures\Policies\OpenPolicy;
use Mainstay\Tests\Fixtures\Policies\OwnerPolicy;
use Mainstay\Tests\Fixtures\Policies\PublisherPolicy;
use Mainstay\Tests\Fixtures\Policies\RecordingPolicy;
use Mainstay\Tests\Fixtures\Post;
use Mainstay\Tests\Fixtures\SiteSettings;
use Mainstay\Tests\Fixtures\Submission;
use Mainstay\Tests\Fixtures\Ticket;
use PHPUnit\Framework\Attributes\Test;
use ReflectionProperty;

/*
 | The phase 3 check: content written through the query layer and read back
 | through it, scoped to one site and one locale and out of the trash, with
 | what is internal kept from a reader and every write refused to a caller
 | who has not overridden access.
 */
class ContentTest extends DatabaseTestCase
{
    protected function defineEnvironment($app): void
    {
        parent::defineEnvironment($app);

        $app['config']->set('mainstay.locales', ['en' => '/', 'nl' => '/nl']);
    }

    protected function setUp(): void
    {
        parent::setUp();

        $this->declare(Post::class, Page::class, Memo::class, Submission::class, Ticket::class, Hooked::class, SiteSettings::class, Guide::class);
        $this->artisan('mainstay:sync')->assertSuccessful();
    }

    /* A row written by hand, so the reads are checked apart from the writes
       that will fill them. */
    private function insert(array $row = [], array $locales = ['en' => []], int $site = 1): int
    {
        $id = DB::table('post')->insertGetId(['site_id' => $site, 'featured' => false, ...$row]);

        foreach ($locales as $locale => $values) {
            DB::table('post_locales')->insert([
                'parent_id' => $id, 'site_id' => $site, 'locale' => $locale, 'title' => 'Hello', 'slug' => 'hello', 'status' => 'live', ...$values,
            ]);
        }

        return $id;
    }

    private function ids(iterable $entries): array
    {
        return collect($entries)->pluck('id')->all();
    }

    #[Test]
    public function it_reads_an_entry_in_the_locale_asked_for(): void
    {
        $id = $this->insert(
            ['published_at' => '2026-09-10 06:30:00', 'featured' => true, 'reading_minutes' => 4, 'created_at' => '2026-09-01 10:00:00'],
            ['en' => ['title' => 'Hello'], 'nl' => ['title' => 'Hallo', 'slug' => 'hallo']],
        );
        DB::table('uris')->insert(['site_id' => 1, 'locale' => 'nl', 'uri' => '/blog/hallo', 'type' => 'post', 'entry_id' => $id]);

        $post = Mainstay::findById(Post::class, $id, locale: 'nl');

        $this->assertInstanceOf(Post::class, $post);
        $this->assertSame($id, $post->id);
        $this->assertSame('nl', $post->locale);
        $this->assertSame('Hallo', $post->title);
        $this->assertSame('/blog/hallo', $post->uri);
        $this->assertTrue($post->featured);
        $this->assertSame(4, $post->readingMinutes, 'A readonly property is initialized from outside its class.');
        $this->assertSame('2026-09-10 06:30:00 UTC', $post->publishedAt->format('Y-m-d H:i:s T'));
        $this->assertSame('2026-09-01 10:00:00 UTC', $post->createdAt->format('Y-m-d H:i:s T'));
        $this->assertNull($post->updatedAt);

        $english = Mainstay::findById(Post::class, $id, locale: 'en');

        $this->assertSame('Hello', $english->title);
        $this->assertNull($english->uri, 'The path is the one held in the locale read.');
    }

    #[Test]
    public function an_entry_with_no_row_in_a_locale_is_not_read_in_it(): void
    {
        $id = $this->insert();

        $this->assertNull(Mainstay::findById(Post::class, $id, locale: 'nl'));
        $this->assertSame([], $this->ids(Mainstay::find(Post::class, locale: 'nl')));
    }

    #[Test]
    public function it_reads_in_the_request_locale_and_refuses_one_that_is_not_content(): void
    {
        $this->insert([], ['en' => [], 'nl' => ['title' => 'Hallo']]);

        App::setLocale('nl');
        $this->assertSame(['Hallo'], Mainstay::find(Post::class)->pluck('title')->all());

        App::setLocale('de');
        $this->assertThrows(
            fn () => Mainstay::find(Post::class),
            InvalidArgumentException::class,
            'No locale was passed and App::getLocale() is "de", which is not a content locale: mainstay.locales holds en, nl.',
        );
        $this->assertThrows(fn () => Mainstay::find(Post::class, locale: 'fr'), InvalidArgumentException::class, 'The locale is "fr"');
    }

    #[Test]
    public function a_trashed_entry_and_another_sites_entry_are_not_read(): void
    {
        $kept = $this->insert();
        $this->insert(['deleted_at' => '2026-09-01 10:00:00']);
        $campaign = DB::table('sites')->insertGetId(['handle' => 'campaign', 'name' => 'Campaign', 'hostname' => 'campaign.test']);
        $this->insert([], ['en' => []], $campaign);

        $this->assertSame([$kept], $this->ids(Mainstay::find(Post::class)));
    }

    #[Test]
    public function an_internal_field_is_absent_unless_access_is_overridden(): void
    {
        $id = $this->insert(['editor_note' => 'Check the quote']);

        $post = Mainstay::findById(Post::class, $id);

        $this->assertFalse((new ReflectionProperty($post, 'editorNote'))->isInitialized($post), 'Absent, not the default the declaration gave.');
        $this->assertSame('Check the quote', Mainstay::findById(Post::class, $id, overrideAccess: true)->editorNote);
    }

    #[Test]
    public function an_internal_field_is_refused_as_a_filter_or_sort_in_the_words_an_unknown_one_is(): void
    {
        $id = $this->insert(['editor_note' => 'Check the quote']);

        $this->assertThrows(fn () => Mainstay::find(Post::class, where: ['editorNote' => 'Check the quote']), InvalidArgumentException::class, 'has no field called editorNote to filter or sort on.');
        $this->assertThrows(fn () => Mainstay::find(Post::class, sort: '-editorNote'), InvalidArgumentException::class, 'has no field called editorNote to filter or sort on.');
        $this->assertThrows(fn () => Mainstay::find(Post::class, where: ['nothing' => 1]), InvalidArgumentException::class, 'has no field called nothing to filter or sort on.');

        $this->assertSame([$id], $this->ids(Mainstay::find(Post::class, where: ['editorNote' => 'Check the quote'], overrideAccess: true)));
    }

    #[Test]
    public function reads_ask_about_mainstays_user_and_not_the_default_guards(): void
    {
        $id = $this->insert(['editor_note' => 'Check the quote']);

        /* A host's rule that its own signed-in members may do anything. Asked
           about the default guard, it would hand this visitor the note. */
        Gate::before(fn ($user) => true);
        $this->actingAs(new GenericUser(['id' => 1]));

        $post = Mainstay::findById(Post::class, $id);

        $this->assertFalse((new ReflectionProperty($post, 'editorNote'))->isInitialized($post));
    }

    #[Test]
    public function a_policy_found_by_name_does_not_answer_for_a_content_type(): void
    {
        /* Fixtures\Policies\PostPolicy is where Laravel guesses Post's policy
           lives, and it refuses anyone who is not signed in. */
        $id = $this->insert();

        $this->assertSame([$id], $this->ids(Mainstay::find(Post::class)));
        $this->assertArrayNotHasKey(Post::class, Gate::policies(), "The host's Gate is left as Laravel would have it.");
    }

    #[Test]
    public function a_policy_the_host_chose_for_a_base_class_answers_for_its_types(): void
    {
        $id = $this->insert(['editor_note' => 'Check the quote']);

        /* After a read, so nothing was settled by the first check. The guessed
           PostPolicy would refuse the read and EntryPolicy would hide the
           note, so only the host's choice gives both. */
        Mainstay::find(Post::class);
        Gate::policy(Entry::class, OpenPolicy::class);

        $this->assertSame('Check the quote', Mainstay::findById(Post::class, $id)->editorNote);
    }

    #[Test]
    public function a_policy_the_host_chose_for_an_interface_answers_for_its_types(): void
    {
        Mainstay::find(Memo::class);
        Gate::policy(Listed::class, ClosedPolicy::class);

        $this->assertThrows(fn () => Mainstay::find(Memo::class), AuthorizationException::class);
    }

    #[Test]
    public function a_write_asks_gate_about_the_entry_it_loaded_owner_and_all(): void
    {
        $id = $this->insert(['owner_id' => 7]);

        RecordingPolicy::$asked = [];
        Gate::policy(Post::class, RecordingPolicy::class);

        Mainstay::update(Post::class, $id, ['featured' => true]);
        [$asked] = RecordingPolicy::$asked;
        $this->assertInstanceOf(Post::class, $asked);
        $this->assertSame([$id, 7], [$asked->id, $asked->ownerId]);
        $this->assertSame(7, Mainstay::findById(Post::class, $id, overrideAccess: true)->ownerId);
    }

    #[Test]
    public function a_policy_the_host_chose_answers_for_a_content_type(): void
    {
        $this->insert();

        /* Chosen with #[UsePolicy] on the class. */
        $this->assertThrows(fn () => Mainstay::find(Page::class), AuthorizationException::class);

        /* Chosen with Gate::policy() on the type, after a read. */
        Mainstay::find(Post::class);
        Gate::policy(Post::class, ClosedPolicy::class);
        $this->assertThrows(fn () => Mainstay::find(Post::class), AuthorizationException::class);
    }

    #[Test]
    public function where_compares_a_date_as_the_utc_column_holds_it(): void
    {
        $early = $this->insert(['published_at' => '2026-09-10 06:30:00']);
        $this->insert(['published_at' => '2026-09-10 07:30:00']);

        /* 07:00 UTC. Formatted in its own zone it would read 09:00 and match
           both rows. */
        $cut = CarbonImmutable::parse('2026-09-10 09:00:00', 'Europe/Amsterdam');

        $this->assertSame([$early], $this->ids(Mainstay::find(Post::class, where: ['publishedAt' => ['<=' => $cut]])));
    }

    #[Test]
    public function where_takes_equality_null_in_and_not_in_across_both_tables(): void
    {
        $draft = $this->insert(['featured' => true], ['en' => ['status' => 'draft', 'slug' => 'draft']]);
        $live = $this->insert(['published_at' => '2026-09-10 06:30:00'], ['en' => ['slug' => 'live']]);

        $this->assertSame([$draft], $this->ids(Mainstay::find(Post::class, where: ['featured' => true])));
        $this->assertSame([$draft], $this->ids(Mainstay::find(Post::class, where: ['publishedAt' => null])));
        $this->assertSame([$live], $this->ids(Mainstay::find(Post::class, where: ['publishedAt' => ['!=' => null]])));
        $this->assertSame([$draft], $this->ids(Mainstay::find(Post::class, where: ['status' => ['in' => ['draft']]])));
        $this->assertSame([$live], $this->ids(Mainstay::find(Post::class, where: ['status' => ['not_in' => ['draft']]])));
        $this->assertSame([$live], $this->ids(Mainstay::find(Post::class, where: ['id' => ['!=' => $draft], 'slug' => 'live'])));
        $this->assertSame([$draft, $live], $this->ids(Mainstay::find(Post::class, where: ['createdAt' => null])));
    }

    #[Test]
    public function a_limit_or_page_of_nothing_is_refused(): void
    {
        $this->assertThrows(fn () => Mainstay::find(Post::class, limit: 0), InvalidArgumentException::class, 'A limit reads at least one entry; 0 is not one.');
        $this->assertThrows(fn () => Mainstay::paginate(Post::class, perPage: 0), InvalidArgumentException::class, 'A page holds at least one entry; 0 is not one.');
    }

    #[Test]
    public function sort_refuses_a_key_named_twice(): void
    {
        $this->assertThrows(fn () => Mainstay::find(Post::class, sort: ['publishedAt', '-publishedAt']), InvalidArgumentException::class, 'The sort names publishedAt more than once.');
    }

    #[Test]
    public function null_in_a_list_means_what_it_means_to_equals(): void
    {
        $undated = $this->insert([], ['en' => ['slug' => 'undated', 'status' => 'draft']]);
        $dated = $this->insert(['published_at' => '2026-09-10 06:30:00'], ['en' => ['slug' => 'dated']]);

        $this->assertSame([$undated], $this->ids(Mainstay::find(Post::class, where: ['publishedAt' => ['in' => [null]]])));
        $this->assertSame([$dated], $this->ids(Mainstay::find(Post::class, where: ['publishedAt' => ['not_in' => [null]]])));
        $this->assertSame([$dated], $this->ids(Mainstay::find(Post::class, where: ['status' => ['not_in' => ['draft', null]]])));
        $this->assertSame([$undated, $dated], $this->ids(Mainstay::find(Post::class, where: ['publishedAt' => ['in' => ['2026-09-10 06:30:00', null]]])));
    }

    #[Test]
    public function a_blank_stamp_is_read_as_nothing(): void
    {
        $unstamped = $this->insert();
        $this->writePost(['slug' => 'stamped']);

        $this->assertSame([$unstamped], $this->ids(Mainstay::find(Post::class, where: ['createdAt' => ''])));
        $this->assertSame([$unstamped], $this->ids(Mainstay::find(Post::class, where: ['createdAt' => ['in' => ['  ']]])));
    }

    #[Test]
    public function a_blank_stamp_column_reads_as_nothing(): void
    {
        $insert = fn () => $this->insert(['created_at' => '', 'updated_at' => ' ']);

        /* Only SQLite keeps a blank in a datetime column. Postgres and MySQL
           refuse one, and SQL Server's datetime reads it as its first day, so
           none of them can hand the layer a blank to read. */
        if (in_array(DB::getDriverName(), ['pgsql', 'mysql', 'mariadb'], true)) {
            $this->assertThrows($insert, QueryException::class);
        } elseif (DB::getDriverName() === 'sqlsrv') {
            $this->assertSame('1900-01-01', Mainstay::findById(Post::class, $insert())->createdAt->format('Y-m-d'));
        } else {
            $post = Mainstay::findById(Post::class, $insert());

            $this->assertNull($post->createdAt);
            $this->assertNull($post->updatedAt);
        }
    }

    #[Test]
    public function null_asks_a_field_that_cannot_hold_it_for_what_a_write_of_null_stored(): void
    {
        $unset = $this->writePost()->id;
        $this->writePost(['slug' => 'featured', 'featured' => true]);

        $this->assertSame([$unset], $this->ids(Mainstay::find(Post::class, where: ['featured' => null])));
        $this->assertSame([$unset], $this->ids(Mainstay::find(Post::class, where: ['featured' => ['in' => [null]]])));
    }

    #[Test]
    public function where_refuses_a_bare_list_and_an_operator_it_does_not_take(): void
    {
        $this->assertThrows(fn () => Mainstay::find(Post::class, where: ['status' => ['draft', 'live']]), InvalidArgumentException::class, "write ['in' => [...]]");
        $this->assertThrows(fn () => Mainstay::find(Post::class, where: ['title' => ['like' => '%Hel%']]), InvalidArgumentException::class, 'like is not an operator a where takes');
        $this->assertThrows(fn () => Mainstay::find(Post::class, where: ['publishedAt' => ['<' => null]]), InvalidArgumentException::class, 'Only = and != take null.');
        $this->assertThrows(fn () => Mainstay::find(Post::class, where: ['featured' => ['>' => null]]), InvalidArgumentException::class, 'Only = and != take null.');
        $this->assertThrows(fn () => Mainstay::find(Post::class, where: ['status' => ['<=' => null]]), InvalidArgumentException::class, 'Only = and != take null.');
        $this->assertThrows(fn () => Mainstay::find(Post::class, where: ['createdAt' => ['>' => '  ']]), InvalidArgumentException::class, 'Only = and != take null.');
        $this->assertThrows(fn () => Mainstay::find(Post::class, where: ['title' => ['=' => ['B', 'A']]]), InvalidArgumentException::class, 'compares = with a list');
        $this->assertThrows(fn () => Mainstay::find(Post::class, where: ['title' => ['in' => [['B']]]]), InvalidArgumentException::class, 'compares in with a list');
    }

    #[Test]
    public function every_sort_ends_on_the_id_and_names_it_once(): void
    {
        /* Asserted on the statement, because no driver here returns tied rows
           out of id order to be caught doing it -- which is what the
           tie-breaker guards against where one does. */
        $statements = [];
        DB::listen(function ($query) use (&$statements) {
            $statements[] = $query->sql;
        });

        $orderBy = function (callable $read) use (&$statements): string {
            $statements = [];
            $read();

            return strtolower(substr(end($statements), strripos(end($statements), ' order by ')));
        };
        $ids = fn (string $orderBy) => preg_match_all('/[`"\[]id[`"\]]/', $orderBy);

        $byDate = $orderBy(fn () => Mainstay::find(Post::class, sort: '-publishedAt'));
        $this->assertSame(1, $ids($byDate));
        $this->assertMatchesRegularExpression('/[`"\[]id[`"\]] asc$/', $byDate);

        $this->assertSame(1, $ids($orderBy(fn () => Mainstay::find(Post::class, sort: '-id'))), 'SQL Server refuses a column named twice.');
        $this->assertSame(1, $ids($orderBy(fn () => Mainstay::find(Post::class, sort: ['-publishedAt', 'id']))));
    }

    #[Test]
    public function sort_puts_nulls_last_either_way_and_pages_in_that_order(): void
    {
        $undated = $this->insert();
        $early = $this->insert(['published_at' => '2026-01-01 00:00:00']);
        $late = $this->insert(['published_at' => '2026-06-01 00:00:00']);
        $tie = $this->insert(['published_at' => '2026-06-01 00:00:00']);

        $this->assertSame([$late, $tie, $early, $undated], $this->ids(Mainstay::find(Post::class, sort: '-publishedAt')));
        $this->assertSame([$early, $late, $tie, $undated], $this->ids(Mainstay::find(Post::class, sort: ['publishedAt'])));
        $this->assertSame([$late, $tie], $this->ids(Mainstay::find(Post::class, sort: '-publishedAt', limit: 2)));

        $page = Mainstay::paginate(Post::class, sort: '-publishedAt', perPage: 2, page: 2);

        $this->assertSame(4, $page->total());
        $this->assertSame([$early, $undated], $this->ids($page->items()));
        $this->assertInstanceOf(Post::class, $page->items()[0]);
    }

    #[Test]
    public function a_page_too_far_for_an_offset_is_empty(): void
    {
        $this->insert();
        $this->insert();

        $assertEmpty = function (LengthAwarePaginator $page): void {
            $this->assertSame([], $page->items());
            $this->assertSame(PHP_INT_MAX, $page->currentPage());
            $this->assertSame(2, $page->total());
            $this->assertSame(1, $page->lastPage());
        };

        $assertEmpty(Mainstay::paginate(Post::class, perPage: 100, page: PHP_INT_MAX));
        $this->assertSame([], Mainstay::paginate(Post::class, perPage: 100, page: intdiv(PHP_INT_MAX, 100) + 2)->items(), 'The first page whose offset overflows.');

        request()->merge(['page' => (string) PHP_INT_MAX]);
        $assertEmpty(Mainstay::paginate(Post::class));
    }

    #[Test]
    public function a_read_of_the_trash_finds_what_is_in_it_and_nothing_else(): void
    {
        $kept = $this->writePost()->id;
        $gone = $this->writePost(['slug' => 'gone'])->id;
        Mainstay::delete(Post::class, $gone, overrideAccess: true);

        $this->assertSame([$kept], $this->ids(Mainstay::find(Post::class, locale: 'en', overrideAccess: true)));
        $this->assertSame([$gone], $this->ids(Mainstay::find(Post::class, locale: 'en', overrideAccess: true, trashed: true)));
        $this->assertSame([$gone], $this->ids(Mainstay::paginate(Post::class, locale: 'en', overrideAccess: true, trashed: true)->items()));
        $this->assertNull(Mainstay::find(Post::class, locale: 'en', overrideAccess: true, trashed: true)->sole()->uri, 'The trash took its path.');
    }

    private function writePost(array $data = [], string $locale = 'en'): Post
    {
        return Mainstay::create(Post::class, ['title' => 'Hello', 'slug' => 'hello', 'status' => 'live', ...$data], locale: $locale, overrideAccess: true);
    }

    /*
     | Another request's write, committed beside the caller's transaction a
     | test has open, and whether it landed. SQLite will not have it: the
     | caller's read holds a shared lock until its transaction ends, and a
     | commit needs every other lock gone, so the write waits out the busy
     | timeout and is refused. There is then no newer data for the caller to
     | miss, which is SQLite's answer to what the others answer with locking
     | reads.
     */
    private function beside(callable $write): bool
    {
        if (DB::getDriverName() !== 'sqlite') {
            $write();

            return true;
        }

        $this->assertThrows($write, QueryException::class, 'database is locked');

        return false;
    }

    /* The field errors a write was refused with. */
    private function refusal(callable $write): array
    {
        try {
            $write();
        } catch (ValidationException $exception) {
            return $exception->errors();
        }

        $this->fail('The write was not refused.');
    }

    #[Test]
    public function it_creates_an_entry_and_reads_it_back(): void
    {
        $post = $this->writePost([
            'publishedAt' => CarbonImmutable::parse('2026-09-10 08:30:00', 'Europe/Amsterdam'),
            'featured' => true,
            'readingMinutes' => 4,
            'editorNote' => 'Check the quote',
        ]);

        $this->assertSame('en', $post->locale);
        $this->assertSame('/blog/hello', $post->uri);
        $this->assertSame('2026-09-10 06:30:00 UTC', $post->publishedAt->format('Y-m-d H:i:s T'));
        $this->assertTrue($post->featured);
        $this->assertSame(4, $post->readingMinutes);
        $this->assertSame('Check the quote', $post->editorNote, 'Read back with the access it was written with.');
        $this->assertNotNull($post->createdAt);
        $this->assertEquals($post->createdAt, $post->updatedAt);

        $read = Mainstay::findById(Post::class, $post->id);

        $this->assertSame('Hello', $read->title);
        $this->assertFalse((new ReflectionProperty($read, 'editorNote'))->isInitialized($read));
        $this->assertNull(DB::table('post')->value('owner_id'));
        $this->assertSame([['en', '/blog/hello']], DB::table('uris')->get()->map(fn ($row) => [$row->locale, $row->uri])->all());
    }

    #[Test]
    public function a_field_left_off_a_create_holds_what_its_type_stores_for_nothing(): void
    {
        $post = $this->writePost();

        $this->assertFalse($post->featured);
        $this->assertNull($post->publishedAt);
        $this->assertNull($post->readingMinutes);
    }

    #[Test]
    public function a_write_without_the_override_is_refused_and_writes_nothing(): void
    {
        $id = $this->writePost()->id;

        foreach ([
            fn () => Mainstay::create(Post::class, ['title' => 'Other', 'slug' => 'other', 'status' => 'live']),
            fn () => Mainstay::update(Post::class, $id, ['title' => 'Changed']),
            fn () => Mainstay::delete(Post::class, $id),
        ] as $write) {
            $this->assertThrows($write, AuthorizationException::class, 'Code that writes on its own authority passes overrideAccess: true.');
        }

        $this->assertSame(['Hello'], Mainstay::find(Post::class)->pluck('title')->all());
    }

    #[Test]
    public function a_caller_that_may_write_and_not_read_is_handed_what_it_wrote(): void
    {
        $sent = Mainstay::create(Submission::class, ['title' => 'From Ann', 'name' => 'Ann'], locale: 'en');

        $this->assertSame('Ann', $sent->name);
        $this->assertFalse((new ReflectionProperty($sent, 'message'))->isInitialized($sent), 'Not written, so not handed back.');
        $this->assertFalse((new ReflectionProperty($sent, 'state'))->isInitialized($sent), 'Internal, to a caller who may not see it.');
        $this->assertSame(['Ann', 'new'], [DB::table('submission')->value('name'), DB::table('submission')->value('state')]);
        $this->assertThrows(fn () => Mainstay::find(Submission::class), AuthorizationException::class);

        Mainstay::update(Submission::class, $sent->id, ['message' => 'Hello'], locale: 'en', overrideAccess: true);
        $amended = Mainstay::update(Submission::class, $sent->id, ['message' => 'Hello again'], locale: 'en');

        $this->assertSame('Hello again', $amended->message);
        $this->assertFalse((new ReflectionProperty($amended, 'name'))->isInitialized($amended), 'Stored, but not written by this call.');

        foreach (['uri', 'ownerId', 'createdAt', 'updatedAt'] as $unwritten) {
            $this->assertFalse((new ReflectionProperty($amended, $unwritten))->isInitialized($amended), "{$unwritten} was not written by this call.");
        }
    }

    #[Test]
    public function a_caller_that_may_not_read_is_not_handed_the_path_its_update_did_not_write(): void
    {
        $id = $this->writePost()->id;
        Gate::policy(Post::class, FormPolicy::class);

        $post = Mainstay::update(Post::class, $id, ['title' => 'Changed'], locale: 'en');

        $this->assertSame('Changed', $post->title);

        /* The path spells out the slug, which this call did not write. */
        foreach (['slug', 'uri'] as $unwritten) {
            $this->assertFalse((new ReflectionProperty($post, $unwritten))->isInitialized($post), "{$unwritten} was not written by this call.");
        }
    }

    #[Test]
    public function a_field_left_off_is_refused_by_its_rules_unless_the_writer_cannot_see_it(): void
    {
        /* Visible to the form, so its own rule answers, not access. */
        $this->assertSame(['title', 'name'], array_keys($this->refusal(fn () => Mainstay::create(Submission::class, [], locale: 'en'))));

        /* Hidden from nobody here, so the same. */
        $this->assertSame(['state'], array_keys($this->refusal(fn () => Mainstay::create(Ticket::class, ['title' => 'From Ann', 'name' => 'Ann'], locale: 'en', overrideAccess: true))));
    }

    #[Test]
    public function a_translations_first_row_takes_the_declared_defaults(): void
    {
        $id = Mainstay::create(Page::class, ['title' => 'Team', 'section' => 'about', 'slug' => 'team'], locale: 'en', overrideAccess: true)->id;
        Mainstay::update(Page::class, $id, ['tagline' => 'Meet us'], locale: 'en', overrideAccess: true);

        $dutch = Mainstay::update(Page::class, $id, ['title' => 'Ploeg', 'slug' => 'ploeg'], locale: 'nl', overrideAccess: true);

        $this->assertSame('Welcome', $dutch->tagline);
        $this->assertSame('Meet us', Mainstay::findById(Page::class, $id, locale: 'en', overrideAccess: true)->tagline, 'The translation that was there keeps its own.');
    }

    #[Test]
    public function gate_is_shown_an_unreadable_stored_value_as_absent_and_a_read_still_fails_on_it(): void
    {
        $id = Mainstay::create(Submission::class, ['title' => 'From Ann', 'name' => 'Ann'], locale: 'en')->id;
        DB::table('submission')->update(['state' => '']);

        RecordingPolicy::$asked = [];
        Gate::policy(Submission::class, RecordingPolicy::class);

        Mainstay::update(Submission::class, $id, ['message' => 'Hello'], locale: 'en');
        [$shown] = RecordingPolicy::$asked;

        $this->assertInstanceOf(Submission::class, $shown);
        $this->assertFalse((new ReflectionProperty($shown, 'state'))->isInitialized($shown), 'Not the declared default in place of what is stored.');
        $this->assertThrows(fn () => Mainstay::find(Submission::class, overrideAccess: true), InvalidArgumentException::class, 'state is empty');
    }

    #[Test]
    public function a_caller_with_no_rights_cannot_tell_a_missing_entry_from_a_present_one(): void
    {
        $id = Mainstay::create(Page::class, ['title' => 'Team', 'section' => 'about', 'slug' => 'team'], locale: 'en', overrideAccess: true)->id;

        /* Page's policy refuses everything, reads included. */
        foreach ([
            fn () => Mainstay::update(Page::class, 999, ['slug' => 'x'], locale: 'en'),
            fn () => Mainstay::update(Page::class, $id, ['title' => 'Ploeg', 'slug' => 'x'], locale: 'en'),
            fn () => Mainstay::delete(Page::class, 999),
            fn () => Mainstay::delete(Page::class, $id),
        ] as $write) {
            $this->assertThrows($write, AuthorizationException::class);
        }

        /* Nor which translations it has. */
        App::setLocale('nl');
        $this->assertThrows(fn () => Mainstay::update(Page::class, $id, ['title' => 'Ploeg', 'slug' => 'x']), AuthorizationException::class);

        /* A caller that may read is told, since it could find() the same. */
        App::setLocale('en');
        $this->assertThrows(fn () => Mainstay::update(Post::class, 999, ['title' => 'x'], locale: 'en'), RecordNotFoundException::class);
    }

    #[Test]
    public function a_caller_with_no_rights_gets_one_refusal_whatever_the_policy_says(): void
    {
        $id = Mainstay::create(Page::class, ['title' => 'Team', 'section' => 'about', 'slug' => 'team'], locale: 'en', overrideAccess: true)->id;
        Gate::policy(Page::class, OwnerPolicy::class);

        $answer = function (callable $write): array {
            try {
                $write();
            } catch (AuthorizationException $exception) {
                return [$exception->getMessage(), $exception->status()];
            }

            $this->fail('The write was not refused.');
        };

        foreach ([null, Response::denyAsNotFound()] as $default) {
            if ($default !== null) {
                Gate::defaultDenialResponse($default);
            }

            $this->assertSame($answer(fn () => Mainstay::update(Page::class, 999, ['slug' => 'x'], locale: 'en')), $answer(fn () => Mainstay::update(Page::class, $id, ['title' => 'Ploeg', 'slug' => 'x'], locale: 'en')));
            $this->assertSame($answer(fn () => Mainstay::delete(Page::class, 999)), $answer(fn () => Mainstay::delete(Page::class, $id)));
        }

        $this->assertSame(404, $answer(fn () => Mainstay::delete(Page::class, $id))[1], "The host's default, not the policy's own.");

        /* A create involves no entry that could be there or not, so the
           policy's own words stand. */
        $this->assertSame('New pages are closed until Monday.', $answer(fn () => Mainstay::create(Page::class, ['title' => 'Team', 'section' => 'work', 'slug' => 'new'], locale: 'en'))[0]);
    }

    #[Test]
    public function a_refused_path_is_not_spelled_out_to_a_caller_that_may_not_read(): void
    {
        Mainstay::create(Page::class, ['title' => 'Team', 'section' => 'work', 'slug' => 'team'], locale: 'en', overrideAccess: true);
        $other = Mainstay::create(Page::class, ['title' => 'Team', 'section' => 'work', 'slug' => 'other'], locale: 'en', overrideAccess: true)->id;
        Gate::policy(Page::class, FormPolicy::class);

        /* The path would give away the stored section, which this call did
           not write and may not read. */
        $this->assertSame(
            ['The path this builds is already taken.'],
            array_unique(array_merge(...array_values($this->refusal(fn () => Mainstay::update(Page::class, $other, ['slug' => 'team'], locale: 'en'))))),
        );
        $this->assertSame(
            ['The path this builds is longer than the 255 characters a path can be.'],
            array_unique(array_merge(...array_values($this->refusal(fn () => Mainstay::update(Page::class, $other, ['slug' => str_repeat('a', 250)], locale: 'en'))))),
        );
    }

    #[Test]
    public function a_field_on_a_hooked_property_is_written_and_read(): void
    {
        $hooked = Mainstay::create(Hooked::class, ['title' => '  Hello  '], locale: 'en', overrideAccess: true);

        $this->assertSame('Hello', $hooked->title);
        $this->assertSame('Hello', Mainstay::findById(Hooked::class, $hooked->id)->title);
    }

    #[Test]
    public function gate_is_not_shown_a_default_for_a_field_the_main_row_does_not_carry(): void
    {
        $id = Mainstay::create(Page::class, ['title' => 'Team', 'section' => 'about', 'slug' => 'team', 'tagline' => 'Meet us'], locale: 'en', overrideAccess: true)->id;
        RecordingPolicy::$asked = [];
        Gate::policy(Page::class, RecordingPolicy::class);

        Mainstay::update(Page::class, $id, ['section' => 'work'], locale: 'en');
        [$shown] = RecordingPolicy::$asked;

        /* tagline is translated, so it is on no row Gate is shown -- and
           not the declared 'Welcome' in place of the stored 'Meet us'. */
        $this->assertSame('about', $shown->section);
        $this->assertFalse((new ReflectionProperty($shown, 'tagline'))->isInitialized($shown));
    }

    #[Test]
    public function a_declared_default_fills_a_field_left_off_whoever_writes(): void
    {
        $this->assertSame('new', Mainstay::create(Submission::class, ['title' => 'From Ann', 'name' => 'Ann'], locale: 'en', overrideAccess: true)->state);
    }

    #[Test]
    public function a_stored_value_a_hidden_field_cannot_read_is_not_named_to_a_writer(): void
    {
        $id = Mainstay::create(Submission::class, ['title' => 'From Ann', 'name' => 'Ann'], locale: 'en')->id;
        DB::table('submission')->update(['state' => '']);

        $this->assertSame('Hello', Mainstay::update(Submission::class, $id, ['message' => 'Hello'], locale: 'en')->message);

        Gate::policy(Submission::class, ClosedPolicy::class);

        $this->assertThrows(fn () => Mainstay::update(Submission::class, $id, ['message' => 'Again'], locale: 'en'), AuthorizationException::class);
        $this->assertThrows(fn () => Mainstay::delete(Submission::class, $id), AuthorizationException::class);
    }

    #[Test]
    public function a_field_the_writer_may_not_see_and_has_no_default_refuses_the_write_unnamed(): void
    {
        $this->assertThrows(
            fn () => Mainstay::create(Ticket::class, ['name' => 'Ann'], locale: 'en'),
            AuthorizationException::class,
            'Writing a Ticket needs a field this caller may not see. Give it a default in the declaration, make it optional, or write with access to it.',
        );
        $this->assertSame(0, DB::table('ticket')->count());

        /* A required Textarea has an empty value to fall back on, and is
           refused all the same: stored empty, it would refuse the next save
           of someone who can see it. */
        Gate::policy(Memo::class, FormPolicy::class);
        $this->assertThrows(fn () => Mainstay::create(Memo::class, ['title' => 'Printer'], locale: 'en'), AuthorizationException::class, 'Writing a Memo needs a field this caller may not see.');
    }

    #[Test]
    public function a_writer_that_may_not_see_an_internal_field_cannot_write_it(): void
    {
        Gate::policy(Post::class, PublisherPolicy::class);
        Gate::policy(Memo::class, PublisherPolicy::class);
        $post = $this->writePost(['editorNote' => 'Check the quote']);

        $this->assertThrows(
            fn () => Mainstay::update(Post::class, $post->id, ['editorNote' => 'Overwritten'], locale: 'en'),
            InvalidArgumentException::class,
            'has no field called editorNote to write.',
        );
        $this->assertSame('Changed', Mainstay::update(Post::class, $post->id, ['title' => 'Changed'], locale: 'en')->title);
        $this->assertSame('Check the quote', DB::table('post')->value('editor_note'));

        /* A stored internal value that breaks its rule is not reported to a
           writer who cannot see it -- and is, to one who can. */
        $memo = Mainstay::create(Memo::class, ['note' => 'Call back', 'title' => 'Printer'], locale: 'en', overrideAccess: true);
        DB::table('memo')->update(['note' => '']);

        $this->assertSame('Plotter', Mainstay::update(Memo::class, $memo->id, ['title' => 'Plotter'], locale: 'en')->title);
        $this->assertSame(['note'], array_keys($this->refusal(fn () => Mainstay::update(Memo::class, $memo->id, ['title' => 'Scanner'], locale: 'en', overrideAccess: true))));
    }

    #[Test]
    public function it_refuses_what_the_declaration_refuses(): void
    {
        $this->assertSame(['title'], array_keys($this->refusal(fn () => $this->writePost(['title' => null]))));
        $this->assertSame(['status'], array_keys($this->refusal(fn () => $this->writePost(['status' => 'published']))));
        $this->assertStringContainsString('lowercase letters, digits and single hyphens', $this->refusal(fn () => $this->writePost(['slug' => 'Hello']))['slug'][0]);
        $this->assertArrayHasKey('slug', $this->refusal(fn () => $this->writePost(['slug' => 'hello/world'])));
        $this->assertThrows(fn () => $this->writePost(['titel' => 'Hello']), InvalidArgumentException::class, 'has no field called titel to write.');

        $this->assertSame(0, DB::table('post')->count());
    }

    #[Test]
    public function a_path_another_entry_holds_is_refused_on_the_slug_and_nothing_is_written(): void
    {
        $this->writePost();

        $this->assertSame(
            ['slug' => ['The path /blog/hello is already taken in en.']],
            $this->refusal(fn () => $this->writePost(['title' => 'Another'])),
        );
        $this->assertSame([1, 1, 1], [DB::table('post')->count(), DB::table('post_locales')->count(), DB::table('uris')->count()]);
    }

    #[Test]
    public function an_update_moving_onto_a_taken_path_is_refused_and_writes_nothing(): void
    {
        $this->writePost();
        $other = $this->writePost(['title' => 'Other', 'slug' => 'other'])->id;

        $this->assertSame(
            ['slug' => ['The path /blog/hello is already taken in en.']],
            $this->refusal(fn () => Mainstay::update(Post::class, $other, ['slug' => 'hello'], locale: 'en', overrideAccess: true)),
        );
        $this->assertSame('other', Mainstay::findById(Post::class, $other)->slug);
        $this->assertSame(['/blog/hello', '/blog/other'], DB::table('uris')->orderBy('id')->pluck('uri')->all());
    }

    #[Test]
    public function a_save_clears_the_path_of_a_type_that_lost_its_route(): void
    {
        /* Memo has no route; a path left from one it had goes on its next
           save, or the catch-all would go on answering it. */
        $id = Mainstay::create(Memo::class, ['note' => 'Call back', 'title' => 'Printer'], locale: 'en', overrideAccess: true)->id;
        DB::table('uris')->insert(['site_id' => 1, 'locale' => 'en', 'uri' => '/memos/printer', 'type' => 'memo', 'entry_id' => $id]);

        Mainstay::update(Memo::class, $id, ['title' => 'Plotter'], locale: 'en', overrideAccess: true);

        $this->assertSame(0, DB::table('uris')->count());
    }

    #[Test]
    public function the_lookup_holds_one_path_per_entry_and_locale(): void
    {
        /* Every read joins it, so a second row would read the entry twice. */
        $id = $this->writePost()->id;

        $this->assertThrows(
            fn () => DB::table('uris')->insert(['site_id' => 1, 'locale' => 'en', 'uri' => '/blog/stray', 'type' => 'post', 'entry_id' => $id]),
            UniqueConstraintViolationException::class,
        );
        $this->assertSame([$id], $this->ids(Mainstay::find(Post::class)));
        $this->assertSame(1, Mainstay::paginate(Post::class)->total());
    }

    #[Test]
    public function a_seeders_own_transaction_survives_a_path_it_was_refused(): void
    {
        /* The refused insert is rolled back to a savepoint, which is what
           keeps Postgres, having abandoned the statement, accepting the next
           one. */
        DB::transaction(function () {
            $this->writePost();
            $this->refusal(fn () => $this->writePost(['title' => 'Another']));
            $this->writePost(['slug' => 'another']);
        });

        $this->assertSame(['hello', 'another'], Mainstay::find(Post::class)->pluck('slug')->all());
    }

    #[Test]
    public function a_path_longer_than_its_column_is_refused_on_the_fields_that_build_it(): void
    {
        $errors = $this->refusal(fn () => $this->writePost(['slug' => str_repeat('a', 250)]));

        $this->assertStringContainsString('is longer than the 255 characters a path can be', $errors['slug'][0]);
        $this->assertSame([0, 0, 0], [DB::table('post')->count(), DB::table('post_locales')->count(), DB::table('uris')->count()]);
    }

    #[Test]
    public function an_update_adds_a_translation_and_asks_for_its_localized_fields(): void
    {
        $id = $this->writePost()->id;

        /* status is a required localized select, which has no empty value
           to read a missing row as. */
        $this->assertEqualsCanonicalizing(['slug', 'status'], array_keys($this->refusal(
            fn () => Mainstay::update(Post::class, $id, ['title' => 'Hallo'], locale: 'nl', overrideAccess: true),
        )));

        $dutch = Mainstay::update(Post::class, $id, ['title' => 'Hallo', 'slug' => 'hallo', 'status' => 'draft'], locale: 'nl', overrideAccess: true);

        $this->assertSame(['Hallo', 'draft', '/nieuws/hallo'], [$dutch->title, $dutch->status, $dutch->uri]);

        $english = Mainstay::findById(Post::class, $id, locale: 'en');

        $this->assertSame(['Hello', 'live', '/blog/hello'], [$english->title, $english->status, $english->uri]);
    }

    #[Test]
    public function only_a_locale_written_out_adds_a_translation(): void
    {
        $post = $this->writePost();
        $memo = Mainstay::create(Memo::class, ['note' => 'Call back', 'title' => 'Printer'], locale: 'en', overrideAccess: true);

        /* A Dutch visitor's request, and an edit that names no locale. */
        App::setLocale('nl');

        $this->assertThrows(
            fn () => Mainstay::update(Post::class, $post->id, ['featured' => true], overrideAccess: true),
            RecordNotFoundException::class,
            "has no nl translation to update. Pass locale: 'nl' to add one.",
        );
        $this->assertThrows(fn () => Mainstay::update(Memo::class, $memo->id, ['title' => 'Plotter'], overrideAccess: true), RecordNotFoundException::class);
        $this->assertSame(0, DB::table('memo_locales')->where('locale', 'nl')->count());
        $this->assertFalse((bool) DB::table('post')->value('featured'));

        $this->assertSame('Plotter', Mainstay::update(Memo::class, $memo->id, ['title' => 'Plotter'], locale: 'nl', overrideAccess: true)->title);

        App::setLocale('en');
        $this->assertTrue(Mainstay::update(Post::class, $post->id, ['featured' => true], overrideAccess: true)->featured);
    }

    #[Test]
    public function an_update_changes_what_it_is_given_and_keeps_every_locales_path(): void
    {
        $id = $this->writePost()->id;
        Mainstay::update(Post::class, $id, ['title' => 'Hallo', 'slug' => 'hallo', 'status' => 'live'], locale: 'nl', overrideAccess: true);

        $moved = Mainstay::update(Post::class, $id, ['slug' => 'hello-again'], locale: 'en', overrideAccess: true);

        $this->assertSame(['Hello', '/blog/hello-again'], [$moved->title, $moved->uri]);
        $this->assertSame('/nieuws/hallo', Mainstay::findById(Post::class, $id, locale: 'nl')->uri, 'Rebuilt, not dropped, by a write in another locale.');

        Mainstay::update(Post::class, $id, ['featured' => true], locale: 'en', overrideAccess: true);

        $this->assertTrue(Mainstay::findById(Post::class, $id, locale: 'nl')->featured, 'A shared field is one value in every locale.');
    }

    #[Test]
    public function an_update_writes_only_the_columns_it_was_given(): void
    {
        $id = $this->writePost(['readingMinutes' => 4])->id;

        /* Another save, landing once this one has read the locale rows and
           before it writes anything. */
        $raced = false;
        DB::listen(function ($query) use ($id, &$raced) {
            $sql = strtolower($query->sql);

            if (! $raced && str_starts_with($sql, 'select') && str_contains($sql, 'post_locales')) {
                $raced = true;
                DB::table('post')->where('id', $id)->update(['reading_minutes' => 9]);
                DB::table('post_locales')->where('parent_id', $id)->update(['slug' => 'raced']);
            }
        });

        $post = Mainstay::update(Post::class, $id, ['featured' => true, 'title' => 'Changed'], locale: 'en', overrideAccess: true);

        $this->assertTrue($raced);

        $this->assertSame([true, 'Changed', 9, 'raced'], [$post->featured, $post->title, $post->readingMinutes, $post->slug]);
    }

    #[Test]
    public function an_update_a_delete_overtook_writes_nothing_and_gives_no_path_back(): void
    {
        $id = $this->writePost()->id;

        /* Another request trashing the entry once this save has loaded it. */
        $deleted = false;
        DB::listen(function ($query) use ($id, &$deleted) {
            $sql = strtolower($query->sql);

            if (! $deleted && str_starts_with($sql, 'select') && str_contains($sql, 'post_locales')) {
                $deleted = true;
                DB::table('post')->where('id', $id)->update(['deleted_at' => '2026-09-23 00:00:00']);
                DB::table('uris')->where('entry_id', $id)->delete();
            }
        });

        $this->assertThrows(fn () => Mainstay::update(Post::class, $id, ['title' => 'Changed'], locale: 'en', overrideAccess: true), RecordNotFoundException::class);
        $this->assertTrue($deleted);
        $this->assertSame('Hello', DB::table('post_locales')->value('title'));
        $this->assertSame(0, DB::table('uris')->count());
    }

    /*
     | Another save moving the post to /blog/moved, landing right after the
     | first statement whose SQL holds `$table`.
     */
    private function moveAfterFirstRead(int $id, string $table): Closure
    {
        $moved = false;
        DB::listen(function ($query) use ($id, $table, &$moved) {
            $sql = strtolower($query->sql);

            if (! $moved && str_starts_with($sql, 'select') && str_contains($sql, $table)) {
                $moved = true;
                DB::table('post_locales')->where('parent_id', $id)->update(['slug' => 'moved']);
                DB::table('uris')->where('entry_id', $id)->update(['uri' => '/blog/moved']);
            }
        });

        return function () use (&$moved) {
            return $moved;
        };
    }

    #[Test]
    public function a_read_a_move_overtook_answers_the_path_of_the_slug_it_read(): void
    {
        $id = $this->writePost()->id;
        $moved = $this->moveAfterFirstRead($id, 'post_locales');

        $post = Mainstay::findById(Post::class, $id, locale: 'en', overrideAccess: true);

        $this->assertTrue($moved());
        $this->assertSame("/blog/{$post->slug}", $post->uri);
    }

    #[Test]
    public function a_path_the_entry_moved_from_since_its_lookup_finds_nothing(): void
    {
        $id = $this->writePost()->id;
        $moved = $this->moveAfterFirstRead($id, 'uris');

        $found = Mainstay::findByUri('/blog/hello', locale: 'en', overrideAccess: true);

        $this->assertTrue($moved());
        $this->assertNull($found, 'Found at '.$found?->uri);
        $this->assertSame('moved', Mainstay::findByUri('/blog/moved', locale: 'en', overrideAccess: true)->slug);
    }

    #[Test]
    public function an_update_inside_a_callers_transaction_sees_a_delete_committed_since(): void
    {
        config()->set('database.connections.beside', config('database.connections.testing'));
        $id = $this->writePost()->id;

        /* The caller's transaction reads first, which is where MySQL takes the
           snapshot every plain read in it then answers from. */
        DB::beginTransaction();
        DB::table('post')->count();

        $trashed = $this->beside(function () use ($id) {
            DB::connection('beside')->table('post')->where('id', $id)->update(['deleted_at' => '2026-09-24 00:00:00']);
            DB::connection('beside')->table('uris')->where('entry_id', $id)->delete();
        });

        /* Committed, not rolled back, so whatever the update wrote stays to
           be seen. */
        try {
            $trashed
                ? $this->assertThrows(fn () => Mainstay::update(Post::class, $id, ['title' => 'Changed'], locale: 'en', overrideAccess: true), RecordNotFoundException::class)
                : Mainstay::update(Post::class, $id, ['title' => 'Changed'], locale: 'en', overrideAccess: true);
        } finally {
            DB::commit();
        }

        $this->assertSame($trashed ? ['Hello', 0] : ['Changed', 1], [DB::table('post_locales')->value('title'), DB::table('uris')->count()]);
    }

    #[Test]
    public function a_delete_inside_a_callers_transaction_takes_a_path_added_since(): void
    {
        config()->set('database.connections.beside', config('database.connections.testing'));
        $id = $this->writePost()->id;

        DB::beginTransaction();
        DB::table('post')->count();

        $this->beside(function () use ($id) {
            DB::connection('beside')->table('post_locales')->insert(['parent_id' => $id, 'site_id' => 1, 'locale' => 'nl', 'title' => 'Hallo', 'slug' => 'hallo', 'status' => 'live']);
            DB::connection('beside')->table('uris')->insert(['site_id' => 1, 'locale' => 'nl', 'uri' => '/nieuws/hallo', 'type' => 'post', 'entry_id' => $id]);
        });

        Mainstay::delete(Post::class, $id, overrideAccess: true);
        DB::commit();

        $this->assertSame(0, DB::table('uris')->count(), 'No path outlives the trash.');
    }

    #[Test]
    public function an_update_leaves_a_path_it_did_not_move_alone(): void
    {
        $id = $this->writePost()->id;
        $row = DB::table('uris')->first();

        Mainstay::update(Post::class, $id, ['featured' => true], locale: 'en', overrideAccess: true);

        $this->assertEquals($row, DB::table('uris')->first(), 'Not deleted and put back.');

        Mainstay::update(Post::class, $id, ['slug' => 'moved'], locale: 'en', overrideAccess: true);

        $this->assertSame([$row->id, '/blog/moved'], [DB::table('uris')->value('id'), DB::table('uris')->value('uri')]);
        $this->assertSame(1, DB::table('uris')->count());
    }

    #[Test]
    public function a_translation_another_save_added_first_is_updated_rather_than_refused(): void
    {
        $id = $this->writePost()->id;

        /* The other save's Dutch row lands once this one has found none. */
        $raced = false;
        DB::listen(function ($query) use ($id, &$raced) {
            $sql = strtolower($query->sql);

            if (! $raced && str_starts_with($sql, 'select') && str_contains($sql, 'post_locales') && ! str_contains($sql, 'join')) {
                $raced = true;
                DB::table('post_locales')->insert(['parent_id' => $id, 'site_id' => 1, 'locale' => 'nl', 'title' => 'Eerder', 'slug' => 'eerder', 'status' => 'draft']);
            }
        });

        $dutch = Mainstay::update(Post::class, $id, ['title' => 'Hallo', 'slug' => 'hallo', 'status' => 'live'], locale: 'nl', overrideAccess: true);

        $this->assertTrue($raced);
        $this->assertSame(['Hallo', '/nieuws/hallo'], [$dutch->title, $dutch->uri]);
        $this->assertSame(1, DB::table('post_locales')->where('locale', 'nl')->count());
    }

    #[Test]
    public function a_save_inside_a_callers_transaction_builds_paths_from_what_is_stored_now(): void
    {
        config()->set('database.connections.beside', config('database.connections.testing'));
        $id = Mainstay::create(Page::class, ['title' => 'Team', 'section' => 'about', 'slug' => 'team'], locale: 'en', overrideAccess: true)->id;
        Mainstay::update(Page::class, $id, ['title' => 'Ploeg', 'slug' => 'a'], locale: 'nl', overrideAccess: true);

        DB::beginTransaction();
        DB::table('page')->count();

        /* Another request renames the Dutch slug, path and all. */
        $renamed = $this->beside(function () use ($id) {
            DB::connection('beside')->table('page_locales')->where('parent_id', $id)->where('locale', 'nl')->update(['slug' => 'b']);
            DB::connection('beside')->table('uris')->where('entry_id', $id)->where('locale', 'nl')->update(['uri' => '/about/b']);
        });

        Mainstay::update(Page::class, $id, ['section' => 'work'], locale: 'en', overrideAccess: true);
        DB::commit();

        $this->assertSame($renamed ? '/work/b' : '/work/a', DB::table('uris')->where('locale', 'nl')->value('uri'), 'Built from the slug stored now, not the one in the snapshot.');
    }

    #[Test]
    public function a_save_inside_a_callers_transaction_sees_a_path_added_since(): void
    {
        config()->set('database.connections.beside', config('database.connections.testing'));
        $id = Mainstay::create(Page::class, ['title' => 'Team', 'section' => 'about', 'slug' => 'team'], locale: 'en', overrideAccess: true)->id;

        DB::beginTransaction();
        DB::table('page')->count();

        /* Another request adds the Dutch translation, path and all. */
        $added = $this->beside(function () use ($id) {
            DB::connection('beside')->table('page_locales')->insert(['parent_id' => $id, 'site_id' => 1, 'locale' => 'nl', 'title' => 'Ploeg', 'slug' => 'ploeg', 'tagline' => 'Welkom']);
            DB::connection('beside')->table('uris')->insert(['site_id' => 1, 'locale' => 'nl', 'uri' => '/about/ploeg', 'type' => 'page', 'entry_id' => $id]);
        });

        /* A shared field in the pattern moves both paths, the Dutch one only
           if the save sees the translation and the path it already has. */
        Mainstay::update(Page::class, $id, ['section' => 'work'], locale: 'en', overrideAccess: true);
        DB::commit();

        $this->assertSame($added ? ['/work/team', '/work/ploeg'] : ['/work/team'], DB::table('uris')->orderBy('locale')->pluck('uri')->all());
    }

    #[Test]
    public function a_translation_added_beside_a_callers_transaction_is_updated_rather_than_refused(): void
    {
        config()->set('database.connections.beside', config('database.connections.testing'));
        $id = $this->writePost()->id;

        DB::beginTransaction();
        DB::table('post')->count();

        $this->beside(fn () => DB::connection('beside')->table('post_locales')->insert(['parent_id' => $id, 'site_id' => 1, 'locale' => 'nl', 'title' => 'Eerder', 'slug' => 'eerder', 'status' => 'draft']));

        $dutch = Mainstay::update(Post::class, $id, ['title' => 'Hallo', 'slug' => 'hallo', 'status' => 'live'], locale: 'nl', overrideAccess: true);
        DB::commit();

        $this->assertSame('Hallo', $dutch->title);
        $this->assertSame(1, DB::table('post_locales')->where('locale', 'nl')->count());
    }

    #[Test]
    public function a_shared_field_in_the_pattern_moves_every_locales_path(): void
    {
        $id = Mainstay::create(Page::class, ['title' => 'Team', 'section' => 'about', 'slug' => 'team'], locale: 'en', overrideAccess: true)->id;
        Mainstay::update(Page::class, $id, ['title' => 'Ploeg', 'slug' => 'ploeg'], locale: 'nl', overrideAccess: true);

        Mainstay::update(Page::class, $id, ['section' => 'work'], locale: 'en', overrideAccess: true);

        $this->assertEqualsCanonicalizing(['/work/team', '/work/ploeg'], DB::table('uris')->pluck('uri')->all());
    }

    #[Test]
    public function a_type_with_nothing_localized_is_written_in_the_locale_it_is_given(): void
    {
        $memo = Mainstay::create(Memo::class, ['note' => 'Call back', 'title' => 'Printer'], locale: 'en', overrideAccess: true);
        $changed = Mainstay::update(Memo::class, $memo->id, ['title' => 'Plotter'], locale: 'en', overrideAccess: true);

        $this->assertSame('Plotter', $changed->title);
        $this->assertNull($changed->uri);
        $this->assertSame('Call back', $changed->note);

        $read = Mainstay::findById(Memo::class, $memo->id, locale: 'en');
        $this->assertFalse((new ReflectionProperty($read, 'note'))->isInitialized($read), 'A base field widened by the child is still internal.');
        $this->assertNull(Mainstay::findById(Memo::class, $memo->id, locale: 'nl'), 'Only in the locales it was written in.');
    }

    #[Test]
    public function delete_trashes_every_locale_and_takes_the_paths_with_it(): void
    {
        $id = $this->writePost()->id;
        Mainstay::update(Post::class, $id, ['title' => 'Hallo', 'slug' => 'hallo', 'status' => 'live'], locale: 'nl', overrideAccess: true);

        Mainstay::delete(Post::class, $id, overrideAccess: true);

        $this->assertNull(Mainstay::findById(Post::class, $id, locale: 'en'));
        $this->assertNull(Mainstay::findById(Post::class, $id, locale: 'nl'));
        $this->assertNotNull(DB::table('post')->value('deleted_at'));
        $this->assertSame(DB::table('post')->value('deleted_at'), DB::table('post')->value('updated_at'));
        $this->assertSame(2, DB::table('post_locales')->count(), 'Trashed, not removed.');
        $this->assertSame(0, DB::table('uris')->count());

        $this->assertThrows(fn () => Mainstay::delete(Post::class, $id, overrideAccess: true), RecordNotFoundException::class);
        $this->assertThrows(fn () => Mainstay::update(Post::class, $id, ['title' => 'Back'], overrideAccess: true), RecordNotFoundException::class);
    }

    #[Test]
    public function an_entry_on_another_site_cannot_be_written_from_this_one(): void
    {
        $campaign = DB::table('sites')->insertGetId(['handle' => 'campaign', 'name' => 'Campaign', 'hostname' => 'campaign.test']);
        $id = $this->insert([], ['en' => []], $campaign);

        $this->assertThrows(fn () => Mainstay::update(Post::class, $id, ['title' => 'Taken'], overrideAccess: true), RecordNotFoundException::class);
    }

    #[Test]
    public function a_route_map_has_to_name_every_content_locale(): void
    {
        config()->set('mainstay.locales', ['en' => '/', 'nl' => '/nl', 'de' => '/de']);

        $this->assertThrows(
            fn () => $this->writePost(),
            InvalidArgumentException::class,
            '#[Route] has patterns for en, nl, and mainstay.locales holds en, nl, de.',
        );
    }

    #[Test]
    public function rich_text_is_written_and_read_back_as_a_document(): void
    {
        $document = json_decode(file_get_contents(__DIR__.'/Fixtures/document.json'), true);
        $paragraph = fn (string $text) => ['type' => 'doc', 'content' => [['type' => 'paragraph', 'content' => [['type' => 'text', 'text' => $text]]]]];

        $id = Mainstay::create(Guide::class, ['title' => 'Fields', 'slug' => 'fields', 'body' => $document, 'aside' => $paragraph('Shared')], locale: 'en', overrideAccess: true)->id;
        Mainstay::update(Guide::class, $id, ['title' => 'Velden', 'body' => $paragraph('Nederlands')], locale: 'nl', overrideAccess: true);

        /* A save of another field on a row that holds documents checks them
           as the trees they are, not as the strings they are kept in. */
        Mainstay::update(Guide::class, $id, ['title' => 'Every field'], locale: 'en', overrideAccess: true);

        /* What a read handed out is written back as it was read. */
        Mainstay::update(Guide::class, $id, ['aside' => Mainstay::findById(Guide::class, $id, locale: 'en')->aside], locale: 'en', overrideAccess: true);

        $en = Mainstay::findById(Guide::class, $id, locale: 'en');
        $nl = Mainstay::findById(Guide::class, $id, locale: 'nl');

        $this->assertSame('Every field', $en->title);
        $this->assertInstanceOf(Document::class, $en->body);
        /* Equal rather than the same: MySQL keeps an object's keys in an
           order of its own. */
        $this->assertEquals($document, $en->body->toArray());
        $this->assertSame((new Document($document))->toHtml(), $en->body->toHtml());
        $this->assertSame('<p>Nederlands</p>', $nl->body->toHtml());
        $this->assertSame('<p>Shared</p>', $nl->aside->toHtml());
        $this->assertSame('<p>Shared</p>', $en->aside->toHtml());

        $this->artisan('mainstay:schema:check')->assertSuccessful();
    }

    #[Test]
    public function rich_text_outside_the_schema_is_refused_where_it_goes_wrong(): void
    {
        foreach ([
            ['type' => 'doc', 'content' => [['type' => 'image', 'attrs' => ['src' => 'x.png']]]],
            '<p>Markup</p>',
        ] as $body) {
            try {
                Mainstay::create(Guide::class, ['title' => 'Refused', 'slug' => 'refused', 'body' => $body], locale: 'en', overrideAccess: true);
                $this->fail('A body the schema does not hold was written.');
            } catch (ValidationException $exception) {
                $this->assertSame(
                    is_array($body) ? 'The body field has a node at content.0 of a type it does not know: image.' : 'The body field must be an array.',
                    $exception->errors()['body'][0],
                );
            }
        }

        $this->assertSame(0, DB::table('guide')->count());
    }

    #[Test]
    public function a_rich_text_column_that_does_not_parse_reads_as_none(): void
    {
        $id = Mainstay::create(Guide::class, ['title' => 'Fields', 'slug' => 'fields'], locale: 'en', overrideAccess: true)->id;
        $corrupt = fn () => DB::table('guide')->where('id', $id)->update(['aside' => '{"type": "doc", "content": [']);

        /* Postgres and MySQL check a json column's JSON themselves; SQLite and
           SQL Server keep it as text, and a row can hold anything. */
        if (in_array(DB::getDriverName(), ['pgsql', 'mysql', 'mariadb'], true)) {
            $this->assertThrows($corrupt, QueryException::class);

            return;
        }

        $corrupt();

        /* A read finds no document; a save is refused naming the field, as one
           of a date column holding something else is. */
        $this->assertNull(Mainstay::findById(Guide::class, $id, locale: 'en')->aside);
        $this->assertSame(
            ['aside' => ['The aside field must be an array.']],
            $this->refusal(fn () => Mainstay::update(Guide::class, $id, ['title' => 'Every field'], locale: 'en', overrideAccess: true)),
        );
    }

    #[Test]
    public function json_that_is_not_the_tree_its_field_holds_reads_as_none(): void
    {
        $id = Mainstay::create(Guide::class, ['title' => 'Fields', 'slug' => 'fields'], locale: 'en', overrideAccess: true)->id;
        DB::table('guide')->where('id', $id)->update(['aside' => '42']);

        $this->assertNull(Mainstay::findById(Guide::class, $id, locale: 'en')->aside);
        $this->assertSame(['aside'], array_keys($this->refusal(fn () => Mainstay::update(Guide::class, $id, ['title' => 'Every field'], locale: 'en', overrideAccess: true))));

        /* A list of blocks where a content is kept, as the field holding an
           entry's blocks before its content did leaves it. */
        DB::table('guide')->where('id', $id)->update(['aside' => null]);
        DB::table('guide_locales')->where('parent_id', $id)->update(['content' => '[{"id": "a", "type": "callout", "data": {"heading": "Keyed"}}]']);

        $this->assertNull(Mainstay::findById(Guide::class, $id, locale: 'en')->content);
        $this->assertSame(['content'], array_keys($this->refusal(fn () => Mainstay::update(Guide::class, $id, ['title' => 'Every field'], locale: 'en', overrideAccess: true))));

        /* A document is read as stored, one outside the schema included. */
        $outside = ['type' => 'doc', 'content' => [['type' => 'image']]];
        DB::table('guide')->where('id', $id)->update(['aside' => json_encode($outside)]);

        $this->assertSame($outside, Mainstay::findById(Guide::class, $id, locale: 'en')->aside->toArray());
    }

    #[Test]
    public function a_required_rich_text_field_holding_no_document_is_left_out_of_a_read(): void
    {
        $this->declare(BodiedArticle::class);
        $this->artisan('mainstay:sync')->assertSuccessful();
        $body = ['type' => 'doc', 'content' => [['type' => 'paragraph']]];
        $id = Mainstay::create(BodiedArticle::class, ['title' => 'Bodied', 'readingMinutes' => 1, 'status' => 'live', 'body' => $body], overrideAccess: true)->id;

        /* Its property cannot hold the null the field reads as, so the read
           leaves it unset, as it does a field the caller may not see. */
        foreach (['42', '"x"', '{}', '{"type":"doc"}'] as $stored) {
            DB::table('article')->where('id', $id)->update(['body' => $stored]);
            $read = Mainstay::findById(BodiedArticle::class, $id, overrideAccess: true);

            $this->assertFalse((new ReflectionProperty($read, 'body'))->isInitialized($read), $stored);
            $this->assertSame('Bodied', $read->title);
        }
    }

    #[Test]
    public function a_stored_tree_the_caller_may_not_see_is_neither_checked_nor_named(): void
    {
        Gate::policy(Guide::class, PublisherPolicy::class);
        $id = Mainstay::create(Guide::class, ['title' => 'Notes', 'slug' => 'notes'], locale: 'en', overrideAccess: true)->id;
        $unreadable = ['42'];

        /* Postgres and MySQL check a json column's JSON themselves; SQLite and
           SQL Server keep it as text, and a row can hold what does not parse. */
        if (in_array(DB::getDriverName(), ['pgsql', 'mysql', 'mariadb'], true)) {
            $this->assertThrows(fn () => DB::table('guide')->where('id', $id)->update(['notes' => '{"type": "doc"']), QueryException::class);
        } else {
            $unreadable[] = '{"type": "doc"';
        }

        foreach ($unreadable as $notes) {
            DB::table('guide')->where('id', $id)->update(['notes' => $notes]);

            $this->assertSame('Seen', Mainstay::update(Guide::class, $id, ['title' => 'Seen'], locale: 'en')->title);
            $this->assertSame(['notes'], array_keys($this->refusal(fn () => Mainstay::update(Guide::class, $id, ['title' => 'Other'], locale: 'en', overrideAccess: true))));
        }
    }

    #[Test]
    public function what_json_cannot_hold_is_refused_by_name_before_anything_is_written(): void
    {
        $bad = "bad \xB1 byte";

        $this->assertSame(
            ['body' => ['The body field holds something JSON cannot: Malformed UTF-8 characters, possibly incorrectly encoded.']],
            $this->refusal(fn () => Mainstay::create(Guide::class, ['title' => 'Bytes', 'slug' => 'bytes', 'body' => ['type' => 'doc', 'content' => [['type' => 'paragraph', 'content' => [['type' => 'text', 'text' => $bad]]]]]], locale: 'en', overrideAccess: true)),
        );
        $this->assertSame(['content'], array_keys($this->refusal(fn () => Mainstay::create(Guide::class, ['title' => 'Bytes', 'slug' => 'bytes', 'content' => $this->content([['type' => 'callout', 'data' => ['heading' => $bad]]])], locale: 'en', overrideAccess: true))));

        /* A number every rule takes, which only its field's serializing
           makes infinite. */
        $this->assertSame(
            ['content' => ['The content field holds something JSON cannot: Inf and NaN cannot be JSON encoded.']],
            $this->refusal(fn () => Mainstay::create(Guide::class, ['title' => 'Huge', 'slug' => 'huge', 'content' => ['type' => 'doc', 'content' => [$this->holding(['type' => 'gallery', 'data' => []], ['type' => 'slide', 'data' => ['title' => 'Heavy', 'weight' => '1e999']])]]], locale: 'en', overrideAccess: true)),
        );
        $this->assertSame(0, DB::table('guide')->count());
    }

    #[Test]
    public function every_entry_holds_content_in_each_language_or_one_for_all(): void
    {
        $this->declare(Guide::class, Leaflet::class, Genre::class);
        $this->artisan('mainstay:sync')->assertSuccessful();

        $this->assertTrue(Schema::hasColumn('guide_locales', 'content'), 'Content is translated, so it is kept beside the title.');
        $this->assertTrue(Schema::hasColumn('genre_locales', 'content'), 'A term holds content as every entry does.');
        $this->assertTrue(Schema::hasColumn('leaflet', 'content'), 'One content for every language is kept on the main row.');
        $this->assertFalse(Schema::hasColumn('leaflet_locales', 'content'));

        $paragraph = fn (string $text) => ['type' => 'doc', 'content' => [['type' => 'paragraph', 'content' => [['type' => 'text', 'text' => $text]]]]];

        $guide = Mainstay::create(Guide::class, ['title' => 'Text', 'slug' => 'text', 'content' => $paragraph('English')], locale: 'en', overrideAccess: true)->id;
        Mainstay::update(Guide::class, $guide, ['title' => 'Tekst', 'content' => $paragraph('Nederlands')], locale: 'nl', overrideAccess: true);
        $leaflet = Mainstay::create(Leaflet::class, ['title' => 'Leaflet', 'content' => $paragraph('Every language')], locale: 'en', overrideAccess: true)->id;
        Mainstay::update(Leaflet::class, $leaflet, ['title' => 'Folder'], locale: 'nl', overrideAccess: true);
        $genre = Mainstay::create(Genre::class, ['title' => 'Noir', 'slug' => 'noir', 'content' => $paragraph('Dark')], locale: 'en', overrideAccess: true)->id;

        $this->assertSame('<p>English</p>', Mainstay::findById(Guide::class, $guide, locale: 'en')->content->toHtml());
        $this->assertSame('<p>Nederlands</p>', Mainstay::findById(Guide::class, $guide, locale: 'nl')->content->toHtml());
        $this->assertSame('<p>Every language</p>', Mainstay::findById(Leaflet::class, $leaflet, locale: 'nl')->content->toHtml());
        $this->assertSame('<p>Dark</p>', Mainstay::findById(Genre::class, $genre, locale: 'en')->content->toHtml());
        $this->assertSame([], Mainstay::findById(Guide::class, $guide, locale: 'en')->content->blocks(), 'Text alone holds no blocks.');

        /* Nothing written is none, as an empty rich text is. */
        $empty = Mainstay::create(Guide::class, ['title' => 'Empty', 'slug' => 'empty'], locale: 'en', overrideAccess: true);
        $this->assertNull($empty->content);
        $this->assertNull(Mainstay::findById(Guide::class, $empty->id, locale: 'en')->content);

        $this->artisan('mainstay:schema:check')->assertSuccessful();
    }

    #[Test]
    public function a_block_is_held_only_at_the_top_of_a_content_whose_type_names_it(): void
    {
        $paragraph = ['type' => 'paragraph', 'content' => [['type' => 'text', 'text' => 'Item']]];
        $callout = ['type' => 'block', 'attrs' => ['type' => 'callout', 'data' => ['heading' => 'Inside']]];

        foreach ([
            [Guide::class, ['type' => 'doc', 'content' => [['type' => 'bullet_list', 'content' => [['type' => 'list_item', 'content' => [$paragraph, $callout]]]]]], 'The content field puts the block at content.0.content.0.content.1 in a list_item, which cannot hold one.'],
            [Guide::class, ['type' => 'doc', 'content' => [['type' => 'blockquote', 'content' => [$callout]]]], 'The content field puts the block at content.0.content.0 in a blockquote, which cannot hold one.'],
            [Post::class, ['type' => 'doc', 'content' => [$callout]], 'The content field puts the block at content.0 in a doc, which cannot hold one.'],
        ] as [$type, $content, $message]) {
            $this->assertSame(
                $message,
                $this->refusal(fn () => Mainstay::create($type, ['title' => 'Inside', 'slug' => 'inside', 'content' => $content, ...($type === Post::class ? ['status' => 'live'] : [])], locale: 'en', overrideAccess: true))['content'][0] ?? null,
            );
        }

        /* Headings run from 1 to 6, as in a rich text field. */
        $this->assertSame(
            ['The content field gives the heading at content.0 a level other than 1 to 6.'],
            $this->refusal(fn () => Mainstay::create(Guide::class, ['title' => 'Deep', 'slug' => 'deep', 'content' => ['type' => 'doc', 'content' => [['type' => 'heading', 'attrs' => ['level' => 7], 'content' => [['type' => 'text', 'text' => 'Seven']]]]]], locale: 'en', overrideAccess: true))['content'],
        );

        /* Nor in a rich text field, which holds text alone. */
        $this->assertSame(
            ['The body field puts the block at content.0 in a doc, which cannot hold one.'],
            $this->refusal(fn () => Mainstay::create(Guide::class, ['title' => 'Body', 'slug' => 'body', 'body' => ['type' => 'doc', 'content' => [$callout]]], locale: 'en', overrideAccess: true))['body'],
        );
    }

    #[Test]
    public function blocks_are_written_and_read_back_as_blocks(): void
    {
        $careful = ['type' => 'doc', 'content' => [['type' => 'paragraph', 'content' => [['type' => 'text', 'text' => 'Careful']]]]];

        $id = Mainstay::create(Guide::class, ['title' => 'Blocks', 'slug' => 'blocks', 'content' => ['type' => 'doc', 'content' => [
            $this->block(['type' => 'callout', 'data' => ['heading' => 'Note', 'text' => $careful, 'on' => '2026-09-30']]),
            ['type' => 'paragraph', 'content' => [['type' => 'text', 'text' => 'Between']]],
            $this->holding(['type' => 'gallery', 'data' => ['caption' => 'Shots']], ['type' => 'slide', 'data' => ['title' => 'One']], ['type' => 'slide', 'data' => ['title' => 'Two']]),
        ]]], locale: 'en', overrideAccess: true)->id;
        Mainstay::update(Guide::class, $id, ['title' => 'Blokken', 'content' => $this->content([
            ['id' => 'kept', 'type' => 'callout', 'data' => ['heading' => 'Let op', 'tone' => 'warning']],
        ])], locale: 'nl', overrideAccess: true);

        $read = Mainstay::findById(Guide::class, $id, locale: 'en');
        [$callout, $gallery] = $read->content->blocks();
        $ids = fn (Guide $guide) => [$guide->content->blocks()[0]->id, $guide->content->blocks()[1]->id, ...array_map(fn (Slide $slide) => $slide->id, $guide->content->blocks()[1]->inner())];

        $this->assertInstanceOf(Callout::class, $callout);
        $this->assertSame('Note', $callout->heading);
        $this->assertSame('info', $callout->tone, 'Left out, a field takes the default its property declares.');
        $this->assertInstanceOf(CarbonImmutable::class, $callout->on);
        $this->assertSame('2026-09-30', $callout->on->format('Y-m-d'));
        $this->assertSame('<p>Careful</p>', $callout->text->toHtml());
        $this->assertStringContainsString('"text":{"type":"doc"', json_encode($read->content), 'A document inside a block encodes as the tree it is.');
        $this->assertInstanceOf(Gallery::class, $gallery);
        $this->assertSame(['One', 'Two'], array_map(fn (Slide $slide) => $slide->title, $gallery->inner()), 'The blocks inside one are its inner blocks, in their order.');
        $this->assertSame([], $callout->inner());
        $this->assertCount(4, array_unique($ids($read)), 'Every block, the ones inside another included, is given an id of its own.');
        $this->assertSame(array_slice($ids($read), 2), array_column(array_column($read->content->toArray()['content'][2]['content'], 'attrs'), 'id'), 'The document holds them inside the block, by the ids read.');
        $this->assertSame(['block', 'paragraph', 'block'], array_column($read->content->toArray()['content'], 'type'), 'Text and blocks keep their order.');
        $this->assertSame($callout->id, $read->content->toArray()['content'][0]['attrs']['id'], 'A block in the document and the block read are one.');

        /* A save of another field keeps every block as it was, and a content
           written back as a read handed it out keeps its blocks' ids. */
        Mainstay::update(Guide::class, $id, ['title' => 'Every block'], locale: 'en', overrideAccess: true);
        Mainstay::update(Guide::class, $id, ['content' => $read->content], locale: 'en', overrideAccess: true);
        $this->assertSame($ids($read), $ids(Mainstay::findById(Guide::class, $id, locale: 'en')));

        $nl = Mainstay::findById(Guide::class, $id, locale: 'nl');
        $this->assertCount(1, $nl->content->blocks());
        $this->assertSame('kept', $nl->content->blocks()[0]->id);
        $this->assertSame('warning', $nl->content->blocks()[0]->tone);

        $this->artisan('mainstay:schema:check')->assertSuccessful();
    }

    #[Test]
    public function a_block_is_checked_by_its_own_rules_where_it_is(): void
    {
        foreach ([
            [[
                $this->block(['type' => 'callout', 'data' => ['heading' => 'Fine']]),
                $this->holding(['type' => 'gallery', 'data' => []], ['type' => 'slide', 'data' => ['title' => 'Fine']], ['type' => 'slide', 'data' => []]),
                $this->block(['type' => 'banner', 'data' => []]),
                $this->block(['type' => 'callout', 'data' => ['heading' => 'Late', 'on' => 'not a date']]),
                $this->block(['type' => 'callout', 'data' => ['heading' => 'Red', 'colour' => 'red']]),
                $this->block(['type' => 'callout', 'data' => ['heading' => 'Tagged'], 'tags' => ['new']]),
            ], ['content.content.1.content.1.attrs.data.title', 'content.content.2.attrs.type', 'content.content.3.attrs.data.on', 'content.content.4.attrs.data', 'content.content.5.attrs']],
            [[
                $this->block(['id' => 'twice', 'type' => 'slide', 'data' => ['title' => 'One']]),
            ], ['content.content.0.attrs.type']],
            [[
                $this->block(['id' => 'twice', 'type' => 'callout', 'data' => ['heading' => 'One']]),
                $this->block(['id' => 'twice', 'type' => 'callout', 'data' => ['heading' => 'Two']]),
            ], ['content.content.1.attrs.id']],
            /* Inside a block, the blocks it names, each by its own rules and
               with an id no block before it holds; none inside one naming none,
               and no text inside one naming none. */
            [[
                $this->holding(['type' => 'gallery', 'data' => []], ['type' => 'callout', 'data' => ['heading' => 'Stray']]),
                $this->holding(['type' => 'gallery', 'data' => []], ['id' => 'twice', 'type' => 'slide', 'data' => ['title' => 'One']], ['id' => 'twice', 'type' => 'slide', 'data' => ['title' => 'Two']]),
                $this->holding(['type' => 'callout', 'data' => ['heading' => 'Holding']], ['type' => 'slide', 'data' => ['title' => 'Inside']]),
                ['type' => 'block', 'attrs' => ['type' => 'gallery', 'data' => []], 'content' => [['type' => 'paragraph']]],
            ], ['content.content.0.content.0.attrs.type', 'content.content.1.content.1.attrs.id', 'content.content.2.content', 'content.content.3.content']],
        ] as [$blocks, $keys]) {
            try {
                Mainstay::create(Guide::class, ['title' => 'Refused', 'slug' => 'refused', 'content' => ['type' => 'doc', 'content' => $blocks]], locale: 'en', overrideAccess: true);
                $this->fail('Blocks their rules refuse were written.');
            } catch (ValidationException $exception) {
                $this->assertEqualsCanonicalizing($keys, array_keys($exception->errors()));
            }
        }

        /* The blocks as a list, where the content is a document of them. */
        $this->assertSame(['content'], array_keys($this->refusal(fn () => Mainstay::create(Guide::class, ['title' => 'Listed', 'slug' => 'listed', 'content' => [['type' => 'callout', 'data' => ['heading' => 'Listed']]]], locale: 'en', overrideAccess: true))));
        $this->assertSame(0, DB::table('guide')->count());
    }

    #[Test]
    public function text_is_held_inside_a_block_whose_class_names_text(): void
    {
        $this->app['view']->addLocation(__DIR__.'/Fixtures/views');
        $text = fn (string $words) => ['type' => 'text', 'text' => $words];
        $panel = ['type' => 'block', 'attrs' => ['type' => 'panel', 'data' => []], 'content' => [
            ['type' => 'heading', 'attrs' => ['level' => 2], 'content' => [$text('Opening hours')]],
            $this->block(['type' => 'slide', 'data' => ['title' => 'Mornings']]),
            ['type' => 'paragraph', 'content' => [$text('Closed on '), [...$text('Mondays'), 'marks' => [['type' => 'strong']]]]],
        ]];

        $id = Mainstay::create(Guide::class, ['title' => 'Inside', 'slug' => 'inside', 'content' => ['type' => 'doc', 'content' => [$panel]]], locale: 'en', overrideAccess: true)->id;
        $read = Mainstay::findById(Guide::class, $id, locale: 'en');
        [$block] = $read->content->blocks();

        $this->assertSame(['Mornings'], array_map(fn (Slide $slide) => $slide->title, $block->inner()), 'Its inner blocks are the blocks among the text.');
        $this->assertSame(['heading', 'block', 'paragraph'], array_column($block->innerContent()->toArray()['content'], 'type'));
        $this->assertSame(['heading', 'block', 'paragraph'], array_column($read->content->toArray()['content'][0]['content'], 'type'), 'The document holds the text inside the block, in its order.');
        $this->assertSame("<section><h2>Opening hours</h2><p>Mornings</p>\n<p>Closed on <strong>Mondays</strong></p></section>", trim($read->content->toHtml()), '@inner prints the text and the blocks in their order.');
        $this->assertSame([], (new Panel)->inner(), 'A block given nothing holds nothing.');
        $this->assertSame([[], true], [($alone = new Blocks(text: true))->of, $alone->text], 'A block may hold text alone.');

        /* For the editor, the text inside it is the document's, and the
           block's own HTML leaves room for it. */
        $editing = json_decode(Str::between($read->content->editing()->toHtml(), '>', '</script>'), true);
        $this->assertSame('Opening hours', $editing['doc']['content'][0]['content'][0]['content'][0]['text']);
        $this->assertSame('<section><template data-mainstay-inner></template></section>', trim($editing['blocks'][$block->id]));

        /* Text inside one is checked as text is, where it is. */
        $this->assertSame(
            ['The content field links the text at content.0.content.0.content.0 to something other than a web, mail or phone address or a path.'],
            $this->refusal(fn () => Mainstay::create(Guide::class, ['title' => 'Linked', 'slug' => 'linked', 'content' => ['type' => 'doc', 'content' => [
                ['type' => 'block', 'attrs' => ['type' => 'panel', 'data' => []], 'content' => [['type' => 'paragraph', 'content' => [[...$text('Here'), 'marks' => [['type' => 'link', 'attrs' => ['href' => 'javascript:alert(1)']]]]]]]],
            ]]], locale: 'en', overrideAccess: true))['content'],
        );
        $this->assertSame(
            ['Gallery holds no text inside it.'],
            $this->refusal(fn () => Mainstay::create(Guide::class, ['title' => 'Stray', 'slug' => 'stray', 'content' => ['type' => 'doc', 'content' => [
                ['type' => 'block', 'attrs' => ['type' => 'gallery', 'data' => []], 'content' => [['type' => 'paragraph', 'content' => [$text('Stray')]]]],
            ]]], locale: 'en', overrideAccess: true))['content.content.0.content'],
        );

        /* A block among the text is checked as one anywhere is. */
        $this->assertSame(['content.content.0.content.1.attrs.data.title'], array_keys($this->refusal(fn () => Mainstay::create(Guide::class, ['title' => 'Untitled', 'slug' => 'untitled', 'content' => ['type' => 'doc', 'content' => [
            ['type' => 'block', 'attrs' => ['type' => 'panel', 'data' => []], 'content' => [['type' => 'paragraph', 'content' => [$text('Before')]], $this->block(['type' => 'slide', 'data' => []])]],
        ]]], locale: 'en', overrideAccess: true))));

        /* Text stored inside a block that holds none is not read. */
        $stored = Mainstay::fields(Guide::class)['content']->cast(['type' => 'doc', 'content' => [
            ['type' => 'block', 'attrs' => ['type' => 'gallery', 'data' => []], 'content' => [['type' => 'paragraph', 'content' => [$text('Stray')]], $this->block(['type' => 'slide', 'data' => ['title' => 'Kept']])]],
        ]]);
        $this->assertSame(['block'], array_column($stored->toArray()['content'][0]['content'], 'type'));
    }

    #[Test]
    public function blocks_built_by_hand_are_checked_as_blocks_written_as_data_are(): void
    {
        $slide = new Slide;
        $slide->title = 'Built';
        $gallery = new Gallery;
        $stray = new Callout;
        $stray->heading = 'In the wrong block';

        foreach ([
            [[$this->holding($gallery, $slide), $this->holding($gallery, $stray)], ['content.content.1.content.0.attrs.type']],
            [[$this->holding($gallery, new Slide)], ['content.content.0.content.0.attrs.data.title']],
        ] as [$blocks, $keys]) {
            try {
                Mainstay::create(Guide::class, ['title' => 'By hand', 'slug' => 'by-hand', 'content' => ['type' => 'doc', 'content' => $blocks]], locale: 'en', overrideAccess: true);
                $this->fail('Blocks their rules refuse were written.');
            } catch (ValidationException $exception) {
                $this->assertEqualsCanonicalizing($keys, array_keys($exception->errors()));
            }
        }

        $id = Mainstay::create(Guide::class, ['title' => 'By hand', 'slug' => 'by-hand', 'content' => ['type' => 'doc', 'content' => [$this->holding($gallery, $slide)]]], locale: 'en', overrideAccess: true)->id;

        $this->assertSame('Built', Mainstay::findById(Guide::class, $id, locale: 'en')->content->blocks()[0]->inner()[0]->title);
    }

    #[Test]
    public function a_block_the_type_no_longer_names_is_not_there(): void
    {
        $id = Mainstay::create(Guide::class, ['title' => 'Old', 'slug' => 'old', 'content' => $this->content([['type' => 'callout', 'data' => ['heading' => 'Kept']]])], locale: 'en', overrideAccess: true)->id;
        $content = fn () => json_decode(DB::table('guide_locales')->where('parent_id', $id)->value('content'), true);

        /* A block of a type the type has since stopped naming, and one stored
           before its tone was declared and after a field and a key of its
           own were taken off it. */
        $stored = $content();
        unset($stored['content'][0]['attrs']['data']['tone']);
        $stored['content'][0]['attrs']['data']['retired'] = 'Taken off the block';
        $stored['content'][0]['attrs']['meta'] = ['by' => 'an old seeder'];
        $stored['content'][] = ['type' => 'block', 'attrs' => ['id' => 'gone', 'type' => 'banner', 'data' => ['text' => 'Retired']]];
        DB::table('guide_locales')->where('parent_id', $id)->update(['content' => json_encode($stored)]);

        Mainstay::update(Guide::class, $id, ['title' => 'Still saves'], locale: 'en', overrideAccess: true);
        $read = Mainstay::findById(Guide::class, $id, locale: 'en');

        $this->assertSame('Still saves', $read->title);
        $this->assertCount(1, $read->content->blocks());
        $this->assertCount(1, $read->content->toArray()['content'], 'The document read holds only what it draws.');
        $this->assertSame('info', $read->content->blocks()[0]->tone, 'A field a block was stored without takes its default.');
        $this->assertStringContainsString('Retired', DB::table('guide_locales')->where('parent_id', $id)->value('content'), 'Nothing is thrown away until the content is written.');

        /* A content holding nothing else reads as nothing, and still saves. */
        DB::table('guide_locales')->where('parent_id', $id)->update(['content' => json_encode(['type' => 'doc', 'content' => [end($stored['content'])]])]);
        $this->assertSame('Saved', Mainstay::update(Guide::class, $id, ['title' => 'Saved'], locale: 'en', overrideAccess: true)->title);
        $this->assertSame([], Mainstay::findById(Guide::class, $id, locale: 'en')->content->blocks());
    }

    #[Test]
    public function a_block_keeps_the_id_it_was_given_and_is_given_one_for_none(): void
    {
        $id = Mainstay::create(Guide::class, ['title' => 'Ids', 'slug' => 'ids', 'content' => $this->content(array_map(
            fn (?string $id) => ['id' => $id, 'type' => 'callout', 'data' => ['heading' => 'Kept']],
            ['', ' ', null, '1', '01'],
        ))], locale: 'en', overrideAccess: true)->id;

        $ids = fn () => array_map(fn (Callout $callout) => $callout->id, Mainstay::findById(Guide::class, $id, locale: 'en')->content->blocks());
        $read = $ids();

        $this->assertSame(['1', '01'], array_slice($read, 3), 'Two ids are two strings, however alike as numbers.');
        $this->assertCount(5, array_unique($read), 'A blank id is none, and each block given none is given its own.');
        $this->assertSame($read, $ids(), 'An id given is kept, read after read.');

        /* Two blocks stored with one id, around the layer, read as two. */
        $stored = json_decode(DB::table('guide_locales')->where('parent_id', $id)->value('content'), true);
        $stored['content'][4]['attrs']['id'] = '1';
        DB::table('guide_locales')->where('parent_id', $id)->update(['content' => json_encode($stored)]);

        $this->assertCount(5, array_unique($ids()));
    }

    #[Test]
    public function one_id_is_one_blocks_anywhere_in_the_content(): void
    {
        $callout = fn (string $id, mixed $text = null) => ['id' => $id, 'type' => 'callout', 'data' => ['heading' => 'Note', 'text' => $text]];
        $gallery = fn (string $id) => ['id' => $id, 'type' => 'gallery', 'data' => []];
        $slide = fn (string $id) => ['id' => $id, 'type' => 'slide', 'data' => ['title' => 'Slide']];
        $create = fn (array $nodes) => Mainstay::create(Guide::class, ['title' => 'Ids', 'slug' => 'ids-'.Str::lower(Str::random(8)), 'content' => ['type' => 'doc', 'content' => $nodes]], locale: 'en', overrideAccess: true);

        /* Refused at the later block, whatever lies between the two. */
        $before = DB::table('guide')->count();

        foreach ([
            'side by side' => [[$this->block($callout('a')), $this->block($callout('a'))], 'content.content.1.attrs.id'],
            'a block and one inside it' => [[$this->holding($gallery('a'), $slide('a'))], 'content.content.0.content.0.attrs.id'],
            'inside two blocks' => [[$this->holding($gallery('g'), $slide('a')), $this->holding($gallery('h'), $slide('a'))], 'content.content.1.content.0.attrs.id'],
            'inside one and after it' => [[$this->holding($gallery('g'), $slide('a')), $this->block($callout('a'))], 'content.content.1.attrs.id'],
        ] as $case => [$nodes, $key]) {
            $this->assertSame([$key], array_keys($this->refusal(fn () => $create($nodes))), $case);
        }

        $this->assertSame($before, DB::table('guide')->count(), 'A refused content writes nothing.');

        /* Ids alike only as numbers or letters are two, and a rich text
           field in a block's data holds no block whose id could repeat. */
        $mentioned = ['type' => 'doc', 'content' => [['type' => 'paragraph', 'content' => [['type' => 'text', 'text' => 'a']]]]];
        $read = $create([$this->holding($gallery('a'), $slide('A'), $slide('1')), $this->block($callout('01', $mentioned))]);
        $ids = fn (int $id) => array_map(fn (Block $block) => $block->id, Mainstay::findById(Guide::class, $id, locale: 'en')->content->blocks());

        $this->assertSame(['a', '01'], $ids($read->id));

        /* One id stored twice, before writes refused it: read without
           failing, the later block a new id each read. A save that leaves
           the content as stored is refused, naming the later block, and one
           giving back a read keeps the ids it gave. */
        $stored = json_decode(DB::table('guide_locales')->where('parent_id', $read->id)->value('content'), true);
        $stored['content'][1]['attrs']['id'] = 'A';
        DB::table('guide_locales')->where('parent_id', $read->id)->update(['content' => json_encode($stored)]);

        $this->assertSame('a', $ids($read->id)[0]);
        $this->assertNotSame($ids($read->id)[1], $ids($read->id)[1]);
        $this->assertSame(['content.content.1.attrs.id'], array_keys($this->refusal(fn () => Mainstay::update(Guide::class, $read->id, ['title' => 'Other'], locale: 'en', overrideAccess: true))));

        $given = Mainstay::findById(Guide::class, $read->id, locale: 'en')->content;
        Mainstay::update(Guide::class, $read->id, ['title' => 'Given back', 'content' => $given], locale: 'en', overrideAccess: true);

        $this->assertSame(array_map(fn (Block $block) => $block->id, $given->blocks()), $ids($read->id));
    }

    #[Test]
    public function a_stored_block_its_fields_cannot_read_fails_the_read_and_the_save_by_name(): void
    {
        Gate::policy(Guide::class, PublisherPolicy::class);
        $id = Mainstay::create(Guide::class, ['title' => 'Stored', 'slug' => 'stored', 'content' => $this->content([['type' => 'callout', 'data' => ['heading' => 'Note']]])], locale: 'en', overrideAccess: true)->id;
        $stored = json_decode(DB::table('guide_locales')->where('parent_id', $id)->value('content'), true)['content'][0]['attrs'];
        /* Behind a block of a type the type no longer names, which a read and
           a save both leave out: each names the one after it as the first. */
        $store = fn (array $block) => DB::table('guide_locales')->where('parent_id', $id)->update(['content' => json_encode($this->content([['id' => 'gone', 'type' => 'banner', 'data' => []], $block]))]);

        /* Written around the layer. A save of another field is refused naming
           where, as a column holding what its type refuses is -- through Gate
           as well, which is shown the entry without the field it cannot
           read. */
        foreach ([
            [[...$stored, 'data' => [...$stored['data'], 'on' => 'garbage']], ['content.content.0.attrs.data.on'], 'Mainstay\Tests\Fixtures\Blocks\Callout::$on cannot read the callout at content.content.0:'],
            [[...$stored, 'data' => [...$stored['data'], 'heading' => ['type' => 'doc']]], ['content.content.0.attrs.data.heading'], 'Mainstay\Tests\Fixtures\Blocks\Callout::$heading cannot read the callout at content.content.0: a list or a map is stored for it.'],
        ] as [$block, $keys, $message]) {
            $store($block);

            $this->assertThrows(fn () => Mainstay::findById(Guide::class, $id, locale: 'en'), InvalidArgumentException::class, $message);
            $this->assertSame($keys, array_keys($this->refusal(fn () => Mainstay::update(Guide::class, $id, ['title' => 'Other'], locale: 'en'))), $message);
        }

        /* A block stored with no id, or a blank one, is given one, as a block
           written with none is. */
        foreach ([array_diff_key($stored, ['id' => null]), [...$stored, 'id' => ' ']] as $block) {
            $store($block);
            $this->assertSame(26, strlen(Mainstay::findById(Guide::class, $id, locale: 'en')->content->blocks()[0]->id));
            $this->assertSame('Saved', Mainstay::update(Guide::class, $id, ['title' => 'Saved'], locale: 'en')->title);
        }

        /* Read as what a read drops or defaults, and still refused by a save
           naming where: an id that is no string is a new one, data that is no
           map none, and a rich text field holding no document null. */
        foreach ([
            [[...$stored, 'id' => 7], ['content.content.0.attrs.id'], fn (Block $read) => strlen($read->id) === 26 && $read->heading === 'Note'],
            [[...$stored, 'id' => []], ['content.content.0.attrs.id'], fn (Block $read) => strlen($read->id) === 26],
            [[...$stored, 'data' => 5], ['content.content.0.attrs.data', 'content.content.0.attrs.data.heading', 'content.content.0.attrs.data.tone'], fn (Block $read) => $read->id === $stored['id'] && $read->tone === 'info' && $read->text === null],
            [[...$stored, 'data' => 'Note'], ['content.content.0.attrs.data', 'content.content.0.attrs.data.heading', 'content.content.0.attrs.data.tone'], fn (Block $read) => $read->tone === 'info'],
            [[...$stored, 'data' => [...$stored['data'], 'text' => 42]], ['content.content.0.attrs.data.text'], fn (Block $read) => $read->text === null && $read->heading === 'Note'],
            [[...$stored, 'data' => [...$stored['data'], 'text' => ['type' => 'paragraph']]], ['content.content.0.attrs.data.text'], fn (Block $read) => $read->text === null],
        ] as $index => [$block, $keys, $holds]) {
            $store($block);

            $this->assertTrue($holds(Mainstay::findById(Guide::class, $id, locale: 'en')->content->blocks()[0]), "case {$index}");
            $this->assertSame($keys, array_keys($this->refusal(fn () => Mainstay::update(Guide::class, $id, ['title' => 'Other'], locale: 'en'))), "case {$index}");
        }

        /* A type with spaces around it names no block, as a type no longer
           named does. */
        $store([...$stored, 'type' => ' callout ']);
        $this->assertSame([], Mainstay::findById(Guide::class, $id, locale: 'en')->content->blocks());
    }

    #[Test]
    public function a_double_is_stored_and_found_digit_for_digit(): void
    {
        $this->declare(Gauge::class);
        $this->artisan('mainstay:sync')->assertSuccessful();

        $read = function (int $id, string $locale = 'en'): array {
            $gauge = Mainstay::findById(Gauge::class, $id, locale: $locale, overrideAccess: true);

            return [$gauge->reading, $gauge->local];
        };
        $found = fn (array $where) => $this->ids(Mainstay::find(Gauge::class, where: $where, locale: 'en', overrideAccess: true));

        [$sum, $long, $big] = [0.30000000000000004, 1.2345678901234567, 9007199254740992.0];

        $id = Mainstay::create(Gauge::class, ['title' => 'One', 'reading' => $sum, 'local' => $long], locale: 'en', overrideAccess: true)->id;
        $this->assertSame([$sum, $long], $read($id));

        foreach (['reading' => $sum, 'local' => $long] as $field => $value) {
            $this->assertSame([$id], $found([$field => $value]));
            $this->assertSame([$id], $found([$field => ['in' => [$value]]]));
            $this->assertSame([], $found([$field => ['!=' => $value]]));
            $this->assertSame([], $found([$field => ['<' => $value]]));
        }

        $this->assertSame([], $found(['reading' => 0.3]));

        Mainstay::update(Gauge::class, $id, ['reading' => $big, 'local' => $sum], locale: 'nl', overrideAccess: true);
        $this->assertSame([$big, $sum], $read($id, 'nl'));
        $this->assertSame([$big, $long], $read($id));

        $draft = Mainstay::drafts()->save(Gauge::class, ['reading' => $long, 'local' => $big], entry: $id, locale: 'en', overrideAccess: true);
        Mainstay::drafts()->publish($draft->id, overrideAccess: true);
        $this->assertSame([$long, $big], $read($id));

        $revision = Mainstay::revisions()->of(Gauge::class, $id, overrideAccess: true)->first();
        Mainstay::drafts()->publish(Mainstay::revisions()->restore($revision->id, overrideAccess: true)->id, overrideAccess: true);
        $this->assertSame([$big, $long], $read($id));
    }

    #[Test]
    public function a_double_just_past_a_bound_is_refused(): void
    {
        $this->declare(Gauge::class);
        $this->artisan('mainstay:sync')->assertSuccessful();

        $write = fn (float|string $value) => Mainstay::create(Gauge::class, ['title' => 'One', 'bounded' => $value], locale: 'en', overrideAccess: true);

        foreach ([0.3000000000000001, -1.5000000000000002, '0.3000000000000001'] as $past) {
            $this->assertSame(['bounded'], array_keys($this->refusal(fn () => $write($past))));
            $this->assertSame(['bounded'], array_keys($this->refusal(fn () => Mainstay::drafts()->save(Gauge::class, ['title' => 'One', 'bounded' => $past], locale: 'en', overrideAccess: true))));
        }

        $this->assertSame(['The bounded field must not be greater than 0.30000000000000004.'], $this->refusal(fn () => $write(1.0))['bounded']);
        $this->assertSame(['The bounded field must be at least -1.5.'], $this->refusal(fn () => $write(-2.0))['bounded']);
        $this->assertSame([0.30000000000000004, -1.5], [$write(0.30000000000000004)->bounded, $write(-1.5)->bounded]);
    }

    #[Test]
    public function rich_text_is_not_filtered_or_sorted_on(): void
    {
        $this->assertThrows(fn () => Mainstay::find(Guide::class, where: ['content' => ['!=' => null]]), InvalidArgumentException::class, 'Guide::$content is kept as JSON, which is not filtered or sorted on.');
        $this->assertThrows(fn () => Mainstay::find(Guide::class, where: ['body' => null]), InvalidArgumentException::class, 'Guide::$body is kept as JSON, which is not filtered or sorted on.');
        $this->assertThrows(fn () => Mainstay::find(Guide::class, sort: 'aside'), InvalidArgumentException::class, 'Guide::$aside is kept as JSON, which is not filtered or sorted on.');
    }

    /* A site block as a content holds it: its id, type and data, or the
       block itself, as a block node. */
    private function block(mixed $item): array
    {
        return ['type' => 'block', 'attrs' => $item];
    }

    /* A site block holding these blocks inside it. */
    private function holding(mixed $item, mixed ...$inner): array
    {
        return [...$this->block($item), 'content' => array_map($this->block(...), $inner)];
    }

    /* A content of these site blocks, in order. */
    private function content(array $blocks): array
    {
        return ['type' => 'doc', 'content' => array_map($this->block(...), $blocks)];
    }

    #[Test]
    public function it_reads_registered_entries_and_nothing_else(): void
    {
        $this->assertThrows(fn () => Mainstay::find(SiteSettings::class), InvalidArgumentException::class, 'SiteSettings is a global. Read it with Mainstay::global()');
        $this->assertThrows(fn () => Mainstay::find(Article::class), InvalidArgumentException::class, 'is not a registered content type');
    }
}
