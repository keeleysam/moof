package net.keeley.moof.foundation;

import java.util.List;
import java.util.Map;

/**
A pattern that has been checked. The patterns and templates are those of ICU, as on macOS 27.3. It never changes, and can be shared between threads.

A method takes the whole string, or the part of it that an {@link NSRange} names, where null is the whole string. Each throws {@link StringException} for a range outside of the string, where Apple's raises an exception.
*/
public final class NSRegularExpression {
  final String pattern;
  final long options;
  final int groups;
  final Map<String, Integer> names;

  NSRegularExpression(String pattern, long options, int groups, Map<String, Integer> names) {
    this.pattern = pattern;
    this.options = options;
    this.groups = groups;
    this.names = names;
  }

  /** {@code regularExpressionWithPattern:options:error:} with no options. */
  public static NSRegularExpression regularExpressionWithPattern(String pattern) {
    return regularExpressionWithPattern(pattern, 0);
  }

  /**
  {@code regularExpressionWithPattern:options:error:}, with the bits of {@link NSRegularExpressionOptions}.

  @throws StringException with the code regex-invalid for a pattern that isn't a regular expression
  */
  public static NSRegularExpression regularExpressionWithPattern(String pattern, long options) {
    return StringCalls.info(pattern, options);
  }

  /** {@code escapedPatternForString:}, a pattern that matches the string itself. */
  public static String escapedPatternForString(String string) {
    return StringCalls.escape(string, false);
  }

  /** {@code escapedTemplateForString:}, a template that puts in the string itself. */
  public static String escapedTemplateForString(String string) {
    return StringCalls.escape(string, true);
  }

  public String pattern() {
    return pattern;
  }

  /** The bits of {@link NSRegularExpressionOptions}. */
  public long options() {
    return options;
  }

  /** {@code numberOfCaptureGroups}. */
  public int numberOfCaptureGroups() {
    return groups;
  }

  /** {@code matchesInString:options:range:} of the whole string, with no options. */
  public List<NSTextCheckingResult> matchesInString(String string) {
    return matchesInString(string, 0, null);
  }

  public List<NSTextCheckingResult> matchesInString(String string, long options) {
    return matchesInString(string, options, null);
  }

  /** {@code matchesInString:options:range:}, every match from the first to the last, with the bits of {@link NSMatchingOptions}. */
  public List<NSTextCheckingResult> matchesInString(String string, long options, NSRange range) {
    return StringCalls.matches(this, string, options, range, 0);
  }

  public NSTextCheckingResult firstMatchInString(String string) {
    return firstMatchInString(string, 0, null);
  }

  public NSTextCheckingResult firstMatchInString(String string, long options) {
    return firstMatchInString(string, options, null);
  }

  /** {@code firstMatchInString:options:range:}. Null if nothing matches. */
  public NSTextCheckingResult firstMatchInString(String string, long options, NSRange range) {
    List<NSTextCheckingResult> matches = StringCalls.matches(this, string, options, range, 1);
    return matches.isEmpty() ? null : matches.get(0);
  }

  public NSRange rangeOfFirstMatchInString(String string) {
    return rangeOfFirstMatchInString(string, 0, null);
  }

  public NSRange rangeOfFirstMatchInString(String string, long options) {
    return rangeOfFirstMatchInString(string, options, null);
  }

  /** {@code rangeOfFirstMatchInString:options:range:}. The location is {@link NSRange#NSNotFound} if nothing matches. */
  public NSRange rangeOfFirstMatchInString(String string, long options, NSRange range) {
    NSTextCheckingResult match = firstMatchInString(string, options, range);
    return match == null ? new NSRange(NSRange.NSNotFound, 0) : match.range();
  }

  public int numberOfMatchesInString(String string) {
    return numberOfMatchesInString(string, 0, null);
  }

  public int numberOfMatchesInString(String string, long options) {
    return numberOfMatchesInString(string, options, null);
  }

  /** {@code numberOfMatchesInString:options:range:}. */
  public int numberOfMatchesInString(String string, long options, NSRange range) {
    return StringCalls.count(this, string, options, range);
  }

  /** {@link #stringByReplacingMatchesInString(String, long, NSRange, String)} of the whole string, with no options. */
  public String stringByReplacingMatchesInString(String string, String template) {
    return stringByReplacingMatchesInString(string, 0, null, template);
  }

  /** {@code stringByReplacingMatchesInString:options:range:withTemplate:}, the string with every match replaced by the template. In a template $1 is the text of the first group, and a backslash takes the next character as it is. */
  public String stringByReplacingMatchesInString(String string, long options, NSRange range, String template) {
    return StringCalls.replace(this, string, options, range, template);
  }

  /** {@code replacementStringForResult:inString:offset:template:}, the template filled in for one match. The offset is added to the positions of the result, for a string that has changed before the match since it was matched. */
  public String replacementStringForResult(NSTextCheckingResult result, String string, int offset, String template) {
    return StringCalls.replacement(this, result, string, offset, template);
  }

  /** As {@code isEqual:}, whether the other has the same pattern and options. */
  @Override
  public boolean equals(Object other) {
    return this == other || other instanceof NSRegularExpression re && pattern.equals(re.pattern) && options == re.options;
  }

  @Override
  public int hashCode() {
    return 31 * pattern.hashCode() + Long.hashCode(options);
  }

  @Override
  public String toString() {
    return "NSRegularExpression[" + pattern + ", " + options + "]";
  }
}
