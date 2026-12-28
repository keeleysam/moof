<?php

declare(strict_types=1);

namespace Moof\Foundation;

/** What evaluateDetailed gives. The result is null if there is an error. */
final readonly class PredicateResult
{
    /** @param list<array{code: string, message: string}> $warnings */
    public function __construct(public ?bool $result, public ?PredicateException $error, public array $warnings, public string $release)
    {
    }
}
