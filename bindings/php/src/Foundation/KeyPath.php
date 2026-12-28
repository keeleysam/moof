<?php

declare(strict_types=1);

namespace Moof\Foundation;

/** A key path as the argument of a %K. A string does the same there. */
final readonly class KeyPath
{
    public function __construct(public string $keyPath)
    {
    }
}
