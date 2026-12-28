<?php

declare(strict_types=1);

namespace Moof\Foundation;

use Moof\Native;

/**
 * A pattern that has been checked, which behaves as on macOS 27.3. It never changes.
 *
 * A method takes all of the string, or the part of it that a range names. A range outside of the string is a FoundationException, where Apple's raises an exception.
 */
final readonly class NSRegularExpression
{
    private string $members;
    public int $numberOfCaptureGroups;
    /** @internal */
    public array $names;

    /** initWithPattern:options:error:. A pattern that isn't a regular expression throws a FoundationException with the errorCode "regex-invalid". */
    public function __construct(public string $pattern, public int $options = 0)
    {
        $this->members = '"pattern":' . Native::string($pattern) . ',"options":' . Strings::options($options);
        $info = Strings::call('regex_info', $this->members);
        $this->numberOfCaptureGroups = $info['groups'];
        $this->names = $info['names'];
    }

    /** regularExpressionWithPattern:options:error:. */
    public static function regularExpressionWithPattern(string $pattern, int $options = 0): self
    {
        return new self($pattern, $options);
    }

    /** escapedPatternForString:, a pattern that matches the string itself. */
    public static function escapedPatternForString(string $string): string
    {
        return Strings::call('regex_escape', '"string":' . Native::string($string))['string'];
    }

    /** escapedTemplateForString:, a template that puts in the string itself. */
    public static function escapedTemplateForString(string $string): string
    {
        return Strings::call('regex_escape', '"string":' . Native::string($string) . ',"template":true')['string'];
    }

    /**
     * matchesInString:options:range:, every match from the first to the last.
     *
     * @return list<NSTextCheckingResult>
     */
    public function matchesInString(string $string, int $options = 0, ?NSRange $range = null): array
    {
        return $this->matches($string, $options, $range, '');
    }

    /** firstMatchInString:options:range:. null if nothing matches. */
    public function firstMatchInString(string $string, int $options = 0, ?NSRange $range = null): ?NSTextCheckingResult
    {
        return $this->matches($string, $options, $range, ',"limit":1')[0] ?? null;
    }

    /** rangeOfFirstMatchInString:options:range:. The location is NSNotFound if nothing matches. */
    public function rangeOfFirstMatchInString(string $string, int $options = 0, ?NSRange $range = null): NSRange
    {
        return $this->firstMatchInString($string, $options, $range)?->range() ?? new NSRange(NSNotFound, 0);
    }

    /** numberOfMatchesInString:options:range:. */
    public function numberOfMatchesInString(string $string, int $options = 0, ?NSRange $range = null): int
    {
        return Strings::call('regex_count', $this->request($string, $options, $range))['count'];
    }

    /** stringByReplacingMatchesInString:options:range:withTemplate:. In a template $1 is the text of the first group, and \ takes the next character as it is. */
    public function stringByReplacingMatchesInString(string $string, int $options = 0, ?NSRange $range = null, string $template = ''): string
    {
        return Strings::call('regex_replace', $this->request($string, $options, $range) . ',"template":' . Native::string($template))['string'];
    }

    /** replacementStringForResult:inString:offset:template:, the template filled in for one match. The offset is added to the positions of the result, for a string that has changed before the match since it was matched. */
    public function replacementStringForResult(NSTextCheckingResult $result, string $string, int $offset, string $template): string
    {
        return Strings::call('regex_replacement', $this->members . ',"string":' . Native::string($string) . ',"match":[' . implode(',', $result->ranges) . '],"offset":' . $offset . ',"template":' . Native::string($template))['string'];
    }

    private function request(string $string, int $options, ?NSRange $range): string
    {
        return $this->members . ',"string":' . Native::string($string) . ',"matchingOptions":' . Strings::options($options) . Strings::range($range);
    }

    private function matches(string $string, int $options, ?NSRange $range, string $more): array
    {
        $matches = Strings::call('regex_matches', $this->request($string, $options, $range) . $more)['matches'];
        $units = $matches === [] ? '' : mb_convert_encoding($string, 'UTF-16LE', 'UTF-8');
        return array_map(fn (array $ranges): NSTextCheckingResult => new NSTextCheckingResult($ranges, $this->names, $units), $matches);
    }
}
