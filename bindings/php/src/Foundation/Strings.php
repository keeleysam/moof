<?php

declare(strict_types=1);

namespace Moof\Foundation;

use Moof\Native;

/**
 * The calls of NSRegularExpression and of comparing strings.
 *
 * @internal
 */
final class Strings
{
    public static function call(string $op, string $members): array
    {
        $text = Native::callJson($op, '{' . $members . '}');
        // An escape for half of a surrogate pair, which the library writes for nothing else, and not a backslash before "ud83d". Looking for it without the backslashes first is a lot faster.
        if (str_contains($text, '\ud') && preg_match('/(?<!\\\\)(?:\\\\\\\\)*+\\\\ud[89a-f]/', $text) !== 0) {
            throw new FoundationException(['code' => 'string-half-pair', 'phase' => 'evaluate', 'message' => "the answer has half of a surrogate pair, which a string can't have, because the range begins or ends within one"]);
        }
        $response = Native::decode($text);
        if (!isset($response['error'])) {
            return $response;
        }
        if ($response['error']['code'] === 'internal-error') {
            throw new \RuntimeException('moof: ' . $response['error']['message']);
        }
        throw new FoundationException($response['error']);
    }

    /** A negative number is the bits that it has, and the library says which of them it doesn't know. */
    public static function options(int $options): string
    {
        return sprintf('%u', $options);
    }

    public static function range(?NSRange $range): string
    {
        return $range === null ? '' : ",\"range\":[$range->location,$range->length]";
    }
}
