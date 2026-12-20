<?php

namespace Mainstay\Auth;

use Illuminate\Auth\Passwords\DatabaseTokenRepository;
use Illuminate\Auth\Passwords\PasswordBroker;
use Illuminate\Contracts\Hashing\Hasher;
use Illuminate\Support\Facades\Auth;
use Illuminate\Support\Facades\DB;

/*
 | Mainstay's password broker: Laravel's, as `auth.passwords.mainstay`
 | configures it, but keeping each link's token as its SHA-384 digest, as API
 | tokens are kept, where Laravel's would hash it with the host's password
 | hasher. The token is 256 random bits, so a slow, salted hash adds nothing,
 | and the digest is the one every Mainstay app keeps.
 */
final class ResetLinks
{
    public static function broker(): PasswordBroker
    {
        $config = config('auth.passwords.mainstay');
        $key = (string) config('app.key');

        return new PasswordBroker(
            new DatabaseTokenRepository(
                DB::connection($config['connection'] ?? null),
                self::digests(),
                $config['table'],
                str_starts_with($key, 'base64:') ? base64_decode(substr($key, 7)) : $key,
                ($config['expire'] ?? 60) * 60,
                $config['throttle'] ?? 0,
            ),
            Auth::createUserProvider($config['provider'] ?? null),
            app('events'),
            timeboxDuration: config('auth.timebox_duration', 200000),
        );
    }

    private static function digests(): Hasher
    {
        return new class implements Hasher
        {
            public function info($hashedValue): array
            {
                return ['algo' => 'sha384', 'algoName' => 'sha384', 'options' => []];
            }

            public function make(#[\SensitiveParameter] $value, array $options = []): string
            {
                return Tokens::hash($value);
            }

            public function check(#[\SensitiveParameter] $value, $hashedValue, array $options = []): bool
            {
                return hash_equals($hashedValue, Tokens::hash((string) $value));
            }

            public function needsRehash($hashedValue, array $options = []): bool
            {
                return false;
            }
        };
    }
}
