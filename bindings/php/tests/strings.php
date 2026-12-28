<?php

declare(strict_types=1);

use Moof\Foundation\{FoundationException, NSRange, NSRegularExpression, NSTextCheckingResult};
use Moof\{InstallerJS, Native};

use function Moof\Foundation\compare;

use const Moof\Foundation\NSNotFound;

// What a question asks, through the public methods.
$ask = static function (string $op, array $q): array {
    $string = $q['string'] ?? '';
    $where = [$string, $q['matchingOptions'] ?? 0, isset($q['range']) ? new NSRange(...$q['range']) : null];
    if ($op === 'string_compare') {
        return ['result' => compare($q['a'], $q['b'], $q['options'] ?? 0, $where[2])];
    }
    if ($op === 'regex_escape') {
        return ['string' => ($q['template'] ?? false) ? NSRegularExpression::escapedTemplateForString($string) : NSRegularExpression::escapedPatternForString($string)];
    }
    $re = new NSRegularExpression($q['pattern'], $q['options'] ?? 0);
    return match ($op) {
        'regex_info' => ['groups' => $re->numberOfCaptureGroups, 'names' => $re->names],
        'regex_count' => ['count' => $re->numberOfMatchesInString(...$where)],
        'regex_matches' => ['matches' => array_column(isset($q['limit']) ? array_filter([$re->firstMatchInString(...$where)]) : $re->matchesInString(...$where), 'ranges')],
        'regex_replace' => ['string' => $re->stringByReplacingMatchesInString(...$where, template: $q['template']), 'count' => $re->numberOfMatchesInString(...$where)],
        'regex_replacement' => ['string' => $re->replacementStringForResult(new NSTextCheckingResult($q['match'], [], ''), $string, $q['offset'] ?? 0, $q['template'])],
    };
};

foreach (['regular-expressions' => [633, 40], 'string-comparisons' => [520, 17]] as $name => $counts) {
    $asked = $halves = 0;
    foreach (file(SPEC . "/foundation/$name.ndjson") as $line) {
        $asked++;
        // half of a surrogate pair
        if (preg_match('/\\\\ud[89a-f]/', $line) === 1) {
            $halves++;
            continue;
        }
        $question = Native::decode($line);
        try {
            $answer = $ask($question['op'], $question['request']);
        } catch (FoundationException $e) {
            $answer = $e->errorCode;
        }
        $expected = $question['error'] ?? $question['response'];
        if (is_array($expected)) {
            ksort($expected);
            ksort($answer);
        }
        same($expected, $answer, $line);
    }
    same($counts, [$asked, $halves], $name);
}

$match = (new NSRegularExpression('(?<major>\d+)\.(\d+)(x)?'))->firstMatchInString('🍎 14.8');
same(['14.8', '14', '14', '8', null, null, null], array_map($match->text(...), [0, 'major', 1, 2, 3, 4, 'minor']), 'the texts');
same([true, true], [$match->range() == new NSRange(3, 4), $match->rangeWithName('major') == new NSRange(3, 2)], 'the ranges');
same(NSNotFound, $match->rangeAtIndex(3)->location, 'a group that took no part');
thrown(OutOfRangeException::class, static fn () => $match->rangeAtIndex(4), 'a group that is not there');
same(null, (new NSRegularExpression('.'))->firstMatchInString('🍎', 0, new NSRange(1, 1))->text(), 'half of a character');

same(['error' => 'U_REGEX_MISMATCHED_PAREN'], thrown(FoundationException::class, static fn () => new NSRegularExpression('('), 'not a pattern')->values, 'its values');
same('range-outside-string', thrown(FoundationException::class, static fn () => compare('a', 'b', 0, new NSRange(1, 5)), 'a range')->errorCode, 'its code');
same('options-unknown', thrown(FoundationException::class, static fn () => compare('a', 'b', -1), 'options')->errorCode, 'its code');
same('string-half-pair', thrown(FoundationException::class, static fn () => (new NSRegularExpression('(?s).'))->stringByReplacingMatchesInString('🍎', 0, new NSRange(1, 1)), 'half of a character that is left')->errorCode, 'its code');
same('\ud83d', (new NSRegularExpression('x'))->stringByReplacingMatchesInString('\ud83x', template: 'd'), 'what looks like one');

$cases = Native::decode(file_get_contents(SPEC . '/installerjs/versions.json'));
$cases = array_is_list($cases) ? $cases : array_values(array_filter($cases, static fn (mixed $value): bool => is_array($value) && array_is_list($value)))[0];
foreach ($cases as [$a, $b, $result]) {
    same($result, InstallerJS::compareVersions($a, $b), "$a and $b");
}
same(true, count($cases) > 500, 'all of the versions');
