<?php

declare(strict_types=1);

namespace Moof\Foundation;

use Moof\Native;

/**
 * Values in the encoding of spec/foundation/wire.md.
 *
 * @internal
 */
final class Wire
{
    // what the library reads, and what stops an array that contains itself
    private const DEEPEST = 128;

    public static function encode(mixed $value, int $depth = 0): string
    {
        if ($depth > self::DEEPEST) {
            throw new \InvalidArgumentException('moof: a value nests too deep, or contains itself');
        }
        return match (true) {
            $value === null => 'null',
            is_bool($value) => $value ? 'true' : 'false',
            is_int($value) => (string) $value,
            is_string($value) => Native::string($value),
            is_float($value) => '{"real":"' . self::real($value) . '"}',
            is_array($value) && array_is_list($value) => self::list($value, $depth + 1),
            is_array($value) => '{"dictionary":' . self::named($value, $depth + 1) . '}',
            $value instanceof \stdClass => '{"dictionary":' . self::named((array) $value, $depth + 1) . '}',
            $value instanceof NSSet => '{"set":' . self::list($value->values, $depth + 1) . '}',
            $value instanceof NSData => '{"data":"' . base64_encode($value->bytes) . '"}',
            $value instanceof \DateTimeInterface => '{"date":"' . self::date($value) . '"}',
            default => throw new \TypeError("moof: a predicate can't use a " . get_debug_type($value)),
        };
    }

    /** An array by its names. PHP makes a key such as "1" a number, so those are names too. */
    public static function named(array $values, int $depth = 0): string
    {
        $members = [];
        foreach ($values as $name => $value) {
            $members[] = Native::string((string) $name) . ':' . self::encode($value, $depth);
        }
        return '{' . implode(',', $members) . '}';
    }

    public static function arguments(array $arguments): string
    {
        return '[' . implode(',', array_map(static fn (mixed $value): string => $value instanceof KeyPath ? '{"keypath":' . Native::string($value->keyPath) . '}' : '{"value":' . self::encode($value) . '}', $arguments)) . ']';
    }

    public static function date(\DateTimeInterface $date): string
    {
        return \DateTimeImmutable::createFromInterface($date)->setTimezone(new \DateTimeZone('UTC'))->format('Y-m-d\TH:i:s.u\Z');
    }

    private static function list(array $values, int $depth): string
    {
        return '[' . implode(',', array_map(static fn (mixed $value): string => self::encode($value, $depth), $values)) . ']';
    }

    private static function real(float $value): string
    {
        return match (true) {
            is_nan($value) => 'NaN',
            is_infinite($value) => $value > 0 ? '+Inf' : '-Inf',
            // enough digits to be the same number again, whatever php.ini and the locale say
            default => sprintf('%.17h', $value),
        };
    }
}
