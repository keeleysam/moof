<?php

declare(strict_types=1);

namespace Moof\Foundation;

/** An error that the library reports, such as for a pattern that isn't a regular expression. A value that can't be given to it is a TypeError or an InvalidArgumentException instead. */
class FoundationException extends \RuntimeException
{
    /** What is wrong, as one of the codes in spec/foundation/messages.yml, such as "regex-invalid". The code that every exception of PHP has is a number, and isn't used. */
    public readonly string $errorCode;
    /** Where it happened: "request", "release", "parse" or "evaluate". */
    public readonly string $phase;
    /** The parts of the message, by name. */
    public readonly array $values;

    /** @internal */
    public function __construct(array $error)
    {
        parent::__construct($error['message']);
        $this->errorCode = $error['code'];
        $this->phase = $error['phase'];
        $this->values = $error['values'] ?? [];
    }
}
