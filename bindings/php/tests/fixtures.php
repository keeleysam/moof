<?php

// Every line of the fixtures: the request goes in as it is, and the response has to be exactly the same.

declare(strict_types=1);

use Moof\Native;

$count = 0;
foreach (glob(SPEC . '/foundation/nspredicate/fixtures/*.ndjson') as $file) {
    foreach (new SplFileObject($file) as $line) {
        if ($line === '' || $line === false) {
            continue;
        }
        $fixture = Native::decode($line);
        $request = $fixture['request'] ?? '';
        $response = match ($fixture['call']) {
            'releases' => Native::releasesJson(),
            'parse' => Native::parseJson($request),
            'evaluate' => Native::evaluateJson($request),
            // this names the op, and holds its request as text
            'call' => Native::callJson(...array_values(array_intersect_key(Native::decode($request), ['op' => 0, 'request' => 0]))),
        };
        same($fixture['response'], $response, $fixture['id']);
        $count++;
    }
}
same(true, $count > 23_000, "only $count fixtures");
