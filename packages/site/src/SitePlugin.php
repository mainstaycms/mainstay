<?php

namespace Mainstay\Site;

use Illuminate\Contracts\Foundation\Application;
use Illuminate\Support\Facades\Route;
use Mainstay\Database\Paths;
use Mainstay\Plugin;

/*
 | Public pages: every GET no route of the application answers is looked up
 | as an entry's path and rendered in the entry's view. A host that builds its
 | front end elsewhere leaves the plugin out, and its own fallback route runs.
 | It has no admin screens, so it asks no capability of its own. Its dashboard
 | widget is for whoever may edit and read a type with an address.
 */
class SitePlugin extends Plugin
{
    public static function handle(): string
    {
        return 'site';
    }

    public static function label(): string
    {
        return 'Site';
    }

    public function views(): ?string
    {
        return __DIR__.'/../resources/views';
    }

    public function widgets(): array
    {
        return [SiteWidget::class];
    }

    public function migrations(): ?string
    {
        return __DIR__.'/../database/migrations';
    }

    public function tables(): array
    {
        return ['uris'];
    }

    /*
     | Its paths in place of core's none, and a fallback, which Laravel
     | matches after every other route whatever order they were registered
     | in, so a route the host writes always wins. Under a parameter of its
     | own: Route::fallback() files every fallback under one path, and the
     | host's, registered after this, would replace it.
     |
     | The middleware is the host's `mainstay.site.middleware`, `web` unless it
     | says otherwise.
     |
     | Not under the API's prefix, which answers its own 404s and 405s: a GET
     | route there would have the router answer every other method on a path
     | no API route takes 405, and the GET itself with a page's 404 or redirect.
     */
    public function boot(Application $app): void
    {
        /* Not a singleton: the registry a test or a host swaps would leave a
           kept one holding the old. */
        $app->bind(Paths::class, UriPaths::class);

        $api = Addresses::apiPrefix();

        Route::get('{mainstayPath}', RenderController::class)
            ->where('mainstayPath', $api === null ? '.*' : '(?!'.preg_quote(ltrim($api, '/')).'(?:/|$)).*')
            ->fallback()
            ->middleware(config('mainstay.site.middleware', ['web']))
            ->name('mainstay.site');
    }
}
