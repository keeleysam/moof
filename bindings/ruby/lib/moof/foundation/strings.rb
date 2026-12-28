# frozen_string_literal: true

require_relative "errors"

module Moof
  module Foundation
    NSNotFound = (1 << 63) - 1

    # A part of a string: where it starts and how long it is, both in UTF-16 units, which aren't always the characters that a String counts.
    NSRange = Struct.new(:location, :length)

    NSOrderedAscending = -1
    NSOrderedSame = 0
    NSOrderedDescending = 1

    NSCaseInsensitiveSearch = 1
    NSLiteralSearch = 2
    # This one, NSAnchoredSearch and NSRegularExpressionSearch have no effect in compare, as on a Mac.
    NSBackwardsSearch = 4
    NSAnchoredSearch = 8
    NSNumericSearch = 64
    NSDiacriticInsensitiveSearch = 128
    NSWidthInsensitiveSearch = 256
    NSForcedOrderingSearch = 512
    NSRegularExpressionSearch = 1024

    # The calls of NSRegularExpression and of comparing strings.
    module Strings # :nodoc:
      # an escape for half of a surrogate pair, which the library writes for nothing else, and not a backslash before "ud83d"
      HALF_PAIR = /(?<!\\)(?:\\\\)*\\ud[89a-f]/.freeze
      ALL_BITS = (1 << 64) - 1

      module_function

      def call(op, members)
        text = Native.call_json(op, "{#{members}}")
        raise FoundationError.new("code" => "string-half-pair", "message" => "the answer has half of a surrogate pair, which a String can't have, because the range begins or ends within one", "phase" => "evaluate") if HALF_PAIR.match?(text)

        response = JSON.parse(text)
        error = response["error"]
        return response unless error
        raise "moof: #{error["message"]}" if error["code"] == "internal-error"

        raise FoundationError, error
      end

      def integer(name, value)
        raise TypeError, "moof: #{name} must be an Integer, not #{value.class}" unless value.is_a?(Integer)

        value
      end

      # A negative number is the bits that it has, and the library says which of them it doesn't know.
      def options(value)
        (-(1 << 63)..ALL_BITS).cover?(integer("options", value)) ? value & ALL_BITS : ALL_BITS
      end

      def range(range)
        return "" if range.nil?

        location, length = *range
        %(,"range":[#{integer("the location of a range", location)},#{integer("the length of a range", length)}])
      end
    end
    private_constant :Strings

    module_function

    # compare:options:range: of NSString, which gives NSOrderedAscending, NSOrderedSame or NSOrderedDescending: -1, 0 or 1. The range is the part of a that is compared with all of b.
    #
    # Raises FoundationError for options that don't exist and for a range outside of a, where NSString raises an exception.
    def compare(a, b, options = 0, range = nil)
      Strings.call("string_compare", %("a":#{Native.string("a", a)},"b":#{Native.string("b", b)},"options":#{Strings.options(options)}#{Strings.range(range)}))["result"]
    end
  end
end
