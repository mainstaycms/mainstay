<?php

namespace Mainstay\Auth;

use Illuminate\Hashing\Argon2IdHasher;

/*
 | How every Mainstay app keeps an account's password, whatever hasher the
 | host defaults to: Argon2id at these parameters, stored as PHP's PHC string
 | (`$argon2id$v=19$m=47104,t=1,p=1$<salt>$<hash>`), so a hash written by the
 | Rust or Go app checks here and back. bcrypt, Laravel's default, reads only
 | a password's first 72 bytes; Argon2id reads every one. The parameters are
 | OWASP's first Argon2id choice, a check of tens of milliseconds.
 */
final class PasswordHasher extends Argon2IdHasher
{
    public const MEMORY_KIB = 47104;

    public const ITERATIONS = 1;

    public const LANES = 1;

    protected $memory = self::MEMORY_KIB;

    protected $time = self::ITERATIONS;

    protected $threads = self::LANES;

    /* Only an Argon2id hash: PHP's password_verify() would also take a bcrypt
       one, and with it the 72-byte limit. There is no release before this, so
       no account holds another kind to be let in by it. */
    public function check(#[\SensitiveParameter] $value, $hashedValue, array $options = []): bool
    {
        return is_string($hashedValue) && $this->isUsingCorrectAlgorithm($hashedValue) && parent::check($value, $hashedValue, $options);
    }

    /* A hash already at these parameters, as a provider's rehash writes one. */
    public function verifyConfiguration($value): bool
    {
        return ! $this->needsRehash($value);
    }
}
