<?php

declare(strict_types=1);

namespace Moof\Foundation;

/** An error that the library reports for a predicate. */
abstract class PredicateException extends FoundationException
{
    /** Where in the format it is, in characters from 0, or null. */
    public readonly ?int $position;
    /** The warnings of the call that failed, each an array with a code and a message. */
    public readonly array $warnings;

    /** @internal */
    public function __construct(array $error, array $warnings = [])
    {
        parent::__construct($error);
        $this->position = $error['position'] ?? null;
        $this->warnings = $warnings;
    }
}
