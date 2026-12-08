<?php

namespace Mainstay\Fields;

use Attribute;
use Closure;
use ReflectionProperty;

/*
 | Integer or float is read off the property rather than declared twice. A
 | field on `int $stock` that stored a float column would be a declaration
 | disagreeing with the type it hydrates into.
 */
#[Attribute(Attribute::TARGET_PROPERTY)]
class Number extends Field
{
    public function __construct(
        ?bool $required = null,
        bool $localized = false,
        ?string $label = null,
        public readonly int|float|null $min = null,
        public readonly int|float|null $max = null,
    ) {
        parent::__construct($required, $localized, $label);
    }

    /*
     | A number stores a number. `#[Number] public string $sku` otherwise plans
     | a float column and casts '7' to 7.0, which is a value the property
     | cannot hold -- so the declaration reads as if it works and fails at
     | hydration, two frames from anything naming the attribute.
     |
     | Every arm, not the declared type as a whole: reading a single name let
     | `string|array` past a guard written to admit `int|float`, and the cast
     | then coerced 7.5 into whichever arm PHP reached for. What isFloat()
     | guesses at is which of int and float a union means, not whether it is
     | one.
     */
    public function bind(ReflectionProperty $property): static
    {
        $this->stores($property, ['int', 'float'], 'a number stores an int or a float');

        return parent::bind($property);
    }

    protected function empty(): mixed
    {
        return $this->isFloat() ? 0.0 : 0;
    }

    public function column(): array
    {
        return [$this->isFloat() ? 'float' : 'integer'];
    }

    public function rules(): array
    {
        return array_values(array_filter([
            ...parent::rules(),
            $this->isFloat() ? 'numeric' : 'integer',
            $this->bound('min', $this->min),
            $this->bound('max', $this->max),
        ]));
    }

    /* A float is compared as the double it is stored as: Laravel's own min and
       max compare it as text cut to 14 digits, which lets a value just past a
       bound through. */
    private function bound(string $rule, int|float|null $limit): string|Closure|null
    {
        if ($limit === null) {
            return null;
        }

        if (! $this->isFloat()) {
            return "{$rule}:{$limit}";
        }

        return function (string $attribute, mixed $value, Closure $fail) use ($rule, $limit): void {
            if (is_numeric($value) && ($rule === 'min' ? (float) $value < $limit : (float) $value > $limit)) {
                $fail("validation.{$rule}.numeric")->translate([$rule => self::spelled($limit)]);
            }
        };
    }

    protected function from(mixed $value): mixed
    {
        return $this->isFloat() ? (float) $value : (int) $value;
    }

    /* Both directions, because a driver is no readier to take the string '7'
       for an integer column than it was to hand one back. */
    protected function to(mixed $value): mixed
    {
        return $this->from($value);
    }

    protected function json(): array
    {
        return array_filter([
            'type' => $this->isFloat() ? 'number' : 'integer',
            'minimum' => $this->min,
            'maximum' => $this->max,
        ], fn ($value) => $value !== null);
    }

    /* Of what bind() lets through, anything that is not plainly `int` is
       treated as a float: a union, or a property with no type at all, loses
       the fraction if the guess goes the other way, and a float column holding
       whole numbers loses nothing. */
    private function isFloat(): bool
    {
        return $this->phpType !== 'int';
    }
}
