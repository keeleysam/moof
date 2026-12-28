<?php

declare(strict_types=1);

namespace Moof;

/**
 * The Rust library, called through the C functions of moof.h.
 *
 * @internal
 */
final class Native
{
    private const FUNCTIONS = <<<'C'
        uint8_t *moof_parse_json(const char *request, size_t request_length, size_t *length);
        uint8_t *moof_evaluate_json(const char *request, size_t request_length, size_t *length);
        uint8_t *moof_call_json(const char *op, size_t op_length, const char *request, size_t request_length, size_t *length);
        uint8_t *moof_releases_json(size_t *length);
        void moof_free(uint8_t *answer, size_t length);
        C;

    private static ?\FFI $library = null;

    public static function callJson(string $op, string $request): string
    {
        return self::answer('moof_call_json', $op, strlen($op), $request, strlen($request));
    }

    public static function parseJson(string $request): string
    {
        return self::answer('moof_parse_json', $request, strlen($request));
    }

    public static function evaluateJson(string $request): string
    {
        return self::answer('moof_evaluate_json', $request, strlen($request));
    }

    public static function releasesJson(): string
    {
        return self::answer('moof_releases_json');
    }

    /** The response of a call. A bug in the library is a RuntimeException. */
    public static function call(string $op, string $members): array
    {
        $response = self::decode(self::callJson($op, '{' . $members . '}'));
        if (($response['error']['code'] ?? null) === 'internal-error') {
            throw new \RuntimeException('moof: ' . $response['error']['message']);
        }
        return $response;
    }

    public static function decode(string $json): array
    {
        return json_decode($json, true, 1 << 20, JSON_THROW_ON_ERROR);
    }

    /** The JSON of a string of the caller's. */
    public static function string(string $value): string
    {
        try {
            return json_encode($value, JSON_THROW_ON_ERROR | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE);
        } catch (\JsonException) {
            throw new \InvalidArgumentException("moof: a string isn't valid UTF-8 (wrap data in Moof\\Foundation\\NSData)");
        }
    }

    private static function answer(string $function, string|int ...$arguments): string
    {
        $library = self::$library ??= self::load();
        $length = $library->new('size_t');
        $answer = $library->$function(...$arguments, ...[\FFI::addr($length)]);
        if ($answer === null) {
            throw new \RuntimeException('moof: a bug in the library stopped the call');
        }
        try {
            return \FFI::string($answer, $length->cdata);
        } finally {
            $library->moof_free($answer, $length->cdata);
        }
    }

    private static function load(): \FFI
    {
        $file = getenv('MOOF_LIBRARY');
        if ($file === false || $file === '') {
            [$system, $name] = match (PHP_OS_FAMILY) {
                'Darwin' => ['macos', 'libmoof_c.dylib'],
                'Windows' => ['windows', 'moof_c.dll'],
                default => ['linux', 'libmoof_c.so'],
            };
            $processor = in_array(strtolower(php_uname('m')), ['arm64', 'aarch64'], true) ? 'aarch64' : 'x86_64';
            $file = dirname(__DIR__) . "/native/$system-$processor/$name";
            if (!is_file($file)) {
                throw new \RuntimeException("moof: there is no $file. Build it with tools/build-shared-library.sh bindings/php/native, or name one in MOOF_LIBRARY");
            }
        }
        return \FFI::cdef(self::FUNCTIONS, $file);
    }
}
