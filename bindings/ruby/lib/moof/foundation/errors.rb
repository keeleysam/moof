# frozen_string_literal: true

module Moof
  module Foundation
    # An error that the library reports, such as for a pattern that isn't a regular expression or a range outside of a string. A value that can't be given to it is a TypeError, an ArgumentError or a RangeError instead.
    class FoundationError < StandardError
      # What is wrong, as one of the codes in spec/foundation/messages.yml, such as "regex-invalid".
      attr_reader :code
      # Where it happened: "request", "release", "parse" or "evaluate".
      attr_reader :phase
      # The parts of the message, by name.
      attr_reader :values

      def initialize(error)
        super(error["message"])
        @code, @phase, @values = error["code"], error["phase"], error["values"] || {}
      end
    end

    # An error that the library reports for a predicate.
    class PredicateError < FoundationError
      # Where in the format it is, in characters from 0, or nil.
      attr_reader :position
      # The warnings of the call that failed.
      attr_reader :warnings

      def initialize(error, warnings = [])
        super(error)
        @position, @warnings = error["position"], warnings
      end
    end

    # A predicate that couldn't be made, or a request that the library refuses.
    class PredicateParseError < PredicateError
    end

    # A predicate that couldn't answer, where NSPredicate would raise an exception.
    class PredicateEvaluationError < PredicateError
    end

    # A warning of the library, such as for a word that could have been meant as a key and isn't one.
    PredicateWarning = Struct.new(:code, :message) do
      alias_method :to_s, :message
    end
  end
end
