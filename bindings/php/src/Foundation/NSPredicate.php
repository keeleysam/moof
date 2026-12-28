<?php

declare(strict_types=1);

namespace Moof\Foundation;

use Moof\Native;

/**
 * A predicate and the macOS release that it behaves as. It never changes. With == two are the same if they have the same format, arguments and release.
 *
 *     $p = NSPredicate::predicateWithFormat('os_vers BEGINSWITH %@', ['14.']);
 *     $p->evaluateWithObject(['os_vers' => '14.8.7']); // true
 *     array_filter($macs, $p);
 */
final readonly class NSPredicate implements \JsonSerializable, \Stringable
{
    // The library never remembers a longer one, so it is sent as it is.
    private const REMEMBERED_BYTES = 1 << 20;

    private string $encoding;
    private ?string $id;
    /** The full name of the macOS release that this behaves as. If you asked for another one, there is a warning about it. */
    public string $release;
    /** The warnings from making this predicate, each an array with a code and a message. */
    public array $warnings;

    private function __construct(array $response)
    {
        $this->encoding = $response['compiled'];
        $this->id = strlen($this->encoding) <= self::REMEMBERED_BYTES ? '{"id":"' . $response['derived']['id'] . '"}' : null;
        $this->release = $response['release'];
        $this->warnings = $response['warnings'] ?? [];
    }

    /** predicateWithFormat:argumentArray:. The release is one by its name, build or version, such as "10.9", and the default is the newest. */
    public static function predicateWithFormat(string $format, array $arguments = [], ?string $release = null): self
    {
        return self::made('compile', '"format":' . Native::string($format) . ',"arguments":' . Wire::arguments($arguments) . self::releaseMember($release));
    }

    /** predicateWithValue:, which answers the value for every object. */
    public static function predicateWithValue(bool $value, ?string $release = null): self
    {
        return self::predicateWithFormat($value ? 'TRUEPREDICATE' : 'FALSEPREDICATE', [], $release);
    }

    /** Reads what toJSON gave, here or in another language. This is safe with text that you don't trust. */
    public static function fromJSON(string $text): self
    {
        return self::made('decode', '"compiled":' . Native::string($text));
    }

    /**
     * evaluateWithObject:substitutionVariables:. An object is an array with names, a stdClass or any other value. An empty array is a list, and new stdClass is an empty dictionary.
     *
     * now is what now() returns, which is the current time by default. random is the seed for random() and randomn:, from 0 up, with which they give the same numbers each time.
     *
     * Throws a PredicateEvaluationException where NSPredicate would raise an exception.
     */
    public function evaluateWithObject(mixed $object = null, array $variables = [], ?\DateTimeInterface $now = null, ?int $random = null): bool
    {
        $response = $this->evaluate($object, $variables, $now, $random);
        return isset($response['error']) ? throw self::exception($response) : $response['result'];
    }

    /** For array_filter($macs, $predicate). */
    public function __invoke(mixed $object): bool
    {
        return $this->evaluateWithObject($object);
    }

    /** The same with the warnings of the evaluation, and with an error returned rather than thrown. */
    public function evaluateDetailed(mixed $object = null, array $variables = [], ?\DateTimeInterface $now = null, ?int $random = null): PredicateResult
    {
        $response = $this->evaluate($object, $variables, $now, $random);
        return new PredicateResult($response['result'] ?? null, isset($response['error']) ? self::exception($response) : null, $response['warnings'] ?? [], $response['release'] ?? $this->release);
    }

    /** predicateWithSubstitutionVariables:. */
    public function predicateWithSubstitutionVariables(array $variables): self
    {
        return self::made('with_substitution_variables', '"compiled":' . $this->encoding . ',"variables":' . Wire::named($variables));
    }

    /** The predicate as another macOS release reads it, or the newest for null. */
    public function withRelease(?string $release): self
    {
        return self::made('with_release', '"compiled":' . $this->encoding . self::releaseMember($release));
    }

    /** predicateFormat, the text that NSPredicate has for this on its release. It can't always be parsed again. */
    public function predicateFormat(): string
    {
        $response = $this->call('predicate_format');
        return isset($response['error']) ? throw self::exception($response) : $response['format'];
    }

    public function __toString(): string
    {
        return $this->predicateFormat();
    }

    /** isEqual:, by which 1 and 1.0 are the same. */
    public function isEqual(self $other): bool
    {
        $response = Native::call('is_equal', '"a":' . $this->encoding . ',"b":' . $other->encoding);
        return isset($response['error']) ? throw self::exception($response) : $response['result'];
    }

    /** The predicate as JSON text, to store or to give to another language. */
    public function toJSON(): string
    {
        return $this->encoding;
    }

    /** For json_encode. */
    public function jsonSerialize(): mixed
    {
        // as objects, so that an empty one doesn't become a list
        return json_decode($this->encoding, false, 1 << 20, JSON_THROW_ON_ERROR);
    }

    /** For var_dump and print_r. */
    public function __debugInfo(): array
    {
        return ['predicateFormat' => (string) $this, 'release' => $this->release, 'warnings' => $this->warnings];
    }

    private static function made(string $op, string $members): self
    {
        $response = Native::call($op, $members);
        return isset($response['error']) ? throw self::exception($response) : new self($response);
    }

    private static function exception(array $response): PredicateException
    {
        $class = $response['error']['phase'] === 'evaluate' ? PredicateEvaluationException::class : PredicateParseException::class;
        return new $class($response['error'], $response['warnings'] ?? []);
    }

    private static function releaseMember(?string $release): string
    {
        return $release === null ? '' : ',"release":' . Native::string($release);
    }

    private function evaluate(mixed $object, array $variables, ?\DateTimeInterface $now, ?int $random): array
    {
        if ($random !== null && $random < 0) {
            throw new \InvalidArgumentException('moof: random must be 0 or more');
        }
        return $this->call(
            'evaluate',
            ',"object":' . Wire::encode($object)
                . ($variables === [] ? '' : ',"variables":' . Wire::named($variables))
                . ($now === null ? '' : ',"now":"' . Wire::date($now) . '"')
                . ($random === null ? '' : ',"random":"' . $random . '"'),
            ',"remember":true',
        );
    }

    /** Calls with the id that the library remembers the predicate by, and with all of it where it doesn't anymore. */
    private function call(string $op, string $members = '', string $remember = ''): array
    {
        if ($this->id !== null) {
            $response = Native::call($op, '"compiled":' . $this->id . $members);
            if (($response['error']['code'] ?? null) !== 'compiled-not-cached') {
                return $response;
            }
            $members .= $remember;
        }
        return Native::call($op, '"compiled":' . $this->encoding . $members);
    }
}
