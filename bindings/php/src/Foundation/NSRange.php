<?php

declare(strict_types=1);

namespace Moof\Foundation;

/** A part of a string: where it starts and how long it is, both in UTF-16 units, which aren't the bytes that PHP counts. */
final readonly class NSRange
{
    public function __construct(public int $location, public int $length)
    {
    }
}
