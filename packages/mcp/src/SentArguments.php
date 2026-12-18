<?php

namespace Mainstay\Mcp;

use stdClass;

/*
 | The arguments of the tool call in flight as the client wrote them: PHP's
 | arrays make {} and [] one value, and "5" and true pass its integer rule, so
 | the type of each argument is judged on the JSON itself. The tool call from
 | another front end, the admin's chat, has no body to read, and is held to
 | what the validator takes.
 */
final class SentArguments
{
    private const KEY = 'mainstay.mcp.sent-arguments';

    /* The arguments of the call in this message, or none where it holds no call. */
    public static function set(?stdClass $arguments): void
    {
        app()->instance(self::KEY, $arguments);
    }

    /**
     * @param  array<string, array{type: string}>  $properties
     * @return array<string, array<int, string>> a message for each argument given with another type than its schema says
     */
    public static function mistyped(array $properties): array
    {
        $sent = app()->bound(self::KEY) ? app(self::KEY) : null;
        $errors = [];

        foreach ($properties as $name => $property) {
            if ($sent === null || ! property_exists($sent, $name) || $sent->{$name} === null) {
                continue;
            }

            if (! self::is($property['type'], $sent->{$name})) {
                $errors[$name] = ["The {$name} field must be ".self::DESCRIBED[$property['type']].'.'];
            }
        }

        return $errors;
    }

    private const DESCRIBED = ['integer' => 'an integer', 'string' => 'a string', 'object' => 'an object', 'array' => 'an array of strings'];

    private static function is(string $type, mixed $value): bool
    {
        return match ($type) {
            'integer' => is_int($value) || (is_float($value) && is_finite($value) && floor($value) === $value && abs($value) < 2 ** 63),
            'string' => is_string($value),
            'object' => $value instanceof stdClass,
            'array' => is_array($value) && array_filter($value, fn (mixed $item) => ! is_string($item)) === [],
            default => false,
        };
    }
}
