<?php

/* The reference app's `artisan`: `php contract/php/artisan.php mainstay:token ...`. */

use Symfony\Component\Console\Input\ArgvInput;

$app = require __DIR__.'/bootstrap.php';

/* Testbench's kernel rethrows a usage error and then exits 0, where a Laravel app exits 1. */
try {
    exit($app->handleCommand(new ArgvInput));
} catch (Throwable $exception) {
    fwrite(STDERR, $exception->getMessage()."\n");
    exit(1);
}
