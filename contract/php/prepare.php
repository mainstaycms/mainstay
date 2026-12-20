<?php

/* Drops every table of the database, creates the fixture types' tables and loads ../fixtures/seed.json, then ../fixtures/identity.json. */

use Illuminate\Contracts\Console\Kernel;
use Illuminate\Filesystem\Filesystem;
use Illuminate\Http\UploadedFile;
use Illuminate\Support\Facades\Artisan;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Str;
use Mainstay\Auth\Role;
use Mainstay\Auth\Token;
use Mainstay\Auth\Tokens;
use Mainstay\Auth\User;
use Mainstay\Database\Paths;
use Mainstay\Fields\Content;
use Mainstay\Fields\File;
use Mainstay\Fields\Image;
use Mainstay\Fields\Relation;
use Mainstay\Fields\RichText;
use Mainstay\Fields\Terms;
use Mainstay\Mainstay;

$app = require __DIR__.'/bootstrap.php';
$app->make(Kernel::class)->bootstrap();

if (DB::getDriverName() === 'sqlite') {
    touch(DB::getConfig('database'));
}

Artisan::call('migrate:fresh', ['--force' => true]);

/* Sessions and the login throttle of an earlier run go with its database. */
foreach (['sessions', 'cache'] as $folder) {
    (new Filesystem)->ensureDirectoryExists(__DIR__."/storage/{$folder}");
    (new Filesystem)->cleanDirectory(__DIR__."/storage/{$folder}");
}

Artisan::call('mainstay:sync');
echo Artisan::output();

$seed = json_decode(file_get_contents(__DIR__.'/../fixtures/seed.json'), true, flags: JSON_THROW_ON_ERROR);
$mainstay = $app->make(Mainstay::class);
$stamp = fn (string $iso) => str_replace(['T', 'Z'], [' ', ''], $iso);
$rows = fn (string $table) => DB::table($table)->get()->map(fn (object $row) => (array) $row)->all();
$pivots = [];

/* Media first, as code uploads it -- each copy every image field declares written from the original --
   then given the fixture's id, which entries name it by. */
foreach ($seed['media'] as $item) {
    $media = $mainstay->media()->upload(
        new UploadedFile(__DIR__.'/../fixtures/'.$item['file'], $item['name'], test: true),
        alt: $item['alt'] ?? [],
        focal: $item['focal'] ?? [50, 50],
        overrideAccess: true,
        title: $item['title'] ?? [],
        description: $item['description'] ?? [],
        visibility: $item['visibility'],
    );
    DB::table('mainstay_media')->where('id', $media->id)->update(['id' => $item['id']]);

    if ($item['trashed']) {
        $mainstay->media()->delete($item['id'], overrideAccess: true);
    }
}

echo count($seed['media'])." media\n";

