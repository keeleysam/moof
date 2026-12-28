<?php

declare(strict_types=1);

namespace Moof\Foundation;

/** One match of a regular expression. */
final readonly class NSTextCheckingResult
{
    /**
     * @internal
     * @param list<int> $ranges a location and a length for each
     * @param string $units the string in UTF-16, which is what the positions count
     */
    public function __construct(public array $ranges, private array $names, private string $units)
    {
    }

    /** The range of the whole match. */
    public function range(): NSRange
    {
        return $this->rangeAtIndex(0);
    }

    /** numberOfRanges: one for the whole match and one for each group. */
    public function numberOfRanges(): int
    {
        return intdiv(count($this->ranges), 2);
    }

    /** rangeAtIndex:, the range of a group, and of the whole match for 0. The location is NSNotFound for a group that took no part. Throws an OutOfRangeException for an index that there is no range for. */
    public function rangeAtIndex(int $index): NSRange
    {
        if ($index < 0 || $index >= $this->numberOfRanges()) {
            throw new \OutOfRangeException("moof: there is no range $index");
        }
        $location = $this->ranges[2 * $index];
        return new NSRange($location < 0 ? NSNotFound : $location, $this->ranges[2 * $index + 1]);
    }

    /** rangeWithName:, the range of the group with that name. The location is NSNotFound if there is no such group, or if it took no part. */
    public function rangeWithName(string $name): NSRange
    {
        return isset($this->names[$name]) ? $this->rangeAtIndex($this->names[$name]) : new NSRange(NSNotFound, 0);
    }

    /**
     * The text of a group by its number or its name, and of the whole match without one. It is an extra, which Apple's doesn't have.
     *
     * null for a group that isn't there or took no part, and for a range that starts or ends in the middle of a character.
     */
    public function text(int|string $group = 0): ?string
    {
        $index = is_int($group) ? $group : $this->names[$group] ?? -1;
        if ($index < 0 || $index >= $this->numberOfRanges() || $this->ranges[2 * $index] < 0) {
            return null;
        }
        $part = substr($this->units, 2 * $this->ranges[2 * $index], 2 * $this->ranges[2 * $index + 1]);
        return mb_check_encoding($part, 'UTF-16LE') ? mb_convert_encoding($part, 'UTF-8', 'UTF-16LE') : null;
    }
}
