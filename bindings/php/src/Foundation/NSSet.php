<?php

declare(strict_types=1);

namespace Moof\Foundation;

/** A set of values, since PHP has no type for one. */
final readonly class NSSet
{
    public array $values;

    public function __construct(mixed ...$values)
    {
        $this->values = array_values($values);
    }
}
