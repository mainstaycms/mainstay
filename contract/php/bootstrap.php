<?php

/* A Laravel app made of Testbench's skeleton, the CMS and the fixture types: nothing else is a site's. */

use Contract\Album;
use Contract\Article;
use Contract\Banner;
use Contract\BlogPost;
use Contract\Board;
use Contract\Brief;
use Contract\Card;
use Contract\Dossier;
use Contract\Emblem;
use Contract\Essay;
use Contract\Gallery;
use Contract\Guide;
use Contract\Label;
use Contract\Landing;
use Contract\Link;
use Contract\Memo;
use Contract\Note;
use Contract\Notice;
use Contract\Page;
use Contract\Person;
use Contract\Sample;
use Contract\Scrap;
use Contract\Showcase;
use Contract\Slogan;
use Contract\Story;
use Contract\Tag;
use Contract\Ticker;
use Contract\Topic;
use Contract\Vault;
use Mainstay\Mainstay;
use Mainstay\MainstayServiceProvider;
use Mainstay\Mcp\McpPlugin;
use Mainstay\Site\SitePlugin;
use Orchestra\Testbench\Foundation\Application;

use function Orchestra\Testbench\default_skeleton_path;

require __DIR__.'/../../vendor/autoload.php';
require __DIR__.'/Types.php';

$app = Application::create(
    basePath: default_skeleton_path(),
    /* The site plugin gives entries their paths, the MCP plugin serves the content API as tools. Plugins load as the
       providers boot, which create() already does, so their config is set as they start rather than with the rest below. */
    resolvingCallback: fn ($app) => $app->booting(fn () => $app['config']->set('mainstay.plugins', [SitePlugin::class, McpPlugin::class])),
    options: ['load_environment_variables' => false, 'extra' => ['providers' => [MainstayServiceProvider::class]]],
);

$app->make(Mainstay::class)->types([Article::class, BlogPost::class, Note::class, Memo::class, Sample::class, Scrap::class, Banner::class, Vault::class, Person::class, Dossier::class, Story::class, Link::class, Board::class, Tag::class, Topic::class, Label::class, Guide::class, Card::class, Essay::class, Notice::class, Ticker::class, Page::class, Brief::class, Album::class, Gallery::class, Emblem::class, Landing::class, Showcase::class, Slogan::class]);

/* SQLite in this folder unless DATABASE_URL names a server, as the Rust and Go apps are told. */
$url = getenv('DATABASE_URL') ?: null;
$driver = match ($url === null ? null : parse_url($url, PHP_URL_SCHEME)) {
    null => 'sqlite',
    'postgres' => 'pgsql',
    'mysql' => 'mysql',
};

$app['config']->set([
    'app.debug' => false,
    'app.key' => 'base64:'.base64_encode(str_repeat('k', 32)),
    'app.locale' => 'en',
    'mainstay.locales' => ['en' => '/', 'nl' => '/nl'],
    'mainstay.schema.sync' => true,
    'database.default' => $driver,
    "database.connections.{$driver}.url" => $url,
    'database.connections.sqlite.database' => __DIR__.'/database.sqlite',
    /* Parallel writes to one SQLite file wait their turn: a deferred transaction that has read
       cannot take the write lock another holds, and SQLite answers it "database is locked" at once. */
    'database.connections.sqlite.transaction_mode' => 'IMMEDIATE',
    'database.connections.sqlite.busy_timeout' => 10000,
    /* Copies, documents and originals on one disk of the app's own, as PHP keeps them by default, and no
       earlier install's disk to fall back to: what is served is what this app wrote. */
    'filesystems.disks.contract_media' => ['driver' => 'local', 'root' => __DIR__.'/storage', 'throw' => true],
    'mainstay.media.disk' => 'contract_media',
    'mainstay.media.originals' => 'contract_media',
    'mainstay.media.legacy_disk' => null,
    /* The origin mailed links point at, as the Rust and Go apps are told it: never the request's Host. */
    'app.url' => getenv('APP_URL') ?: 'http://127.0.0.1:8080',
    /* Sessions and the login throttle outlive a request, which the skeleton's `array` stores do not, and are
       shared by every worker of the server. prepare.php empties both. */
    'session.driver' => 'file',
    'session.files' => __DIR__.'/storage/sessions',
    'cache.default' => 'file',
    'cache.stores.file' => ['driver' => 'file', 'path' => __DIR__.'/storage/cache', 'lock_path' => __DIR__.'/storage/cache'],
    /* Mail goes to the identity suite's SMTP sink where MAIL_PORT names it (contract/suite-admin). */
    'mail.default' => getenv('MAIL_PORT') ? 'smtp' : 'log',
    'mail.mailers.smtp' => ['transport' => 'smtp', 'host' => '127.0.0.1', 'port' => (int) getenv('MAIL_PORT'), 'timeout' => 5],
    'mail.from' => ['address' => 'mainstay@example.test', 'name' => 'Mainstay'],
]);

return $app;
