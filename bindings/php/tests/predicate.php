<?php

declare(strict_types=1);

use Moof\Foundation\{FoundationException, KeyPath, NSData, NSPredicate, NSSet, PredicateEvaluationException, PredicateParseException};

use function Moof\Foundation\releases;

$predicate = static fn (string $format, mixed ...$arguments): NSPredicate => NSPredicate::predicateWithFormat($format, $arguments);
$holds = static fn (string $format, mixed ...$arguments): bool => $predicate($format, ...$arguments)->evaluateWithObject();

$mac = ['machine_type' => 'laptop', 'os_vers' => '14.8.7'];
$p = $predicate('machine_type == "laptop" AND os_vers BEGINSWITH "14."');
same(true, $p->evaluateWithObject($mac), 'an array');
same(true, $p->evaluateWithObject((object) $mac), 'an object');
same([$mac], array_filter([$mac, ['machine_type' => 'desktop', 'os_vers' => '14.8.7']], $p), 'array_filter');

foreach ([
    ['%@ == nil', null], ['%@ == YES', true], ['%@ == 9223372036854775807', PHP_INT_MAX], ['%@ / 2 == 3', 7], ['%@ / 2 == 3.5', 7.0], ["%@ == '7'", '7'],
    ['%@ == 1e300 * 1e300', INF], ['-%@ == 1e300 * 1e300', -INF], ['%@ == 1e25', 1e25], ['%@ == 0.0000001', 1e-7], ['%@ == 0.1', 0.1],
    ['%@[1] == 2', [1, 2]], ['%@.@count == 0', []], ['%@.@count == 2', new NSSet(1, 2, 1.0)], ["%@.a.b == 'é🍎'", ['a' => ['b' => 'é🍎']]], ["%@.a == nil", new stdClass()],
    ['%@ == CAST(0.25, "NSDate")', new DateTimeImmutable('2001-01-01T00:00:00.25Z')], ['%@ == CAST(3600, "NSDate")', new DateTime('2001-01-01T03:00:00+02:00')],
] as [$format, $value]) {
    same(true, $holds($format, $value), $format);
}
same(true, $holds('%@.%K == 1', ['a' => 0, '7' => 1], '7'), 'a key that PHP makes a number');
same(true, $holds('%@ == %@', new NSData("\xff\x00"), new NSData("\xff\x00")), 'data');

$list = [];
$list[] = &$list;
thrown(TypeError::class, static fn () => $holds('%@ == 1', new ArrayObject()), 'an object of a class');
thrown(InvalidArgumentException::class, static fn () => $holds('%@ == 1', "\xff"), 'not UTF-8');
thrown(InvalidArgumentException::class, static fn () => $holds('%@ == 1', $list), 'an array in itself');

same(true, $predicate("%K == 'laptop'", 'machine_type')->evaluateWithObject($mac), 'a key path');
same(true, $predicate("%K == 'laptop'", new KeyPath('machine_type'))->evaluateWithObject($mac), 'a KeyPath');
$p = $predicate('a == $b');
same(true, $p->evaluateWithObject(['a' => 1], ['b' => 1]), 'a variable');
same('a == 1', (string) $p->predicateWithSubstitutionVariables(['b' => 1]), 'filled in');
same(true, $predicate("now() == CAST(1, 'NSDate')")->evaluateWithObject(now: new DateTimeImmutable('2001-01-01T00:00:01Z')), 'now');
$r = $predicate('random() < 0.5');
$seeds = static fn (): array => array_map(static fn (int $seed): bool => $r->evaluateWithObject(random: $seed), range(0, 19));
same($seeds(), $seeds(), 'random');
thrown(InvalidArgumentException::class, static fn () => $r->evaluateWithObject(random: -1), 'a seed that is not one');

$e = thrown(PredicateParseException::class, static fn () => $predicate("'é' =="), 'a format that does not parse');
same(['expected-value', 'parse', 6, true], [$e->errorCode, $e->phase, $e->position, $e instanceof FoundationException], 'what the exception has');
same('variable-not-bound', thrown(PredicateEvaluationException::class, static fn () => $p->evaluateWithObject(['a' => 1]), 'no variable')->errorCode, 'its code');
$result = $predicate("a < 'x'")->evaluateDetailed(['a' => 1]);
same([null, true], [$result->result, $result->error instanceof PredicateEvaluationException], 'a detailed error');
$result = $predicate('a == 1')->evaluateDetailed(['a' => 1]);
same([true, null, []], [$result->result, $result->error, $result->warnings], 'a detailed result');

$releases = releases();
same('10.4.11', $releases[0]['macos'], 'the oldest release');
$p = NSPredicate::predicateWithFormat('a == 1', release: '10.9');
same(true, str_starts_with($p->release, '10.9'), 'a release that was asked for');
same(array_values(array_filter($releases, static fn (array $release): bool => $release['default'] ?? false))[0]['name'], $p->withRelease(null)->release, 'the default');
same('release-doesnt-parse', thrown(PredicateParseException::class, static fn () => NSPredicate::predicateWithFormat('name ==[c] "ana"', release: '10.5.8'), 'a release that does not parse it')->errorCode, 'its code');
same(['release-not-recorded'], array_column(NSPredicate::predicateWithFormat('a == 1', release: '13.1')->warnings, 'code'), 'a warning');

$p = $predicate('a == 1 && b in {1,2}');
same('a == 1 AND b IN {1, 2}', $p->predicateFormat(), 'the text');
same([true, false], [$p == $predicate('a == 1 && b in {1,2}'), $p == $predicate('a == 1 AND b in {1,2}')], '==');
same([true, false], [$p->isEqual($predicate('a == 1.0 AND b in {1,2}')), $p->isEqual($predicate('a == 2'))], 'isEqual:');
same([true, true], [$p == NSPredicate::fromJSON($p->toJSON()), $p == NSPredicate::fromJSON(json_encode($p))], 'stored');
same('compiled-invalid', thrown(PredicateParseException::class, static fn () => NSPredicate::fromJSON('{}'), 'not a stored one')->errorCode, 'its code');
same('TRUEPREDICATE', (string) NSPredicate::predicateWithValue(true), 'a value');
$p = $predicate('a == 1');
for ($i = 2; $i < 1100; $i++) {
    $predicate("a == $i");
}
same(true, $p->evaluateWithObject(['a' => 1]), 'one that the library has forgotten');
