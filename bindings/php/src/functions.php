<?php

declare(strict_types=1);

namespace Moof\Foundation;

use Moof\Native;

const NSNotFound = PHP_INT_MAX;

const NSOrderedAscending = -1;
const NSOrderedSame = 0;
const NSOrderedDescending = 1;

// NSBackwardsSearch, NSAnchoredSearch and NSRegularExpressionSearch have no effect in compare, as on a Mac.
const NSCaseInsensitiveSearch = 1;
const NSLiteralSearch = 2;
const NSBackwardsSearch = 4;
const NSAnchoredSearch = 8;
const NSNumericSearch = 64;
const NSDiacriticInsensitiveSearch = 128;
const NSWidthInsensitiveSearch = 256;
const NSForcedOrderingSearch = 512;
const NSRegularExpressionSearch = 1024;

const NSRegularExpressionCaseInsensitive = 1;
const NSRegularExpressionAllowCommentsAndWhitespace = 2;
const NSRegularExpressionIgnoreMetacharacters = 4;
const NSRegularExpressionDotMatchesLineSeparators = 8;
const NSRegularExpressionAnchorsMatchLines = 16;
const NSRegularExpressionUseUnixLineSeparators = 32;
const NSRegularExpressionUseUnicodeWordBoundaries = 64;

const NSMatchingAnchored = 4;
const NSMatchingWithTransparentBounds = 8;
const NSMatchingWithoutAnchoringBounds = 16;

/**
 * compare:options:range: of NSString, which gives NSOrderedAscending, NSOrderedSame or NSOrderedDescending: -1, 0 or 1. The range is the part of a that is compared with all of b.
 *
 * Throws a FoundationException for options that don't exist and for a range outside of a, where NSString raises an exception.
 */
function compare(string $a, string $b, int $options = 0, ?NSRange $range = null): int
{
    return Strings::call('string_compare', '"a":' . Native::string($a) . ',"b":' . Native::string($b) . ',"options":' . Strings::options($options) . Strings::range($range))['result'];
}

/** The macOS releases that a predicate can behave as, oldest first, each as an array. */
function releases(): array
{
    return Native::decode(Native::releasesJson());
}
