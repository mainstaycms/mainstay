<?php

/* Drops every table of the database, creates the fixture types' tables and loads ../fixtures/seed.json. */

use Illuminate\Contracts\Console\Kernel;
use Illuminate\Support\Facades\Artisan;
use Illuminate\Support\Facades\DB;
use Mainstay\Auth\Role;
use Mainstay\Auth\Token;
use Mainstay\Auth\Tokens;
use Mainstay\Auth\User;
use Mainstay\Mainstay;

$app = require __DIR__.'/bootstrap.php';
$app->make(Kernel::class)->bootstrap();

if (DB::getDriverName() === 'sqlite') {
    touch(DB::getConfig('database'));
}

Artisan::call('migrate:fresh', ['--force' => true]);
Artisan::call('mainstay:sync');
echo Artisan::output();

$seed = json_decode(file_get_contents(__DIR__.'/../fixtures/seed.json'), true, flags: JSON_THROW_ON_ERROR);
$mainstay = $app->make(Mainstay::class);
$stamp = fn (string $iso) => str_replace(['T', 'Z'], [' ', ''], $iso);
$rows = fn (string $table) => DB::table($table)->get()->map(fn (object $row) => (array) $row)->all();

foreach ($seed['entries'] as $handle => $entries) {
    $type = $mainstay->registered()[$handle];
    $written = [];

    foreach ($entries as $entry) {
        $id = null;

        foreach ($entry['translations'] as $locale => $values) {
            if ($id === null) {
                $id = $mainstay->create($type, $entry['fields'] + $values, locale: $locale, overrideAccess: true)->id;
            } else {
                $mainstay->update($type, $id, $values, locale: $locale, overrideAccess: true);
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
    ] + $row, $rows($handle));
    $translations = array_map(
        fn (array $row) => ['parent_id' => $written[$row['parent_id']]['id']] + array_diff_key($row, ['id' => 0]),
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

    echo "{$handle}: ".count($main).' entries, '.count($translations)." translations\n";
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
