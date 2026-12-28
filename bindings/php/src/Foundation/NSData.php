<?php

declare(strict_types=1);

namespace Moof\Foundation;

/** Bytes, as opposed to text. */
final readonly class NSData
{
    public function __construct(public string $bytes)
    {
    }
}