foreach ($seed['entries'] as $handle => $entries) {
    $type = $mainstay->registered()[$handle];
    $written = [];

    /* The ids are rewritten below, which would leave a path pointing at the id the create handed out. */
    if ($app->make(Paths::class)->routed($type)) {
        throw new RuntimeException("The seed loader builds no paths, and {$handle} declares a route.");
    }

    /* A relation names fixture ids, which are not the ids a create hands out, and may name an entry
       not loaded yet: it is left out of the create and stored with the fixture's ids below. */
    $relations = array_filter($mainstay->fields($type), fn ($field) => $field instanceof Relation);

    /* A terms field is a relation kept in its taxonomy's pivot rather than a column: its rows go in
       once every entry is loaded, below. */
    $columns = array_filter($relations, fn ($field) => ! $field instanceof Terms);

    /* An image or a file may name media in the trash or none at all, which a create refuses: stored
       as given below, as relations are. */
    $media = array_filter($mainstay->fields($type), fn ($field) => $field instanceof Image || $field instanceof File);
    $columns += array_filter($media, fn ($field) => ! $field->localized);
    $localizedMedia = array_filter($media, fn ($field) => $field->localized);

    /* A content naming blocks holds some no write takes -- a block whose type is not listed, data its
       block does not declare -- which a read leaves out: stored as given below, as media are. */
    $content = $mainstay->fields($type)['content'] ?? null;
    $asGiven = $content instanceof Content && $content->listing() !== null ? ['content' => $content] : [];

    /* A shared rich text field may hold what no write takes -- no document at all -- which a read answers as
       null: stored as given below, as media are. A create asks a required one for a document, so it is given
       the empty one sync backfills with until then. */
    $documents = array_filter($mainstay->fields($type), fn ($field) => $field instanceof RichText && ! $field instanceof Content && ! $field->localized);
    $columns += $documents;

    foreach ($relations as $name => $field) {
        if ($field->localized) {
            throw new RuntimeException("The seed loader stores shared relations only, and {$handle}.{$name} is localized.");
        }
    }

    foreach ($entries as $entry) {
        $id = null;

        foreach ($entry['translations'] as $locale => $values) {
            if ($id === null) {
                $id = $mainstay->create($type, array_diff_key($entry['fields'] + $values, $relations, $media, $asGiven, $documents) + array_map(fn (RichText $field) => $field->backfill(), $documents), locale: $locale, overrideAccess: true)->id;
            } else {
                $mainstay->update($type, $id, array_diff_key($values, $media, $asGiven), locale: $locale, overrideAccess: true);
            }
        }

        $written[$id] = $entry;
    }

    /* Ids and stamps are the fixture's, and no server lets a referenced id be
       updated: write through Mainstay, then take the rows out and put them back. */
    $main = array_map(fn (array $row) => [
        'id' => $written[$row['id']]['id'],
        'created_at' => $stamp($written[$row['id']]['createdAt']),
        'updated_at' => $stamp($written[$row['id']]['updatedAt']),
        ...array_combine(
            array_map(Str::snake(...), array_keys($columns)),
            array_map(fn (string $name) => $columns[$name]->encode($columns[$name]->serialize($written[$row['id']]['fields'][$name] ?? null)), array_keys($columns)),
        ),
    ] + $row, $rows($handle));
    $translations = array_map(
        fn (array $row) => [
            'parent_id' => $written[$row['parent_id']]['id'],
            ...array_combine(
                array_map(Str::snake(...), array_keys($localizedMedia)),
                array_map(fn (string $name) => $localizedMedia[$name]->serialize($written[$row['parent_id']]['translations'][$row['locale']][$name] ?? null), array_keys($localizedMedia)),
            ),
            ...array_map(fn (Content $field) => $field->encode($written[$row['parent_id']]['translations'][$row['locale']]['content'] ?? null), $asGiven),
        ] + array_diff_key($row, ['id' => 0]),
        $rows("{$handle}_locales"),
    );

    DB::table("{$handle}_locales")->delete();
    DB::table($handle)->delete();

    foreach ($main as $row) {
        DB::table($handle)->insert($row);
    }

    foreach ($translations as $row) {
        DB::table("{$handle}_locales")->insert($row);
    }

    foreach (array_diff_key($relations, $columns) as $name => $field) {
        foreach ($written as $entry) {
            foreach ($entry['fields'][$name] ?? [] as $position => $term) {
                $pivots[] = [$field->of::handle().'_entries', ['term_id' => $term, 'entry_type' => $handle, 'entry_id' => $entry['id'], 'position' => $position]];
            }
        }
    }

    echo "{$handle}: ".count($main).' entries, '.count($translations)." translations\n";
}

foreach ($pivots as [$table, $row]) {
    DB::table($table)->insert($row);
}

/* The migrations make `administrator` and `editor` already. */
foreach ($seed['roles'] as $role) {
    Role::query()->updateOrCreate(['name' => $role['name']], ['capabilities' => $role['capabilities']]);
}

/* No password: nobody signs in to these, and a token needs none. */
foreach ($seed['users'] as $user) {
    User::query()->create(['role_id' => Role::query()->where('name', $user['role'])->value('id')] + array_diff_key($user, ['role' => 0]));
}

/* Not Tokens::issue(), which picks its own secret and refuses states a later
   change of role leaves behind. Only the hash is stored, as issue() stores it. */
foreach ($seed['tokens'] as $token) {
    Token::query()->create([
        'user_id' => User::query()->where('email', $token['user'])->value('id'),
        'name' => $token['key'],
        'token' => Tokens::hash($token['secret']),
        'capabilities' => $token['capabilities'],
    ]);
}

echo count($seed['users']).' users, '.count($seed['tokens'])." tokens\n";

/* The accounts that sign in (../fixtures/identity.json), at their fixture ids. The file holds plain passwords, which
   the model hashes with Argon2id (PasswordHasher); null is an account invited and not yet signed up. */
$identity = json_decode(file_get_contents(__DIR__.'/../fixtures/identity.json'), true, flags: JSON_THROW_ON_ERROR);

foreach ($identity['roles'] as $role) {
    Role::query()->create($role);
}

foreach ($identity['users'] as $user) {
    User::query()->forceCreate(['role_id' => Role::query()->where('name', $user['role'])->value('id')] + array_diff_key($user, ['role' => 0]));
}

echo count($identity['users'])." accounts that sign in\n";
