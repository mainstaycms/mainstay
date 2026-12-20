<?php

namespace Mainstay\Auth;

/*
 | An address of the admin for a mail. Not built from the request's Host,
 | which is whatever the sender wrote: a reset link built from it hands its
 | token to any host an attacker names. From the configured origin instead:
 | `mainstay.domain` where the admin has one, which routing already holds
 | every request to, otherwise `app.url`.
 */
final class MailedUrl
{
    public static function to(string $route, array $parameters = []): string
    {
        return config('mainstay.domain') === null
            ? rtrim((string) config('app.url'), '/').route($route, $parameters, absolute: false)
            : route($route, $parameters);
    }
}
