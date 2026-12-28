# frozen_string_literal: true

require_relative "strings"

module Moof
  module Foundation
    NSRegularExpressionCaseInsensitive = 1
    NSRegularExpressionAllowCommentsAndWhitespace = 2
    NSRegularExpressionIgnoreMetacharacters = 4
    NSRegularExpressionDotMatchesLineSeparators = 8
    NSRegularExpressionAnchorsMatchLines = 16
    NSRegularExpressionUseUnixLineSeparators = 32
    NSRegularExpressionUseUnicodeWordBoundaries = 64

    # The two matching options that are about reporting progress to a block aren't here.
    NSMatchingAnchored = 4
    NSMatchingWithTransparentBounds = 8
    NSMatchingWithoutAnchoringBounds = 16

    # One match of a regular expression.
    class NSTextCheckingResult
      class << self
        private :new
      end

      # The ranges as the library has them, a location and a length for each.
      attr_reader :ranges # :nodoc:

      def initialize(ranges, names, units)
        @ranges, @names, @units = ranges.freeze, names, units
        freeze
      end

      # The range of the whole match.
      def range
        range_at_index(0)
      end

      # numberOfRanges: one for the whole match and one for each group.
      def number_of_ranges
        ranges.length / 2
      end

      # rangeAtIndex:, the range of a group, and of the whole match for 0. The location is NSNotFound for a group that took no part. Raises IndexError for an index that there is no range for.
      def range_at_index(index)
        raise IndexError, "moof: range_at_index(#{index}) of a result with #{number_of_ranges} ranges" unless (0...number_of_ranges).cover?(index)

        location, length = ranges[2 * index, 2]
        NSRange.new(location.negative? ? NSNotFound : location, length)
      end

      # rangeWithName:, the range of the group with that name. The location is NSNotFound if there is no such group, or if it took no part.
      def range_with_name(name)
        index = @names[name.to_s]
        index ? range_at_index(index) : NSRange.new(NSNotFound, 0)
      end

      # The text of a group by its number or its name, and of the whole match without one. It is an extra, which Apple's doesn't have.
      #
      # nil for a group that isn't there or took no part, and for a range that starts or ends in the middle of a character.
      def text(group = 0)
        group = @names[group.to_s] unless group.is_a?(Integer)
        return if group.nil? || !(0...number_of_ranges).cover?(group)

        location, length = ranges[2 * group, 2]
        return if location.negative?

        @units.value.byteslice(2 * location, 2 * length).encode(Encoding::UTF_8)
      rescue EncodingError
        nil
      end
      alias [] text

      def inspect
        "#<#{self.class} #{(0...number_of_ranges).map { |index| range_at_index(index).to_a.inspect }.join(", ")}>"
      end

      # The string that was matched in UTF-16, which is what the positions count. It is only made if a text is asked for, and the results of one call share it.
      class Units # :nodoc:
        def initialize(string)
          @string = string
        end

        def value
          @value ||= @string.encode(Encoding::UTF_16LE)
        end
      end
      private_constant :Units

      def self.all(matches, names, string) # :nodoc:
        units = Units.new(string.dup.freeze)
        matches.map { |ranges| new(ranges, names, units) }
      end
    end

    # A pattern that has been checked, which behaves as on macOS 27.3. It never changes, and threads can share it.
    #
    # A method takes all of the string, or the part of it that a range names, which is an NSRange or an Array of a location and a length. A range outside of the string is a FoundationError, where Apple's raises an exception.
    class NSRegularExpression
      attr_reader :pattern, :options
      # numberOfCaptureGroups.
      attr_reader :number_of_capture_groups

      # initWithPattern:options:error:. A pattern that isn't a regular expression raises FoundationError with the code "regex-invalid".
      def initialize(pattern, options = 0)
        @members = %("pattern":#{Native.string("pattern", pattern)},"options":#{Strings.options(options)})
        info = Strings.call("regex_info", @members)
        @pattern, @options = pattern.dup.freeze, options
        @number_of_capture_groups, @names = info["groups"], info["names"].freeze
        freeze
      end

      # regularExpressionWithPattern:options:error:.
      def self.regular_expression_with_pattern(pattern, options = 0)
        new(pattern, options)
      end

      # escapedPatternForString:, a pattern that matches the string itself.
      def self.escaped_pattern_for_string(string)
        Strings.call("regex_escape", %("string":#{Native.string("string", string)}))["string"]
      end

      # escapedTemplateForString:, a template that puts in the string itself.
      def self.escaped_template_for_string(string)
        Strings.call("regex_escape", %("string":#{Native.string("string", string)},"template":true))["string"]
      end

      # matchesInString:options:range:, every match from the first to the last.
      def matches_in_string(string, options = 0, range = nil)
        matches(string, options, range, "")
      end

      # firstMatchInString:options:range:. nil if nothing matches.
      def first_match_in_string(string, options = 0, range = nil)
        matches(string, options, range, ',"limit":1').first
      end

      # rangeOfFirstMatchInString:options:range:. The location is NSNotFound if nothing matches.
      def range_of_first_match_in_string(string, options = 0, range = nil)
        match = first_match_in_string(string, options, range)
        match ? match.range : NSRange.new(NSNotFound, 0)
      end

      # numberOfMatchesInString:options:range:.
      def number_of_matches_in_string(string, options = 0, range = nil)
        Strings.call("regex_count", request(string, options, range))["count"]
      end

      # stringByReplacingMatchesInString:options:range:withTemplate:. In a template $1 is the text of the first group, and \ takes the next character as it is.
      def string_by_replacing_matches_in_string(string, options = 0, range = nil, template:)
        Strings.call("regex_replace", %(#{request(string, options, range)},"template":#{Native.string("template", template)}))["string"]
      end

      # replacementStringForResult:inString:offset:template:, the template filled in for one match. The offset is added to the positions of the result, for a string that has changed before the match since it was matched.
      def replacement_string_for_result(result, string, offset, template)
        raise TypeError, "moof: result must be an NSTextCheckingResult, not #{result.class}" unless result.is_a?(NSTextCheckingResult)

        Strings.call("regex_replacement", %(#{@members},"string":#{Native.string("string", string)},"match":[#{result.ranges.join(",")}],"offset":#{Strings.integer("offset", offset)},"template":#{Native.string("template", template)}))["string"]
      end

      # As isEqual:, whether the other has the same pattern and options.
      def ==(other)
        other.is_a?(NSRegularExpression) && [pattern, options] == [other.pattern, other.options]
      end
      alias eql? ==

      def hash
        [pattern, options].hash
      end

      def inspect
        "#<#{self.class} #{pattern.inspect}, #{options}>"
      end

      private

      def request(string, options, range)
        %(#{@members},"string":#{Native.string("string", string)},"matchingOptions":#{Strings.options(options)}#{Strings.range(range)})
      end

      def matches(string, options, range, more)
        NSTextCheckingResult.all(Strings.call("regex_matches", request(string, options, range) + more)["matches"], @names, string)
      end
    end
  end
end
