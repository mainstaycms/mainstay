<?php

/* The router script of PHP's built-in server: every request is the app's, but the admin's build, which a host
   publishes into public/vendor/mainstay and its web server serves (`vendor:publish --tag=mainstay-assets`). */

use Illuminate\Contracts\Http\Kernel;
use Illuminate\Http\Request;

const PUBLISHED = '/vendor/mainstay/';
const BUILD = __DIR__.'/../../packages/cms/dist/';
const TYPES = ['css' => 'text/css; charset=utf-8', 'js' => 'text/javascript; charset=utf-8', 'woff2' => 'font/woff2', 'txt' => 'text/plain; charset=utf-8'];

$path = parse_url($_SERVER['REQUEST_URI'], PHP_URL_PATH);

if (is_string($path) && str_starts_with($path, PUBLISHED)) {
    $name = substr($path, strlen(PUBLISHED));
    $type = TYPES[pathinfo($name, PATHINFO_EXTENSION)] ?? null;

    /* A bare file name of the build, never a path out of it. */
    if ($type !== null && preg_match('/^[A-Za-z0-9._-]+$/', $name) === 1 && is_file(BUILD.$name)) {
        header('Content-Type: '.$type);
        /* The address carries the release, not the build: a rebuilt bundle is asked for again, not taken from a cache. */
        header('Cache-Control: no-cache');
        readfile(BUILD.$name);

        return;
    }
}

$app = require __DIR__.'/bootstrap.php';
$kernel = $app->make(Kernel::class);
$response = $kernel->handle($request = Request::capture());
$response->send();
$kernel->terminate($request, $response);
