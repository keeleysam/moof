<?php

// The tests, without anything to install: php tests/run.php

declare(strict_types=1);

require __DIR__ . '/../autoload.php';

error_reporting(E_ALL);
ini_set('memory_limit', '512M');
set_error_handler(static function (int $level, string $message, string $file, int $line): never {
    throw new ErrorException($message, 0, $level, $file, $line);
});

const SPEC = __DIR__ . '/../../../spec';

$checks = $failures = 0;

function same(mixed $expected, mixed $got, string $what): void
{
    global $checks, $failures;
    $checks++;
    if ($expected !== $got && ++$failures <= 20) {
        echo "FAIL $what\n  expected ", json_encode($expected), "\n  got      ", json_encode($got), "\n";
    }
}

/** What a call throws. */
function thrown(string $class, callable $call, string $what): ?Throwable
{
    try {
        $call();
    } catch (Throwable $e) {
        same(true, $e instanceof $class, "$what: " . $e::class . ' ' . $e->getMessage());
        return $e;
    }
    same($class, null, $what);
    return null;
}

foreach (['fixtures', 'predicate', 'strings'] as $name) {
    $before = $checks;
    $start = hrtime(true);
    (static function (string $file): void {
        require $file;
    })(__DIR__ . "/$name.php");
    printf("%s: %d checks in %.1f s\n", $name, $checks - $before, (hrtime(true) - $start) / 1e9);
}
echo $failures === 0 ? "ok\n" : "$failures failed\n";
exit($failures === 0 ? 0 : 1);
